//! 3D Multi-Stage Rocket Gravity-Turn Ascent & Stage Separation (`rocket_ascent_3d`).
//!
//! Uses `f64` RK4 integration with exponential atmosphere drag, Max-Q tracking,
//! clean Stage-1 separation, and live Tsiolkovsky `Δv = Isp * g0 * ln(m0 / mf)` tracking.

use crate::math::{Camera3D, SceneBatch, Vec3, Xorshift64, AMBER, CYAN, EMERALD};

/// Named runtime-enforced Tsiolkovsky & mechanical energy accounting contract.
pub const CONTRACT_TSIOLKOVSKY_ENERGY_V1: &str = "staged-rocket-tsiolkovsky-energy-v1";
/// Allowed relative tolerance on `dv_spent == ve * ln(m0 / mf)` contract assertion.
pub const TSIOLKOVSKY_TOL: f64 = 1e-6;
/// Standard gravity `g0` (m/s^2).
pub const G0: f64 = 9.806_65;
/// Earth mean radius (m).
pub const EARTH_RADIUS_M: f64 = 6_371_000.0;
/// Earth standard gravitational parameter `mu = g0 * R_E^2` (m^3/s^2).
pub const EARTH_MU: f64 = G0 * EARTH_RADIUS_M * EARTH_RADIUS_M;
/// Sea-level atmospheric density (kg/m^3).
const RHO0: f64 = 1.225;
/// Atmospheric scale height (m).
const SCALE_HEIGHT_M: f64 = 8_500.0;

/// Stage 1 dry mass (kg).
pub const STAGE1_DRY_KG: f64 = 28_000.0;
/// Stage 1 propellant mass (kg).
pub const STAGE1_PROP_KG: f64 = 390_000.0;
/// Stage 1 specific impulse (s).
pub const STAGE1_ISP_S: f64 = 305.0;
/// Stage 1 nominal thrust (N).
pub const STAGE1_THRUST_N: f64 = 7_600_000.0;

/// Stage 2 dry mass including payload (kg).
pub const STAGE2_DRY_KG: f64 = 14_000.0;
/// Stage 2 propellant mass (kg).
pub const STAGE2_PROP_KG: f64 = 92_000.0;
/// Stage 2 specific impulse (s).
pub const STAGE2_ISP_S: f64 = 348.0;
/// Stage 2 thrust (N).
pub const STAGE2_THRUST_N: f64 = 1_050_000.0;

const MAX_TRAIL_POINTS: usize = 240;
const STAR_COUNT: usize = 72;

/// Flight scenario mode toggled via `[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RocketScenario {
    /// Nominal 2-stage LEO gravity-turn ascent with atmosphere, Max-Q, separation & orbit insertion.
    LeoGravityTurn = 0,
    /// Single-stage suborbital ballistic ascent (Stage 1 only, no Stage 2 ignition).
    Suborbital1Stage = 1,
    /// Zero-gravity, zero-drag vacuum burn matching exact Tsiolkovsky Δv.
    VacuumTsiolkovsky = 2,
}

impl RocketScenario {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::LeoGravityTurn => Self::Suborbital1Stage,
            Self::Suborbital1Stage => Self::VacuumTsiolkovsky,
            Self::VacuumTsiolkovsky => Self::LeoGravityTurn,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::LeoGravityTurn => "2-Stage LEO",
            Self::Suborbital1Stage => "1-Stage Suborbital",
            Self::VacuumTsiolkovsky => "Vacuum Tsiolkovsky",
        }
    }
}

/// Active flight phase.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlightStage {
    Stage1Burn,
    Stage2Burn,
    OrbitCoast,
}

/// 2D downrange/altitude RK4 state vector.
#[derive(Clone, Copy, Debug)]
struct State4 {
    x: f64,  // downrange distance (m)
    y: f64,  // altitude above surface (m)
    vx: f64, // horizontal velocity (m/s)
    vy: f64, // vertical velocity (m/s)
    m: f64,  // instantaneous vehicle mass (kg)
}

#[derive(Clone, Copy, Debug)]
struct Deriv4 {
    dx: f64,
    dy: f64,
    dvx: f64,
    dvy: f64,
    dm: f64,
}

/// Pure-Rust multi-stage rocket ascent simulator.
pub struct RocketSim {
    pub camera: Camera3D,
    scenario: RocketScenario,
    stage: FlightStage,
    state: State4,
    stage1_prop_left: f64,
    stage2_prop_left: f64,
    stage1_start_mass: f64,
    stage2_start_mass: f64,
    stage1_dv_ideal: f64,
    stage2_dv_ideal: f64,
    dv_spent: f64,
    dynamic_pressure_pa: f64,
    max_q_pa: f64,
    orbit_inserted: bool,
    sim_time_s: f64,
    steps: u64,
    /// Separated booster world-space trail anchor `(x_m, y_m, vx, vy)`.
    booster: Option<(f64, f64, f64, f64)>,
    /// Visual trajectory trail `(downrange_m, altitude_m, is_stage2)`.
    trail: Vec<(f64, f64, bool)>,
    stars: Vec<Vec3>,
}

