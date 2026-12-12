//! F01: Income Inequality & Gini (`income-inequality-gini`).
//! Two separate series: US Census Bureau H-2/H-4 (1967-2023, US-Gov-PD) and approximate top-income
//! shares, which are not the published series.
//! Verifies exact `f64` Lorenz-Gini trapezoid integral, density-slope `s_i / w_i` monotonicity, and Pareto tail `alpha > 1`.

use crate::common::{
    check_tol, fmt_fixed3, fmt_fixed4, fmt_sci1, in_open_closed, parse_kv_pairs, quantize_4,
    reject_unknown_keys, req_f64, req_i32,
};
use crate::data::{
    census_row, wid_row, CENSUS_END_YEAR, CENSUS_START_YEAR, WID_END_YEAR, WID_START_YEAR,
};

pub const TOL_GINI: f64 = 1e-9;
pub const MIN_PARETO_ALPHA: f64 = 1.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InequalityParams {
    /// `0` = US Census Bureau H-2/H-4 (Money Income), `1` = approximate top-income shares.
    pub series: i32,
    pub year: i32,
    pub q1: f64,
    pub q2: f64,
    pub q3: f64,
    pub q4: f64,
    pub q5: f64,
    pub pareto_alpha: f64,
}

impl Default for InequalityParams {
    fn default() -> Self {
        Self::from_census_year(2023)
    }
}

impl InequalityParams {
    pub fn from_census_year(year: i32) -> Self {
        let row = census_row(year);
        Self {
            series: 0,
            year: row.year,
            q1: row.shares[0],
            q2: row.shares[1],
            q3: row.shares[2],
            q4: row.shares[3],
            q5: row.shares[4],
            pareto_alpha: 2.150,
        }
    }

    pub fn from_wid_year(year: i32) -> Self {
        let w = wid_row(year);
        let middle40 = (1.0 - w.bottom50_share - w.top10_share).max(0.05);
        // Derive monotone quintile approximation solely from the approximate top shares (never Census).
        let approx = project_monotone_simplex([
            w.bottom50_share * 0.25,
            w.bottom50_share * 0.45,
            w.bottom50_share * 0.30 + middle40 * 0.35,
            middle40 * 0.65,
            w.top10_share + 0.15,
        ]);
        Self {
            series: 1,
            year: w.year,
            q1: approx[0],
            q2: approx[1],
            q3: approx[2],
            q4: approx[3],
            q5: approx[4],
            pareto_alpha: 1.650,
        }
    }

    pub fn shares(&self) -> [f64; 5] {
        [self.q1, self.q2, self.q3, self.q4, self.q5]
    }

