//! F12: Sovereign Debt-to-GDP Dynamics (r - g) & Primary Balance (`federal-debt-to-gdp-dynamics`).
//! Pure-Rust `f64` exact debt-to-GDP recurrence `b_t = ((1 + r)/(1 + g)) * b_{t-1} - pb`
//! with step identity `Delta(b_t) = ((r - g)/(1 + g)) * b_{t-1} - pb` and stabilization
//! fixed-point threshold `pb* = ((r - g)/(1 + g)) * b0`, beside the FRED `GFDEGDQ188S` debt
//! ratio (1966-2024). The primary balance column is approximate, not the published series.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, fmt_sci1, in_closed, parse_kv_pairs, quantize_4,
    reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{debt_row, DEBT_END_YEAR, DEBT_START_YEAR};

pub const TOL_DEBT_IDENTITY: f64 = 1e-9;
pub const MIN_R_PCT: f64 = 0.0;
pub const MAX_R_PCT: f64 = 12.0;
pub const MIN_G_PCT: f64 = -2.0;
pub const MAX_G_PCT: f64 = 10.0;
pub const MIN_PB_PCT: f64 = -10.0;
pub const MAX_PB_PCT: f64 = 6.0;
pub const MIN_HORIZON_YR: i32 = 5;
pub const MAX_HORIZON_YR: i32 = 30;
pub const MIN_B0_PCT: f64 = 10.0;
pub const MAX_B0_PCT: f64 = 250.0;
pub const MIN_ONE_PLUS_G: f64 = 0.1;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebtParams {
    pub r_pct: f64,
    pub g_pct: f64,
    pub pb_pct: f64,
    pub horizon_yr: i32,
    pub b0_pct: f64,
}

impl Default for DebtParams {
    fn default() -> Self {
        Self {
            r_pct: 3.4000,
            g_pct: 4.1000,
            pb_pct: -3.1000,
            horizon_yr: 10,
            b0_pct: 122.0000,
        }
    }
}

