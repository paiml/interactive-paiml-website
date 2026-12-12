//! F05: US Treasury Yield Curve & 10Y-2Y Recession Spreads (`yield-curve-treasury-spreads`).
//! Pure-Rust `f64` Nelson-Siegel yield curve `y(tau)` and exact instantaneous forward curve `f(tau)`
//! backed by FRED `DGS10`, `DGS2`, `DTB3` (1977-2025, `US-Gov-PD`).

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed3, fmt_fixed4, fmt_sci1, in_closed, in_open_closed,
    parse_kv_pairs, quantize_4, reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{treasury_row, TREASURY_END_YEAR, TREASURY_START_YEAR};

pub const TOL_CONTINUITY: f64 = 1e-6;
pub const MIN_BETA0: f64 = -2.0;
pub const MAX_BETA0: f64 = 20.0;
pub const MIN_BETA12: f64 = -15.0;
pub const MAX_BETA12: f64 = 15.0;
pub const MIN_LAMBDA: f64 = 0.05;
pub const REPAIR_MIN_LAMBDA: f64 = 0.10;
pub const MAX_LAMBDA: f64 = 10.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct YieldCurveParams {
    pub year: i32,
    pub beta0: f64,
    pub beta1: f64,
    pub beta2: f64,
    pub lambda: f64,
}

impl Default for YieldCurveParams {
    fn default() -> Self {
        Self {
            year: 2023,
            beta0: 3.8500,
            beta1: 1.3500,
            beta2: -1.1000,
            lambda: 1.6000,
        }
    }
}