impl RocketSim {
    /// Create a new rocket simulation in the given scenario.
    #[must_use]
    pub fn new(scenario: RocketScenario) -> Self {
        let mut rng = Xorshift64::new(0xA380_51A7);
        let mut stars = Vec::with_capacity(STAR_COUNT);
        for _ in 0..STAR_COUNT {
            let theta = rng.next_f32() * std::f32::consts::TAU;
            let phi = rng.next_f32() * 1.15 + 0.15;
            let r = 14.0 + rng.next_f32() * 6.0;
            stars.push(Vec3::new(
                r * phi.cos() * theta.cos(),
                r * phi.sin() - 1.5,
                r * phi.cos() * theta.sin(),
            ));
        }

        let (init_m, s2_prop) = match scenario {
            RocketScenario::Suborbital1Stage => (STAGE1_DRY_KG + STAGE1_PROP_KG, 0.0),
            RocketScenario::LeoGravityTurn | RocketScenario::VacuumTsiolkovsky => {
                (initial_total_mass(), STAGE2_PROP_KG)
            }
        };

        let mut sim = Self {
            camera: Camera3D::new(0.48, 0.26, 4.6, Vec3::new(0.0, 0.45, 0.0)),
            scenario,
            stage: FlightStage::Stage1Burn,
            state: State4 {
                x: 0.0,
                y: 0.0,
                vx: 0.0,
                vy: 0.0,
                m: init_m,
            },
            stage1_prop_left: STAGE1_PROP_KG,
            stage2_prop_left: s2_prop,
            stage1_start_mass: init_m,
            stage2_start_mass: STAGE2_DRY_KG + s2_prop,
            stage1_dv_ideal: 0.0,
            stage2_dv_ideal: 0.0,
            dv_spent: 0.0,
            dynamic_pressure_pa: 0.0,
            max_q_pa: 0.0,
            orbit_inserted: false,
            sim_time_s: 0.0,
            steps: 0,
            booster: None,
            trail: Vec::with_capacity(MAX_TRAIL_POINTS),
            stars,
        };
        sim.trail.push((0.0, 0.0, false));
        sim
    }

    /// Reset flight to T-0 liftoff in the current scenario.
    pub fn reset(&mut self) {
        let sc = self.scenario;
        let cam = self.camera.clone();
        *self = Self::new(sc);
        self.camera = cam;
    }

    /// Cycle scenario and reset flight.
    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    #[must_use]
    pub const fn scenario(&self) -> RocketScenario {
        self.scenario
    }

    #[must_use]
    pub const fn stage(&self) -> FlightStage {
        self.stage
    }

    #[must_use]
    pub const fn mass_kg(&self) -> f64 {
        self.state.m
    }

    #[must_use]
    pub const fn altitude_m(&self) -> f64 {
        self.state.y
    }

    #[must_use]
    pub fn speed_mps(&self) -> f64 {
        self.state.vx.hypot(self.state.vy)
    }

    #[must_use]
    pub const fn sim_time_s(&self) -> f64 {
        self.sim_time_s
    }

    #[must_use]
    pub const fn max_q_pa(&self) -> f64 {
        self.max_q_pa
    }

    #[must_use]
    pub const fn dynamic_pressure_pa(&self) -> f64 {
        self.dynamic_pressure_pa
    }

    #[must_use]
    pub const fn dv_spent_mps(&self) -> f64 {
        self.dv_spent
    }

    #[must_use]
    pub const fn orbit_inserted(&self) -> bool {
        self.orbit_inserted
    }

    /// Specific orbital mechanical energy `E = 0.5 * v^2 - mu / (R_E + h)` (J/kg).
    #[must_use]
    pub fn specific_energy_j_per_kg(&self) -> f64 {
        let v2 = self.state.vx * self.state.vx + self.state.vy * self.state.vy;
        let r = EARTH_RADIUS_M + self.state.y.max(0.0);
        0.5 * v2 - EARTH_MU / r
    }

    #[must_use]
    fn dry_mass_floor(&self) -> f64 {
        match self.scenario {
            RocketScenario::Suborbital1Stage => STAGE1_DRY_KG,
            RocketScenario::LeoGravityTurn | RocketScenario::VacuumTsiolkovsky => STAGE2_DRY_KG,
        }
    }