impl DebtParams {
    pub fn to_spec(&self) -> String {
        format!(
            "r_pct={}\ng_pct={}\npb_pct={}\nhorizon_yr={}\nb0_pct={}",
            fmt_fixed4(self.r_pct),
            fmt_fixed4(self.g_pct),
            fmt_fixed4(self.pb_pct),
            self.horizon_yr,
            fmt_fixed4(self.b0_pct),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &["r_pct", "g_pct", "pb_pct", "horizon_yr", "b0_pct"],
        )?;
        Ok(Self {
            r_pct: req_f64(&pairs, "r_pct")?,
            g_pct: req_f64(&pairs, "g_pct")?,
            pb_pct: req_f64(&pairs, "pb_pct")?,
            horizon_yr: req_i32(&pairs, "horizon_yr")?,
            b0_pct: req_f64(&pairs, "b0_pct")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        let g = self.g_pct / 100.0;
        in_closed(self.r_pct, MIN_R_PCT, MAX_R_PCT)
            && g.is_finite()
            && (1.0 + g) > MIN_ONE_PLUS_G
            && in_closed(self.g_pct, MIN_G_PCT, MAX_G_PCT)
            && in_closed(self.pb_pct, MIN_PB_PCT, MAX_PB_PCT)
            && (MIN_HORIZON_YR..=MAX_HORIZON_YR).contains(&self.horizon_yr)
            && in_closed(self.b0_pct, MIN_B0_PCT, MAX_B0_PCT)
    }
}

/// Exact single-step debt-to-GDP recurrence `b_t = ((1 + r)/(1 + g)) * b_{t-1} - pb`.
pub fn step_debt_ratio(b_prev: f64, r_pct: f64, g_pct: f64, pb_pct: f64) -> f64 {
    let r = r_pct / 100.0;
    let g = g_pct / 100.0;
    ((1.0 + r) / (1.0 + g)) * b_prev - pb_pct
}

/// Snowball term `((r - g) / (1 + g)) * b_prev` in `%` of GDP.
pub fn snowball_term(b_prev: f64, r_pct: f64, g_pct: f64) -> f64 {
    let r = r_pct / 100.0;
    let g = g_pct / 100.0;
    ((r - g) / (1.0 + g)) * b_prev
}

/// Exact change identity `Delta(b_t) = ((r - g)/(1 + g)) * b_{t-1} - pb`.
pub fn delta_debt_identity(b_prev: f64, r_pct: f64, g_pct: f64, pb_pct: f64) -> f64 {
    snowball_term(b_prev, r_pct, g_pct) - pb_pct
}

/// Debt-stabilizing primary balance threshold `pb* = ((r - g)/(1 + g)) * b0_pct`.
pub fn stabilizing_primary_balance(b0_pct: f64, r_pct: f64, g_pct: f64) -> f64 {
    snowball_term(b0_pct, r_pct, g_pct)
}

/// Forward debt-to-GDP trajectory `[b_0, b_1, ..., b_H]` over `horizon_yr` steps.
pub fn project_debt_path(p: &DebtParams) -> Vec<f64> {
    let h = p.horizon_yr.clamp(MIN_HORIZON_YR, MAX_HORIZON_YR) as usize;
    let mut path = Vec::with_capacity(h + 1);
    let mut b = p.b0_pct;
    path.push(b);
    for _ in 0..h {
        b = step_debt_ratio(b, p.r_pct, p.g_pct, p.pb_pct);
        path.push(b);
    }
    path
}

/// Diagnostics summarizing exact recurrence and stabilization identities.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DebtDiagnostics {
    pub terminal_b_pct: f64,
    pub pb_star_pct: f64,
    pub max_step_err: f64,
    pub stab_fixed_point_err: f64,
}

impl DebtDiagnostics {
    pub fn max_err(&self) -> f64 {
        self.max_step_err.max(self.stab_fixed_point_err)
    }
}

/// Evaluate trajectory and both exact `f64` contract invariants (`<= 1e-9`).
pub fn evaluate_debt_diagnostics(p: &DebtParams) -> DebtDiagnostics {
    let path = project_debt_path(p);
    let mut max_step_err = 0.0_f64;
    for w in path.windows(2) {
        let actual_delta = w[1] - w[0];
        let formula_delta = delta_debt_identity(w[0], p.r_pct, p.g_pct, p.pb_pct);
        let err = (actual_delta - formula_delta).abs();
        max_step_err = max_step_err.max(err);
    }
    let pb_star = stabilizing_primary_balance(p.b0_pct, p.r_pct, p.g_pct);
    let b1_stab = step_debt_ratio(p.b0_pct, p.r_pct, p.g_pct, pb_star);
    let stab_fixed_point_err = (b1_stab - p.b0_pct).abs();
    DebtDiagnostics {
        terminal_b_pct: path.last().copied().unwrap_or(p.b0_pct),
        pb_star_pct: pb_star,
        max_step_err,
        stab_fixed_point_err,
    }
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DebtRegime {
    CboBaseline2024 = 0,
    Surplus1998 = 1,
    VolckerShock1982 = 2,
    LowRateEra2010s = 3,
    StabilizingBalance = 4,
}

pub const ALL_DEBT_REGIMES: [DebtRegime; 5] = [
    DebtRegime::CboBaseline2024,
    DebtRegime::Surplus1998,
    DebtRegime::VolckerShock1982,
    DebtRegime::LowRateEra2010s,
    DebtRegime::StabilizingBalance,
];

const DEBT_REGIME_SPECS: [(&str, DebtParams); 5] = [
    (
        "2024 Example (r=3.4%, g=4.1%, pb=-3.1%)",
        DebtParams {
            r_pct: 3.4000,
            g_pct: 4.1000,
            pb_pct: -3.1000,
            horizon_yr: 10,
            b0_pct: 122.0000,
        },
    ),
    (
        "1998-2000 Surplus Example (pb=+2.2%)",
        DebtParams {
            r_pct: 6.0000,
            g_pct: 6.0000,
            pb_pct: 2.2000,
            horizon_yr: 10,
            b0_pct: 61.5000,
        },
    ),
    (
        "1982 Volcker r > g Shock (r=10.5%, g=4.3%)",
        DebtParams {
            r_pct: 10.5000,
            g_pct: 4.3000,
            pb_pct: -1.5000,
            horizon_yr: 10,
            b0_pct: 34.0000,
        },
    ),
    (
        "2010s Low-Rate r < g Era (r=2.3%, g=4.0%)",
        DebtParams {
            r_pct: 2.3000,
            g_pct: 4.0000,
            pb_pct: -2.5000,
            horizon_yr: 15,
            b0_pct: 102.0000,
        },
    ),
    (
        "Debt-Stabilizing Primary Balance (pb = pb*)",
        DebtParams {
            r_pct: 5.0400,
            g_pct: 4.0000,
            pb_pct: 1.2200,
            horizon_yr: 15,
            b0_pct: 122.0000,
        },
    ),
];

impl DebtRegime {
    pub fn from_index(idx: usize) -> Self {
        ALL_DEBT_REGIMES[idx % ALL_DEBT_REGIMES.len()]
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        DEBT_REGIME_SPECS[self as usize].0
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn initial_params(self) -> DebtParams {
        DEBT_REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct FederalDebtSim {
    pub params: DebtParams,
    pub regime: DebtRegime,
    pub cursor_step: usize,
    pub phase_sec: f64,
    pub steps: u64,
}

fn check_rate_bounds(p: &DebtParams) -> Result<(), String> {
    if !in_closed(p.r_pct, MIN_R_PCT, MAX_R_PCT) {
        return Err(format!("r_pct={} out of [0.0, 12.0]", fmt_fixed4(p.r_pct)));
    }
    let g = p.g_pct / 100.0;
    if !g.is_finite() || (1.0 + g) <= MIN_ONE_PLUS_G {
        return Err(format!(
            "1 + g={} <= 0.1 (g_pct={})",
            fmt_fixed4(1.0 + g),
            fmt_fixed4(p.g_pct)
        ));
    }
    if !in_closed(p.g_pct, MIN_G_PCT, MAX_G_PCT) {
        return Err(format!("g_pct={} out of [-2.0, 10.0]", fmt_fixed4(p.g_pct)));
    }
    Ok(())
}

fn check_fiscal_bounds(p: &DebtParams) -> Result<(), String> {
    if !in_closed(p.pb_pct, MIN_PB_PCT, MAX_PB_PCT) {
        return Err(format!(
            "pb_pct={} out of [-10.0, 6.0]",
            fmt_fixed4(p.pb_pct)
        ));
    }
    if !(MIN_HORIZON_YR..=MAX_HORIZON_YR).contains(&p.horizon_yr) {
        return Err(format!(
            "horizon_yr={} out of [{MIN_HORIZON_YR}, {MAX_HORIZON_YR}]",
            p.horizon_yr
        ));
    }
    if !in_closed(p.b0_pct, MIN_B0_PCT, MAX_B0_PCT) {
        return Err(format!(
            "b0_pct={} out of [10.0, 250.0]",
            fmt_fixed4(p.b0_pct)
        ));
    }
    Ok(())
}

impl FederalDebtSim {
    pub fn new(regime: DebtRegime) -> Self {
        let params = regime.initial_params();
        Self {
            params,
            regime,
            cursor_step: 0,
            phase_sec: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        let reg = self.regime;
        *self = Self::new(reg);
    }

    pub fn select_regime(&mut self, regime: DebtRegime) {
        self.regime = regime;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.regime = self.regime.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: DebtParams) {
        self.params = next;
        let max_step = next.horizon_yr.clamp(MIN_HORIZON_YR, MAX_HORIZON_YR) as usize;
        self.cursor_step = self.cursor_step.min(max_step);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.35 {
            self.phase_sec -= 0.35;
            let max_step = self.params.horizon_yr.clamp(MIN_HORIZON_YR, MAX_HORIZON_YR) as usize;
            self.cursor_step = if self.cursor_step >= max_step {
                0
            } else {
                self.cursor_step + 1
            };
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_rate_bounds(p)?;
        check_fiscal_bounds(p)?;
        let diag = evaluate_debt_diagnostics(p);
        let max_err = diag.max_err();
        check_tol(
            max_err.is_finite() && max_err <= TOL_DEBT_IDENTITY,
            "debt recurrence or pb* fixed-point identity > 1e-9",
        )
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Err(reason) => format!("FALSIFIED: {reason}"),
            Ok(()) => {
                let diag = evaluate_debt_diagnostics(&self.params);
                format!(
                    "OK: pb*={}% b_T={}% |err|={} <= 1e-9 (H={}yr)",
                    fmt_fixed2(diag.pb_star_pct),
                    fmt_fixed2(diag.terminal_b_pct),
                    fmt_sci1(diag.max_err()),
                    self.params.horizon_yr
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let p = if self.params.bounds_valid() {
            self.params
        } else {
            DebtParams::default()
        };
        let path = project_debt_path(&p);
        let idx = self.cursor_step.min(path.len().saturating_sub(1));
        let proj_yr = DEBT_END_YEAR + idx as i32;
        let b_cur = path[idx];
        let pb_star = stabilizing_primary_balance(p.b0_pct, p.r_pct, p.g_pct);
        let hist2024 = debt_row(DEBT_END_YEAR);
        let hist1966 = debt_row(DEBT_START_YEAR);
        format!(
            "FRED {}-{} ({}%->{}%) | Proj {} b={}% r-g={}% pb*={}%",
            hist1966.year,
            hist2024.year,
            fmt_fixed2(hist1966.debt_gdp_pct),
            fmt_fixed2(hist2024.debt_gdp_pct),
            proj_yr,
            fmt_fixed2(b_cur),
            fmt_fixed2(p.r_pct - p.g_pct),
            fmt_fixed2(pb_star),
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

/// Project invalid debt-dynamics parameters back onto the valid macroeconomic domain.
pub fn project_and_recover(p: &mut DebtParams, sim: &mut FederalDebtSim) {
    let d = DebtParams::default();
    p.r_pct = clamp_or(p.r_pct, MIN_R_PCT, MAX_R_PCT, d.r_pct);
    p.g_pct = clamp_or(p.g_pct, MIN_G_PCT, MAX_G_PCT, d.g_pct);
    p.pb_pct = clamp_or(p.pb_pct, MIN_PB_PCT, MAX_PB_PCT, d.pb_pct);
    p.horizon_yr = p.horizon_yr.clamp(MIN_HORIZON_YR, MAX_HORIZON_YR);
    p.b0_pct = clamp_or(p.b0_pct, MIN_B0_PCT, MAX_B0_PCT, d.b0_pct);
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_regimes_satisfy_exact_recurrence_and_stabilization_identities() {
        for regime in ALL_DEBT_REGIMES {
            let sim = FederalDebtSim::new(regime);
            assert!(sim.params.bounds_valid(), "{regime:?}");
            assert!(sim.invariant_ok(), "{regime:?}: {}", sim.invariant_text());
            assert!(sim.invariant_text().starts_with("OK:"));
            assert!(sim.metric_text().contains("FRED"));
            assert!(!regime.label().is_empty());
        }
        let stab = FederalDebtSim::new(DebtRegime::StabilizingBalance);
        let diag = evaluate_debt_diagnostics(&stab.params);
        assert!((diag.terminal_b_pct - stab.params.b0_pct).abs() <= TOL_DEBT_IDENTITY);
        assert!((diag.pb_star_pct - stab.params.pb_pct).abs() <= TOL_DEBT_IDENTITY);
    }

    #[test]
    fn spec_roundtrip_and_unknown_key_rejection_work() {
        let p = DebtParams::default();
        let spec = p.to_spec();
        assert_eq!(DebtParams::from_spec(&spec).unwrap(), p);
        assert!(DebtParams::from_spec(&format!("{spec}\nextra=1")).is_err());
        assert!(DebtParams::from_spec("r_pct=3.4").is_err());
    }

    #[test]
    fn falsification_catches_out_of_bounds_nan_inf_and_one_plus_g_guard() {
        let bad_cases = [
            DebtParams {
                r_pct: -0.5,
                ..DebtParams::default()
            },
            DebtParams {
                r_pct: f64::NAN,
                ..DebtParams::default()
            },
            DebtParams {
                g_pct: -95.0,
                ..DebtParams::default()
            },
            DebtParams {
                g_pct: f64::INFINITY,
                ..DebtParams::default()
            },
            DebtParams {
                g_pct: -5.0,
                ..DebtParams::default()
            },
            DebtParams {
                pb_pct: 9.0,
                ..DebtParams::default()
            },
            DebtParams {
                horizon_yr: 2,
                ..DebtParams::default()
            },
            DebtParams {
                b0_pct: 300.0,
                ..DebtParams::default()
            },
        ];
        for mut bad in bad_cases {
            let mut sim = FederalDebtSim::new(DebtRegime::CboBaseline2024);
            sim.apply_params(bad);
            assert!(!sim.params.bounds_valid());
            assert!(!sim.invariant_ok());
            assert!(sim.invariant_text().starts_with("FALSIFIED:"));
            assert!(sim.metric_text().contains("FRED"));
            project_and_recover(&mut bad, &mut sim);
            assert!(sim.params.bounds_valid());
            assert!(sim.invariant_ok());
        }
    }

    #[test]
    fn step_wraps_cursor_and_regimes_cycle_cleanly() {
        let mut sim = FederalDebtSim::new(DebtRegime::CboBaseline2024);
        for _ in 0..45 {
            sim.step(0.15);
        }
        assert_eq!(sim.steps, 45);
        assert!(sim.cursor_step <= sim.params.horizon_yr as usize);

        sim.select_regime(DebtRegime::VolckerShock1982);
        assert_eq!(sim.regime.index(), 2);
        sim.cycle_scenario();
        assert_eq!(sim.regime, DebtRegime::LowRateEra2010s);
        sim.reset();
        assert_eq!(sim.steps, 0);
    }
}

#[cfg(test)]
mod r_pct_ceiling_pin {
    use super::*;

    #[test]
    fn r_pct_ceiling_projects_12_6_to_12_0_and_keeps_11_4() {
        let mut over = DebtParams {
            r_pct: 12.6,
            ..DebtParams::default()
        };
        let mut sim_over = FederalDebtSim::new(DebtRegime::CboBaseline2024);
        project_and_recover(&mut over, &mut sim_over);
        assert!((over.r_pct - 12.0).abs() < 1e-9, "{}", over.r_pct);
        assert!((sim_over.params.r_pct - 12.0).abs() < 1e-9);
        assert!(sim_over.params.bounds_valid());

        let mut under = DebtParams {
            r_pct: 11.4,
            ..DebtParams::default()
        };
        let mut sim_under = FederalDebtSim::new(DebtRegime::CboBaseline2024);
        project_and_recover(&mut under, &mut sim_under);
        assert!((under.r_pct - 11.4).abs() < 1e-9, "{}", under.r_pct);
    }
}

#[cfg(test)]
mod fiscal_bounds_edge_pin {
    use super::*;

    fn ok_with(pb_pct: f64, horizon_yr: i32, b0_pct: f64) -> bool {
        let p = DebtParams {
            pb_pct,
            horizon_yr,
            b0_pct,
            ..DebtParams::default()
        };
        check_fiscal_bounds(&p).is_ok()
    }

    #[test]
    fn pb_pct_at_six_and_minus_ten_with_half_point_steps() {
        assert!(check_fiscal_bounds(&DebtParams::default()).is_ok());
        assert!(ok_with(6.0, 10, 122.0));
        assert!(!ok_with(6.5, 10, 122.0));
        assert!(ok_with(5.5, 10, 122.0));
        assert!(ok_with(-10.0, 10, 122.0));
        assert!(!ok_with(-10.5, 10, 122.0));
        assert!(ok_with(-9.5, 10, 122.0));
    }

    #[test]
    fn horizon_yr_at_five_and_thirty_with_unit_steps() {
        assert!(check_fiscal_bounds(&DebtParams::default()).is_ok());
        assert!(ok_with(-3.1, 5, 122.0));
        assert!(!ok_with(-3.1, 4, 122.0));
        assert!(ok_with(-3.1, 6, 122.0));
        assert!(ok_with(-3.1, 30, 122.0));
        assert!(!ok_with(-3.1, 31, 122.0));
        assert!(ok_with(-3.1, 29, 122.0));
    }

    #[test]
    fn b0_pct_at_ten_and_two_fifty_with_half_point_steps() {
        assert!(check_fiscal_bounds(&DebtParams::default()).is_ok());
        assert!(ok_with(-3.1, 10, 10.0));
        assert!(!ok_with(-3.1, 10, 9.5));
        assert!(ok_with(-3.1, 10, 10.5));
        assert!(ok_with(-3.1, 10, 250.0));
        assert!(!ok_with(-3.1, 10, 250.5));
        assert!(ok_with(-3.1, 10, 249.5));
    }
}

#[cfg(test)]
mod rate_bounds_edge_pin {
    use super::*;

    fn rate_ok(r_pct: f64, g_pct: f64) -> bool {
        let p = DebtParams {
            r_pct,
            g_pct,
            ..DebtParams::default()
        };
        check_rate_bounds(&p).is_ok()
    }

    #[test]
    fn g_pct_lower_bound_at_minus_two_with_half_and_tenth_steps() {
        assert!(check_rate_bounds(&DebtParams::default()).is_ok());
        assert!(rate_ok(3.4, -2.0));
        assert!(!rate_ok(3.4, -2.5));
        assert!(rate_ok(3.4, -1.5));
        assert!(!rate_ok(3.4, -2.1));
        assert!(rate_ok(3.4, -1.9));
    }

    #[test]
    fn g_pct_upper_bound_at_ten_with_half_point_steps() {
        assert!(check_rate_bounds(&DebtParams::default()).is_ok());
        assert!(rate_ok(3.4, 10.0));
        assert!(!rate_ok(3.4, 10.5));
        assert!(rate_ok(3.4, 9.5));
    }

    #[test]
    fn r_pct_lower_bound_at_zero_with_five_hundredth_steps() {
        assert!(check_rate_bounds(&DebtParams::default()).is_ok());
        assert!(rate_ok(0.0, 4.1));
        assert!(!rate_ok(-0.05, 4.1));
        assert!(rate_ok(0.05, 4.1));
    }
}
