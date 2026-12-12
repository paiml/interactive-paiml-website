//! 3D WebGL2 Rigid-Body Restitution + Magnus Spin Ball (`bouncing_ball_3d`).
//!
//! Uses `f64` Velocity-Verlet + exact Rodrigues Magnus spin rotation (`a_M = c_M (omega x v)`),
//! exact quadratic-gravity TOI contact backtracking, and Coulomb tangential spin-impulse coupling
//! so total mechanical energy `E = K_trans + K_rot + U_g` satisfies monotone decay.

use crate::math::{Camera3D, Quat, SceneBatch, Vec3, AMBER, CORAL, CYAN, EMERALD, IVORY};

/// Arena half-extents in `x` and `z` (meters).
pub const ARENA_HALF_XZ: f64 = 1.15;
/// Arena ceiling height (meters).
pub const ARENA_HEIGHT: f64 = 2.05;
/// Rigid sphere radius (meters).
pub const BALL_RADIUS: f64 = 0.16;
const GRAVITY: f64 = 9.81;
const MASS: f64 = 1.0;
const INERTIA: f64 = 0.4 * MASS * BALL_RADIUS * BALL_RADIUS;
const MAGNUS_COEFF: f64 = 0.18;
const TRAIL_CAP: usize = 128;

/// Restitution & Magnus scenario toggled via `button[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BounceScenario {
    /// Strong spin producing 3D Magnus lift curve + bounce spin exchange (`e = 0.85`).
    MagnusCurve = 0,
    /// Classic damped bounce cascade showing clear staircase energy decay (`e = 0.76`).
    DampedRestitution = 1,
    /// Near-elastic test bench (`e = 0.985`, zero drag) verifying minimal dissipation.
    NearElastic = 2,
}

