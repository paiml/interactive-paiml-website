//! 3D Boids Swarm Flocking inside a Wireframe Bounding Cube (`boids_swarm_3d`).
//!
//! Simulates 96 glowing 3D boids with Reynolds separation, alignment, and cohesion
//! rules plus a predator/attractor scenario toggle.

use crate::math::{Camera3D, SceneBatch, Vec3, Xorshift64, AMBER, CYAN, EMERALD};

/// Number of boids in the swarm.
pub const BOID_COUNT: usize = 96;
/// Half-extent `R` of the wireframe bounding cube `[-R, R]^3`.
pub const BOUND_R: f32 = 1.0;
/// Strict interior clamp limit so every coordinate stays strictly inside `(-R, R)`.
const BOUND_CLAMP: f32 = 0.992;
/// Minimum allowed boid speed.
pub const V_MIN: f32 = 0.35;
/// Maximum allowed boid speed.
pub const V_MAX: f32 = 1.45;

const NEIGHBOR_RADIUS: f32 = 0.42;
const SEPARATION_RADIUS: f32 = 0.16;

/// Scenario mode toggled via `[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoidsScenario {
    /// Pure Reynolds separation + alignment + cohesion.
    FreeFlock = 0,
    /// Orbiting Amber predator orb repels nearby boids.
    Predator = 1,
    /// Orbiting Emerald attractor orb draws the flock into a vortex.
    Attractor = 2,
}

impl BoidsScenario {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::FreeFlock => Self::Predator,
            Self::Predator => Self::Attractor,
            Self::Attractor => Self::FreeFlock,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::FreeFlock => "Free Flock",
            Self::Predator => "Predator Chase",
            Self::Attractor => "Attractor Vortex",
        }
    }
}

/// Single 3D boid agent.
#[derive(Clone, Copy, Debug)]
pub struct Boid {
    pub pos: Vec3,
    pub vel: Vec3,
    pub prev_pos: Vec3,
}

/// Pure-Rust 3D Boids swarm simulator.
pub struct BoidsSim {
    pub camera: Camera3D,
    scenario: BoidsScenario,
    boids: Vec<Boid>,
    scratch_acc: Vec<Vec3>,
    agent_pos: Vec3,
    sim_time: f32,
    steps: u64,
    avg_speed: f32,
    polarization: f32,
}

impl BoidsSim {
    /// Create a deterministically seeded 96-boid swarm inside `[-R, R]^3`.
    #[must_use]
    pub fn new(scenario: BoidsScenario) -> Self {
        let mut rng = Xorshift64::new(0xB01D_5960);
        let mut boids = Vec::with_capacity(BOID_COUNT);

        for _ in 0..BOID_COUNT {
            let pos = Vec3::new(
                rng.next_signed() * 0.72,
                rng.next_signed() * 0.72,
                rng.next_signed() * 0.72,
            );
            let dir = Vec3::new(rng.next_signed(), rng.next_signed(), rng.next_signed())
                .normalize_or(Vec3::new(1.0, 0.0, 0.0));
            let speed = V_MIN + rng.next_f32() * (V_MAX - V_MIN) * 0.6;
            let vel = dir.scale(speed);
            boids.push(Boid {
                pos,
                vel,
                prev_pos: pos.minus(vel.scale(0.02)),
            });
        }

        let mut sim = Self {
            camera: Camera3D::new(0.65, 0.35, 3.65, Vec3::default()),
            scenario,
            boids,
            scratch_acc: vec![Vec3::default(); BOID_COUNT],
            agent_pos: Vec3::new(0.45, 0.0, 0.0),
            sim_time: 0.0,
            steps: 0,
            avg_speed: 0.75,
            polarization: 0.0,
        };
        sim.recompute_metrics();
        sim
    }

    /// Reset swarm to initial deterministic formation.
    pub fn reset(&mut self) {
        let sc = self.scenario;
        let cam = self.camera.clone();
        *self = Self::new(sc);
        self.camera = cam;
    }