impl YieldCurveParams {
    pub fn to_spec(&self) -> String {
        format!(
            "year={}\nbeta0={}\nbeta1={}\nbeta2={}\nlambda={}",
            self.year,
            fmt_fixed4(self.beta0),
            fmt_fixed4(self.beta1),
            fmt_fixed4(self.beta2),
            fmt_fixed4(self.lambda),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(&pairs, &["year", "beta0", "beta1", "beta2", "lambda"])?;
        Ok(Self {
            year: req_i32(&pairs, "year")?,
            beta0: req_f64(&pairs, "beta0")?,
            beta1: req_f64(&pairs, "beta1")?,
            beta2: req_f64(&pairs, "beta2")?,
            lambda: req_f64(&pairs, "lambda")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (TREASURY_START_YEAR..=TREASURY_END_YEAR).contains(&self.year)
            && in_closed(self.beta0, MIN_BETA0, MAX_BETA0)
            && in_closed(self.beta1, MIN_BETA12, MAX_BETA12)
            && in_closed(self.beta2, MIN_BETA12, MAX_BETA12)
            && in_open_closed(self.lambda, MIN_LAMBDA, MAX_LAMBDA)
    }
}

/// Exact smooth slope loading `L1(x) = (1 - exp(-x)) / x` with `L1(0+) = 1.0`.
pub fn ns_loading1(x: f64) -> f64 {
    if x <= 1e-8 {
        1.0 - 0.5 * x + (x * x) / 6.0 - (x * x * x) / 24.0
    } else {
        (1.0 - (-x).exp()) / x
    }
}

/// Exact Nelson-Siegel spot yield `y(tau)` in percent (`lim_{tau->0+} y(tau) = beta0 + beta1`).
pub fn nelson_siegel_yield(p: &YieldCurveParams, tau: f64) -> f64 {
    let x = (tau.max(0.0)) / p.lambda;
    let l1 = ns_loading1(x);
    let l2 = l1 - (-x).exp();
    p.beta0 + p.beta1 * l1 + p.beta2 * l2
}

/// Exact Nelson-Siegel instantaneous forward rate `f(tau) = b0 + b1*e^(-x) + b2*x*e^(-x)`.
pub fn nelson_siegel_forward(p: &YieldCurveParams, tau: f64) -> f64 {
    let x = (tau.max(0.0)) / p.lambda;
    let ex = (-x).exp();
    p.beta0 + p.beta1 * ex + p.beta2 * x * ex
}

/// Exact 10Y-2Y Nelson-Siegel spread `y(10.0) - y(2.0)` in percentage points.
pub fn spread_10y_2y(p: &YieldCurveParams) -> f64 {
    nelson_siegel_yield(p, 10.0) - nelson_siegel_yield(p, 2.0)
}

/// Continuity and no-arbitrage forward-yield identity residual `max(|y(0+)-(b0+b1)|, |f(tau)-d(tau*y)/dtau|)`.
pub fn ns_continuity_residual(p: &YieldCurveParams) -> f64 {
    let short_limit = p.beta0 + p.beta1;
    let r_y0 = (nelson_siegel_yield(p, 1e-9) - short_limit).abs();
    let r_f0 = (nelson_siegel_forward(p, 1e-9) - short_limit).abs();
    let tau = 5.0_f64;
    let h = 1e-5_f64;
    let ty_plus = (tau + h) * nelson_siegel_yield(p, tau + h);
    let ty_minus = (tau - h) * nelson_siegel_yield(p, tau - h);
    let num_fwd = (ty_plus - ty_minus) / (2.0 * h);
    let r_arb = (nelson_siegel_forward(p, tau) - num_fwd).abs();
    r_y0.max(r_f0).max(r_arb)
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum YieldCurveRegime {
    Inversion2023 = 0,
    Uninversion2025 = 1,
    Volcker1981 = 2,
    DotCom2000 = 3,
    PreGfc2006 = 4,
    PostGfc2010 = 5,
    CovidZlb2020 = 6,
}

pub const ALL_REGIMES: [YieldCurveRegime; 7] = [
    YieldCurveRegime::Inversion2023,
    YieldCurveRegime::Uninversion2025,
    YieldCurveRegime::Volcker1981,
    YieldCurveRegime::DotCom2000,
    YieldCurveRegime::PreGfc2006,
    YieldCurveRegime::PostGfc2010,
    YieldCurveRegime::CovidZlb2020,
];

const REGIME_SPECS: [(&str, YieldCurveParams); 7] = [
    (
        "Regime: 2023 Deepest Inversion Since 1981",
        YieldCurveParams {
            year: 2023,
            beta0: 3.8500,
            beta1: 1.3500,
            beta2: -1.1000,
            lambda: 1.6000,
        },
    ),
    (
        "Regime: 2025 Curve Un-inversion",
        YieldCurveParams {
            year: 2025,
            beta0: 4.7500,
            beta1: -0.5000,
            beta2: -1.2500,
            lambda: 1.8000,
        },
    ),
    (
        "Regime: 1981 Volcker Inversion",
        YieldCurveParams {
            year: 1981,
            beta0: 13.5000,
            beta1: 0.6000,
            beta2: 3.1000,
            lambda: 1.5000,
        },
    ),
    (
        "Regime: 2000 Dot-Com Inversion",
        YieldCurveParams {
            year: 2000,
            beta0: 5.7500,
            beta1: 0.1000,
            beta2: 1.4000,
            lambda: 1.5000,
        },
    ),
    (
        "Regime: 2006 Pre-GFC Flat/Inverted",
        YieldCurveParams {
            year: 2006,
            beta0: 4.8000,
            beta1: -0.0500,
            beta2: 0.1500,
            lambda: 1.5000,
        },
    ),
    (
        "Regime: 2010 Post-GFC Steep",
        YieldCurveParams {
            year: 2010,
            beta0: 4.8500,
            beta1: -4.7500,
            beta2: -3.6000,
            lambda: 1.9000,
        },
    ),
    (
        "Regime: 2020 ZLB COVID",
        YieldCurveParams {
            year: 2020,
            beta0: 1.4500,
            beta1: -1.1500,
            beta2: -0.6500,
            lambda: 2.2000,
        },
    ),
];

impl YieldCurveRegime {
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

    pub fn initial_params(self) -> YieldCurveParams {
        REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct YieldCurveSim {
    pub params: YieldCurveParams,
    pub regime: YieldCurveRegime,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

impl YieldCurveSim {
    pub fn new(regime: YieldCurveRegime) -> Self {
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

    pub fn select_regime(&mut self, regime: YieldCurveRegime) {
        self.regime = regime;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.regime = self.regime.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: YieldCurveParams) {
        self.params = next;
        self.cursor_year = next.year.clamp(TREASURY_START_YEAR, TREASURY_END_YEAR);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.35 {
            self.phase_sec -= 0.35;
            self.cursor_year = if self.cursor_year >= TREASURY_END_YEAR {
                TREASURY_START_YEAR
            } else {
                self.cursor_year + 1
            };
        }
    }

    fn check_param_bounds(p: &YieldCurveParams) -> Result<(), String> {
        if !(TREASURY_START_YEAR..=TREASURY_END_YEAR).contains(&p.year) {
            return Err(format!(
                "year={} out of [{TREASURY_START_YEAR}, {TREASURY_END_YEAR}]",
                p.year
            ));
        }
        if !in_closed(p.beta0, MIN_BETA0, MAX_BETA0) {
            return Err(format!("beta0={} out of [-2.0, 20.0]", fmt_fixed4(p.beta0)));
        }
        if !in_closed(p.beta1, MIN_BETA12, MAX_BETA12)
            || !in_closed(p.beta2, MIN_BETA12, MAX_BETA12)
        {
            return Err("beta1/beta2 out of [-15.0, 15.0]".into());
        }
        if !in_open_closed(p.lambda, MIN_LAMBDA, MAX_LAMBDA) {
            return Err(format!(
                "lambda={} out of (0.05, 10.0] (Nelson-Siegel decay pole)",
                fmt_fixed4(p.lambda)
            ));
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        Self::check_param_bounds(p)?;
        let sp = spread_10y_2y(p);
        let res = ns_continuity_residual(p);
        check_tol(
            sp.is_finite() && res.is_finite() && res <= TOL_CONTINUITY,
            "Nelson-Siegel forward continuity residual > 1e-6",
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
                let sp = spread_10y_2y(p);
                let res = ns_continuity_residual(p);
                let y0 = p.beta0 + p.beta1;
                format!(
                    "OK: y(0+)={}% 10Y-2Y={}% |res|={} <= 1e-6",
                    fmt_fixed2(y0),
                    fmt_fixed2(sp),
                    fmt_sci1(res)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let p = &self.params;
        let row = treasury_row(self.cursor_year);
        let y2 = nelson_siegel_yield(p, 2.0);
        let y10 = nelson_siegel_yield(p, 10.0);
        let sp = y10 - y2;
        format!(
            "NS 2Y={}% 10Y={}% Spread={}% | FRED {} 10Y-2Y={}%",
            fmt_fixed2(y2),
            fmt_fixed2(y10),
            fmt_fixed3(sp),
            row.year,
            fmt_fixed2(row.spread_10y_2y())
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

/// Project invalid Nelson-Siegel parameters onto the valid no-arbitrage domain.
pub fn project_and_recover(p: &mut YieldCurveParams, sim: &mut YieldCurveSim) {
    let def = YieldCurveParams::default();
    p.year = p.year.clamp(TREASURY_START_YEAR, TREASURY_END_YEAR);
    p.beta0 = clamp_or(p.beta0, MIN_BETA0, MAX_BETA0, def.beta0);
    p.beta1 = clamp_or(p.beta1, MIN_BETA12, MAX_BETA12, def.beta1);
    p.beta2 = clamp_or(p.beta2, MIN_BETA12, MAX_BETA12, def.beta2);
    p.lambda = clamp_or(p.lambda, REPAIR_MIN_LAMBDA, MAX_LAMBDA, def.lambda);
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f05_nelson_siegel_continuity_regimes_and_repair_work() {
        let mut sim = YieldCurveSim::new(YieldCurveRegime::Inversion2023);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("FRED"));
        assert!(spread_10y_2y(&sim.params) < 0.0);

        let spec = sim.params.to_spec();
        let parsed = YieldCurveParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(YieldCurveParams::from_spec("bad=1").is_err());

        // Exact limit lim_{tau->0+} y(tau) = beta0 + beta1
        let y0 = nelson_siegel_yield(&sim.params, 0.0);
        let f0 = nelson_siegel_forward(&sim.params, 0.0);
        assert!((y0 - (sim.params.beta0 + sim.params.beta1)).abs() < 1e-12);
        assert!((f0 - (sim.params.beta0 + sim.params.beta1)).abs() < 1e-12);
        assert!(ns_continuity_residual(&sim.params) <= TOL_CONTINUITY);

        // Verify all 7 regimes satisfy contract & expected sign of 10Y-2Y spread
        for &reg in &ALL_REGIMES {
            sim.select_regime(reg);
            assert!(sim.invariant_ok(), "regime {:?} failed", reg);
            assert_eq!(YieldCurveRegime::from_index(reg.index()), reg);
            assert!(!reg.label().is_empty());
        }
        assert!(spread_10y_2y(&YieldCurveRegime::Volcker1981.initial_params()) < 0.0);
        assert!(spread_10y_2y(&YieldCurveRegime::DotCom2000.initial_params()) < 0.0);
        assert!(spread_10y_2y(&YieldCurveRegime::PostGfc2010.initial_params()) > 2.0);
        assert!(spread_10y_2y(&YieldCurveRegime::Uninversion2025.initial_params()) > 0.0);

        // Falsify lambda <= 0 (decay pole) -> Repair projects lambda >= 0.10
        let mut bad_lam = sim.params;
        bad_lam.lambda = 0.0;
        sim.apply_params(bad_lam);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("decay pole"));
        let mut p = sim.params;
        project_and_recover(&mut p, &mut sim);
        assert!(sim.invariant_ok());
        assert!(sim.params.lambda >= REPAIR_MIN_LAMBDA);

        // Other falsification reasons: year, beta0, beta1/beta2
        let valid = sim.params;
        let mut bad_yr = valid;
        bad_yr.year = 1970;
        sim.apply_params(bad_yr);
        assert!(sim.invariant_text().contains("year=1970"));

        let mut bad_b0 = valid;
        bad_b0.beta0 = 25.0;
        sim.apply_params(bad_b0);
        assert!(sim.invariant_text().contains("beta0"));

        let mut bad_b1 = valid;
        bad_b1.beta1 = -20.0;
        sim.apply_params(bad_b1);
        assert!(sim.invariant_text().contains("beta1/beta2"));

        // NaN recovery
        let mut nan_p = valid;
        nan_p.beta0 = f64::NAN;
        nan_p.beta1 = f64::NAN;
        nan_p.beta2 = f64::NAN;
        nan_p.lambda = f64::NAN;
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());

        // Cycle through all 7 regimes back to start
        sim.select_regime(YieldCurveRegime::Inversion2023);
        for _ in 0..7 {
            sim.cycle_scenario();
        }
        assert_eq!(sim.regime, YieldCurveRegime::Inversion2023);

        // Step wrap across TREASURY_END_YEAR
        sim.cursor_year = TREASURY_END_YEAR;
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, TREASURY_START_YEAR);
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, TREASURY_START_YEAR + 1);
        sim.reset();
        assert!(sim.invariant_text().is_ascii());
        assert!(sim.metric_text().is_ascii());
    }
}

#[cfg(test)]
mod nelson_siegel_forward_explicit_cases {
    use super::*;

    #[test]
    fn forward_matches_hand_derived_values_at_explicit_taus() {
        let params = YieldCurveParams {
            year: 2020,
            beta0: 4.0,
            beta1: -2.0,
            beta2: 1.5,
            lambda: 2.0,
        };
        // tau 4.0: x = 4.0 / 2.0 = 2.0, e^-2 = 0.135_335_283;
        // f = 4 + e^-2 * (-2 + 1.5 * 2) = 4 + e^-2 * 1 = 4.135_335_283
        let at_four = nelson_siegel_forward(&params, 4.0);
        assert!((at_four - 4.135_335_283).abs() < 1e-9);
        // tau -3.0 clamps to 0: x = 0, e^0 = 1, f = 4 - 2 = 2.0
        let at_minus_three = nelson_siegel_forward(&params, -3.0);
        assert!((at_minus_three - 2.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod bounds_valid_upper_lower_edges {
    use super::*;

    #[test]
    fn beta0_bounds_are_inclusive_at_minus_2_and_20() {
        let base = YieldCurveParams::default();
        let with_b0 = |v: f64| YieldCurveParams { beta0: v, ..base };
        assert!(base.bounds_valid());
        assert!(with_b0(20.0).bounds_valid());
        assert!(!with_b0(20.01).bounds_valid());
        assert!(with_b0(19.99).bounds_valid());
        assert!(with_b0(-2.0).bounds_valid());
        assert!(!with_b0(-2.01).bounds_valid());
        assert!(with_b0(-1.99).bounds_valid());
    }

    #[test]
    fn beta1_and_beta2_bounds_are_inclusive_at_plus_minus_15() {
        let base = YieldCurveParams::default();
        let with_b1 = |v: f64| YieldCurveParams { beta1: v, ..base };
        let with_b2 = |v: f64| YieldCurveParams { beta2: v, ..base };
        assert!(with_b1(15.0).bounds_valid());
        assert!(!with_b1(15.01).bounds_valid());
        assert!(with_b1(14.99).bounds_valid());
        assert!(with_b1(-15.0).bounds_valid());
        assert!(!with_b1(-15.01).bounds_valid());
        assert!(with_b1(-14.99).bounds_valid());
        assert!(with_b2(15.0).bounds_valid());
        assert!(!with_b2(15.01).bounds_valid());
        assert!(with_b2(14.99).bounds_valid());
        assert!(with_b2(-15.0).bounds_valid());
        assert!(!with_b2(-15.01).bounds_valid());
        assert!(with_b2(-14.99).bounds_valid());
    }

    #[test]
    fn lambda_is_open_at_0_05_and_closed_at_10() {
        let base = YieldCurveParams::default();
        let with_lam = |v: f64| YieldCurveParams { lambda: v, ..base };
        assert!(!with_lam(0.05).bounds_valid());
        assert!(with_lam(0.0501).bounds_valid());
        assert!(with_lam(9.99).bounds_valid());
        assert!(with_lam(10.0).bounds_valid());
        assert!(!with_lam(10.01).bounds_valid());
    }
}

#[cfg(test)]
mod repair_lambda_floor_0_10 {
    use super::*;

    #[test]
    fn lambda_0_0_and_0_05_repair_to_0_10_and_lambda_0_2_is_kept() {
        let mut sim = YieldCurveSim::new(YieldCurveRegime::Inversion2023);
        let base = YieldCurveParams::default();
        // Hand-derived: clamp_or(v, 0.10, 10.0) then quantize_4.
        // 0.0 and 0.05 clamp up to 0.10; 0.2 stays 0.2 (all exact in quantize_4).
        for (input, want) in [(0.0, 0.1), (0.05, 0.1), (0.2, 0.2)] {
            let mut p = YieldCurveParams {
                lambda: input,
                ..base
            };
            project_and_recover(&mut p, &mut sim);
            assert_eq!(p.lambda, want);
        }
    }
}
