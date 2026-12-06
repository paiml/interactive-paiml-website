//! 2D 128x128 CPU `f32` Zero-Alloc Stam Stable Fluids Vortex Shedding (`fluid_vortex_2d`).
//!
//! Simulates incompressible 2D flow around a cylinder obstacle with Jacobi pressure
//! projection, semi-Lagrangian advection, and multi-channel Obsidian/Amber/Cyan/Emerald dye.

/// Grid resolution along each axis (`128x128`).
pub const GRID_N: usize = 128;
const CELLS: usize = GRID_N * GRID_N;
const JACOBI_ITERS: usize = 16;

/// Cylinder center and radius in normalized `[0, 1]` coordinates.
const CYL_CX: f32 = 0.28;
const CYL_CY: f32 = 0.50;
const CYL_R: f32 = 0.085;

/// Flow scenario mode toggled via `[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FluidScenario {
    /// Classic von Kármán vortex street behind cylinder obstacle.
    KarmanVortex = 0,
    /// High-Reynolds focused jet with intense Amber/Emerald shear vortices.
    HighReJet = 1,
    /// Dual counter-flowing jets creating a swirling dipole around the cylinder.
    DualVortex = 2,
}

impl FluidScenario {
    #[must_use]
    pub fn next(self) -> Self {
        match self {
            Self::KarmanVortex => Self::HighReJet,
            Self::HighReJet => Self::DualVortex,
            Self::DualVortex => Self::KarmanVortex,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::KarmanVortex => "Karman Street",
            Self::HighReJet => "High-Re Jet",
            Self::DualVortex => "Dual Vortex",
        }
    }
}

/// Zero-allocation 2D incompressible Stam Stable Fluids solver.
pub struct FluidSim {
    scenario: FluidScenario,
    u: Vec<f32>,
    v: Vec<f32>,
    u0: Vec<f32>,
    v0: Vec<f32>,
    dye_a: Vec<f32>,
    dye_b: Vec<f32>,
    dye_a0: Vec<f32>,
    dye_b0: Vec<f32>,
    div: Vec<f32>,
    p: Vec<f32>,
    p_tmp: Vec<f32>,
    solid: Vec<u8>,
    rgba: Vec<u8>,
    sim_time: f32,
    steps: u64,
    pre_proj_div: f32,
    post_proj_div: f32,
    max_vorticity: f32,
}

impl FluidSim {
    /// Allocate all solver grids once; subsequent `step` and `render_rgba` calls allocate nothing.
    #[must_use]
    pub fn new(scenario: FluidScenario) -> Self {
        let mut solid = vec![0_u8; CELLS];
        let cx = CYL_CX * (GRID_N as f32);
        let cy = CYL_CY * (GRID_N as f32);
        let r2 = (CYL_R * (GRID_N as f32)).powi(2);

        for y in 0..GRID_N {
            for x in 0..GRID_N {
                let dx = (x as f32) - cx;
                let dy = (y as f32) - cy;
                if dx * dx + dy * dy <= r2 {
                    solid[idx(x, y)] = 1;
                }
            }
        }

        let mut sim = Self {
            scenario,
            u: vec![0.0; CELLS],
            v: vec![0.0; CELLS],
            u0: vec![0.0; CELLS],
            v0: vec![0.0; CELLS],
            dye_a: vec![0.0; CELLS],
            dye_b: vec![0.0; CELLS],
            dye_a0: vec![0.0; CELLS],
            dye_b0: vec![0.0; CELLS],
            div: vec![0.0; CELLS],
            p: vec![0.0; CELLS],
            p_tmp: vec![0.0; CELLS],
            solid,
            rgba: vec![0_u8; CELLS * 4],
            sim_time: 0.0,
            steps: 0,
            pre_proj_div: 0.0,
            post_proj_div: 0.0,
            max_vorticity: 0.0,
        };
        sim.seed_inflow();
        sim.render_rgba();
        sim
    }

    /// Clear velocity and dye fields without reallocating.
    pub fn reset(&mut self) {
        self.u.fill(0.0);
        self.v.fill(0.0);
        self.u0.fill(0.0);
        self.v0.fill(0.0);
        self.dye_a.fill(0.0);
        self.dye_b.fill(0.0);
        self.dye_a0.fill(0.0);
        self.dye_b0.fill(0.0);
        self.div.fill(0.0);
        self.p.fill(0.0);
        self.p_tmp.fill(0.0);
        self.sim_time = 0.0;
        self.steps = 0;
        self.pre_proj_div = 0.0;
        self.post_proj_div = 0.0;
        self.max_vorticity = 0.0;
        self.seed_inflow();
        self.render_rgba();
    }