    /// Runtime-enforced Tsiolkovsky & energy accounting contract (`CONTRACT_TSIOLKOVSKY_ENERGY_V1`).
    fn enforce_contract(&self) {
        let analytic_dv = self.tsiolkovsky_dv();
        let tol = TSIOLKOVSKY_TOL * analytic_dv.max(1.0);
        assert!(
            (self.dv_spent - analytic_dv).abs() <= tol,
            "{CONTRACT_TSIOLKOVSKY_ENERGY_V1} violated: dv_spent={} vs ve*ln(m0/mf)={} (tol={})",
            self.dv_spent,
            analytic_dv,
            tol
        );
        assert!(
            self.specific_energy_j_per_kg().is_finite(),
            "{CONTRACT_TSIOLKOVSKY_ENERGY_V1} violated: non-finite specific mechanical energy"
        );
        assert!(
            self.state.m >= self.dry_mass_floor() - 1e-6,
            "{CONTRACT_TSIOLKOVSKY_ENERGY_V1} violated: vehicle mass {} below dry mass floor {}",
            self.state.m,
            self.dry_mass_floor()
        );
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Cumulative theoretical Tsiolkovsky `Δv = Σ Isp * g0 * ln(m0 / mf)` (m/s).
    #[must_use]
    pub fn tsiolkovsky_dv(&self) -> f64 {
        self.stage1_dv_ideal + self.stage2_dv_ideal
    }

    /// Current stage thrust (N), specific impulse (s), and drag area `Cd*A` (m^2).
    fn stage_params(&self) -> (f64, f64, f64) {
        match self.stage {
            FlightStage::Stage1Burn => (STAGE1_THRUST_N, STAGE1_ISP_S, 5.2),
            FlightStage::Stage2Burn => (STAGE2_THRUST_N, STAGE2_ISP_S, 3.2),
            FlightStage::OrbitCoast => (0.0, STAGE2_ISP_S, 2.0),
        }
    }

    /// Pitch angle from horizontal (radians): `pi/2` = straight up, `0` = horizontal.
    fn pitch_rad(&self, y_m: f64) -> f64 {
        if self.scenario == RocketScenario::VacuumTsiolkovsky {
            return std::f64::consts::FRAC_PI_2;
        }
        let h_km = (y_m.max(0.0)) * 0.001;
        if h_km < 1.2 {
            std::f64::consts::FRAC_PI_2
        } else {
            let t = ((h_km - 1.2) / 115.0).clamp(0.0, 1.0);
            let turn = t.powf(0.68);
            std::f64::consts::FRAC_PI_2 * (1.0 - 0.92 * turn)
        }
    }

    fn derivatives(&self, s: State4, thrust: f64, mdot: f64, cd_a: f64) -> Deriv4 {
        let pitch = self.pitch_rad(s.y);
        let mass = s.m.max(1.0);
        let thrust_x = (thrust / mass) * pitch.cos();
        let thrust_y = (thrust / mass) * pitch.sin();

        let (drag_x, drag_y, grav_y) = if self.scenario == RocketScenario::VacuumTsiolkovsky {
            (0.0, 0.0, 0.0)
        } else {
            let rho = atmosphere_density(s.y);
            let v = s.vx.hypot(s.vy);
            let drag_acc = if v > 1e-6 {
                0.5 * rho * v * cd_a / mass
            } else {
                0.0
            };
            let r = EARTH_RADIUS_M + s.y.max(0.0);
            let g = G0 * (EARTH_RADIUS_M / r).powi(2);
            // Include centrifugal relief as horizontal orbital velocity builds.
            let cent = (s.vx * s.vx) / r;
            (-drag_acc * s.vx, -drag_acc * s.vy, -(g - cent))
        };

        Deriv4 {
            dx: s.vx,
            dy: s.vy,
            dvx: thrust_x + drag_x,
            dvy: thrust_y + drag_y + grav_y,
            dm: -mdot,
        }
    }

    /// Advance physics by `dt_s` seconds using RK4, splitting cleanly across stage burnout.
    pub fn step(&mut self, dt_s: f64) {
        if !dt_s.is_finite() || dt_s <= 0.0 {
            return;
        }
        let mut remaining = dt_s;
        for _ in 0..4 {
            if remaining <= 1e-9 {
                break;
            }
            remaining -= self.step_substage(remaining);
            self.check_stage_transition();
        }
        if self.should_loop_coast() {
            self.reset();
            return;
        }
        self.steps = self.steps.saturating_add(1);
        self.record_trail();
    }

    fn should_loop_coast(&self) -> bool {
        self.sim_time_s > 520.0 && self.scenario != RocketScenario::VacuumTsiolkovsky
    }

    fn step_substage(&mut self, remaining: f64) -> f64 {
        let (thrust, isp, cd_a) = self.stage_params();
        let mdot = if thrust > 0.0 {
            thrust / (isp * G0)
        } else {
            0.0
        };
        let burn_cap = self.stage_burn_cap(mdot, remaining);
        let sub_dt = remaining.min(burn_cap).max(0.0);
        if sub_dt > 0.0 {
            self.rk4_substep(sub_dt, thrust, mdot, cd_a);
        }
        sub_dt
    }

    fn stage_burn_cap(&self, mdot: f64, remaining: f64) -> f64 {
        if mdot <= 0.0 {
            return remaining;
        }
        match self.stage {
            FlightStage::Stage1Burn => self.stage1_prop_left / mdot,
            FlightStage::Stage2Burn => self.stage2_prop_left / mdot,
            FlightStage::OrbitCoast => remaining,
        }
    }

    fn rk4_substep(&mut self, dt: f64, thrust: f64, mdot: f64, cd_a: f64) {
        let s0 = self.state;
        let dry_floor = self.dry_mass_floor();
        let k1 = self.derivatives(s0, thrust, mdot, cd_a);
        let s1 = add_scaled(s0, k1, 0.5 * dt, dry_floor);
        let k2 = self.derivatives(s1, thrust, mdot, cd_a);
        let s2 = add_scaled(s0, k2, 0.5 * dt, dry_floor);
        let k3 = self.derivatives(s2, thrust, mdot, cd_a);
        let s3 = add_scaled(s0, k3, dt, dry_floor);
        let k4 = self.derivatives(s3, thrust, mdot, cd_a);

        let next = combine_rk4(s0, k1, k2, k3, k4, dt, dry_floor);
        if state_is_finite(next) {
            self.state = next;
        }

        // Independent RK4 quadrature of thrust acceleration ∫(T / m(t)) dt so enforce_contract()
        // cross-checks numerical thrust integration against analytical ve * ln(m0 / mf).
        let dv_rk4 = rk4_dv_quadrature(thrust, dt, [s0.m, s1.m, s2.m, s3.m]);
        self.record_stage_burn(dv_rk4, (mdot * dt).max(0.0));
        self.enforce_contract();
        self.step_booster(dt);
        self.update_flight_telemetry();
        self.sim_time_s += dt;
    }

    fn record_stage_burn(&mut self, dv_rk4: f64, burned: f64) {
        match self.stage {
            FlightStage::Stage1Burn => {
                let ve = STAGE1_ISP_S * G0;
                self.dv_spent += dv_rk4;
                self.stage1_prop_left = (self.stage1_prop_left - burned).max(0.0);
                self.stage1_dv_ideal = ve * (self.stage1_start_mass / self.state.m).ln();
            }
            FlightStage::Stage2Burn => {
                let ve = STAGE2_ISP_S * G0;
                self.dv_spent += dv_rk4;
                self.stage2_prop_left = (self.stage2_prop_left - burned).max(0.0);
                self.stage2_dv_ideal = ve * (self.stage2_start_mass / self.state.m).ln();
            }
            FlightStage::OrbitCoast => {}
        }
    }

    fn step_booster(&mut self, dt: f64) {
        let Some((bx, by, bvx, bvy)) = self.booster.as_mut() else {
            return;
        };
        if self.scenario != RocketScenario::VacuumTsiolkovsky {
            let r = EARTH_RADIUS_M + (*by).max(0.0);
            let g = G0 * (EARTH_RADIUS_M / r).powi(2);
            *bvy -= g * dt;
        }
        *bx += *bvx * dt;
        *by = (*by + *bvy * dt).max(0.0);
    }

    fn update_flight_telemetry(&mut self) {
        let rho = if self.scenario == RocketScenario::VacuumTsiolkovsky {
            0.0
        } else {
            atmosphere_density(self.state.y)
        };
        let v2 = self.state.vx * self.state.vx + self.state.vy * self.state.vy;
        self.dynamic_pressure_pa = 0.5 * rho * v2;
        self.max_q_pa = self.max_q_pa.max(self.dynamic_pressure_pa);
        if self.is_orbit_insertion_reached() {
            self.orbit_inserted = true;
        }
    }

    fn is_orbit_insertion_reached(&self) -> bool {
        let r = EARTH_RADIUS_M + self.state.y.max(0.0);
        let v_circ = (EARTH_MU / r).sqrt();
        self.scenario == RocketScenario::LeoGravityTurn
            && self.state.y >= 160_000.0
            && self.state.vx >= 0.85 * v_circ
            && self.specific_energy_j_per_kg() < 0.0
    }

    fn check_stage_transition(&mut self) {
        match self.stage {
            FlightStage::Stage1Burn if self.stage1_prop_left <= 1e-6 => self.finish_stage1(),
            FlightStage::Stage2Burn if self.stage2_prop_left <= 1e-6 => {
                self.state.m = STAGE2_DRY_KG;
                self.stage = FlightStage::OrbitCoast;
            }
            _ => {}
        }
        self.enforce_contract();
    }

    fn finish_stage1(&mut self) {
        if self.scenario == RocketScenario::Suborbital1Stage {
            self.state.m = STAGE1_DRY_KG;
            self.stage = FlightStage::OrbitCoast;
            return;
        }
        // Stage separation: drop Stage-1 dry mass cleanly.
        self.booster = Some((
            self.state.x,
            self.state.y,
            self.state.vx * 0.94,
            self.state.vy * 0.92,
        ));
        self.state.m = STAGE2_DRY_KG + self.stage2_prop_left;
        self.stage2_start_mass = self.state.m;
        self.stage = FlightStage::Stage2Burn;
    }

    fn record_trail(&mut self) {
        if !self.steps.is_multiple_of(2) {
            return;
        }
        if self.trail.len() >= MAX_TRAIL_POINTS {
            self.trail.remove(0);
        }
        self.trail.push((
            self.state.x,
            self.state.y,
            self.stage != FlightStage::Stage1Burn,
        ));
    }

    /// Advance animation frame (time-accelerated 12x * speed for crisp orbital ascent).
    pub fn advance_frame_scaled(&mut self, dt_sec: f32, speed: f32) {
        let clamped = f64::from(dt_sec.clamp(0.0, 0.05));
        let sp = f64::from(speed.clamp(0.25, 4.0));
        if clamped <= 0.0 {
            return;
        }
        let sim_dt = clamped * 12.0 * sp;
        let substeps = (4.0 * sp).ceil().max(1.0) as u32;
        let h = sim_dt / f64::from(substeps);
        for _ in 0..substeps {
            self.step(h);
        }
    }

    /// Advance animation frame at nominal 1x speed.
    pub fn advance_frame(&mut self, dt_sec: f32) {
        self.advance_frame_scaled(dt_sec, 1.0);
    }

    /// Format `[data-sim-invariant]` readout (contract, stage, delta-v spent, specific energy).
    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let dv = self.dv_spent * 0.001;
        let e_mj = self.specific_energy_j_per_kg() * 1e-6;
        let stage_tag = match self.stage {
            FlightStage::Stage1Burn => "STG-1",
            FlightStage::Stage2Burn => "STG-2",
            FlightStage::OrbitCoast if self.orbit_inserted => "LEO ORBIT",
            FlightStage::OrbitCoast => "COAST",
        };
        format!("{CONTRACT_TSIOLKOVSKY_ENERGY_V1} OK · {stage_tag} · Δv {dv:.3} km/s · E {e_mj:.2} MJ/kg")
    }

