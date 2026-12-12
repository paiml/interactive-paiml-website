//! Michaelis-Menten and Lineweaver-Burk enzyme kinetics.
//!
//! Models saturation curves (Michaelis & Menten 1913) and double-reciprocal
//! linearization (Lineweaver & Burk 1934) under competitive vs. non-competitive
//! inhibition.

/// Enzyme inhibition mechanism.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InhibitorMode {
    /// Inhibitor competes for the active site: `Km_app = Km * (1 + [I]/Ki)`, `Vmax_app = Vmax`.
    Competitive,
    /// Inhibitor binds allosterically: `Vmax_app = Vmax / (1 + [I]/Ki)`, `Km_app = Km`.
    NonCompetitive,
}

impl InhibitorMode {
    /// Human-readable label for canvas header and UI.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Competitive => "Competitive Inhibition (Km' = Km(1+I/Ki))",
            Self::NonCompetitive => "Non-Competitive Inhibition (Vmax' = Vmax/(1+I/Ki))",
        }
    }

    /// Toggle between competitive and non-competitive inhibition.
    #[must_use]
    pub const fn toggle(self) -> Self {
        match self {
            Self::Competitive => Self::NonCompetitive,
            Self::NonCompetitive => Self::Competitive,
        }
    }
}

/// Kinetic parameters of the enzyme-substrate-inhibitor system.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EnzymeParams {
    /// Maximum uninhibited reaction velocity (uM/s).
    pub v_max: f64,
    /// Michaelis constant (uM).
    pub km: f64,
    /// Inhibitor dissociation constant (uM).
    pub ki: f64,
}

impl Default for EnzymeParams {
    fn default() -> Self {
        Self {
            v_max: 100.0,
            km: 10.0,
            ki: 5.0,
        }
    }
}

impl EnzymeParams {
    /// Inhibition factor `alpha = 1 + [I]/Ki`.
    #[must_use]
    pub fn alpha(&self, inhibitor_conc: f64) -> f64 {
        if !inhibitor_conc.is_finite()
            || inhibitor_conc <= 0.0
            || !self.ki.is_finite()
            || self.ki <= 0.0
        {
            return 1.0;
        }
        1.0 + inhibitor_conc / self.ki
    }

    /// Apparent `Km` under the selected inhibition mechanism.
    #[must_use]
    pub fn km_apparent(&self, inhibitor_conc: f64, mode: InhibitorMode) -> f64 {
        match mode {
            InhibitorMode::Competitive => self.km * self.alpha(inhibitor_conc),
            InhibitorMode::NonCompetitive => self.km,
        }
    }

    /// Apparent `Vmax` under the selected inhibition mechanism.
    #[must_use]
    pub fn vmax_apparent(&self, inhibitor_conc: f64, mode: InhibitorMode) -> f64 {
        match mode {
            InhibitorMode::Competitive => self.v_max,
            InhibitorMode::NonCompetitive => self.v_max / self.alpha(inhibitor_conc),
        }
    }

    /// Uninhibited Michaelis-Menten velocity `v([S]) = Vmax * [S] / (Km + [S])`.
    #[must_use]
    pub fn velocity_uninhibited(&self, substrate_s: f64) -> f64 {
        michaelis_menten(substrate_s, self.v_max, self.km)
    }

    /// Inhibited Michaelis-Menten velocity `v([S])`.
    #[must_use]
    pub fn velocity_inhibited(
        &self,
        substrate_s: f64,
        inhibitor_conc: f64,
        mode: InhibitorMode,
    ) -> f64 {
        let vmax_app = self.vmax_apparent(inhibitor_conc, mode);
        let km_app = self.km_apparent(inhibitor_conc, mode);
        michaelis_menten(substrate_s, vmax_app, km_app)
    }

    /// Lineweaver-Burk reciprocal velocity `1/v = (Km'/Vmax')*(1/[S]) + 1/Vmax'`.
    #[must_use]
    pub fn lineweaver_burk(&self, inv_s: f64, inhibitor_conc: f64, mode: InhibitorMode) -> f64 {
        let vmax_app = self.vmax_apparent(inhibitor_conc, mode);
        let km_app = self.km_apparent(inhibitor_conc, mode);
        if !inv_s.is_finite() || !vmax_app.is_finite() || vmax_app <= 0.0 {
            return 0.0;
        }
        (km_app / vmax_app) * inv_s + (1.0 / vmax_app)
    }
}

