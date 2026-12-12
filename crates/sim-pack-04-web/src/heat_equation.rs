//! 2D Heat Plate (`heat-equation-2d`): FTCS 2D heat equation with discrete maximum principle `min <= T <= max`.

use crate::common::{
    check_param_range, clamp_f64_scaled, fmt_fixed2, fmt_fixed3, parse_f64_decimal, parse_kv_pairs,
};

pub const GRID_W: usize = 28;
pub const GRID_H: usize = 18;
pub const CELLS: usize = GRID_W * GRID_H;
pub const HISTORY_LEN: usize = 48;

pub const MIN_ALPHA: f64 = 0.010;
pub const MAX_ALPHA: f64 = 2.000;
pub const MIN_DT: f64 = 0.020;
pub const MAX_DT: f64 = 1.000;
pub const MIN_DX: f64 = 0.500;
pub const MAX_DX: f64 = 2.000;
pub const MIN_T_LO: f64 = 0.000;
pub const MAX_T_LO: f64 = 50.000;
pub const MIN_T_HI: f64 = 10.000;
pub const MAX_T_HI: f64 = 200.000;
pub const FTCS_LIMIT: f64 = 1.000;
pub const TEMP_TOL: f64 = 1e-4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HeatScenario {
    HotCenterColdRim,
    SplitPlateDipole,
    TwinHotspots,
}

impl HeatScenario {
    pub fn next(self) -> Self {
        match self {
            Self::HotCenterColdRim => Self::SplitPlateDipole,
            Self::SplitPlateDipole => Self::TwinHotspots,
            Self::TwinHotspots => Self::HotCenterColdRim,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::HotCenterColdRim => "Scenario: Hot Core (Next)",
            Self::SplitPlateDipole => "Scenario: Split Dipole (Next)",
            Self::TwinHotspots => "Scenario: Twin Hotspots (Next)",
        }
    }
}

/// Editable parameters for 2D Heat Plate (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatParams {
    pub alpha: f64,
    pub dt: f64,
    pub dx: f64,
    pub t_min: f64,
    pub t_max: f64,
}

impl Default for HeatParams {
    fn default() -> Self {
        Self::for_scenario(HeatScenario::HotCenterColdRim)
    }
}

impl HeatParams {
    pub fn for_scenario(sc: HeatScenario) -> Self {
        match sc {
            HeatScenario::HotCenterColdRim => Self {
                alpha: 0.180,
                dt: 0.500,
                dx: 1.000,
                t_min: 0.000,
                t_max: 100.000,
            },
            HeatScenario::SplitPlateDipole => Self {
                alpha: 0.220,
                dt: 0.500,
                dx: 1.000,
                t_min: 0.000,
                t_max: 100.000,
            },
            HeatScenario::TwinHotspots => Self {
                alpha: 0.200,
                dt: 0.500,
                dx: 1.000,
                t_min: 10.000,
                t_max: 120.000,
            },
        }
    }

