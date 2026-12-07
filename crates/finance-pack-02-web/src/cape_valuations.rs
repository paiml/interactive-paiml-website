//! F04: Stock Market Valuations & CAPE-10 (`stock-market-valuations-cape`).
//! Shiller CAPE-10 (`1881-2024`) + Excess CAPE Yield (`1/CAPE - Real 10Y`).
//! Total-Payout Gordon Growth `P_fair = (D_1 + Buybacks_1)/(r - g)` requiring `r > g`.
//! Forward 10Y real return scatter strictly capped at `2014` with Newey-West HAC disclosure.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed3, fmt_fixed4, fmt_sci1, parse_f64_decimal, parse_i32_decimal,
    parse_kv_pairs, quantize_4,
};
use crate::data::{exact_cape10, shiller_row, CAPE_START_YEAR, FWD_10Y_MAX_YEAR, SHILLER_END_YEAR};

pub const TOL_VALUATION: f64 = 1e-9;
pub const MIN_SPREAD_R_MINUS_G: f64 = 0.0050;
pub const MAX_PAYOUT: f64 = 1_000_000.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CapeParams {
    pub year: i32,
    pub d1: f64,
    pub buybacks1: f64,
    pub r: f64,
    pub g: f64,
}

impl Default for CapeParams {
    fn default() -> Self {
        Self {
            year: 2024,
            d1: 72.00,
            buybacks1: 96.00,
            r: 0.0850,
            g: 0.0500,
        }
    }
}