    /// Format `[data-sim-metric]` readout (altitude, velocity, dynamic pressure, Max-Q).
    #[must_use]
    pub fn metric_readout(&self) -> String {
        let alt_km = self.state.y * 0.001;
        let vel_mps = self.speed_mps();
        let q_kpa = self.dynamic_pressure_pa * 0.001;
        let max_q_kpa = self.max_q_pa * 0.001;
        format!(
            "Alt {alt_km:.1} km · Vel {vel_mps:.0} m/s · Q {q_kpa:.1} kPa (Max-Q {max_q_kpa:.1})"
        )
    }

    /// Emit 3D geometry for WebGL2 rendering.
    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 7.5;

        // 1. Starfield.
        for &s in &self.stars {
            batch.push_point(s, CYAN, 0.45);
        }

        // 2. Curved 3D Earth horizon dome.
        push_earth_horizon(batch);

        // 3. Rocket trajectory arc.
        for pair in self.trail.windows(2) {
            let a = world_pos(pair[0].0, pair[0].1);
            let b = world_pos(pair[1].0, pair[1].1);
            let color = if pair[1].2 { CYAN } else { EMERALD };
            batch.push_line(a, b, color, 0.90);
        }

        // 4. Rocket vehicle + exhaust plume.
        let pos = world_pos(self.state.x, self.state.y);
        let pitch = self.pitch_rad(self.state.y) as f32;
        let dir = Vec3::new(pitch.cos(), pitch.sin(), 0.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
        push_rocket_mesh(batch, pos, dir, self.stage == FlightStage::Stage1Burn);

        if self.stage != FlightStage::OrbitCoast {
            for k in 1..=7 {
                let t = k as f32 * 0.045;
                let p = pos.minus(dir.scale(0.11 + t));
                let alpha = (1.0 - t * 2.4).clamp(0.15, 0.95);
                batch.push_point(p, AMBER, alpha);
            }
        }

        // 5. Separated Stage-1 booster coasting behind.
        if let Some((bx, by, _, _)) = self.booster {
            let bpos = world_pos(bx, by);
            let bdir = Vec3::new(0.7, 0.5, 0.2).normalize_or(Vec3::new(0.0, 1.0, 0.0));
            push_booster_mesh(batch, bpos, bdir);
        }
    }
}

