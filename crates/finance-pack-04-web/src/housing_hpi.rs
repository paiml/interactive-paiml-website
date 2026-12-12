//! F08: US Real Home Prices & Price-to-Income (FHFA HPI, 1975-2024) (`housing-price-index-fhfa`).
//! Pure-Rust `f64` real house price deflation and fixed-rate mortgage affordability model
//! grounded in FHFA `USSTHPI`, BLS CPI-U, US Census Median Household Income, and 30Y fixed rates.

use crate::common::{
    check_tol, fmt_fixed2, fmt_fixed4, fmt_sci1, in_closed, parse_kv_pairs, quantize_4,
    reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{hpi_row, HpiDataRow, HPI_END_YEAR, HPI_START_YEAR};

pub const TOL_REAL_HPI: f64 = 1e-9;
pub const TOL_AMORT: f64 = 1e-6;
pub const HOME_PRICE_AT_HPI_100: f64 = 63_000.0;
pub const DTI_THRESHOLD_PCT: f64 = 28.0;
pub const MIN_DOWN_PCT: f64 = 0.0;
pub const MAX_DOWN_PCT: f64 = 80.0;
pub const MIN_RATE_PCT: f64 = 0.5;
pub const MAX_RATE_PCT: f64 = 20.0;
pub const MIN_TERM_YEARS: i32 = 5;
pub const MAX_TERM_YEARS: i32 = 40;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HousingParams {
    pub year: i32,
    pub base_year: i32,
    pub down_pct: f64,
    pub rate_pct: f64,
    pub term_years: i32,
}

impl Default for HousingParams {
    fn default() -> Self {
        Self {
            year: 2024,
            base_year: 1980,
            down_pct: 20.0000,
            rate_pct: 6.7200,
            term_years: 30,
        }
    }
}

impl HousingParams {
    pub fn to_spec(&self) -> String {
        format!(
            "year={}\nbase_year={}\ndown_pct={}\nrate_pct={}\nterm_years={}",
            self.year,
            self.base_year,
            fmt_fixed4(self.down_pct),
            fmt_fixed4(self.rate_pct),
            self.term_years,
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &["year", "base_year", "down_pct", "rate_pct", "term_years"],
        )?;
        Ok(Self {
            year: req_i32(&pairs, "year")?,
            base_year: req_i32(&pairs, "base_year")?,
            down_pct: req_f64(&pairs, "down_pct")?,
            rate_pct: req_f64(&pairs, "rate_pct")?,
            term_years: req_i32(&pairs, "term_years")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (HPI_START_YEAR..=HPI_END_YEAR).contains(&self.year)
            && (HPI_START_YEAR..=HPI_END_YEAR).contains(&self.base_year)
            && in_closed(self.down_pct, MIN_DOWN_PCT, MAX_DOWN_PCT)
            && in_closed(self.rate_pct, MIN_RATE_PCT, MAX_RATE_PCT)
            && (MIN_TERM_YEARS..=MAX_TERM_YEARS).contains(&self.term_years)
    }
}

/// Implied US median home price (USD) anchored to FHFA HPI (1980=100 -> $63,000).
pub fn home_price_usd(hpi_nom: f64) -> f64 {
    HOME_PRICE_AT_HPI_100 * (hpi_nom / 100.0)
}

/// CPI-deflated real HPI rebased to `base_year`: `hpi_real(t) = hpi_nom(t) * cpi(t_base) / cpi(t)`.
pub fn real_hpi(hpi_nom: f64, cpi_t: f64, cpi_base: f64) -> f64 {
    hpi_nom * cpi_base / cpi_t
}

/// Mortgage loan principal `L = home_price * (1 - down_pct / 100)`.
pub fn loan_principal(home_price: f64, down_pct: f64) -> f64 {
    home_price * (1.0 - down_pct / 100.0)
}

/// Fixed-rate monthly mortgage payment `pmt = L * i * (1+i)^n / ((1+i)^n - 1)` (`i == 0` -> `L / n`).
pub fn monthly_mortgage_payment(principal: f64, rate_pct: f64, term_years: i32) -> f64 {
    let n = f64::from(term_years * 12);
    let i = (rate_pct / 100.0) / 12.0;
    if i.abs() < 1e-12 {
        return principal / n;
    }
    let factor = (1.0 + i).powf(n);
    principal * i * factor / (factor - 1.0)
}

/// Present value of monthly mortgage payments `PV(pmt, i, n)` (equals loan principal `L`).
pub fn mortgage_present_value(pmt: f64, rate_pct: f64, term_years: i32) -> f64 {
    let n = f64::from(term_years * 12);
    let i = (rate_pct / 100.0) / 12.0;
    if i.abs() < 1e-12 {
        return pmt * n;
    }
    pmt * (1.0 - (1.0 + i).powf(-n)) / i
}

/// Front-end payment-to-income percentage `100 * (12 * pmt) / median_income`.
pub fn payment_to_income_pct(pmt: f64, median_income: f64) -> f64 {
    100.0 * (12.0 * pmt) / median_income
}

/// Price-to-income ratio `home_price / median_income`.
pub fn price_to_income_ratio(home_price: f64, median_income: f64) -> f64 {
    home_price / median_income
}

/// Base-year deflation identity residual `|hpi_real(base_year) - hpi_nom(base_year)|`.
pub fn real_hpi_base_residual(base_year: i32) -> f64 {
    let base = hpi_row(base_year);
    (real_hpi(base.hpi_nom, base.cpi_u, base.cpi_u) - base.hpi_nom).abs()
}

/// Exact amortization identity residual `|PV(pmt, i, n) - L|`.
pub fn amortization_residual(p: &HousingParams, row: HpiDataRow) -> f64 {
    let price = home_price_usd(row.hpi_nom);
    let principal = loan_principal(price, p.down_pct);
    let pmt = monthly_mortgage_payment(principal, p.rate_pct, p.term_years);
    (mortgage_present_value(pmt, p.rate_pct, p.term_years) - principal).abs()
}

#[repr(usize)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HousingRegime {
    LockInSqueeze2024 = 0,
    VolckerMortgagePeak1981 = 1,
    PreGfcBubblePeak2006 = 2,
    PostGfcTrough2012 = 3,
    PandemicSub3Boom2021 = 4,
}

pub const ALL_HOUSING_REGIMES: [HousingRegime; 5] = [
    HousingRegime::LockInSqueeze2024,
    HousingRegime::VolckerMortgagePeak1981,
    HousingRegime::PreGfcBubblePeak2006,
    HousingRegime::PostGfcTrough2012,
    HousingRegime::PandemicSub3Boom2021,
];

const REGIME_SPECS: [(&str, HousingParams); 5] = [
    (
        "2024 Lock-In Affordability Squeeze",
        HousingParams {
            year: 2024,
            base_year: 1980,
            down_pct: 20.0000,
            rate_pct: 6.7200,
            term_years: 30,
        },
    ),
    (
        "1981 Volcker 16.6% Mortgage Peak",
        HousingParams {
            year: 1981,
            base_year: 1980,
            down_pct: 20.0000,
            rate_pct: 16.6300,
            term_years: 30,
        },
    ),
    (
        "2006 Pre-GFC Housing Bubble Peak",
        HousingParams {
            year: 2006,
            base_year: 1980,
            down_pct: 20.0000,
            rate_pct: 6.4100,
            term_years: 30,
        },
    ),
    (
        "2012 Post-GFC Trough",
        HousingParams {
            year: 2012,
            base_year: 1980,
            down_pct: 20.0000,
            rate_pct: 3.6600,
            term_years: 30,
        },
    ),
    (
        "2021 Sub-3% Pandemic Boom",
        HousingParams {
            year: 2021,
            base_year: 1980,
            down_pct: 20.0000,
            rate_pct: 2.9600,
            term_years: 30,
        },
    ),
];

impl HousingRegime {
    pub fn from_index(idx: usize) -> Self {
        ALL_HOUSING_REGIMES[idx % ALL_HOUSING_REGIMES.len()]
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

    pub fn initial_params(self) -> HousingParams {
        REGIME_SPECS[self as usize].1
    }
}

#[derive(Clone, Debug)]
pub struct HousingHpiSim {
    pub params: HousingParams,
    pub regime: HousingRegime,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

fn check_year_bounds(p: &HousingParams) -> Result<(), String> {
    if !(HPI_START_YEAR..=HPI_END_YEAR).contains(&p.year) {
        return Err(format!(
            "year={} out of [{HPI_START_YEAR}, {HPI_END_YEAR}]",
            p.year
        ));
    }
    if !(HPI_START_YEAR..=HPI_END_YEAR).contains(&p.base_year) {
        return Err(format!(
            "base_year={} out of [{HPI_START_YEAR}, {HPI_END_YEAR}]",
            p.base_year
        ));
    }
    Ok(())
}

fn check_loan_bounds(p: &HousingParams) -> Result<(), String> {
    if !in_closed(p.down_pct, MIN_DOWN_PCT, MAX_DOWN_PCT) {
        return Err(format!(
            "down_pct={} out of [0.0, 80.0]",
            fmt_fixed4(p.down_pct)
        ));
    }
    if !in_closed(p.rate_pct, MIN_RATE_PCT, MAX_RATE_PCT) {
        return Err(format!(
            "rate_pct={} out of [0.5, 20.0]",
            fmt_fixed4(p.rate_pct)
        ));
    }
    if !(MIN_TERM_YEARS..=MAX_TERM_YEARS).contains(&p.term_years) {
        return Err(format!(
            "term_years={} out of [{MIN_TERM_YEARS}, {MAX_TERM_YEARS}]",
            p.term_years
        ));
    }
    Ok(())
}

impl HousingHpiSim {
    pub fn new(regime: HousingRegime) -> Self {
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

    pub fn select_regime(&mut self, regime: HousingRegime) {
        self.regime = regime;
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.regime = self.regime.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: HousingParams) {
        self.params = next;
        self.cursor_year = next.year.clamp(HPI_START_YEAR, HPI_END_YEAR);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.35 {
            self.phase_sec -= 0.35;
            self.cursor_year = if self.cursor_year >= HPI_END_YEAR {
                HPI_START_YEAR
            } else {
                self.cursor_year + 1
            };
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_year_bounds(p)?;
        check_loan_bounds(p)?;
        let hpi_err = real_hpi_base_residual(p.base_year);
        let amort_err = amortization_residual(p, hpi_row(p.year));
        check_tol(
            hpi_err.is_finite()
                && hpi_err <= TOL_REAL_HPI
                && amort_err.is_finite()
                && amort_err <= TOL_AMORT,
            "real HPI or mortgage amortization residual out of tolerance",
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
                let row = hpi_row(self.cursor_year);
                let base = hpi_row(p.base_year);
                let hpi_r = real_hpi(row.hpi_nom, row.cpi_u, base.cpi_u);
                let price = home_price_usd(row.hpi_nom);
                let pmt = monthly_mortgage_payment(
                    loan_principal(price, p.down_pct),
                    p.rate_pct,
                    p.term_years,
                );
                let pti = payment_to_income_pct(pmt, row.median_income);
                let err = amortization_residual(p, row);
                format!(
                    "OK: HPI_real={} PTI={}% |PV-L|={} <= 1e-6",
                    fmt_fixed2(hpi_r),
                    fmt_fixed2(pti),
                    fmt_sci1(err)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let p = &self.params;
        let row = hpi_row(self.cursor_year);
        let base = hpi_row(p.base_year);
        let hpi_r = real_hpi(row.hpi_nom, row.cpi_u, base.cpi_u);
        let price = home_price_usd(row.hpi_nom);
        let pmt =
            monthly_mortgage_payment(loan_principal(price, p.down_pct), p.rate_pct, p.term_years);
        let pti = payment_to_income_pct(pmt, row.median_income);
        let pir = price_to_income_ratio(price, row.median_income);
        let flag = if pti > DTI_THRESHOLD_PCT {
            "strained"
        } else {
            "affordable"
        };
        format!(
            "FHFA {} Nom={} Real({})={} | P/I={}x PTI={}% ({flag}) Pmt=${}/mo",
            row.year,
            fmt_fixed2(row.hpi_nom),
            p.base_year,
            fmt_fixed2(hpi_r),
            fmt_fixed2(pir),
            fmt_fixed2(pti),
            fmt_fixed2(pmt)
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

/// Project invalid housing affordability parameters onto the valid domain.
pub fn project_and_recover(p: &mut HousingParams, sim: &mut HousingHpiSim) {
    let def = HousingParams::default();
    p.year = p.year.clamp(HPI_START_YEAR, HPI_END_YEAR);
    p.base_year = p.base_year.clamp(HPI_START_YEAR, HPI_END_YEAR);
    p.down_pct = clamp_or(p.down_pct, MIN_DOWN_PCT, MAX_DOWN_PCT, def.down_pct);
    p.rate_pct = clamp_or(p.rate_pct, MIN_RATE_PCT, MAX_RATE_PCT, def.rate_pct);
    p.term_years = p.term_years.clamp(MIN_TERM_YEARS, MAX_TERM_YEARS);
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f08_real_hpi_mortgage_identity_regimes_and_repair_work() {
        let mut sim = HousingHpiSim::new(HousingRegime::LockInSqueeze2024);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("FHFA 2024"));

        let spec = sim.params.to_spec();
        let parsed = HousingParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(HousingParams::from_spec("bad=1").is_err());

        // Zero-rate fallback identity check
        let pmt_zero = monthly_mortgage_payment(360_000.0, 0.0, 30);
        assert!((pmt_zero - 1000.0).abs() < 1e-9);
        assert!((mortgage_present_value(pmt_zero, 0.0, 30) - 360_000.0).abs() < 1e-9);

        // Verify all 5 regimes satisfy contract and base-year real HPI identity
        for &reg in &ALL_HOUSING_REGIMES {
            sim.select_regime(reg);
            assert!(sim.invariant_ok(), "regime {:?} failed", reg);
            assert_eq!(HousingRegime::from_index(reg.index()), reg);
            assert!(!reg.label().is_empty());
            assert!(real_hpi_base_residual(sim.params.base_year) <= TOL_REAL_HPI);
            assert!(amortization_residual(&sim.params, hpi_row(sim.params.year)) <= TOL_AMORT);
            assert!(sim.invariant_text().starts_with("OK:"));
            assert!(sim.metric_text().is_ascii());
        }

        // 1981 Volcker & 2024 Lock-In exceed 28% DTI threshold; 2012 Trough is below 28%
        let check_pti = |reg: HousingRegime| {
            let p = reg.initial_params();
            let row = hpi_row(p.year);
            let pmt = monthly_mortgage_payment(
                loan_principal(home_price_usd(row.hpi_nom), p.down_pct),
                p.rate_pct,
                p.term_years,
            );
            payment_to_income_pct(pmt, row.median_income)
        };
        assert!(check_pti(HousingRegime::VolckerMortgagePeak1981) > DTI_THRESHOLD_PCT);
        assert!(check_pti(HousingRegime::LockInSqueeze2024) > DTI_THRESHOLD_PCT);
        assert!(check_pti(HousingRegime::PostGfcTrough2012) < DTI_THRESHOLD_PCT);

        // Falsification paths: year, base_year, down_pct, rate_pct, term_years
        let valid = HousingParams::default();
        let mut bad = valid;
        bad.year = 1970;
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("year=1970"));

        bad = valid;
        bad.base_year = 2030;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("base_year=2030"));

        bad = valid;
        bad.down_pct = 90.0;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("down_pct"));

        bad = valid;
        bad.rate_pct = 0.1;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("rate_pct"));

        bad = valid;
        bad.term_years = 60;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("term_years"));

        // NaN and invalid bounds recovery
        let mut nan_p = HousingParams {
            year: 2050,
            base_year: 1960,
            down_pct: f64::NAN,
            rate_pct: f64::NAN,
            term_years: 2,
        };
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());
        assert_eq!(sim.params.year, HPI_END_YEAR);
        assert_eq!(sim.params.base_year, HPI_START_YEAR);
        assert_eq!(sim.params.term_years, MIN_TERM_YEARS);

        // Cycle through all 5 regimes back to start
        sim.select_regime(HousingRegime::LockInSqueeze2024);
        for _ in 0..5 {
            sim.cycle_scenario();
        }
        assert_eq!(sim.regime, HousingRegime::LockInSqueeze2024);

        // Step wrap across HPI_END_YEAR
        sim.cursor_year = HPI_END_YEAR;
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, HPI_START_YEAR);
        sim.step(0.20);
        sim.step(0.20);
        assert_eq!(sim.cursor_year, HPI_START_YEAR + 1);
        sim.reset();
        assert!(sim.invariant_text().is_ascii());
    }
}

#[cfg(test)]
mod step_phase_threshold_pins {
    use super::*;

    fn fresh_sim_at_start() -> HousingHpiSim {
        let mut sim = HousingHpiSim::new(HousingRegime::LockInSqueeze2024);
        sim.cursor_year = HPI_START_YEAR;
        sim
    }

    #[test]
    fn housing_hpi_step_phase_threshold_and_dt_clamp_pinned() {
        // Below the 0.35 s threshold: 0.25 + 0.086 = 0.336, cursor holds.
        let mut sim = fresh_sim_at_start();
        sim.step(0.25);
        sim.step(0.086);
        assert!((sim.phase_sec - 0.336).abs() < 1e-9);
        assert_eq!(sim.cursor_year, HPI_START_YEAR);

        // Crossing 0.35: 0.336 + 0.028 = 0.364, phase drops by 0.35 to 0.014, cursor advances one year.
        sim.step(0.028);
        assert!((sim.phase_sec - 0.014).abs() < 1e-9);
        assert_eq!(sim.cursor_year, HPI_START_YEAR + 1);

        // dt above 0.25 clamps to 0.25.
        let mut clamped = fresh_sim_at_start();
        clamped.step(0.26);
        assert!((clamped.phase_sec - 0.25).abs() < 1e-9);
        assert_eq!(clamped.cursor_year, HPI_START_YEAR);

        // dt just below the clamp passes through unchanged.
        let mut under_clamp = fresh_sim_at_start();
        under_clamp.step(0.24);
        assert!((under_clamp.phase_sec - 0.24).abs() < 1e-9);
    }
}

#[cfg(test)]
mod housing_bounds_boundary_pins {
    use super::*;

    #[test]
    fn housing_bounds_valid_down_rate_term_limits_pinned() {
        let valid = HousingParams::default();
        assert!(valid.bounds_valid());

        // MAX_DOWN_PCT = 80.0: at-limit true; 80.5 kills a +1 move to 81; 82.0 is clearly above.
        let mut params = valid;
        params.down_pct = 80.0;
        assert!(params.bounds_valid());
        params.down_pct = 80.5;
        assert!(!params.bounds_valid());
        params.down_pct = 82.0;
        assert!(!params.bounds_valid());

        // MAX_RATE_PCT = 20.0: at-limit true; 20.4 is just above.
        params = valid;
        params.rate_pct = 20.0;
        assert!(params.bounds_valid());
        params.rate_pct = 20.4;
        assert!(!params.bounds_valid());

        // MIN_RATE_PCT = 0.5: at-limit true; 0.49 is just below.
        params = valid;
        params.rate_pct = 0.5;
        assert!(params.bounds_valid());
        params.rate_pct = 0.49;
        assert!(!params.bounds_valid());

        // MAX_TERM_YEARS = 40: at-limit true; 41 is the next integer above.
        params = valid;
        params.term_years = 40;
        assert!(params.bounds_valid());
        params.term_years = 41;
        assert!(!params.bounds_valid());
    }
}
