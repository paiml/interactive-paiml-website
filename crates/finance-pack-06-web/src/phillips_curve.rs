//! F11: US Phillips Curve & NAIRU Expectations (1960-2024) (`phillips-curve-unemployment`).
//! Pure-Rust `f64` expectations-augmented Phillips Curve `pi_hat(t) = pi_e - beta*(u_t - u*)`
//! with regime-split OLS residual orthogonality verification (`|sum(r_i)| <= 1e-9`,
//! `|sum(r_i * x_i)| <= 1e-9`), grounded in FRED `UNRATE`, `CPIAUCSL`, and CBO `NROU`.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, fmt_sci1, in_closed, parse_kv_pairs, quantize_4,
    reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{phillips_row, PhillipsDataRow, PHILLIPS_END_YEAR, PHILLIPS_START_YEAR};

pub const TOL_ORTHOGONALITY: f64 = 1e-9;
pub const MIN_PI_E_PCT: f64 = 0.0;
pub const MAX_PI_E_PCT: f64 = 10.0;
pub const MIN_BETA_SLOPE: f64 = 0.0;
pub const MAX_BETA_SLOPE: f64 = 2.0;
pub const MIN_NAIRU_SHIFT: f64 = -2.0;
pub const MAX_NAIRU_SHIFT: f64 = 2.0;
pub const MIN_SPLIT_YEAR: i32 = 1970;
pub const MAX_SPLIT_YEAR: i32 = 2015;
pub const MIN_WINDOW_SPAN: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PhillipsParams {
    pub start_year: i32,
    pub end_year: i32,
    pub pi_e_pct: f64,
    pub beta_slope: f64,
    pub nairu_shift_pct: f64,
    pub split_year: i32,
}

impl Default for PhillipsParams {
    fn default() -> Self {
        Self {
            start_year: 1960,
            end_year: 1969,
            pi_e_pct: 2.0000,
            beta_slope: 1.1000,
            nairu_shift_pct: 0.0000,
            split_year: 1983,
        }
    }
}

impl PhillipsParams {
    pub fn to_spec(&self) -> String {
        format!(
            "start_year={}\nend_year={}\npi_e_pct={}\nbeta_slope={}\nnairu_shift_pct={}\nsplit_year={}",
            self.start_year,
            self.end_year,
            fmt_fixed4(self.pi_e_pct),
            fmt_fixed4(self.beta_slope),
            fmt_fixed4(self.nairu_shift_pct),
            self.split_year,
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &[
                "start_year",
                "end_year",
                "pi_e_pct",
                "beta_slope",
                "nairu_shift_pct",
                "split_year",
            ],
        )?;
        Ok(Self {
            start_year: req_i32(&pairs, "start_year")?,
            end_year: req_i32(&pairs, "end_year")?,
            pi_e_pct: req_f64(&pairs, "pi_e_pct")?,
            beta_slope: req_f64(&pairs, "beta_slope")?,
            nairu_shift_pct: req_f64(&pairs, "nairu_shift_pct")?,
            split_year: req_i32(&pairs, "split_year")?,
        })
    }

    pub fn years_valid(&self) -> bool {
        (PHILLIPS_START_YEAR..=PHILLIPS_END_YEAR).contains(&self.start_year)
            && (PHILLIPS_START_YEAR..=PHILLIPS_END_YEAR).contains(&self.end_year)
            && self.end_year - self.start_year >= MIN_WINDOW_SPAN
            && (MIN_SPLIT_YEAR..=MAX_SPLIT_YEAR).contains(&self.split_year)
    }

    pub fn bounds_valid(&self) -> bool {
        self.years_valid()
            && in_closed(self.pi_e_pct, MIN_PI_E_PCT, MAX_PI_E_PCT)
            && in_closed(self.beta_slope, MIN_BETA_SLOPE, MAX_BETA_SLOPE)
            && in_closed(self.nairu_shift_pct, MIN_NAIRU_SHIFT, MAX_NAIRU_SHIFT)
    }
}