impl BounceScenario {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::MagnusCurve => Self::DampedRestitution,
            Self::DampedRestitution => Self::NearElastic,
            Self::NearElastic => Self::MagnusCurve,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::MagnusCurve => "Magnus Curve",
            Self::DampedRestitution => "Damped Restitution",
            Self::NearElastic => "Near-Elastic",
        }
    }

    #[must_use]
    const fn params(self) -> (f64, f64, f64, f64) {
        // (restitution_e, friction_alpha, lin_drag, spin_drag)
        match self {
            Self::MagnusCurve => (0.85, 0.28, 0.04, 0.08),
            Self::DampedRestitution => (0.76, 0.35, 0.05, 0.12),
            Self::NearElastic => (0.985, 0.0, 0.0, 0.0),
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
struct DVec3 {
    x: f64,
    y: f64,
    z: f64,
}

impl DVec3 {
    const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z }
    }

    fn plus(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    fn minus(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    fn scale(self, s: f64) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    fn dot(self, o: Self) -> f64 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    fn len_sq(self) -> f64 {
        self.dot(self)
    }

    fn len(self) -> f64 {
        self.len_sq().sqrt()
    }

    fn to_vec3(self) -> Vec3 {
        Vec3::new(self.x as f32, self.y as f32, self.z as f32)
    }
}

/// Pure-Rust 3D rigid-body bouncing ball with Magnus spin and monotone energy decay.
pub struct BounceBallSim {
    pub camera: Camera3D,
    scenario: BounceScenario,
    pos: DVec3,
    vel: DVec3,
    omega: DVec3,
    rot: Quat,
    initial_energy_j: f64,
    energy_j: f64,
    max_energy_gain_j: f64,
    last_impact_pos: Option<(DVec3, f32)>,
    trail: [Vec3; TRAIL_CAP],
    trail_len: usize,
    trail_head: usize,
    hold_sec: f64,
    bounces: u64,
    steps: u64,
}

impl BounceBallSim {
    #[must_use]
    pub fn new(scenario: BounceScenario) -> Self {
        let (pos, vel, omega) = match scenario {
            BounceScenario::MagnusCurve => (
                DVec3::new(-0.78, 1.48, 0.35),
                DVec3::new(1.85, 0.55, -0.50),
                DVec3::new(1.5, 14.5, 4.2),
            ),
            BounceScenario::DampedRestitution => (
                DVec3::new(-0.62, 1.65, -0.25),
                DVec3::new(1.15, 0.20, 0.72),
                DVec3::new(-3.0, 5.0, 6.0),
            ),
            BounceScenario::NearElastic => (
                DVec3::new(-0.70, 1.55, 0.15),
                DVec3::new(1.35, 0.10, -0.60),
                DVec3::new(0.8, 9.0, 1.5),
            ),
        };
        let energy = mechanical_energy(pos, vel, omega);
        let mut sim = Self {
            camera: Camera3D::new(0.66, 0.34, 4.0, Vec3::new(0.0, 0.72, 0.0)),
            scenario,
            pos,
            vel,
            omega,
            rot: Quat::IDENTITY,
            initial_energy_j: energy,
            energy_j: energy,
            max_energy_gain_j: 0.0,
            last_impact_pos: None,
            trail: [pos.to_vec3(); TRAIL_CAP],
            trail_len: 1,
            trail_head: 1,
            hold_sec: 0.0,
            bounces: 0,
            steps: 0,
        };
        sim.trail[0] = pos.to_vec3();
        sim
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        let cam = self.camera.clone();
        *self = Self::new(sc);
        self.camera = cam;
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    #[must_use]
    pub const fn scenario(&self) -> BounceScenario {
        self.scenario
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub const fn bounces(&self) -> u64 {
        self.bounces
    }

    #[must_use]
    pub const fn energy_j(&self) -> f64 {
        self.energy_j
    }

    #[must_use]
    pub const fn initial_energy_j(&self) -> f64 {
        self.initial_energy_j
    }

    #[must_use]
    pub const fn max_energy_gain_j(&self) -> f64 {
        self.max_energy_gain_j
    }

    #[must_use]
    pub fn ball_pos(&self) -> Vec3 {
        self.pos.to_vec3()
    }

    #[must_use]
    pub fn ball_vel(&self) -> Vec3 {
        self.vel.to_vec3()
    }

    #[must_use]
    pub fn spin_omega(&self) -> Vec3 {
        self.omega.to_vec3()
    }

    /// Magnus acceleration `a_M = c_M * (omega x v)` (orthogonal to both `omega` and `v`).
    #[must_use]
    pub fn magnus_accel(&self) -> Vec3 {
        self.omega.cross(self.vel).scale(MAGNUS_COEFF).to_vec3()
    }

    fn push_trail(&mut self) {
        self.trail[self.trail_head] = self.pos.to_vec3();
        self.trail_head = (self.trail_head + 1) % TRAIL_CAP;
        if self.trail_len < TRAIL_CAP {
            self.trail_len += 1;
        }
    }

    /// Advance rigid-body dynamics by `dt_sec` with exact Magnus rotation and quadratic TOI contact bounce.
    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.002, 0.035);
        if self.energy_j < 0.06 && self.scenario != BounceScenario::NearElastic {
            self.hold_sec += dt;
            if self.hold_sec >= 1.2 {
                self.reset();
            }
            return;
        }

        let substeps = 8;
        let h = dt / f64::from(substeps);
        for _ in 0..substeps {
            self.substep(h);
        }

        if let Some((_, fade)) = &mut self.last_impact_pos {
            *fade = (*fade - (dt as f32) * 1.4).max(0.0);
        }
        self.push_trail();
        self.steps = self.steps.saturating_add(1);
    }

    fn substep(&mut self, h: f64) {
        let prev_e = self.energy_j;
        let (e_rest, alpha_fric, lin_drag, spin_drag) = self.scenario.params();

        // 1. Exact energy-conserving Rodrigues rotation of velocity by Magnus vector a_M = c_M (omega x v)
        self.vel = rotate_magnus(self.vel, self.omega, MAGNUS_COEFF * h);

        // 2. Non-expansive aerodynamic & spin drag
        if lin_drag > 0.0 {
            let vmag = self.vel.len();
            self.vel = self.vel.scale((-lin_drag * vmag * h).exp());
        }
        if spin_drag > 0.0 {
            self.omega = self.omega.scale((-spin_drag * h).exp());
        }

        // 3. Exact parabolic Velocity-Verlet under gravity + exact quadratic TOI contact resolution
        let mut remaining = h;
        for _ in 0..4 {
            if remaining <= 1e-9 {
                break;
            }
            remaining = self.advance_contact_step(remaining, e_rest, alpha_fric);
        }

        self.rot = self.rot.integrate(self.omega.to_vec3(), h as f32);
        self.energy_j = mechanical_energy(self.pos, self.vel, self.omega);
        let gain = self.energy_j - prev_e;
        if gain > self.max_energy_gain_j {
            self.max_energy_gain_j = gain;
        }
    }

    #[inline]
    fn advance_contact_step(&mut self, remaining: f64, e_rest: f64, alpha_fric: f64) -> f64 {
        let floor_resting = (self.pos.y - BALL_RADIUS) <= 1e-6 && self.vel.y.abs() < 0.025;
        if floor_resting {
            self.pos.y = BALL_RADIUS;
            self.vel.y = 0.0;
        }
        let g_eff = if floor_resting { 0.0 } else { GRAVITY };

        let Some((dt_hit, normal)) = earliest_plane_hit(self.pos, self.vel, remaining, g_eff)
        else {
            let p_next = advance_parabolic(self.pos, self.vel, remaining, g_eff);
            self.pos = clamp_to_arena(p_next);
            self.vel = DVec3::new(self.vel.x, self.vel.y - g_eff * remaining, self.vel.z);
            return 0.0;
        };

        let p_hit = advance_parabolic(self.pos, self.vel, dt_hit, g_eff);
        let v_hit = DVec3::new(self.vel.x, self.vel.y - g_eff * dt_hit, self.vel.z);
        self.pos = clamp_to_arena(p_hit);
        let vn = v_hit.dot(normal);
        if vn < 0.0 {
            let (v_post, w_post) = collide_plane(v_hit, self.omega, normal, e_rest, alpha_fric);
            self.vel = v_post;
            self.omega = w_post;
            if vn < -0.04 {
                self.bounces = self.bounces.saturating_add(1);
                self.last_impact_pos = Some((self.pos, 1.0));
            } else if normal.y > 0.5 {
                // Settle cleanly into rolling contact once vertical impact velocity is negligible
                self.vel.y = 0.0;
            }
        }
        remaining - dt_hit
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let e = self.scenario.params().0;
        format!(
            "{} · e={e:.2} · ΔE+ {:.1e}",
            self.scenario.label(),
            self.max_energy_gain_j
        )
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "E {:.2}/{:.2} J · |ω| {:.1} rad/s · y {:.2} m",
            self.energy_j,
            self.initial_energy_j,
            self.omega.len(),
            self.pos.y
        )
    }

    /// Emit 3D arena wireframe, floor grid, glowing trail, spinning ball, and spin/Magnus arrows.
    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 7.0;

        let b = ARENA_HALF_XZ as f32;
        let h = ARENA_HEIGHT as f32;
        let shift_y = -0.85_f32;

        // 1. Arena wireframe box and floor grid
        batch.push_wire_box(
            Vec3::new(-b, shift_y, -b),
            Vec3::new(b, h + shift_y, b),
            CYAN,
            0.35,
        );
        for k in -2..=2 {
            let coord = (k as f32) * (b * 0.45);
            batch.push_line(
                Vec3::new(coord, shift_y, -b),
                Vec3::new(coord, shift_y, b),
                CYAN,
                0.22,
            );
            batch.push_line(
                Vec3::new(-b, shift_y, coord),
                Vec3::new(b, shift_y, coord),
                CYAN,
                0.22,
            );
        }

        // 2. Trajectory ribbon trail
        let start = if self.trail_len < TRAIL_CAP {
            0
        } else {
            self.trail_head
        };
        for idx in 1..self.trail_len {
            let i0 = (start + idx - 1) % TRAIL_CAP;
            let i1 = (start + idx) % TRAIL_CAP;
            let mut p0 = self.trail[i0];
            let mut p1 = self.trail[i1];
            p0.y += shift_y;
            p1.y += shift_y;
            let frac = (idx as f32) / (self.trail_len.max(1) as f32);
            batch.push_line(p0, p1, AMBER, 0.18 + 0.72 * frac);
        }

        // 3. Spinning 3D sphere (octahedral + rotating equatorial/meridian rings)
        let mut center = self.pos.to_vec3();
        center.y += shift_y;
        let r = BALL_RADIUS as f32;
        batch.push_octahedron(center, r, AMBER, 0.92);
        push_spin_bands(batch, center, r * 1.03, self.rot);

        // 4. Spin axis (CYAN) and Magnus acceleration (EMERALD) vectors
        let w_dir = self.omega.to_vec3().normalize_or(Vec3::new(0.0, 1.0, 0.0));
        batch.push_line(center, center.plus(w_dir.scale(0.38)), CYAN, 0.95);
        let mag = self.magnus_accel();
        if mag.len() > 0.05 {
            let m_end = center.plus(mag.normalize_or(Vec3::new(1.0, 0.0, 0.0)).scale(0.32));
            batch.push_line(center, m_end, EMERALD, 0.95);
            batch.push_point(m_end, EMERALD, 1.0);
        }

        // 5. Impact ripple ring
        if let Some((ip, fade)) = self.last_impact_pos {
            if fade > 0.05 {
                let mut ic = ip.to_vec3();
                ic.y = (ic.y + shift_y).max(shift_y + 0.01);
                let rr = r * (1.1 + (1.0 - fade) * 1.8);
                push_ring_xz(batch, ic, rr, CORAL, fade * 0.85);
            }
        }
    }
}

