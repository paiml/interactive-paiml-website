//! 2D Position-Based / Verlet Fur Strand Dynamics (`verlet_fur_2d`).
//!
//! Uses a fixed-size zero-allocation buffer (`36` strands x `8` nodes = `288`
//! nodes) with damped Verlet integration, wind + gravity forces, root bend
//! stiffness, and Gauss-Seidel distance constraint projection.

/// Number of fur strands anchored along the pelt ridge.
pub const STRAND_COUNT: usize = 36;
/// Nodes per strand (index `0` is pinned root follicle).
pub const NODES_PER_STRAND: usize = 8;
/// Fixed buffer node count (`288` nodes, zero heap allocation).
pub const TOTAL_NODES: usize = STRAND_COUNT * NODES_PER_STRAND;
/// Normalized segment rest length in `[0, 1]` viewport units.
pub const SEG_REST_LEN: f32 = 0.056;
/// Fixed ring buffer size for constraint error sparkline.
pub const ERR_HIST_LEN: usize = 64;

const SOLVER_ITERS: usize = 16;

/// Wind/gravity scenario toggled via `button[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FurScenario {
    /// Steady laminar breeze + downward gravity.
    GentleBreeze = 0,
    /// Oscillating turbulent cross-gust curls across strands.
    VortexGust = 1,
    /// Zero-gravity float with gentle alternating drift.
    ZeroGFloat = 2,
}

impl FurScenario {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::GentleBreeze => Self::VortexGust,
            Self::VortexGust => Self::ZeroGFloat,
            Self::ZeroGFloat => Self::GentleBreeze,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::GentleBreeze => "Gentle Breeze",
            Self::VortexGust => "Vortex Gust",
            Self::ZeroGFloat => "Zero-G Float",
        }
    }
}

/// Single Verlet particle in 2D normalized `[0, 1]^2` canvas space.
#[derive(Clone, Copy, Debug, Default)]
pub struct FurNode {
    pub x: f32,
    pub y: f32,
    pub prev_x: f32,
    pub prev_y: f32,
}

/// Zero-allocation fixed-buffer 2D Position-Based / Verlet fur simulator.
pub struct VerletFurSim {
    scenario: FurScenario,
    nodes: [FurNode; TOTAL_NODES],
    anchors: [(f32, f32, f32); STRAND_COUNT],
    err_history: [f32; ERR_HIST_LEN],
    err_head: usize,
    pointer_force: (f32, f32, f32, f32), // (nx, ny, fx, fy)
    sim_time: f32,
    wind_speed: f32,
    max_stretch_err: f32,
    steps: u64,
}

