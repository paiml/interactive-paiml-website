//! F06: Compound Interest, Continuous Limit & Rule of 72 Error (`compound-interest-rule-of-72`).
//! Pure-Rust `f64` exact discrete compounding `A(m,t) = P*(1 + r/m)^(m*t)`, continuous limit
//! `A_inf(t) = P*exp(r*t)`, and exact doubling-time error vs Rules of 72, 70, and 69.3 (`CC0-1.0`).

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed3, fmt_fixed4, in_open_closed, parse_kv_pairs, quantize_4,
    reject_unknown_keys, req_f64, req_i32,
};

pub const MIN_PRINCIPAL: f64 = 1.0;
pub const MAX_PRINCIPAL: f64 = 1_000_000.0;
pub const MIN_RATE_PCT: f64 = 0.0;
pub const REPAIR_MIN_RATE_PCT: f64 = 0.50;
pub const MAX_RATE_PCT: f64 = 50.0;
pub const MIN_FREQ_M: i32 = 1;
pub const MAX_FREQ_M: i32 = 3650;
pub const REPAIR_MAX_FREQ_M: i32 = 365;
pub const MIN_YEARS: f64 = 0.0;
pub const REPAIR_MIN_YEARS: f64 = 1.0;
pub const MAX_YEARS: f64 = 100.0;

pub const COMPOUND_FREQS: [i32; 6] = [1, 2, 4, 12, 52, 365];

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CompoundParams {
    pub principal: f64,
    pub rate_pct: f64,
    pub freq_m: i32,
    pub years: f64,
}

impl Default for CompoundParams {
    fn default() -> Self {
        Self {
            principal: 1000.00,
            rate_pct: 8.0000,
            freq_m: 12,
            years: 20.00,
        }
    }
}

impl CompoundParams {
    pub fn rate(self) -> f64 {
        self.rate_pct / 100.0
    }

