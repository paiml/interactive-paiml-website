//! Song et al. / De Bortoli (2021-2024) Score-Based Diffusion SDEs & Wasserstein-2 OT:
//! - Exact Variance-Preserving Ornstein-Uhlenbeck forward SDE marginals
//! - Exact analytical Gaussian-mixture score function and reverse Probability Flow ODE
//! - Exact O(N^3) Hungarian Wasserstein-2 optimal transport coupling verifying `A_OT <= A_ODE`

use std::f32::consts::TAU;

use crate::math3d::{Camera3D, SceneBatch, Vec3, Xorshift64, AMBER, BLUE, BORDER, EMERALD};

/// Number of tracked 2D particles (`N = 24` keeps O(N^3) Hungarian solving sub-millisecond).
pub const N_PARTICLES: usize = 24;
/// Number of ODE discretization steps from `t = 1` down to `t = 0`.
pub const ODE_STEPS: usize = 32;

/// Interactive scenario modes cycled by `button[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiffusionScenario {
    ForwardOuAndReverseOde,
    W2OtVsCurvedOde,
    FourModeHighBeta,
}

impl DiffusionScenario {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::ForwardOuAndReverseOde => Self::W2OtVsCurvedOde,
            Self::W2OtVsCurvedOde => Self::FourModeHighBeta,
            Self::FourModeHighBeta => Self::ForwardOuAndReverseOde,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::ForwardOuAndReverseOde => "Forward OU + Reverse ODE",
            Self::W2OtVsCurvedOde => "W2 OT vs Curved ODE",
            Self::FourModeHighBeta => "4-Mode High-Beta SDE",
        }
    }
}

/// VP Ornstein-Uhlenbeck noise schedule `beta(t) = beta_min + t * (beta_max - beta_min)`.
#[must_use]
pub fn vp_schedule(t: f64, beta_min: f64, beta_max: f64) -> (f64, f64, f64) {
    let tc = t.clamp(0.0, 1.0);
    let beta_t = beta_min + tc * (beta_max - beta_min);
    let integral = beta_min * tc + 0.5 * (beta_max - beta_min) * tc * tc;
    let alpha = (-0.5 * integral).exp();
    let sigma_sq = (1.0 - alpha * alpha).max(1e-7);
    (beta_t, alpha, sigma_sq)
}

/// Exact analytical score `grad_x log p_t(x)` for an equal-weight isotropic K-mode GMM.
#[must_use]
pub fn gmm_score(
    x: [f64; 2],
    t: f64,
    modes: &[[f64; 2]],
    sigma0: f64,
    beta_min: f64,
    beta_max: f64,
) -> [f64; 2] {
    let (_, alpha, sigma_sq) = vp_schedule(t, beta_min, beta_max);
    let var = alpha * alpha * sigma0 * sigma0 + sigma_sq;
    let inv_var = 1.0 / var.max(1e-8);

    let mut max_lw = f64::NEG_INFINITY;
    for mode in modes {
        let dx = x[0] - alpha * mode[0];
        let dy = x[1] - alpha * mode[1];
        let lw = -0.5 * (dx * dx + dy * dy) * inv_var;
        if lw > max_lw {
            max_lw = lw;
        }
    }

    let mut sum_w = 0.0_f64;
    let mut mean = [0.0_f64; 2];
    for mode in modes {
        let dx = x[0] - alpha * mode[0];
        let dy = x[1] - alpha * mode[1];
        let lw = -0.5 * (dx * dx + dy * dy) * inv_var;
        let w = (lw - max_lw).exp();
        sum_w += w;
        mean[0] += w * alpha * mode[0];
        mean[1] += w * alpha * mode[1];
    }
    let inv_s = 1.0 / sum_w.max(1e-12);
    [
        (mean[0] * inv_s - x[0]) * inv_var,
        (mean[1] * inv_s - x[1]) * inv_var,
    ]
}

/// Probability Flow ODE velocity `dx/dt = -0.5 * beta(t) * (x + score(x, t))`.
fn pf_ode_velocity(
    x: [f64; 2],
    t: f64,
    modes: &[[f64; 2]],
    sigma0: f64,
    beta_min: f64,
    beta_max: f64,
) -> [f64; 2] {
    let (beta, _, _) = vp_schedule(t, beta_min, beta_max);
    let sc = gmm_score(x, t, modes, sigma0, beta_min, beta_max);
    [-0.5 * beta * (x[0] + sc[0]), -0.5 * beta * (x[1] + sc[1])]
}

