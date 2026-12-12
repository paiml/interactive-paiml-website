//! Spatial SEIR Grid (`sim-epidemic-seir-spatial-v1`): 2D epidemic simplex `S + E + I + R == N` & conservative diffusion.

use crate::common::{
    check_param_range, clamp_f64_scaled, fmt_fixed2, fmt_fixed3, parse_f64_decimal, parse_kv_pairs,
};

pub const GRID_W: usize = 24;
pub const GRID_H: usize = 16;
pub const CELLS: usize = GRID_W * GRID_H;
pub const POP_N: f64 = 1.000;
pub const HISTORY_LEN: usize = 48;
pub const SIMPLEX_TOL: f64 = 1e-6;

pub const MIN_BETA: f64 = 0.000;
pub const MAX_BETA: f64 = 2.500;
pub const MIN_SIGMA: f64 = 0.010;
pub const MAX_SIGMA: f64 = 1.500;
pub const MIN_GAMMA: f64 = 0.010;
pub const MAX_GAMMA: f64 = 1.500;
pub const MIN_DIFF: f64 = 0.000;
pub const MAX_DIFF: f64 = 0.900;
pub const MIN_DT: f64 = 0.020;
pub const MAX_DT: f64 = 0.500;
pub const DIFF_CFL_LIMIT: f64 = 0.960;
pub const RATE_STEP_LIMIT: f64 = 0.950;

/// Editable parameters for Spatial SEIR Grid (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SeirParams {
    pub beta: f64,
    pub sigma: f64,
    pub gamma: f64,
    pub diff: f64,
    pub dt: f64,
}

impl Default for SeirParams {
    fn default() -> Self {
        Self::for_scenario(SeirScenario::CentralOutbreak)
    }
}

impl SeirParams {
    /// Canonical parameters for each epidemiological scenario.
    pub fn for_scenario(sc: SeirScenario) -> Self {
        match sc {
            SeirScenario::CentralOutbreak => Self {
                beta: 0.720,
                sigma: 0.320,
                gamma: 0.140,
                diff: 0.180,
                dt: 0.250,
            },
            SeirScenario::TwinCorridor => Self {
                beta: 0.840,
                sigma: 0.360,
                gamma: 0.160,
                diff: 0.220,
                dt: 0.250,
            },
            SeirScenario::VaccinationBarrier => Self {
                beta: 0.760,
                sigma: 0.300,
                gamma: 0.150,
                diff: 0.200,
                dt: 0.250,
            },
        }
    }

    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "beta={}\nsigma={}\ngamma={}\ndiff={}\ndt={}",
            fmt_fixed3(self.beta),
            fmt_fixed3(self.sigma),
            fmt_fixed3(self.gamma),
            fmt_fixed3(self.diff),
            fmt_fixed3(self.dt),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["beta", "sigma", "gamma", "diff", "dt"];
        let mut slots = [None; 5];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            beta: slots[0].ok_or("missing/invalid beta")?,
            sigma: slots[1].ok_or("missing/invalid sigma")?,
            gamma: slots[2].ok_or("missing/invalid gamma")?,
            diff: slots[3].ok_or("missing/invalid diff")?,
            dt: slots[4].ok_or("missing/invalid dt")?,
        })
    }

    pub fn diff_cfl(&self) -> f64 {
        if self.diff.is_finite() && self.dt.is_finite() {
            4.0 * self.diff * self.dt
        } else {
            f64::INFINITY
        }
    }

    pub fn rate_step(&self) -> f64 {
        if self.beta.is_finite()
            && self.sigma.is_finite()
            && self.gamma.is_finite()
            && self.dt.is_finite()
        {
            (self.beta + self.sigma + self.gamma) * self.dt
        } else {
            f64::INFINITY
        }
    }

    /// Validate all rates and diffusion stability bounds.
    pub fn validate(&self) -> Result<(), String> {
        check_param_range("beta", self.beta, MIN_BETA, MAX_BETA)?;
        check_param_range("sigma", self.sigma, MIN_SIGMA, MAX_SIGMA)?;
        check_param_range("gamma", self.gamma, MIN_GAMMA, MAX_GAMMA)?;
        check_param_range("diff", self.diff, MIN_DIFF, MAX_DIFF)?;
        check_param_range("dt", self.dt, MIN_DT, MAX_DT)?;
        let cfl = self.diff_cfl();
        if cfl > DIFF_CFL_LIMIT + 1e-9 {
            return Err(format!(
                "non-conservative diffusion 4*diff*dt={} > {}",
                fmt_fixed3(cfl),
                fmt_fixed3(DIFF_CFL_LIMIT)
            ));
        }
        let rs = self.rate_step();
        if rs > RATE_STEP_LIMIT + 1e-9 {
            return Err(format!(
                "outflow step (beta+sigma+gamma)*dt={} > {}",
                fmt_fixed3(rs),
                fmt_fixed3(RATE_STEP_LIMIT)
            ));
        }
        Ok(())
    }

    pub fn bounds_valid(&self) -> bool {
        self.validate().is_ok()
    }
}