    pub fn to_spec(&self) -> String {
        format!(
            "alpha={}\ndt={}\ndx={}\nt_min={}\nt_max={}",
            fmt_fixed3(self.alpha),
            fmt_fixed3(self.dt),
            fmt_fixed3(self.dx),
            fmt_fixed3(self.t_min),
            fmt_fixed3(self.t_max),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["alpha", "dt", "dx", "t_min", "t_max"];
        let mut slots = [None; 5];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            alpha: slots[0].ok_or("missing/invalid alpha")?,
            dt: slots[1].ok_or("missing/invalid dt")?,
            dx: slots[2].ok_or("missing/invalid dx")?,
            t_min: slots[3].ok_or("missing/invalid t_min")?,
            t_max: slots[4].ok_or("missing/invalid t_max")?,
        })
    }

    /// 2D FTCS stability number `4 * alpha * dt / dx^2` (must be `<= 1.0`).
    pub fn fourier_4r(&self) -> f64 {
        if self.alpha.is_finite() && self.dt.is_finite() && self.dx.is_finite() && self.dx > 0.0 {
            4.0 * self.alpha * self.dt / (self.dx * self.dx)
        } else {
            f64::INFINITY
        }
    }

    pub fn violation_reason(&self) -> Option<String> {
        for (name, val, lo, hi) in [
            ("alpha", self.alpha, MIN_ALPHA, MAX_ALPHA),
            ("dt", self.dt, MIN_DT, MAX_DT),
            ("dx", self.dx, MIN_DX, MAX_DX),
            ("t_min", self.t_min, MIN_T_LO, MAX_T_LO),
            ("t_max", self.t_max, MIN_T_HI, MAX_T_HI),
        ] {
            if let Err(e) = check_param_range(name, val, lo, hi) {
                return Some(e);
            }
        }
        if self.t_max < self.t_min + 1.0 {
            return Some(format!(
                "t_max={} must exceed t_min={} + 1.000",
                fmt_fixed3(self.t_max),
                fmt_fixed3(self.t_min)
            ));
        }
        let f4r = self.fourier_4r();
        if !f4r.is_finite() || f4r > FTCS_LIMIT + 1e-9 {
            return Some(format!(
                "4*alpha*dt/dx^2={} > 1.000 (FTCS unstable)",
                fmt_fixed3(f4r)
            ));
        }
        None
    }

    pub fn bounds_valid(&self) -> bool {
        self.violation_reason().is_none()
    }
}

#[derive(Clone, Debug)]
pub struct HeatEquationSim {
    pub scenario: HeatScenario,
    pub params: HeatParams,
    pub temp: Vec<f64>,
    scratch: Vec<f64>,
    pub mean_hist: Vec<f64>,
    pub max_hist: Vec<f64>,
    pub steps: u64,
    pub sim_time: f64,
}

impl HeatEquationSim {
    pub fn new(scenario: HeatScenario) -> Self {
        let params = HeatParams::for_scenario(scenario);
        let mut sim = Self {
            scenario,
            params,
            temp: vec![params.t_min; CELLS],
            scratch: vec![params.t_min; CELLS],
            mean_hist: Vec::with_capacity(HISTORY_LEN),
            max_hist: Vec::with_capacity(HISTORY_LEN),
            steps: 0,
            sim_time: 0.0,
        };
        sim.seed_grid();
        sim
    }

    pub fn reset(&mut self) {
        self.params = HeatParams::for_scenario(self.scenario);
        self.steps = 0;
        self.sim_time = 0.0;
        self.seed_grid();
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: HeatParams) {
        self.params = next;
    }

    fn fill_rect(&mut self, x0: usize, x1: usize, y0: usize, y1: usize, val: f64) {
        for y in y0..y1 {
            self.temp[y * GRID_W + x0..y * GRID_W + x1].fill(val);
        }
    }

    fn seed_grid(&mut self) {
        let (lo, hi) = (self.params.t_min, self.params.t_max);
        self.temp.fill(lo);
        match self.scenario {
            HeatScenario::HotCenterColdRim => self.fill_rect(9, 19, 5, 13, hi),
            HeatScenario::SplitPlateDipole => self.temp.fill(0.5 * (lo + hi)),
            HeatScenario::TwinHotspots => {
                self.fill_rect(4, 10, 5, 13, hi);
                self.fill_rect(18, 24, 5, 13, hi);
            }
        }
        self.apply_boundaries();
        self.mean_hist.clear();
        self.max_hist.clear();
        self.push_history();
    }

    fn apply_boundaries(&mut self) {
        let (lo, hi) = (self.params.t_min, self.params.t_max);
        match self.scenario {
            HeatScenario::HotCenterColdRim | HeatScenario::TwinHotspots => self.pin_rim(lo),
            HeatScenario::SplitPlateDipole => {
                self.pin_side_columns(hi, lo);
                self.mirror_top_bottom_rows();
            }
        }
    }

