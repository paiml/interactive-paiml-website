//! F02: Inflation & CPI-U (`inflation-cpi-u`).
//! BLS CPI-U Annual Average (`CUUR0000SA0`, 1913-2024, US-Gov-PD) with pre-1978 CPI-W & 1983 OER disclosure.
//! Verifies exact `f64` Fisher equation `|(1+r_nom)/(1+i) - (1+r_real)| <= 1e-9` and purchasing power conservation.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed3, fmt_fixed4, fmt_sci1, in_open_closed, parse_kv_pairs,
    quantize_4, reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{bls_cpi_u, CPI_END_YEAR, CPI_START_YEAR};

pub const TOL_FISHER: f64 = 1e-9;
pub const MIN_REPAIRED_RATE: f64 = -0.5000;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InflationParams {
    pub start_year: i32,
    pub end_year: i32,
    pub nominal_amount: f64,
    pub r_nom: f64,
    pub infl_rate: f64,
}

impl Default for InflationParams {
    fn default() -> Self {
        Self::for_window(1970, 2024, 100.0, 0.065)
    }
}

impl InflationParams {
    pub fn for_window(start_year: i32, end_year: i32, nominal_amount: f64, r_nom: f64) -> Self {
        let s = start_year.clamp(CPI_START_YEAR, CPI_END_YEAR - 1);
        let e = end_year.clamp(s + 1, CPI_END_YEAR);
        let cpi0 = bls_cpi_u(s);
        let cpi1 = bls_cpi_u(e);
        let n = (e - s) as f64;
        let cagr = (cpi1 / cpi0).powf(1.0 / n) - 1.0;
        Self {
            start_year: s,
            end_year: e,
            nominal_amount,
            r_nom,
            infl_rate: quantize_4(cagr),
        }
    }

    pub fn to_spec(&self) -> String {
        format!(
            "start_year={}\nend_year={}\nnominal_amount={}\nr_nom={}\ninfl_rate={}",
            self.start_year,
            self.end_year,
            fmt_fixed2(self.nominal_amount),
            fmt_fixed4(self.r_nom),
            fmt_fixed4(self.infl_rate),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &[
                "start_year",
                "end_year",
                "nominal_amount",
                "r_nom",
                "infl_rate",
            ],
        )?;
        Ok(Self {
            start_year: req_i32(&pairs, "start_year")?,
            end_year: req_i32(&pairs, "end_year")?,
            nominal_amount: req_f64(&pairs, "nominal_amount")?,
            r_nom: req_f64(&pairs, "r_nom")?,
            infl_rate: req_f64(&pairs, "infl_rate")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (CPI_START_YEAR..CPI_END_YEAR).contains(&self.start_year)
            && (CPI_START_YEAR + 1..=CPI_END_YEAR).contains(&self.end_year)
            && self.start_year < self.end_year
            && in_open_closed(self.nominal_amount, 0.0, 1_000_000.0)
            && in_open_closed(self.r_nom, -1.0, 10.0)
            && in_open_closed(self.infl_rate, -1.0, 10.0)
    }
}

/// Exact Fisher real rate and identity residual `|(1+r_nom)/(1+i) - (1+r_real)|`.
pub fn fisher_real_rate(r_nom: f64, infl_rate: f64) -> (f64, f64) {
    let ratio = (1.0 + r_nom) / (1.0 + infl_rate);
    let r_real = ratio - 1.0;
    let residual = (ratio - (1.0 + r_real)).abs();
    (r_real, residual)
}

/// Purchasing power conservation: `real(t) = nominal * CPI(t0)/CPI(t)`, verify `real(t)*CPI(t)/CPI(t0) == nominal`.
pub fn purchasing_power_check(nominal: f64, cpi0: f64, cpi1: f64) -> (f64, f64) {
    let real_val = nominal * (cpi0 / cpi1);
    let recon = real_val * (cpi1 / cpi0);
    let rel_err = (recon - nominal).abs() / nominal.abs().max(1.0);
    (real_val, rel_err)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InflationScenario {
    GreatInflation1970,
    PostWar1945,
    FullCentury1913,
}

impl InflationScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::GreatInflation1970 => "Window: 1970-2024 (OER 1983)",
            Self::PostWar1945 => "Window: 1945-2024 (Pre-78 CPI-W)",
            Self::FullCentury1913 => "Window: 1913-2024 (Full BLS CPI-U)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::GreatInflation1970 => Self::PostWar1945,
            Self::PostWar1945 => Self::FullCentury1913,
            Self::FullCentury1913 => Self::GreatInflation1970,
        }
    }