fn advance_parabolic(p0: DVec3, v0: DVec3, dt: f64, g: f64) -> DVec3 {
    DVec3::new(
        p0.x + v0.x * dt,
        p0.y + v0.y * dt - 0.5 * g * dt * dt,
        p0.z + v0.z * dt,
    )
}

fn mechanical_energy(pos: DVec3, vel: DVec3, omega: DVec3) -> f64 {
    let k_trans = 0.5 * MASS * vel.len_sq();
    let k_rot = 0.5 * INERTIA * omega.len_sq();
    let u_grav = MASS * GRAVITY * (pos.y - BALL_RADIUS).max(0.0);
    k_trans + k_rot + u_grav
}

fn rotate_magnus(v: DVec3, omega: DVec3, scale: f64) -> DVec3 {
    let w_mag = omega.len();
    if w_mag < 1e-9 {
        return v;
    }
    let axis = omega.scale(1.0 / w_mag);
    let theta = (w_mag * scale).clamp(-0.5, 0.5);
    let c = theta.cos();
    let s = theta.sin();
    let cross = axis.cross(v);
    let dot = axis.dot(v);
    v.scale(c)
        .plus(cross.scale(s))
        .plus(axis.scale(dot * (1.0 - c)))
}

fn linear_wall_toi(p: f64, v: f64, dt: f64, min_b: f64, max_b: f64) -> Option<(f64, f64)> {
    if v < -1e-12 && p + v * dt < min_b {
        Some((((min_b - p) / v).clamp(0.0, dt), 1.0))
    } else if v > 1e-12 && p + v * dt > max_b {
        Some((((max_b - p) / v).clamp(0.0, dt), -1.0))
    } else {
        None
    }
}