struct HungarianState<'a> {
    src: &'a [[f64; 2]],
    dst: &'a [[f64; 2]],
    u: Vec<f64>,
    v: Vec<f64>,
    p: Vec<usize>,
    way: Vec<usize>,
}

impl<'a> HungarianState<'a> {
    fn new(src: &'a [[f64; 2]], dst: &'a [[f64; 2]]) -> Self {
        let n = src.len();
        Self {
            src,
            dst,
            u: vec![0.0_f64; n + 1],
            v: vec![0.0_f64; n + 1],
            p: vec![0_usize; n + 1],
            way: vec![0_usize; n + 1],
        }
    }

    fn relax_column(&mut self, j0: usize, minv: &mut [f64], used: &[bool]) -> usize {
        let n = self.src.len();
        let i0 = self.p[j0];
        let mut delta = f64::INFINITY;
        let mut j1 = 0_usize;
        for j in 1..=n {
            if used[j] {
                continue;
            }
            let dx = self.src[i0 - 1][0] - self.dst[j - 1][0];
            let dy = self.src[i0 - 1][1] - self.dst[j - 1][1];
            let cur = (dx * dx + dy * dy) - self.u[i0] - self.v[j];
            if cur < minv[j] {
                minv[j] = cur;
                self.way[j] = j0;
            }
            if minv[j] < delta {
                delta = minv[j];
                j1 = j;
            }
        }
        for j in 0..=n {
            if used[j] {
                self.u[self.p[j]] += delta;
                self.v[j] -= delta;
            } else {
                minv[j] -= delta;
            }
        }
        j1
    }

    fn augment(&mut self, row: usize) {
        let n = self.src.len();
        self.p[0] = row;
        let mut j0 = 0_usize;
        let mut minv = vec![f64::INFINITY; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            j0 = self.relax_column(j0, &mut minv, &used);
            if self.p[j0] == 0 {
                break;
            }
        }
        while j0 != 0 {
            let j1 = self.way[j0];
            self.p[j0] = self.p[j1];
            j0 = j1;
        }
    }
}

/// Exact O(N^3) Hungarian min-cost assignment minimizing `sum_i ||src[i] - dst[perm[i]]||^2`.
#[must_use]
pub fn hungarian_w2_assignment(src: &[[f64; 2]], dst: &[[f64; 2]]) -> Vec<usize> {
    assert_eq!(src.len(), dst.len(), "src and dst must have equal length");
    let n = src.len();
    let mut st = HungarianState::new(src, dst);
    for i in 1..=n {
        st.augment(i);
    }
    let mut assign = vec![0_usize; n];
    for j in 1..=n {
        if st.p[j] > 0 {
            assign[st.p[j] - 1] = j - 1;
        }
    }
    assign
}

/// Interactive Score-Based Diffusion SDE & Wasserstein-2 OT visualizer.
#[derive(Debug, Clone)]
pub struct DiffusionSim {
    pub camera: Camera3D,
    scenario: DiffusionScenario,
    modes: Vec<[f64; 2]>,
    beta_min: f64,
    beta_max: f64,
    /// Reverse Probability Flow ODE paths `[particle][step]` from `t = 0` to `t = 1`.
    ode_paths: Vec<[[f64; 2]; ODE_STEPS + 1]>,
    /// Straight Wasserstein-2 OT endpoints `(x0, x1)` for each particle.
    ot_pairs: Vec<([f64; 2], [f64; 2])>,
    w2_action: f64,
    ode_action: f64,
    vp_max_err: f64,
    t_cursor: f64,
    direction: f64,
    steps: u64,
}

impl DiffusionSim {
    #[must_use]
    pub fn new() -> Self {
        let mut sim = Self {
            camera: Camera3D::new(0.55, 0.42, 3.8, Vec3::default()),
            scenario: DiffusionScenario::ForwardOuAndReverseOde,
            modes: Vec::new(),
            beta_min: 0.1,
            beta_max: 6.0,
            ode_paths: Vec::new(),
            ot_pairs: Vec::new(),
            w2_action: 0.0,
            ode_action: 0.0,
            vp_max_err: 0.0,
            t_cursor: 1.0,
            direction: -1.0,
            steps: 0,
        };
        sim.rebuild();
        sim
    }

