//! Krebs / TCA Cycle Metabolic Flux ODE (`krebs_cycle`).
//!
//! Educational in-silico model adapted from Cortassa et al. (2003), *Biophysical
//! Journal* 84:2734-2755, integrating the 8 TCA cycle intermediates alongside
//! conserved mitochondrial pyridine (`NAD+`/`NADH`), flavin (`FAD`/`FADH2`), and
//! adenine (`ATP`/`ADP`) pools via 4th-order Runge-Kutta.

/// Total conserved pyridine nucleotide pool `NAD+ + NADH` (mM).
pub const C_NAD: f64 = 1.50;
/// Total conserved flavin nucleotide pool `FAD + FADH2` (mM).
pub const C_FAD: f64 = 0.50;
/// Total conserved adenine nucleotide pool `ATP + ADP` (mM).
pub const C_ADENINE: f64 = 4.00;
/// Fixed ring buffer length for real-time NADH/ATP/flux waveform history.
pub const HISTORY_LEN: usize = 96;

/// Physiological scenario toggled via `button[data-sim-scenario]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KrebsScenario {
    /// Resting cardiac workload (`Ca2+ = 0.2 uM`, normal O2, low `ATPase` load).
    BasalRest = 0,
    /// High workload (`Ca2+ = 1.2 uM` stimulating IDH/KGDH + high ATP hydrolysis).
    HighWorkload = 1,
    /// Severe hypoxia (Complex IV O2 factor = 0.12 -> NADH accumulation, ATP drop).
    Hypoxia = 2,
}

impl KrebsScenario {
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::BasalRest => Self::HighWorkload,
            Self::HighWorkload => Self::Hypoxia,
            Self::Hypoxia => Self::BasalRest,
        }
    }

    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::BasalRest => "Basal Rest",
            Self::HighWorkload => "High Workload (+Ca2+)",
            Self::Hypoxia => "Hypoxia (Low O2)",
        }
    }

    #[must_use]
    const fn params(self) -> (f64, f64, f64) {
        // (ca_activation, atpase_demand, o2_respiration_factor)
        match self {
            Self::BasalRest => (1.0, 1.05, 1.0),
            Self::HighWorkload => (2.35, 2.25, 1.0),
            Self::Hypoxia => (1.10, 1.15, 0.14),
        }
    }
}

/// Complete ODE state vector: 8 TCA intermediates + 6 explicit cofactor pools (mM).
#[derive(Clone, Copy, Debug)]
pub struct KrebsState {
    pub cit: f64,
    pub isoc: f64,
    pub akg: f64,
    pub scoa: f64,
    pub suc: f64,
    pub fum: f64,
    pub mal: f64,
    pub oaa: f64,
    pub nad: f64,
    pub nadh: f64,
    pub fad: f64,
    pub fadh2: f64,
    pub adp: f64,
    pub atp: f64,
}

impl KrebsState {
    #[must_use]
    pub const fn initial() -> Self {
        Self {
            cit: 0.42,
            isoc: 0.18,
            akg: 0.24,
            scoa: 0.16,
            suc: 0.28,
            fum: 0.14,
            mal: 0.36,
            oaa: 0.12,
            nad: 0.90,
            nadh: 0.60,
            fad: 0.36,
            fadh2: 0.14,
            adp: 0.90,
            atp: 3.10,
        }
    }

    #[must_use]
    pub fn to_array(self) -> [f64; 14] {
        [
            self.cit, self.isoc, self.akg, self.scoa, self.suc, self.fum, self.mal, self.oaa,
            self.nad, self.nadh, self.fad, self.fadh2, self.adp, self.atp,
        ]
    }

    #[must_use]
    pub const fn from_array(a: [f64; 14]) -> Self {
        Self {
            cit: a[0],
            isoc: a[1],
            akg: a[2],
            scoa: a[3],
            suc: a[4],
            fum: a[5],
            mal: a[6],
            oaa: a[7],
            nad: a[8],
            nadh: a[9],
            fad: a[10],
            fadh2: a[11],
            adp: a[12],
            atp: a[13],
        }
    }