/// Adjusted natural rate of unemployment `u* = nrou(t) + nairu_shift`.
pub fn nairu_star(row: PhillipsDataRow, nairu_shift_pct: f64) -> f64 {
    row.nrou + nairu_shift_pct
}

/// Unemployment gap `x_t = u_t - u*`.
pub fn unemployment_gap(row: PhillipsDataRow, nairu_shift_pct: f64) -> f64 {
    row.unrate - nairu_star(row, nairu_shift_pct)
}

/// Expectations-augmented Phillips Curve prediction `pi_hat(t) = pi_e - beta * (u_t - u*)`.
pub fn phillips_expected_pi(p: &PhillipsParams, row: PhillipsDataRow) -> f64 {
    p.pi_e_pct - p.beta_slope * unemployment_gap(row, p.nairu_shift_pct)
}

/// OLS regression summary of `y_i = pi_i - pi_e` on `x_i = u_i - u*_i`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct OlsFit {
    pub n: usize,
    pub alpha: f64,
    pub slope: f64,
    pub beta_ols: f64,
    pub sum_r: f64,
    pub sum_rx: f64,
}

impl OlsFit {
    /// Maximum absolute orthogonality residual `max(|sum(r_i)|, |sum(r_i * x_i)|)`.
    pub fn max_orthogonality_err(&self) -> f64 {
        self.sum_r.abs().max(self.sum_rx.abs())
    }

    /// Predicted inflation `pi_ols(x) = pi_e + alpha + slope * x`.
    pub fn predict_pi(&self, pi_e_pct: f64, u_gap: f64) -> f64 {
        pi_e_pct + self.alpha + self.slope * u_gap
    }
}

/// Exact ordinary least squares fit of `y` on `x` with residual orthogonality diagnostics.
pub fn ols_from_xy(xs: &[f64], ys: &[f64]) -> OlsFit {
    let n = xs.len().min(ys.len());
    if n == 0 {
        return OlsFit {
            n: 0,
            alpha: 0.0,
            slope: 0.0,
            beta_ols: 0.0,
            sum_r: 0.0,
            sum_rx: 0.0,
        };
    }
    let nf = n as f64;
    let x_bar = xs[..n].iter().sum::<f64>() / nf;
    let y_bar = ys[..n].iter().sum::<f64>() / nf;
    let (mut s_xx, mut s_xy) = (0.0, 0.0);
    for i in 0..n {
        let dx = xs[i] - x_bar;
        s_xx += dx * dx;
        s_xy += dx * (ys[i] - y_bar);
    }
    let slope = if s_xx > 1e-12 { s_xy / s_xx } else { 0.0 };
    let alpha = y_bar - slope * x_bar;
    let (mut sum_r, mut sum_rx) = (0.0, 0.0);
    for i in 0..n {
        let r = ys[i] - (alpha + slope * xs[i]);
        sum_r += r;
        sum_rx += r * xs[i];
    }
    OlsFit {
        n,
        alpha,
        slope,
        beta_ols: -slope,
        sum_r,
        sum_rx,
    }
}

