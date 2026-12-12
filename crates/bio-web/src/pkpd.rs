//! 2-compartment oral/IV pharmacokinetics (Gibaldi & Perrier 1982) with Hill `E_max`
//! pharmacodynamics (Hill 1910).

/// Administration route for a scheduled dose.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DoseRoute {
    Oral,
    IvBolus,
}

/// A scheduled dose event at time `time_hr`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DoseEvent {
    pub time_hr: f64,
    pub amount_mg: f64,
    pub route: DoseRoute,
}

/// 2-compartment PK + Hill `E_max` PD model parameters.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PkPdParams {
    /// First-order oral absorption rate constant (1/h).
    pub ka: f64,
    /// First-order elimination rate constant from central compartment (1/h).
    pub k10: f64,
    /// Central-to-peripheral distribution rate constant (1/h).
    pub k12: f64,
    /// Peripheral-to-central redistribution rate constant (1/h).
    pub k21: f64,
    /// Central compartment apparent volume of distribution (L).
    pub vc: f64,
    /// Minimum Effective Concentration (mg/L).
    pub mec: f64,
    /// Minimum Toxic Concentration (mg/L).
    pub mtc: f64,
    /// Maximum pharmacodynamic effect (%).
    pub e_max: f64,
    /// Concentration producing 50% of `E_max` (mg/L).
    pub ec50: f64,
    /// Hill cooperativity coefficient.
    pub hill_n: f64,
}

impl Default for PkPdParams {
    fn default() -> Self {
        Self {
            ka: 1.2,
            k10: 0.18,
            k12: 0.25,
            k21: 0.15,
            vc: 20.0,
            mec: 2.0,
            mtc: 6.0,
            e_max: 100.0,
            ec50: 2.5,
            hill_n: 2.0,
        }
    }
}

/// Compartment drug masses (mg) and cumulative dose ledger.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PkState {
    pub time_hr: f64,
    pub a_gut: f64,
    pub a_central: f64,
    pub a_periph: f64,
    pub a_elim: f64,
    pub d_total: f64,
}

impl PkState {
    /// Initial empty drug state at `t = 0`.
    #[must_use]
    pub const fn zero() -> Self {
        Self {
            time_hr: 0.0,
            a_gut: 0.0,
            a_central: 0.0,
            a_periph: 0.0,
            a_elim: 0.0,
            d_total: 0.0,
        }
    }

    /// Administer a non-negative dose via oral depot or IV bolus.
    pub fn administer(&mut self, amount_mg: f64, route: DoseRoute) {
        if !amount_mg.is_finite() || amount_mg <= 0.0 {
            return;
        }
        match route {
            DoseRoute::Oral => self.a_gut += amount_mg,
            DoseRoute::IvBolus => self.a_central += amount_mg,
        }
        self.d_total += amount_mg;
    }

    /// Plasma concentration `C(t) = A_central / V_c` (mg/L).
    #[must_use]
    pub fn concentration(&self, params: &PkPdParams) -> f64 {
        if !params.vc.is_finite() || params.vc <= 0.0 {
            return 0.0;
        }
        (self.a_central / params.vc).max(0.0)
    }

    /// Absolute mass conservation residual `|D_total - (A_gut + A_central + A_periph + A_elim)|`.
    #[must_use]
    pub fn mass_balance_error(&self) -> f64 {
        let accounted = self.a_gut + self.a_central + self.a_periph + self.a_elim;
        (self.d_total - accounted).abs()
    }

    /// True if all compartment masses are finite, non-negative, and mass balance holds `< 1e-9`.
    #[must_use]
    pub fn invariants_hold(&self) -> bool {
        let all_finite_non_neg = [
            self.a_gut,
            self.a_central,
            self.a_periph,
            self.a_elim,
            self.d_total,
        ]
        .iter()
        .all(|v| v.is_finite() && *v >= 0.0);
        all_finite_non_neg && self.mass_balance_error() < 1e-9
    }
}

/// Evaluate Hill `E_max` pharmacodynamic response `E(C) = E_max * C^n / (EC50^n + C^n)`.
#[must_use]
pub fn hill_effect(conc: f64, params: &PkPdParams) -> f64 {
    if !conc.is_finite() || conc <= 0.0 || !params.ec50.is_finite() || params.ec50 <= 0.0 {
        return 0.0;
    }
    let cn = conc.powf(params.hill_n);
    let en = params.ec50.powf(params.hill_n);
    let denom = en + cn;
    if !denom.is_finite() || denom <= 0.0 {
        return 0.0;
    }
    params.e_max * (cn / denom)
}