fn floor_toi(y0: f64, vy0: f64, dt: f64, g: f64, min_y: f64) -> Option<f64> {
    if g <= 1e-12 {
        return linear_wall_toi(y0, vy0, dt, min_y, ARENA_HEIGHT - BALL_RADIUS).map(|(t, _)| t);
    }
    let y_end = y0 + vy0 * dt - 0.5 * g * dt * dt;
    let t_peak = (vy0 / g).clamp(0.0, dt);
    let y_min_reached = y_end.min(y0 + vy0 * t_peak - 0.5 * g * t_peak * t_peak);
    if y_min_reached >= min_y {
        return None;
    }
    // Solve 0.5*g*t^2 - vy0*t + (min_y - y0) = 0 for the downward-crossing root.
    let h0 = (y0 - min_y).max(0.0);
    let disc = (vy0 * vy0 + 2.0 * g * h0).max(0.0);
    let t = (vy0 + disc.sqrt()) / g;
    Some(t.clamp(0.0, dt))
}

fn ceiling_toi(y0: f64, vy0: f64, dt: f64, g: f64, max_y: f64) -> Option<f64> {
    if vy0 <= 0.0 {
        return None;
    }
    if g <= 1e-12 {
        return (y0 + vy0 * dt > max_y).then(|| ((max_y - y0) / vy0).clamp(0.0, dt));
    }
    let gap = (max_y - y0).max(0.0);
    let disc = vy0 * vy0 - 2.0 * g * gap;
    if disc < 0.0 {
        return None;
    }
    let t = (vy0 - disc.sqrt()) / g;
    (t >= 0.0 && t <= dt).then_some(t)
}

