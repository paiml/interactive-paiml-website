//! Viazovska (2016/2022) `E_8` Optimal Sphere Packing:
//! - Exact 240 minimal root vectors (112 `D_8` integer + 128 half-integer spinor)
//! - Genuine bipartite Coxeter plane projection (order h=30: 8 rings x 30 roots)
//! - Radial magic-function zero witness at `r_n = sqrt(2n)` and density `pi^4/384` verifier

use std::f32::consts::TAU;
use std::f64::consts::PI;

use crate::math3d::{Camera3D, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, EMERALD};

/// Closed-form optimal `E_8` packing density `pi^4 / 384`.
pub const E8_DENSITY_EXACT: f64 = (PI * PI * PI * PI) / 384.0;

/// Interactive scenario modes cycled by `button[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum E8Scenario {
    Coxeter30Fold,
    D8SpinorShells,
    MagicRadialZeros,
}

impl E8Scenario {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::Coxeter30Fold => Self::D8SpinorShells,
            Self::D8SpinorShells => Self::MagicRadialZeros,
            Self::MagicRadialZeros => Self::Coxeter30Fold,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Coxeter30Fold => "Coxeter 30-Fold",
            Self::D8SpinorShells => "D8 + Spinor Shells",
            Self::MagicRadialZeros => "Magic Zeros sqrt(2n)",
        }
    }
}

/// Exact `E_8` root stored in doubled integer coordinates (`2 * v` in `Z^8`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct E8Root {
    pub coords_x2: [i8; 8],
    pub is_spinor: bool,
    pub coxeter_x: f32,
    pub coxeter_y: f32,
    pub harmonic_z: f32,
    pub ring_idx: u8,
}

/// Generate all 240 minimal vectors of the `E_8` lattice and project onto the Coxeter plane.
#[must_use]
pub fn generate_e8_roots() -> Vec<E8Root> {
    let mut raw: Vec<([i8; 8], bool)> = Vec::with_capacity(240);

    // 112 Type I (D_8 integer roots): permutations of (+-1, +-1, 0^6), doubled to +-2.
    for i in 0..8 {
        for j in (i + 1)..8 {
            for s1 in [-2_i8, 2_i8] {
                for s2 in [-2_i8, 2_i8] {
                    let mut v = [0_i8; 8];
                    v[i] = s1;
                    v[j] = s2;
                    raw.push((v, false));
                }
            }
        }
    }

    // 128 Type II (half-integer spinor roots): (+-1/2)^8 with even number of minus signs.
    for mask in 0_u16..256 {
        if mask.count_ones() % 2 == 0 {
            let mut v = [1_i8; 8];
            for (k, slot) in v.iter_mut().enumerate() {
                if (mask >> k) & 1 == 1 {
                    *slot = -1;
                }
            }
            raw.push((v, true));
        }
    }

    let (ex, ey, ez) = coxeter_plane_basis();
    let mut projected: Vec<E8Root> = raw
        .into_iter()
        .map(|(coords_x2, is_spinor)| {
            let cx = dot_x2(coords_x2, &ex) as f32;
            let cy = dot_x2(coords_x2, &ey) as f32;
            let cz = dot_x2(coords_x2, &ez) as f32;
            E8Root {
                coords_x2,
                is_spinor,
                coxeter_x: cx,
                coxeter_y: cy,
                harmonic_z: cz,
                ring_idx: 0,
            }
        })
        .collect();

    // Assign exact concentric ring indices 0..8 by Coxeter-plane radius.
    let mut radii: Vec<f32> = projected
        .iter()
        .map(|r| r.coxeter_x.hypot(r.coxeter_y))
        .collect();
    radii.sort_by(f32::total_cmp);
    let mut distinct_r: Vec<f32> = Vec::with_capacity(8);
    for r in radii {
        if distinct_r
            .last()
            .is_none_or(|&prev| (r - prev).abs() > 1e-3)
        {
            distinct_r.push(r);
        }
    }
    for root in &mut projected {
        let r = root.coxeter_x.hypot(root.coxeter_y);
        let idx = distinct_r
            .iter()
            .position(|&dr| (r - dr).abs() <= 1e-3)
            .unwrap_or(0);
        root.ring_idx = idx as u8;
    }
    projected
}