#[must_use]
pub fn initial_total_mass() -> f64 {
    STAGE1_DRY_KG + STAGE1_PROP_KG + STAGE2_DRY_KG + STAGE2_PROP_KG
}

#[must_use]
pub fn atmosphere_density(alt_m: f64) -> f64 {
    if alt_m > 120_000.0 {
        0.0
    } else {
        RHO0 * (-alt_m.max(0.0) / SCALE_HEIGHT_M).exp()
    }
}

fn add_scaled(s: State4, d: Deriv4, h: f64, dry_floor: f64) -> State4 {
    State4 {
        x: s.x + d.dx * h,
        y: s.y + d.dy * h,
        vx: s.vx + d.dvx * h,
        vy: s.vy + d.dvy * h,
        m: (s.m + d.dm * h).max(dry_floor),
    }
}

fn combine_rk4(
    s0: State4,
    k1: Deriv4,
    k2: Deriv4,
    k3: Deriv4,
    k4: Deriv4,
    dt: f64,
    dry_floor: f64,
) -> State4 {
    let w = dt / 6.0;
    State4 {
        x: s0.x + w * (k1.dx + 2.0 * k2.dx + 2.0 * k3.dx + k4.dx),
        y: (s0.y + w * (k1.dy + 2.0 * k2.dy + 2.0 * k3.dy + k4.dy)).max(0.0),
        vx: s0.vx + w * (k1.dvx + 2.0 * k2.dvx + 2.0 * k3.dvx + k4.dvx),
        vy: s0.vy + w * (k1.dvy + 2.0 * k2.dvy + 2.0 * k3.dvy + k4.dvy),
        m: (s0.m + w * (k1.dm + 2.0 * k2.dm + 2.0 * k3.dm + k4.dm)).max(dry_floor),
    }
}

