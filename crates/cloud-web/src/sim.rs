//! 3D AWS Load Balancer & Little's Law queueing simulation engine.
//!
//! Models an Application/Network Load Balancer routing Poisson traffic across
//! three Availability Zones (`us-east-1a`, `us-east-1b`, `us-east-1c`), each
//! containing three backend target nodes, with instant circuit-breaker failover
//! and live empirical Little's Law (`L = lambda * W`) verification.

use crate::math3d::Vec3;
use crate::rng::Xorshift64;
use std::f32::consts::TAU;

/// Number of AWS Availability Zones in the simulated region.
pub const AZ_COUNT: usize = 3;
/// Number of backend target instances per Availability Zone.
pub const TARGETS_PER_AZ: usize = 3;
/// Total backend targets across all Availability Zones.
pub const TOTAL_TARGETS: usize = AZ_COUNT * TARGETS_PER_AZ;
/// Rolling window capacity for empirical p99 latency calculation.
const LATENCY_WINDOW: usize = 256;
/// Maximum simultaneous visual/tracked packets to bound memory.
const MAX_IN_FLIGHT: usize = 512;
/// Largest `dt` accepted by `step_fixed`, in seconds. A bake at 30 fps uses
/// 1/30 s; 1.0 s leaves generous headroom while keeping the per-call arrival
/// loop bounded (about arrival_rate * dt samples).
pub const FIXED_DT_MAX: f64 = 1.0;

/// Health state of an Availability Zone circuit breaker.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AzHealth {
    Healthy,
    Tripped,
}

/// Lifecycle phase of an in-flight request packet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PacketPhase {
    /// Moving from CloudFront/ALB to the selected AZ router.
    AlbToAz,
    /// Moving from the AZ router to the selected backend target.
    AzToTarget,
    /// Queued or executing on the backend target.
    Processing,
}

/// An in-flight request tracked by the queueing engine.
#[derive(Debug, Clone, Copy)]
pub struct RequestPacket {
    pub az_idx: usize,
    pub target_idx: usize,
    pub phase: PacketPhase,
    pub phase_elapsed: f64,
    pub transit_duration: f64,
    pub service_duration: f64,
    pub arrival_time: f64,
}

/// Backend target instance inside an Availability Zone.
#[derive(Debug, Clone, Copy)]
pub struct TargetNode {
    pub az_idx: usize,
    pub local_idx: usize,
    pub position: Vec3,
    pub in_flight: u32,
    pub completed: u64,
}

/// Availability Zone containing a router hub and `TARGETS_PER_AZ` backend targets.
#[derive(Debug, Clone, Copy)]
pub struct AvailabilityZone {
    pub name: &'static str,
    pub position: Vec3,
    pub health: AzHealth,
    pub routed_count: u64,
}

/// Complete AWS Load Balancer + Little's Law queueing state.
#[derive(Debug, Clone)]
pub struct LoadBalancerSim {
    pub alb_position: Vec3,
    pub azs: [AvailabilityZone; AZ_COUNT],
    pub targets: [TargetNode; TOTAL_TARGETS],
    pub packets: Vec<RequestPacket>,
    pub steps: u64,
    pub sim_time: f64,
    pub arrival_rate: f64,
    pub service_rate_per_target: f64,
    pub next_arrival_in: f64,
    pub total_arrived: u64,
    pub total_completed: u64,
    pub area_in_flight: f64,
    pub total_sojourn_completed: f64,
    latency_ring: [f64; LATENCY_WINDOW],
    latency_cursor: usize,
    latency_count: usize,
    rr_cursor: usize,
    /// Optional preferred AZ index (used by `uc-model-registry` `@champion` routing).
    pub preferred_az: Option<usize>,
    rng: Xorshift64,
}

impl LoadBalancerSim {
    /// Creates a new deterministic simulation with the given RNG seed.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let alb_position = Vec3::new(0.0, 2.35, 0.0);
        let az_names = ["us-east-1a", "us-east-1b", "us-east-1c"];
        let mut azs = [AvailabilityZone {
            name: "",
            position: Vec3::new(0.0, 0.0, 0.0),
            health: AzHealth::Healthy,
            routed_count: 0,
        }; AZ_COUNT];
        let mut targets = [TargetNode {
            az_idx: 0,
            local_idx: 0,
            position: Vec3::new(0.0, 0.0, 0.0),
            in_flight: 0,
            completed: 0,
        }; TOTAL_TARGETS];