    pub fn reset(&mut self) {
        self.camera = Camera3D::new(0.55, 0.42, 3.8, Vec3::default());
        self.scenario = DiffusionScenario::ForwardOuAndReverseOde;
        self.t_cursor = 1.0;
        self.direction = -1.0;
        self.steps = 0;
        self.rebuild();
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.rebuild();
    }

    fn rebuild(&mut self) {
        let (mode_count, beta_max) = match self.scenario {
            DiffusionScenario::FourModeHighBeta => (4_usize, 10.0),
            _ => (8_usize, 6.0),
        };
        self.beta_max = beta_max;
        self.modes.clear();
        for k in 0..mode_count {
            let ang = (k as f64 / mode_count as f64) * std::f64::consts::TAU;
            self.modes.push([0.92 * ang.cos(), 0.92 * ang.sin()]);
        }

        // Deterministic Gaussian prior samples via Box-Muller on Xorshift64.
        let mut rng = Xorshift64::new(0xD1FF_0510 + mode_count as u64);
        let mut prior = Vec::with_capacity(N_PARTICLES);
        for _ in 0..N_PARTICLES {
            let u1 = f64::from(rng.next_f32()).max(1e-6);
            let u2 = f64::from(rng.next_f32());
            let rad = (-2.0 * u1.ln()).sqrt() * 0.85;
            let th = std::f64::consts::TAU * u2;
            prior.push([rad * th.cos(), rad * th.sin()]);
        }

        let sigma0 = 0.08_f64;
        let dt = 1.0 / (ODE_STEPS as f64);
        self.ode_paths.clear();
        let mut x0_samples = Vec::with_capacity(N_PARTICLES);
        let mut total_ode_action = 0.0_f64;

        for &x_start in &prior {
            let mut path = [[0.0_f64; 2]; ODE_STEPS + 1];
            path[ODE_STEPS] = x_start;
            let mut x = x_start;
            let mut path_action = 0.0_f64;
            for step in (0..ODE_STEPS).rev() {
                let t_hi = f64::from((step + 1) as u32) * dt;
                let t_lo = f64::from(step as u32) * dt;
                // Heun RK2 step backward from t_hi to t_lo.
                let v1 =
                    pf_ode_velocity(x, t_hi, &self.modes, sigma0, self.beta_min, self.beta_max);
                let x_pred = [x[0] - dt * v1[0], x[1] - dt * v1[1]];
                let v2 = pf_ode_velocity(
                    x_pred,
                    t_lo,
                    &self.modes,
                    sigma0,
                    self.beta_min,
                    self.beta_max,
                );
                let vx = f64::midpoint(v1[0], v2[0]);
                let vy = f64::midpoint(v1[1], v2[1]);
                path_action += (vx * vx + vy * vy) * dt;
                x = [x[0] - dt * vx, x[1] - dt * vy];
                path[step] = x;
            }
            total_ode_action += path_action;
            x0_samples.push(x);
            self.ode_paths.push(path);
        }

        // Exact Wasserstein-2 OT matching between generated endpoints x0 and prior x1.
        let perm = hungarian_w2_assignment(&x0_samples, &prior);
        self.ot_pairs.clear();
        let mut total_w2 = 0.0_f64;
        for i in 0..N_PARTICLES {
            let a = x0_samples[i];
            let b = prior[perm[i]];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            total_w2 += dx * dx + dy * dy;
            self.ot_pairs.push((a, b));
        }

        self.ode_action = total_ode_action / (N_PARTICLES as f64);
        self.w2_action = total_w2 / (N_PARTICLES as f64);

        let mut max_vp = 0.0_f64;
        for s in 0..=ODE_STEPS {
            let t = (s as f64) / (ODE_STEPS as f64);
            let (_, alpha, sigma_sq) = vp_schedule(t, self.beta_min, self.beta_max);
            let err = (alpha * alpha + sigma_sq - 1.0).abs();
            if err > max_vp {
                max_vp = err;
            }
        }
        self.vp_max_err = max_vp;
    }

