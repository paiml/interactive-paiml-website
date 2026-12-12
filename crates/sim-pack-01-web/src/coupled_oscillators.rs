//! Coupled Oscillators (`sim-coupled-oscillators-v1`): exact modal energy conservation `E1 + E2 == E0`.

use crate::common::{
    check_param_range_3, clamp_f64_or_3, fmt_fixed3, fmt_fixed4, fmt_sci1, parse_f64_decimal,
    parse_kv_pairs,
};

pub const HISTORY_LEN: usize = 128;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CoupledParams {
    pub k: f64,
    pub kc: f64,
    pub m: f64,
    pub c: f64,
    pub e0: f64,
}

impl Default for CoupledParams {
    fn default() -> Self {
        Self {
            k: 4.000,
            kc: 0.350,
            m: 1.000,
            c: 0.000,
            e0: 2.175,
        }
    }
}

impl CoupledParams {
    pub fn to_spec(&self) -> String {
        format!(
            "k={}\nkc={}\nm={}\nc={}\ne0={}",
            fmt_fixed3(self.k),
            fmt_fixed3(self.kc),
            fmt_fixed3(self.m),
            fmt_fixed3(self.c),
            fmt_fixed3(self.e0),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["k", "kc", "m", "c", "e0"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_f64_decimal(&val);
        }
        Ok(Self {
            k: slots[0].ok_or("missing/invalid k")?,
            kc: slots[1].ok_or("missing/invalid kc")?,
            m: slots[2].ok_or("missing/invalid m")?,
            c: slots[3].ok_or("missing/invalid c")?,
            e0: slots[4].ok_or("missing/invalid e0")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        let checks = [
            (self.k, 0.5, 25.0),
            (self.kc, 0.05, 15.0),
            (self.m, 0.2, 10.0),
            (self.e0, 0.1, 100.0),
            (self.c, 0.0, 1e-9),
        ];
        checks
            .into_iter()
            .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoupledScenario {
    Beating,
    InPhase,
    OutOfPhase,
}

impl CoupledScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::Beating => "Scenario: Beating Mode",
            Self::InPhase => "Scenario: In-Phase (E2=0)",
            Self::OutOfPhase => "Scenario: Out-of-Phase (E1=0)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::Beating => Self::InPhase,
            Self::InPhase => Self::OutOfPhase,
            Self::OutOfPhase => Self::Beating,
        }
    }

    fn initial_state(self, k: f64, kc: f64) -> (f64, f64, f64, f64, f64) {
        match self {
            Self::Beating => (1.0, 0.0, 0.0, 0.0, 0.5 * k + 0.5 * kc),
            Self::InPhase => (1.0, 1.0, 0.0, 0.0, k),
            Self::OutOfPhase => (1.0, -1.0, 0.0, 0.0, k + 2.0 * kc),
        }
    }
}

#[derive(Clone, Debug)]
pub struct CoupledOscillatorsSim {
    pub params: CoupledParams,
    pub scenario: CoupledScenario,
    pub x1: f64,
    pub x2: f64,
    pub v1: f64,
    pub v2: f64,
    pub t: f64,
    pub steps: u64,
    pub hist_x1: [f32; HISTORY_LEN],
    pub hist_x2: [f32; HISTORY_LEN],
    pub hist_e: [f32; HISTORY_LEN],
    pub hist_head: usize,
}

impl CoupledOscillatorsSim {
    pub fn new(scenario: CoupledScenario) -> Self {
        let mut params = CoupledParams::default();
        let (x1, x2, v1, v2, e0) = scenario.initial_state(params.k, params.kc);
        params.e0 = e0;
        let mut sim = Self {
            params,
            scenario,
            x1,
            x2,
            v1,
            v2,
            t: 0.0,
            steps: 0,
            hist_x1: [x1 as f32; HISTORY_LEN],
            hist_x2: [x2 as f32; HISTORY_LEN],
            hist_e: [1.0; HISTORY_LEN],
            hist_head: 0,
        };
        sim.record_history();
        sim
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::new(sc);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: CoupledParams) {
        self.params = next;
    }

    fn record_history(&mut self) {
        let ratio = (self.total_energy() / self.params.e0.max(1e-6)).clamp(0.0, 2.0);
        self.hist_x1[self.hist_head] = self.x1.clamp(-3.0, 3.0) as f32;
        self.hist_x2[self.hist_head] = self.x2.clamp(-3.0, 3.0) as f32;
        self.hist_e[self.hist_head] = ratio as f32;
        self.hist_head = (self.hist_head + 1) % HISTORY_LEN;
    }

    /// Exact normal-mode energies `(E1_symmetric, E2_antisymmetric)`.
    pub fn modal_energies(&self) -> (f64, f64) {
        let p = &self.params;
        let q_plus_sq = 0.5 * (self.x1 + self.x2) * (self.x1 + self.x2);
        let p_plus_sq = 0.5 * (self.v1 + self.v2) * (self.v1 + self.v2);
        let q_minus_sq = 0.5 * (self.x1 - self.x2) * (self.x1 - self.x2);
        let p_minus_sq = 0.5 * (self.v1 - self.v2) * (self.v1 - self.v2);
        let e1 = 0.5 * p.m * p_plus_sq + 0.5 * p.k * q_plus_sq;
        let e2 = 0.5 * p.m * p_minus_sq + 0.5 * (p.k + 2.0 * p.kc) * q_minus_sq;
        (e1, e2)
    }

    pub fn total_energy(&self) -> f64 {
        let (e1, e2) = self.modal_energies();
        e1 + e2
    }

    pub fn energy_drift(&self) -> f64 {
        (self.total_energy() - self.params.e0).abs()
    }

    fn step_conservative(&mut self, dt: f64) {
        let p = &self.params;
        let s = core::f64::consts::FRAC_1_SQRT_2;
        let qp = (self.x1 + self.x2) * s;
        let qm = (self.x1 - self.x2) * s;
        let pp = (self.v1 + self.v2) * s;
        let pm = (self.v1 - self.v2) * s;

        let wp = (p.k / p.m).sqrt();
        let wm = ((p.k + 2.0 * p.kc) / p.m).sqrt();
        let (sp, cp) = (wp * dt).sin_cos();
        let (sm, cm) = (wm * dt).sin_cos();

        let qp_n = qp * cp + (pp / wp) * sp;
        let pp_n = -wp * qp * sp + pp * cp;
        let qm_n = qm * cm + (pm / wm) * sm;
        let pm_n = -wm * qm * sm + pm * cm;

        self.x1 = (qp_n + qm_n) * s;
        self.x2 = (qp_n - qm_n) * s;
        self.v1 = (pp_n + pm_n) * s;
        self.v2 = (pp_n - pm_n) * s;
    }

    fn derivs(&self, st: [f64; 4]) -> [f64; 4] {
        let p = &self.params;
        let [x1, x2, v1, v2] = st;
        let a1 = (-p.k * x1 + p.kc * (x2 - x1) - p.c * v1) / p.m;
        let a2 = (-p.k * x2 - p.kc * (x2 - x1) - p.c * v2) / p.m;
        [v1, v2, a1, a2]
    }

    fn step_damped_rk4(&mut self, dt: f64) {
        let sub = 8;
        let h = dt / f64::from(sub);
        let mut s = [self.x1, self.x2, self.v1, self.v2];
        for _ in 0..sub {
            let k1 = self.derivs(s);
            let k2 = self.derivs([
                s[0] + 0.5 * h * k1[0],
                s[1] + 0.5 * h * k1[1],
                s[2] + 0.5 * h * k1[2],
                s[3] + 0.5 * h * k1[3],
            ]);
            let k3 = self.derivs([
                s[0] + 0.5 * h * k2[0],
                s[1] + 0.5 * h * k2[1],
                s[2] + 0.5 * h * k2[2],
                s[3] + 0.5 * h * k2[3],
            ]);
            let k4 = self.derivs([
                s[0] + h * k3[0],
                s[1] + h * k3[1],
                s[2] + h * k3[2],
                s[3] + h * k3[3],
            ]);
            for i in 0..4 {
                s[i] += (h / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
                s[i] = s[i].clamp(-20.0, 20.0);
            }
        }
        [self.x1, self.x2, self.v1, self.v2] = s;
    }

    fn step_physics(&mut self, dt: f64) {
        let p = &self.params;
        if !(p.k > 0.0 && p.kc >= 0.0 && p.m > 0.0 && p.c.is_finite()) {
            return;
        }
        if p.c.abs() <= 1e-9 {
            self.step_conservative(dt);
        } else {
            self.step_damped_rk4(dt);
        }
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.t += dt;
        self.step_physics(dt);
        self.record_history();
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_param_range_3("k", p.k, 0.5, 25.0)?;
        check_param_range_3("kc", p.kc, 0.05, 15.0)?;
        check_param_range_3("m", p.m, 0.2, 10.0)?;
        check_param_range_3("e0", p.e0, 0.1, 100.0)?;
        if !p.c.is_finite() || p.c < 0.0 || p.c > 1e-9 {
            return Err(format!(
                "damping c={} != 0 violates E1+E2==E0",
                fmt_fixed3(p.c)
            ));
        }
        let e = self.total_energy();
        let drift = (e - p.e0).abs();
        if !e.is_finite() || drift > 1e-4 * p.e0.max(1.0) {
            return Err(format!(
                "E1+E2={} != E0={} (drift={})",
                fmt_fixed4(e),
                fmt_fixed4(p.e0),
                fmt_sci1(drift)
            ));
        }
        Ok(())
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: E1+E2={} == E0={} drift={} c={}",
                fmt_fixed4(self.total_energy()),
                fmt_fixed4(self.params.e0),
                fmt_sci1(self.energy_drift()),
                fmt_fixed3(self.params.c)
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        let (e1, e2) = self.modal_energies();
        format!(
            "E1={} | E2={} | E0={}",
            fmt_fixed3(e1),
            fmt_fixed3(e2),
            fmt_fixed3(self.params.e0)
        )
    }
}

/// Project both parameters (`c = 0`) and dynamical state (`v1, v2` rescaled so `E1 + E2 == E0`)
/// back onto the verified energy-conserving Hamiltonian manifold.
pub fn project_and_recover(params: &mut CoupledParams, sim: &mut CoupledOscillatorsSim) {
    params.k = clamp_f64_or_3(params.k, 0.5, 25.0, 4.0);
    params.kc = clamp_f64_or_3(params.kc, 0.05, 15.0, 0.35);
    params.m = clamp_f64_or_3(params.m, 0.2, 10.0, 1.0);
    params.c = 0.0;
    params.e0 = clamp_f64_or_3(params.e0, 0.1, 100.0, 2.175);

    if ![sim.x1, sim.x2, sim.v1, sim.v2]
        .iter()
        .all(|v| v.is_finite() && v.abs() <= 100.0)
    {
        sim.x1 = 1.0;
        sim.x2 = 0.0;
        sim.v1 = 0.0;
        sim.v2 = 0.0;
    }

    let potential = |x1: f64, x2: f64| {
        0.5 * params.k * (x1 * x1 + x2 * x2) + 0.5 * params.kc * (x1 - x2) * (x1 - x2)
    };
    let mut v_pot = potential(sim.x1, sim.x2);
    if v_pot > params.e0 {
        let pos_scale = ((0.8 * params.e0) / v_pot).sqrt();
        sim.x1 *= pos_scale;
        sim.x2 *= pos_scale;
        v_pot = potential(sim.x1, sim.x2);
    }
    let k_target = (params.e0 - v_pot).max(0.0);
    let k_cur = 0.5 * params.m * (sim.v1 * sim.v1 + sim.v2 * sim.v2);
    if k_cur > 1e-12 {
        let v_scale = (k_target / k_cur).sqrt();
        sim.v1 *= v_scale;
        sim.v2 *= v_scale;
    } else {
        sim.v1 = (2.0 * k_target / params.m).sqrt();
        sim.v2 = 0.0;
    }
    sim.params = *params;
    sim.record_history();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_modal_energy_conservation_and_damping_falsification_recovery() {
        let def = CoupledParams::default();
        let spec = def.to_spec();
        assert_eq!(CoupledParams::from_spec(&spec).unwrap(), def);
        assert!(CoupledParams::from_spec("k=4.0").is_err());
        assert!(CoupledParams::from_spec("bad=1\nk=4\nkc=0.35\nm=1\nc=0\ne0=2").is_err());

        let mut sim = CoupledOscillatorsSim::new(CoupledScenario::Beating);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK:"));
        for _ in 0..1200 {
            sim.step(1.0 / 60.0);
            assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        }
        assert!(sim.energy_drift() < 1e-11);

        // Edit damping c > 0 -> immediate FALSIFIED:, plus physical energy decay
        let mut damped = sim.params;
        damped.c = 0.500;
        sim.apply_params(damped);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));
        let e_before = sim.total_energy();
        for _ in 0..60 {
            sim.step(1.0 / 60.0);
        }
        assert!(sim.total_energy() < e_before);

        // Project to verified manifold -> resets c = 0 & rescales velocities so E == E0
        let mut p = sim.params;
        project_and_recover(&mut p, &mut sim);
        assert_eq!(p.c, 0.0);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        assert!(sim.energy_drift() < 1e-11);
        assert!(sim.metric_text().contains("E0="));

        // Regression test: to_spec() quantization preserves OK: across custom e0 roundtrips.
        let mut custom = sim.params;
        custom.e0 = 1.2344;
        project_and_recover(&mut custom, &mut sim);
        let serialized = custom.to_spec();
        let reparsed = CoupledParams::from_spec(&serialized).expect("reparsed");
        sim.apply_params(reparsed);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());
    }

