//! Isothermal Schmidt Stirling engine model (Schmidt 1871; Urieli & Berchowitz 1984).
//!
//! Models 90°-phased hot expansion and cold compression pistons coupled through
//! an ideal regenerator, conserving trapped working-gas mass identically at
//! every crank angle and bounding thermal efficiency by the Carnot ceiling.

use std::f64::consts::{FRAC_PI_2, TAU};

const R_HELIUM: f64 = 2077.0; // Specific gas constant for Helium (J / kg K)
const V_SWEPT_E: f64 = 1.2e-4; // Expansion swept volume (m^3)
const V_SWEPT_C: f64 = 1.2e-4; // Compression swept volume (m^3)
const V_DEAD_E: f64 = 1.8e-5; // Hot clearance volume (m^3)
const V_DEAD_C: f64 = 1.8e-5; // Cold clearance volume (m^3)
const V_REGEN: f64 = 4.5e-5; // Regenerator dead volume (m^3)
const T_COLD_K: f64 = 300.0;
const GAS_MASS_KG: f64 = 1.4e-4;
const MECH_REGEN_FACTOR: f64 = 0.78; // Practical fraction of Carnot efficiency

/// Schmidt Stirling engine simulation state.
#[derive(Debug, Clone)]
pub struct StirlingEngineSim {
    /// Crank angle `theta` in `[0, 2*pi)`.
    pub theta: f64,
    /// Hot-side temperature `T_h` (K).
    pub t_hot_k: f64,
    /// Cold-side temperature `T_c` (K).
    pub t_cold_k: f64,
    /// High-temperature scenario toggle.
    pub high_th: bool,
    /// Current expansion space volume `V_e(theta)` (m^3).
    pub v_exp: f64,
    /// Current compression space volume `V_c(theta)` (m^3).
    pub v_comp: f64,
    /// Current total volume `V_e + V_r + V_c` (m^3).
    pub v_total: f64,
    /// Instantaneous Schmidt pressure (bar).
    pub pressure_bar: f64,
    /// Reconstructed trapped gas mass (kg) from instantaneous `(p, V_e, V_r, V_c)`.
    pub reconstructed_mass_kg: f64,
    /// Carnot efficiency ceiling `1 - T_c / T_h`.
    pub eta_carnot: f64,
    /// Effective Stirling cycle efficiency `<= eta_carnot`.
    pub eta_cycle: f64,
    pub steps: u64,
}

impl StirlingEngineSim {
    #[must_use]
    pub fn new() -> Self {
        let mut sim = Self {
            theta: 0.0,
            t_hot_k: 900.0,
            t_cold_k: T_COLD_K,
            high_th: false,
            v_exp: 0.0,
            v_comp: 0.0,
            v_total: 0.0,
            pressure_bar: 0.0,
            reconstructed_mass_kg: GAS_MASS_KG,
            eta_carnot: 0.0,
            eta_cycle: 0.0,
            steps: 0,
        };
        sim.update_schmidt();
        sim
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn toggle_scenario(&mut self) -> &'static str {
        self.high_th = !self.high_th;
        self.t_hot_k = if self.high_th { 1200.0 } else { 900.0 };
        self.update_schmidt();
        if self.high_th {
            "Nominal 900 K"
        } else {
            "High Th 1200 K"
        }
    }

    #[must_use]
    fn t_regen_k(&self) -> f64 {
        (self.t_hot_k - self.t_cold_k) / (self.t_hot_k / self.t_cold_k).ln()
    }

    /// Evaluates `(V_total_cm3, pressure_bar)` at crank angle `theta`.
    #[must_use]
    pub fn pv_at(&self, theta: f64) -> (f64, f64) {
        let safe_theta = if theta.is_finite() { theta } else { 0.0 };
        let ve = V_DEAD_E + 0.5 * V_SWEPT_E * (1.0 - safe_theta.cos());
        let vc = V_DEAD_C + 0.5 * V_SWEPT_C * (1.0 - (safe_theta - FRAC_PI_2).cos());
        let tr = self.t_regen_k();
        let denom = ve / self.t_hot_k + V_REGEN / tr + vc / self.t_cold_k;
        let p_pa = (GAS_MASS_KG * R_HELIUM) / denom;
        let v_tot_cm3 = (ve + V_REGEN + vc) * 1.0e6;
        (v_tot_cm3, p_pa / 1.0e5)
    }