    pub fn step(&mut self, dt_sec: f32) {
        self.steps = self.steps.saturating_add(1);
        self.t_cursor += self.direction * f64::from(dt_sec) * 0.35;
        if self.t_cursor <= 0.0 {
            self.t_cursor = 0.0;
            self.direction = 1.0;
        } else if self.t_cursor >= 1.0 {
            self.t_cursor = 1.0;
            self.direction = -1.0;
        }
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub const fn scenario(&self) -> DiffusionScenario {
        self.scenario
    }

    #[must_use]
    pub const fn w2_action(&self) -> f64 {
        self.w2_action
    }

    #[must_use]
    pub const fn ode_action(&self) -> f64 {
        self.ode_action
    }

    #[must_use]
    pub const fn vp_max_err(&self) -> f64 {
        self.vp_max_err
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        if self.vp_max_err < 1e-6 && self.w2_action <= self.ode_action + 1e-9 {
            format!(
                "VP alpha^2+sigma^2=1 · A_OT={:.3} <= A_ODE={:.3}",
                self.w2_action, self.ode_action
            )
        } else {
            "DIFFUSION OT BOUND VIOLATION".into()
        }
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        let (_, alpha, sigma_sq) = vp_schedule(self.t_cursor, self.beta_min, self.beta_max);
        format!(
            "t={:.2} · alpha={alpha:.2} · sigma={:.2} · W2={:.3}",
            self.t_cursor,
            sigma_sq.sqrt(),
            self.w2_action.sqrt()
        )
    }

    pub fn build_scene(&self, batch: &mut SceneBatch) {
        batch.clear();
        batch.point_size = 8.0;

        // Ground t=0 and prior t=1 reference circles in space-time (x1, z_t, x2).
        for &(y_plane, rad, col) in &[(-0.8_f32, 0.95_f32, BLUE), (0.8_f32, 1.05_f32, BORDER)] {
            for k in 0..48_u16 {
                let a0 = (f32::from(k) / 48.0) * TAU;
                let a1 = (f32::from(k + 1) / 48.0) * TAU;
                batch.push_line(
                    Vec3::new(rad * a0.cos(), y_plane, rad * a0.sin()),
                    Vec3::new(rad * a1.cos(), y_plane, rad * a1.sin()),
                    col,
                    0.5,
                );
            }
        }

        // Target GMM modes at t=0 (y = -0.8).
        for m in &self.modes {
            batch.push_point(Vec3::new(m[0] as f32, -0.8, m[1] as f32), EMERALD, 1.0);
        }

        let frac = self.t_cursor * (ODE_STEPS as f64);
        let lo = (frac.floor() as usize).min(ODE_STEPS - 1);
        let blend = (frac - (lo as f64)) as f32;

        // Draw PF-ODE curved trajectories + animated particles.
        for path in &self.ode_paths {
            for s in 0..ODE_STEPS {
                let y0 = -0.8 + 1.6 * (s as f32 / ODE_STEPS as f32);
                let y1 = -0.8 + 1.6 * ((s + 1) as f32 / ODE_STEPS as f32);
                batch.push_line(
                    Vec3::new(path[s][0] as f32, y0, path[s][1] as f32),
                    Vec3::new(path[s + 1][0] as f32, y1, path[s + 1][1] as f32),
                    AMBER,
                    0.45,
                );
            }
            let p0 = path[lo];
            let p1 = path[lo + 1];
            let px = p0[0] as f32 + (p1[0] - p0[0]) as f32 * blend;
            let pz = p0[1] as f32 + (p1[1] - p0[1]) as f32 * blend;
            let py = -0.8 + 1.6 * (self.t_cursor as f32);
            batch.push_point(Vec3::new(px, py, pz), AMBER, 0.96);
        }

        // Draw straight Wasserstein-2 OT geodesic couplings.
        let show_ot = matches!(
            self.scenario,
            DiffusionScenario::W2OtVsCurvedOde | DiffusionScenario::FourModeHighBeta
        ) || self.direction < 0.0;
        if show_ot {
            for &(a, b) in &self.ot_pairs {
                batch.push_line(
                    Vec3::new(a[0] as f32, -0.8, a[1] as f32),
                    Vec3::new(b[0] as f32, 0.8, b[1] as f32),
                    EMERALD,
                    0.55,
                );
                let t = self.t_cursor as f32;
                let gx = a[0] as f32 * (1.0 - t) + b[0] as f32 * t;
                let gz = a[1] as f32 * (1.0 - t) + b[1] as f32 * t;
                batch.push_point(Vec3::new(gx, -0.8 + 1.6 * t, gz), EMERALD, 0.92);
            }
        }
    }
}

impl Default for DiffusionSim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn vp_sde_identity_score_and_w2_ot_action_bound_hold() {
        for step in 0..=20 {
            let t = f64::from(step) / 20.0;
            let (_, alpha, sigma_sq) = vp_schedule(t, 0.1, 6.0);
            assert!((alpha * alpha + sigma_sq - 1.0).abs() < 1e-6);
        }