    /// Pin the top and bottom rows, then the left and right columns, to `val`.
    fn pin_rim(&mut self, val: f64) {
        for x in 0..GRID_W {
            self.temp[x] = val;
            self.temp[(GRID_H - 1) * GRID_W + x] = val;
        }
        self.pin_side_columns(val, val);
    }

    /// Set the left column to `left` and the right column to `right`.
    fn pin_side_columns(&mut self, left: f64, right: f64) {
        for y in 0..GRID_H {
            self.temp[y * GRID_W] = left;
            self.temp[y * GRID_W + (GRID_W - 1)] = right;
        }
    }

    /// Insulated (zero-flux) top and bottom edges: copy the adjacent interior row.
    fn mirror_top_bottom_rows(&mut self) {
        for x in 1..(GRID_W - 1) {
            self.temp[x] = self.temp[GRID_W + x];
            self.temp[(GRID_H - 1) * GRID_W + x] = self.temp[(GRID_H - 2) * GRID_W + x];
        }
    }

    fn push_history(&mut self) {
        let (_, max_t, mean_t) = self.stats();
        if self.mean_hist.len() >= HISTORY_LEN {
            self.mean_hist.remove(0);
            self.max_hist.remove(0);
        }
        self.mean_hist.push(mean_t);
        self.max_hist.push(max_t);
    }

    /// Return `(min_temp, max_temp, mean_temp)` over all grid cells.
    pub fn stats(&self) -> (f64, f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        let mut sum = 0.0;
        for &t in &self.temp {
            if !t.is_finite() {
                return (f64::NAN, f64::NAN, f64::NAN);
            }
            lo = lo.min(t);
            hi = hi.max(t);
            sum += t;
        }
        (lo, hi, sum / (CELLS as f64))
    }

    pub fn field_within_bounds(&self) -> bool {
        let (lo, hi, _) = self.stats();
        lo.is_finite()
            && hi.is_finite()
            && lo >= self.params.t_min - TEMP_TOL
            && hi <= self.params.t_max + TEMP_TOL
    }

    pub fn invariant_ok(&self) -> bool {
        self.params.bounds_valid() && self.field_within_bounds()
    }

    pub fn invariant_text(&self) -> String {
        if let Some(reason) = self.params.violation_reason() {
            return format!("FALSIFIED: {reason}");
        }
        if !self.field_within_bounds() {
            let (lo, hi, _) = self.stats();
            return format!(
                "FALSIFIED: max principle violated T=[{}, {}] outside [{}, {}]",
                fmt_fixed2(lo),
                fmt_fixed2(hi),
                fmt_fixed2(self.params.t_min),
                fmt_fixed2(self.params.t_max)
            );
        }
        let (lo, hi, _) = self.stats();
        format!(
            "OK: 4r={} <= 1.000 T=[{}, {}] in [{}, {}]",
            fmt_fixed3(self.params.fourier_4r()),
            fmt_fixed2(lo),
            fmt_fixed2(hi),
            fmt_fixed2(self.params.t_min),
            fmt_fixed2(self.params.t_max)
        )
    }

    pub fn metric_text(&self) -> String {
        let (lo, hi, mean) = self.stats();
        format!(
            "t={} mean={} range=[{}, {}]",
            fmt_fixed2(self.sim_time),
            fmt_fixed2(mean),
            fmt_fixed2(lo),
            fmt_fixed2(hi)
        )
    }