/// Fit OLS of `(pi_t - pi_e)` on `(u_t - u*)` across `[y0, y1]` inclusive.
pub fn ols_fit_window(p: &PhillipsParams, y0: i32, y1: i32) -> OlsFit {
    let lo = y0.clamp(PHILLIPS_START_YEAR, PHILLIPS_END_YEAR);
    let hi = y1.clamp(lo, PHILLIPS_END_YEAR);
    let cap = (hi - lo + 1) as usize;
    let mut xs = Vec::with_capacity(cap);
    let mut ys = Vec::with_capacity(cap);
    for yr in lo..=hi {
        let row = phillips_row(yr);
        xs.push(unemployment_gap(row, p.nairu_shift_pct));
        ys.push(row.cpi_yoy - p.pi_e_pct);
    }
    ols_from_xy(&xs, &ys)
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PhillipsRegime {
    ClassicTradeOff1960 = 0,
    StagflationShift1970 = 1,
    GreatModeration1983 = 2,
    FlatPostGfc2008 = 3,
    PostPandemic2020 = 4,
}

pub const ALL_REGIMES: [PhillipsRegime; 5] = [
    PhillipsRegime::ClassicTradeOff1960,
    PhillipsRegime::StagflationShift1970,
    PhillipsRegime::GreatModeration1983,
    PhillipsRegime::FlatPostGfc2008,
    PhillipsRegime::PostPandemic2020,
];

const REGIME_SPECS: [(&str, PhillipsParams); 5] = [
    (
        "1960-1969 Classic Trade-Off",
        PhillipsParams {
            start_year: 1960,
            end_year: 1969,
            pi_e_pct: 2.0000,
            beta_slope: 1.1000,
            nairu_shift_pct: 0.0000,
            split_year: 1983,
        },
    ),
    (
        "1970-1982 Stagflation Shift",
        PhillipsParams {
            start_year: 1970,
            end_year: 1982,
            pi_e_pct: 7.5000,
            beta_slope: 0.6000,
            nairu_shift_pct: 0.0000,
            split_year: 1983,
        },
    ),
    (
        "1983-2007 Great Moderation",
        PhillipsParams {
            start_year: 1983,
            end_year: 2007,
            pi_e_pct: 3.0000,
            beta_slope: 0.3500,
            nairu_shift_pct: 0.0000,
            split_year: 1983,
        },
    ),
    (
        "2008-2019 Flat Post-GFC Curve",
        PhillipsParams {
            start_year: 2008,
            end_year: 2019,
            pi_e_pct: 2.0000,
            beta_slope: 0.1500,
            nairu_shift_pct: 0.0000,
            split_year: 2008,
        },
    ),
    (
        "2020-2024 Post-Pandemic Steepening",
        PhillipsParams {
            start_year: 2020,
            end_year: 2024,
            pi_e_pct: 2.5000,
            beta_slope: 1.2000,
            nairu_shift_pct: 0.0000,
            split_year: 2008,
        },
    ),
];

impl PhillipsRegime {
    pub fn from_index(idx: usize) -> Self {
        ALL_REGIMES[idx % ALL_REGIMES.len()]
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        REGIME_SPECS[self as usize].0
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn initial_params(self) -> PhillipsParams {
        REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct PhillipsCurveSim {
    pub params: PhillipsParams,
    pub regime: PhillipsRegime,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

fn check_year_bounds(p: &PhillipsParams) -> Result<(), String> {
    if !(PHILLIPS_START_YEAR..=PHILLIPS_END_YEAR).contains(&p.start_year)
        || !(PHILLIPS_START_YEAR..=PHILLIPS_END_YEAR).contains(&p.end_year)
    {
        return Err(format!(
            "window=[{}, {}] out of [{PHILLIPS_START_YEAR}, {PHILLIPS_END_YEAR}]",
            p.start_year, p.end_year
        ));
    }
    if p.end_year - p.start_year < MIN_WINDOW_SPAN {
        return Err(format!(
            "end_year-start_year={} < {MIN_WINDOW_SPAN}",
            p.end_year - p.start_year
        ));
    }
    if !(MIN_SPLIT_YEAR..=MAX_SPLIT_YEAR).contains(&p.split_year) {
        return Err(format!(
            "split_year={} out of [{MIN_SPLIT_YEAR}, {MAX_SPLIT_YEAR}]",
            p.split_year
        ));
    }
    Ok(())
}

fn check_param_bounds(p: &PhillipsParams) -> Result<(), String> {
    if !in_closed(p.pi_e_pct, MIN_PI_E_PCT, MAX_PI_E_PCT) {
        return Err(format!(
            "pi_e_pct={} out of [0.0, 10.0]",
            fmt_fixed4(p.pi_e_pct)
        ));
    }
    if !in_closed(p.beta_slope, MIN_BETA_SLOPE, MAX_BETA_SLOPE) {
        return Err(format!(
            "beta_slope={} out of [0.0, 2.0]",
            fmt_fixed4(p.beta_slope)
        ));
    }
    if !in_closed(p.nairu_shift_pct, MIN_NAIRU_SHIFT, MAX_NAIRU_SHIFT) {
        return Err(format!(
            "nairu_shift_pct={} out of [-2.0, 2.0]",
            fmt_fixed4(p.nairu_shift_pct)
        ));
    }
    Ok(())
}

impl PhillipsCurveSim {
    pub fn new(regime: PhillipsRegime) -> Self {
        let params = regime.initial_params();
        Self {
            cursor_year: params.start_year,
            params,
            regime,
            phase_sec: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        let reg = self.regime;
        *self = Self::new(reg);
    }

    pub fn select_regime(&mut self, regime: PhillipsRegime) {
        self.regime = regime;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.regime = self.regime.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: PhillipsParams) {
        self.params = next;
        let lo = next
            .start_year
            .clamp(PHILLIPS_START_YEAR, PHILLIPS_END_YEAR);
        let hi = next.end_year.clamp(lo, PHILLIPS_END_YEAR);
        self.cursor_year = self.cursor_year.clamp(lo, hi);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.35 {
            self.phase_sec -= 0.35;
            let lo = self
                .params
                .start_year
                .clamp(PHILLIPS_START_YEAR, PHILLIPS_END_YEAR);
            let hi = self.params.end_year.clamp(lo, PHILLIPS_END_YEAR);
            self.cursor_year = if self.cursor_year >= hi {
                lo
            } else {
                self.cursor_year + 1
            };
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_year_bounds(p)?;
        check_param_bounds(p)?;
        let win = ols_fit_window(p, p.start_year, p.end_year);
        let pre = ols_fit_window(p, PHILLIPS_START_YEAR, p.split_year - 1);
        let post = ols_fit_window(p, p.split_year, PHILLIPS_END_YEAR);
        let max_err = win
            .max_orthogonality_err()
            .max(pre.max_orthogonality_err())
            .max(post.max_orthogonality_err());
        check_tol(
            max_err.is_finite() && max_err <= TOL_ORTHOGONALITY,
            "OLS residual orthogonality > 1e-9",
        )
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Err(reason) => format!("FALSIFIED: {reason}"),
            Ok(()) => {
                let p = &self.params;
                let win = ols_fit_window(p, p.start_year, p.end_year);
                let err = win.max_orthogonality_err();
                format!(
                    "OK: beta_ols={} alpha={} |ortho|={} <= 1e-9 (n={})",
                    fmt_fixed2(win.beta_ols),
                    fmt_fixed2(win.alpha),
                    fmt_sci1(err),
                    win.n
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let row = phillips_row(self.cursor_year);
        let u_st = nairu_star(row, self.params.nairu_shift_pct);
        let gap = unemployment_gap(row, self.params.nairu_shift_pct);
        let pi_hat = phillips_expected_pi(&self.params, row);
        format!(
            "FRED {} u={}% u*={}% gap={}% | CPI={}% pi_hat={}%",
            row.year,
            fmt_fixed2(row.unrate),
            fmt_fixed2(u_st),
            fmt_fixed2(gap),
            fmt_fixed2(row.cpi_yoy),
            fmt_fixed2(pi_hat)
        )
    }
}

fn clamp_or(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        quantize_4(v.clamp(lo, hi))
    } else {
        fallback
    }
}

/// Project invalid Phillips Curve parameters onto the valid econometric domain.
pub fn project_and_recover(p: &mut PhillipsParams, sim: &mut PhillipsCurveSim) {
    let def = PhillipsParams::default();
    let max_start = PHILLIPS_END_YEAR - MIN_WINDOW_SPAN;
    p.start_year = p.start_year.clamp(PHILLIPS_START_YEAR, max_start);
    p.end_year = p
        .end_year
        .clamp(p.start_year + MIN_WINDOW_SPAN, PHILLIPS_END_YEAR);
    p.pi_e_pct = clamp_or(p.pi_e_pct, MIN_PI_E_PCT, MAX_PI_E_PCT, def.pi_e_pct);
    p.beta_slope = clamp_or(p.beta_slope, MIN_BETA_SLOPE, MAX_BETA_SLOPE, def.beta_slope);
    p.nairu_shift_pct = clamp_or(
        p.nairu_shift_pct,
        MIN_NAIRU_SHIFT,
        MAX_NAIRU_SHIFT,
        def.nairu_shift_pct,
    );
    p.split_year = p.split_year.clamp(MIN_SPLIT_YEAR, MAX_SPLIT_YEAR);
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f11_phillips_curve_ols_orthogonality_regimes_and_repair_work() {
        let mut sim = PhillipsCurveSim::new(PhillipsRegime::ClassicTradeOff1960);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("FRED 1960"));

        let spec = sim.params.to_spec();
        let parsed = PhillipsParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(PhillipsParams::from_spec("bad=1").is_err());

        // Degenerate / empty OLS edge cases
        let empty = ols_from_xy(&[], &[]);
        assert_eq!(empty.n, 0);
        let const_x = ols_from_xy(&[1.0, 1.0, 1.0], &[2.0, 3.0, 4.0]);
        assert!((const_x.slope - 0.0).abs() < 1e-12);
        assert!((const_x.alpha - 3.0).abs() < 1e-12);
        assert!((const_x.predict_pi(2.0, 1.0) - 5.0).abs() < 1e-12);

        // Verify all 5 historical regimes satisfy exact OLS orthogonality
        for &reg in &ALL_REGIMES {
            sim.select_regime(reg);
            assert!(sim.invariant_ok(), "regime {:?} failed", reg);
            assert_eq!(PhillipsRegime::from_index(reg.index()), reg);
            assert!(!reg.label().is_empty());
            assert!(sim.invariant_text().starts_with("OK:"));
            assert!(sim.metric_text().is_ascii());
            let fit = ols_fit_window(&sim.params, sim.params.start_year, sim.params.end_year);
            assert!(fit.sum_r.abs() <= TOL_ORTHOGONALITY);
            assert!(fit.sum_rx.abs() <= TOL_ORTHOGONALITY);
        }

        // Classic 1960s trade-off has positive beta_ols (downward-sloping Phillips curve)
        let p60 = PhillipsRegime::ClassicTradeOff1960.initial_params();
        let fit60 = ols_fit_window(&p60, 1960, 1969);
        assert!(fit60.beta_ols > 0.5);

        // Post-GFC 2008-2019 curve is much flatter than 1960-1969
        let p08 = PhillipsRegime::FlatPostGfc2008.initial_params();
        let fit08 = ols_fit_window(&p08, 2008, 2019);
        assert!(fit08.beta_ols.abs() < fit60.beta_ols);

        // Falsification paths: start/end bounds, span, split_year, pi_e_pct, beta_slope, nairu_shift_pct
        let valid = PhillipsParams::default();
        let mut bad = valid;
        bad.start_year = 1950;
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("window="));

        bad = valid;
        bad.end_year = 1961;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("end_year-start_year"));

        bad = valid;
        bad.split_year = 2022;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("split_year="));

        bad = valid;
        bad.pi_e_pct = 15.0;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("pi_e_pct="));

        bad = valid;
        bad.beta_slope = 3.5;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("beta_slope="));

        bad = valid;
        bad.nairu_shift_pct = -4.0;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("nairu_shift_pct="));

        // NaN / Inf / out-of-range recovery
        let mut nan_p = PhillipsParams {
            start_year: 2050,
            end_year: 1900,
            pi_e_pct: f64::NAN,
            beta_slope: f64::INFINITY,
            nairu_shift_pct: f64::NEG_INFINITY,
            split_year: 1900,
        };
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());
        assert_eq!(sim.params.start_year, 2022);
        assert_eq!(sim.params.end_year, 2024);
        assert_eq!(sim.params.split_year, MIN_SPLIT_YEAR);

        // Cycle through all 5 regimes back to start
        sim.select_regime(PhillipsRegime::ClassicTradeOff1960);
        for _ in 0..5 {
            sim.cycle_scenario();
        }
        assert_eq!(sim.regime, PhillipsRegime::ClassicTradeOff1960);

        // Step wrap across window end_year
        sim.cursor_year = sim.params.end_year;
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, sim.params.start_year);
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, sim.params.start_year + 1);
        sim.reset();
        assert!(sim.invariant_text().is_ascii());
    }
}