    /// Cycle flow scenario and reset fields.
    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    #[must_use]
    pub const fn scenario(&self) -> FluidScenario {
        self.scenario
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub const fn pre_projection_divergence(&self) -> f32 {
        self.pre_proj_div
    }

    #[must_use]
    pub const fn post_projection_divergence(&self) -> f32 {
        self.post_proj_div
    }

    #[must_use]
    pub fn rgba_buffer(&self) -> &[u8] {
        &self.rgba
    }

    #[must_use]
    pub fn velocity_u(&self) -> &[f32] {
        &self.u
    }

    #[must_use]
    pub fn velocity_v(&self) -> &[f32] {
        &self.v
    }

    #[must_use]
    pub fn dye_channels(&self) -> (&[f32], &[f32]) {
        (&self.dye_a, &self.dye_b)
    }

    /// Inject interactive pointer impulse & glowing dye at normalized canvas coords `[0, 1]`.
    pub fn inject_impulse(&mut self, nx: f32, ny: f32, dx: f32, dy: f32) {
        if !nx.is_finite() || !ny.is_finite() || !dx.is_finite() || !dy.is_finite() {
            return;
        }
        let cx = ((nx.clamp(0.02, 0.98)) * ((GRID_N - 1) as f32)) as isize;
        let cy = ((ny.clamp(0.02, 0.98)) * ((GRID_N - 1) as f32)) as isize;
        let fx = dx.clamp(-2.5, 2.5) * 28.0;
        let fy = dy.clamp(-2.5, 2.5) * 28.0;

        for oy in -3..=3_isize {
            for ox in -3..=3_isize {
                let x = (cx + ox).clamp(1, (GRID_N - 2) as isize) as usize;
                let y = (cy + oy).clamp(1, (GRID_N - 2) as isize) as usize;
                let i = idx(x, y);
                if self.solid[i] == 0 && ox * ox + oy * oy <= 9 {
                    let w = 1.0 - ((ox * ox + oy * oy) as f32) / 10.0;
                    self.u[i] = (self.u[i] + fx * w).clamp(-45.0, 45.0);
                    self.v[i] = (self.v[i] + fy * w).clamp(-45.0, 45.0);
                    self.dye_a[i] = (self.dye_a[i] + 0.85 * w).clamp(0.0, 1.5);
                }
            }
        }
    }

    fn seed_inflow(&mut self) {
        let sway = (self.sim_time * 3.2).sin();
        for y in 2..(GRID_N - 2) {
            let yn = (y as f32) / (GRID_N as f32);
            for x in 1..=3 {
                let cell = idx(x, y);
                if self.solid[cell] == 0 {
                    self.seed_inflow_cell(cell, yn, sway);
                }
            }
        }
    }

    fn seed_inflow_cell(&mut self, cell: usize, yn: f32, sway: f32) {
        let dy = yn - 0.5;
        match self.scenario {
            FluidScenario::KarmanVortex => {
                self.u[cell] = 22.0;
                self.v[cell] = sway * 1.4;
                if dy.abs() < 0.14 {
                    self.dye_a[cell] = if dy > 0.0 { 1.0 } else { 0.35 };
                    self.dye_b[cell] = if dy <= 0.0 { 1.0 } else { 0.30 };
                }
            }
            FluidScenario::HighReJet => {
                let jet = (-dy * dy / 0.012).exp();
                self.u[cell] = 10.0 + 24.0 * jet;
                self.v[cell] = sway * 2.2 * jet;
                if jet > 0.25 {
                    self.dye_a[cell] = jet;
                    self.dye_b[cell] = 0.65 * jet;
                }
            }
            FluidScenario::DualVortex => {
                let upper = (-(yn - 0.32).powi(2) / 0.008).exp();
                let lower = (-(yn - 0.68).powi(2) / 0.008).exp();
                self.u[cell] = 24.0 * (upper + lower);
                self.v[cell] = 4.0 * (upper - lower) + sway * 0.8;
                if upper > 0.2 {
                    self.dye_a[cell] = upper;
                }
                if lower > 0.2 {
                    self.dye_b[cell] = lower;
                }
            }
        }
    }

    /// Advance the incompressible fluid simulation by one timestep (zero allocations).
    pub fn step(&mut self, dt_sec: f32) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.002, 0.025);
        self.sim_time += dt;
        self.seed_inflow();
        self.enforce_velocity_bc();