    pub fn step(&mut self, _dt_sec: f64) {
        let r = if self.params.dx.is_finite() && self.params.dx > 0.0 {
            self.params.alpha * self.params.dt / (self.params.dx * self.params.dx)
        } else {
            1.0
        };
        self.scratch.copy_from_slice(&self.temp);
        for y in 1..(GRID_H - 1) {
            let row = y * GRID_W;
            for x in 1..(GRID_W - 1) {
                let idx = row + x;
                let center = self.temp[idx];
                let lap = self.temp[idx - 1]
                    + self.temp[idx + 1]
                    + self.temp[idx - GRID_W]
                    + self.temp[idx + GRID_W]
                    - 4.0 * center;
                // Cap runaway blowup at +/- 1e6 so canvas stays finite while clearly falsified.
                let next = (center + r * lap).clamp(-1.0e6, 1.0e6);
                self.scratch[idx] = next;
            }
        }
        std::mem::swap(&mut self.temp, &mut self.scratch);
        self.apply_boundaries();
        self.steps += 1;
        if self.params.dt.is_finite() && self.params.dt > 0.0 {
            self.sim_time += self.params.dt;
        }
        self.push_history();
    }
}

/// Project parameters onto `4*alpha*dt/dx^2 <= 1.0` and clamp temperature field `T` to `[t_min, t_max]`.
pub fn project_and_recover(params: &mut HeatParams, sim: &mut HeatEquationSim) {
    let def = HeatParams::for_scenario(sim.scenario);
    params.dt = clamp_f64_scaled(params.dt, MIN_DT, MAX_DT, def.dt, 1000.0);
    params.dx = clamp_f64_scaled(params.dx, MIN_DX, MAX_DX, def.dx, 1000.0);
    params.t_min = clamp_f64_scaled(params.t_min, MIN_T_LO, MAX_T_LO, def.t_min, 1000.0);
    params.t_max = clamp_f64_scaled(
        params.t_max,
        (params.t_min + 10.0).max(MIN_T_HI),
        MAX_T_HI,
        def.t_max,
        1000.0,
    );
    let max_stable_alpha = ((params.dx * params.dx) / (4.0 * params.dt)).min(MAX_ALPHA);
    // Floor to 3 decimal places so 4*alpha*dt/dx^2 never rounds above 1.000.
    let safe_hi = ((max_stable_alpha * 1000.0).floor() / 1000.0).max(MIN_ALPHA);
    params.alpha = clamp_f64_scaled(
        params.alpha,
        MIN_ALPHA,
        safe_hi,
        def.alpha.min(safe_hi),
        1000.0,
    );

    sim.params = *params;
    for t in &mut sim.temp {
        *t = if t.is_finite() {
            t.clamp(params.t_min, params.t_max)
        } else {
            params.t_min
        };
    }
    sim.apply_boundaries();
    sim.mean_hist.clear();
    sim.max_hist.clear();
    sim.push_history();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_parse_validate_and_reject_unstable_ftcs() {
        let def = HeatParams::default();
        assert!(def.bounds_valid());
        let rt = HeatParams::from_spec(&def.to_spec()).expect("roundtrip");
        assert_eq!(rt, def);
        assert!(HeatParams::from_spec("bogus=1").is_err());
        assert!(HeatParams::from_spec("alpha=0.2").is_err());

        let mut p = def;
        p.alpha = 5.0;
        assert!(p.violation_reason().unwrap().contains("alpha"));
        p = def;
        p.dt = 5.0;
        assert!(p.violation_reason().unwrap().contains("dt"));
        p = def;
        p.dx = 0.0;
        assert!(!p.fourier_4r().is_finite());
        assert!(p.violation_reason().unwrap().contains("dx"));
        p = def;
        p.t_min = -5.0;
        assert!(p.violation_reason().unwrap().contains("t_min"));
        p = def;
        p.t_max = 500.0;
        assert!(p.violation_reason().unwrap().contains("t_max"));
        p = HeatParams {
            t_min: 20.0,
            t_max: 20.5,
            ..def
        };
        assert!(p.violation_reason().unwrap().contains("must exceed"));
        p = HeatParams {
            alpha: 0.800,
            ..def
        };
        assert!(p.violation_reason().unwrap().contains("FTCS unstable"));
    }

    #[test]
    fn scenarios_maximum_principle_falsification_and_recovery_work() {
        let mut sim = HeatEquationSim::new(HeatScenario::HotCenterColdRim);
        for expected in ["Hot Core", "Split Dipole", "Twin Hotspots", "Hot Core"] {
            assert!(sim.scenario.label().contains(expected));
            assert!(sim.invariant_ok());
            assert!(sim.invariant_text().starts_with("OK: 4r="));
            assert!(sim.metric_text().contains("mean="));
            for _ in 0..55 {
                sim.step(0.016);
                assert!(sim.invariant_ok());
            }
            sim.cycle_scenario();
        }

        // Unstable alpha > dx^2/(4*dt) triggers FALSIFIED and field overshoot
        let bad = HeatParams {
            alpha: 0.900,
            ..HeatParams::default()
        };
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));
        for _ in 0..4 {
            sim.step(0.016);
        }
        // Even with valid params, overshot/NaN field still falsifies
        sim.apply_params(HeatParams::default());
        sim.temp[5 * GRID_W + 5] = 250.0;
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("max principle violated"));
        sim.temp[5 * GRID_W + 5] = f64::NAN;
        assert!(!sim.field_within_bounds());

        // Project and recover fixes both params and NaN/overshot field
        let mut p = HeatParams {
            alpha: 0.900,
            dt: 0.500,
            dx: 1.000,
            t_min: 0.0,
            t_max: 100.0,
        };
        project_and_recover(&mut p, &mut sim);
        assert!(p.fourier_4r() <= 1.0 + 1e-9);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));

        // NaN alpha with tight dx=0.5, dt=1.0 still projects safely within 4r <= 1.0
        let mut p_nan = HeatParams {
            alpha: f64::NAN,
            dt: 1.000,
            dx: 0.500,
            t_min: 0.0,
            t_max: 100.0,
        };
        project_and_recover(&mut p_nan, &mut sim);
        assert!(p_nan.fourier_4r() <= 1.0 + 1e-9);
        assert!(sim.invariant_ok());

        // A non-positive or non-finite dt must not advance simulated time.
        let t_before = sim.sim_time;
        sim.params.dt = 0.0;
        sim.step(0.016);
        assert_eq!(sim.sim_time, t_before);
        sim.params.dt = f64::NAN;
        sim.step(0.016);
        assert_eq!(sim.sim_time, t_before);

        // Zero dx fallback in step()
        sim.params.dx = 0.0;
        sim.step(0.016);
        let mut p2 = sim.params;
        project_and_recover(&mut p2, &mut sim);
        assert!(sim.invariant_ok());
    }
}

