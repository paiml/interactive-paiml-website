//! F07: Taylor Rule vs Effective Federal Funds Rate (1960-2024) (`taylor-rule-fed-funds`).
//! Pure-Rust `f64` Taylor (1993) / Taylor (1999) monetary policy rule with ZLB floor toggle,
//! with recorded FRED `FEDFUNDS` and `PCEPILFE` (Core PCE YoY %). The output gap column is approximate,
//! not the published series, so the rule's rate and the stance gap are illustrations.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, fmt_sci1, in_closed, parse_kv_pairs, quantize_4,
    reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{taylor_row, TaylorDataRow, TAYLOR_END_YEAR, TAYLOR_START_YEAR};

pub const TOL_IDENTITY: f64 = 1e-9;
pub const MIN_R_STAR: f64 = -2.0;
pub const MAX_R_STAR: f64 = 8.0;
pub const MIN_PI_STAR: f64 = 0.0;
pub const MAX_PI_STAR: f64 = 10.0;
pub const MIN_WEIGHT: f64 = 0.0;
pub const MAX_WEIGHT: f64 = 3.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TaylorParams {
    pub year: i32,
    pub r_star: f64,
    pub pi_star: f64,
    pub w_pi: f64,
    pub w_y: f64,
    pub zlb_floor: i32,
}

impl Default for TaylorParams {
    fn default() -> Self {
        Self {
            year: 1993,
            r_star: 2.0000,
            pi_star: 2.0000,
            w_pi: 0.5000,
            w_y: 0.5000,
            zlb_floor: 1,
        }
    }
}