/// Core Michaelis-Menten equation: `0 <= v([S]) < Vmax` for finite `[S] >= 0`, `Km > 0`.
#[must_use]
pub fn michaelis_menten(substrate_s: f64, v_max: f64, km: f64) -> f64 {
    if !substrate_s.is_finite()
        || substrate_s <= 0.0
        || !v_max.is_finite()
        || v_max <= 0.0
        || !km.is_finite()
        || km <= 0.0
    {
        return 0.0;
    }
    (v_max * substrate_s) / (km + substrate_s)
}

/// Maximum substrate concentration plotted on the `[S]` axis (uM).
pub const MAX_SUBSTRATE_UM: f64 = 120.0;

/// Stateful animated enzyme kinetics simulation.
#[derive(Debug, Clone)]
pub struct EnzymeSim {
    pub mode: InhibitorMode,
    pub params: EnzymeParams,
    pub anim_time: f64,
    pub steps: u64,
}

impl Default for EnzymeSim {
    fn default() -> Self {
        Self::new(InhibitorMode::Competitive)
    }
}

impl EnzymeSim {
    /// Construct a new enzyme kinetics simulation.
    #[must_use]
    pub fn new(mode: InhibitorMode) -> Self {
        Self {
            mode,
            params: EnzymeParams::default(),
            anim_time: 0.0,
            steps: 0,
        }
    }

    /// Reset animation phase.
    pub fn reset(&mut self) {
        self.anim_time = 0.0;
        self.steps = 0;
    }

    /// Toggle competitive vs. non-competitive inhibitor mode.
    pub fn next_scenario(&mut self) {
        self.mode = self.mode.toggle();
        self.reset();
    }