fn earliest_plane_hit(p0: DVec3, v0: DVec3, dt: f64, g: f64) -> Option<(f64, DVec3)> {
    let min_xz = -ARENA_HALF_XZ + BALL_RADIUS;
    let max_xz = ARENA_HALF_XZ - BALL_RADIUS;
    let min_y = BALL_RADIUS;
    let max_y = ARENA_HEIGHT - BALL_RADIUS;

    let mut best: Option<(f64, DVec3)> = None;
    let mut record = |t: f64, normal: DVec3| {
        if best.is_none_or(|(bt, _)| t < bt) {
            best = Some((t, normal));
        }
    };

    if let Some(t) = floor_toi(p0.y, v0.y, dt, g, min_y) {
        record(t, DVec3::new(0.0, 1.0, 0.0));
    }
    if let Some(t) = ceiling_toi(p0.y, v0.y, dt, g, max_y) {
        record(t, DVec3::new(0.0, -1.0, 0.0));
    }
    if let Some((t, nx)) = linear_wall_toi(p0.x, v0.x, dt, min_xz, max_xz) {
        record(t, DVec3::new(nx, 0.0, 0.0));
    }
    if let Some((t, nz)) = linear_wall_toi(p0.z, v0.z, dt, min_xz, max_xz) {
        record(t, DVec3::new(0.0, 0.0, nz));
    }
    best
}

fn clamp_to_arena(p: DVec3) -> DVec3 {
    let max_xz = ARENA_HALF_XZ - BALL_RADIUS;
    DVec3::new(
        p.x.clamp(-max_xz, max_xz),
        p.y.clamp(BALL_RADIUS, ARENA_HEIGHT - BALL_RADIUS),
        p.z.clamp(-max_xz, max_xz),
    )
}

fn collide_plane(
    v: DVec3,
    omega: DVec3,
    normal: DVec3,
    e_rest: f64,
    alpha_fric: f64,
) -> (DVec3, DVec3) {
    let vn = v.dot(normal);
    let v_norm = normal.scale(vn);
    let v_tan = v.minus(v_norm);
    let v_new_norm = normal.scale(-e_rest * vn);

    // Tangential contact surface velocity v_c = v_tan + omega x (-R n)
    let r_arm = normal.scale(-BALL_RADIUS);
    let v_contact = v_tan.plus(omega.cross(r_arm));
    let m_eff = 1.0 / (1.0 / MASS + (BALL_RADIUS * BALL_RADIUS) / INERTIA);
    // Impulse J_t = -alpha * m_eff * v_contact guarantees ΔK_t <= 0 for alpha in [0, 1].
    let j_tan = v_contact.scale(-alpha_fric * m_eff);

    let v_out = v_new_norm.plus(v_tan).plus(j_tan.scale(1.0 / MASS));
    let w_out = omega.plus(r_arm.cross(j_tan).scale(1.0 / INERTIA));
    (v_out, w_out)
}