impl CapeParams {
    pub fn to_spec(&self) -> String {
        format!(
            "year={}\nd1={}\nbuybacks1={}\nr={}\ng={}",
            self.year,
            fmt_fixed2(self.d1),
            fmt_fixed2(self.buybacks1),
            fmt_fixed4(self.r),
            fmt_fixed4(self.g),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let mut year = None;
        let mut d1 = None;
        let mut buybacks1 = None;
        let mut r = None;
        let mut g = None;
        for (key, val) in parse_kv_pairs(raw)? {
            match key.as_str() {
                "year" => year = parse_i32_decimal(&val),
                "d1" => d1 = parse_f64_decimal(&val),
                "buybacks1" => buybacks1 = parse_f64_decimal(&val),
                "r" => r = parse_f64_decimal(&val),
                "g" => g = parse_f64_decimal(&val),
                _ => return Err(format!("unknown key '{key}'")),
            }
        }
        Ok(Self {
            year: year.ok_or("missing/invalid year")?,
            d1: d1.ok_or("missing/invalid d1")?,
            buybacks1: buybacks1.ok_or("missing/invalid buybacks1")?,
            r: r.ok_or("missing/invalid r")?,
            g: g.ok_or("missing/invalid g")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (CAPE_START_YEAR..=SHILLER_END_YEAR).contains(&self.year)
            && self.d1.is_finite()
            && (0.0..=MAX_PAYOUT).contains(&self.d1)
            && self.buybacks1.is_finite()
            && (0.0..=MAX_PAYOUT).contains(&self.buybacks1)
            && (self.d1 + self.buybacks1) > 0.0
            && self.r.is_finite()
            && self.r > 0.005
            && self.r <= 0.50
            && self.g.is_finite()
            && self.g >= -0.10
            && self.g < self.r
    }
}

/// Real 10Y Treasury yield (`GS10 - trailing 10Y annualized CPI`) and Excess CAPE Yield (`1/CAPE - Real 10Y`).
pub fn excess_cape_yield(year: i32) -> (f64, f64, f64) {
    let y = year.clamp(CAPE_START_YEAR, SHILLER_END_YEAR);
    let cape = exact_cape10(y);
    let cur = shiller_row(y);
    let prev10 = shiller_row(y - 10);
    let infl10 = (cur.cpi / prev10.cpi).powf(0.1) - 1.0;
    let real_10y = (cur.gs10_pct * 0.01) - infl10;
    let ecy = (1.0 / cape) - real_10y;
    (cape, real_10y, ecy)
}

/// Forward 10Y annualized real total return for `year <= 2014` (`None` for `year > 2014`).
pub fn forward_10y_real_return(year: i32) -> Option<f64> {
    if !(CAPE_START_YEAR..=FWD_10Y_MAX_YEAR).contains(&year) {
        return None;
    }
    let mut tr = 1.0_f64;
    let mut prev = shiller_row(year);
    for y in (year + 1)..=(year + 10) {
        let cur = shiller_row(y);
        tr *= 1.0 + (cur.price - prev.price + cur.dividend) / prev.price;
        prev = cur;
    }
    let cpi0 = shiller_row(year).cpi;
    let cpi10 = shiller_row(year + 10).cpi;
    let real_tr = tr * (cpi0 / cpi10);
    Some(real_tr.powf(0.1) - 1.0)
}

/// Total-Payout Gordon Growth `P_fair = (D_1 + Buybacks_1) / (r - g)` and residual `|P_fair*(r-g) - (D_1+B_1)|`.
pub fn gordon_total_payout(d1: f64, buybacks1: f64, r: f64, g: f64) -> (f64, f64) {
    let payout = d1 + buybacks1;
    let spread = r - g;
    let p_fair = payout / spread;
    let residual = (p_fair * spread - payout).abs();
    (p_fair, residual)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapeScenario {
    Current2024,
    DotComPeak2000,
    VolckerBottom1982,
}

impl CapeScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::Current2024 => "Regime: 2024 Total-Payout CAPE",
            Self::DotComPeak2000 => "Regime: 2000 Dot-Com Peak (CAPE ~44)",
            Self::VolckerBottom1982 => "Regime: 1982 Value Trough (CAPE ~7)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Current2024 => Self::DotComPeak2000,
            Self::DotComPeak2000 => Self::VolckerBottom1982,
            Self::VolckerBottom1982 => Self::Current2024,
        }
    }

    pub fn initial_params(self) -> CapeParams {
        match self {
            Self::Current2024 => CapeParams::default(),
            Self::DotComPeak2000 => CapeParams {
                year: 2000,
                d1: 17.00,
                buybacks1: 18.00,
                r: 0.0800,
                g: 0.0550,
            },
            Self::VolckerBottom1982 => CapeParams {
                year: 1982,
                d1: 6.80,
                buybacks1: 1.20,
                r: 0.1200,
                g: 0.0550,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct CapeValuationsSim {
    pub params: CapeParams,
    pub scenario: CapeScenario,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

impl CapeValuationsSim {
    pub fn new(scenario: CapeScenario) -> Self {
        let params = scenario.initial_params();
        Self {
            cursor_year: params.year.min(FWD_10Y_MAX_YEAR),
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

    pub fn apply_params(&mut self, next: CapeParams) {
        self.params = next;
        self.cursor_year = next.year.clamp(CAPE_START_YEAR, FWD_10Y_MAX_YEAR);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.25 {
            self.phase_sec -= 0.25;
            self.cursor_year = if self.cursor_year >= FWD_10Y_MAX_YEAR {
                CAPE_START_YEAR
            } else {
                self.cursor_year + 1
            };
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !(CAPE_START_YEAR..=SHILLER_END_YEAR).contains(&p.year) {
            return Err(format!(
                "year={} out of [{CAPE_START_YEAR}, {SHILLER_END_YEAR}]",
                p.year
            ));
        }
        if !p.d1.is_finite()
            || !(0.0..=MAX_PAYOUT).contains(&p.d1)
            || !p.buybacks1.is_finite()
            || !(0.0..=MAX_PAYOUT).contains(&p.buybacks1)
            || (p.d1 + p.buybacks1) <= 0.0
        {
            return Err("total payout (D1 + Buybacks1) must be in (0, 2e6]".into());
        }
        if !p.r.is_finite() || p.r <= 0.005 || p.r > 0.50 {
            return Err(format!(
                "discount rate r={} out of (0.005, 0.50]",
                fmt_fixed4(p.r)
            ));
        }
        if !p.g.is_finite() || p.g < -0.10 || p.g >= p.r {
            return Err(format!(
                "g={} >= r={} violates Gordon convergence (r > g)",
                fmt_fixed4(p.g),
                fmt_fixed4(p.r)
            ));
        }
        let (p_fair, res) = gordon_total_payout(p.d1, p.buybacks1, p.r, p.g);
        let (cape, _, ecy) = excess_cape_yield(p.year);
        check_tol(
            p_fair.is_finite() && cape.is_finite() && ecy.is_finite() && res <= TOL_VALUATION,
            "Gordon/CAPE residual > 1e-9",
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
                let (p_fair, res) = gordon_total_payout(p.d1, p.buybacks1, p.r, p.g);
                let (cape, _, ecy) = excess_cape_yield(p.year);
                format!(
                    "OK: CAPE={} ECY={}% P_fair={} |res|={} <= 1e-9",
                    fmt_fixed2(cape),
                    fmt_fixed2(ecy * 100.0),
                    fmt_fixed2(p_fair),
                    fmt_sci1(res)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let (cape, real10, ecy) = excess_cape_yield(self.params.year);
        format!(
            "Year {} | CAPE={} Real10Y={}% ECY={}% | Fwd-10Y scatter <= 2014 (Newey-West HAC)",
            self.params.year,
            fmt_fixed3(cape),
            fmt_fixed2(real10 * 100.0),
            fmt_fixed2(ecy * 100.0)
        )
    }
}

/// Project invalid CAPE/Gordon parameters so `g <= r - 0.005` and payouts/year are valid.
pub fn project_and_recover(p: &mut CapeParams, sim: &mut CapeValuationsSim) {
    p.year = p.year.clamp(CAPE_START_YEAR, SHILLER_END_YEAR);
    p.d1 = if p.d1.is_finite() {
        p.d1.clamp(0.0, MAX_PAYOUT)
    } else {
        72.0
    };
    p.buybacks1 = if p.buybacks1.is_finite() {
        p.buybacks1.clamp(0.0, MAX_PAYOUT)
    } else {
        96.0
    };
    if p.d1 + p.buybacks1 <= 0.0 {
        p.d1 = 72.0;
    }
    p.r = if p.r.is_finite() {
        quantize_4(p.r.clamp(0.0200, 0.5000))
    } else {
        0.0850
    };
    let max_g = quantize_4(p.r - MIN_SPREAD_R_MINUS_G);
    p.g = if p.g.is_finite() {
        quantize_4(p.g.clamp(-0.1000, max_g))
    } else {
        quantize_4(max_g.min(0.0500))
    };
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f04_cape_ecy_gordon_cutoff_and_repair_work() {
        let mut sim = CapeValuationsSim::new(CapeScenario::Current2024);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("Newey-West HAC"));

        let spec = sim.params.to_spec();
        let parsed = CapeParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(CapeParams::from_spec("bad=1").is_err());

        // Forward 10Y scatter strictly capped at 2014
        assert!(forward_10y_real_return(1881).is_some());
        assert!(forward_10y_real_return(2014).is_some());
        assert!(forward_10y_real_return(2015).is_none());
        assert!(forward_10y_real_return(2024).is_none());

        // Dragging g >= r -> FALSIFIED -> Repair projects g <= r - 0.005
        let mut bad_g = sim.params;
        bad_g.g = bad_g.r;
        sim.apply_params(bad_g);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("Gordon convergence"));
        let mut p = sim.params;
        project_and_recover(&mut p, &mut sim);
        assert!(sim.invariant_ok());
        assert!(sim.params.g <= sim.params.r - MIN_SPREAD_R_MINUS_G + 1e-9);

        // Other falsification reasons
        let valid = sim.params;
        let mut bad_yr = valid;
        bad_yr.year = 1875;
        sim.apply_params(bad_yr);
        assert!(sim.invariant_text().contains("year=1875"));

        let mut bad_pay = valid;
        bad_pay.d1 = 0.0;
        bad_pay.buybacks1 = 0.0;
        sim.apply_params(bad_pay);
        assert!(sim.invariant_text().contains("total payout"));
        let mut p_pay = sim.params;
        project_and_recover(&mut p_pay, &mut sim);
        assert!(sim.invariant_ok());

        let mut bad_r = valid;
        bad_r.r = 0.001;
        sim.apply_params(bad_r);
        assert!(sim.invariant_text().contains("discount rate"));

        // NaN recovery
        let mut nan_p = sim.params;
        nan_p.d1 = f64::NAN;
        nan_p.buybacks1 = f64::NAN;
        nan_p.r = f64::NAN;
        nan_p.g = f64::NAN;
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());

        // Scenario cycle + step wrap (strictly capped at 2014)
        assert!(sim.scenario.label().contains("2024"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("2000"));
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("1982"));
        sim.cycle_scenario();
        assert_eq!(sim.scenario, CapeScenario::Current2024);

        sim.cursor_year = FWD_10Y_MAX_YEAR;
        sim.step(0.15);
        sim.step(0.15);
        assert_eq!(sim.cursor_year, CAPE_START_YEAR);
        sim.step(0.30);
        assert_eq!(sim.cursor_year, CAPE_START_YEAR + 1);
        sim.reset();
        assert!(sim.invariant_text().is_ascii());
        assert!(sim.metric_text().is_ascii());
    }
}