    /// Total TCA carbon-backbone pool concentration (mM).
    #[must_use]
    pub fn tca_backbone_sum(&self) -> f64 {
        self.cit + self.isoc + self.akg + self.scoa + self.suc + self.fum + self.mal + self.oaa
    }

    /// Maximum absolute conservation error across TCA backbone, NAD, FAD, and ATP pools.
    #[must_use]
    pub fn pool_conservation_error(&self, initial_tca_sum: f64) -> f64 {
        let err_backbone = (self.tca_backbone_sum() - initial_tca_sum).abs();
        let err_pyridine = ((self.nad + self.nadh) - C_NAD).abs();
        let err_flavin = ((self.fad + self.fadh2) - C_FAD).abs();
        let err_adenine = ((self.adp + self.atp) - C_ADENINE).abs();
        err_backbone
            .max(err_pyridine)
            .max(err_flavin)
            .max(err_adenine)
    }

    /// All 14 species are finite and strictly non-negative.
    #[must_use]
    pub fn all_finite_non_negative(&self) -> bool {
        self.to_array().iter().all(|v| v.is_finite() && *v >= 0.0)
    }
}

/// Instantaneous enzymatic reaction fluxes (mM/s) around the 8-step Krebs cycle.
#[derive(Clone, Copy, Debug, Default)]
pub struct KrebsFluxes {
    pub v_cs: f64,
    pub v_aco: f64,
    pub v_idh: f64,
    pub v_kgdh: f64,
    pub v_sl: f64,
    pub v_sdh: f64,
    pub v_fh: f64,
    pub v_mdh: f64,
    pub v_resp_nadh: f64,
    pub v_resp_fadh2: f64,
    pub v_atpase: f64,
}

impl KrebsFluxes {
    /// Return normalized 8-step cycle fluxes in ring order for visualization.
    #[must_use]
    pub const fn ring_array(&self) -> [f64; 8] {
        [
            self.v_cs,
            self.v_aco,
            self.v_idh,
            self.v_kgdh,
            self.v_sl,
            self.v_sdh,
            self.v_fh,
            self.v_mdh,
        ]
    }
}

/// Pure-Rust Cortassa et al. (2003) Krebs cycle simulator.
pub struct KrebsSim {
    scenario: KrebsScenario,
    pub state: KrebsState,
    pub fluxes: KrebsFluxes,
    initial_tca_sum: f64,
    pub max_pool_err: f64,
    pub history_nadh: [f32; HISTORY_LEN],
    pub history_atp: [f32; HISTORY_LEN],
    pub history_head: usize,
    pub anim_phase: f64,
    steps: u64,
}