/// Right-hand side derivatives `[dA_gut, dA_central, dA_periph, dA_elim]`.
/// Notice the sum of all 4 derivatives is identically `0` (exact mass conservation).
#[must_use]
fn pk_derivatives(y: [f64; 4], p: &PkPdParams) -> [f64; 4] {
    let [gut, central, periph, _elim] = y;
    let abs_flux = p.ka * gut;
    let elim_flux = p.k10 * central;
    let c_to_p = p.k12 * central;
    let p_to_c = p.k21 * periph;
    [
        -abs_flux,
        abs_flux - elim_flux - c_to_p + p_to_c,
        c_to_p - p_to_c,
        elim_flux,
    ]
}

/// Advance the 2-compartment ODE system by `dt_hr` using classical 4th-order Runge-Kutta.
pub fn rk4_step(state: &mut PkState, params: &PkPdParams, dt_hr: f64) {
    if !dt_hr.is_finite() || dt_hr <= 0.0 {
        return;
    }
    let y0 = [state.a_gut, state.a_central, state.a_periph, state.a_elim];
    let k1 = pk_derivatives(y0, params);

    let y1 = [
        y0[0] + 0.5 * dt_hr * k1[0],
        y0[1] + 0.5 * dt_hr * k1[1],
        y0[2] + 0.5 * dt_hr * k1[2],
        y0[3] + 0.5 * dt_hr * k1[3],
    ];
    let k2 = pk_derivatives(y1, params);

    let y2 = [
        y0[0] + 0.5 * dt_hr * k2[0],
        y0[1] + 0.5 * dt_hr * k2[1],
        y0[2] + 0.5 * dt_hr * k2[2],
        y0[3] + 0.5 * dt_hr * k2[3],
    ];
    let k3 = pk_derivatives(y2, params);

    let y3 = [
        y0[0] + dt_hr * k3[0],
        y0[1] + dt_hr * k3[1],
        y0[2] + dt_hr * k3[2],
        y0[3] + dt_hr * k3[3],
    ];
    let k4 = pk_derivatives(y3, params);

    let w = dt_hr / 6.0;
    state.a_gut = y0[0] + w * (k1[0] + 2.0 * k2[0] + 2.0 * k3[0] + k4[0]);
    state.a_central = y0[1] + w * (k1[1] + 2.0 * k2[1] + 2.0 * k3[1] + k4[1]);
    state.a_periph = y0[2] + w * (k1[2] + 2.0 * k2[2] + 2.0 * k3[2] + k4[2]);
    state.a_elim = y0[3] + w * (k1[3] + 2.0 * k2[3] + 2.0 * k3[3] + k4[3]);
    state.time_hr += dt_hr;
}

/// Dosing regimen teaching scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PkPdScenario {
    /// Oral 100 mg every 8 hours (gradual accumulation into therapeutic window).
    OralMaintenance,
    /// IV loading bolus (100 mg at t=0) + Oral 85 mg q8h (immediate therapeutic attainment).
    IvLoadingPlusOral,
    /// Supratherapeutic 180 mg q6h oral dosing (breaches MTC toxicity threshold).
    SupratherapeuticToxic,
}

impl PkPdScenario {
    /// Scenario label for UI and canvas header.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::OralMaintenance => "Oral 100 mg q8h (Maintenance)",
            Self::IvLoadingPlusOral => "IV 100 mg Load + Oral 85 mg q8h",
            Self::SupratherapeuticToxic => "Oral 180 mg q6h (MTC Toxicity)",
        }
    }

    /// Cycle to the next scenario.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::OralMaintenance => Self::IvLoadingPlusOral,
            Self::IvLoadingPlusOral => Self::SupratherapeuticToxic,
            Self::SupratherapeuticToxic => Self::OralMaintenance,
        }
    }

    /// Build the 48-hour dosing schedule for this scenario.
    #[must_use]
    pub fn schedule(self) -> Vec<DoseEvent> {
        match self {
            Self::OralMaintenance => (0..6)
                .map(|k| DoseEvent {
                    time_hr: f64::from(k) * 8.0,
                    amount_mg: 100.0,
                    route: DoseRoute::Oral,
                })
                .collect(),
            Self::IvLoadingPlusOral => {
                let mut events = vec![DoseEvent {
                    time_hr: 0.0,
                    amount_mg: 100.0,
                    route: DoseRoute::IvBolus,
                }];
                for k in 1..6 {
                    events.push(DoseEvent {
                        time_hr: f64::from(k) * 8.0,
                        amount_mg: 85.0,
                        route: DoseRoute::Oral,
                    });
                }
                events
            }
            Self::SupratherapeuticToxic => (0..8)
                .map(|k| DoseEvent {
                    time_hr: f64::from(k) * 6.0,
                    amount_mg: 180.0,
                    route: DoseRoute::Oral,
                })
                .collect(),
        }
    }
}