    #[test]
    fn scenarios_extremes_and_contract_error_branches_are_covered() {
        let mut sim = CoupledOscillatorsSim::new(CoupledScenario::Beating);
        assert_eq!(sim.scenario.label(), "Scenario: Beating Mode");
        sim.cycle_scenario();
        assert_eq!(sim.scenario, CoupledScenario::InPhase);
        assert_eq!(sim.scenario.label(), "Scenario: In-Phase (E2=0)");
        assert!(sim.modal_energies().1 < 1e-12);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, CoupledScenario::OutOfPhase);
        assert_eq!(sim.scenario.label(), "Scenario: Out-of-Phase (E1=0)");
        assert!(sim.modal_energies().0 < 1e-12);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, CoupledScenario::Beating);

        sim.step(0.0);
        sim.step(f64::NAN);
        sim.params.k = 0.0;
        sim.step(0.016);
        sim.reset();

        // Contract error branches
        sim.params.k = 0.1;
        assert!(sim.contract_error().is_err());
        sim.reset();
        sim.params.kc = 0.0;
        assert!(sim.contract_error().is_err());
        sim.reset();
        sim.params.m = 0.01;
        assert!(sim.contract_error().is_err());
        sim.reset();
        sim.params.e0 = 0.01;
        assert!(sim.contract_error().is_err());
        sim.reset();
        sim.params.e0 = 5.0;
        assert!(sim.contract_error().is_err());

        // Extreme / non-finite / high-V / zero-K projection recovery
        let mut bad_p = CoupledParams {
            k: f64::NAN,
            kc: f64::INFINITY,
            m: f64::NAN,
            c: 1.0,
            e0: f64::NAN,
        };
        sim.x1 = f64::NAN;
        project_and_recover(&mut bad_p, &mut sim);
        assert!(sim.invariant_ok());

        sim.x1 = 2.0;
        sim.x2 = -2.0;
        sim.v1 = 0.0;
        sim.v2 = 0.0;
        let mut p2 = sim.params;
        project_and_recover(&mut p2, &mut sim);
        assert!(sim.invariant_ok());
    }
}