fn state_is_finite(s: State4) -> bool {
    [s.x, s.y, s.vx, s.vy, s.m].into_iter().all(f64::is_finite)
}

fn rk4_dv_quadrature(thrust: f64, dt: f64, masses: [f64; 4]) -> f64 {
    if thrust <= 0.0 {
        return 0.0;
    }
    let [m0, m1, m2, m3] = masses;
    let a1 = thrust / m0.max(1.0);
    let a2 = thrust / m1.max(1.0);
    let a3 = thrust / m2.max(1.0);
    let a4 = thrust / m3.max(1.0);
    (dt / 6.0) * (a1 + 2.0 * a2 + 2.0 * a3 + a4)
}

/// Map physical `(downrange_m, altitude_m)` into normalized 3D view coordinates over the curved Earth.
fn world_pos(downrange_m: f64, altitude_m: f64) -> Vec3 {
    let earth_r_vis = 6.0_f32;
    let theta = (downrange_m as f32 / 900_000.0).clamp(-1.2, 1.2) - 0.35;
    let h_vis = (altitude_m as f32 / 140_000.0).clamp(0.0, 2.2);
    let r = earth_r_vis + h_vis;
    Vec3::new(r * theta.sin(), r * theta.cos() - earth_r_vis, 0.0)
}