impl VerletFurSim {
    #[must_use]
    pub fn new(scenario: FurScenario) -> Self {
        let mut nodes = [FurNode::default(); TOTAL_NODES];
        let mut anchors = [(0.0_f32, 0.0_f32, 0.0_f32); STRAND_COUNT];

        for s in 0..STRAND_COUNT {
            let t = (s as f32) / ((STRAND_COUNT - 1) as f32);
            let ax = 0.10 + 0.80 * t;
            let arch = 1.0 - ((t - 0.5) * 2.0).powi(2);
            let ay = 0.79 - 0.08 * arch;
            let rest_angle = -core::f32::consts::FRAC_PI_2 + (t - 0.5) * 0.72;
            anchors[s] = (ax, ay, rest_angle);

            for j in 0..NODES_PER_STRAND {
                let d = (j as f32) * SEG_REST_LEN;
                let x = ax + rest_angle.cos() * d;
                let y = ay + rest_angle.sin() * d;
                nodes[s * NODES_PER_STRAND + j] = FurNode {
                    x,
                    y,
                    prev_x: x,
                    prev_y: y,
                };
            }
        }

        Self {
            scenario,
            nodes,
            anchors,
            err_history: [0.0; ERR_HIST_LEN],
            err_head: 0,
            pointer_force: (0.5, 0.5, 0.0, 0.0),
            sim_time: 0.0,
            wind_speed: 1.0,
            max_stretch_err: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::new(sc);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
    }

    #[must_use]
    pub const fn scenario(&self) -> FurScenario {
        self.scenario
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub const fn nodes(&self) -> &[FurNode; TOTAL_NODES] {
        &self.nodes
    }

    #[must_use]
    pub const fn anchors(&self) -> &[(f32, f32, f32); STRAND_COUNT] {
        &self.anchors
    }

    #[must_use]
    pub const fn max_stretch_error(&self) -> f32 {
        self.max_stretch_err
    }

    #[must_use]
    pub const fn wind_speed(&self) -> f32 {
        self.wind_speed
    }

    #[must_use]
    pub const fn error_history(&self) -> (&[f32; ERR_HIST_LEN], usize) {
        (&self.err_history, self.err_head)
    }

    /// Inject a pointer comb/wind impulse in normalized canvas coordinates `[0, 1]`.
    pub fn apply_pointer_wind(&mut self, nx: f32, ny: f32, dx: f32, dy: f32) {
        if !nx.is_finite() || !ny.is_finite() || !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.pointer_force = (
            nx.clamp(0.0, 1.0),
            ny.clamp(0.0, 1.0),
            dx.clamp(-4.0, 4.0) * 6.5,
            dy.clamp(-4.0, 4.0) * 6.5,
        );
    }

    fn wind_at(&self, x: f32, y: f32) -> (f32, f32) {
        let t = self.sim_time;
        match self.scenario {
            FurScenario::GentleBreeze => {
                let wx = 1.45 + 0.75 * (t * 1.9 + x * 4.0).sin();
                let wy = -0.25 + 0.18 * (t * 2.4 + x * 3.0).cos();
                (wx, wy)
            }
            FurScenario::VortexGust => {
                let wave = (t * 3.6 + x * 7.5 - y * 4.0).sin();
                let wx = 1.95 * wave + 0.85 * (t * 1.3).cos();
                let wy = -0.55 * (t * 2.8 + x * 6.0).cos();
                (wx, wy)
            }
            FurScenario::ZeroGFloat => {
                let wx = 0.70 * (t * 1.4 + x * 3.2).sin();
                let wy = -0.35 + 0.25 * (t * 1.8 + x * 5.0).cos();
                (wx, wy)
            }
        }
    }

    /// Advance Verlet integration + PBD distance constraints (zero heap allocations).
    pub fn step(&mut self, dt_sec: f32) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.002, 0.025);
        self.sim_time += dt;

        let substeps = 2;
        let h = dt / (substeps as f32);
        let h2 = h * h;
        let gravity_y = match self.scenario {
            FurScenario::ZeroGFloat => 0.0,
            FurScenario::GentleBreeze | FurScenario::VortexGust => 0.82,
        };
        let (px, py, pfx, pfy) = self.pointer_force;
        self.pointer_force.2 *= 0.85;
        self.pointer_force.3 *= 0.85;

        for _ in 0..substeps {
            self.verlet_integrate(h2, gravity_y, (px, py, pfx, pfy));
            self.solve_distance_constraints();
        }

        let (wx, wy) = self.wind_at(0.5, 0.5);
        self.wind_speed = wx.hypot(wy);
        self.max_stretch_err = self.compute_max_stretch_error();
        self.err_history[self.err_head] = self.max_stretch_err;
        self.err_head = (self.err_head + 1) % ERR_HIST_LEN;
        self.steps = self.steps.saturating_add(1);
    }

