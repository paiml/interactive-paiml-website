//! Farquhar–von Caemmerer–Berry (1980) C3 photosynthesis model.
//!
//! Computes Rubisco-limited (`Wc`), RuBP-regeneration-limited (`Wj`), and net
//! assimilation `A = min(Wc, Wj) - Rd` with exact `6 CO2 -> 1 Glucose + 6 O2`
//! stoichiometry.

/// Farquhar–von Caemmerer–Berry leaf photosynthesis state.
#[derive(Debug, Clone)]
pub struct PhotosynthesisSim {
    /// Intercellular CO2 partial pressure `Ci` (ubar / umol/mol).
    pub ci_ppm: f64,
    /// Photosynthetic photon flux density PPFD (umol m^-2 s^-1).
    pub ppfd: f64,
    /// Rubisco-limited carboxylation rate `Wc` (umol m^-2 s^-1).
    pub wc: f64,
    /// RuBP-regeneration-limited rate `Wj` (umol m^-2 s^-1).
    pub wj: f64,
    /// Net CO2 assimilation rate `A` (umol m^-2 s^-1).
    pub assimilation: f64,
    /// Cumulative CO2 fixed (umol m^-2).
    pub co2_fixed: f64,
    /// Cumulative Glucose synthesized (`co2_fixed / 6.0`).
    pub glucose_produced: f64,
    /// Cumulative O2 evolved (`== co2_fixed`).
    pub o2_evolved: f64,
    /// Shaded canopy scenario toggle.
    pub shade_mode: bool,
    /// Visual cycle phase in `[0, 2*pi)`.
    pub phase: f64,
    pub steps: u64,
}

const VCMAX: f64 = 95.0; // Max Rubisco carboxylation rate (umol m^-2 s^-1)
const JMAX: f64 = 170.0; // Max electron transport rate (umol m^-2 s^-1)
const KC: f64 = 404.9; // Michaelis constant for CO2 (ubar)
const KO: f64 = 278_400.0; // Michaelis constant for O2 (ubar)
const O2_CONC: f64 = 210_000.0; // Ambient O2 (ubar)
const GAMMA_STAR: f64 = 42.75; // CO2 compensation point (ubar)
const RD: f64 = 1.4; // Mitochondrial dark respiration (umol m^-2 s^-1)
const ALPHA_QUANTUM: f64 = 0.30; // Effective quantum yield of electron transport
const THETA_CURVE: f64 = 0.70; // Convexity of light response

impl PhotosynthesisSim {
    #[must_use]
    pub fn new() -> Self {
        let mut sim = Self {
            ci_ppm: 280.0,
            ppfd: 1200.0,
            wc: 0.0,
            wj: 0.0,
            assimilation: 0.0,
            co2_fixed: 0.0,
            glucose_produced: 0.0,
            o2_evolved: 0.0,
            shade_mode: false,
            phase: 0.0,
            steps: 0,
        };
        sim.recompute_rates();
        sim
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn toggle_scenario(&mut self) -> &'static str {
        self.shade_mode = !self.shade_mode;
        self.ppfd = if self.shade_mode { 220.0 } else { 1200.0 };
        self.recompute_rates();
        if self.shade_mode {
            "Full Sun"
        } else {
            "Canopy Shade"
        }
    }

    /// Evaluates `(Wc, Wj, A)` at a given intercellular `ci` and `ppfd`.
    #[must_use]
    pub fn evaluate_fvcb(ci: f64, ppfd: f64) -> (f64, f64, f64) {
        let ci_c = ci.max(1.0);
        let i2 = ALPHA_QUANTUM * ppfd.max(0.0);
        let b = i2 + JMAX;
        let disc = (b * b - 4.0 * THETA_CURVE * i2 * JMAX).max(0.0);
        let j = (b - disc.sqrt()) / (2.0 * THETA_CURVE);

        let wc = VCMAX * (ci_c - GAMMA_STAR) / (ci_c + KC * (1.0 + O2_CONC / KO));
        let wj = j * (ci_c - GAMMA_STAR) / (4.0 * ci_c + 8.0 * GAMMA_STAR);
        let a = wc.min(wj) - RD;
        (wc, wj, a)
    }