        // 1. Velocity self-advection.
        self.u0.copy_from_slice(&self.u);
        self.v0.copy_from_slice(&self.v);
        advect_field(
            &self.u0,
            &self.u0,
            &self.v0,
            &self.solid,
            &mut self.u,
            dt,
            0.998,
        );
        advect_field(
            &self.v0,
            &self.u0,
            &self.v0,
            &self.solid,
            &mut self.v,
            dt,
            0.998,
        );
        self.enforce_velocity_bc();

        // 2. Measure pre-projection divergence, run Jacobi pressure projection, re-measure.
        self.pre_proj_div = self.max_divergence();
        self.project_pressure();
        self.post_proj_div = self.max_divergence();

        // 3. Advect dye channels with gentle decay.
        self.dye_a0.copy_from_slice(&self.dye_a);
        self.dye_b0.copy_from_slice(&self.dye_b);
        advect_field(
            &self.dye_a0,
            &self.u,
            &self.v,
            &self.solid,
            &mut self.dye_a,
            dt,
            0.993,
        );
        advect_field(
            &self.dye_b0,
            &self.u,
            &self.v,
            &self.solid,
            &mut self.dye_b,
            dt,
            0.993,
        );

        self.compute_max_vorticity();
        self.steps = self.steps.saturating_add(1);
    }

    /// Compute `|∇·u|_∞` across interior fluid cells.
    #[must_use]
    pub fn max_divergence(&self) -> f32 {
        let mut max_d = 0.0_f32;
        for y in 1..(GRID_N - 1) {
            for x in 1..(GRID_N - 1) {
                let i = idx(x, y);
                if self.solid[i] != 0 {
                    continue;
                }
                let d = f32::midpoint(
                    self.u[idx(x + 1, y)] - self.u[idx(x - 1, y)],
                    self.v[idx(x, y + 1)] - self.v[idx(x, y - 1)],
                );
                let ad = d.abs();
                if ad.is_finite() && ad > max_d {
                    max_d = ad;
                }
            }
        }
        max_d
    }

    /// Run Jacobi Poisson pressure solver and subtract `∇p` from `(u, v)`.
    pub fn project_pressure(&mut self) {
        self.compute_divergence_rhs();
        for _ in 0..JACOBI_ITERS {
            self.jacobi_step();
        }
        self.subtract_pressure_gradient();
        self.enforce_velocity_bc();
    }

    fn compute_divergence_rhs(&mut self) {
        self.div.fill(0.0);
        self.p.fill(0.0);
        for y in 1..(GRID_N - 1) {
            for x in 1..(GRID_N - 1) {
                let cell = idx(x, y);
                if self.solid[cell] == 0 {
                    self.div[cell] = -0.5
                        * ((self.u[idx(x + 1, y)] - self.u[idx(x - 1, y)])
                            + (self.v[idx(x, y + 1)] - self.v[idx(x, y - 1)]));
                }
            }
        }
    }

    fn jacobi_step(&mut self) {
        for y in 1..(GRID_N - 1) {
            for x in 1..(GRID_N - 1) {
                let cell = idx(x, y);
                if self.solid[cell] != 0 {
                    self.p_tmp[cell] = 0.0;
                    continue;
                }
                let pl = pressure_sample(&self.p, &self.solid, cell, idx(x - 1, y));
                let pr = pressure_sample(&self.p, &self.solid, cell, idx(x + 1, y));
                let pd = pressure_sample(&self.p, &self.solid, cell, idx(x, y - 1));
                let pu = pressure_sample(&self.p, &self.solid, cell, idx(x, y + 1));
                self.p_tmp[cell] = (self.div[cell] + pl + pr + pd + pu) * 0.25;
            }
        }
        std::mem::swap(&mut self.p, &mut self.p_tmp);
        apply_pressure_bc(&mut self.p);
    }

    fn subtract_pressure_gradient(&mut self) {
        for y in 1..(GRID_N - 1) {
            for x in 1..(GRID_N - 1) {
                let cell = idx(x, y);
                if self.solid[cell] != 0 {
                    continue;
                }
                let pl = pressure_sample(&self.p, &self.solid, cell, idx(x - 1, y));
                let pr = pressure_sample(&self.p, &self.solid, cell, idx(x + 1, y));
                let pd = pressure_sample(&self.p, &self.solid, cell, idx(x, y - 1));
                let pu = pressure_sample(&self.p, &self.solid, cell, idx(x, y + 1));
                self.u[cell] = (self.u[cell] - 0.5 * (pr - pl)).clamp(-50.0, 50.0);
                self.v[cell] = (self.v[cell] - 0.5 * (pu - pd)).clamp(-50.0, 50.0);
            }
        }
    }

    fn enforce_velocity_bc(&mut self) {
        // Top/bottom free-slip walls; right open outflow; left inflow preserved.
        for x in 0..GRID_N {
            let top = idx(x, 0);
            let bot = idx(x, GRID_N - 1);
            self.u[top] = self.u[idx(x, 1)];
            self.v[top] = 0.0;
            self.u[bot] = self.u[idx(x, GRID_N - 2)];
            self.v[bot] = 0.0;
        }
        for y in 0..GRID_N {
            let right = idx(GRID_N - 1, y);
            let prev = idx(GRID_N - 2, y);
            self.u[right] = self.u[prev];
            self.v[right] = self.v[prev];
        }
        for i in 0..CELLS {
            if self.solid[i] != 0 {
                self.u[i] = 0.0;
                self.v[i] = 0.0;
                self.dye_a[i] = 0.0;
                self.dye_b[i] = 0.0;
            }
        }
    }

    fn compute_max_vorticity(&mut self) {
        let mut max_w = 0.0_f32;
        for y in 1..(GRID_N - 1) {
            for x in 1..(GRID_N - 1) {
                let i = idx(x, y);
                if self.solid[i] != 0 {
                    continue;
                }
                let w = 0.5
                    * ((self.v[idx(x + 1, y)] - self.v[idx(x - 1, y)])
                        - (self.u[idx(x, y + 1)] - self.u[idx(x, y - 1)]));
                let aw = w.abs();
                if aw.is_finite() && aw > max_w {
                    max_w = aw;
                }
            }
        }
        self.max_vorticity = max_w;
    }

    /// Render the `128x128` fluid field into the pre-allocated RGBA buffer (zero allocations).
    pub fn render_rgba(&mut self) {
        for y in 0..GRID_N {
            for x in 0..GRID_N {
                let px = idx(x, y) * 4;
                let color = self.shade_cell(x, y);
                self.rgba[px..px + 4].copy_from_slice(&color);
            }
        }
    }

    fn is_solid_rim(&self, x: usize, y: usize) -> bool {
        if x == 0 || x + 1 >= GRID_N || y == 0 || y + 1 >= GRID_N {
            return false;
        }
        self.solid[idx(x - 1, y)] == 0
            || self.solid[idx(x + 1, y)] == 0
            || self.solid[idx(x, y - 1)] == 0
            || self.solid[idx(x, y + 1)] == 0
    }

    fn shade_cell(&self, x: usize, y: usize) -> [u8; 4] {
        let cell = idx(x, y);
        if self.solid[cell] != 0 {
            return if self.is_solid_rim(x, y) {
                [56, 189, 248, 255]
            } else {
                [18, 22, 28, 255]
            };
        }

        let dye_a = self.dye_a[cell].clamp(0.0, 1.2);
        let dye_b = self.dye_b[cell].clamp(0.0, 1.2);
        let spd = self.u[cell].hypot(self.v[cell]);
        let shear = ((spd - 16.0).abs() * 0.035).clamp(0.0, 0.55);

        // Obsidian #0a0a0a base + Amber #ffb000 (dye_a) + Cyan #38bdf8 (dye_b) + Emerald #00d26a (shear).
        let red = (10.0 + 245.0 * dye_a + 46.0 * dye_b + 12.0 * shear).clamp(0.0, 255.0);
        let green = (10.0 + 166.0 * dye_a + 179.0 * dye_b + 195.0 * shear).clamp(0.0, 255.0);
        let blue = (10.0 + 18.0 * dye_a + 238.0 * dye_b + 96.0 * shear).clamp(0.0, 255.0);
        [red as u8, green as u8, blue as u8, 255]
    }

    /// Format `[data-sim-invariant]` readout.
    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!(
            "{} · |∇·u|∞ {:.3}",
            self.scenario.label(),
            self.post_proj_div
        )
    }

    /// Format `[data-sim-metric]` readout.
    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!("{GRID_N}×{GRID_N} · ωmax {:.1}", self.max_vorticity)
    }
}

