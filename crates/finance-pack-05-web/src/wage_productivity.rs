//! F10: US Real Wages vs Nonfarm Business Productivity (1947-2024) (`real-wage-productivity-gap`).
//! Pure-Rust `f64` index normalization and CPI-U vs PCE deflator wedge decomposition grounded in
//! BLS `OPHNFB`, `COMPNFB`, BLS `CPI-U`, and BEA `PCEPI` (`US-Gov-PD`).

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, in_closed, parse_kv_pairs, quantize_4, reject_unknown_keys,
    req_f64, req_i32,
};
use crate::data::{wage_row, WageProdRow, WAGE_END_YEAR, WAGE_START_YEAR};

pub const TOL_INDEX: f64 = 1e-9;
pub const MIN_PCE_WEIGHT_PCT: f64 = 0.0;
pub const MAX_PCE_WEIGHT_PCT: f64 = 100.0;
pub const MIN_BENEFIT_SHARE_PCT: f64 = 0.0;
pub const MAX_BENEFIT_SHARE_PCT: f64 = 40.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WageProdParams {
    pub base_year: i32,
    pub focus_year: i32,
    pub pce_weight_pct: f64,
    pub benefit_share_pct: f64,
}

impl Default for WageProdParams {
    fn default() -> Self {
        Self {
            base_year: 1973,
            focus_year: 2024,
            pce_weight_pct: 50.0000,
            benefit_share_pct: 19.0000,
        }
    }
}