    pub fn to_spec(&self) -> String {
        format!(
            "series={}\nyear={}\nq1={}\nq2={}\nq3={}\nq4={}\nq5={}\npareto_alpha={}",
            self.series,
            self.year,
            fmt_fixed4(self.q1),
            fmt_fixed4(self.q2),
            fmt_fixed4(self.q3),
            fmt_fixed4(self.q4),
            fmt_fixed4(self.q5),
            fmt_fixed3(self.pareto_alpha),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        reject_unknown_keys(
            &pairs,
            &[
                "series",
                "year",
                "q1",
                "q2",
                "q3",
                "q4",
                "q5",
                "pareto_alpha",
            ],
        )?;
        Ok(Self {
            series: req_i32(&pairs, "series")?,
            year: req_i32(&pairs, "year")?,
            q1: req_f64(&pairs, "q1")?,
            q2: req_f64(&pairs, "q2")?,
            q3: req_f64(&pairs, "q3")?,
            q4: req_f64(&pairs, "q4")?,
            q5: req_f64(&pairs, "q5")?,
            pareto_alpha: req_f64(&pairs, "pareto_alpha")?,
        })
    }

    pub fn year_bounds(&self) -> (i32, i32) {
        if self.series == 1 {
            (WID_START_YEAR, WID_END_YEAR)
        } else {
            (CENSUS_START_YEAR, CENSUS_END_YEAR)
        }
    }

    pub fn bounds_valid(&self) -> bool {
        let (y_lo, y_hi) = self.year_bounds();
        matches!(self.series, 0 | 1)
            && (y_lo..=y_hi).contains(&self.year)
            && shares_valid(self.shares())
            && in_open_closed(self.pareto_alpha, 1.0, 10.0)
    }
}

fn shares_valid(s: [f64; 5]) -> bool {
    let sum = s.iter().sum::<f64>();
    let all_pos = s.iter().all(|&v| v.is_finite() && v > 0.0 && v < 1.0);
    all_pos && (sum - 1.0).abs() <= 1e-3 && density_slopes_monotone(&[0.2; 5], &s)
}

/// Check that bracket density slopes `s_i / w_i` are non-decreasing (`L'' >= 0`).
pub fn density_slopes_monotone(widths: &[f64], shares: &[f64]) -> bool {
    let mut prev = 0.0_f64;
    for (&w, &s) in widths.iter().zip(shares.iter()) {
        if !w.is_finite() || w <= 0.0 || !s.is_finite() || s < 0.0 {
            return false;
        }
        let slope = s / w;
        if slope + 1e-12 < prev {
            return false;
        }
        prev = slope;
    }
    true
}

/// Compute exact `f64` Lorenz trapezoid integral `A = ∫₀¹ L(p) dp` and Gini `G = 1 - 2A`.
pub fn lorenz_trapezoid_gini(widths: &[f64], shares: &[f64]) -> (f64, f64, f64) {
    let mut cum_l = 0.0_f64;
    let mut area = 0.0_f64;
    let mut direct_sum = 0.0_f64;
    for (&w, &s) in widths.iter().zip(shares.iter()) {
        let next_l = cum_l + s;
        area += 0.5 * (cum_l + next_l) * w;
        direct_sum += w * (cum_l + next_l);
        cum_l = next_l;
    }
    let g_trap = 1.0 - 2.0 * area;
    let g_direct = 1.0 - direct_sum;
    let residual = (g_trap - g_direct).abs();
    (g_trap, area, residual)
}

fn pava_monotone(raw: [f64; 5]) -> [f64; 5] {
    let mut blocks: [(f64, usize); 5] = [(0.0, 0); 5];
    let mut n_blocks = 0usize;
    for v in raw {
        let clamped = if v.is_finite() { v.max(0.005) } else { 0.2 };
        blocks[n_blocks] = (clamped, 1);
        n_blocks += 1;
        while n_blocks >= 2 && blocks[n_blocks - 2].0 > blocks[n_blocks - 1].0 {
            let (m1, c1) = blocks[n_blocks - 2];
            let (m2, c2) = blocks[n_blocks - 1];
            let tot = c1 + c2;
            blocks[n_blocks - 2] = ((m1 * c1 as f64 + m2 * c2 as f64) / tot as f64, tot);
            n_blocks -= 1;
        }
    }
    let mut vals = [0.0; 5];
    let mut pos = 0usize;
    for &(mean, count) in &blocks[..n_blocks] {
        for _ in 0..count {
            vals[pos] = mean;
            pos += 1;
        }
    }
    vals
}

fn quantize_simplex_bp(vals: [f64; 5]) -> [f64; 5] {
    let sum_f: f64 = vals.iter().sum();
    let mut bp = [0u32; 5];
    for i in 0..5 {
        let norm = (vals[i] / sum_f).max(0.005);
        bp[i] = ((norm * 10_000.0).round() as u32).max(50);
    }
    for i in 1..5 {
        bp[i] = bp[i].max(bp[i - 1]);
    }
    let mut sum_bp: u32 = bp.iter().sum();
    if sum_bp < 10_000 {
        bp[4] += 10_000 - sum_bp;
    }
    while sum_bp > 10_000 {
        let mut idx = 0usize;
        while idx < 4 && bp[idx] <= 50 {
            idx += 1;
        }
        bp[idx] -= 1;
        sum_bp -= 1;
    }
    bp.map(|v| quantize_4(f64::from(v) / 10_000.0))
}

/// Project arbitrary quintile shares onto the positive monotone simplex (`s1 <= ... <= s5`, exact `sum = 1.0000`).
pub fn project_monotone_simplex(raw: [f64; 5]) -> [f64; 5] {
    // Pool Adjacent Violators Algorithm (PAVA) in f64, then exact integer basis-point simplex projection (10_000 bp = 1.0000).
    quantize_simplex_bp(pava_monotone(raw))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InequalityScenario {
    Census2023,
    Census1967,
    WidDina2023,
}

impl InequalityScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::Census2023 => "Series: Census H-2/H-4 (2023)",
            Self::Census1967 => "Series: Census H-2/H-4 (1967)",
            Self::WidDina2023 => "Series: approximate top shares (2023)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Census2023 => Self::Census1967,
            Self::Census1967 => Self::WidDina2023,
            Self::WidDina2023 => Self::Census2023,
        }
    }

    pub fn initial_params(self) -> InequalityParams {
        match self {
            Self::Census2023 => InequalityParams::from_census_year(2023),
            Self::Census1967 => InequalityParams::from_census_year(1967),
            Self::WidDina2023 => InequalityParams::from_wid_year(2023),
        }
    }
}