#[cfg(test)]
mod project_and_recover_k_m_clamp_pins {
    use super::*;

    fn recovered_k_and_m(k_in: f64, m_in: f64) -> (f64, f64) {
        let mut params = CoupledParams {
            k: k_in,
            m: m_in,
            ..CoupledParams::default()
        };
        let mut sim = CoupledOscillatorsSim::new(CoupledScenario::Beating);
        project_and_recover(&mut params, &mut sim);
        (params.k, params.m)
    }

    fn assert_close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1e-12, "{actual} != {expected}");
    }

    #[test]
    fn k_clamp_25_0_and_0_5_and_m_clamp_10_0_and_0_2_are_pinned() {
        let (k_hi, _) = recovered_k_and_m(26.25, 1.0);
        assert_close(k_hi, 25.0);
        let (k_at_hi, _) = recovered_k_and_m(25.0, 1.0);
        assert_close(k_at_hi, 25.0);
        let (k_below_hi, _) = recovered_k_and_m(23.75, 1.0);
        assert_close(k_below_hi, 23.75);
        let (k_lo, _) = recovered_k_and_m(0.475, 1.0);
        assert_close(k_lo, 0.5);
        let (k_at_lo, _) = recovered_k_and_m(0.5, 1.0);
        assert_close(k_at_lo, 0.5);
        let (k_above_lo, _) = recovered_k_and_m(0.525, 1.0);
        assert_close(k_above_lo, 0.525);

        let (_, m_hi) = recovered_k_and_m(4.0, 10.5);
        assert_close(m_hi, 10.0);
        let (_, m_at_hi) = recovered_k_and_m(4.0, 10.0);
        assert_close(m_at_hi, 10.0);
        let (_, m_below_hi) = recovered_k_and_m(4.0, 9.5);
        assert_close(m_below_hi, 9.5);
        let (_, m_lo) = recovered_k_and_m(4.0, 0.19);
        assert_close(m_lo, 0.2);
        let (_, m_at_lo) = recovered_k_and_m(4.0, 0.2);
        assert_close(m_at_lo, 0.2);
        let (_, m_above_lo) = recovered_k_and_m(4.0, 0.21);
        assert_close(m_above_lo, 0.21);
    }
}