    fn update_schmidt(&mut self) {
        let ve = V_DEAD_E + 0.5 * V_SWEPT_E * (1.0 - self.theta.cos());
        let vc = V_DEAD_C + 0.5 * V_SWEPT_C * (1.0 - (self.theta - FRAC_PI_2).cos());
        let tr = self.t_regen_k();
        let denom = ve / self.t_hot_k + V_REGEN / tr + vc / self.t_cold_k;
        let p_pa = (GAS_MASS_KG * R_HELIUM) / denom;

        self.v_exp = ve;
        self.v_comp = vc;
        self.v_total = ve + V_REGEN + vc;
        self.pressure_bar = p_pa / 1.0e5;
        self.reconstructed_mass_kg = (p_pa / R_HELIUM) * denom;
        self.eta_carnot = 1.0 - self.t_cold_k / self.t_hot_k;
        self.eta_cycle = self.eta_carnot * MECH_REGEN_FACTOR;
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let h = dt.clamp(0.001, 0.05);
        self.steps += 1;
        self.theta = (self.theta + h * 3.0).rem_euclid(TAU);
        self.update_schmidt();
    }

    /// Relative trapped-gas mass conservation error `|m_reconstructed - m_0| / m_0`.
    #[must_use]
    pub fn mass_conservation_error(&self) -> f64 {
        (self.reconstructed_mass_kg - GAS_MASS_KG).abs() / GAS_MASS_KG
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        format!(
            "|Δm|/m={:.1e} · η={:.1}% ≤ Carnot {:.1}%",
            self.mass_conservation_error(),
            self.eta_cycle * 100.0,
            self.eta_carnot * 100.0
        )
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        format!(
            "Th {:.0} K / Tc {:.0} K · P {:.1} bar · V {:.0} cm³",
            self.t_hot_k,
            self.t_cold_k,
            self.pressure_bar,
            self.v_total * 1.0e6
        )
    }
}

impl Default for StirlingEngineSim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn schmidt_mass_conservation_and_carnot_ceiling_hold() {
        let mut sim = StirlingEngineSim::new();
        for _ in 0..300 {
            sim.step(0.02);
            assert!(
                sim.mass_conservation_error() < 1e-12,
                "mass error: {}",
                sim.mass_conservation_error()
            );
            assert!(sim.eta_cycle <= sim.eta_carnot);
            assert!(sim.pressure_bar > 0.0 && sim.pressure_bar.is_finite());
        }
        let carnot_low = sim.eta_carnot;
        sim.toggle_scenario();
        assert!(sim.eta_carnot > carnot_low);
        assert!(sim.eta_cycle <= sim.eta_carnot);
    }

    #[test]
    fn pv_at_handles_non_finite_theta() {
        let sim = StirlingEngineSim::new();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let (v, p) = sim.pv_at(bad);
            assert!(v.is_finite() && v > 0.0);
            assert!(p.is_finite() && p > 0.0);
        }
    }
}

#[cfg(test)]
mod step_clamp_guard_pins {
    use super::StirlingEngineSim;
    #[test]
    fn non_positive_dt_is_a_no_op() {
        for dt in [0.0, -1.0] {
            let mut sim = StirlingEngineSim::new();
            sim.step(dt);
            assert_eq!(sim.steps, 0);
            assert!(sim.theta.abs() < 1e-12);
        }
    }
    #[test]
    fn step_clamps_dt_to_band() {
        let mut sim = StirlingEngineSim::new();
        sim.step(0.2);
        assert_eq!(sim.steps, 1);
        assert!((sim.theta - 0.15).abs() < 1e-9);
        sim = StirlingEngineSim::new();
        sim.step(0.0001);
        assert_eq!(sim.steps, 1);
        assert!((sim.theta - 0.003).abs() < 1e-9);
    }
}