impl KrebsSim {
    #[must_use]
    pub fn new(scenario: KrebsScenario) -> Self {
        let state = KrebsState::initial();
        let initial_tca_sum = state.tca_backbone_sum();
        let fluxes = compute_fluxes(state, scenario);
        let mut sim = Self {
            scenario,
            state,
            fluxes,
            initial_tca_sum,
            max_pool_err: 0.0,
            history_nadh: [(state.nadh / C_NAD) as f32; HISTORY_LEN],
            history_atp: [(state.atp / C_ADENINE) as f32; HISTORY_LEN],
            history_head: 0,
            anim_phase: 0.0,
            steps: 0,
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
    }

    #[must_use]
    pub const fn scenario(&self) -> KrebsScenario {
        self.scenario
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub fn current_tca_flux(&self) -> f64 {
        self.fluxes.v_idh
    }

    #[must_use]
    pub fn conservation_error(&self) -> f64 {
        self.state.pool_conservation_error(self.initial_tca_sum)
    }

    /// Inject a pool-conserving transient ATP hydrolysis pulse (`ATP -> ADP`) on canvas interaction.
    pub fn pulse_workload(&mut self) {
        let delta = (self.state.atp * 0.05).min(0.08);
        self.state.atp -= delta;
        self.state.adp += delta;
        self.fluxes = compute_fluxes(self.state, self.scenario);
        self.anim_phase += 0.25;
    }

    fn record_history(&mut self) {
        self.history_nadh[self.history_head] = (self.state.nadh / C_NAD).clamp(0.0, 1.0) as f32;
        self.history_atp[self.history_head] = (self.state.atp / C_ADENINE).clamp(0.0, 1.0) as f32;
        self.history_head = (self.history_head + 1) % HISTORY_LEN;
    }

    /// Advance Cortassa TCA + `OxPhos` ODEs by `dt_sec` using 4th-order Runge-Kutta.
    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let total_dt = dt_sec.clamp(0.002, 0.05) * 1.5;
        let substeps = 4;
        let h = total_dt / f64::from(substeps);
        for _ in 0..substeps {
            self.rk4_substep(h);
        }
        self.fluxes = compute_fluxes(self.state, self.scenario);
        self.max_pool_err = self
            .max_pool_err
            .max(self.state.pool_conservation_error(self.initial_tca_sum));
        self.anim_phase = (self.anim_phase + total_dt * (0.6 + self.fluxes.v_idh))
            % (2.0 * core::f64::consts::PI * 16.0);
        self.steps = self.steps.saturating_add(1);
        if self.steps.is_multiple_of(2) {
            self.record_history();
        }
    }

    fn rk4_substep(&mut self, h: f64) {
        let y0 = self.state.to_array();
        let k1 = derivatives(y0, self.scenario);
        let k2 = derivatives(add_scaled(y0, k1, 0.5 * h), self.scenario);
        let k3 = derivatives(add_scaled(y0, k2, 0.5 * h), self.scenario);
        let k4 = derivatives(add_scaled(y0, k3, h), self.scenario);

        let mut next = [0.0_f64; 14];
        let w = h / 6.0;
        for i in 0..14 {
            next[i] = y0[i] + w * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]);
        }
        let candidate = KrebsState::from_array(next);
        if candidate.all_finite_non_negative() {
            self.state = candidate;
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!(
            "{} · pool err {:.1e}",
            self.scenario.label(),
            self.conservation_error()
        )
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "J_TCA {:.2} · NADH {:.2} · FADH2 {:.2} · ATP {:.2} mM",
            self.current_tca_flux(),
            self.state.nadh,
            self.state.fadh2,
            self.state.atp
        )
    }
}

fn add_scaled(a: [f64; 14], b: [f64; 14], s: f64) -> [f64; 14] {
    let mut out = [0.0_f64; 14];
    for i in 0..14 {
        out[i] = a[i] + b[i] * s;
    }
    out
}

fn sat(c: f64, km: f64) -> f64 {
    let cp = c.max(0.0);
    cp / (km + cp)
}

fn compute_fluxes(s: KrebsState, scenario: KrebsScenario) -> KrebsFluxes {
    let (ca_act, atpase_max, o2_fac) = scenario.params();
    let v_cs = 0.85 * sat(s.oaa, 0.08) * 0.78;
    let v_aco = 1.65 * s.cit - 0.85 * s.isoc;
    let adp_stim = 1.0 + 1.4 * sat(s.adp, 0.55);
    let flux_isoc = 0.52 * ca_act * adp_stim * sat(s.isoc, 0.14) * sat(s.nad, 0.25);
    let v_kgdh = 0.68 * ca_act * sat(s.akg, 0.15) * sat(s.nad, 0.25);
    let v_sl = 0.92 * sat(s.scoa, 0.10) * sat(s.adp, 0.20);
    let flux_succ = 0.78 * sat(s.suc, 0.16) * sat(s.fad, 0.12);
    let v_fh = 1.85 * s.fum - 0.90 * s.mal;
    let flux_mal = 0.88 * sat(s.mal, 0.22) * sat(s.nad, 0.25);

    let v_resp_nadh = 1.45 * o2_fac * sat(s.nadh, 0.22) * sat(s.adp, 0.25);
    let v_resp_fadh2 = 0.85 * o2_fac * sat(s.fadh2, 0.08) * sat(s.adp, 0.25);
    let v_atpase = atpase_max * sat(s.atp, 0.45);

    KrebsFluxes {
        v_cs,
        v_aco,
        v_idh: flux_isoc,
        v_kgdh,
        v_sl,
        v_sdh: flux_succ,
        v_fh,
        v_mdh: flux_mal,
        v_resp_nadh,
        v_resp_fadh2,
        v_atpase,
    }
}