fn push_earth_horizon(batch: &mut SceneBatch) {
    let r = 6.0_f32;
    let lat_steps = 10;
    let lon_steps = 20;

    for i in 0..=lat_steps {
        let lat = -0.45 + (i as f32 / lat_steps as f32) * 0.90;
        let alpha = if i == 0 || i == lat_steps { 0.25 } else { 0.42 };
        for j in 0..lon_steps {
            let lon0 = -0.60 + (j as f32 / lon_steps as f32) * 1.20;
            let lon1 = -0.60 + ((j + 1) as f32 / lon_steps as f32) * 1.20;
            batch.push_line(
                sphere_pt(r, lat, lon0),
                sphere_pt(r, lat, lon1),
                CYAN,
                alpha,
            );
        }
    }

    for j in 0..=lon_steps {
        let lon = -0.60 + (j as f32 / lon_steps as f32) * 1.20;
        for i in 0..lat_steps {
            let lat0 = -0.45 + (i as f32 / lat_steps as f32) * 0.90;
            let lat1 = -0.45 + ((i + 1) as f32 / lat_steps as f32) * 0.90;
            batch.push_line(sphere_pt(r, lat0, lon), sphere_pt(r, lat1, lon), CYAN, 0.32);
        }
    }

    // Glowing atmosphere limb arc along the z=0 plane.
    let limb_r = r + 0.14;
    for j in 0..32 {
        let a0 = -0.62 + (j as f32 / 32.0) * 1.24;
        let a1 = -0.62 + ((j + 1) as f32 / 32.0) * 1.24;
        let p0 = Vec3::new(limb_r * a0.sin(), limb_r * a0.cos() - r, 0.0);
        let p1 = Vec3::new(limb_r * a1.sin(), limb_r * a1.cos() - r, 0.0);
        batch.push_line(p0, p1, EMERALD, 0.55);
    }
}

fn sphere_pt(r: f32, lat: f32, lon: f32) -> Vec3 {
    let cl = lat.cos();
    Vec3::new(r * cl * lon.sin(), r * cl * lon.cos() - r, r * lat.sin())
}

fn push_rocket_mesh(batch: &mut SceneBatch, pos: Vec3, dir: Vec3, has_stage1: bool) {
    let side = Vec3::new(-dir.y, dir.x, 0.0).normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let depth = Vec3::new(0.0, 0.0, 1.0);
    let len = if has_stage1 { 0.22 } else { 0.14 };
    let w = 0.042;

    let nose = pos.plus(dir.scale(len));
    let tail = pos.minus(dir.scale(len * 0.6));
    let fl = tail.plus(side.scale(w));
    let fr = tail.minus(side.scale(w));
    let fu = tail.plus(depth.scale(w));
    let fd = tail.minus(depth.scale(w));

    batch.push_tri(nose, fl, fr, CYAN, 1.0);
    batch.push_tri(nose, fu, fd, [0.90, 0.96, 1.0], 1.0);
    // Glowing engine bell at tail.
    batch.push_point(tail, AMBER, 1.0);
}