/// Recorded sample point along the 48h trajectory.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PkSample {
    pub time_hr: f64,
    pub conc: f64,
    pub effect: f64,
}

/// Simulation horizon (hours) and RK4 integration step (hours).
pub const HORIZON_HR: f64 = 48.0;
pub const RK4_DT_HR: f64 = 0.05;

/// Stateful animated PK/PD dosing simulation.
#[derive(Debug, Clone)]
pub struct PkPdSim {
    pub scenario: PkPdScenario,
    pub params: PkPdParams,
    pub schedule: Vec<DoseEvent>,
    pub next_dose_idx: usize,
    pub state: PkState,
    pub history: Vec<PkSample>,
    pub max_mass_err: f64,
    pub hold_sec: f64,
    pub steps: u64,
}

impl Default for PkPdSim {
    fn default() -> Self {
        Self::new(PkPdScenario::OralMaintenance)
    }
}

impl PkPdSim {
    /// Create a new PK/PD simulation for a dosing scenario.
    #[must_use]
    pub fn new(scenario: PkPdScenario) -> Self {
        let mut sim = Self {
            scenario,
            params: PkPdParams::default(),
            schedule: scenario.schedule(),
            next_dose_idx: 0,
            state: PkState::zero(),
            history: Vec::with_capacity(1024),
            max_mass_err: 0.0,
            hold_sec: 0.0,
            steps: 0,
        };
        sim.apply_due_doses();
        sim.record_sample();
        sim
    }

    /// Reset to `t = 0` for the current scenario.
    pub fn reset(&mut self) {
        self.schedule = self.scenario.schedule();
        self.next_dose_idx = 0;
        self.state = PkState::zero();
        self.history.clear();
        self.max_mass_err = 0.0;
        self.hold_sec = 0.0;
        self.steps = 0;
        self.apply_due_doses();
        self.record_sample();
    }

    /// Switch to the next dosing scenario and reset.
    pub fn next_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    fn apply_due_doses(&mut self) {
        while let Some(ev) = self.schedule.get(self.next_dose_idx).copied() {
            if self.state.time_hr + 1e-9 >= ev.time_hr {
                self.state.administer(ev.amount_mg, ev.route);
                self.next_dose_idx += 1;
            } else {
                break;
            }
        }
    }

    fn record_sample(&mut self) {
        let conc = self.state.concentration(&self.params);
        let effect = hill_effect(conc, &self.params);
        self.max_mass_err = self.max_mass_err.max(self.state.mass_balance_error());
        self.history.push(PkSample {
            time_hr: self.state.time_hr,
            conc,
            effect,
        });
    }