    pub fn to_spec(&self) -> String {
        format!(
            "principal={}\nrate_pct={}\nfreq_m={}\nyears={}",
            fmt_fixed2(self.principal),
            fmt_fixed4(self.rate_pct),
            self.freq_m,
            fmt_fixed2(self.years),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(&pairs, &["principal", "rate_pct", "freq_m", "years"])?;
        Ok(Self {
            principal: req_f64(&pairs, "principal")?,
            rate_pct: req_f64(&pairs, "rate_pct")?,
            freq_m: req_i32(&pairs, "freq_m")?,
            years: req_f64(&pairs, "years")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        in_open_closed(self.principal, 0.0, MAX_PRINCIPAL)
            && in_open_closed(self.rate_pct, MIN_RATE_PCT, MAX_RATE_PCT)
            && (MIN_FREQ_M..=MAX_FREQ_M).contains(&self.freq_m)
            && in_open_closed(self.years, MIN_YEARS, MAX_YEARS)
    }
}

/// Exact discrete compounding `A(m, t) = P * (1 + r / m)^(m * t)` in `f64`.
pub fn discrete_amount(principal: f64, rate: f64, m: i32, years: f64) -> f64 {
    let mf = f64::from(m);
    principal * (1.0 + rate / mf).powf(mf * years)
}

/// Exact continuous compounding limit `A_inf(t) = P * exp(r * t)` in `f64`.
pub fn continuous_amount(principal: f64, rate: f64, years: f64) -> f64 {
    principal * (rate * years).exp()
}

/// Effective annual percentage yield `(1 + r / m)^m - 1`.
pub fn effective_apy(rate: f64, m: i32) -> f64 {
    let mf = f64::from(m);
    (1.0 + rate / mf).powf(mf) - 1.0
}

/// Exact doubling time under discrete compounding `t_exact(r, m) = ln(2) / (m * ln(1 + r / m))`.
pub fn doubling_time_discrete(rate: f64, m: i32) -> f64 {
    let mf = f64::from(m);
    core::f64::consts::LN_2 / (mf * (1.0 + rate / mf).ln())
}

/// Exact continuous doubling time `t_inf(r) = ln(2) / r`.
pub fn doubling_time_continuous(rate: f64) -> f64 {
    core::f64::consts::LN_2 / rate
}

/// Heuristic doubling-time rule `k / (100 * r)` for `k in {72, 70, 69.3}`.
pub fn rule_of_k(rate: f64, k: f64) -> f64 {
    k / (100.0 * rate)
}

/// Exact `(absolute_error_years, relative_error_fraction)` of `approx` vs `exact`.
pub fn doubling_error_abs_rel(approx: f64, exact: f64) -> (f64, f64) {
    let abs_err = approx - exact;
    (abs_err, abs_err / exact)
}

/// Verify strict discrete-to-continuous monotonicity `A(1)<A(2)<A(4)<A(12)<A(52)<A(365)<A_inf`.
pub fn monotonicity_holds(principal: f64, rate: f64, years: f64) -> bool {
    let mut prev = 0.0_f64;
    for &m in &COMPOUND_FREQS {
        let cur = discrete_amount(principal, rate, m, years);
        if !cur.is_finite() || cur <= prev {
            return false;
        }
        prev = cur;
    }
    let cont = continuous_amount(principal, rate, years);
    cont.is_finite() && prev < cont
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CompoundScenario {
    Rule72SweetSpot = 0,
    LowRateRule70 = 1,
    ContinuousDaily = 2,
    HighRateRule72Error = 3,
    ExtremeRate25 = 4,
}

pub const ALL_SCENARIOS: [CompoundScenario; 5] = [
    CompoundScenario::Rule72SweetSpot,
    CompoundScenario::LowRateRule70,
    CompoundScenario::ContinuousDaily,
    CompoundScenario::HighRateRule72Error,
    CompoundScenario::ExtremeRate25,
];

const SCENARIO_SPECS: [(&str, CompoundParams); 5] = [
    (
        "Scenario: 8% Classic (Rule of 72 Sweet Spot)",
        CompoundParams {
            principal: 1000.00,
            rate_pct: 8.0000,
            freq_m: 12,
            years: 20.00,
        },
    ),
    (
        "Scenario: 2% Low-Rate (Rule of 70)",
        CompoundParams {
            principal: 1000.00,
            rate_pct: 2.0000,
            freq_m: 4,
            years: 35.00,
        },
    ),
    (
        "Scenario: 5% Daily vs Continuous Limit",
        CompoundParams {
            principal: 1000.00,
            rate_pct: 5.0000,
            freq_m: 365,
            years: 25.00,
        },
    ),
    (
        "Scenario: 15% High-Rate (Rule of 72 Error)",
        CompoundParams {
            principal: 1000.00,
            rate_pct: 15.0000,
            freq_m: 1,
            years: 15.00,
        },
    ),
    (
        "Scenario: 25% Extreme Compounding",
        CompoundParams {
            principal: 1000.00,
            rate_pct: 25.0000,
            freq_m: 12,
            years: 10.00,
        },
    ),
];

impl CompoundScenario {
    pub fn from_index(idx: usize) -> Self {
        ALL_SCENARIOS[idx % ALL_SCENARIOS.len()]
    }

    pub const fn index(self) -> usize {
        self as usize
    }

    pub fn label(self) -> &'static str {
        SCENARIO_SPECS[self as usize].0
    }

    pub fn next(self) -> Self {
        Self::from_index(self.index() + 1)
    }

    pub fn initial_params(self) -> CompoundParams {
        SCENARIO_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct CompoundInterestSim {
    pub params: CompoundParams,
    pub scenario: CompoundScenario,
    pub cursor_t: f64,
    pub phase_sec: f64,
    pub steps: u64,
}

impl CompoundInterestSim {
    pub fn new(scenario: CompoundScenario) -> Self {
        let params = scenario.initial_params();
        Self {
            cursor_t: params.years * 0.5,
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

    pub fn select_scenario(&mut self, scenario: CompoundScenario) {
        self.scenario = scenario;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: CompoundParams) {
        self.params = next;
        let max_t = next.years.clamp(REPAIR_MIN_YEARS, MAX_YEARS);
        self.cursor_t = self.cursor_t.clamp(0.0, max_t);
    }

    pub fn step(&mut self, dt_sec: f64) {
        let dt = dt_sec.clamp(0.0, 0.25);
        self.phase_sec += dt;
        self.steps += 1;
        let max_t = self.params.years.clamp(REPAIR_MIN_YEARS, MAX_YEARS);
        self.cursor_t += dt * (max_t / 12.0);
        if self.cursor_t > max_t {
            self.cursor_t -= max_t;
        }
    }

    fn check_param_bounds(p: &CompoundParams) -> Result<(), String> {
        if !in_open_closed(p.principal, 0.0, MAX_PRINCIPAL) {
            return Err(format!(
                "principal={} out of (0, 1000000]",
                fmt_fixed2(p.principal)
            ));
        }
        if !in_open_closed(p.rate_pct, MIN_RATE_PCT, MAX_RATE_PCT) {
            return Err(format!(
                "rate_pct={} out of (0, 50.0] (r in (0, 0.50])",
                fmt_fixed4(p.rate_pct)
            ));
        }
        if !(MIN_FREQ_M..=MAX_FREQ_M).contains(&p.freq_m) {
            return Err(format!("freq_m={} out of [1, 3650]", p.freq_m));
        }
        if !in_open_closed(p.years, MIN_YEARS, MAX_YEARS) {
            return Err(format!("years={} out of (0, 100.0]", fmt_fixed2(p.years)));
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        Self::check_param_bounds(p)?;
        let r = p.rate();
        let mono = monotonicity_holds(p.principal, r, p.years);
        check_tol(mono, "discrete-to-continuous monotonicity violated")?;
        let t_ex = doubling_time_discrete(r, p.freq_m);
        let t_inf = doubling_time_continuous(r);
        check_tol(
            t_ex.is_finite() && t_inf.is_finite() && t_ex > t_inf,
            "doubling time discrete > continuous ordering violated",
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
                let r = p.rate();
                let t_ex = doubling_time_discrete(r, p.freq_m);
                let (abs72, rel72) = doubling_error_abs_rel(rule_of_k(r, 72.0), t_ex);
                format!(
                    "OK: A(1)<A(4)<A(12)<A(365)<A_inf | t2={}y | R72 err={}y ({}%)",
                    fmt_fixed2(t_ex),
                    fmt_fixed3(abs72),
                    fmt_fixed2(rel72 * 100.0)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let p = &self.params;
        let r = p.rate();
        let a_m = discrete_amount(p.principal, r, p.freq_m, p.years);
        let a_inf = continuous_amount(p.principal, r, p.years);
        let apy = effective_apy(r, p.freq_m) * 100.0;
        let t72 = rule_of_k(r, 72.0);
        let t70 = rule_of_k(r, 70.0);
        let t693 = rule_of_k(r, 69.3);
        format!(
            "A(m={})=${} A_inf=${} APY={}% | R72={}y R70={}y R69.3={}y",
            p.freq_m,
            fmt_fixed2(a_m),
            fmt_fixed2(a_inf),
            fmt_fixed2(apy),
            fmt_fixed2(t72),
            fmt_fixed2(t70),
            fmt_fixed2(t693)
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

/// Project invalid compound-interest parameters onto the valid positive-rate domain.
pub fn project_and_recover(p: &mut CompoundParams, sim: &mut CompoundInterestSim) {
    let def = CompoundParams::default();
    p.principal = clamp_or(p.principal, MIN_PRINCIPAL, MAX_PRINCIPAL, def.principal);
    p.rate_pct = clamp_or(p.rate_pct, REPAIR_MIN_RATE_PCT, MAX_RATE_PCT, def.rate_pct);
    p.freq_m = p.freq_m.clamp(MIN_FREQ_M, REPAIR_MAX_FREQ_M);
    p.years = clamp_or(p.years, REPAIR_MIN_YEARS, MAX_YEARS, def.years);
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f06_monotonicity_doubling_rules_scenarios_and_repair_work() {
        let mut sim = CompoundInterestSim::new(CompoundScenario::Rule72SweetSpot);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("R72="));
        assert!(sim.params.bounds_valid());

        let spec = sim.params.to_spec();
        let parsed = CompoundParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(CompoundParams::from_spec("bad=1").is_err());

        // Strict monotonicity A(1,t) < A(4,t) < A(12,t) < A(365,t) < A_inf(t)
        let r = sim.params.rate();
        let p = sim.params.principal;
        let t = sim.params.years;
        let a1 = discrete_amount(p, r, 1, t);
        let a4 = discrete_amount(p, r, 4, t);
        let a12 = discrete_amount(p, r, 12, t);
        let a365 = discrete_amount(p, r, 365, t);
        let a_inf = continuous_amount(p, r, t);
        assert!(a1 < a4 && a4 < a12 && a12 < a365 && a365 < a_inf);
        assert!(monotonicity_holds(p, r, t));

        // Exact doubling times & Rule of 72 / 70 / 69.3 error checks
        let t_disc = doubling_time_discrete(r, 1);
        let t_cont = doubling_time_continuous(r);
        assert!((t_disc - core::f64::consts::LN_2 / (1.0 + r).ln()).abs() < 1e-12);
        assert!((t_cont - core::f64::consts::LN_2 / r).abs() < 1e-12);
        assert!(t_disc > t_cont);
        let (abs72, rel72) = doubling_error_abs_rel(rule_of_k(r, 72.0), t_disc);
        assert!(abs72.abs() < 0.05 && rel72.abs() < 0.01);
        assert!(rule_of_k(r, 70.0) < rule_of_k(r, 72.0));
        assert!(rule_of_k(r, 69.3) < rule_of_k(r, 70.0));

        // All 5 scenarios satisfy contract
        for &sc in &ALL_SCENARIOS {
            sim.select_scenario(sc);
            assert!(sim.invariant_ok(), "scenario {:?} failed", sc);
            assert_eq!(CompoundScenario::from_index(sc.index()), sc);
            assert!(!sc.label().is_empty());
        }

        // Falsification cases: principal, rate <= 0, rate > 50%, freq_m < 1, years <= 0
        let valid = sim.params;
        let mut bad_p = valid;
        bad_p.principal = 0.0;
        sim.apply_params(bad_p);
        assert!(sim.invariant_text().contains("principal"));

        let mut bad_r0 = valid;
        bad_r0.rate_pct = 0.0;
        sim.apply_params(bad_r0);
        assert!(sim.invariant_text().contains("rate_pct"));

        let mut bad_r_hi = valid;
        bad_r_hi.rate_pct = 55.0;
        sim.apply_params(bad_r_hi);
        assert!(sim.invariant_text().contains("rate_pct"));

        let mut bad_m = valid;
        bad_m.freq_m = 0;
        sim.apply_params(bad_m);
        assert!(sim.invariant_text().contains("freq_m"));

        let mut bad_t = valid;
        bad_t.years = 0.0;
        sim.apply_params(bad_t);
        assert!(sim.invariant_text().contains("years"));

        // Underflow monotonicity check (r = 1e-15 -> A(m) indistinguishable in f64)
        assert!(!monotonicity_holds(1000.0, 1e-15, 1.0));
        assert!(!monotonicity_holds(1000.0, 0.0, 1.0));

        // Repair & NaN recovery
        let mut nan_p = valid;
        nan_p.principal = f64::NAN;
        nan_p.rate_pct = f64::NAN;
        nan_p.freq_m = -5;
        nan_p.years = f64::NAN;
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());

        let mut lo_p = valid;
        lo_p.rate_pct = -3.0;
        lo_p.freq_m = 0;
        lo_p.years = -1.0;
        project_and_recover(&mut lo_p, &mut sim);
        assert!(sim.invariant_ok());
        assert!(sim.params.rate_pct >= REPAIR_MIN_RATE_PCT);
        assert!(sim.params.freq_m >= MIN_FREQ_M);
        assert!(sim.params.years >= REPAIR_MIN_YEARS);

        // Cycle scenarios & step wrap
        sim.select_scenario(CompoundScenario::Rule72SweetSpot);
        for _ in 0..5 {
            sim.cycle_scenario();
        }
        assert_eq!(sim.scenario, CompoundScenario::Rule72SweetSpot);

        sim.cursor_t = sim.params.years - 0.1;
        sim.step(0.25);
        assert!(sim.cursor_t < sim.params.years);
        sim.reset();
        assert!(sim.invariant_text().is_ascii());
        assert!(sim.metric_text().is_ascii());
    }
}

#[cfg(test)]
mod bounds_valid_caps {
    use super::*;

    fn valid(principal: f64, rate_pct: f64, freq_m: i32, years: f64) -> bool {
        CompoundParams {
            principal,
            rate_pct,
            freq_m,
            years,
        }
        .bounds_valid()
    }

    #[test]
    fn bounds_valid_default_base_is_valid() {
        assert!(CompoundParams::default().bounds_valid());
    }

    #[test]
    fn bounds_valid_upper_ceilings_principal_rate_years_freq() {
        // principal ceiling 1_000_000.0, step 1.0
        assert!(valid(1_000_000.0, 8.0, 12, 20.0));
        assert!(!valid(1_000_001.0, 8.0, 12, 20.0));
        assert!(valid(999_999.0, 8.0, 12, 20.0));
        assert!(!valid(1_000_000.5, 8.0, 12, 20.0));
        assert!(!valid(1_050_000.0, 8.0, 12, 20.0));
        // rate_pct ceiling 50.0, step 0.5
        assert!(valid(1000.0, 50.0, 12, 20.0));
        assert!(!valid(1000.0, 50.5, 12, 20.0));
        assert!(valid(1000.0, 49.5, 12, 20.0));
        assert!(!valid(1000.0, 52.5, 12, 20.0));
        // years ceiling 100.0, step 0.5
        assert!(valid(1000.0, 8.0, 12, 100.0));
        assert!(!valid(1000.0, 8.0, 12, 100.5));
        assert!(valid(1000.0, 8.0, 12, 99.5));
        assert!(!valid(1000.0, 8.0, 12, 105.0));
        // freq_m ceiling 3650, step 1
        assert!(valid(1000.0, 8.0, 3650, 20.0));
        assert!(!valid(1000.0, 8.0, 3651, 20.0));
        assert!(valid(1000.0, 8.0, 3649, 20.0));
    }

    #[test]
    fn bounds_valid_open_floors_principal_rate_years() {
        // principal open floor 0.0 (AT false), inside value 1.0 at step 1.0
        assert!(!valid(0.0, 8.0, 12, 20.0));
        assert!(valid(1.0, 8.0, 12, 20.0));
        // rate_pct open floor 0.0 (AT false), inside value 0.5 at step 0.5
        assert!(!valid(1000.0, 0.0, 12, 20.0));
        assert!(valid(1000.0, 0.5, 12, 20.0));
        // years open floor 0.0 (AT false), inside value 0.5 at step 0.5
        assert!(!valid(1000.0, 8.0, 12, 0.0));
        assert!(valid(1000.0, 8.0, 12, 0.5));
    }

    #[test]
    fn bounds_valid_freq_m_inclusive_floor_one() {
        // freq_m floor 1 (inclusive), step 1
        assert!(!valid(1000.0, 8.0, 0, 20.0));
        assert!(valid(1000.0, 8.0, 1, 20.0));
    }
}

#[cfg(test)]
mod repair_clamp_bounds {
    use super::*;

    #[test]
    fn repair_freq_m_ceiling_365_clamps_366_and_keeps_365_and_364() {
        let mut sim = CompoundInterestSim::new(CompoundScenario::Rule72SweetSpot);
        let base = sim.params;
        for (input, want) in [(366, 365), (365, 365), (364, 364)] {
            let mut params = CompoundParams {
                freq_m: input,
                ..base
            };
            project_and_recover(&mut params, &mut sim);
            assert_eq!(params.freq_m, want);
        }
    }

    #[test]
    fn repair_rate_pct_floor_0_50_lifts_0_2_and_keeps_0_5_and_0_6() {
        let mut sim = CompoundInterestSim::new(CompoundScenario::Rule72SweetSpot);
        let base = sim.params;
        for (input, want) in [(0.2, 0.5), (0.5, 0.5), (0.6, 0.6)] {
            let mut params = CompoundParams {
                rate_pct: input,
                ..base
            };
            project_and_recover(&mut params, &mut sim);
            assert_eq!(params.rate_pct, want);
        }
    }

    #[test]
    fn repair_years_floor_1_0_lifts_0_5_and_keeps_1_0_and_1_5() {
        let mut sim = CompoundInterestSim::new(CompoundScenario::Rule72SweetSpot);
        let base = sim.params;
        for (input, want) in [(0.5, 1.0), (1.0, 1.0), (1.5, 1.5)] {
            let mut params = CompoundParams {
                years: input,
                ..base
            };
            project_and_recover(&mut params, &mut sim);
            assert_eq!(params.years, want);
        }
    }
}