        let az_radius = 2.45_f32;
        let target_spread = 0.92_f32;
        for (i, name) in az_names.iter().enumerate() {
            let angle = (i as f32) * (TAU / (AZ_COUNT as f32)) + 0.3;
            let ax = az_radius * angle.cos();
            let az = az_radius * angle.sin();
            let az_pos = Vec3::new(ax, 0.35, az);
            azs[i] = AvailabilityZone {
                name,
                position: az_pos,
                health: AzHealth::Healthy,
                routed_count: 0,
            };

            for j in 0..TARGETS_PER_AZ {
                let local_angle = angle + ((j as f32) - 1.0) * 0.42;
                let tx = (az_radius + target_spread) * local_angle.cos();
                let tz = (az_radius + target_spread) * local_angle.sin();
                targets[i * TARGETS_PER_AZ + j] = TargetNode {
                    az_idx: i,
                    local_idx: j,
                    position: Vec3::new(tx, -1.35, tz),
                    in_flight: 0,
                    completed: 0,
                };
            }
        }

        let arrival_rate = 18.0;
        let mut rng = Xorshift64::new(seed);
        let next_arrival_in = rng.sample_exponential(arrival_rate);

        Self {
            alb_position,
            azs,
            targets,
            packets: Vec::with_capacity(128),
            steps: 0,
            sim_time: 0.0,
            arrival_rate,
            service_rate_per_target: 4.5,
            next_arrival_in,
            total_arrived: 0,
            total_completed: 0,
            area_in_flight: 0.0,
            total_sojourn_completed: 0.0,
            latency_ring: [0.0; LATENCY_WINDOW],
            latency_cursor: 0,
            latency_count: 0,
            rr_cursor: 0,
            preferred_az: None,
            rng,
        }
    }

    /// Resets the simulation to its initial healthy state with the given seed.
    pub fn reset(&mut self, seed: u64) {
        *self = Self::new(seed);
    }

    /// p99 latency in milliseconds, or `None` until a request has completed.
    #[must_use]
    pub fn measured_p99_ms(&self) -> Option<f64> {
        (self.total_completed > 0).then(|| self.p99_ms())
    }

    /// Toggles circuit-breaker failover for the specified AZ (`0..AZ_COUNT`).
    /// Never allows all AZs to be tripped simultaneously (at least 1 stays healthy).
    pub fn toggle_az_failover(&mut self, az_idx: usize) -> AzHealth {
        if az_idx >= AZ_COUNT {
            return AzHealth::Healthy;
        }
        match self.azs[az_idx].health {
            AzHealth::Healthy => {
                if self.healthy_az_count() > 1 {
                    self.azs[az_idx].health = AzHealth::Tripped;
                }
            }
            AzHealth::Tripped => {
                self.azs[az_idx].health = AzHealth::Healthy;
            }
        }
        self.azs[az_idx].health
    }

    /// Explicitly sets an AZ health state, refusing to trip the last healthy AZ.
    /// Returns `true` if the state change was accepted.
    pub fn set_az_health(&mut self, az_idx: usize, health: AzHealth) -> bool {
        if az_idx >= AZ_COUNT {
            return false;
        }
        if health == AzHealth::Tripped
            && self.azs[az_idx].health == AzHealth::Healthy
            && self.healthy_az_count() <= 1
        {
            return false;
        }
        self.azs[az_idx].health = health;
        true
    }

    /// Number of currently healthy Availability Zones.
    #[must_use]
    pub fn healthy_az_count(&self) -> usize {
        self.azs
            .iter()
            .filter(|az| az.health == AzHealth::Healthy)
            .count()
    }

    /// Advances the simulation by `dt` seconds (ignoring non-finite or non-positive values).
    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.advance(dt.clamp(0.0005, 0.05));
    }

    /// Advances the simulation by exactly `dt` seconds with no clamping and no
    /// wall clock. Non-finite, non-positive, or above `FIXED_DT_MAX` values are
    /// ignored: arrivals are sampled per event, so an unbounded `dt` would not
    /// terminate. Two runs from the same seed with the same fixed `dt` and step
    /// count are bit-identical.
    pub fn step_fixed(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 || dt > FIXED_DT_MAX {
            return;
        }
        self.advance(dt);
    }

    fn advance(&mut self, dt: f64) {
        self.steps += 1;
        self.sim_time += dt;

        // Integrate L(t) over dt for empirical Little's Law mean in-flight L.
        self.area_in_flight += (self.packets.len() as f64) * dt;

        self.process_arrivals(dt);
        self.advance_packets(dt);
    }

    fn process_arrivals(&mut self, dt: f64) {
        let mut remaining = dt;
        while remaining >= self.next_arrival_in {
            remaining -= self.next_arrival_in;
            self.spawn_packet();
            self.next_arrival_in = self.rng.sample_exponential(self.arrival_rate);
        }
        self.next_arrival_in -= remaining;
    }

    fn least_loaded_in_az(&self, az_idx: usize) -> (usize, u32) {
        let mut best_idx = az_idx * TARGETS_PER_AZ;
        let mut best_load = self.targets[best_idx].in_flight;
        for local in 1..TARGETS_PER_AZ {
            let target_idx = az_idx * TARGETS_PER_AZ + local;
            let load = self.targets[target_idx].in_flight;
            if load < best_load {
                best_idx = target_idx;
                best_load = load;
            }
        }
        (best_idx, best_load)
    }

    fn select_healthy_target(&mut self) -> Option<(usize, usize)> {
        if let Some(pref) = self.preferred_az {
            if pref < AZ_COUNT && self.azs[pref].health == AzHealth::Healthy {
                let (target_idx, _) = self.least_loaded_in_az(pref);
                return Some((pref, target_idx));
            }
        }
        let mut best: Option<(usize, usize, u32)> = None;
        for offset in 0..AZ_COUNT {
            let az_idx = (self.rr_cursor + offset) % AZ_COUNT;
            if self.azs[az_idx].health != AzHealth::Healthy {
                continue;
            }
            let (target_idx, load) = self.least_loaded_in_az(az_idx);
            if best.is_none_or(|(_, _, best_load)| load < best_load) {
                best = Some((az_idx, target_idx, load));
            }
        }
        let (az_idx, target_idx, _) = best?;
        self.rr_cursor = (az_idx + 1) % AZ_COUNT;
        Some((az_idx, target_idx))
    }

    fn spawn_packet(&mut self) {
        if self.packets.len() >= MAX_IN_FLIGHT {
            return;
        }
        let Some((az_idx, target_idx)) = self.select_healthy_target() else {
            return;
        };
        debug_assert_eq!(self.azs[az_idx].health, AzHealth::Healthy);

        // Queueing congestion increases service time as target load rises.
        let load = self.targets[target_idx].in_flight as f64;
        let effective_rate = (self.service_rate_per_target / (1.0 + 0.12 * load)).max(0.5);
        let service_duration = self.rng.sample_exponential(effective_rate).clamp(0.02, 2.5);
        let transit_duration = 0.08 + 0.04 * self.rng.next_f64();

        self.targets[target_idx].in_flight += 1;
        self.azs[az_idx].routed_count += 1;
        self.total_arrived += 1;

        self.packets.push(RequestPacket {
            az_idx,
            target_idx,
            phase: PacketPhase::AlbToAz,
            phase_elapsed: 0.0,
            transit_duration,
            service_duration,
            arrival_time: self.sim_time,
        });
    }

    fn advance_packets(&mut self, dt: f64) {
        let mut completed_indices = Vec::new();
        for (idx, pkt) in self.packets.iter_mut().enumerate() {
            pkt.phase_elapsed += dt;
            match pkt.phase {
                PacketPhase::AlbToAz => {
                    if pkt.phase_elapsed >= pkt.transit_duration {
                        pkt.phase_elapsed -= pkt.transit_duration;
                        pkt.phase = PacketPhase::AzToTarget;
                    }
                }
                PacketPhase::AzToTarget => {
                    if pkt.phase_elapsed >= pkt.transit_duration {
                        pkt.phase_elapsed -= pkt.transit_duration;
                        pkt.phase = PacketPhase::Processing;
                    }
                }
                PacketPhase::Processing => {
                    if pkt.phase_elapsed >= pkt.service_duration {
                        completed_indices.push(idx);
                    }
                }
            }
        }

        for idx in completed_indices.into_iter().rev() {
            let pkt = self.packets.swap_remove(idx);
            let target = &mut self.targets[pkt.target_idx];
            target.in_flight = target.in_flight.saturating_sub(1);
            target.completed += 1;
            let sojourn = (self.sim_time - pkt.arrival_time).max(0.0);
            self.total_completed += 1;
            self.total_sojourn_completed += sojourn;
            self.record_latency(sojourn);
        }
    }

    fn record_latency(&mut self, sojourn_sec: f64) {
        self.latency_ring[self.latency_cursor] = sojourn_sec;
        self.latency_cursor = (self.latency_cursor + 1) % LATENCY_WINDOW;
        if self.latency_count < LATENCY_WINDOW {
            self.latency_count += 1;
        }
    }

    /// Empirical time-averaged in-flight requests `L`.
    #[must_use]
    pub fn mean_in_flight_l(&self) -> f64 {
        if self.sim_time <= 1e-9 {
            0.0
        } else {
            self.area_in_flight / self.sim_time
        }
    }

    /// Empirical completion throughput `lambda` (requests / second).
    #[must_use]
    pub fn throughput_lambda(&self) -> f64 {
        if self.sim_time <= 1e-9 {
            0.0
        } else {
            (self.total_completed as f64) / self.sim_time
        }
    }

    /// Empirical mean system sojourn latency `W` (seconds).
    #[must_use]
    pub fn mean_latency_w(&self) -> f64 {
        if self.total_completed == 0 {
            0.0
        } else {
            self.total_sojourn_completed / (self.total_completed as f64)
        }
    }

    /// Absolute Little's Law discrepancy `|L - lambda * W|`.
    #[must_use]
    pub fn littles_law_abs_error(&self) -> f64 {
        let l = self.mean_in_flight_l();
        let lw = self.throughput_lambda() * self.mean_latency_w();
        (l - lw).abs()
    }

    /// Normalized Little's Law residual `|L - lambda * W| / max(L, 1)`.
    #[must_use]
    pub fn littles_law_residual(&self) -> f64 {
        let l = self.mean_in_flight_l();
        self.littles_law_abs_error() / l.max(1.0)
    }

    /// Empirical p99 sojourn latency in milliseconds from the rolling window.
    #[must_use]
    pub fn p99_ms(&self) -> f64 {
        if self.latency_count == 0 {
            return 0.0;
        }
        let mut scratch = [0.0_f64; LATENCY_WINDOW];
        scratch[..self.latency_count].copy_from_slice(&self.latency_ring[..self.latency_count]);
        scratch[..self.latency_count].sort_by(|a, b| a.total_cmp(b));
        let idx = ((self.latency_count as f64) * 0.99).ceil() as usize;
        let clamped = idx.saturating_sub(1).min(self.latency_count - 1);
        scratch[clamped] * 1000.0
    }

    /// World-space 3D position of a packet along its current routing segment.
    #[must_use]
    pub fn packet_world_pos(&self, pkt: &RequestPacket) -> Vec3 {
        let az_pos = self.azs[pkt.az_idx].position;
        let tgt_pos = self.targets[pkt.target_idx].position;
        let t = (pkt.phase_elapsed / pkt.transit_duration.max(1e-6)).clamp(0.0, 1.0) as f32;
        match pkt.phase {
            PacketPhase::AlbToAz => self.alb_position.lerp(az_pos, t),
            PacketPhase::AzToTarget => az_pos.lerp(tgt_pos, t),
            PacketPhase::Processing => {
                let orbit = (pkt.phase_elapsed as f32) * 8.0;
                Vec3::new(
                    tgt_pos.x + 0.24 * orbit.cos(),
                    tgt_pos.y + 0.18,
                    tgt_pos.z + 0.24 * orbit.sin(),
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn littles_law_conservation_holds_in_steady_state() {
        let mut sim = LoadBalancerSim::new(0xC10D_2026);
        // Simulate 180 seconds at 50 Hz (9,000 steps) to reach steady state.
        for _ in 0..9_000 {
            sim.step(0.02);
        }

        let l = sim.mean_in_flight_l();
        let lam = sim.throughput_lambda();
        let w = sim.mean_latency_w();
        let residual = sim.littles_law_residual();

        assert!(sim.total_completed > 2_500, "expected >2500 completions");
        assert!(l > 1.0, "expected non-trivial mean in-flight L, got {l}");
        assert!(
            residual < 0.05,
            "Little's Law violated: L={l:.4}, lambda*W={:.4}, residual={residual:.4}",
            lam * w
        );
    }

    #[test]
    fn zero_traffic_enters_tripped_az_under_failover() {
        let mut sim = LoadBalancerSim::new(9_001);
        for _ in 0..200 {
            sim.step(0.02);
        }

        // Trip us-east-1c (index 2) and snapshot its routed count.
        assert_eq!(sim.toggle_az_failover(2), AzHealth::Tripped);
        assert_eq!(sim.healthy_az_count(), 2);
        let routed_before = sim.azs[2].routed_count;

        for _ in 0..2_000 {
            sim.step(0.02);
        }

        assert_eq!(
            sim.azs[2].routed_count, routed_before,
            "no new packets may be routed to tripped AZ us-east-1c"
        );
        // Surviving AZs must absorb traffic.
        assert!(sim.azs[0].routed_count > routed_before);
        assert!(sim.azs[1].routed_count > routed_before);
    }

    #[test]
    fn failover_never_trips_last_surviving_az() {
        let mut sim = LoadBalancerSim::new(7);
        assert_eq!(sim.toggle_az_failover(2), AzHealth::Tripped);
        assert_eq!(sim.toggle_az_failover(1), AzHealth::Tripped);
        // Attempting to trip the last healthy AZ (0) must keep it healthy.
        assert_eq!(sim.toggle_az_failover(0), AzHealth::Healthy);
        assert!(!sim.set_az_health(0, AzHealth::Tripped));
        assert_eq!(sim.azs[0].health, AzHealth::Healthy);
        assert_eq!(sim.healthy_az_count(), 1);
    }

    #[test]
    fn step_ignores_non_finite_and_non_positive_dt() {
        let mut sim = LoadBalancerSim::new(99);
        for _ in 0..50 {
            sim.step(0.02);
        }
        let steps_before = sim.steps;
        let time_before = sim.sim_time;
        let area_before = sim.area_in_flight;

        sim.step(f64::NAN);
        sim.step(f64::INFINITY);
        sim.step(f64::NEG_INFINITY);
        sim.step(0.0);
        sim.step(-0.5);

        assert_eq!(sim.steps, steps_before);
        assert_eq!(sim.sim_time, time_before);
        assert_eq!(sim.area_in_flight, area_before);
        assert!(sim.littles_law_residual().is_finite());
        assert!(sim.p99_ms().is_finite());
    }

    #[test]
    fn deterministic_reproducibility_across_runs() {
        let mut a = LoadBalancerSim::new(123_456);
        let mut b = LoadBalancerSim::new(123_456);
        for step in 0..500 {
            if step == 250 {
                a.toggle_az_failover(2);
                b.toggle_az_failover(2);
            }
            a.step(0.02);
            b.step(0.02);
        }
        assert_eq!(a.total_arrived, b.total_arrived);
        assert_eq!(a.total_completed, b.total_completed);
        assert_eq!(
            a.littles_law_residual().to_bits(),
            b.littles_law_residual().to_bits()
        );
        assert_eq!(a.p99_ms().to_bits(), b.p99_ms().to_bits());
    }

    #[test]
    fn p99_latency_is_positive_and_bounded() {
        let mut sim = LoadBalancerSim::new(55);
        for _ in 0..1_000 {
            sim.step(0.02);
        }
        let p99 = sim.p99_ms();
        assert!(p99 > 50.0 && p99 < 4_000.0, "unexpected p99: {p99}");
    }

    #[test]
    fn preferred_az_routes_all_new_traffic_to_champion_zone() {
        let mut sim = LoadBalancerSim::new(77);
        sim.preferred_az = Some(2);
        for _ in 0..80 {
            sim.step(0.02);
        }
        assert!(sim.azs[2].routed_count > 0);
        assert_eq!(sim.azs[0].routed_count, 0);
        assert_eq!(sim.azs[1].routed_count, 0);
    }

    #[test]
    fn edge_cases_reset_bounds_and_zero_time_metrics() {
        let mut sim = LoadBalancerSim::new(11);
        assert_eq!(sim.mean_in_flight_l(), 0.0);
        assert_eq!(sim.throughput_lambda(), 0.0);
        assert_eq!(sim.mean_latency_w(), 0.0);
        assert_eq!(sim.p99_ms(), 0.0);

        // Out-of-bounds AZ index handling and recovery toggle.
        assert_eq!(sim.toggle_az_failover(99), AzHealth::Healthy);
        assert!(!sim.set_az_health(99, AzHealth::Tripped));
        assert!(sim.set_az_health(2, AzHealth::Tripped));
        assert_eq!(sim.toggle_az_failover(2), AzHealth::Healthy);

        // Preferred AZ fallback when preferred AZ is tripped.
        sim.preferred_az = Some(2);
        assert!(sim.set_az_health(2, AzHealth::Tripped));
        for _ in 0..30 {
            sim.step(0.02);
        }
        assert!(sim.azs[0].routed_count + sim.azs[1].routed_count > 0);

        // Direct spawn guard when no healthy AZ exists or queue is full.
        for az in &mut sim.azs {
            az.health = AzHealth::Tripped;
        }
        let arrived_before = sim.total_arrived;
        sim.spawn_packet();
        assert_eq!(sim.total_arrived, arrived_before);

        sim.reset(22);
        assert_eq!(sim.healthy_az_count(), AZ_COUNT);
        assert_eq!(sim.steps, 0);
        sim.arrival_rate = 5_000.0;
        sim.service_rate_per_target = 0.01;
        for _ in 0..40 {
            sim.step(0.05);
        }
        assert!(sim.packets.len() <= MAX_IN_FLIGHT);
    }

    fn fixed_run_fingerprint(seed: u64) -> [u64; 5] {
        let mut sim = LoadBalancerSim::new(seed);
        for _ in 0..3_000 {
            sim.step_fixed(0.02);
        }
        [
            sim.sim_time.to_bits(),
            sim.area_in_flight.to_bits(),
            sim.total_completed,
            sim.total_sojourn_completed.to_bits(),
            sim.p99_ms().to_bits(),
        ]
    }

    #[test]
    fn fixed_dt_same_seed_is_bit_identical() {
        assert_eq!(
            fixed_run_fingerprint(0xC10D_2026),
            fixed_run_fingerprint(0xC10D_2026)
        );
    }

    #[test]
    fn fixed_dt_different_seeds_differ() {
        assert_ne!(fixed_run_fingerprint(1), fixed_run_fingerprint(2));
    }

    #[test]
    fn step_fixed_ignores_non_finite_and_non_positive_dt() {
        let mut sim = LoadBalancerSim::new(3);
        sim.step_fixed(0.02);
        let before = (
            sim.steps,
            sim.sim_time.to_bits(),
            sim.area_in_flight.to_bits(),
        );
        sim.step_fixed(f64::NAN);
        sim.step_fixed(f64::INFINITY);
        sim.step_fixed(0.0);
        sim.step_fixed(-1.0);
        assert_eq!(
            before,
            (
                sim.steps,
                sim.sim_time.to_bits(),
                sim.area_in_flight.to_bits()
            )
        );
    }

    #[test]
    fn step_fixed_does_not_clamp_large_dt() {
        let mut sim = LoadBalancerSim::new(4);
        sim.step_fixed(0.5);
        assert_eq!(sim.sim_time, 0.5);
        assert_eq!(sim.steps, 1);
    }

    #[test]
    fn step_fixed_ignores_dt_above_max() {
        let mut sim = LoadBalancerSim::new(5);
        sim.step_fixed(0.02);
        let before = (
            sim.steps,
            sim.sim_time.to_bits(),
            sim.area_in_flight.to_bits(),
        );
        sim.step_fixed(FIXED_DT_MAX + f64::EPSILON);
        sim.step_fixed(1e15);
        assert_eq!(
            before,
            (
                sim.steps,
                sim.sim_time.to_bits(),
                sim.area_in_flight.to_bits()
            )
        );
    }

    #[test]
    fn step_fixed_advances_at_exactly_max() {
        let mut sim = LoadBalancerSim::new(6);
        sim.step_fixed(FIXED_DT_MAX);
        assert_eq!(sim.sim_time, FIXED_DT_MAX);
        assert_eq!(sim.steps, 1);
    }
}