impl TaylorParams {
    pub fn to_spec(&self) -> String {
        format!(
            "year={}\nr_star={}\npi_star={}\nw_pi={}\nw_y={}\nzlb_floor={}",
            self.year,
            fmt_fixed4(self.r_star),
            fmt_fixed4(self.pi_star),
            fmt_fixed4(self.w_pi),
            fmt_fixed4(self.w_y),
            self.zlb_floor,
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &["year", "r_star", "pi_star", "w_pi", "w_y", "zlb_floor"],
        )?;
        Ok(Self {
            year: req_i32(&pairs, "year")?,
            r_star: req_f64(&pairs, "r_star")?,
            pi_star: req_f64(&pairs, "pi_star")?,
            w_pi: req_f64(&pairs, "w_pi")?,
            w_y: req_f64(&pairs, "w_y")?,
            zlb_floor: req_i32(&pairs, "zlb_floor")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (TAYLOR_START_YEAR..=TAYLOR_END_YEAR).contains(&self.year)
            && in_closed(self.r_star, MIN_R_STAR, MAX_R_STAR)
            && in_closed(self.pi_star, MIN_PI_STAR, MAX_PI_STAR)
            && in_closed(self.w_pi, MIN_WEIGHT, MAX_WEIGHT)
            && in_closed(self.w_y, MIN_WEIGHT, MAX_WEIGHT)
            && matches!(self.zlb_floor, 0 | 1)
    }
}

/// Unconstrained Taylor rule prescription `i_raw = r* + pi + w_pi*(pi - pi*) + w_y*output_gap`.
pub fn taylor_raw_rate(p: &TaylorParams, pi: f64, output_gap: f64) -> f64 {
    p.r_star + pi + p.w_pi * (pi - p.pi_star) + p.w_y * output_gap
}

/// Policy rate prescribed by the Taylor rule with optional Zero Lower Bound (`zlb_floor == 1`).
pub fn taylor_rate(p: &TaylorParams, pi: f64, output_gap: f64) -> f64 {
    let raw = taylor_raw_rate(p, pi, output_gap);
    if p.zlb_floor == 1 {
        raw.max(0.0)
    } else {
        raw
    }
}

/// Policy stance gap `gap = fedfunds - i_taylor` (> 0 tighter than rule, < 0 looser than rule).
pub fn policy_stance_gap(p: &TaylorParams, row: TaylorDataRow) -> f64 {
    row.fedfunds - taylor_rate(p, row.core_pce, row.output_gap)
}

/// Exact contract residual `|i_taylor - expected|` across the active benchmark year.
pub fn taylor_identity_residual(p: &TaylorParams, row: TaylorDataRow) -> f64 {
    let raw = taylor_raw_rate(p, row.core_pce, row.output_gap);
    let expected = if p.zlb_floor == 1 { raw.max(0.0) } else { raw };
    let actual = taylor_rate(p, row.core_pce, row.output_gap);
    let gap = policy_stance_gap(p, row);
    let r_rate = (actual - expected).abs();
    let r_gap = ((row.fedfunds - actual) - gap).abs();
    r_rate.max(r_gap)
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MonetaryRegime {
    Taylor1993Baseline = 0,
    Taylor1999Balanced = 1,
    VolckerDisinflation = 2,
    PostGfcZlbShadow = 3,
    InflationSurge2021 = 4,
}

pub const ALL_REGIMES: [MonetaryRegime; 5] = [
    MonetaryRegime::Taylor1993Baseline,
    MonetaryRegime::Taylor1999Balanced,
    MonetaryRegime::VolckerDisinflation,
    MonetaryRegime::PostGfcZlbShadow,
    MonetaryRegime::InflationSurge2021,
];

const REGIME_SPECS: [(&str, TaylorParams); 5] = [
    (
        "Taylor 1993 Baseline",
        TaylorParams {
            year: 1993,
            r_star: 2.0000,
            pi_star: 2.0000,
            w_pi: 0.5000,
            w_y: 0.5000,
            zlb_floor: 1,
        },
    ),
    (
        "Taylor 1999 Balanced-Approach (w_y=1.0)",
        TaylorParams {
            year: 1999,
            r_star: 2.0000,
            pi_star: 2.0000,
            w_pi: 0.5000,
            w_y: 1.0000,
            zlb_floor: 1,
        },
    ),
    (
        "Volcker Disinflation (1979-1982)",
        TaylorParams {
            year: 1981,
            r_star: 2.0000,
            pi_star: 2.0000,
            w_pi: 0.5000,
            w_y: 0.5000,
            zlb_floor: 1,
        },
    ),
    (
        "Post-GFC ZLB Shadow Rate (2009-2015)",
        TaylorParams {
            year: 2009,
            r_star: 1.0000,
            pi_star: 2.0000,
            w_pi: 0.5000,
            w_y: 1.0000,
            zlb_floor: 0,
        },
    ),
    (
        "2021-2023 Inflation Surge",
        TaylorParams {
            year: 2022,
            r_star: 1.0000,
            pi_star: 2.0000,
            w_pi: 0.5000,
            w_y: 0.5000,
            zlb_floor: 1,
        },
    ),
];

impl MonetaryRegime {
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

    pub fn initial_params(self) -> TaylorParams {
        REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct TaylorRuleSim {
    pub params: TaylorParams,
    pub regime: MonetaryRegime,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

fn check_rate_bounds(p: &TaylorParams) -> Result<(), String> {
    if !(TAYLOR_START_YEAR..=TAYLOR_END_YEAR).contains(&p.year) {
        return Err(format!(
            "year={} out of [{TAYLOR_START_YEAR}, {TAYLOR_END_YEAR}]",
            p.year
        ));
    }
    if !in_closed(p.r_star, MIN_R_STAR, MAX_R_STAR) {
        return Err(format!(
            "r_star={} out of [-2.0, 8.0]",
            fmt_fixed4(p.r_star)
        ));
    }
    if !in_closed(p.pi_star, MIN_PI_STAR, MAX_PI_STAR) {
        return Err(format!(
            "pi_star={} out of [0.0, 10.0]",
            fmt_fixed4(p.pi_star)
        ));
    }
    Ok(())
}

fn check_weight_bounds(p: &TaylorParams) -> Result<(), String> {
    if !in_closed(p.w_pi, MIN_WEIGHT, MAX_WEIGHT) {
        return Err(format!("w_pi={} out of [0.0, 3.0]", fmt_fixed4(p.w_pi)));
    }
    if !in_closed(p.w_y, MIN_WEIGHT, MAX_WEIGHT) {
        return Err(format!("w_y={} out of [0.0, 3.0]", fmt_fixed4(p.w_y)));
    }
    if !matches!(p.zlb_floor, 0 | 1) {
        return Err(format!("zlb_floor={} not in {{0, 1}}", p.zlb_floor));
    }
    Ok(())
}

impl TaylorRuleSim {
    pub fn new(regime: MonetaryRegime) -> Self {
        let params = regime.initial_params();
        Self {
            cursor_year: params.year,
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

    pub fn select_regime(&mut self, regime: MonetaryRegime) {
        self.regime = regime;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.regime = self.regime.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: TaylorParams) {
        self.params = next;
        self.cursor_year = next.year.clamp(TAYLOR_START_YEAR, TAYLOR_END_YEAR);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.35 {
            self.phase_sec -= 0.35;
            self.cursor_year = if self.cursor_year >= TAYLOR_END_YEAR {
                TAYLOR_START_YEAR
            } else {
                self.cursor_year + 1
            };
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_rate_bounds(p)?;
        check_weight_bounds(p)?;
        let row = taylor_row(p.year);
        let rate = taylor_rate(p, row.core_pce, row.output_gap);
        let res = taylor_identity_residual(p, row);
        check_tol(
            rate.is_finite() && res.is_finite() && res <= TOL_IDENTITY,
            "Taylor rule identity residual > 1e-9",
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
                let row = taylor_row(self.cursor_year);
                let i_t = taylor_rate(p, row.core_pce, row.output_gap);
                let gap = policy_stance_gap(p, row);
                let res = taylor_identity_residual(p, row);
                let zlb = if p.zlb_floor == 1 { "ON" } else { "OFF" };
                format!(
                    "OK: i_taylor={}% gap={}% ZLB={zlb} |err|={} <= 1e-9",
                    fmt_fixed2(i_t),
                    fmt_fixed2(gap),
                    fmt_sci1(res)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let row = taylor_row(self.cursor_year);
        let i_t = taylor_rate(&self.params, row.core_pce, row.output_gap);
        let gap = policy_stance_gap(&self.params, row);
        let stance = if gap >= 0.0 { "tighter" } else { "looser" };
        format!(
            "{} FRED FFR={}% PCE={}% | Illustrative Taylor={}% stance={}% ({stance}) | Approximate output gap={}%",
            row.year,
            fmt_fixed2(row.fedfunds),
            fmt_fixed2(row.core_pce),
            fmt_fixed2(i_t),
            fmt_fixed2(gap),
            fmt_fixed2(row.output_gap)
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

/// Project invalid Taylor rule parameters onto the valid monetary policy domain.
pub fn project_and_recover(p: &mut TaylorParams, sim: &mut TaylorRuleSim) {
    let def = TaylorParams::default();
    p.year = p.year.clamp(TAYLOR_START_YEAR, TAYLOR_END_YEAR);
    p.r_star = clamp_or(p.r_star, MIN_R_STAR, MAX_R_STAR, def.r_star);
    p.pi_star = clamp_or(p.pi_star, MIN_PI_STAR, MAX_PI_STAR, def.pi_star);
    p.w_pi = clamp_or(p.w_pi, MIN_WEIGHT, MAX_WEIGHT, def.w_pi);
    p.w_y = clamp_or(p.w_y, MIN_WEIGHT, MAX_WEIGHT, def.w_y);
    p.zlb_floor = i32::from(p.zlb_floor != 0);
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f07_taylor_rule_identity_zlb_regimes_and_repair_work() {
        let mut sim = TaylorRuleSim::new(MonetaryRegime::Taylor1993Baseline);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().starts_with("1993 FRED FFR="));
        assert!(sim.metric_text().contains("Approximate output gap="));

        let spec = sim.params.to_spec();
        let parsed = TaylorParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(TaylorParams::from_spec("bad=1").is_err());

        // Exact Taylor (1993) identity check
        let r2009 = taylor_row(2009);
        let p_shadow = MonetaryRegime::PostGfcZlbShadow.initial_params();
        let raw_2009 = taylor_raw_rate(&p_shadow, r2009.core_pce, r2009.output_gap);
        assert!(raw_2009 < 0.0);
        assert!((taylor_rate(&p_shadow, r2009.core_pce, r2009.output_gap) - raw_2009).abs() < 1e-9);
        let mut p_clamped = p_shadow;
        p_clamped.zlb_floor = 1;
        assert!((taylor_rate(&p_clamped, r2009.core_pce, r2009.output_gap) - 0.0).abs() < 1e-9);

        // Verify all 5 regimes satisfy contract and produce expected stances
        for &reg in &ALL_REGIMES {
            sim.select_regime(reg);
            assert!(sim.invariant_ok(), "regime {:?} failed", reg);
            assert_eq!(MonetaryRegime::from_index(reg.index()), reg);
            assert!(!reg.label().is_empty());
            assert!(sim.invariant_text().starts_with("OK:"));
            assert!(sim.metric_text().is_ascii());
        }
        // 1981 Volcker tightening: FFR > Taylor rule
        let p_volcker = MonetaryRegime::VolckerDisinflation.initial_params();
        assert!(policy_stance_gap(&p_volcker, taylor_row(1981)) > 0.0);
        // 2022 inflation surge: FFR < Taylor rule (looser)
        let p_surge = MonetaryRegime::InflationSurge2021.initial_params();
        assert!(policy_stance_gap(&p_surge, taylor_row(2022)) < 0.0);

        // Falsification paths: year, r_star, pi_star, w_pi, w_y, zlb_floor
        let valid = TaylorParams::default();
        let mut bad = valid;
        bad.year = 1950;
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("year=1950"));

        bad = valid;
        bad.r_star = 12.0;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("r_star"));

        bad = valid;
        bad.pi_star = -1.0;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("pi_star"));

        bad = valid;
        bad.w_pi = 5.0;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("w_pi"));

        bad = valid;
        bad.w_y = -0.5;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("w_y"));

        bad = valid;
        bad.zlb_floor = 2;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("zlb_floor"));

        // NaN and invalid bounds recovery
        let mut nan_p = TaylorParams {
            year: 2050,
            r_star: f64::NAN,
            pi_star: f64::NAN,
            w_pi: f64::NAN,
            w_y: f64::NAN,
            zlb_floor: 7,
        };
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());
        assert_eq!(sim.params.year, TAYLOR_END_YEAR);
        assert_eq!(sim.params.zlb_floor, 1);

        // Cycle through all 5 regimes back to start
        sim.select_regime(MonetaryRegime::Taylor1993Baseline);
        for _ in 0..5 {
            sim.cycle_scenario();
        }
        assert_eq!(sim.regime, MonetaryRegime::Taylor1993Baseline);

        // Step wrap across TAYLOR_END_YEAR
        sim.cursor_year = TAYLOR_END_YEAR;
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, TAYLOR_START_YEAR);
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, TAYLOR_START_YEAR + 1);
        sim.reset();
        assert!(sim.invariant_text().is_ascii());
    }
}

#[cfg(test)]
mod ipw708_taylor_params_bounds_tests {
    use super::*;

    #[test]
    fn ipw708_taylor_params_bounds_valid_pins_each_limit() {
        let base = TaylorParams::default();
        assert!(base.bounds_valid());
        let r_star = |val: f64| {
            TaylorParams {
                r_star: val,
                ..base
            }
            .bounds_valid()
        };
        let pi_star = |val: f64| {
            TaylorParams {
                pi_star: val,
                ..base
            }
            .bounds_valid()
        };
        let w_pi = |val: f64| TaylorParams { w_pi: val, ..base }.bounds_valid();
        let w_y = |val: f64| TaylorParams { w_y: val, ..base }.bounds_valid();
        let zlb = |val: i32| {
            TaylorParams {
                zlb_floor: val,
                ..base
            }
            .bounds_valid()
        };
        assert!(r_star(7.8) && !r_star(8.2));
        assert!(r_star(-1.95) && !r_star(-2.05));
        assert!(pi_star(9.75) && !pi_star(10.25));
        assert!(w_pi(2.9) && !w_pi(3.1));
        assert!(w_y(2.9) && !w_y(3.1));
        assert!(zlb(1) && !zlb(2));
    }
}

#[cfg(test)]
mod ipw723_project_and_recover_r_star_tests {
    use super::*;

    fn projected_r_star(r_star: f64) -> f64 {
        let mut p = TaylorParams {
            r_star,
            ..TaylorParams::default()
        };
        let mut sim = TaylorRuleSim::new(MonetaryRegime::Taylor1993Baseline);
        project_and_recover(&mut p, &mut sim);
        p.r_star
    }

    #[test]
    fn ipw723_project_and_recover_pins_r_star_clamp_on_both_sides() {
        assert!((projected_r_star(8.32) - 8.0).abs() < 1e-9);
        assert!((projected_r_star(7.68) - 7.68).abs() < 1e-9);
        assert!((projected_r_star(-2.08) + 2.0).abs() < 1e-9);
        assert!((projected_r_star(-1.92) + 1.92).abs() < 1e-9);
    }
}

#[cfg(test)]
mod ipw916_project_pi_and_weight_clamp_tests {
    use super::*;

    fn projected(set: impl FnOnce(&mut TaylorParams)) -> TaylorParams {
        let mut p = TaylorParams::default();
        set(&mut p);
        let mut sim = TaylorRuleSim::new(MonetaryRegime::Taylor1993Baseline);
        project_and_recover(&mut p, &mut sim);
        p
    }

    #[test]
    fn ipw916_pi_star_ceiling_clamps_10_5_and_keeps_10_0_and_9_6() {
        assert!((projected(|p| p.pi_star = 10.5).pi_star - 10.0).abs() < 1e-9);
        assert!((projected(|p| p.pi_star = 10.0).pi_star - 10.0).abs() < 1e-9);
        assert!((projected(|p| p.pi_star = 9.6).pi_star - 9.6).abs() < 1e-9);
    }

    #[test]
    fn ipw916_pi_star_floor_clamps_minus_0_5_and_keeps_0_0_and_0_05() {
        assert!((projected(|p| p.pi_star = -0.5).pi_star - 0.0).abs() < 1e-9);
        assert!((projected(|p| p.pi_star = 0.0).pi_star - 0.0).abs() < 1e-9);
        assert!((projected(|p| p.pi_star = 0.05).pi_star - 0.05).abs() < 1e-9);
    }

    #[test]
    fn ipw916_weight_ceiling_clamps_3_2_and_keeps_3_0_and_2_9() {
        assert!((projected(|p| p.w_pi = 3.2).w_pi - 3.0).abs() < 1e-9);
        assert!((projected(|p| p.w_pi = 3.0).w_pi - 3.0).abs() < 1e-9);
        assert!((projected(|p| p.w_pi = 2.9).w_pi - 2.9).abs() < 1e-9);
        assert!((projected(|p| p.w_y = 3.2).w_y - 3.0).abs() < 1e-9);
        assert!((projected(|p| p.w_y = 3.0).w_y - 3.0).abs() < 1e-9);
        assert!((projected(|p| p.w_y = 2.9).w_y - 2.9).abs() < 1e-9);
    }

    #[test]
    fn ipw916_weight_floor_clamps_minus_0_5_and_keeps_0_0_and_0_05() {
        assert!((projected(|p| p.w_pi = -0.5).w_pi - 0.0).abs() < 1e-9);
        assert!((projected(|p| p.w_pi = 0.0).w_pi - 0.0).abs() < 1e-9);
        assert!((projected(|p| p.w_pi = 0.05).w_pi - 0.05).abs() < 1e-9);
        assert!((projected(|p| p.w_y = -0.5).w_y - 0.0).abs() < 1e-9);
        assert!((projected(|p| p.w_y = 0.0).w_y - 0.0).abs() < 1e-9);
        assert!((projected(|p| p.w_y = 0.05).w_y - 0.05).abs() < 1e-9);
    }
}