fn push_spin_bands(batch: &mut SceneBatch, center: Vec3, r: f32, rot: Quat) {
    let segs = 14;
    for k in 0..segs {
        let a0 = (k as f32 / segs as f32) * core::f32::consts::TAU;
        let a1 = ((k + 1) as f32 / segs as f32) * core::f32::consts::TAU;
        let eq0 = center.plus(rot.rotate(Vec3::new(r * a0.cos(), 0.0, r * a0.sin())));
        let eq1 = center.plus(rot.rotate(Vec3::new(r * a1.cos(), 0.0, r * a1.sin())));
        batch.push_line(eq0, eq1, IVORY, 0.95);

        let m0 = center.plus(rot.rotate(Vec3::new(0.0, r * a0.cos(), r * a0.sin())));
        let m1 = center.plus(rot.rotate(Vec3::new(0.0, r * a1.cos(), r * a1.sin())));
        batch.push_line(m0, m1, CYAN, 0.85);
    }
}

fn push_ring_xz(batch: &mut SceneBatch, center: Vec3, r: f32, rgb: [f32; 3], alpha: f32) {
    let segs = 16;
    for k in 0..segs {
        let a0 = (k as f32 / segs as f32) * core::f32::consts::TAU;
        let a1 = ((k + 1) as f32 / segs as f32) * core::f32::consts::TAU;
        batch.push_line(
            center.plus(Vec3::new(r * a0.cos(), 0.0, r * a0.sin())),
            center.plus(Vec3::new(r * a1.cos(), 0.0, r * a1.sin())),
            rgb,
            alpha,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn energy_decay_invariant_and_bounds_hold_across_all_scenarios() {
        for scenario in [
            BounceScenario::MagnusCurve,
            BounceScenario::DampedRestitution,
            BounceScenario::NearElastic,
        ] {
            let mut sim = BounceBallSim::new(scenario);
            let e0 = sim.initial_energy_j();
            let mut max_bounces = 0u64;
            for _ in 0..420 {
                sim.step(1.0 / 60.0);
                max_bounces = max_bounces.max(sim.bounces());
                let p = sim.ball_pos();
                assert!(p.is_finite());
                assert!(p.y >= (BALL_RADIUS as f32) - 1e-4);
                assert!(p.x.abs() <= (ARENA_HALF_XZ - BALL_RADIUS) as f32 + 1e-4);
                assert!(p.z.abs() <= (ARENA_HALF_XZ - BALL_RADIUS) as f32 + 1e-4);
                assert!(sim.energy_j() <= e0 + 1e-7);
                assert!(
                    sim.max_energy_gain_j() < 1e-8,
                    "spurious energy gain {} in {scenario:?}",
                    sim.max_energy_gain_j()
                );
            }
            assert!(max_bounces >= 1, "ball should bounce inside arena");
        }
    }

    fn verify_near_floor_scenario(scenario: BounceScenario) {
        let mut sim = BounceBallSim::new(scenario);
        let wall_guard = (ARENA_HALF_XZ - BALL_RADIUS) as f32 - 0.25;
        for _ in 0..5_000 {
            let b0 = sim.bounces();
            let e0 = sim.energy_j();
            let prev_steps = sim.steps();
            let p0 = sim.ball_pos();
            let v0 = sim.ball_vel();
            sim.step(1.0 / 60.0);
            let db = sim.bounces().saturating_sub(b0);
            assert!(
                db <= 4,
                "excess bounces {db} in single step for {scenario:?}"
            );
            // When rolling/bouncing along floor without wall hits or post-settle hold, horizontal motion advances at full velocity.
            let active =
                (e0 >= 0.06 || scenario == BounceScenario::NearElastic) && sim.steps() > prev_steps;
            let interior_floor = p0.y <= (BALL_RADIUS as f32) + 0.01
                && p0.x.abs() < wall_guard
                && p0.z.abs() < wall_guard;
            if active && db == 0 && interior_floor {
                let p1 = sim.ball_pos();
                let dxz = (p1.x - p0.x).hypot(p1.z - p0.z);
                let expected = v0.x.hypot(v0.z) / 60.0;
                if expected > 1e-3 {
                    assert!(
                        dxz >= expected * 0.75,
                        "horizontal slowdown: moved {dxz} vs expected {expected} in {scenario:?}"
                    );
                }
            }
        }
    }

    #[test]
    fn no_fake_bounces_or_horizontal_slowdown_when_near_floor() {
        for scenario in [
            BounceScenario::MagnusCurve,
            BounceScenario::DampedRestitution,
            BounceScenario::NearElastic,
        ] {
            verify_near_floor_scenario(scenario);
        }
    }

    #[test]
    fn magnus_acceleration_is_orthogonal_to_velocity_and_omega() {
        let sim = BounceBallSim::new(BounceScenario::MagnusCurve);
        let a_m = sim.magnus_accel();
        let v = sim.ball_vel();
        let w = sim.spin_omega();
        assert!(a_m.len() > 0.5);
        assert!(a_m.dot(v).abs() < 1e-4);
        assert!(a_m.dot(w).abs() < 1e-4);

        let mut batch = SceneBatch::new();
        sim.build_scene(&mut batch);
        assert!(!batch.triangles.is_empty());
        assert!(!batch.lines.is_empty());
    }

    #[test]
    fn settled_ball_resets_after_hold_and_toi_edge_cases_work() {
        let mut sim = BounceBallSim::new(BounceScenario::DampedRestitution);
        sim.step(f64::NAN);
        let mut saw_impact_scene = false;
        let mut saw_reset = false;
        for _ in 0..800 {
            let prev = sim.steps();
            sim.step(0.035);
            if sim.bounces() >= 1 && !saw_impact_scene {
                let mut batch = SceneBatch::new();
                sim.build_scene(&mut batch);
                assert!(!batch.lines.is_empty());
                saw_impact_scene = true;
            }
            if sim.steps() == 0 && prev > 10 {
                saw_reset = true;
                break;
            }
        }
        assert!(
            saw_impact_scene && saw_reset,
            "damped bouncing ball should bounce, render impact, and reset"
        );
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), BounceScenario::NearElastic);
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), BounceScenario::MagnusCurve);
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), BounceScenario::DampedRestitution);
        let zero_rot = rotate_magnus(DVec3::new(1.0, 0.0, 0.0), DVec3::default(), 0.01);
        assert!((zero_rot.x - 1.0).abs() < 1e-12);
        // Exercise ceiling_toi both with gravity and g=0
        assert!(ceiling_toi(
            ARENA_HEIGHT - BALL_RADIUS - 0.05,
            8.0,
            0.05,
            GRAVITY,
            ARENA_HEIGHT - BALL_RADIUS
        )
        .is_some());
        assert!(ceiling_toi(
            ARENA_HEIGHT - BALL_RADIUS - 0.05,
            4.0,
            0.05,
            0.0,
            ARENA_HEIGHT - BALL_RADIUS
        )
        .is_some());
        assert!(ceiling_toi(
            ARENA_HEIGHT - BALL_RADIUS - 0.2,
            0.1,
            0.05,
            GRAVITY,
            ARENA_HEIGHT - BALL_RADIUS
        )
        .is_none());
    }
}