fn dot_x2(c: [i8; 8], basis: &[f64; 8]) -> f64 {
    let mut acc = 0.0_f64;
    for k in 0..8 {
        acc += 0.5 * f64::from(c[k]) * basis[k];
    }
    acc
}

fn dot8(a: &[f64; 8], b: &[f64; 8]) -> f64 {
    let mut acc = 0.0;
    for k in 0..8 {
        acc += a[k] * b[k];
    }
    acc
}

fn norm8(v: &mut [f64; 8]) {
    let n = dot8(v, v).sqrt().max(1e-15);
    for x in v.iter_mut() {
        *x /= n;
    }
}

fn reflect_simple(alpha: &[f64; 8], v: &mut [f64; 8]) {
    let d = dot8(alpha, v);
    for k in 0..8 {
        v[k] -= d * alpha[k];
    }
}

/// Apply the bipartite `E_8` Coxeter operator `W = R_A R_B` (order `h = 30`).
fn apply_coxeter(alphas: &[[f64; 8]; 8], v: &[f64; 8]) -> [f64; 8] {
    let mut out = *v;
    for &idx in &[1_usize, 2, 4, 6] {
        reflect_simple(&alphas[idx], &mut out);
    }
    for &idx in &[0_usize, 3, 5, 7] {
        reflect_simple(&alphas[idx], &mut out);
    }
    out
}

fn project_harmonic(alphas: &[[f64; 8]; 8], m: f64, seed: &[f64; 8]) -> ([f64; 8], [f64; 8]) {
    let theta = (2.0 * PI * m) / 30.0;
    let mut cur = *seed;
    let mut ex = [0.0_f64; 8];
    for k in 0..30 {
        let w = (f64::from(k) * theta).cos();
        for i in 0..8 {
            ex[i] += w * cur[i];
        }
        cur = apply_coxeter(alphas, &cur);
    }
    norm8(&mut ex);
    let wex = apply_coxeter(alphas, &ex);
    let c = theta.cos();
    let s = theta.sin();
    let mut ey = [0.0_f64; 8];
    for i in 0..8 {
        ey[i] = (wex[i] - c * ex[i]) / s;
    }
    let proj = dot8(&ex, &ey);
    for i in 0..8 {
        ey[i] -= proj * ex[i];
    }
    norm8(&mut ey);
    (ex, ey)
}