fn derivatives(y: [f64; 14], scenario: KrebsScenario) -> [f64; 14] {
    let s = KrebsState::from_array(y);
    let f = compute_fluxes(s, scenario);

    let d_cit = f.v_cs - f.v_aco;
    let d_isoc = f.v_aco - f.v_idh;
    let d_akg = f.v_idh - f.v_kgdh;
    let d_scoa = f.v_kgdh - f.v_sl;
    let d_suc = f.v_sl - f.v_sdh;
    let d_fum = f.v_sdh - f.v_fh;
    let d_mal = f.v_fh - f.v_mdh;
    let d_oaa = f.v_mdh - f.v_cs;

    let net_nadh = f.v_idh + f.v_kgdh + f.v_mdh - f.v_resp_nadh;
    let net_fadh2 = f.v_sdh - f.v_resp_fadh2;
    let net_atp = f.v_sl + 2.5 * f.v_resp_nadh + 1.5 * f.v_resp_fadh2 - f.v_atpase;

    [
        d_cit, d_isoc, d_akg, d_scoa, d_suc, d_fum, d_mal, d_oaa, -net_nadh, net_nadh, -net_fadh2,
        net_fadh2, -net_atp, net_atp,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn krebs_conserves_all_four_pools_to_1e12_across_all_scenarios() {
        for scenario in [
            KrebsScenario::BasalRest,
            KrebsScenario::HighWorkload,
            KrebsScenario::Hypoxia,
        ] {
            let mut sim = KrebsSim::new(scenario);
            for _ in 0..300 {
                sim.step(0.03);
                assert!(sim.state.all_finite_non_negative());
                let err = sim.conservation_error();
                assert!(err < 1e-12, "pool conservation error {err} in {scenario:?}");
            }
            assert!(sim.max_pool_err < 1e-12);
        }
    }

    #[test]
    fn workload_raises_flux_and_hypoxia_accumulates_nadh() {
        let mut basal = KrebsSim::new(KrebsScenario::BasalRest);
        let mut work = KrebsSim::new(KrebsScenario::HighWorkload);
        let mut hypoxia = KrebsSim::new(KrebsScenario::Hypoxia);

        for _ in 0..400 {
            basal.step(0.03);
            work.step(0.03);
            hypoxia.step(0.03);
        }

        assert!(
            work.current_tca_flux() > basal.current_tca_flux(),
            "HighWorkload flux ({}) must exceed BasalRest ({})",
            work.current_tca_flux(),
            basal.current_tca_flux()
        );
        assert!(
            hypoxia.state.nadh > basal.state.nadh,
            "Hypoxia NADH ({}) must accumulate above BasalRest ({})",
            hypoxia.state.nadh,
            basal.state.nadh
        );
        assert!(
            hypoxia.state.atp < basal.state.atp,
            "Hypoxia ATP ({}) must drop below BasalRest ({})",
            hypoxia.state.atp,
            basal.state.atp
        );

        basal.step(f64::NAN);
        basal.pulse_workload();
        assert_eq!(basal.fluxes.ring_array().len(), 8);
        basal.cycle_scenario();
        assert_eq!(basal.scenario(), KrebsScenario::HighWorkload);
        basal.cycle_scenario();
        assert_eq!(basal.scenario(), KrebsScenario::Hypoxia);
        basal.cycle_scenario();
        assert_eq!(basal.scenario(), KrebsScenario::BasalRest);
        basal.reset();
        assert_eq!(basal.steps(), 0);
    }
}

#[cfg(test)]
mod pulse_and_pool_error_pins {
    use super::*;
    const TOL: f64 = 1e-9;

    #[test]
    fn pool_error_is_max_over_four_pools() {
        let base = KrebsState::initial();
        let tca = 1.90;
        // Backbone 0.01, pyridine 0.03, flavin 0.02, adenine 0.005: max is 0.03.
        let mut s = base;
        s.cit += 0.01;
        s.nadh += 0.03;
        s.fad -= 0.02;
        s.atp += 0.005;
        assert!((s.pool_conservation_error(tca) - 0.03).abs() < TOL);

        // Backbone 0.25 dominates adenine 0.04.
        let mut b = base;
        b.suc += 0.25;
        b.adp -= 0.04;
        assert!((b.pool_conservation_error(tca) - 0.25).abs() < TOL);
    }

    #[test]
    fn pulse_caps_at_0_08_and_is_proportional_below() {
        // Initial ATP 3.10: 0.05 * 3.10 = 0.155, capped to 0.08.
        let mut capped = KrebsSim::new(KrebsScenario::BasalRest);
        capped.pulse_workload();
        assert!((capped.state.atp - 3.02).abs() < TOL);
        assert!((capped.state.adp - 0.98).abs() < TOL);
        assert!((capped.anim_phase - 0.25).abs() < TOL);
        assert!(capped.conservation_error() < TOL);

        // ATP 1.52: 0.05 * 1.52 = 0.076, just under the cap.
        let mut below = KrebsSim::new(KrebsScenario::BasalRest);
        below.state.atp = 1.52;
        below.pulse_workload();
        assert!((below.state.atp - 1.444).abs() < TOL);
        assert!((below.state.adp - 0.976).abs() < TOL);

        // ATP 1.68: 0.05 * 1.68 = 0.084, just over the cap, so 0.08.
        let mut above = KrebsSim::new(KrebsScenario::BasalRest);
        above.state.atp = 1.68;
        above.pulse_workload();
        assert!((above.state.atp - 1.60).abs() < TOL);
        assert!((above.state.adp - 0.98).abs() < TOL);
    }
}

#[cfg(test)]
mod ring_order_and_history_cadence_pins {
    use super::*;
    const F32_TOL: f64 = 1e-6;

    #[test]
    fn ring_array_returns_cycle_fluxes_in_ring_order() {
        let fluxes = KrebsFluxes {
            v_cs: 0.1,
            v_aco: 0.2,
            v_idh: 0.3,
            v_kgdh: 0.4,
            v_sl: 0.5,
            v_sdh: 0.6,
            v_fh: 0.7,
            v_mdh: 0.8,
            ..KrebsFluxes::default()
        };
        assert_eq!(
            fluxes.ring_array(),
            [0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8]
        );
    }

    #[test]
    fn state_array_round_trips_in_declared_field_order() {
        let ramp = [
            0.1, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0, 1.1, 1.2, 1.3, 1.4,
        ];
        let state = KrebsState::from_array(ramp);
        assert_eq!(state.cit, 0.1);
        assert_eq!(state.oaa, 0.8);
        assert_eq!(state.nadh, 1.0);
        assert_eq!(state.atp, 1.4);
        assert_eq!(state.to_array(), ramp);
    }

    #[test]
    fn history_head_advances_only_on_every_second_step() {
        let mut sim = KrebsSim::new(KrebsScenario::BasalRest);
        assert_eq!(sim.history_head, 1);
        // new() writes slot 0: NADH 0.60 / 1.50 = 0.40.
        assert!((f64::from(sim.history_nadh[0]) - 0.4).abs() < F32_TOL);
        sim.step(0.03);
        assert_eq!(sim.history_head, 1);
        sim.step(0.03);
        assert_eq!(sim.history_head, 2);
    }
}
