//! F03: Stock Market Total Return on Approximate Prices (`stock-market-history-shiller`).
//! The price, dividend and CPI columns are approximate, not the published series: most points sit
//! on straight lines between a few years, so every return here is an illustration.
//! Verifies exact multiplicative log total-return identity:
//! `|ln(TR_end/TR_start) - Σ[ln(1 + (P_t - P_{t-1} + D_t)/P_{t-1}) + ln(1 - f)]| <= 1e-9`.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, fmt_sci1, in_closed, in_open_closed, parse_kv_pairs,
    quantize_4, reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{shiller_row, SHILLER_END_YEAR, SHILLER_START_YEAR};

pub const TOL_TR: f64 = 1e-9;
pub const MAX_FEE: f64 = 0.50;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShillerParams {
    pub start_year: i32,
    pub end_year: i32,
    pub fee: f64,
    /// `0` = Nominal TR, `1` = Real (CPI-deflated) TR.
    pub real_mode: i32,
    pub initial_capital: f64,
}

impl Default for ShillerParams {
    fn default() -> Self {
        Self {
            start_year: 1926,
            end_year: 2024,
            fee: 0.0010,
            real_mode: 1,
            initial_capital: 100.0,
        }
    }
}

impl ShillerParams {
    pub fn to_spec(&self) -> String {
        format!(
            "start_year={}\nend_year={}\nfee={}\nreal_mode={}\ninitial_capital={}",
            self.start_year,
            self.end_year,
            fmt_fixed4(self.fee),
            self.real_mode,
            fmt_fixed2(self.initial_capital),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &[
                "start_year",
                "end_year",
                "fee",
                "real_mode",
                "initial_capital",
            ],
        )?;
        Ok(Self {
            start_year: req_i32(&pairs, "start_year")?,
            end_year: req_i32(&pairs, "end_year")?,
            fee: req_f64(&pairs, "fee")?,
            real_mode: req_i32(&pairs, "real_mode")?,
            initial_capital: req_f64(&pairs, "initial_capital")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (SHILLER_START_YEAR..SHILLER_END_YEAR).contains(&self.start_year)
            && (SHILLER_START_YEAR + 1..=SHILLER_END_YEAR).contains(&self.end_year)
            && self.start_year < self.end_year
            && in_closed(self.fee, 0.0, MAX_FEE)
            && matches!(self.real_mode, 0 | 1)
            && in_open_closed(self.initial_capital, 0.0, 1_000_000.0)
    }
}

/// Summary of multiplicative total-return compounding & log identity verification.
#[derive(Clone, Copy, Debug)]
pub struct TotalReturnSummary {
    pub nominal_end: f64,
    pub real_end: f64,
    pub cagr: f64,
    pub log_identity_residual: f64,
}

/// Compute exact multiplicative total-return wealth and verify log-sum identity.
pub fn compute_total_return(p: &ShillerParams) -> TotalReturnSummary {
    let s = p.start_year.clamp(SHILLER_START_YEAR, SHILLER_END_YEAR - 1);
    let e = p.end_year.clamp(s + 1, SHILLER_END_YEAR);
    let fee_factor = 1.0 - p.fee;
    let mut tr = p.initial_capital;
    let mut log_sum = 0.0_f64;
    let mut prev = shiller_row(s);
    for y in (s + 1)..=e {
        let cur = shiller_row(y);
        let gross = 1.0 + (cur.price - prev.price + cur.dividend) / prev.price;
        tr *= gross * fee_factor;
        log_sum += gross.ln() + fee_factor.ln();
        prev = cur;
    }
    let residual = ((tr / p.initial_capital).ln() - log_sum).abs();
    let cpi0 = shiller_row(s).cpi;
    let cpi1 = shiller_row(e).cpi;
    let real_end = tr * (cpi0 / cpi1);
    let end_val = if p.real_mode == 1 { real_end } else { tr };
    let years = (e - s) as f64;
    let cagr = (end_val / p.initial_capital).powf(1.0 / years) - 1.0;
    TotalReturnSummary {
        nominal_end: tr,
        real_end,
        cagr,
        log_identity_residual: residual,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShillerScenario {
    ModernReal1926,
    FullHistory1871,
    HighFeeDrag1970,
}

impl ShillerScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::ModernReal1926 => "Window: 1926-2024 (Real CPI-Deflated)",
            Self::FullHistory1871 => "Window: 1871-2024 (Nominal)",
            Self::HighFeeDrag1970 => "Window: 1970-2024 (1.50% Fee Drag)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::ModernReal1926 => Self::FullHistory1871,
            Self::FullHistory1871 => Self::HighFeeDrag1970,
            Self::HighFeeDrag1970 => Self::ModernReal1926,
        }
    }

    pub fn initial_params(self) -> ShillerParams {
        match self {
            Self::ModernReal1926 => ShillerParams::default(),
            Self::FullHistory1871 => ShillerParams {
                start_year: 1871,
                end_year: 2024,
                fee: 0.0005,
                real_mode: 0,
                initial_capital: 100.0,
            },
            Self::HighFeeDrag1970 => ShillerParams {
                start_year: 1970,
                end_year: 2024,
                fee: 0.0150,
                real_mode: 1,
                initial_capital: 100.0,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct ShillerHistorySim {
    pub params: ShillerParams,
    pub scenario: ShillerScenario,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

impl ShillerHistorySim {
    pub fn new(scenario: ShillerScenario) -> Self {
        let params = scenario.initial_params();
        Self {
            cursor_year: params.end_year,
            params,
            scenario,
            phase_sec: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::new(sc);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: ShillerParams) {
        self.params = next;
        self.cursor_year = next.end_year.clamp(SHILLER_START_YEAR, SHILLER_END_YEAR);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.20 {
            self.phase_sec -= 0.20;
            let s = self
                .params
                .start_year
                .clamp(SHILLER_START_YEAR, SHILLER_END_YEAR - 1);
            let e = self.params.end_year.clamp(s + 1, SHILLER_END_YEAR);
            self.cursor_year = if self.cursor_year >= e {
                s
            } else {
                self.cursor_year + 1
            };
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !(SHILLER_START_YEAR..SHILLER_END_YEAR).contains(&p.start_year)
            || !(SHILLER_START_YEAR + 1..=SHILLER_END_YEAR).contains(&p.end_year)
            || p.start_year >= p.end_year
        {
            return Err(format!(
                "window {}..={} requires 1871 <= start < end <= 2024",
                p.start_year, p.end_year
            ));
        }
        if !p.fee.is_finite() || p.fee < 0.0 || p.fee > MAX_FEE {
            return Err(format!(
                "fee={} must be in [0.0, 0.50] for ln(1-f)",
                fmt_fixed4(p.fee)
            ));
        }
        if !matches!(p.real_mode, 0 | 1) {
            return Err(format!(
                "real_mode={} must be 0 (Nominal) or 1 (Real)",
                p.real_mode
            ));
        }
        if !p.initial_capital.is_finite()
            || p.initial_capital <= 0.0
            || p.initial_capital > 1_000_000.0
        {
            return Err(format!(
                "initial_capital={} must be in (0, 1e6]",
                fmt_fixed2(p.initial_capital)
            ));
        }
        let tr = compute_total_return(p);
        check_tol(
            tr.nominal_end.is_finite()
                && tr.real_end.is_finite()
                && tr.log_identity_residual <= TOL_TR,
            "log total-return residual > 1e-9",
        )
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Err(reason) => format!("FALSIFIED: {reason}"),
            Ok(()) => {
                let tr = compute_total_return(&self.params);
                format!(
                    "OK: |ln(TR)-sum(ln)|={} <= 1e-9 illustrative CAGR={}%",
                    fmt_sci1(tr.log_identity_residual),
                    fmt_fixed2(tr.cagr * 100.0)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let tr = compute_total_return(&self.params);
        let mode = if self.params.real_mode == 1 {
            "Real"
        } else {
            "Nominal"
        };
        let end_v = if self.params.real_mode == 1 {
            tr.real_end
        } else {
            tr.nominal_end
        };
        format!(
            "Illustrative {} TR {}->{}: ${} (CAGR {}%) | approximate figures, not the published series",
            mode,
            self.params.start_year,
            self.params.end_year,
            fmt_fixed2(end_v),
            fmt_fixed2(tr.cagr * 100.0)
        )
    }
}

/// Project invalid Shiller parameters onto valid domain (`0 <= fee <= 0.05`, valid window, positive capital).
pub fn project_and_recover(p: &mut ShillerParams, sim: &mut ShillerHistorySim) {
    let s = p.start_year.clamp(SHILLER_START_YEAR, SHILLER_END_YEAR - 1);
    let e = if p.end_year <= s {
        (s + 20).min(SHILLER_END_YEAR)
    } else {
        p.end_year.clamp(s + 1, SHILLER_END_YEAR)
    };
    p.start_year = s;
    p.end_year = e;
    p.fee = if p.fee.is_finite() {
        quantize_4(p.fee.clamp(0.0, 0.05))
    } else {
        0.0010
    };
    p.real_mode = if p.real_mode == 0 { 0 } else { 1 };
    p.initial_capital = if p.initial_capital.is_finite() {
        p.initial_capital.clamp(1.0, 1_000_000.0)
    } else {
        100.0
    };
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f03_shiller_log_total_return_identity_and_repair_work() {
        let mut sim = ShillerHistorySim::new(ShillerScenario::ModernReal1926);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("Real TR 1926->2024"));
        assert!(sim
            .metric_text()
            .contains("approximate figures, not the published series"));

        let spec = sim.params.to_spec();
        let parsed = ShillerParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(ShillerParams::from_spec("bad=1").is_err());

        // fee >= 1.0 -> FALSIFIED -> Repair
        let mut bad_fee = sim.params;
        bad_fee.fee = 1.0;
        sim.apply_params(bad_fee);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("ln(1-f)"));
        let mut p = sim.params;
        project_and_recover(&mut p, &mut sim);
        assert!(sim.invariant_ok());
        assert!((sim.params.fee - 0.05).abs() < 1e-9);

        // Inverted window -> FALSIFIED -> Repair
        let mut bad_win = sim.params;
        bad_win.start_year = 2020;
        bad_win.end_year = 2000;
        sim.apply_params(bad_win);
        assert!(sim.invariant_text().contains("window"));
        let mut p2 = sim.params;
        project_and_recover(&mut p2, &mut sim);
        assert!(sim.invariant_ok());

        // Bad real_mode and bad initial_capital
        let valid = sim.params;
        let mut bad_mode = valid;
        bad_mode.real_mode = 2;
        sim.apply_params(bad_mode);
        assert!(sim.invariant_text().contains("real_mode"));

        let mut bad_cap = valid;
        bad_cap.initial_capital = -5.0;
        sim.apply_params(bad_cap);
        assert!(sim.invariant_text().contains("initial_capital"));

        // NaN recovery
        let mut nan_p = sim.params;
        nan_p.fee = f64::NAN;
        nan_p.initial_capital = f64::NAN;
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());

        // Scenario cycle + step wrap + nominal metric
        assert!(sim.scenario.label().contains("1926"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("1871"));
        assert!(sim.metric_text().contains("Nominal TR"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("1.50% Fee"));
        sim.cycle_scenario();
        assert_eq!(sim.scenario, ShillerScenario::ModernReal1926);

        sim.cursor_year = sim.params.end_year;
        sim.step(0.12);
        sim.step(0.12);
        assert_eq!(sim.cursor_year, sim.params.start_year);
        sim.step(0.25);
        assert_eq!(sim.cursor_year, sim.params.start_year + 1);
        sim.reset();
        assert!(sim.invariant_text().is_ascii());
        assert!(sim.metric_text().is_ascii());
    }
}

#[cfg(test)]
mod bounds_threshold_pins {
    use super::*;

    #[test]
    fn fee_ceiling_max_fee_0_50_upper_bound_pinned() {
        let base = ShillerParams::default();
        assert!(base.bounds_valid());
        let with_fee = |fee: f64| ShillerParams { fee, ..base };
        // fee step 0.0001: one step below (0.4999) and at 0.50 are in; one step above (0.5001) is out.
        assert!(with_fee(0.4999).bounds_valid());
        assert!(with_fee(0.50).bounds_valid());
        assert!(!with_fee(0.5001).bounds_valid());
        assert!(!with_fee(0.505).bounds_valid());
        assert!(!with_fee(0.525).bounds_valid());
    }

    #[test]
    fn capital_ceiling_1_000_000_0_upper_bound_pinned() {
        let base = ShillerParams::default();
        assert!(base.bounds_valid());
        let with_capital = |initial_capital: f64| ShillerParams {
            initial_capital,
            ..base
        };
        // capital step 0.01: one step below (999_999.99) and at 1_000_000.0 are in; one step above is out.
        assert!(with_capital(999_999.99).bounds_valid());
        assert!(with_capital(1_000_000.0).bounds_valid());
        assert!(!with_capital(1_000_000.01).bounds_valid());
        assert!(!with_capital(1_000_000.5).bounds_valid());
        assert!(!with_capital(1_050_000.0).bounds_valid());
    }
}