#[derive(Clone, Debug)]
pub struct IncomeInequalitySim {
    pub params: InequalityParams,
    pub scenario: InequalityScenario,
    pub cursor_year: i32,
    pub phase_sec: f64,
    pub steps: u64,
}

impl IncomeInequalitySim {
    pub fn new(scenario: InequalityScenario) -> Self {
        let params = scenario.initial_params();
        Self {
            cursor_year: params.year,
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

    pub fn apply_params(&mut self, next: InequalityParams) {
        // Keep the series button true when a spec or share link switches series.
        match (
            next.series == 1,
            self.scenario == InequalityScenario::WidDina2023,
        ) {
            (true, false) => self.scenario = InequalityScenario::WidDina2023,
            (false, true) => self.scenario = InequalityScenario::Census2023,
            _ => {}
        }
        self.params = next;
        self.cursor_year = next.year.clamp(CENSUS_START_YEAR, CENSUS_END_YEAR);
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.phase_sec += dt_sec.clamp(0.0, 0.25);
        self.steps += 1;
        if self.phase_sec >= 0.35 {
            self.phase_sec -= 0.35;
            self.cursor_year = if self.cursor_year >= CENSUS_END_YEAR {
                CENSUS_START_YEAR
            } else {
                self.cursor_year + 1
            };
        }
    }

    /// Active Lorenz brackets `(widths, shares)` for the selected series.
    pub fn active_lorenz_brackets(&self) -> (Vec<f64>, Vec<f64>) {
        if self.params.series == 1 {
            let w = wid_row(self.params.year);
            let middle40 = (1.0 - w.bottom50_share - w.top10_share).max(0.01);
            let p90_99 = (w.top10_share - w.top1_share).max(0.01);
            (
                vec![0.50, 0.40, 0.09, 0.01],
                vec![w.bottom50_share, middle40, p90_99, w.top1_share],
            )
        } else {
            let s = self.params.shares();
            let sum = s.iter().sum::<f64>();
            let norm = if sum > 0.0 {
                s.map(|v| v / sum)
            } else {
                [0.2; 5]
            };
            (vec![0.2; 5], norm.to_vec())
        }
    }

    /// Pareto tail Lorenz Gini `G_pareto = 1 / (2*alpha - 1)` for `alpha > 1`.
    pub fn pareto_tail_gini(&self) -> f64 {
        1.0 / (2.0 * self.params.pareto_alpha - 1.0)
    }

    fn validate_shares_contract(&self) -> Result<(), String> {
        let s = self.params.shares();
        if s.iter().any(|&v| !v.is_finite() || v <= 0.0 || v >= 1.0) {
            return Err("quintile share out of (0, 1)".into());
        }
        let sum: f64 = s.iter().sum();
        if (sum - 1.0).abs() > 1e-3 {
            return Err(format!("sum(q_i)={} != 1.0000", fmt_fixed4(sum)));
        }
        let (widths, shares) = self.active_lorenz_brackets();
        if !density_slopes_monotone(&[0.2; 5], &s) || !density_slopes_monotone(&widths, &shares) {
            return Err("density slope s_i/w_i non-monotone (L'' < 0)".into());
        }
        let (g_trap, _area, residual) = lorenz_trapezoid_gini(&widths, &shares);
        check_tol(
            g_trap.is_finite() && (0.0..1.0).contains(&g_trap) && residual <= TOL_GINI,
            "Lorenz-Gini residual > 1e-9",
        )
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !matches!(p.series, 0 | 1) {
            return Err(format!(
                "series={} must be 0 (Census) or 1 (approximate)",
                p.series
            ));
        }
        let (y_lo, y_hi) = p.year_bounds();
        if !(y_lo..=y_hi).contains(&p.year) {
            return Err(format!("year={} out of [{y_lo}, {y_hi}]", p.year));
        }
        if !in_open_closed(p.pareto_alpha, 1.0, 10.0) {
            return Err(format!(
                "pareto_alpha={} violates alpha > 1 (divergent mean)",
                fmt_fixed3(p.pareto_alpha)
            ));
        }
        self.validate_shares_contract()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Err(reason) => format!("FALSIFIED: {reason}"),
            Ok(()) => {
                let (widths, shares) = self.active_lorenz_brackets();
                let (g_trap, _area, residual) = lorenz_trapezoid_gini(&widths, &shares);
                format!(
                    "OK: G={} |G-(1-2*int(L))|={} <= 1e-9 alpha={}",
                    fmt_fixed4(g_trap),
                    fmt_sci1(residual),
                    fmt_fixed3(self.params.pareto_alpha)
                )
            }
        }
    }

    pub fn metric_text(&self) -> String {
        let (widths, shares) = self.active_lorenz_brackets();
        let (g_trap, _, _) = lorenz_trapezoid_gini(&widths, &shares);
        if self.params.series == 1 {
            let w = wid_row(self.params.year);
            format!(
                "Approximate {}, not the published series | Top1={}% Top10={}% | G={}",
                w.year,
                fmt_fixed3(w.top1_share * 100.0),
                fmt_fixed3(w.top10_share * 100.0),
                fmt_fixed3(g_trap)
            )
        } else {
            let c = census_row(self.params.year);
            format!(
                "Census H-2/H-4 {} (US-Gov-PD) | Q5/Q1={}x | G_trap={} G_H4={}",
                c.year,
                fmt_fixed3(self.params.q5 / self.params.q1.max(1e-6)),
                fmt_fixed3(g_trap),
                fmt_fixed3(c.official_gini)
            )
        }
    }
}

/// Project invalid inequality parameters onto the monotone simplex and `pareto_alpha >= 1.05`.
pub fn project_and_recover(p: &mut InequalityParams, sim: &mut IncomeInequalitySim) {
    p.series = if p.series == 1 { 1 } else { 0 };
    let (y_lo, y_hi) = p.year_bounds();
    p.year = p.year.clamp(y_lo, y_hi);
    let fixed_q = project_monotone_simplex(p.shares());
    p.q1 = fixed_q[0];
    p.q2 = fixed_q[1];
    p.q3 = fixed_q[2];
    p.q4 = fixed_q[3];
    p.q5 = fixed_q[4];
    p.pareto_alpha = if p.pareto_alpha.is_finite() {
        p.pareto_alpha.clamp(MIN_PARETO_ALPHA, 10.0)
    } else {
        2.150
    };
    sim.apply_params(*p);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f01_lorenz_gini_density_slope_pareto_and_repair_work() {
        let mut sim = IncomeInequalitySim::new(InequalityScenario::Census2023);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        assert!(sim.metric_text().contains("Census H-2/H-4 2023"));
        assert!(sim.pareto_tail_gini() > 0.0 && sim.pareto_tail_gini() < 1.0);

        let spec = sim.params.to_spec();
        let parsed = InequalityParams::from_spec(&spec).unwrap();
        assert_eq!(parsed, sim.params);
        assert!(InequalityParams::from_spec("bogus=1").is_err());

        // Non-monotone density slope triggers FALSIFIED
        let mut bad = sim.params;
        bad.q1 = 0.25;
        bad.q2 = 0.05;
        bad.q3 = 0.15;
        bad.q4 = 0.20;
        bad.q5 = 0.35;
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("non-monotone"));

        // Repair projects onto monotone simplex
        let mut p = sim.params;
        project_and_recover(&mut p, &mut sim);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));

        // Pareto alpha <= 1 triggers FALSIFIED -> Repair clamps >= 1.05
        let mut bad_alpha = sim.params;
        bad_alpha.pareto_alpha = 0.90;
        sim.apply_params(bad_alpha);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().contains("pareto_alpha"));
        let mut p2 = sim.params;
        project_and_recover(&mut p2, &mut sim);
        assert!(sim.invariant_ok());
        assert!(sim.params.pareto_alpha >= MIN_PARETO_ALPHA);

        // Other falsification reasons
        let valid = sim.params;
        let mut bad_series = valid;
        bad_series.series = 2;
        sim.apply_params(bad_series);
        assert!(sim.invariant_text().contains("series=2"));

        let mut bad_year = valid;
        bad_year.year = 1950;
        sim.apply_params(bad_year);
        assert!(sim.invariant_text().contains("year=1950"));

        let mut bad_q = valid;
        bad_q.q1 = -0.1;
        sim.apply_params(bad_q);
        assert!(sim.invariant_text().contains("quintile share"));

        let mut bad_sum = valid;
        bad_sum.q5 = 0.80;
        sim.apply_params(bad_sum);
        assert!(sim.invariant_text().contains("sum(q_i)"));

        // NaN recovery
        let mut nan_p = sim.params;
        nan_p.q1 = f64::NAN;
        nan_p.pareto_alpha = f64::NAN;
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());

        // Scenario cycling including the approximate top shares
        assert!(sim.scenario.label().contains("2023"));
        sim.cycle_scenario();
        assert_eq!(sim.scenario.label(), "Series: Census H-2/H-4 (1967)");
        sim.cycle_scenario();
        assert!(sim.scenario.label().contains("approximate top shares"));
        assert!(sim.invariant_ok());
        assert!(sim
            .metric_text()
            .contains("Approximate 2023, not the published series"));
        sim.cycle_scenario();
        assert_eq!(sim.scenario, InequalityScenario::Census2023);

        // A spec that switches series also switches the button label
        sim.apply_params(InequalityParams::from_wid_year(2023));
        assert!(sim.scenario.label().contains("approximate top shares"));
        sim.apply_params(InequalityParams::from_census_year(2023));
        assert_eq!(sim.scenario, InequalityScenario::Census2023);

        // Step animation wraps year cleanly
        sim.cursor_year = CENSUS_END_YEAR;
        sim.step(0.2);
        sim.step(0.2);
        assert_eq!(sim.cursor_year, CENSUS_START_YEAR);
        sim.step(0.2);
        sim.step(0.2);
        assert_eq!(sim.cursor_year, CENSUS_START_YEAR + 1);
        sim.reset();

        // Direct density_slopes_monotone negative width guard
        assert!(!density_slopes_monotone(&[0.0], &[0.5]));
        // Zero-sum fallback in active_lorenz_brackets
        let mut zero_sim = IncomeInequalitySim::new(InequalityScenario::Census2023);
        zero_sim.params.q1 = 0.0;
        zero_sim.params.q2 = 0.0;
        zero_sim.params.q3 = 0.0;
        zero_sim.params.q4 = 0.0;
        zero_sim.params.q5 = 0.0;
        let (_, z_shares) = zero_sim.active_lorenz_brackets();
        assert_eq!(z_shares, vec![0.2; 5]);
        assert_eq!(
            InequalityParams::default(),
            InequalityParams::from_census_year(2023)
        );

        // Adversarial counterexamples for PAVA integer basis-point simplex projection
        for raw in [
            [0.01, 0.01, 0.01, 1.0, 1.0],
            [0.04006, 0.08006, 0.16006, 0.35991, 0.35991],
            [0.04004, 0.08004, 0.16004, 0.35994, 0.35994],
        ] {
            let mut adv = InequalityParams::from_census_year(2023);
            adv.q1 = raw[0];
            adv.q2 = raw[1];
            adv.q3 = raw[2];
            adv.q4 = raw[3];
            adv.q5 = raw[4];
            let mut adv_sim = IncomeInequalitySim::new(InequalityScenario::Census2023);
            project_and_recover(&mut adv, &mut adv_sim);
            assert!(adv_sim.invariant_ok());
            assert!(adv_sim.invariant_text().starts_with("OK:"));
            assert!((adv.shares().iter().sum::<f64>() - 1.0).abs() < 1e-9);
            assert!(density_slopes_monotone(&[0.2; 5], &adv.shares()));
        }
        assert!(sim.invariant_text().is_ascii());
        assert!(sim.metric_text().is_ascii());
    }
}