#[cfg(test)]
mod span_and_ftcs_edges {
    use super::*;

    #[test]
    fn t_max_exactly_one_above_t_min_is_accepted() {
        let def = HeatParams::default();
        let at = HeatParams {
            t_min: 20.0,
            t_max: 21.0,
            ..def
        };
        assert!(at.violation_reason().is_none());
    }

    #[test]
    fn t_max_just_under_one_above_t_min_is_refused() {
        let def = HeatParams::default();
        let under = HeatParams {
            t_min: 20.0,
            t_max: 20.975,
            ..def
        };
        assert!(under.violation_reason().unwrap().contains("must exceed"));
    }

    #[test]
    fn ftcs_number_exactly_one_with_dx_two_is_accepted() {
        // dx 2.0: 4 * 1.25 * 0.8 / (2.0 * 2.0) = 1.0
        let def = HeatParams::default();
        let at = HeatParams {
            alpha: 1.25,
            dt: 0.8,
            dx: 2.0,
            ..def
        };
        assert!(at.violation_reason().is_none());
    }

    #[test]
    fn ftcs_number_five_percent_over_one_with_dx_two_is_refused() {
        // dx 2.0: 4 * 1.25 * 0.84 / (2.0 * 2.0) = 1.05
        let def = HeatParams::default();
        let over = HeatParams {
            alpha: 1.25,
            dt: 0.84,
            dx: 2.0,
            ..def
        };
        assert!(over.violation_reason().unwrap().contains("FTCS unstable"));
    }
}