#[cfg(test)]
mod step_clamp_wrap_pins_706 {
    use super::*;

    fn sim_at_1965() -> PhillipsCurveSim {
        let mut sim = PhillipsCurveSim::new(PhillipsRegime::ClassicTradeOff1960);
        sim.cursor_year = 1965;
        sim
    }

    fn assert_close(got: f64, want: f64) {
        assert!((got - want).abs() < 1e-9, "got {got}, want {want}");
    }

    #[test]
    fn step_clamps_dt_to_quarter_second_and_wraps_at_0_35() {
        // dt above 0.25 is clamped: 0.3325 becomes 0.25, below the 0.35 wrap.
        let mut sim = sim_at_1965();
        sim.step(0.3325);
        assert_close(sim.phase_sec, 0.25);
        assert_eq!(sim.cursor_year, 1965);

        // 0.1 + 0.2375 = 0.3375 is just under 0.35: no wrap.
        let mut sim = sim_at_1965();
        sim.phase_sec = 0.1;
        sim.step(0.2375);
        assert_close(sim.phase_sec, 0.3375);
        assert_eq!(sim.cursor_year, 1965);

        // 0.11 + 0.25 = 0.36 wraps to 0.01 and advances the cursor.
        let mut sim = sim_at_1965();
        sim.phase_sec = 0.11;
        sim.step(0.25);
        assert_close(sim.phase_sec, 0.01);
        assert_eq!(sim.cursor_year, 1966);

        // Clamped 0.25 + 0.25 = 0.5 wraps to 0.15 (unclamped would be 0.175).
        let mut sim = sim_at_1965();
        sim.step(0.2625);
        sim.step(0.2625);
        assert_close(sim.phase_sec, 0.15);
        assert_eq!(sim.cursor_year, 1966);

        // Unclamped 0.2375 + 0.2375 = 0.475 wraps to 0.125.
        let mut sim = sim_at_1965();
        sim.step(0.2375);
        sim.step(0.2375);
        assert_close(sim.phase_sec, 0.125);
        assert_eq!(sim.cursor_year, 1966);
    }
}