#[inline]
const fn idx(x: usize, y: usize) -> usize {
    y * GRID_N + x
}

#[inline]
fn pressure_sample(p: &[f32], solid: &[u8], center: usize, neighbor: usize) -> f32 {
    if solid[neighbor] != 0 {
        p[center]
    } else {
        p[neighbor]
    }
}

fn apply_pressure_bc(p: &mut [f32]) {
    for x in 1..(GRID_N - 1) {
        p[idx(x, 0)] = p[idx(x, 1)];
        p[idx(x, GRID_N - 1)] = p[idx(x, GRID_N - 2)];
    }
    for y in 0..GRID_N {
        p[idx(0, y)] = p[idx(1, y)];
        p[idx(GRID_N - 1, y)] = 0.0;
    }
}

fn advect_field(
    src: &[f32],
    u: &[f32],
    v: &[f32],
    solid: &[u8],
    dst: &mut [f32],
    dt: f32,
    decay: f32,
) {
    let max_coord = (GRID_N - 2) as f32 + 0.5;
    for y in 1..(GRID_N - 1) {
        for x in 1..(GRID_N - 1) {
            let i = idx(x, y);
            if solid[i] != 0 {
                dst[i] = 0.0;
                continue;
            }
            let bx = ((x as f32) - dt * u[i]).clamp(0.5, max_coord);
            let by = ((y as f32) - dt * v[i]).clamp(0.5, max_coord);
            let x0 = bx as usize;
            let y0 = by as usize;
            let x1 = (x0 + 1).min(GRID_N - 1);
            let y1 = (y0 + 1).min(GRID_N - 1);
            let sx = bx - (x0 as f32);
            let sy = by - (y0 as f32);

            let v00 = src[idx(x0, y0)];
            let v10 = src[idx(x1, y0)];
            let v01 = src[idx(x0, y1)];
            let v11 = src[idx(x1, y1)];
            let top = v00 + sx * (v10 - v00);
            let bot = v01 + sx * (v11 - v01);
            let val = (top + sy * (bot - top)) * decay;
            dst[i] = if val.is_finite() { val } else { 0.0 };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fluid_velocity_and_dye_stay_finite_and_projection_reduces_divergence() {
        let mut sim = FluidSim::new(FluidScenario::KarmanVortex);
        // Inject a strong localized divergence spike to verify Jacobi projection strictly reduces |∇·u|∞.
        sim.inject_impulse(0.55, 0.50, 1.8, -1.2);
        let div_before = sim.max_divergence();
        assert!(
            div_before > 1.0,
            "expected nonzero divergence before projection"
        );

        sim.project_pressure();
        let div_after = sim.max_divergence();
        assert!(
            div_after < div_before,
            "post-projection max divergence ({div_after}) must be strictly less than pre-projection ({div_before})"
        );

        for _ in 0..40 {
            sim.step(1.0 / 60.0);
            assert!(
                sim.post_projection_divergence() < sim.pre_projection_divergence(),
                "each step's Jacobi projection must strictly reduce max divergence"
            );
        }

        assert!(sim.velocity_u().iter().all(|v| v.is_finite()));
        assert!(sim.velocity_v().iter().all(|v| v.is_finite()));
        let (da, db) = sim.dye_channels();
        assert!(da.iter().all(|v| v.is_finite()));
        assert!(db.iter().all(|v| v.is_finite()));

        sim.render_rgba();
        assert_eq!(sim.rgba_buffer().len(), GRID_N * GRID_N * 4);
    }

    #[test]
    fn fluid_scenarios_cycle_and_reset_cleanly() {
        let mut sim = FluidSim::new(FluidScenario::KarmanVortex);
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), FluidScenario::HighReJet);
        sim.step(0.016);
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), FluidScenario::DualVortex);
        sim.step(0.016);
        assert!(sim.velocity_u().iter().all(|v| v.is_finite()));
    }
}