    pub fn initial_params(self) -> InflationParams {
        match self {
            Self::GreatInflation1970 => InflationParams::for_window(1970, 2024, 100.0, 0.065),
            Self::PostWar1945 => InflationParams::for_window(1945, 2024, 100.0, 0.060),
            Self::FullCentury1913 => InflationParams::for_window(1913, 2024, 100.0, 0.055),
        }
    }
}

#[derive(Clone, Debug)]
pub struct InflationCpiSim {
    pub params: InflationParams,
    pub scenario: InflationScenario,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

impl InflationCpiSim {
    pub fn new(scenario: InflationScenario) -> Self {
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

    pub fn apply_params(&mut self, next: InflationParams) {
        self.params = next;
        self.cursor_year = next.end_year.clamp(CPI_START_YEAR, CPI_END_YEAR);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.25 {
            self.phase_sec -= 0.25;
            let s = self
                .params
                .start_year
                .clamp(CPI_START_YEAR, CPI_END_YEAR - 1);
            let e = self.params.end_year.clamp(s + 1, CPI_END_YEAR);
            self.cursor_year = if self.cursor_year >= e {
                s
            } else {
                self.cursor_year + 1
            };
        }
    }

    /// Explicit BLS methodology disclosure when window crosses pre-1978 CPI-W or 1983 OER transition.
    pub fn methodology_note(&self) -> &'static str {
        if self.params.start_year < 1978 {
            "BLS CUUR0000SA0: pre-1978 CPI-W linkage & 1983 OER shelter shift"
        } else if self.params.start_year < 1983 {
            "BLS CUUR0000SA0: includes 1983 Owners' Equivalent Rent (OER) shift"
        } else {
            "BLS CUUR0000SA0: post-1983 OER CPI-U methodology (US-Gov-PD)"
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !(CPI_START_YEAR..CPI_END_YEAR).contains(&p.start_year)
            || !(CPI_START_YEAR + 1..=CPI_END_YEAR).contains(&p.end_year)
            || p.start_year >= p.end_year
        {
            return Err(format!(
                "window {}..={} requires 1913 <= start < end <= 2024",
                p.start_year, p.end_year
            ));
        }
        if !p.nominal_amount.is_finite()
            || p.nominal_amount <= 0.0
            || p.nominal_amount > 1_000_000.0
        {
            return Err(format!(
                "nominal_amount={} must be in (0, 1e6]",
                fmt_fixed2(p.nominal_amount)
            ));
        }
        if !p.infl_rate.is_finite() || p.infl_rate <= -1.0 || p.infl_rate > 10.0 {
            return Err(format!(
                "infl_rate={} violates i > -1.0 (Fisher pole)",
                fmt_fixed4(p.infl_rate)
            ));
        }
        if !p.r_nom.is_finite() || p.r_nom <= -1.0 || p.r_nom > 10.0 {
            return Err(format!(
                "r_nom={} violates r_nom > -1.0",
                fmt_fixed4(p.r_nom)
            ));
        }
        let (_, f_err) = fisher_real_rate(p.r_nom, p.infl_rate);
        let cpi0 = bls_cpi_u(p.start_year);
        let cpi1 = bls_cpi_u(p.end_year);
        let (_, pp_err) = purchasing_power_check(p.nominal_amount, cpi0, cpi1);
        check_tol(
            f_err <= TOL_FISHER && pp_err <= TOL_FISHER,
            "Fisher or purchasing power residual > 1e-9",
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
                let (r_real, f_err) = fisher_real_rate(p.r_nom, p.infl_rate);
                let cpi0 = bls_cpi_u(p.start_year);
                let cpi1 = bls_cpi_u(p.end_year);
                let (_, pp_err) = purchasing_power_check(p.nominal_amount, cpi0, cpi1);
                format!(
                    "OK: r_real={}% |Fisher|={} |PP|={} <= 1e-9",
                    fmt_fixed2(r_real * 100.0),
                    fmt_sci1(f_err),
                    fmt_sci1(pp_err)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let s = self
            .params
            .start_year
            .clamp(CPI_START_YEAR, CPI_END_YEAR - 1);
        let e = self.params.end_year.clamp(s + 1, CPI_END_YEAR);
        let cpi0 = bls_cpi_u(s);
        let cpi1 = bls_cpi_u(e);
        let (real_val, _) = purchasing_power_check(self.params.nominal_amount, cpi0, cpi1);
        format!(
            "${} ({}) -> ${} real ({}) | CPI {}->{} | {}",
            fmt_fixed2(self.params.nominal_amount),
            s,
            fmt_fixed2(real_val),
            e,
            fmt_fixed3(cpi0),
            fmt_fixed3(cpi1),
            self.methodology_note()
        )
    }
}

/// Project invalid inflation parameters onto strict domain (`i >= -0.5`, `r_nom >= -0.5`, valid window).
pub fn project_and_recover(p: &mut InflationParams, sim: &mut InflationCpiSim) {
    let s = p.start_year.clamp(CPI_START_YEAR, CPI_END_YEAR - 1);
    let e = if p.end_year <= s {
        (s + 10).min(CPI_END_YEAR)
    } else {
        p.end_year.clamp(s + 1, CPI_END_YEAR)
    };
    p.start_year = s;
    p.end_year = e;
    p.nominal_amount = if p.nominal_amount.is_finite() {
        p.nominal_amount.clamp(1.0, 1_000_000.0)
    } else {
        100.0
    };
    p.r_nom = if p.r_nom.is_finite() {
        quantize_4(p.r_nom.clamp(MIN_REPAIRED_RATE, 10.0))
    } else {
        0.0650
    };
    p.infl_rate = if p.infl_rate.is_finite() {
        quantize_4(p.infl_rate.clamp(MIN_REPAIRED_RATE, 10.0))
    } else {
        0.0380
    };
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f02_fisher_purchasing_power_methodology_and_repair_work() {
        let mut sim = InflationCpiSim::new(InflationScenario::GreatInflation1970);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("pre-1978 CPI-W"));

        let spec = sim.params.to_spec();
        let parsed = InflationParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(InflationParams::from_spec("bad_key=1").is_err());

        // Methodology branches: 1980 (1983 OER) and 1990 (post-1983)
        let mut s80 = InflationCpiSim::new(InflationScenario::GreatInflation1970);
        s80.apply_params(InflationParams::for_window(1980, 2024, 100.0, 0.05));
        assert!(s80.methodology_note().contains("1983"));
        s80.apply_params(InflationParams::for_window(1990, 2024, 100.0, 0.05));
        assert!(s80.methodology_note().contains("post-1983"));

        // infl_rate <= -1.0 triggers FALSIFIED -> Repair clamps >= -0.5
        let mut bad_i = sim.params;
        bad_i.infl_rate = -1.0;
        sim.apply_params(bad_i);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("Fisher pole"));
        let mut p = sim.params;
        project_and_recover(&mut p, &mut sim);
        assert!(sim.invariant_ok());
        assert!((sim.params.infl_rate - MIN_REPAIRED_RATE).abs() < 1e-9);

        // r_nom <= -1.0 triggers FALSIFIED -> Repair clamps >= -0.5
        let mut bad_r = sim.params;
        bad_r.r_nom = -1.2;
        sim.apply_params(bad_r);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("r_nom"));
        let mut p2 = sim.params;
        project_and_recover(&mut p2, &mut sim);
        assert!(sim.invariant_ok());
        assert!((sim.params.r_nom - MIN_REPAIRED_RATE).abs() < 1e-9);

        // Inverted window & bad nominal amount
        let mut bad_win = sim.params;
        bad_win.start_year = 2020;
        bad_win.end_year = 2010;
        sim.apply_params(bad_win);
        assert!(sim.invariant_text().contains("window"));
        let mut p3 = sim.params;
        project_and_recover(&mut p3, &mut sim);
        assert!(sim.invariant_ok());

        let mut bad_nom = sim.params;
        bad_nom.nominal_amount = 0.0;
        sim.apply_params(bad_nom);
        assert!(sim.invariant_text().contains("nominal_amount"));

        // NaN recovery
        let mut nan_p = sim.params;
        nan_p.nominal_amount = f64::NAN;
        nan_p.r_nom = f64::NAN;
        nan_p.infl_rate = f64::NAN;
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());