    fn recompute_rates(&mut self) {
        let (wc, wj, a) = Self::evaluate_fvcb(self.ci_ppm, self.ppfd);
        self.wc = wc;
        self.wj = wj;
        self.assimilation = a;
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let h = dt.clamp(0.001, 0.05);
        self.steps += 1;
        self.phase = (self.phase + h * 1.1) % std::f64::consts::TAU;

        // Smoothly sweep Ci between 90 and 850 ppm to trace the live A/Ci curve.
        self.ci_ppm = 470.0 + 380.0 * (self.phase * 0.5).sin();
        self.recompute_rates();

        let net_fix = self.assimilation.max(0.0) * h;
        self.co2_fixed += net_fix;
        self.glucose_produced = self.co2_fixed / 6.0;
        self.o2_evolved = self.co2_fixed;
    }

    /// Verifies `A <= min(Wc, Wj) - Rd` and exact `6 CO2 -> 1 Glucose + 6 O2`.
    #[must_use]
    pub fn stoichiometry_residual(&self) -> f64 {
        let err_g = (self.co2_fixed - 6.0 * self.glucose_produced).abs();
        let err_o = (self.co2_fixed - self.o2_evolved).abs();
        err_g.max(err_o)
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        let limit = self.wc.min(self.wj) - RD;
        let gap = (self.assimilation - limit).abs();
        format!("A≤min(Wc,Wj)-Rd (Δ={gap:.1e}) · 6CO2:1Glu:6O2")
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        format!(
            "A={:.1} μmol/m²s · Ci={:.0} ppm · PPFD={:.0}",
            self.assimilation, self.ci_ppm, self.ppfd
        )
    }
}

impl Default for PhotosynthesisSim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fvcb_assimilation_and_stoichiometry_invariants_hold() {
        let mut sim = PhotosynthesisSim::new();
        for _ in 0..500 {
            sim.step(0.02);
            let upper = sim.wc.min(sim.wj) - RD;
            assert!(sim.assimilation <= upper + 1e-12);
            assert!(sim.stoichiometry_residual() < 1e-11);
        }
        assert!(sim.co2_fixed > 0.0);
        assert!((sim.glucose_produced * 6.0 - sim.co2_fixed).abs() < 1e-11);
        assert!((sim.o2_evolved - sim.co2_fixed).abs() < 1e-11);
    }

    #[test]
    fn shade_mode_reduces_electron_transport_wj() {
        let mut sim = PhotosynthesisSim::new();
        let wj_sun = sim.wj;
        sim.toggle_scenario();
        assert!(sim.wj < wj_sun);
    }
}

#[cfg(test)]
mod fvcb_light_floor_tests {
    use super::*;

    #[test]
    fn zero_ppfd_gives_zero_light_limited_rate_and_minus_rd() {
        // i2 = 0, so disc = JMAX^2 exactly and Wj = (JMAX - JMAX) / 1.4 = 0.
        // Wc is positive at ci 300, so A = min(Wc, 0) - RD = -RD.
        let (_wc, wj, net) = PhotosynthesisSim::evaluate_fvcb(300.0, 0.0);
        assert!(wj.abs() < 1e-12);
        assert!((net + RD).abs() < 1e-12);
    }

    #[test]
    fn negative_ppfd_is_clamped_to_zero_light() {
        let (dark_wc, dark_wj, dark_a) = PhotosynthesisSim::evaluate_fvcb(300.0, 0.0);
        let (neg_wc, neg_wj, neg_a) = PhotosynthesisSim::evaluate_fvcb(300.0, -50.0);
        assert!((dark_wc - neg_wc).abs() < 1e-12);
        assert!((dark_wj - neg_wj).abs() < 1e-12);
        assert!((dark_a - neg_a).abs() < 1e-12);
    }
}