        // Exact score vanishes at symmetric origin for symmetric ring modes.
        let modes = [[1.0, 0.0], [-1.0, 0.0], [0.0, 1.0], [0.0, -1.0]];
        let sc = gmm_score([0.0, 0.0], 0.5, &modes, 0.1, 0.1, 6.0);
        assert!(sc[0].abs() < 1e-12 && sc[1].abs() < 1e-12);

        // Hungarian assignment yields strictly optimal permutation (zero swap gain).
        let src = [[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]];
        let dst = [[0.1, 2.1], [0.1, 0.1], [2.1, 0.1]];
        let perm = hungarian_w2_assignment(&src, &dst);
        assert_eq!(perm, vec![1, 2, 0]);
    }

    #[test]
    fn diffusion_sim_scenarios_satisfy_benamou_brenier_bound() {
        let mut sim = DiffusionSim::default();
        let mut batch = SceneBatch::new();
        for _ in 0..3 {
            assert!(!sim.scenario().label().is_empty());
            assert!(sim.vp_max_err() < 1e-6);
            assert!(sim.w2_action() <= sim.ode_action() + 1e-9);
            for _ in 0..30 {
                sim.step(0.25);
                sim.build_scene(&mut batch);
            }
            assert!(!batch.lines.is_empty());
            assert!(!batch.points.is_empty());
            assert!(!sim.invariant_readout().is_empty());
            assert!(!sim.metric_readout().is_empty());
            sim.cycle_scenario();
        }
        sim.vp_max_err = 1.0;
        assert_eq!(sim.invariant_readout(), "DIFFUSION OT BOUND VIOLATION");
        sim.reset();
        assert_eq!(sim.steps(), 0);
        assert_eq!(sim.scenario(), DiffusionScenario::ForwardOuAndReverseOde);
    }
}

#[cfg(test)]
mod vp_clamp_tests {
    use super::*;

    #[test]
    fn negative_t_clamps_to_zero_alpha_and_beta() {
        let at_zero = vp_schedule(0.0, 0.1, 6.0);
        let below = vp_schedule(-0.5, 0.1, 6.0);
        assert_eq!(below.0.to_bits(), at_zero.0.to_bits());
        assert_eq!(below.1.to_bits(), at_zero.1.to_bits());
        assert_eq!(below.2.to_bits(), at_zero.2.to_bits());
        assert_eq!(at_zero.1.to_bits(), 1.0_f64.to_bits());
        assert!((below.0 - 0.1).abs() < 1e-12);
    }

    #[test]
    fn large_t_clamps_to_one_alpha_and_beta() {
        let at_one = vp_schedule(1.0, 0.1, 6.0);
        let above = vp_schedule(1.5, 0.1, 6.0);
        assert_eq!(above.0.to_bits(), at_one.0.to_bits());
        assert_eq!(above.1.to_bits(), at_one.1.to_bits());
        assert_eq!(above.2.to_bits(), at_one.2.to_bits());
        assert!((at_one.0 - 6.0).abs() < 1e-9);
    }

    #[test]
    fn sigma_sq_floor_holds_at_zero_time() {
        let (_, alpha, sigma_sq) = vp_schedule(0.0, 0.1, 6.0);
        assert_eq!(alpha.to_bits(), 1.0_f64.to_bits());
        assert_eq!(sigma_sq.to_bits(), 1e-7_f64.to_bits());
    }
}