    /// Advance animation clock.
    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.anim_time = (self.anim_time + dt_sec) % (2.0 * core::f64::consts::PI * 20.0);
        self.steps = self.steps.saturating_add(1);
    }

    /// Current animated `[I]/Ki` ratio smoothly oscillating in `[0.25, 3.0]`.
    #[must_use]
    pub fn inhibitor_ratio(&self) -> f64 {
        let wave = 0.5 - 0.5 * (self.anim_time * 0.65).cos();
        0.25 + 2.75 * wave
    }

    /// Current inhibitor concentration `[I] = ([I]/Ki) * Ki`.
    #[must_use]
    pub fn inhibitor_conc(&self) -> f64 {
        self.inhibitor_ratio() * self.params.ki
    }

    /// Current animated substrate probe `[S]` sweeping across `[4, 100]` uM.
    #[must_use]
    pub fn probe_substrate(&self) -> f64 {
        let wave = 0.5 - 0.5 * (self.anim_time * 0.42).cos();
        4.0 + 96.0 * wave
    }

    /// Verify live invariants: `0 <= v < Vmax` and exact `Km_app` / `Vmax_app` identities.
    #[must_use]
    pub fn invariants_hold(&self) -> bool {
        let inh = self.inhibitor_conc();
        let s = self.probe_substrate();
        let v0 = self.params.velocity_uninhibited(s);
        let vi = self.params.velocity_inhibited(s, inh, self.mode);
        let bounded = v0 >= 0.0 && v0 < self.params.v_max && vi >= 0.0 && vi < self.params.v_max;
        let km_app = self.params.km_apparent(inh, self.mode);
        let vmax_app = self.params.vmax_apparent(inh, self.mode);
        let alpha = 1.0 + inh / self.params.ki;
        let (expected_km, expected_vmax) = match self.mode {
            InhibitorMode::Competitive => (self.params.km * alpha, self.params.v_max),
            InhibitorMode::NonCompetitive => (self.params.km, self.params.v_max / alpha),
        };
        bounded && (km_app - expected_km).abs() < 1e-9 && (vmax_app - expected_vmax).abs() < 1e-9
    }

    /// Invariant readout string.
    #[must_use]
    pub fn invariant_text(&self) -> String {
        if self.invariants_hold() {
            match self.mode {
                InhibitorMode::Competitive => "0<=v<Vmax · Km'=Km(1+I/Ki)".to_string(),
                InhibitorMode::NonCompetitive => "0<=v<Vmax · Vmax'=Vmax/(1+I/Ki)".to_string(),
            }
        } else {
            "INVARIANT VIOLATION".to_string()
        }
    }

    /// Metric readout string.
    #[must_use]
    pub fn metric_text(&self) -> String {
        let inh = self.inhibitor_conc();
        let ratio = self.inhibitor_ratio();
        let km_app = self.params.km_apparent(inh, self.mode);
        let vmax_app = self.params.vmax_apparent(inh, self.mode);
        format!("I/Ki={ratio:.2} · Km'={km_app:.1} uM · Vmax'={vmax_app:.0}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn velocity_is_bounded_between_zero_and_vmax() {
        let p = EnzymeParams::default();
        assert!((p.velocity_uninhibited(0.0) - 0.0).abs() < 1e-12);
        for s in [0.01, 1.0, 10.0, 50.0, 1_000.0, 100_000.0] {
            let v0 = p.velocity_uninhibited(s);
            assert!(v0 >= 0.0 && v0 < p.v_max, "v0({s})={v0} out of [0, Vmax)");
            for mode in [InhibitorMode::Competitive, InhibitorMode::NonCompetitive] {
                let vi = p.velocity_inhibited(s, 15.0, mode);
                assert!(vi >= 0.0 && vi < p.v_max, "vi({s})={vi} out of [0, Vmax)");
                assert!(vi <= v0 + 1e-12, "inhibitor must not increase velocity");
            }
        }
    }

    #[test]
    fn competitive_inhibition_exact_km_app_and_half_vmax() {
        let p = EnzymeParams::default();
        for ratio in [0.0, 0.5, 1.0, 2.5, 5.0] {
            let inh = ratio * p.ki;
            let km_app = p.km_apparent(inh, InhibitorMode::Competitive);
            let expected = p.km * (1.0 + ratio);
            assert!(
                (km_app - expected).abs() < 1e-12,
                "Km_app={km_app} != {expected}"
            );
            let vmax_app = p.vmax_apparent(inh, InhibitorMode::Competitive);
            assert!((vmax_app - p.v_max).abs() < 1e-12);
            let v_half = p.velocity_inhibited(km_app, inh, InhibitorMode::Competitive);
            assert!((v_half - 0.5 * p.v_max).abs() < 1e-12);
        }
    }

    #[test]
    fn non_competitive_inhibition_exact_vmax_app_and_fixed_km() {
        let p = EnzymeParams::default();
        for ratio in [0.0, 0.5, 1.0, 2.5, 5.0] {
            let inh = ratio * p.ki;
            let km_app = p.km_apparent(inh, InhibitorMode::NonCompetitive);
            assert!((km_app - p.km).abs() < 1e-12);
            let vmax_app = p.vmax_apparent(inh, InhibitorMode::NonCompetitive);
            let expected_vmax = p.v_max / (1.0 + ratio);
            assert!((vmax_app - expected_vmax).abs() < 1e-12);
            let v_half = p.velocity_inhibited(p.km, inh, InhibitorMode::NonCompetitive);
            assert!((v_half - 0.5 * vmax_app).abs() < 1e-12);
        }
    }

    #[test]
    fn lineweaver_burk_matches_reciprocal_velocity() {
        let p = EnzymeParams::default();
        for mode in [InhibitorMode::Competitive, InhibitorMode::NonCompetitive] {
            let inh = 10.0;
            for s in [2.0, 5.0, 10.0, 40.0, 100.0] {
                let v = p.velocity_inhibited(s, inh, mode);
                let lb = p.lineweaver_burk(1.0 / s, inh, mode);
                assert!((lb - 1.0 / v).abs() < 1e-12);
            }
        }
    }
}

#[cfg(test)]
mod guard_edges {
    use super::*;

    #[test]
    fn michaelis_menten_zero_and_negative_km_take_guard() {
        assert!(michaelis_menten(10.0, 100.0, 0.0).abs() < 1e-12);
        assert!(michaelis_menten(10.0, 100.0, -5.0).abs() < 1e-12);
    }

    #[test]
    fn michaelis_menten_small_positive_km_is_not_guarded() {
        let tiny = michaelis_menten(10.0, 100.0, 1e-9);
        assert!((tiny - 100.0).abs() < 1e-6);
        let half = michaelis_menten(10.0, 100.0, 10.0);
        assert!((half - 50.0).abs() < 1e-12);
    }

    #[test]
    fn alpha_zero_and_negative_ki_take_guard() {
        let zero = EnzymeParams {
            ki: 0.0,
            ..EnzymeParams::default()
        };
        assert!((zero.alpha(15.0) - 1.0).abs() < 1e-12);
        let negative = EnzymeParams {
            ki: -5.0,
            ..EnzymeParams::default()
        };
        assert!((negative.alpha(15.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn alpha_small_positive_ki_is_not_guarded() {
        let small = EnzymeParams {
            ki: 0.001,
            ..EnzymeParams::default()
        };
        assert!((small.alpha(0.5) - 501.0).abs() < 1e-9);
        assert!((EnzymeParams::default().alpha(15.0) - 4.0).abs() < 1e-12);
    }
}