    fn verlet_integrate(&mut self, h2: f32, gravity_y: f32, pointer: (f32, f32, f32, f32)) {
        let damping = 0.965_f32;
        let (px, py, pfx, pfy) = pointer;

        for s in 0..STRAND_COUNT {
            let (ax, ay, rest_ang) = self.anchors[s];
            let base = s * NODES_PER_STRAND;
            self.nodes[base] = FurNode {
                x: ax,
                y: ay,
                prev_x: ax,
                prev_y: ay,
            };

            for j in 1..NODES_PER_STRAND {
                let idx = base + j;
                let n = self.nodes[idx];
                let vx = (n.x - n.prev_x) * damping;
                let vy = (n.y - n.prev_y) * damping;

                let d_rest = (j as f32) * SEG_REST_LEN;
                let rx = ax + rest_ang.cos() * d_rest;
                let ry = ay + rest_ang.sin() * d_rest;
                let k_bend = 11.5 * (1.0 - (j as f32) / (NODES_PER_STRAND as f32)).max(0.22);

                let (wx, wy) = self.wind_at(n.x, n.y);
                let mut fx = wx + k_bend * (rx - n.x);
                let mut fy = gravity_y + wy + k_bend * (ry - n.y);

                let pdx = n.x - px;
                let pdy = n.y - py;
                let pd2 = pdx * pdx + pdy * pdy;
                if pd2 < 0.04 {
                    let w = 1.0 - pd2 / 0.04;
                    fx += pfx * w;
                    fy += pfy * w;
                }

                let nx = (n.x + vx + fx * h2).clamp(0.02, 0.98);
                let ny = (n.y + vy + fy * h2).clamp(0.04, ay + 0.08);
                self.nodes[idx] = FurNode {
                    x: nx,
                    y: ny,
                    prev_x: n.x,
                    prev_y: n.y,
                };
            }
        }
    }

    fn solve_distance_constraints(&mut self) {
        for _ in 0..SOLVER_ITERS {
            for s in 0..STRAND_COUNT {
                let (ax, ay, _) = self.anchors[s];
                let base = s * NODES_PER_STRAND;
                self.nodes[base].x = ax;
                self.nodes[base].y = ay;

                for j in 1..NODES_PER_STRAND {
                    let i0 = base + j - 1;
                    let i1 = base + j;
                    // Enforce soft scalp/pelt ceiling before distance projection so final stretch error converges.
                    self.nodes[i1].y = self.nodes[i1].y.min(ay + 0.08);
                    let dx = self.nodes[i1].x - self.nodes[i0].x;
                    let dy = self.nodes[i1].y - self.nodes[i0].y;
                    let dist = dx.hypot(dy).max(1e-6);
                    let diff = (dist - SEG_REST_LEN) / dist;

                    if j == 1 {
                        self.nodes[i1].x -= dx * diff;
                        self.nodes[i1].y -= dy * diff;
                    } else {
                        self.nodes[i0].x += dx * diff * 0.5;
                        self.nodes[i0].y += dy * diff * 0.5;
                        self.nodes[i1].x -= dx * diff * 0.5;
                        self.nodes[i1].y -= dy * diff * 0.5;
                    }
                }
            }
        }
    }