impl WageProdParams {
    pub fn to_spec(&self) -> String {
        format!(
            "base_year={}\nfocus_year={}\npce_weight_pct={}\nbenefit_share_pct={}",
            self.base_year,
            self.focus_year,
            fmt_fixed4(self.pce_weight_pct),
            fmt_fixed4(self.benefit_share_pct),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &[
                "base_year",
                "focus_year",
                "pce_weight_pct",
                "benefit_share_pct",
            ],
        )?;
        Ok(Self {
            base_year: req_i32(&pairs, "base_year")?,
            focus_year: req_i32(&pairs, "focus_year")?,
            pce_weight_pct: req_f64(&pairs, "pce_weight_pct")?,
            benefit_share_pct: req_f64(&pairs, "benefit_share_pct")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (WAGE_START_YEAR..=WAGE_END_YEAR).contains(&self.base_year)
            && (WAGE_START_YEAR..=WAGE_END_YEAR).contains(&self.focus_year)
            && in_closed(self.pce_weight_pct, MIN_PCE_WEIGHT_PCT, MAX_PCE_WEIGHT_PCT)
            && in_closed(
                self.benefit_share_pct,
                MIN_BENEFIT_SHARE_PCT,
                MAX_BENEFIT_SHARE_PCT,
            )
    }
}

/// Productivity index rebased to `base`: `100.0 * prod(t) / prod(base_year)`.
pub fn prod_index(row: WageProdRow, base: WageProdRow) -> f64 {
    100.0 * row.ophnfb / base.ophnfb
}

/// CPI-U deflated real compensation index rebased to `base`.
pub fn wage_cpi_index(row: WageProdRow, base: WageProdRow) -> f64 {
    100.0 * (row.compnfb / row.cpi_u) / (base.compnfb / base.cpi_u)
}

/// BEA PCE deflated real compensation index rebased to `base`.
pub fn wage_pce_index(row: WageProdRow, base: WageProdRow) -> f64 {
    100.0 * (row.compnfb / row.pce_pi) / (base.compnfb / base.pce_pi)
}

/// Blended real compensation index (`0% = pure CPI-U`, `100% = pure PCE`).
pub fn blended_wage_index(cpi_idx: f64, pce_idx: f64, pce_weight_pct: f64) -> f64 {
    let w = pce_weight_pct / 100.0;
    (1.0 - w) * cpi_idx + w * pce_idx
}

/// Take-home cash wage index after non-wage benefits share (`benefit_share_pct`).
pub fn cash_wage_index(blended_idx: f64, benefit_share_pct: f64) -> f64 {
    blended_idx * (1.0 - benefit_share_pct / 100.0)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WagePointMetrics {
    pub i_prod: f64,
    pub i_wage_cpi: f64,
    pub i_wage_pce: f64,
    pub i_wage_blended: f64,
    pub i_cash_wage: f64,
    pub total_gap_pts: f64,
    pub deflator_wedge_pts: f64,
    pub labor_benefit_wedge_pts: f64,
    pub total_gap_pct: f64,
    pub deflator_wedge_pct: f64,
}

/// Compute normalized productivity, CPI/PCE real wages, and gap decomposition at `year`.
pub fn evaluate_year(p: &WageProdParams, year: i32) -> WagePointMetrics {
    let row = wage_row(year);
    let base = wage_row(p.base_year);
    let i_prod = prod_index(row, base);
    let i_wage_cpi = wage_cpi_index(row, base);
    let i_wage_pce = wage_pce_index(row, base);
    let i_wage_blended = blended_wage_index(i_wage_cpi, i_wage_pce, p.pce_weight_pct);
    let i_cash_wage = cash_wage_index(i_wage_blended, p.benefit_share_pct);
    let total_gap_pts = i_prod - i_wage_cpi;
    let deflator_wedge_pts = i_wage_pce - i_wage_cpi;
    let labor_benefit_wedge_pts = i_prod - i_wage_pce;
    let total_gap_pct = 100.0 * total_gap_pts / i_prod;
    let deflator_wedge_pct = 100.0 * deflator_wedge_pts / i_prod;
    WagePointMetrics {
        i_prod,
        i_wage_cpi,
        i_wage_pce,
        i_wage_blended,
        i_cash_wage,
        total_gap_pts,
        deflator_wedge_pts,
        labor_benefit_wedge_pts,
        total_gap_pct,
        deflator_wedge_pct,
    }
}

/// Max base-year index normalization residual `|I(base_year) - 100.0|` across all 3 series.
pub fn base_norm_residual(base_year: i32) -> f64 {
    let base = wage_row(base_year);
    let r_prod = (prod_index(base, base) - 100.0).abs();
    let r_cpi = (wage_cpi_index(base, base) - 100.0).abs();
    let r_pce = (wage_pce_index(base, base) - 100.0).abs();
    r_prod.max(r_cpi).max(r_pce)
}

/// CPI-U vs PCE deflator ratio identity residual at `year` relative to `base_year`.
pub fn deflator_ratio_residual(year: i32, base_year: i32) -> f64 {
    let row = wage_row(year);
    let base = wage_row(base_year);
    let lhs = wage_pce_index(row, base) / wage_cpi_index(row, base);
    let rhs = (row.cpi_u / base.cpi_u) / (row.pce_pi / base.pce_pi);
    (lhs - rhs).abs()
}

/// Conservation residual `|(deflator_wedge + labor_benefit_wedge) - total_gap|`.
pub fn wedge_sum_residual(m: &WagePointMetrics) -> f64 {
    ((m.deflator_wedge_pts + m.labor_benefit_wedge_pts) - m.total_gap_pts).abs()
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WageRegime {
    GreatDivergence1973 = 0,
    PostWwiiGoldenAge1948 = 1,
    DotComBoom1995 = 2,
    PreGfcPeak2007 = 3,
    PandemicRebound2020 = 4,
}

pub const ALL_WAGE_REGIMES: [WageRegime; 5] = [
    WageRegime::GreatDivergence1973,
    WageRegime::PostWwiiGoldenAge1948,
    WageRegime::DotComBoom1995,
    WageRegime::PreGfcPeak2007,
    WageRegime::PandemicRebound2020,
];

const REGIME_SPECS: [(&str, WageProdParams); 5] = [
    (
        "1973 Great Divergence Baseline",
        WageProdParams {
            base_year: 1973,
            focus_year: 2024,
            pce_weight_pct: 50.0000,
            benefit_share_pct: 19.0000,
        },
    ),
    (
        "1948 Post-WWII Golden Age",
        WageProdParams {
            base_year: 1948,
            focus_year: 1973,
            pce_weight_pct: 50.0000,
            benefit_share_pct: 10.0000,
        },
    ),
    (
        "1995 Dot-Com Productivity Boom",
        WageProdParams {
            base_year: 1995,
            focus_year: 2007,
            pce_weight_pct: 50.0000,
            benefit_share_pct: 18.0000,
        },
    ),
    (
        "2007 Pre-GFC Peak",
        WageProdParams {
            base_year: 1973,
            focus_year: 2007,
            pce_weight_pct: 0.0000,
            benefit_share_pct: 19.0000,
        },
    ),
    (
        "2020-2024 Pandemic Wage Rebound",
        WageProdParams {
            base_year: 2020,
            focus_year: 2024,
            pce_weight_pct: 100.0000,
            benefit_share_pct: 20.0000,
        },
    ),
];

impl WageRegime {
    pub fn from_index(idx: usize) -> Self {
        ALL_WAGE_REGIMES[idx % ALL_WAGE_REGIMES.len()]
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

    pub fn initial_params(self) -> WageProdParams {
        REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct WageProductivitySim {
    pub params: WageProdParams,
    pub regime: WageRegime,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

fn check_year_bounds(p: &WageProdParams) -> Result<(), String> {
    if !(WAGE_START_YEAR..=WAGE_END_YEAR).contains(&p.base_year) {
        return Err(format!(
            "base_year={} out of [{WAGE_START_YEAR}, {WAGE_END_YEAR}]",
            p.base_year
        ));
    }
    if !(WAGE_START_YEAR..=WAGE_END_YEAR).contains(&p.focus_year) {
        return Err(format!(
            "focus_year={} out of [{WAGE_START_YEAR}, {WAGE_END_YEAR}]",
            p.focus_year
        ));
    }
    Ok(())
}

fn check_share_bounds(p: &WageProdParams) -> Result<(), String> {
    if !in_closed(p.pce_weight_pct, MIN_PCE_WEIGHT_PCT, MAX_PCE_WEIGHT_PCT) {
        return Err(format!(
            "pce_weight_pct={} out of [0.0, 100.0]",
            fmt_fixed2(p.pce_weight_pct)
        ));
    }
    if !in_closed(
        p.benefit_share_pct,
        MIN_BENEFIT_SHARE_PCT,
        MAX_BENEFIT_SHARE_PCT,
    ) {
        return Err(format!(
            "benefit_share_pct={} out of [0.0, 40.0]",
            fmt_fixed2(p.benefit_share_pct)
        ));
    }
    Ok(())
}

fn check_wage_contract(p: &WageProdParams) -> Result<WagePointMetrics, String> {
    check_year_bounds(p)?;
    check_share_bounds(p)?;
    let m = evaluate_year(p, p.focus_year);
    let norm_ok = base_norm_residual(p.base_year) <= TOL_INDEX;
    check_tol(norm_ok, "base-year normalization residual > 1e-9")?;
    let defl_ok = deflator_ratio_residual(p.focus_year, p.base_year) <= TOL_INDEX;
    check_tol(defl_ok, "CPI/PCE deflator wedge ratio residual > 1e-9")?;
    let sum_ok = wedge_sum_residual(&m) <= TOL_INDEX;
    check_tol(sum_ok, "gap decomposition sum residual > 1e-9")?;
    Ok(m)
}

impl WageProductivitySim {
    pub fn new(regime: WageRegime) -> Self {
        let params = regime.initial_params();
        Self {
            cursor_year: params.focus_year,
            params,
            regime,
            phase_sec: 0.0,
            steps: 0,
        }
    }

    pub fn select_regime(&mut self, regime: WageRegime) {
        self.regime = regime;
        self.params = regime.initial_params();
        self.cursor_year = self.params.focus_year;
        self.phase_sec = 0.0;
        self.steps = 0;
    }

    pub fn reset(&mut self) {
        self.select_regime(self.regime);
    }

    pub fn cycle_scenario(&mut self) {
        self.select_regime(self.regime.next());
    }

    pub fn apply_params(&mut self, params: WageProdParams) {
        self.params = params;
        self.cursor_year = params.focus_year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
        self.phase_sec = 0.0;
    }

    pub fn step(&mut self, dt_sec: f64) {
        let dt = dt_sec.clamp(0.0, 0.25);
        self.phase_sec = (self.phase_sec + dt) % 16.0;
        let span = (WAGE_END_YEAR - WAGE_START_YEAR) as f64;
        let offset = ((self.phase_sec / 16.0) * span).floor() as i32;
        self.cursor_year = (WAGE_START_YEAR + offset).clamp(WAGE_START_YEAR, WAGE_END_YEAR);
        self.steps += 1;
    }

    pub fn invariant_ok(&self) -> bool {
        check_wage_contract(&self.params).is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match check_wage_contract(&self.params) {
            Ok(m) => format!(
                "OK: I({})=100 | {} Prod={} CPI={} PCE={} (wedge={}%)",
                self.params.base_year,
                self.params.focus_year,
                fmt_fixed2(m.i_prod),
                fmt_fixed2(m.i_wage_cpi),
                fmt_fixed2(m.i_wage_pce),
                fmt_fixed2(m.deflator_wedge_pct),
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        let by = self.params.base_year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
        let cy = self.cursor_year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
        let safe = WageProdParams {
            base_year: by,
            focus_year: cy,
            pce_weight_pct: clamp_finite(
                self.params.pce_weight_pct,
                MIN_PCE_WEIGHT_PCT,
                MAX_PCE_WEIGHT_PCT,
                50.0,
            ),
            benefit_share_pct: clamp_finite(
                self.params.benefit_share_pct,
                MIN_BENEFIT_SHARE_PCT,
                MAX_BENEFIT_SHARE_PCT,
                19.0,
            ),
        };
        let m = evaluate_year(&safe, cy);
        format!(
            "{cy} (base {by}): Prod={} Blend={} Cash={} | Gap={}% (Defl={}%)",
            fmt_fixed2(m.i_prod),
            fmt_fixed2(m.i_wage_blended),
            fmt_fixed2(m.i_cash_wage),
            fmt_fixed2(m.total_gap_pct),
            fmt_fixed2(m.deflator_wedge_pct),
        )
    }
}

fn clamp_finite(val: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if val.is_finite() {
        quantize_4(val.clamp(lo, hi))
    } else {
        fallback
    }
}

/// Project invalid parameters back onto the valid wage-productivity domain.
pub fn project_and_recover(params: &mut WageProdParams, sim: &mut WageProductivitySim) {
    params.base_year = params.base_year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
    params.focus_year = params.focus_year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
    params.pce_weight_pct = clamp_finite(
        params.pce_weight_pct,
        MIN_PCE_WEIGHT_PCT,
        MAX_PCE_WEIGHT_PCT,
        50.0,
    );
    params.benefit_share_pct = clamp_finite(
        params.benefit_share_pct,
        MIN_BENEFIT_SHARE_PCT,
        MAX_BENEFIT_SHARE_PCT,
        19.0,
    );
    sim.apply_params(*params);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_and_deflator_wedge_hold_across_all_years() {
        for base_year in [1947, 1948, 1973, 1995, 2007, 2020, 2024] {
            assert!(base_norm_residual(base_year) <= TOL_INDEX);
            let p = WageProdParams {
                base_year,
                focus_year: 2024,
                pce_weight_pct: 50.0,
                benefit_share_pct: 19.0,
            };
            for y in WAGE_START_YEAR..=WAGE_END_YEAR {
                assert!(deflator_ratio_residual(y, base_year) <= TOL_INDEX);
                let m = evaluate_year(&p, y);
                assert!(wedge_sum_residual(&m) <= TOL_INDEX);
                assert!((m.i_wage_blended - 0.5 * (m.i_wage_cpi + m.i_wage_pce)).abs() <= 1e-9);
                assert!((m.i_cash_wage - m.i_wage_blended * 0.81).abs() <= 1e-9);
            }
        }
    }

    #[test]
    fn blended_weight_extremes_match_cpi_and_pce() {
        let mut p = WageProdParams {
            pce_weight_pct: 0.0,
            ..Default::default()
        };
        let m0 = evaluate_year(&p, 2024);
        assert!((m0.i_wage_blended - m0.i_wage_cpi).abs() <= TOL_INDEX);

        p.pce_weight_pct = 100.0;
        let m100 = evaluate_year(&p, 2024);
        assert!((m100.i_wage_blended - m100.i_wage_pce).abs() <= TOL_INDEX);
        assert!(m100.deflator_wedge_pts > 0.0);
        assert!(m100.total_gap_pts > m100.deflator_wedge_pts);
    }

    #[test]
    fn spec_roundtrip_and_falsification_repair_work() {
        let p = WageProdParams::default();
        let spec = p.to_spec();
        assert_eq!(WageProdParams::from_spec(&spec).unwrap(), p);
        assert!(WageProdParams::from_spec("unknown=1").is_err());

        let mut sim = WageProductivitySim::new(WageRegime::GreatDivergence1973);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("2024"));

        for bad in [
            WageProdParams {
                base_year: 1940,
                ..p
            },
            WageProdParams {
                focus_year: 2030,
                ..p
            },
            WageProdParams {
                pce_weight_pct: 120.0,
                ..p
            },
            WageProdParams {
                pce_weight_pct: f64::NAN,
                ..p
            },
            WageProdParams {
                benefit_share_pct: -5.0,
                ..p
            },
            WageProdParams {
                benefit_share_pct: f64::INFINITY,
                ..p
            },
        ] {
            assert!(!bad.bounds_valid());
            sim.apply_params(bad);
            assert!(!sim.invariant_ok());
            assert!(sim.invariant_text().starts_with("FALSIFIED:"));
            assert!(!sim.metric_text().is_empty());

            let mut repaired = bad;
            project_and_recover(&mut repaired, &mut sim);
            assert!(repaired.bounds_valid());
            assert!(sim.invariant_ok());
        }
    }

    #[test]
    fn all_five_regimes_stepping_and_reset_work() {
        let mut sim = WageProductivitySim::new(WageRegime::GreatDivergence1973);
        for (idx, reg) in ALL_WAGE_REGIMES.iter().enumerate() {
            assert_eq!(WageRegime::from_index(idx), *reg);
            assert_eq!(reg.index(), idx);
            sim.select_regime(*reg);
            assert!(sim.invariant_ok());
            assert!(!reg.label().is_empty());
        }
        sim.cycle_scenario();
        assert_eq!(sim.regime, WageRegime::GreatDivergence1973);
        for _ in 0..8 {
            sim.step(0.2);
        }
        assert_eq!(sim.steps, 8);
        sim.reset();
        assert_eq!(sim.steps, 0);
    }
}

#[cfg(test)]
mod share_bounds_pins {
    use super::*;

    fn with_shares(pce_weight_pct: f64, benefit_share_pct: f64) -> WageProdParams {
        WageProdParams {
            base_year: 1973,
            focus_year: 2024,
            pce_weight_pct,
            benefit_share_pct,
        }
    }

    #[test]
    fn pce_weight_100_and_benefit_share_40_upper_bounds_pinned_lower_at_zero() {
        assert!(with_shares(50.0, 19.0).bounds_valid());
        assert!(with_shares(100.0, 19.0).bounds_valid());
        assert!(!with_shares(100.5, 19.0).bounds_valid());
        assert!(with_shares(0.0, 19.0).bounds_valid());
        assert!(!with_shares(-0.5, 19.0).bounds_valid());
        assert!(with_shares(50.0, 40.0).bounds_valid());
        assert!(!with_shares(50.0, 40.2).bounds_valid());
        assert!(with_shares(50.0, 0.0).bounds_valid());
        assert!(!with_shares(50.0, -0.5).bounds_valid());
        assert!(check_share_bounds(&with_shares(100.0, 40.0)).is_ok());
        let err = check_share_bounds(&with_shares(50.0, 40.2)).unwrap_err();
        assert!(err.contains("benefit_share_pct=40.20"));
    }
}

#[cfg(test)]
mod focus_year_cursor_clamp {
    use super::*;

    fn cursor_after_focus(focus_year: i32) -> i32 {
        let mut sim = WageProductivitySim::new(WageRegime::GreatDivergence1973);
        let params = WageProdParams {
            focus_year,
            ..WageProdParams::default()
        };
        sim.apply_params(params);
        sim.cursor_year
    }

    #[test]
    fn focus_year_at_end_year_kept_and_one_over_clamped_to_end() {
        assert_eq!(cursor_after_focus(WAGE_END_YEAR), WAGE_END_YEAR);
        assert_eq!(cursor_after_focus(WAGE_END_YEAR - 1), WAGE_END_YEAR - 1);
        assert_eq!(cursor_after_focus(WAGE_END_YEAR + 1), WAGE_END_YEAR);
    }

    #[test]
    fn focus_year_at_start_year_kept_and_one_under_clamped_to_start() {
        assert_eq!(cursor_after_focus(WAGE_START_YEAR + 1), WAGE_START_YEAR + 1);
        assert_eq!(cursor_after_focus(WAGE_START_YEAR), WAGE_START_YEAR);
        assert_eq!(cursor_after_focus(WAGE_START_YEAR - 1), WAGE_START_YEAR);
    }
}