#[cfg(test)]
mod toi_energy_gap_tests {
    use super::*;

    fn near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
    }

    fn first(hit: Option<(f64, f64)>) -> f64 {
        hit.expect("hit").0
    }

    #[test]
    fn linear_wall_toi_both_walls_near_miss_and_rest() {
        let (t, n) = linear_wall_toi(0.0, -1.0, 0.5, -0.4, 0.4).expect("hit");
        near(t, 0.4);
        near(n, 1.0);
        let (t, n) = linear_wall_toi(0.0, 2.0, 0.1, -1.0, 0.1).expect("hit");
        near(t, 0.05);
        near(n, -1.0);
        assert!(linear_wall_toi(0.0, -1.0, 0.39, -0.4, 0.4).is_none());
        near(first(linear_wall_toi(0.0, -1.0, 0.41, -0.4, 0.4)), 0.4);
        assert!(linear_wall_toi(0.0, 2.0, 0.049, -1.0, 0.1).is_none());
        near(first(linear_wall_toi(0.0, 2.0, 0.051, -1.0, 0.1)), 0.05);
        assert!(linear_wall_toi(0.0, 0.0, 1.0, -0.5, 0.5).is_none());
    }

    #[test]
    fn floor_toi_quadratic_root_near_miss_and_linear_branch() {
        near(floor_toi(1.16, 0.0, 1.0, 8.0, 0.16).expect("hit"), 0.5);
        near(floor_toi(0.17, 0.0, 0.06, 8.0, 0.16).expect("near"), 0.05);
        assert!(floor_toi(0.17, 0.0, 0.04, 8.0, 0.16).is_none());
        near(floor_toi(1.16, -2.0, 0.6, 0.0, 0.16).expect("g = 0"), 0.5);
    }

    #[test]
    fn mechanical_energy_sums_kinetic_spin_and_clamped_potential() {
        let rest = DVec3::default();
        let moving = DVec3::new(3.0, 0.0, 4.0);
        let fall = DVec3::new(0.0, 1.16, 0.0);
        near(mechanical_energy(fall, moving, rest), 22.31);
        let low = DVec3::new(0.0, 0.152, 0.0);
        let spin = DVec3::new(0.0, 2.0, 0.0);
        near(mechanical_energy(low, rest, spin), 0.020_480);
        let high = DVec3::new(0.0, 0.168, 0.0);
        near(mechanical_energy(high, rest, rest), 0.078_480);
    }
}