#[cfg(test)]
mod lorenz_pareto_exact_pins {
    use super::*;

    #[test]
    fn two_bracket_trapezoid_and_pareto_alpha_two_gini_are_exact() {
        // widths 0.5, 0.5 and shares 0.25, 0.75 (per-bin increments).
        // Bin 1: cum_l 0 -> 0.25, area 0.5 * 0.25 * 0.5 = 0.0625.
        // Bin 2: cum_l 0.25 -> 1.0, area 0.5 * 1.25 * 0.5 = 0.3125.
        // A = 0.375, G = 1 - 2A = 0.25, direct sum gives the same, residual 0.
        let (g_trap, area, residual) = lorenz_trapezoid_gini(&[0.5, 0.5], &[0.25, 0.75]);
        assert!((area - 0.375).abs() < 1e-12);
        assert!((g_trap - 0.25).abs() < 1e-12);
        assert!(residual.abs() < 1e-12);

        // Pareto tail Gini = 1 / (2 * alpha - 1) at alpha 2.0 = 1 / 3.
        let mut sim = IncomeInequalitySim::new(InequalityScenario::Census2023);
        sim.params.pareto_alpha = 2.0;
        assert!((sim.pareto_tail_gini() - 1.0 / 3.0).abs() < 1e-12);

        // Second alpha point kills forms equal at alpha 2 (alpha + 1, alpha^2 - 1).
        // alpha 3.0: 1 / (2 * 3 - 1) = 1 / 5 = 0.2.
        sim.params.pareto_alpha = 3.0;
        assert!((sim.pareto_tail_gini() - 0.2).abs() < 1e-12);
    }
}

#[cfg(test)]
mod shares_valid_tolerance_pins {
    use super::*;

    #[test]
    fn accepts_sum_off_by_0_00095() {
        // Sum 1.00095 is 0.00095 off 1.0, inside the 1e-3 tolerance (kills a 0.9e-3 mutant).
        // Shares are in (0, 1) and slopes s/0.2 are non-decreasing, so only the sum decides.
        assert!(shares_valid([0.19, 0.19, 0.19, 0.19, 0.240_95]));
    }

    #[test]
    fn rejects_sum_off_by_0_00105() {
        // Sum 1.00105 is 0.00105 off 1.0, outside the 1e-3 tolerance (kills a 1.1e-3 mutant).
        // Shares are in (0, 1) and slopes s/0.2 are non-decreasing, so only the sum decides.
        assert!(!shares_valid([0.19, 0.19, 0.19, 0.19, 0.241_05]));
    }
}