fn push_booster_mesh(batch: &mut SceneBatch, pos: Vec3, dir: Vec3) {
    let side = Vec3::new(-dir.y, dir.x, 0.0).normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let head = pos.plus(dir.scale(0.10));
    let tail = pos.minus(dir.scale(0.10));
    batch.push_tri(
        head,
        tail.plus(side.scale(0.03)),
        tail.minus(side.scale(0.03)),
        AMBER,
        0.75,
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mass_decreases_monotonically_during_stage1_and_stage2_burn() {
        let mut sim = RocketSim::new(RocketScenario::LeoGravityTurn);
        let mut prev_mass = sim.mass_kg();
        let mut saw_stage2 = false;

        for _ in 0..600 {
            sim.step(0.5);
            let m = sim.mass_kg();
            assert!(
                m <= prev_mass + 1e-9,
                "mass must decrease monotonically: prev={prev_mass}, now={m}"
            );
            assert!(m.is_finite());
            if sim.stage() == FlightStage::Stage2Burn {
                saw_stage2 = true;
            }
            prev_mass = m;
        }
        assert!(saw_stage2, "rocket should reach stage 2 burn");
    }

    #[test]
    fn stage_separation_drops_dry_mass_cleanly() {
        let mut sim = RocketSim::new(RocketScenario::LeoGravityTurn);
        let mut mass_before_sep = sim.mass_kg();
        let mut separated = false;

        for _ in 0..500 {
            let prev_stage = sim.stage();
            let prev_m = sim.mass_kg();
            sim.step(0.5);
            if prev_stage == FlightStage::Stage1Burn && sim.stage() == FlightStage::Stage2Burn {
                mass_before_sep = prev_m;
                separated = true;
                break;
            }
        }
        assert!(separated, "stage 1 separation must occur");
        let drop = mass_before_sep - sim.mass_kg();
        assert!(
            drop >= STAGE1_DRY_KG - 1e-3,
            "stage separation must drop at least STAGE1_DRY_KG ({STAGE1_DRY_KG}), dropped {drop}"
        );
        assert!(
            sim.mass_kg() <= STAGE2_DRY_KG + STAGE2_PROP_KG + 1e-6,
            "post-separation mass must not exceed stage 2 wet mass"
        );
    }

    #[test]
    fn vacuum_rk4_delta_v_matches_tsiolkovsky_to_1e4() {
        let mut sim = RocketSim::new(RocketScenario::VacuumTsiolkovsky);
        // Integrate through full Stage-1 and Stage-2 burn to OrbitCoast.
        for _ in 0..2400 {
            sim.step(0.25);
            if sim.stage() == FlightStage::OrbitCoast {
                break;
            }
        }
        assert_eq!(sim.stage(), FlightStage::OrbitCoast);

        let expected_s1 = STAGE1_ISP_S
            * G0
            * (initial_total_mass() / (initial_total_mass() - STAGE1_PROP_KG)).ln();
        let expected_s2 =
            STAGE2_ISP_S * G0 * ((STAGE2_DRY_KG + STAGE2_PROP_KG) / STAGE2_DRY_KG).ln();
        let expected_dv = expected_s1 + expected_s2;

        let actual_dv = sim.speed_mps();
        let rel_err = (actual_dv - expected_dv).abs() / expected_dv;
        assert!(
            rel_err < 1e-4,
            "RK4 vacuum Δv ({actual_dv:.6}) must match Tsiolkovsky ({expected_dv:.6}) within 1e-4, rel_err={rel_err:.3e}"
        );
        assert!(
            (sim.tsiolkovsky_dv() - expected_dv).abs() / expected_dv < 1e-6,
            "tracked Tsiolkovsky Δv must match analytical formula"
        );
        assert!(
            (sim.dv_spent_mps() - actual_dv).abs() / expected_dv < 1e-4,
            "RK4 dv_spent must match integrated vacuum speed"
        );
    }

    #[test]
    fn atmospheric_ascent_records_positive_finite_max_q_and_suborbital_preset() {
        let mut sim = RocketSim::new(RocketScenario::Suborbital1Stage);
        for _ in 0..400 {
            sim.step(0.5);
        }
        assert!(sim.max_q_pa().is_finite() && sim.max_q_pa() > 1_000.0);
        assert!(sim.dynamic_pressure_pa().is_finite());
        assert_eq!(sim.stage(), FlightStage::OrbitCoast);
        assert!(
            !sim.orbit_inserted(),
            "1-stage suborbital must not insert into LEO"
        );
        assert!(sim.invariant_readout().contains("COAST"));
        assert!(sim.specific_energy_j_per_kg().is_finite());
        let dv_err = (sim.dv_spent_mps() - sim.tsiolkovsky_dv()).abs();
        assert!(dv_err <= TSIOLKOVSKY_TOL * sim.tsiolkovsky_dv().max(1.0));
        let mut batch = SceneBatch::new();
        sim.build_scene(&mut batch);
        assert_ne!(batch.lines.len(), 0);
        assert_ne!(batch.triangles.len(), 0);
    }

    #[test]
    fn speed_multiplier_scales_sim_time_proportionally_across_025x_to_4x() {
        let mut s_quarter = RocketSim::new(RocketScenario::LeoGravityTurn);
        let mut s_one = RocketSim::new(RocketScenario::LeoGravityTurn);
        let mut s_four = RocketSim::new(RocketScenario::LeoGravityTurn);
        s_quarter.advance_frame_scaled(1.0 / 60.0, 0.25);
        s_one.advance_frame_scaled(1.0 / 60.0, 1.0);
        s_four.advance_frame_scaled(1.0 / 60.0, 4.0);
        assert!((s_quarter.sim_time_s() * 4.0 - s_one.sim_time_s()).abs() < 1e-6);
        assert!((s_four.sim_time_s() - s_one.sim_time_s() * 4.0).abs() < 1e-6);
    }

    #[test]
    #[should_panic(expected = "staged-rocket-tsiolkovsky-energy-v1 violated")]
    fn runtime_contract_panics_when_dv_accounting_is_corrupted() {
        let mut sim = RocketSim::new(RocketScenario::LeoGravityTurn);
        sim.step(0.5);
        sim.dv_spent += 50.0;
        sim.enforce_contract();
    }

    #[test]
    fn two_stage_leo_inserts_into_orbit_and_formats_all_readouts() {
        let mut sim = RocketSim::new(RocketScenario::LeoGravityTurn);
        for _ in 0..920 {
            sim.step(0.5);
        }
        assert_eq!(sim.stage(), FlightStage::OrbitCoast);
        assert!(
            sim.orbit_inserted(),
            "2-stage LEO must achieve orbit insertion (alt={:.1} km, vel={:.1} m/s)",
            sim.altitude_m() * 0.001,
            sim.speed_mps()
        );
        let inv = sim.invariant_readout();
        let met = sim.metric_readout();
        assert!(
            inv.contains(CONTRACT_TSIOLKOVSKY_ENERGY_V1)
                && inv.contains("Δv")
                && inv.contains("MJ/kg")
        );
        assert!(met.contains("Alt") && met.contains("Vel") && met.contains("Max-Q"));
    }
}