    /// Cycle Free Flock -> Predator -> Attractor.
    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
    }

    #[must_use]
    pub const fn scenario(&self) -> BoidsScenario {
        self.scenario
    }

    #[must_use]
    pub fn boids(&self) -> &[Boid] {
        &self.boids
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    /// Advance swarm by `dt_sec` seconds (zero heap allocation).
    pub fn step(&mut self, dt_sec: f32) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.001, 0.04);
        self.sim_time += dt;
        self.agent_pos = Vec3::new(
            (self.sim_time * 0.85).cos() * 0.52,
            (self.sim_time * 1.15).sin() * 0.36,
            (self.sim_time * 0.65).sin() * 0.52,
        );

        let n = self.boids.len();
        for i in 0..n {
            self.scratch_acc[i] = self.compute_steering(i);
        }

        for i in 0..n {
            let b = &mut self.boids[i];
            b.prev_pos = b.pos;
            let raw_vel = b.vel.plus(self.scratch_acc[i].scale(dt));
            b.vel = clamp_speed(raw_vel);
            let next_pos = b.pos.plus(b.vel.scale(dt));
            let (clamped_pos, bounced_vel) = enforce_bounds(next_pos, b.vel);
            b.pos = clamped_pos;
            b.vel = clamp_speed(bounced_vel);
        }

        self.steps = self.steps.saturating_add(1);
        self.recompute_metrics();
    }

    fn compute_steering(&self, idx: usize) -> Vec3 {
        let me = self.boids[idx];
        let mut sep = Vec3::default();
        let mut align = Vec3::default();
        let mut coh = Vec3::default();
        let mut neighbors = 0_u32;

        let nr2 = NEIGHBOR_RADIUS * NEIGHBOR_RADIUS;
        let sr2 = SEPARATION_RADIUS * SEPARATION_RADIUS;

        for (j, other) in self.boids.iter().enumerate() {
            if j == idx {
                continue;
            }
            let diff = me.pos.minus(other.pos);
            let d2 = diff.len_sq();
            if d2 < nr2 && d2 > 1e-8 {
                neighbors += 1;
                align = align.plus(other.vel);
                coh = coh.plus(other.pos);
                if d2 < sr2 {
                    sep = sep.plus(diff.scale(1.0 / d2.sqrt().max(0.02)));
                }
            }
        }

        let mut acc = soft_wall_force(me.pos);
        if neighbors > 0 {
            let inv = 1.0 / (neighbors as f32);
            let align_steer = align.scale(inv).minus(me.vel).scale(1.35);
            let coh_steer = coh.scale(inv).minus(me.pos).scale(1.15);
            acc = acc.plus(sep.scale(1.65)).plus(align_steer).plus(coh_steer);
        }

        acc = acc.plus(self.scenario_force(me.pos));
        if acc.is_finite() {
            acc
        } else {
            Vec3::default()
        }
    }

    fn scenario_force(&self, pos: Vec3) -> Vec3 {
        match self.scenario {
            BoidsScenario::FreeFlock => Vec3::default(),
            BoidsScenario::Predator => {
                let away = pos.minus(self.agent_pos);
                let d = away.len();
                if d < 0.65 && d > 1e-4 {
                    away.scale(3.6 / (d * d + 0.08))
                } else {
                    Vec3::default()
                }
            }
            BoidsScenario::Attractor => {
                let toward = self.agent_pos.minus(pos);
                let d = toward.len();
                if d > 1e-4 {
                    let pull = toward.scale(1.85 / (d + 0.25));
                    let swirl = Vec3::new(-toward.z, 0.15 * toward.y, toward.x).scale(1.1);
                    pull.plus(swirl)
                } else {
                    Vec3::default()
                }
            }
        }
    }

    fn recompute_metrics(&mut self) {
        let mut speed_sum = 0.0_f32;
        let mut dir_sum = Vec3::default();
        for b in &self.boids {
            let s = b.vel.len();
            speed_sum += s;
            if s > 1e-6 {
                dir_sum = dir_sum.plus(b.vel.scale(1.0 / s));
            }
        }
        let inv = 1.0 / (self.boids.len().max(1) as f32);
        self.avg_speed = speed_sum * inv;
        self.polarization = (dir_sum.len() * inv).clamp(0.0, 1.0);
    }

    /// Format `[data-sim-invariant]` readout.
    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!(
            "{} · |x|<1 v∈[{V_MIN:.2},{V_MAX:.2}]",
            self.scenario.label()
        )
    }

    /// Format `[data-sim-metric]` readout.
    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "{BOID_COUNT} boids · v̄ {:.2} · align {:.0}%",
            self.avg_speed,
            self.polarization * 100.0
        )
    }

    /// Emit 3D wireframe bounding cube, 96 directional boids, trails, and scenario orb.
    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 6.5;

        push_wireframe_cube(batch, BOUND_R);

        for b in &self.boids {
            let speed = b.vel.len();
            let t = ((speed - V_MIN) / (V_MAX - V_MIN)).clamp(0.0, 1.0);
            let color = [
                CYAN[0] * (1.0 - t) + EMERALD[0] * t,
                CYAN[1] * (1.0 - t) + EMERALD[1] * t,
                CYAN[2] * (1.0 - t) + EMERALD[2] * t,
            ];
            let dir = b.vel.normalize_or(Vec3::new(1.0, 0.0, 0.0));
            let up = if dir.y.abs() < 0.9 {
                Vec3::new(0.0, 1.0, 0.0)
            } else {
                Vec3::new(1.0, 0.0, 0.0)
            };
            let side = dir.cross(up).normalize_or(Vec3::new(0.0, 0.0, 1.0));

            let tip = b.pos.plus(dir.scale(0.055));
            let base = b.pos.minus(dir.scale(0.035));
            let left = base.plus(side.scale(0.024));
            let right = base.minus(side.scale(0.024));

            batch.push_tri(tip, left, right, color, 0.95);
            batch.push_line(b.pos, b.pos.minus(dir.scale(0.095)), color, 0.42);
            batch.push_point(b.pos, color, 0.72);
        }

        if self.scenario != BoidsScenario::FreeFlock {
            let orb_color = if self.scenario == BoidsScenario::Predator {
                AMBER
            } else {
                EMERALD
            };
            push_octahedron(batch, self.agent_pos, 0.09, orb_color);
            batch.push_point(self.agent_pos, orb_color, 1.0);
        }
    }
}

