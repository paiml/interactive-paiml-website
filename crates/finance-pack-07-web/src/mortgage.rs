//! F14: Mortgage Amortization, Principal Schedule & Refinance Break-Even
//! (`mortgage-amortization-refinance`).
//! Exact fixed-rate level-payment amortization and Year-5 refinance break-even in pure-Rust `f64`.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, in_closed, parse_kv_pairs, quantize_4, reject_unknown_keys,
    req_f64, req_i32,
};

pub const MIN_PRINCIPAL_K: f64 = 100.0;
pub const MAX_PRINCIPAL_K: f64 = 1000.0;
pub const MIN_RATE_PCT: f64 = 0.0;
pub const MAX_RATE_PCT: f64 = 9.5;
pub const MIN_TERM_YEARS: i32 = 10;
pub const MAX_TERM_YEARS: i32 = 30;
pub const MIN_REFI_RATE_PCT: f64 = 0.0;
pub const MAX_REFI_RATE_PCT: f64 = 8.5;

pub const REFI_YEAR: usize = 5;
pub const REFI_MONTH: usize = REFI_YEAR * 12;
pub const CLOSING_COST_RATE: f64 = 0.02;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MortgageParams {
    pub principal_k: f64,
    pub rate_pct: f64,
    pub term_years: i32,
    pub refi_rate_pct: f64,
}

impl Default for MortgageParams {
    fn default() -> Self {
        Self {
            principal_k: 450.0000,
            rate_pct: 7.0000,
            term_years: 30,
            refi_rate_pct: 5.5000,
        }
    }
}

impl MortgageParams {
    pub fn principal(self) -> f64 {
        self.principal_k * 1000.0
    }

    pub fn total_months(self) -> usize {
        (self.term_years.max(1) as usize) * 12
    }