/// Interactive epidemiological configurations on the 2D grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeirScenario {
    CentralOutbreak,
    TwinCorridor,
    VaccinationBarrier,
}

impl SeirScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::CentralOutbreak => "Scenario: Central Outbreak",
            Self::TwinCorridor => "Scenario: Twin-Hub Corridor",
            Self::VaccinationBarrier => "Scenario: Vaccination Barrier",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::CentralOutbreak => Self::TwinCorridor,
            Self::TwinCorridor => Self::VaccinationBarrier,
            Self::VaccinationBarrier => Self::CentralOutbreak,
        }
    }
}

/// Compartment tuple `(S, E, I, R)` at one grid cell.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Cell {
    pub s: f64,
    pub e: f64,
    pub i: f64,
    pub r: f64,
}

impl Default for Cell {
    fn default() -> Self {
        Self {
            s: POP_N,
            e: 0.0,
            i: 0.0,
            r: 0.0,
        }
    }
}

impl Cell {
    pub fn total(self) -> f64 {
        self.s + self.e + self.i + self.r
    }

    pub fn min_comp(self) -> f64 {
        self.s.min(self.e).min(self.i).min(self.r)
    }

    pub fn all_finite(self) -> bool {
        self.s.is_finite() && self.e.is_finite() && self.i.is_finite() && self.r.is_finite()
    }
}

/// Mean `(S, E, I, R)` aggregate sample for epidemic curve rendering.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct SeirSample {
    pub s: f64,
    pub e: f64,
    pub i: f64,
    pub r: f64,
}

fn seed_focus(grid: &mut [Cell], cx: usize, cy: usize, rad: usize, e0: f64, i0: f64) {
    let x0 = cx.saturating_sub(rad);
    let x1 = (cx + rad).min(GRID_W - 1);
    let y0 = cy.saturating_sub(rad);
    let y1 = (cy + rad).min(GRID_H - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let idx = y * GRID_W + x;
            let cell = &mut grid[idx];
            let s_rem = (POP_N - cell.r - e0 - i0).max(0.0);
            cell.e = (cell.e + e0).min(POP_N - cell.r);
            cell.i = (cell.i + i0).min(POP_N - cell.r - cell.e);
            cell.s = s_rem;
        }
    }
}

fn laplacian_at(grid: &[Cell], x: usize, y: usize) -> (f64, f64, f64, f64) {
    let c = grid[y * GRID_W + x];
    let mut ls = 0.0;
    let mut le = 0.0;
    let mut li = 0.0;
    let mut lr = 0.0;
    let dirs = [
        (x > 0, x.saturating_sub(1), y),
        (x + 1 < GRID_W, x + 1, y),
        (y > 0, x, y.saturating_sub(1)),
        (y + 1 < GRID_H, x, y + 1),
    ];
    for (valid, nx, ny) in dirs {
        if valid {
            let n = grid[ny * GRID_W + nx];
            ls += n.s - c.s;
            le += n.e - c.e;
            li += n.i - c.i;
            lr += n.r - c.r;
        }
    }
    (ls, le, li, lr)
}