fn clamp_speed(v: Vec3) -> Vec3 {
    if !v.is_finite() {
        return Vec3::new(V_MIN * 1.001, 0.0, 0.0);
    }
    let s = v.len();
    if s < 1e-6 {
        Vec3::new(V_MIN * 1.001, 0.0, 0.0)
    } else if s < V_MIN {
        v.scale((V_MIN * 1.0005) / s)
    } else if s > V_MAX {
        v.scale((V_MAX * 0.9995) / s)
    } else {
        v
    }
}

fn soft_wall_force(p: Vec3) -> Vec3 {
    let margin = 0.76;
    let k = 6.5;
    let fx = wall_axis(p.x, margin, k);
    let fy = wall_axis(p.y, margin, k);
    let fz = wall_axis(p.z, margin, k);
    Vec3::new(fx, fy, fz)
}

fn wall_axis(coord: f32, margin: f32, k: f32) -> f32 {
    if coord > margin {
        -k * (coord - margin)
    } else if coord < -margin {
        -k * (coord + margin)
    } else {
        0.0
    }
}

fn enforce_bounds(mut p: Vec3, mut v: Vec3) -> (Vec3, Vec3) {
    if !p.is_finite() {
        return (Vec3::default(), clamp_speed(v));
    }
    if p.x > BOUND_CLAMP {
        p.x = BOUND_CLAMP;
        v.x = -v.x.abs();
    } else if p.x < -BOUND_CLAMP {
        p.x = -BOUND_CLAMP;
        v.x = v.x.abs();
    }
    if p.y > BOUND_CLAMP {
        p.y = BOUND_CLAMP;
        v.y = -v.y.abs();
    } else if p.y < -BOUND_CLAMP {
        p.y = -BOUND_CLAMP;
        v.y = v.y.abs();
    }
    if p.z > BOUND_CLAMP {
        p.z = BOUND_CLAMP;
        v.z = -v.z.abs();
    } else if p.z < -BOUND_CLAMP {
        p.z = -BOUND_CLAMP;
        v.z = v.z.abs();
    }
    (p, v)
}