    fn compute_max_stretch_error(&self) -> f32 {
        let mut max_err = 0.0_f32;
        for s in 0..STRAND_COUNT {
            let base = s * NODES_PER_STRAND;
            for j in 1..NODES_PER_STRAND {
                let a = self.nodes[base + j - 1];
                let b = self.nodes[base + j];
                let dist = (b.x - a.x).hypot(b.y - a.y);
                let rel = (dist - SEG_REST_LEN).abs() / SEG_REST_LEN;
                if rel.is_finite() && rel > max_err {
                    max_err = rel;
                }
            }
        }
        max_err
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!(
            "{} · {TOTAL_NODES} buf · ΔL/L {:.4}",
            self.scenario.label(),
            self.max_stretch_err
        )
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "{STRAND_COUNT}×{NODES_PER_STRAND} PBD · wind {:.2} m/s",
            self.wind_speed
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verlet_fur_enforces_pinned_roots_finiteness_and_bounded_stretch() {
        for scenario in [
            FurScenario::GentleBreeze,
            FurScenario::VortexGust,
            FurScenario::ZeroGFloat,
        ] {
            for dt in [1.0 / 60.0, 0.025] {
                let mut sim = VerletFurSim::new(scenario);
                for step_i in 0..240 {
                    if step_i % 4 == 0 {
                        sim.apply_pointer_wind(0.5, 0.5, 4.0, 4.0);
                    }
                    sim.step(dt);
                    for s in 0..STRAND_COUNT {
                        let (ax, ay, _) = sim.anchors()[s];
                        let root = sim.nodes()[s * NODES_PER_STRAND];
                        assert!((root.x - ax).abs() < 1e-6 && (root.y - ay).abs() < 1e-6);
                    }
                    for n in sim.nodes() {
                        assert!(n.x.is_finite() && n.y.is_finite());
                    }
                    assert!(
                        sim.max_stretch_error() < 0.04,
                        "stretch error {} too high in {scenario:?} at dt={dt}",
                        sim.max_stretch_error()
                    );
                }
            }
        }
    }

    #[test]
    fn pointer_guard_ignores_non_finite_and_cycle_resets() {
        let mut sim = VerletFurSim::new(FurScenario::GentleBreeze);
        sim.apply_pointer_wind(f32::NAN, 0.5, 1.0, 1.0);
        sim.step(f32::NAN);
        sim.step(0.016);
        assert!(!sim.invariant_readout().is_empty());
        assert!(!sim.metric_readout().is_empty());
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), FurScenario::VortexGust);
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), FurScenario::ZeroGFloat);
        sim.cycle_scenario();
        assert_eq!(sim.scenario(), FurScenario::GentleBreeze);
        sim.reset();
        assert_eq!(sim.steps(), 0);
        let (hist, _) = sim.error_history();
        assert_eq!(hist.len(), ERR_HIST_LEN);
    }
}

#[cfg(test)]
mod pointer_clamp_and_dt_pins_520 {
    use super::*;

    fn close(got: f32, want: f32) -> bool {
        (got - want).abs() < 1e-5
    }

    fn stored(nx: f32, ny: f32, dx: f32, dy: f32) -> (f32, f32, f32, f32) {
        let mut sim = VerletFurSim::new(FurScenario::GentleBreeze);
        sim.apply_pointer_wind(nx, ny, dx, dy);
        sim.pointer_force
    }

    #[test]
    fn pointer_wind_clamps_position_and_scales_force_at_thresholds() {
        // Position bounds 0 and 1: cases 4 percent either side (absolute at 0).
        for (input, want) in [(1.04, 1.0), (0.96, 0.96), (-0.04, 0.0), (0.04, 0.04)] {
            assert!(close(stored(input, 0.5, 0.0, 0.0).0, want), "nx {input}");
            assert!(close(stored(0.5, input, 0.0, 0.0).1, want), "ny {input}");
        }
        // Force clamp at +-4.0, then times 6.5: 3.8 -> 24.7, 4.2 -> 26.0.
        for (input, want) in [(3.8, 24.7), (4.2, 26.0), (-4.2, -26.0), (-3.8, -24.7)] {
            assert!(close(stored(0.5, 0.5, input, 0.0).2, want), "dx {input}");
            assert!(close(stored(0.5, 0.5, 0.0, input).3, want), "dy {input}");
        }
    }

    #[test]
    fn step_dt_clamps_to_two_and_twenty_five_milliseconds() {
        // Lower bound 0.002 and upper bound 0.025, one case 5 percent inside and outside each.
        for (dt, want) in [
            (0.0019, 0.002),
            (0.0021, 0.0021),
            (0.023_75, 0.023_75),
            (0.026_25, 0.025),
        ] {
            let mut sim = VerletFurSim::new(FurScenario::GentleBreeze);
            sim.step(dt);
            assert!(close(sim.sim_time, want), "dt {dt}");
        }
    }
}