fn clamp_raw_comp(v: f64) -> f64 {
    if v.is_finite() {
        v.clamp(-1e4, 1e4)
    } else {
        0.0
    }
}

/// Pure-Rust 2D Spatial SEIR Grid solver & simplex conservation verifier.
#[derive(Clone, Debug)]
pub struct SpatialSeirSim {
    pub params: SeirParams,
    pub scenario: SeirScenario,
    pub grid: Vec<Cell>,
    next_grid: Vec<Cell>,
    pub history: Vec<SeirSample>,
    pub t: f64,
    pub wave_num: u32,
    pub accum: f64,
    pub cool_timer: f64,
    pub steps: u64,
}

impl SpatialSeirSim {
    pub fn new(scenario: SeirScenario) -> Self {
        let mut sim = Self {
            params: SeirParams::for_scenario(scenario),
            scenario,
            grid: vec![Cell::default(); CELLS],
            next_grid: vec![Cell::default(); CELLS],
            history: Vec::with_capacity(HISTORY_LEN),
            t: 0.0,
            wave_num: 1,
            accum: 0.0,
            cool_timer: 0.0,
            steps: 0,
        };
        sim.seed_scenario();
        sim
    }

    pub fn seed_scenario(&mut self) {
        self.grid.fill(Cell::default());
        match self.scenario {
            SeirScenario::CentralOutbreak => {
                seed_focus(&mut self.grid, 12, 8, 1, 0.14, 0.18);
            }
            SeirScenario::TwinCorridor => {
                seed_focus(&mut self.grid, 5, 4, 1, 0.16, 0.18);
                seed_focus(&mut self.grid, 18, 11, 1, 0.12, 0.14);
            }
            SeirScenario::VaccinationBarrier => {
                for y in 0..GRID_H {
                    for x in 11..=12 {
                        let c = &mut self.grid[y * GRID_W + x];
                        c.s = 0.22;
                        c.r = 0.78;
                    }
                }
                seed_focus(&mut self.grid, 4, 8, 1, 0.18, 0.22);
            }
        }
        self.record_history();
    }

    pub fn reset(&mut self) {
        self.params = SeirParams::for_scenario(self.scenario);
        self.t = 0.0;
        self.wave_num = 1;
        self.accum = 0.0;
        self.cool_timer = 0.0;
        self.steps = 0;
        self.history.clear();
        self.seed_scenario();
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, params: SeirParams) {
        self.params = params;
    }

    pub fn mean_compartments(&self) -> SeirSample {
        let (mut ms, mut me, mut mi, mut mr) = (0.0, 0.0, 0.0, 0.0);
        for c in &self.grid {
            ms += c.s;
            me += c.e;
            mi += c.i;
            mr += c.r;
        }
        let inv = 1.0 / (CELLS as f64);
        SeirSample {
            s: ms * inv,
            e: me * inv,
            i: mi * inv,
            r: mr * inv,
        }
    }

    fn record_history(&mut self) {
        let m = self.mean_compartments();
        if self.history.len() >= HISTORY_LEN {
            self.history.remove(0);
        }
        self.history.push(m);
    }

    pub fn simplex_stats(&self) -> (f64, f64, bool) {
        let mut max_err = 0.0_f64;
        let mut min_val = f64::INFINITY;
        let mut all_ok = true;
        for c in &self.grid {
            if !c.all_finite() {
                all_ok = false;
                continue;
            }
            max_err = max_err.max((c.total() - POP_N).abs());
            min_val = min_val.min(c.min_comp());
        }
        let ok = all_ok && max_err <= SIMPLEX_TOL && min_val >= -1e-9;
        (max_err, min_val, ok)
    }