/// Compute the orthonormal `E_8` Coxeter plane basis `(ex, ey)` (`m = 1`, `h = 30`)
/// plus an orthogonal `m = 7` elevation axis `ez`.
#[must_use]
pub fn coxeter_plane_basis() -> ([f64; 8], [f64; 8], [f64; 8]) {
    let alphas: [[f64; 8]; 8] = [
        [0.5, -0.5, -0.5, -0.5, -0.5, -0.5, -0.5, 0.5],
        [1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [-1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, -1.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, -1.0, 1.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, -1.0, 1.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, -1.0, 1.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, 0.0, -1.0, 1.0, 0.0],
    ];
    let seed = [0.2, -0.5, 0.3, 0.7, -0.1, 0.4, -0.6, 0.9];
    let (ex, ey) = project_harmonic(&alphas, 1.0, &seed);
    let (mut ez, _) = project_harmonic(&alphas, 7.0, &seed);
    let dx = dot8(&ex, &ez);
    let dy = dot8(&ey, &ez);
    for i in 0..8 {
        ez[i] -= dx * ex[i] + dy * ey[i];
    }
    norm8(&mut ez);
    (ex, ey, ez)
}

/// Verify all 240 `E_8` minimal vectors: unique, `||v||^2 = 2`, kissing distance `>= sqrt(2)`.
#[must_use]
pub fn verify_e8_root_invariants(roots: &[E8Root]) -> bool {
    if roots.len() != 240 {
        return false;
    }
    for (idx, a) in roots.iter().enumerate() {
        let mut norm_x4 = 0_i32;
        for c in a.coords_x2 {
            norm_x4 += i32::from(c) * i32::from(c);
        }
        if norm_x4 != 8 {
            return false;
        }
        for b in roots.iter().skip(idx + 1) {
            let mut diff_x4 = 0_i32;
            for k in 0..8 {
                let d = i32::from(a.coords_x2[k]) - i32::from(b.coords_x2[k]);
                diff_x4 += d * d;
            }
            // Minimum squared distance in E_8 is 2 (diff_x4 >= 8).
            if diff_x4 < 8 {
                return false;
            }
        }
    }
    true
}

/// Evaluate the radial magic-function zero witness matching Viazovska's roots.
///
/// Satisfies `f(0) = 1 > 0`, simple zero at `r = sqrt(2)`, double zeros at `r = sqrt(2n)`
/// for `n >= 2`, and `f(r) <= 0` for all `r >= sqrt(2)`.
#[must_use]
pub fn magic_radial_witness(r: f64) -> f64 {
    if !r.is_finite() || r < 0.0 {
        return 0.0;
    }
    let r2 = r * r;
    let x = 0.5 * PI * r2;
    let sinc = if x.abs() < 1e-6 {
        1.0 - (x * x) / 6.0
    } else {
        x.sin() / x
    };
    let u = r2 - 2.0;
    let decay = (-0.25 * r2).exp();
    if u.abs() < 1e-5 {
        let half_pu = 0.5 * PI * u;
        let sinc_u = 1.0 - (half_pu * half_pu) / 6.0;
        let ratio = -0.5 * PI * sinc_u * half_pu.sin();
        let x2 = if x.abs() < 1e-6 { 1.0 } else { x * x };
        return (ratio / x2) * 2.0 * decay;
    }
    (sinc * sinc) * (2.0 / (2.0 - r2)) * decay
}

/// Exact `E_8` theta-series shell vector count `240 * sigma_3(n)` for `||v||^2 = 2n`.
#[must_use]
pub fn e8_theta_shell_count(n: u32) -> u64 {
    if n == 0 {
        return 1;
    }
    let mut sum_cubes = 0_u64;
    for d in 1..=n {
        if n.is_multiple_of(d) {
            let d64 = u64::from(d);
            sum_cubes += d64 * d64 * d64;
        }
    }
    240 * sum_cubes
}

/// Compute 8D sphere packing density directly from `V_8(r) / vol(R^8 / E_8)`.
#[must_use]
pub fn computed_e8_density() -> f64 {
    let r = 0.5_f64.sqrt();
    let v8 = (PI.powi(4) / 24.0) * r.powi(8);
    let covolume = 1.0_f64;
    v8 / covolume
}

/// Interactive `E_8` Optimal Sphere Packing simulation.
#[derive(Debug, Clone)]
pub struct E8Sim {
    pub camera: Camera3D,
    roots: Vec<E8Root>,
    scenario: E8Scenario,
    phase: f32,
    steps: u64,
    invariants_ok: bool,
    density_err: f64,
}

impl E8Sim {
    #[must_use]
    pub fn new() -> Self {
        let roots = generate_e8_roots();
        let invariants_ok = verify_e8_root_invariants(&roots);
        let density_err = (computed_e8_density() - E8_DENSITY_EXACT).abs();
        Self {
            camera: Camera3D::new(0.45, 0.35, 3.6, Vec3::default()),
            roots,
            scenario: E8Scenario::Coxeter30Fold,
            phase: 0.0,
            steps: 0,
            invariants_ok,
            density_err,
        }
    }

    pub fn reset(&mut self) {
        self.camera = Camera3D::new(0.45, 0.35, 3.6, Vec3::default());
        self.scenario = E8Scenario::Coxeter30Fold;
        self.phase = 0.0;
        self.steps = 0;
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
    }

    pub fn step(&mut self, dt_sec: f32) {
        self.steps = self.steps.saturating_add(1);
        self.phase = (self.phase + dt_sec * 0.45).rem_euclid(TAU);
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub fn roots(&self) -> &[E8Root] {
        &self.roots
    }

    #[must_use]
    pub const fn scenario(&self) -> E8Scenario {
        self.scenario
    }

    #[must_use]
    pub const fn invariants_ok(&self) -> bool {
        self.invariants_ok
    }

    #[must_use]
    pub const fn density_err(&self) -> f64 {
        self.density_err
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        if self.invariants_ok && self.density_err < 1e-14 {
            format!(
                "240 roots · min ||u-v||^2=2 · Delta_8={:.6} (err {:.1e})",
                E8_DENSITY_EXACT, self.density_err
            )
        } else {
            "E8 INVARIANT VIOLATION".into()
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        let f0 = magic_radial_witness(0.0);
        let f_r1 = magic_radial_witness(2.0_f64.sqrt());
        let f_r2 = magic_radial_witness(2.0);
        format!("8x30 Coxeter · f(0)={f0:.2} · f(sqrt2)={f_r1:.1e} · f(2)={f_r2:.1e}")
    }

    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 7.5;
        push_zero_rings(batch);
        self.push_root_cloud(batch);
        if self.scenario == E8Scenario::MagicRadialZeros {
            push_magic_curve(batch);
        }
    }

    fn root_color(&self, root: &E8Root, active_ring: u8) -> [f32; 3] {
        match self.scenario {
            E8Scenario::Coxeter30Fold => {
                if root.ring_idx == active_ring {
                    EMERALD
                } else if root.is_spinor {
                    AMBER
                } else {
                    BLUE
                }
            }
            E8Scenario::D8SpinorShells => {
                if root.is_spinor {
                    AMBER
                } else {
                    BLUE
                }
            }
            E8Scenario::MagicRadialZeros => {
                if root.ring_idx == 0 {
                    EMERALD
                } else {
                    BLUE
                }
            }
        }
    }

    fn push_root_cloud(&self, batch: &mut SceneBatch) {
        let z_scale = match self.scenario {
            E8Scenario::Coxeter30Fold => 0.32,
            E8Scenario::D8SpinorShells => 0.55,
            E8Scenario::MagicRadialZeros => 0.14,
        };
        let active_ring = ((self.phase / TAU) * 8.0) as u8 % 8;
        let show_rays = matches!(
            self.scenario,
            E8Scenario::Coxeter30Fold | E8Scenario::D8SpinorShells
        );
        for root in &self.roots {
            let pos = Vec3::new(root.coxeter_x, root.coxeter_y, root.harmonic_z * z_scale);
            let color = self.root_color(root, active_ring);
            batch.push_point(pos, color, 0.92);
            if show_rays && (root.ring_idx == active_ring || root.ring_idx == 7) {
                batch.push_line(Vec3::default(), pos, color, 0.24);
            }
        }
    }
}

fn push_zero_rings(batch: &mut SceneBatch) {
    for ring in 1_u8..=4 {
        let rad = 0.30 * f32::from(ring);
        let segs = 60_u16;
        let (color, alpha) = if ring == 1 {
            (EMERALD, 0.85)
        } else {
            (BORDER, 0.45)
        };
        for k in 0..segs {
            let a0 = (f32::from(k) / f32::from(segs)) * TAU;
            let a1 = (f32::from(k + 1) / f32::from(segs)) * TAU;
            batch.push_line(
                Vec3::new(rad * a0.cos(), rad * a0.sin(), -0.02),
                Vec3::new(rad * a1.cos(), rad * a1.sin(), -0.02),
                color,
                alpha,
            );
        }
    }
}

fn push_magic_curve(batch: &mut SceneBatch) {
    let samples = 80_usize;
    let r_max = 10.0_f64.sqrt();
    let mut prev = None;
    for i in 0..=samples {
        let r = (i as f64 / samples as f64) * r_max;
        let y = magic_radial_witness(r) as f32;
        let x = ((r / r_max) * 2.2 - 1.1) as f32;
        let cur = Vec3::new(x, y * 0.95, 0.45);
        if let Some(p) = prev {
            let c = if y >= 0.0 { EMERALD } else { CORAL };
            batch.push_line(p, cur, c, 0.95);
        }
        prev = Some(cur);
    }
    batch.push_line(
        Vec3::new(-1.1, 0.0, 0.45),
        Vec3::new(1.1, 0.0, 0.45),
        BORDER,
        0.8,
    );
    for n in 1..=4 {
        let rn = (2.0 * f64::from(n)).sqrt();
        let x = ((rn / r_max) * 2.2 - 1.1) as f32;
        batch.push_point(Vec3::new(x, 0.0, 0.45), AMBER, 1.0);
    }
}

impl Default for E8Sim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn e8_roots_coxeter_rings_density_and_magic_zeros_are_exact() {
        let roots = generate_e8_roots();
        assert_eq!(roots.len(), 240);
        assert_eq!(roots.iter().filter(|r| !r.is_spinor).count(), 112);
        assert_eq!(roots.iter().filter(|r| r.is_spinor).count(), 128);
        assert!(verify_e8_root_invariants(&roots));

        // Every one of the 8 Coxeter rings has exactly 30 roots.
        let mut counts = [0_usize; 8];
        for r in &roots {
            counts[usize::from(r.ring_idx)] += 1;
        }
        assert_eq!(counts, [30; 8]);

        // Packing density verifier matches pi^4 / 384 to < 1e-15.
        assert!((computed_e8_density() - E8_DENSITY_EXACT).abs() < 1e-15);
        assert!((E8_DENSITY_EXACT - 0.253_669_507_901_048).abs() < 1e-12);

        // Magic function radial zero witness: f(0) = 1, zeros at sqrt(2n), <= 0 for r >= sqrt(2).
        assert!((magic_radial_witness(0.0) - 1.0).abs() < 1e-12);
        assert!(magic_radial_witness(1.0) > 0.0);
        for n in 1..=6 {
            let rn = (2.0 * f64::from(n)).sqrt();
            assert!(
                magic_radial_witness(rn).abs() < 1e-12,
                "expected zero at sqrt(2*{n})"
            );
        }
        for step in 0..100 {
            let r = 2.0_f64.sqrt() + (f64::from(step) * 0.03);
            assert!(
                magic_radial_witness(r) <= 1e-15,
                "f({r}) must be <= 0 outside packing radius"
            );
        }

        // Theta-series shell counts: 240, 2160, 6720, 17520.
        assert_eq!(e8_theta_shell_count(0), 1);
        assert_eq!(e8_theta_shell_count(1), 240);
        assert_eq!(e8_theta_shell_count(2), 2160);
        assert_eq!(e8_theta_shell_count(3), 6720);
        assert_eq!(e8_theta_shell_count(4), 17520);

        // Negative & guard branches.
        assert!(magic_radial_witness(-1.0).abs() < 1e-15);
        assert!(magic_radial_witness(f64::NAN).abs() < 1e-15);
        assert!(!verify_e8_root_invariants(&roots[..10]));
        let mut bad_norm = roots.clone();
        bad_norm[0].coords_x2[0] = 0;
        assert!(!verify_e8_root_invariants(&bad_norm));
        let mut dup_roots = roots;
        dup_roots[1] = dup_roots[0];
        assert!(!verify_e8_root_invariants(&dup_roots));
    }

    #[test]
    fn e8_sim_scenarios_and_scene_build_cleanly() {
        let mut sim = E8Sim::default();
        assert_eq!(sim.roots().len(), 240);
        assert!(sim.density_err() < 1e-14);
        assert!(sim.invariants_ok());
        let mut batch = SceneBatch::new();
        for _ in 0..3 {
            assert!(!sim.scenario().label().is_empty());
            sim.step(0.05);
            sim.build_scene(&mut batch);
            assert!(!batch.points.is_empty());
            assert!(!sim.invariant_readout().is_empty());
            assert!(!sim.metric_readout().is_empty());
            sim.cycle_scenario();
        }
        sim.invariants_ok = false;
        assert_eq!(sim.invariant_readout(), "E8 INVARIANT VIOLATION");
        sim.reset();
        assert_eq!(sim.steps(), 0);
        assert_eq!(sim.scenario(), E8Scenario::Coxeter30Fold);
    }
}

#[cfg(test)]
mod e8_step_phase_pins {
    use super::*;

    #[test]
    fn e8_sim_step_phase_and_steps_pin_coefficient_wrap_and_saturation() {
        let mut sim = E8Sim::default();
        sim.step(2.0);
        assert!((sim.phase - 0.9).abs() < 1e-4);
        assert_eq!(sim.steps(), 1);
        sim.step(10.0);
        assert!((sim.phase - 5.4).abs() < 1e-4);
        assert_eq!(sim.steps(), 2);
        // 14.4 wrapped by TAU gives about 1.8336294.
        sim.step(20.0);
        assert!((sim.phase - 1.833_629).abs() < 1e-4);
        assert_eq!(sim.steps(), 3);

        // -0.9 rem_euclid TAU = TAU - 0.9 = about 5.3831853.
        let mut back = E8Sim::default();
        back.step(-2.0);
        assert!((back.phase - 5.383_185).abs() < 1e-4);

        // saturating_add keeps the step counter at u64::MAX.
        let mut saturated = E8Sim::default();
        saturated.steps = u64::MAX;
        saturated.step(1.0);
        assert_eq!(saturated.steps(), u64::MAX);
    }
}