    pub fn to_spec(&self) -> String {
        format!(
            "principal_k={}\nrate_pct={}\nterm_years={}\nrefi_rate_pct={}",
            fmt_fixed4(self.principal_k),
            fmt_fixed4(self.rate_pct),
            self.term_years,
            fmt_fixed4(self.refi_rate_pct),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &["principal_k", "rate_pct", "term_years", "refi_rate_pct"],
        )?;
        Ok(Self {
            principal_k: req_f64(&pairs, "principal_k")?,
            rate_pct: req_f64(&pairs, "rate_pct")?,
            term_years: req_i32(&pairs, "term_years")?,
            refi_rate_pct: req_f64(&pairs, "refi_rate_pct")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        in_closed(self.principal_k, MIN_PRINCIPAL_K, MAX_PRINCIPAL_K)
            && in_closed(self.rate_pct, MIN_RATE_PCT, MAX_RATE_PCT)
            && (MIN_TERM_YEARS..=MAX_TERM_YEARS).contains(&self.term_years)
            && in_closed(self.refi_rate_pct, MIN_REFI_RATE_PCT, MAX_REFI_RATE_PCT)
    }
}

/// Exact fixed-rate level-payment monthly payment in `f64`, numerically stable as `r -> 0+`.
pub fn monthly_payment(principal: f64, annual_rate_pct: f64, months: usize) -> f64 {
    let n = months.max(1);
    let r = (annual_rate_pct / 100.0) / 12.0;
    let pow_m1 = ((n as f64) * r.ln_1p()).exp_m1();
    if pow_m1 == 0.0 {
        return principal / (n as f64);
    }
    principal * r * (1.0 + pow_m1) / pow_m1
}

/// Full monthly amortization schedule and annual principal/interest breakdown.
#[derive(Clone, Debug, PartialEq)]
pub struct AmortizationSchedule {
    pub monthly_payment: f64,
    pub total_principal: f64,
    pub total_interest: f64,
    pub total_payments: f64,
    pub raw_end_balance: f64,
    pub ending_balance: f64,
    pub balances: Vec<f64>,
    pub annual_principal: Vec<f64>,
    pub annual_interest: Vec<f64>,
}

/// Build an exact month-by-month amortization schedule in `f64`.
pub fn build_schedule(principal: f64, annual_rate_pct: f64, months: usize) -> AmortizationSchedule {
    let n = months.max(1);
    let years = n.div_ceil(12);
    let r = (annual_rate_pct / 100.0) / 12.0;
    let pmt = monthly_payment(principal, annual_rate_pct, n);
    let mut bal = principal;
    let mut balances = Vec::with_capacity(n + 1);
    balances.push(bal);
    let mut annual_principal = vec![0.0_f64; years];
    let mut annual_interest = vec![0.0_f64; years];
    let (mut total_principal, mut total_interest, mut total_payments) = (0.0, 0.0, 0.0);
    let mut raw_end_balance = 0.0;

    for k in 1..=n {
        let interest = bal * r;
        let raw_prin = pmt - interest;
        if k == n {
            raw_end_balance = bal - raw_prin;
        }
        let prin = if k == n { bal } else { raw_prin };
        bal -= prin;
        let pay = prin + interest;
        total_principal += prin;
        total_interest += interest;
        total_payments += pay;
        balances.push(bal);
        let yr = (k - 1) / 12;
        annual_principal[yr] += prin;
        annual_interest[yr] += interest;
    }

    AmortizationSchedule {
        monthly_payment: pmt,
        total_principal,
        total_interest,
        total_payments,
        raw_end_balance,
        ending_balance: bal,
        balances,
        annual_principal,
        annual_interest,
    }
}

/// Complete original-loan and Year-5 refinance comparison solution.
#[derive(Clone, Debug, PartialEq)]
pub struct MortgageSolution {
    pub orig: AmortizationSchedule,
    pub refi: AmortizationSchedule,
    pub refi_month: usize,
    pub refi_balance: f64,
    pub closing_cost: f64,
    pub monthly_savings: f64,
    pub break_even_months: Option<usize>,
    pub lifetime_net_savings: f64,
}

impl MortgageSolution {
    /// Cumulative net refinance savings at `months_after_refi` months past Year 5.
    pub fn cumulative_net_savings(&self, months_after_refi: usize) -> f64 {
        (months_after_refi as f64) * self.monthly_savings - self.closing_cost
    }
}

/// Solve exact original amortization schedule and Year-5 remaining-term refinance comparison.
pub fn solve_mortgage(p: &MortgageParams) -> MortgageSolution {
    let total_months = p.total_months();
    let orig = build_schedule(p.principal(), p.rate_pct, total_months);
    let refi_month = REFI_MONTH.min(total_months.saturating_sub(1));
    let refi_balance = orig.balances[refi_month];
    let rem_months = total_months - refi_month;
    let closing_cost = refi_balance * CLOSING_COST_RATE;
    let refi = build_schedule(refi_balance, p.refi_rate_pct, rem_months);
    let monthly_savings = orig.monthly_payment - refi.monthly_payment;
    let break_even_months = if monthly_savings > 1e-9 {
        let m = (closing_cost / monthly_savings).ceil() as usize;
        (m <= rem_months).then_some(m)
    } else {
        None
    };
    let lifetime_net_savings = monthly_savings * (rem_months as f64) - closing_cost;
    MortgageSolution {
        orig,
        refi,
        refi_month,
        refi_balance,
        closing_cost,
        monthly_savings,
        break_even_months,
        lifetime_net_savings,
    }
}

fn verify_schedule_conservation(s: &AmortizationSchedule, principal: f64) -> Result<(), String> {
    check_tol(
        s.raw_end_balance.abs() <= 1e-6 && s.ending_balance.abs() <= 1e-6,
        "ending balance |B_N| > 1e-6",
    )?;
    check_tol(
        (s.total_payments - (principal + s.total_interest)).abs() <= 1e-6,
        "total payments != principal + sum(interest)",
    )?;
    check_tol(
        (s.total_principal - principal).abs() <= 1e-6,
        "sum(principal_k) != principal",
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MortgageRegime {
    HighRate2024Refi,
    LowRate2021Lock,
    Aggressive15yPaydown,
    JumboRefiDrop,
    NoSavingsInversion,
}

pub const ALL_MORTGAGE_REGIMES: [MortgageRegime; 5] = [
    MortgageRegime::HighRate2024Refi,
    MortgageRegime::LowRate2021Lock,
    MortgageRegime::Aggressive15yPaydown,
    MortgageRegime::JumboRefiDrop,
    MortgageRegime::NoSavingsInversion,
];

const REGIME_SPECS: [(&str, MortgageParams); 5] = [
    (
        "2024 30y High-Rate Refi (7.0%->5.5%)",
        MortgageParams {
            principal_k: 450.0000,
            rate_pct: 7.0000,
            term_years: 30,
            refi_rate_pct: 5.5000,
        },
    ),
    (
        "2021 30y Low-Rate Lock (3.0%->5.5%)",
        MortgageParams {
            principal_k: 400.0000,
            rate_pct: 3.0000,
            term_years: 30,
            refi_rate_pct: 5.5000,
        },
    ),
    (
        "15y Aggressive Paydown (6.25%->4.75%)",
        MortgageParams {
            principal_k: 350.0000,
            rate_pct: 6.2500,
            term_years: 15,
            refi_rate_pct: 4.7500,
        },
    ),
    (
        "Jumbo 7.5%->5.5% Refi ($850k)",
        MortgageParams {
            principal_k: 850.0000,
            rate_pct: 7.5000,
            term_years: 30,
            refi_rate_pct: 5.5000,
        },
    ),
    (
        "No-Savings Inversion (5.0%->6.5%)",
        MortgageParams {
            principal_k: 500.0000,
            rate_pct: 5.0000,
            term_years: 30,
            refi_rate_pct: 6.5000,
        },
    ),
];

impl MortgageRegime {
    pub fn from_index(idx: usize) -> Self {
        ALL_MORTGAGE_REGIMES[idx % ALL_MORTGAGE_REGIMES.len()]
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

    pub fn initial_params(self) -> MortgageParams {
        REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct MortgageSim {
    pub params: MortgageParams,
    pub regime: MortgageRegime,
    pub cursor_month: f64,
    pub phase_sec: f64,
    pub steps: u64,
}

impl MortgageSim {
    pub fn new(regime: MortgageRegime) -> Self {
        let params = regime.initial_params();
        Self {
            cursor_month: REFI_MONTH as f64,
            params,
            regime,
            phase_sec: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        let rg = self.regime;
        *self = Self::new(rg);
    }

    pub fn select_regime(&mut self, regime: MortgageRegime) {
        self.regime = regime;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.regime = self.regime.next();
        self.reset();
    }

    pub fn apply_params(&mut self, params: MortgageParams) {
        self.params = params;
        let max_m = (params.term_years.clamp(MIN_TERM_YEARS, MAX_TERM_YEARS) as f64) * 12.0;
        if self.cursor_month.is_finite() {
            self.cursor_month = self.cursor_month.clamp(0.0, max_m);
        } else {
            self.cursor_month = REFI_MONTH as f64;
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.steps = self.steps.saturating_add(1);
        self.phase_sec += dt_sec.min(0.1);
        let max_m = (self.params.term_years.clamp(MIN_TERM_YEARS, MAX_TERM_YEARS) as f64) * 12.0;
        let sweep = 0.5 + 0.5 * (self.phase_sec * 0.45).sin();
        self.cursor_month = sweep * max_m;
    }

    pub fn check_contract(&self) -> Result<MortgageSolution, String> {
        if !self.params.bounds_valid() {
            return Err(
                "principal_k [100,1000], rate [0,9.5], term_years [10,30], refi_rate [0,8.5]"
                    .into(),
            );
        }
        let sol = solve_mortgage(&self.params);
        verify_schedule_conservation(&sol.orig, self.params.principal())?;
        verify_schedule_conservation(&sol.refi, sol.refi_balance)?;
        Ok(sol)
    }

    pub fn invariant_ok(&self) -> bool {
        self.check_contract().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.check_contract() {
            Ok(sol) => {
                let be = match sol.break_even_months {
                    Some(m) => format!("BE={m}mo"),
                    None => "No break-even".into(),
                };
                format!(
                    "OK: B_N=0 (<=1e-6) | M=${}/mo | Refi=${}/mo | {be}",
                    fmt_fixed2(sol.orig.monthly_payment),
                    fmt_fixed2(sol.refi.monthly_payment),
                )
            }
            Err(msg) => format!("FALSIFIED: {msg}"),
        }
    }

    pub fn metric_text(&self) -> String {
        match self.check_contract() {
            Ok(sol) => {
                let be = match sol.break_even_months {
                    Some(m) => format!("{m}mo"),
                    None => "No break-even".into(),
                };
                format!(
                    "M=${}/mo | Int=${}k | Save=${}/mo | BE={be} | Net=${}k",
                    fmt_fixed2(sol.orig.monthly_payment),
                    fmt_fixed2(sol.orig.total_interest / 1000.0),
                    fmt_fixed2(sol.monthly_savings),
                    fmt_fixed2(sol.lifetime_net_savings / 1000.0),
                )
            }
            Err(_) => "F14 MORTGAGE: out-of-domain parameters (use Repair)".into(),
        }
    }
}

fn clamp_or_default(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    quantize_4(if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    })
}

/// Project out-of-bounds or NaN/Inf mortgage parameters back onto the valid domain.
pub fn project_and_recover(p: &mut MortgageParams, sim: &mut MortgageSim) {
    let d = MortgageParams::default();
    p.principal_k = clamp_or_default(
        p.principal_k,
        MIN_PRINCIPAL_K,
        MAX_PRINCIPAL_K,
        d.principal_k,
    );
    p.rate_pct = clamp_or_default(p.rate_pct, MIN_RATE_PCT, MAX_RATE_PCT, d.rate_pct);
    p.term_years = p.term_years.clamp(MIN_TERM_YEARS, MAX_TERM_YEARS);
    p.refi_rate_pct = clamp_or_default(
        p.refi_rate_pct,
        MIN_REFI_RATE_PCT,
        MAX_REFI_RATE_PCT,
        d.refi_rate_pct,
    );
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_five_regimes_satisfy_amortization_and_refi_contracts() {
        for (idx, &regime) in ALL_MORTGAGE_REGIMES.iter().enumerate() {
            assert_eq!(MortgageRegime::from_index(idx), regime);
            assert_eq!(regime.index(), idx);
            assert!(!regime.label().is_empty());

            let sim = MortgageSim::new(regime);
            let sol = sim.check_contract().expect("regime satisfies contract");
            assert!(sol.orig.raw_end_balance.abs() <= 1e-6);
            assert!(sol.orig.ending_balance.abs() <= 1e-6);
            assert!(sol.refi.raw_end_balance.abs() <= 1e-6);
            assert!(sol.refi.ending_balance.abs() <= 1e-6);
            assert!(sim.invariant_ok());
            assert!(sim.invariant_text().starts_with("OK:"));
            assert!(sim.invariant_text().is_ascii());
            assert!(sim.metric_text().is_ascii());
        }
    }

    #[test]
    fn zero_rate_guard_and_break_even_edges_are_exact() {
        // Exact r == 0 guard (pow_m1 == 0.0): M = P / N
        let pmt0 = monthly_payment(360_000.0, 0.0, 360);
        assert!((pmt0 - 1000.0).abs() <= 1e-9);
        let mut sim = MortgageSim::new(MortgageRegime::HighRate2024Refi);
        sim.apply_params(MortgageParams {
            principal_k: 360.0,
            rate_pct: 0.0,
            term_years: 30,
            refi_rate_pct: 0.0,
        });
        let sol0 = sim.check_contract().expect("0% rate valid");
        assert!((sol0.orig.total_interest).abs() <= 1e-9);
        assert_eq!(sol0.break_even_months, None);
        assert!(sim.invariant_text().contains("No break-even"));
        assert!(sim.metric_text().contains("No break-even"));

        // Ultra-small positive rates: no catastrophic cancellation as r -> 0+
        for tiny_rate in [0.10, 0.001, 0.0001, 1e-13] {
            sim.apply_params(MortgageParams {
                principal_k: 500.0,
                rate_pct: tiny_rate,
                term_years: 30,
                refi_rate_pct: tiny_rate,
            });
            let sol_tiny = sim.check_contract().expect("tiny positive rate valid");
            assert!(sol_tiny.orig.raw_end_balance.abs() <= 1e-6);
            assert!(sol_tiny.refi.raw_end_balance.abs() <= 1e-6);
            assert_eq!(sol_tiny.break_even_months, None);
        }

        // Positive savings with finite break-even within remaining term
        sim.apply_params(MortgageParams {
            principal_k: 450.0,
            rate_pct: 7.0,
            term_years: 30,
            refi_rate_pct: 5.5,
        });
        let sol_be = sim.check_contract().expect("valid refi");
        let be = sol_be.break_even_months.expect("has break-even");
        assert!(sol_be.cumulative_net_savings(be) >= 0.0);
        assert!(sol_be.cumulative_net_savings(be - 1) < 0.0);
        assert!(sim.invariant_text().contains(&format!("BE={be}mo")));

        // Tiny rate drop whose break-even exceeds remaining term -> None
        sim.apply_params(MortgageParams {
            principal_k: 300.0,
            rate_pct: 5.05,
            term_years: 10,
            refi_rate_pct: 5.00,
        });
        let sol_long = sim.check_contract().expect("valid tiny drop");
        assert!(sol_long.monthly_savings > 0.0);
        assert_eq!(sol_long.break_even_months, None);
    }

    #[test]
    fn spec_roundtrip_step_navigation_and_nan_repair_work() {
        let mut sim = MortgageSim::new(MortgageRegime::HighRate2024Refi);
        let spec = sim.params.to_spec();
        let parsed = MortgageParams::from_spec(&spec).expect("valid spec");
        assert_eq!(parsed, sim.params);
        assert!(MortgageParams::from_spec("unknown=1").is_err());

        sim.step(0.0);
        sim.step(-0.5);
        sim.step(f64::NAN);
        assert_eq!(sim.steps, 0);
        sim.step(0.05);
        assert_eq!(sim.steps, 1);

        // Cover non-finite cursor_month branch in apply_params
        sim.cursor_month = f64::NAN;
        sim.apply_params(MortgageParams::default());
        assert_eq!(sim.cursor_month, REFI_MONTH as f64);

        sim.select_regime(MortgageRegime::JumboRefiDrop);
        assert_eq!(sim.regime, MortgageRegime::JumboRefiDrop);
        sim.cycle_scenario();
        assert_eq!(sim.regime, MortgageRegime::NoSavingsInversion);
        sim.reset();
        assert_eq!(sim.regime, MortgageRegime::NoSavingsInversion);

        // Falsification + NaN/Inf/OOB repair
        let mut bad = MortgageParams {
            principal_k: f64::NAN,
            rate_pct: 15.0,
            term_years: 45,
            refi_rate_pct: f64::INFINITY,
        };
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));
        assert!(sim.metric_text().contains("use Repair"));

        project_and_recover(&mut bad, &mut sim);
        assert!(sim.invariant_ok());
        assert_eq!(bad.principal_k, MortgageParams::default().principal_k);
        assert_eq!(bad.rate_pct, MAX_RATE_PCT);
        assert_eq!(bad.term_years, MAX_TERM_YEARS);
        assert_eq!(bad.refi_rate_pct, MortgageParams::default().refi_rate_pct);

        // Cover all conservation error branches in verify_schedule_conservation
        let base = build_schedule(300_000.0, 6.0, 360);
        let mut bad_end = base.clone();
        bad_end.raw_end_balance = 1.0;
        assert!(verify_schedule_conservation(&bad_end, 300_000.0).is_err());
        let mut bad_pay = base.clone();
        bad_pay.total_payments += 1.0;
        assert!(verify_schedule_conservation(&bad_pay, 300_000.0).is_err());
        let mut bad_prin = base;
        bad_prin.total_principal -= 1.0;
        assert!(verify_schedule_conservation(&bad_prin, 300_000.0).is_err());
    }
}

#[cfg(test)]
mod total_months_savings_pins {
    use super::*;

    fn params_with_term(term_years: i32) -> MortgageParams {
        MortgageParams {
            term_years,
            ..MortgageParams::default()
        }
    }

    fn solution_with_savings(monthly_savings: f64, closing_cost: f64) -> MortgageSolution {
        let mut sol = solve_mortgage(&MortgageParams::default());
        sol.monthly_savings = monthly_savings;
        sol.closing_cost = closing_cost;
        sol
    }

    #[test]
    fn total_months_is_term_times_twelve_with_one_year_floor() {
        assert_eq!(params_with_term(10).total_months(), 120);
        assert_eq!(params_with_term(15).total_months(), 180);
        assert_eq!(params_with_term(0).total_months(), 12);
    }

    #[test]
    fn cumulative_net_savings_pins_break_even_and_sign_flip() {
        let sol = solution_with_savings(150.0, 3000.0);
        assert!((sol.cumulative_net_savings(20) - 0.0).abs() < 1e-9);
        assert!((sol.cumulative_net_savings(24) - 600.0).abs() < 1e-9);
        assert!((sol.cumulative_net_savings(19) - (-150.0)).abs() < 1e-9);
    }
}

#[cfg(test)]
mod bounds_closed_edge_clamp_pins {
    use super::*;

    fn base_params() -> MortgageParams {
        MortgageParams {
            principal_k: 450.0,
            rate_pct: 7.0,
            term_years: 30,
            refi_rate_pct: 5.5,
        }
    }

    #[test]
    fn bounds_pin_closed_caps_and_zero_rate_floor_on_both_sides() {
        assert!(MortgageParams {
            rate_pct: 9.5,
            ..base_params()
        }
        .bounds_valid());
        assert!(!MortgageParams {
            rate_pct: 9.6,
            ..base_params()
        }
        .bounds_valid());
        assert!(MortgageParams {
            rate_pct: 0.0,
            ..base_params()
        }
        .bounds_valid());
        assert!(MortgageParams {
            refi_rate_pct: 8.5,
            ..base_params()
        }
        .bounds_valid());
        assert!(!MortgageParams {
            refi_rate_pct: 8.6,
            ..base_params()
        }
        .bounds_valid());
        assert!(MortgageParams {
            principal_k: 1000.0,
            ..base_params()
        }
        .bounds_valid());
        assert!(!MortgageParams {
            principal_k: 1000.5,
            ..base_params()
        }
        .bounds_valid());
        assert!(!MortgageParams {
            principal_k: 1030.0,
            ..base_params()
        }
        .bounds_valid());
        assert!(MortgageParams {
            principal_k: 100.0,
            ..base_params()
        }
        .bounds_valid());
        assert!(!MortgageParams {
            principal_k: 99.5,
            ..base_params()
        }
        .bounds_valid());
        assert!(!MortgageParams {
            principal_k: 97.0,
            ..base_params()
        }
        .bounds_valid());
    }

    #[test]
    fn clamp_or_default_caps_at_bounds_and_keeps_in_range_values() {
        assert!((clamp_or_default(9.6, MIN_RATE_PCT, MAX_RATE_PCT, 7.0) - 9.5).abs() < 1e-9);
        assert!((clamp_or_default(9.4, MIN_RATE_PCT, MAX_RATE_PCT, 7.0) - 9.4).abs() < 1e-9);
        let principal_cap = clamp_or_default(1030.0, MIN_PRINCIPAL_K, MAX_PRINCIPAL_K, 450.0);
        assert!((principal_cap - 1000.0).abs() < 1e-9);
        let principal_floor = clamp_or_default(97.0, MIN_PRINCIPAL_K, MAX_PRINCIPAL_K, 450.0);
        assert!((principal_floor - 100.0).abs() < 1e-9);
        let refi_cap = clamp_or_default(8.6, MIN_REFI_RATE_PCT, MAX_REFI_RATE_PCT, 5.5);
        assert!((refi_cap - 8.5).abs() < 1e-9);
    }
}

#[cfg(test)]
mod term_years_edge_pins {
    use super::*;

    fn with_term(term_years: i32) -> MortgageParams {
        MortgageParams {
            term_years,
            ..MortgageParams::default()
        }
    }

    fn cursor_after_apply(cursor_month: f64, term_years: i32) -> f64 {
        let mut sim = MortgageSim::new(MortgageRegime::HighRate2024Refi);
        sim.cursor_month = cursor_month;
        sim.apply_params(with_term(term_years));
        sim.cursor_month
    }

    #[test]
    fn bounds_valid_term_range_is_10_to_30_inclusive() {
        assert!(with_term(30).bounds_valid());
        assert!(!with_term(31).bounds_valid());
        assert!(with_term(10).bounds_valid());
        assert!(!with_term(9).bounds_valid());
    }

    #[test]
    fn project_and_recover_pulls_term_9_to_10_and_31_to_30() {
        let mut sim = MortgageSim::new(MortgageRegime::HighRate2024Refi);
        let mut low = with_term(9);
        project_and_recover(&mut low, &mut sim);
        assert_eq!(low.term_years, 10);
        let mut high = with_term(31);
        project_and_recover(&mut high, &mut sim);
        assert_eq!(high.term_years, 30);
    }

    #[test]
    fn apply_params_cursor_capped_at_clamped_term_times_twelve_and_floored_at_zero() {
        assert!((cursor_after_apply(360.0, 30) - 360.0).abs() < 1e-9);
        assert!((cursor_after_apply(361.0, 30) - 360.0).abs() < 1e-9);
        assert!((cursor_after_apply(370.0, 31) - 360.0).abs() < 1e-9);
        assert!((cursor_after_apply(121.0, 10) - 120.0).abs() < 1e-9);
        assert!((cursor_after_apply(121.0, 9) - 120.0).abs() < 1e-9);
        assert!((cursor_after_apply(-0.5, 30) - 0.0).abs() < 1e-9);
    }
}