    pub fn invariant_ok(&self) -> bool {
        self.params.validate().is_ok() && self.simplex_stats().2
    }

    pub fn invariant_text(&self) -> String {
        if let Err(err) = self.params.validate() {
            return format!("FALSIFIED: {err}");
        }
        let (max_err, min_val, ok) = self.simplex_stats();
        if !ok {
            return format!(
                "FALSIFIED: simplex drift max|S+E+I+R-N|={} min={}",
                fmt_fixed3(max_err),
                fmt_fixed3(min_val)
            );
        }
        let r0 = self.params.beta / self.params.gamma;
        format!(
            "OK: S+E+I+R={} | 4Ddt={}<=0.960 | R0={}",
            fmt_fixed3(POP_N),
            fmt_fixed3(self.params.diff_cfl()),
            fmt_fixed2(r0)
        )
    }

    pub fn metric_text(&self) -> String {
        let m = self.mean_compartments();
        format!(
            "S={} E={} I={} R={} | t={}",
            fmt_fixed2(m.s),
            fmt_fixed2(m.e),
            fmt_fixed2(m.i),
            fmt_fixed2(m.r),
            fmt_fixed2(self.t)
        )
    }

    fn step_pde(&mut self) {
        let p = self.params;
        let dt = clamp_raw_comp(p.dt);
        let diff = clamp_raw_comp(p.diff);
        // Operator-split diffusion then local reaction so 4*diff*dt <= 0.960 and
        // (beta+sigma+gamma)*dt <= 0.950 independently guarantee positivity and S+E+I+R == N.
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                let idx = y * GRID_W + x;
                let c = self.grid[idx];
                let (ls, le, li, lr) = laplacian_at(&self.grid, x, y);
                self.next_grid[idx] = Cell {
                    s: clamp_raw_comp(c.s + diff * ls * dt),
                    e: clamp_raw_comp(c.e + diff * le * dt),
                    i: clamp_raw_comp(c.i + diff * li * dt),
                    r: clamp_raw_comp(c.r + diff * lr * dt),
                };
            }
        }
        for c in &mut self.next_grid {
            let inf = p.beta * c.s * c.i / POP_N;
            let inc = p.sigma * c.e;
            let rec = p.gamma * c.i;
            c.s = clamp_raw_comp(c.s - inf * dt);
            c.e = clamp_raw_comp(c.e + (inf - inc) * dt);
            c.i = clamp_raw_comp(c.i + (inc - rec) * dt);
            c.r = clamp_raw_comp(c.r + rec * dt);
        }
        core::mem::swap(&mut self.grid, &mut self.next_grid);
        self.t += dt.max(0.0);
        self.record_history();
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.steps += 1;
        if !self.invariant_ok() {
            return;
        }
        self.accum += dt_sec.clamp(0.0, 0.05);
        if self.accum >= 0.04 {
            self.accum -= 0.04;
            self.step_pde();
        }
        let m = self.mean_compartments();
        if (m.e + m.i) < 0.015 {
            self.cool_timer += dt_sec;
            if self.cool_timer >= 1.2 {
                self.cool_timer = 0.0;
                self.wave_num = self.wave_num.saturating_add(1);
                self.seed_scenario();
            }
        } else {
            self.cool_timer = 0.0;
        }
    }
}

fn floor3(val: f64) -> f64 {
    (val * 1000.0).floor() / 1000.0
}

fn enforce_coupled_bounds(params: &mut SeirParams) {
    if params.diff_cfl() > DIFF_CFL_LIMIT {
        params.dt = floor3(DIFF_CFL_LIMIT / (4.0 * params.diff)).clamp(MIN_DT, MAX_DT);
    }
    if params.rate_step() > RATE_STEP_LIMIT {
        let sum_r = (params.beta + params.sigma + params.gamma).max(1e-6);
        params.dt = floor3(RATE_STEP_LIMIT / sum_r).clamp(MIN_DT, MAX_DT);
    }
}