#[cfg(test)]
mod bounds_valid_edge_pins {
    use super::*;

    fn k_valid(value: f64) -> bool {
        CoupledParams {
            k: value,
            ..CoupledParams::default()
        }
        .bounds_valid()
    }

    fn kc_valid(value: f64) -> bool {
        CoupledParams {
            kc: value,
            ..CoupledParams::default()
        }
        .bounds_valid()
    }

    fn m_valid(value: f64) -> bool {
        CoupledParams {
            m: value,
            ..CoupledParams::default()
        }
        .bounds_valid()
    }

    fn e0_valid(value: f64) -> bool {
        CoupledParams {
            e0: value,
            ..CoupledParams::default()
        }
        .bounds_valid()
    }

    fn c_valid(value: f64) -> bool {
        CoupledParams {
            c: value,
            ..CoupledParams::default()
        }
        .bounds_valid()
    }

    #[test]
    fn upper_bounds_k_kc_m_e0_at_true_plus_five_percent_false_minus_five_true() {
        assert!(CoupledParams::default().bounds_valid());
        assert!(k_valid(25.0));
        assert!(!k_valid(26.25));
        assert!(k_valid(23.75));
        assert!(kc_valid(15.0));
        assert!(!kc_valid(15.75));
        assert!(kc_valid(14.25));
        assert!(m_valid(10.0));
        assert!(!m_valid(10.5));
        assert!(m_valid(9.5));
        assert!(e0_valid(100.0));
        assert!(!e0_valid(105.0));
        assert!(e0_valid(95.0));
    }

    #[test]
    fn lower_bounds_k_kc_m_e0_at_true_minus_five_percent_false_plus_five_true() {
        assert!(CoupledParams::default().bounds_valid());
        assert!(k_valid(0.5));
        assert!(!k_valid(0.475));
        assert!(k_valid(0.525));
        assert!(kc_valid(0.05));
        assert!(!kc_valid(0.0475));
        assert!(kc_valid(0.0525));
        assert!(m_valid(0.2));
        assert!(!m_valid(0.19));
        assert!(m_valid(0.21));
        assert!(e0_valid(0.1));
        assert!(!e0_valid(0.095));
        assert!(e0_valid(0.105));
    }

    #[test]
    fn c_bounds_zero_and_one_e9_true_with_inside_cases_and_just_outside_false() {
        assert!(CoupledParams::default().bounds_valid());
        assert!(c_valid(0.0));
        assert!(c_valid(5e-10));
        assert!(c_valid(9.5e-10));
        assert!(c_valid(1e-9));
        assert!(!c_valid(1.05e-9));
        assert!(!c_valid(-1e-13));
        assert!(!c_valid(-1e-12));
    }
}