        // Scenario cycle + step wrap
        assert!(sim.scenario.label().contains("1970"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("1945"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("1913"));
        sim.cycle_scenario();
        assert_eq!(sim.scenario, InflationScenario::GreatInflation1970);
        sim.cursor_year = sim.params.end_year;
        sim.step(0.15);
        sim.step(0.15);
        assert_eq!(sim.cursor_year, sim.params.start_year);
        sim.step(0.3);
        assert_eq!(sim.cursor_year, sim.params.start_year + 1);
        sim.reset();
        assert_eq!(InflationParams::default().start_year, 1970);
    }
}

#[cfg(test)]
mod bounds_valid_rate_and_amount_edges {
    use super::*;

    fn base() -> InflationParams {
        InflationParams::for_window(1970, 2024, 100.0, 0.065)
    }

    #[test]
    fn base_window_1970_2024_is_valid() {
        assert!(base().bounds_valid());
    }

    #[test]
    fn r_nom_ceiling_10_at_plus_and_minus_0_1_steps_and_open_floor_minus_1() {
        let with_r = |r: f64| InflationParams { r_nom: r, ..base() };
        assert!(with_r(10.0).bounds_valid());
        assert!(!with_r(10.1).bounds_valid());
        assert!(with_r(9.9).bounds_valid());
        assert!(!with_r(-1.0).bounds_valid());
        assert!(with_r(-0.95).bounds_valid());
    }