fn push_wireframe_cube(batch: &mut SceneBatch, r: f32) {
    let corners = [
        Vec3::new(-r, -r, -r),
        Vec3::new(r, -r, -r),
        Vec3::new(r, r, -r),
        Vec3::new(-r, r, -r),
        Vec3::new(-r, -r, r),
        Vec3::new(r, -r, r),
        Vec3::new(r, r, r),
        Vec3::new(-r, r, r),
    ];
    let edges = [
        (0, 1),
        (1, 2),
        (2, 3),
        (3, 0),
        (4, 5),
        (5, 6),
        (6, 7),
        (7, 4),
        (0, 4),
        (1, 5),
        (2, 6),
        (3, 7),
    ];
    for (a, b) in edges {
        batch.push_line(corners[a], corners[b], CYAN, 0.42);
    }
    for c in corners {
        batch.push_point(c, CYAN, 0.55);
    }
}

fn push_octahedron(batch: &mut SceneBatch, c: Vec3, r: f32, color: [f32; 3]) {
    let pts = [
        c.plus(Vec3::new(r, 0.0, 0.0)),
        c.plus(Vec3::new(-r, 0.0, 0.0)),
        c.plus(Vec3::new(0.0, r, 0.0)),
        c.plus(Vec3::new(0.0, -r, 0.0)),
        c.plus(Vec3::new(0.0, 0.0, r)),
        c.plus(Vec3::new(0.0, 0.0, -r)),
    ];
    let edges = [
        (0, 2),
        (0, 3),
        (0, 4),
        (0, 5),
        (1, 2),
        (1, 3),
        (1, 4),
        (1, 5),
        (2, 4),
        (4, 3),
        (3, 5),
        (5, 2),
    ];
    for (a, b) in edges {
        batch.push_line(pts[a], pts[b], color, 0.90);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boids_stay_strictly_inside_bounding_cube_and_speed_range() {
        for scenario in [
            BoidsScenario::FreeFlock,
            BoidsScenario::Predator,
            BoidsScenario::Attractor,
        ] {
            let mut sim = BoidsSim::new(scenario);
            assert_eq!(sim.boids().len(), BOID_COUNT);
            for _ in 0..240 {
                sim.step(1.0 / 60.0);
                for b in sim.boids() {
                    assert!(b.pos.is_finite() && b.vel.is_finite());
                    assert!(
                        b.pos.x.abs() < BOUND_R
                            && b.pos.y.abs() < BOUND_R
                            && b.pos.z.abs() < BOUND_R,
                        "boid escaped bounding cube in {scenario:?}: {:?}",
                        b.pos
                    );
                    let speed = b.vel.len();
                    assert!(
                        (V_MIN..=V_MAX).contains(&speed),
                        "boid speed {speed} out of [{V_MIN}, {V_MAX}] in {scenario:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn boids_scene_batch_contains_wireframe_and_agents() {
        let mut sim = BoidsSim::new(BoidsScenario::Predator);
        sim.step(0.016);
        let mut batch = SceneBatch::new();
        sim.build_scene(&mut batch);
        assert_eq!(
            batch.triangles.len(),
            BOID_COUNT * 3 * crate::math::VERTEX_FLOATS
        );
        assert_ne!(batch.lines.len(), 0);
    }
}

#[cfg(test)]
mod clamp_speed_threshold_pins {
    use super::*;

    fn assert_vec_near(actual: Vec3, expected: [f32; 3]) {
        assert!((actual.x - expected[0]).abs() < 1e-5, "x: {actual:?}");
        assert!((actual.y - expected[1]).abs() < 1e-5, "y: {actual:?}");
        assert!((actual.z - expected[2]).abs() < 1e-5, "z: {actual:?}");
    }

    #[test]
    fn clamp_speed_pins_max_min_and_tiny_length_thresholds() {
        // V_MAX 1.45: 1.52 is 4.8% above (scaled to 1.45 * 0.9995), 1.38 is 4.8% below (kept).
        assert_vec_near(
            clamp_speed(Vec3::new(0.0, 1.52, 0.0)),
            [0.0, 1.449_275, 0.0],
        );
        assert_vec_near(clamp_speed(Vec3::new(0.0, 1.38, 0.0)), [0.0, 1.38, 0.0]);
        // V_MIN 0.35: 0.3325 is 5% below (scaled to 0.35 * 1.0005), 0.3675 is 5% above (kept).
        assert_vec_near(
            clamp_speed(Vec3::new(0.0, 0.3325, 0.0)),
            [0.0, 0.350_175, 0.0],
        );
        assert_vec_near(clamp_speed(Vec3::new(0.0, 0.3675, 0.0)), [0.0, 0.3675, 0.0]);
        // 1e-6 guard: 9.5e-7 is 5% below (fallback 0.35 * 1.001), 1.05e-6 is 5% above (scaled).
        assert_vec_near(
            clamp_speed(Vec3::new(9.5e-7, 0.0, 0.0)),
            [0.350_350, 0.0, 0.0],
        );
        assert_vec_near(
            clamp_speed(Vec3::new(1.05e-6, 0.0, 0.0)),
            [0.350_175, 0.0, 0.0],
        );
        // Length 2.0 is above V_MAX: scale 1.449275 / 2 = 0.7246375 on both components.
        assert_vec_near(
            clamp_speed(Vec3::new(1.2, 1.6, 0.0)),
            [0.869_565, 1.159_420, 0.0],
        );
    }
}

#[cfg(test)]
mod wall_axis_threshold_pins {
    use super::*;

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-5,
            "got {actual}, want {expected}"
        );
    }

    #[test]
    fn wall_axis_pins_soft_wall_force_and_margin_thresholds() {
        // Above the wall: -6.5 * (1.2 - 0.76) = -2.86.
        assert_near(wall_axis(1.2, 0.76, 6.5), -2.86);
        // Below the wall: -6.5 * (-0.9 + 0.76) = 0.91.
        assert_near(wall_axis(-0.9, 0.76, 6.5), 0.91);
        // Inside the wall: no force.
        assert_near(wall_axis(0.5, 0.76, 6.5), 0.0);
        // Upper threshold 0.76: 0.79 is 3.9% above (pushed), 0.73 is 3.9% below (free).
        assert_near(wall_axis(0.79, 0.76, 6.5), -0.195);
        assert_near(wall_axis(0.73, 0.76, 6.5), 0.0);
        // Lower threshold -0.76: -0.79 is 3.9% beyond (pushed), -0.73 is inside (free).
        assert_near(wall_axis(-0.79, 0.76, 6.5), 0.195);
        assert_near(wall_axis(-0.73, 0.76, 6.5), 0.0);
    }
}

#[cfg(test)]
mod enforce_bounds_wall_clamp_pins {
    use super::*;

    fn assert_near(actual: f32, expected: f32) {
        assert!(
            (actual - expected).abs() < 1e-6,
            "got {actual}, want {expected}"
        );
    }

    #[test]
    fn enforce_bounds_pins_x_wall_clamp_at_bound_clamp() {
        // 0.95 is 4.2% below BOUND_CLAMP 0.992: no clamp, velocity kept.
        let (pos, vel) = enforce_bounds(Vec3::new(0.95, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0));
        assert_near(pos.x, 0.95);
        assert_near(vel.x, 0.5);
        // 1.03 is 3.8% above BOUND_CLAMP: clamped to 0.992, velocity flipped to -0.5.
        let (pos, vel) = enforce_bounds(Vec3::new(1.03, 0.0, 0.0), Vec3::new(0.5, 0.0, 0.0));
        assert_near(pos.x, 0.992);
        assert_near(vel.x, -0.5);
        // -1.03 is 3.8% below -BOUND_CLAMP: clamped to -0.992, velocity flipped to 0.5.
        let (pos, vel) = enforce_bounds(Vec3::new(-1.03, 0.0, 0.0), Vec3::new(-0.5, 0.0, 0.0));
        assert_near(pos.x, -0.992);
        assert_near(vel.x, 0.5);
    }
}