#[cfg(test)]
mod bounds_valid_limits_pins_722 {
    use super::*;

    #[test]
    fn default_params_are_within_bounds() {
        assert!(PhillipsParams::default().bounds_valid());
    }

    fn valid_with_pi_e(pi_e_pct: f64) -> bool {
        PhillipsParams {
            pi_e_pct,
            ..PhillipsParams::default()
        }
        .bounds_valid()
    }

    fn valid_with_beta(beta_slope: f64) -> bool {
        PhillipsParams {
            beta_slope,
            ..PhillipsParams::default()
        }
        .bounds_valid()
    }

    fn valid_with_nairu(nairu_shift_pct: f64) -> bool {
        PhillipsParams {
            nairu_shift_pct,
            ..PhillipsParams::default()
        }
        .bounds_valid()
    }

    #[test]
    fn pi_e_pct_limits_pinned_at_0_and_10() {
        assert!(valid_with_pi_e(0.0));
        assert!(!valid_with_pi_e(-0.1));
        assert!(valid_with_pi_e(9.6));
        assert!(valid_with_pi_e(10.0));
        assert!(!valid_with_pi_e(10.4));
    }

    #[test]
    fn beta_slope_limits_pinned_at_0_and_2() {
        assert!(valid_with_beta(0.0));
        assert!(!valid_with_beta(-0.1));
        assert!(valid_with_beta(1.92));
        assert!(!valid_with_beta(2.08));
    }

    #[test]
    fn nairu_shift_limits_pinned_at_minus_2_and_2() {
        assert!(valid_with_nairu(-1.92));
        assert!(!valid_with_nairu(-2.08));
        assert!(valid_with_nairu(1.92));
        assert!(!valid_with_nairu(2.08));
    }
}