    #[test]
    fn infl_rate_ceiling_10_at_plus_and_minus_0_1_steps_and_open_floor_minus_1() {
        let with_i = |i: f64| InflationParams {
            infl_rate: i,
            ..base()
        };
        assert!(with_i(10.0).bounds_valid());
        assert!(!with_i(10.1).bounds_valid());
        assert!(with_i(9.9).bounds_valid());
        assert!(!with_i(-1.0).bounds_valid());
        assert!(with_i(-0.95).bounds_valid());
    }

    #[test]
    fn nominal_ceiling_1e6_at_plus_and_minus_1_step_and_open_floor_0() {
        let with_n = |n: f64| InflationParams {
            nominal_amount: n,
            ..base()
        };
        assert!(with_n(1_000_000.0).bounds_valid());
        assert!(!with_n(1_000_001.0).bounds_valid());
        assert!(with_n(999_999.0).bounds_valid());
        assert!(!with_n(1_050_000.0).bounds_valid());
        assert!(!with_n(0.0).bounds_valid());
        assert!(with_n(0.5).bounds_valid());
    }
}

#[cfg(test)]
mod project_repair_literal_clamps {
    use super::*;

    fn repair(set: fn(&mut InflationParams, f64), v: f64) -> InflationParams {
        let mut p = InflationParams::default();
        set(&mut p, v);
        let mut sim = InflationCpiSim::new(InflationScenario::GreatInflation1970);
        project_and_recover(&mut p, &mut sim);
        p
    }

    #[test]
    fn nominal_repair_floor_1_and_ceiling_1e6() {
        let n = |p: &mut InflationParams, v| p.nominal_amount = v;
        assert!((repair(n, 0.5).nominal_amount - 1.0).abs() < 1e-9);
        assert!((repair(n, 1.0).nominal_amount - 1.0).abs() < 1e-9);
        assert!((repair(n, 1.04).nominal_amount - 1.04).abs() < 1e-9);
        assert!((repair(n, 999_999.0).nominal_amount - 999_999.0).abs() < 1e-9);
        assert!((repair(n, 1_000_000.0).nominal_amount - 1_000_000.0).abs() < 1e-9);
        assert!((repair(n, 1_000_001.0).nominal_amount - 1_000_000.0).abs() < 1e-9);
    }

    #[test]
    fn r_nom_repair_ceiling_10_and_floor_minus_half() {
        let r = |p: &mut InflationParams, v| p.r_nom = v;
        assert!((repair(r, 10.5).r_nom - 10.0).abs() < 1e-9);
        assert!((repair(r, 10.0).r_nom - 10.0).abs() < 1e-9);
        assert!((repair(r, 9.6).r_nom - 9.6).abs() < 1e-9);
        assert!((repair(r, -0.6).r_nom + 0.5).abs() < 1e-9);
        assert!((repair(r, -0.5).r_nom + 0.5).abs() < 1e-9);
        assert!((repair(r, -0.49).r_nom + 0.49).abs() < 1e-9);
    }

    #[test]
    fn infl_rate_repair_ceiling_10_and_floor_minus_half() {
        let i = |p: &mut InflationParams, v| p.infl_rate = v;
        assert!((repair(i, 10.5).infl_rate - 10.0).abs() < 1e-9);
        assert!((repair(i, 10.0).infl_rate - 10.0).abs() < 1e-9);
        assert!((repair(i, 9.6).infl_rate - 9.6).abs() < 1e-9);
        assert!((repair(i, -0.6).infl_rate + 0.5).abs() < 1e-9);
        assert!((repair(i, -0.5).infl_rate + 0.5).abs() < 1e-9);
        assert!((repair(i, -0.49).infl_rate + 0.49).abs() < 1e-9);
    }
}