#[cfg(test)]
mod scenario_label_readout_pin_tests {
    use super::*;

    #[test]
    fn scenario_labels_are_pinned_for_all_three_scenarios() {
        assert_eq!(BounceScenario::MagnusCurve.label(), "Magnus Curve");
        assert_eq!(
            BounceScenario::DampedRestitution.label(),
            "Damped Restitution"
        );
        assert_eq!(BounceScenario::NearElastic.label(), "Near-Elastic");
    }

    #[test]
    fn fresh_magnus_curve_invariant_readout_is_pinned() {
        let sim = BounceBallSim::new(BounceScenario::MagnusCurve);
        assert_eq!(sim.invariant_readout(), "Magnus Curve · e=0.85 · ΔE+ 0.0e0");
    }
}

#[cfg(test)]
mod clamp_to_arena_bounds_pin_781_tests {
    use super::*;

    fn near(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-12, "got {got}, want {want}");
    }

    #[test]
    fn clamp_to_arena_pins_xz_wall_and_height_limits() {
        // max_xz = 1.15 - 0.16 = 0.99; y range = 0.16..=1.89.
        let past_wall = clamp_to_arena(DVec3::new(1.039_5, 0.5, -1.039_5));
        near(past_wall.x, 0.99);
        near(past_wall.z, -0.99);
        let inside_wall = clamp_to_arena(DVec3::new(0.940_5, 0.5, -0.940_5));
        near(inside_wall.x, 0.940_5);
        near(inside_wall.z, -0.940_5);
        let below_floor = clamp_to_arena(DVec3::new(0.0, 0.152, 0.0));
        near(below_floor.y, BALL_RADIUS);
        let above_ceiling = clamp_to_arena(DVec3::new(0.0, 1.984_5, 0.0));
        near(above_ceiling.y, 1.89);
    }
}