fn normalize_cell(cell: &mut Cell) {
    let clean = |v: f64| if v.is_finite() && v > 0.0 { v } else { 0.0 };
    let (s, e, i, r) = (clean(cell.s), clean(cell.e), clean(cell.i), clean(cell.r));
    let sum = s + e + i + r;
    if sum <= 1e-9 {
        *cell = Cell::default();
        return;
    }
    let scale = POP_N / sum;
    *cell = Cell {
        s: s * scale,
        e: e * scale,
        i: i * scale,
        r: r * scale,
    };
}

/// Project rates onto valid non-negative bounds and re-normalize every cell onto `S + E + I + R == N`.
pub fn project_and_recover(params: &mut SeirParams, sim: &mut SpatialSeirSim) {
    params.beta = clamp_f64_scaled(params.beta, MIN_BETA, MAX_BETA, 0.720, 1000.0);
    params.sigma = clamp_f64_scaled(params.sigma, MIN_SIGMA, MAX_SIGMA, 0.320, 1000.0);
    params.gamma = clamp_f64_scaled(params.gamma, MIN_GAMMA, MAX_GAMMA, 0.140, 1000.0);
    params.diff = clamp_f64_scaled(params.diff, MIN_DIFF, MAX_DIFF, 0.180, 1000.0);
    params.dt = clamp_f64_scaled(params.dt, MIN_DT, MAX_DT, 0.250, 1000.0);
    enforce_coupled_bounds(params);
    sim.params = *params;
    for cell in &mut sim.grid {
        normalize_cell(cell);
    }
    sim.record_history();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_parse_validate_and_reject_bad_rates_or_cfl() {
        let p = SeirParams::default();
        assert!(p.bounds_valid());
        assert_eq!(SeirParams::from_spec(&p.to_spec()).unwrap(), p);
        assert!(SeirParams::from_spec("unknown=1").is_err());
        assert!(SeirParams::from_spec("beta=0.72").is_err());

        let neg_beta = SeirParams { beta: -0.25, ..p };
        assert!(!neg_beta.bounds_valid());

        let bad_cfl = SeirParams {
            diff: 0.900,
            dt: 0.450,
            ..p
        };
        assert!(bad_cfl
            .validate()
            .unwrap_err()
            .contains("non-conservative diffusion"));

        let bad_rate_step = SeirParams {
            beta: 2.500,
            sigma: 1.500,
            gamma: 1.500,
            diff: 0.100,
            dt: 0.400,
        };
        assert!(bad_rate_step
            .validate()
            .unwrap_err()
            .contains("outflow step"));

        let nan_p = SeirParams {
            beta: f64::NAN,
            diff: f64::NAN,
            ..p
        };
        assert_eq!(nan_p.diff_cfl(), f64::INFINITY);
        assert_eq!(nan_p.rate_step(), f64::INFINITY);
    }

    #[test]
    fn spatial_seir_conserves_simplex_across_all_scenarios() {
        for sc in [
            SeirScenario::CentralOutbreak,
            SeirScenario::TwinCorridor,
            SeirScenario::VaccinationBarrier,
        ] {
            let mut sim = SpatialSeirSim::new(sc);
            assert!(sim.invariant_ok(), "{}", sim.invariant_text());
            for _ in 0..90 {
                sim.step(0.04);
                assert!(sim.invariant_ok(), "{}", sim.invariant_text());
            }
            assert!(sim.metric_text().contains("S="));
        }

        // Extreme valid parameter corners must preserve positivity and simplex across 500 PDE steps.
        let extreme_cases = [
            SeirParams {
                beta: 0.720,
                sigma: 1.500,
                gamma: 1.500,
                diff: 0.900,
                dt: 0.250,
            },
            SeirParams {
                beta: 2.500,
                sigma: 0.320,
                gamma: 0.140,
                diff: 0.900,
                dt: 0.250,
            },
            SeirParams {
                beta: 2.500,
                sigma: 1.500,
                gamma: 1.500,
                diff: 0.900,
                dt: 0.172,
            },
        ];
        for p in extreme_cases {
            assert!(p.validate().is_ok(), "{:?}", p.validate());
            let mut s_ext = SpatialSeirSim::new(SeirScenario::CentralOutbreak);
            s_ext.apply_params(p);
            for _ in 0..500 {
                s_ext.step(0.04);
                assert!(s_ext.invariant_ok());
            }
        }

        // Wave auto-recycle when active infections decay below threshold.
        let mut sim = SpatialSeirSim::new(SeirScenario::CentralOutbreak);
        sim.grid.fill(Cell {
            s: 0.2,
            e: 0.0,
            i: 0.0,
            r: 0.8,
        });
        for _ in 0..30 {
            sim.step(0.05);
        }
        assert!(sim.wave_num >= 2);
    }

    #[test]
    fn falsification_and_simplex_projection_restore_invariant() {
        let mut sim = SpatialSeirSim::new(SeirScenario::CentralOutbreak);
        let mut bad = SeirParams {
            beta: -0.500,
            sigma: 1.500,
            gamma: 1.500,
            diff: 0.900,
            dt: 0.500,
        };
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));

        sim.step(0.05);
        sim.grid[0] = Cell {
            s: -0.4,
            e: f64::NAN,
            i: 1.5,
            r: 0.2,
        };
        sim.grid[1] = Cell {
            s: 0.0,
            e: 0.0,
            i: 0.0,
            r: 0.0,
        };
        assert!(!sim.simplex_stats().2);

        project_and_recover(&mut bad, &mut sim);
        assert!(bad.bounds_valid());
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());

        // Extreme rate sum forces rate scaling branch cleanly (both with and without CFL trip).
        let mut high = SeirParams {
            beta: 2.500,
            sigma: 1.500,
            gamma: 1.500,
            diff: 0.900,
            dt: 0.500,
        };
        high.beta = 25.0;
        high.sigma = 25.0;
        high.gamma = 25.0;
        project_and_recover(&mut high, &mut sim);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());

        let mut rate_only = SeirParams {
            beta: 2.500,
            sigma: 1.500,
            gamma: 1.500,
            diff: 0.100,
            dt: 0.400,
        };
        project_and_recover(&mut rate_only, &mut sim);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());

        let mut valid_only = SeirParams::default();
        project_and_recover(&mut valid_only, &mut sim);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());

        let mut neon_repro = SeirParams {
            beta: 0.720,
            sigma: 1.500,
            gamma: 1.500,
            diff: 0.900,
            dt: 0.500,
        };
        project_and_recover(&mut neon_repro, &mut sim);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        for _ in 0..200 {
            sim.step(0.04);
            assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        }

        // Drift text when params valid but cell corrupted.
        sim.grid[2].s = 2.0;
        assert!(sim.invariant_text().contains("simplex drift"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("Twin-Hub"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("Vaccination"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("Central"));
        sim.step(f64::NAN);
        assert_eq!(clamp_raw_comp(f64::NAN), 0.0);
    }
}

#[cfg(test)]
mod clamp_raw_comp_bound_pins {
    use super::*;

    const TOL: f64 = 1e-9;

    #[test]
    fn clamp_raw_comp_caps_above_positive_bound() {
        assert!((clamp_raw_comp(10_400.0) - 10_000.0).abs() < TOL);
    }

    #[test]
    fn clamp_raw_comp_keeps_value_below_positive_bound() {
        assert!((clamp_raw_comp(9_600.0) - 9_600.0).abs() < TOL);
    }

    #[test]
    fn clamp_raw_comp_caps_below_negative_bound() {
        assert!((clamp_raw_comp(-10_400.0) + 10_000.0).abs() < TOL);
    }

    #[test]
    fn clamp_raw_comp_keeps_value_above_negative_bound() {
        assert!((clamp_raw_comp(-9_600.0) - -9_600.0).abs() < TOL);
    }
}

#[cfg(test)]
mod coupled_bounds_pin {
    use super::*;

    const EPS: f64 = 1e-12;

    fn params(beta: f64, sigma: f64, gamma: f64, diff: f64, dt: f64) -> SeirParams {
        SeirParams {
            beta,
            sigma,
            gamma,
            diff,
            dt,
        }
    }

    // Each case: 4*diff*dt (CFL) or (beta+sigma+gamma)*dt (rate) compared with its limit.
    // Clamped dt = floor3(limit / sum), floor3 rounds down to a multiple of 0.001.

    #[test]
    fn cfl_at_0_960_keeps_dt() {
        // 4*0.24*1.0 equals DIFF_CFL_LIMIT, not over, dt stays 1.0.
        let mut p = params(0.1, 0.1, 0.1, 0.24, 1.0);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 1.0).abs() < EPS);
    }

    #[test]
    fn cfl_0_200_keeps_dt_at_dt_0_1() {
        // 4*0.5*0.1 = 0.2 is under 0.960, dt stays 0.1.
        let mut p = params(0.1, 0.1, 0.1, 0.5, 0.1);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.1).abs() < EPS);
    }

    #[test]
    fn cfl_0_959_8_keeps_dt() {
        // 4*0.479_9*0.5 = 0.9598 is under 0.960, dt stays 0.5.
        let mut p = params(0.1, 0.1, 0.1, 0.479_9, 0.5);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.5).abs() < EPS);
    }

    #[test]
    fn cfl_0_960_2_clamps_dt_to_0_499() {
        // 4*0.480_1*0.5 = 0.9602 is over 0.960: dt = floor3(0.960 / 1.9204) = 0.499.
        let mut p = params(0.1, 0.1, 0.1, 0.480_1, 0.5);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.499).abs() < EPS);
    }

    #[test]
    fn cfl_0_98_clamps_dt_to_0_342() {
        // 4*0.70*0.35 = 0.98 is over 0.960: dt = floor3(0.960 / 2.8) = 0.342.
        let mut p = params(0.1, 0.1, 0.1, 0.70, 0.35);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.342).abs() < EPS);
    }

    #[test]
    fn rate_at_0_950_keeps_dt() {
        // (2.0+1.0+1.0)*0.2375 equals RATE_STEP_LIMIT, not over, dt stays 0.2375.
        let mut p = params(2.0, 1.0, 1.0, 0.0, 0.2375);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.2375).abs() < EPS);
    }

    #[test]
    fn rate_0_949_3_keeps_dt() {
        // 4*0.1*0.431_5 = 0.1726 < 0.960 and 2.2*0.431_5 = 0.9493 < 0.950, dt stays 0.431_5.
        let mut p = params(0.8, 0.7, 0.7, 0.1, 0.431_5);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.431_5).abs() < EPS);
    }

    #[test]
    fn rate_0_950_4_clamps_dt_to_0_431() {
        // 4*0.1*0.432_0 = 0.1728 < 0.960; 2.2*0.432_0 = 0.9504 > 0.950: dt = floor3(0.950 / 2.2) = 0.431.
        let mut p = params(0.8, 0.7, 0.7, 0.1, 0.432_0);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.431).abs() < EPS);
    }

    #[test]
    fn rate_0_952_8_clamps_dt_to_0_431() {
        // 4*0.1*0.432_5 = 0.173 < 0.960; 2.203*0.432_5 = 0.9528 > 0.950: dt = floor3(0.950 / 2.203) = 0.431.
        let mut p = params(0.8, 0.7, 0.703, 0.1, 0.432_5);
        enforce_coupled_bounds(&mut p);
        assert!((p.dt - 0.431).abs() < EPS);
    }
}