    /// Advance simulation time (mapped at 4.0 simulated hours per real second).
    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        if self.state.time_hr >= HORIZON_HR {
            self.hold_sec += dt_sec;
            if self.hold_sec >= 1.0 {
                self.reset();
            }
            return;
        }
        let target_hr = (self.state.time_hr + dt_sec * 4.0).min(HORIZON_HR);
        while self.state.time_hr < target_hr && self.state.time_hr < HORIZON_HR {
            let step_dt = RK4_DT_HR.min(HORIZON_HR - self.state.time_hr);
            rk4_step(&mut self.state, &self.params, step_dt);
            self.apply_due_doses();
            self.record_sample();
            self.steps = self.steps.saturating_add(1);
        }
    }

    /// Current plasma concentration (mg/L).
    #[must_use]
    pub fn current_conc(&self) -> f64 {
        self.state.concentration(&self.params)
    }

    /// Current Hill `E_max` effect (%).
    #[must_use]
    pub fn current_effect(&self) -> f64 {
        hill_effect(self.current_conc(), &self.params)
    }

    /// Invariant readout string.
    #[must_use]
    pub fn invariant_text(&self) -> String {
        if self.state.invariants_hold() && self.max_mass_err < 1e-9 {
            format!("C>=0 · mass err {:.1e}", self.max_mass_err)
        } else {
            "INVARIANT VIOLATION".to_string()
        }
    }

    /// Metric readout string.
    #[must_use]
    pub fn metric_text(&self) -> String {
        format!(
            "t={:.1}h · C={:.2} mg/L · E={:.0}%",
            self.state.time_hr,
            self.current_conc(),
            self.current_effect()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_scenarios_preserve_non_negativity_and_exact_mass_balance() {
        for scenario in [
            PkPdScenario::OralMaintenance,
            PkPdScenario::IvLoadingPlusOral,
            PkPdScenario::SupratherapeuticToxic,
        ] {
            let mut sim = PkPdSim::new(scenario);
            // Advance across the full 48h horizon.
            for _ in 0..240 {
                sim.step(0.05);
                assert!(sim.state.invariants_hold(), "state invariant failed");
                assert!(
                    sim.state.mass_balance_error() < 1e-9,
                    "mass balance error {} >= 1e-9",
                    sim.state.mass_balance_error()
                );
                assert!(sim.current_conc() >= 0.0);
            }
            assert!(sim.state.d_total > 0.0);
            assert!(sim.max_mass_err < 1e-9);
        }
    }

    #[test]
    fn iv_loading_immediately_enters_therapeutic_window() {
        let sim = PkPdSim::new(PkPdScenario::IvLoadingPlusOral);
        let c0 = sim.current_conc();
        assert!(c0 >= sim.params.mec && c0 <= sim.params.mtc);
    }

    #[test]
    fn supratherapeutic_regimen_breaches_mtc() {
        let mut sim = PkPdSim::new(PkPdScenario::SupratherapeuticToxic);
        let mut max_c = 0.0_f64;
        for _ in 0..240 {
            sim.step(0.05);
            max_c = max_c.max(sim.current_conc());
        }
        assert!(max_c > sim.params.mtc, "expected MTC breach, got {max_c}");
    }

    #[test]
    fn hill_effect_satisfies_bounds_and_ec50() {
        let p = PkPdParams::default();
        assert!((hill_effect(0.0, &p) - 0.0).abs() < 1e-12);
        assert!((hill_effect(p.ec50, &p) - 0.5 * p.e_max).abs() < 1e-12);
        for c in [0.1, 1.0, 2.5, 10.0, 100.0, 10_000.0] {
            let e = hill_effect(c, &p);
            assert!(e >= 0.0 && e < p.e_max, "E({c}) = {e} out of [0, E_max)");
        }
    }
}

#[cfg(test)]
mod ipw628_schedule_pins {
    use super::*;
    use DoseRoute::{IvBolus, Oral};
    use PkPdScenario::{IvLoadingPlusOral, OralMaintenance, SupratherapeuticToxic};

    fn check(events: &[DoseEvent], times: &[f64], mg: f64, route: DoseRoute) -> f64 {
        assert_eq!(events.len(), times.len());
        for (ev, time_hr) in events.iter().zip(times) {
            assert!((ev.time_hr - time_hr).abs() < 1e-9);
            assert!((ev.amount_mg - mg).abs() < 1e-9);
            assert_eq!(ev.route, route);
        }
        events.iter().map(|ev| ev.amount_mg).sum()
    }

    #[test]
    fn schedules_next_and_iv_start_match_hand_trace() {
        let oral = OralMaintenance.schedule();
        let sum = check(&oral, &[0.0, 8.0, 16.0, 24.0, 32.0, 40.0], 100.0, Oral);
        assert!((sum - 600.0).abs() < 1e-9);
        let iv = IvLoadingPlusOral.schedule();
        let bolus = check(&iv[..1], &[0.0], 100.0, IvBolus);
        let doses = check(&iv[1..], &[8.0, 16.0, 24.0, 32.0, 40.0], 85.0, Oral);
        assert!((bolus + doses - 525.0).abs() < 1e-9);
        let tox = SupratherapeuticToxic.schedule();
        let times = [0.0, 6.0, 12.0, 18.0, 24.0, 30.0, 36.0, 42.0];
        let sum = check(&tox, &times, 180.0, Oral);
        assert!((sum - 1440.0).abs() < 1e-9);
        assert_eq!(OralMaintenance.next(), IvLoadingPlusOral);
        assert_eq!(IvLoadingPlusOral.next(), SupratherapeuticToxic);
        assert_eq!(SupratherapeuticToxic.next(), OralMaintenance);
        let sim = PkPdSim::new(IvLoadingPlusOral);
        assert!((sim.state.a_central - 100.0).abs() < 1e-9);
        assert!(sim.state.a_gut.abs() < 1e-9);
        assert!((sim.state.d_total - 100.0).abs() < 1e-9);
        assert!((sim.current_conc() - 5.0).abs() < 1e-9);
        assert!((sim.current_effect() - 80.0).abs() < 1e-9);
        assert_eq!((sim.next_dose_idx, sim.history.len()), (1, 1));
    }
}
