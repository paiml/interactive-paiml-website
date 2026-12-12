//! 4-stroke Otto cycle internal combustion engine (Heywood 1988).
//!
//! Computes exact air-standard Otto cycle thermodynamics (`eta = 1 - r^(1-gamma)`
//! and `W_net = Q_in - Q_out`) synchronized with crank-angle piston/valve kinematics.

use std::f64::consts::PI;

const GAMMA: f64 = 1.4;
const CV_KJ_KG_K: f64 = 0.718;
const T1_K: f64 = 300.0;
const P1_BAR: f64 = 1.0;
const Q_IN_KJ_KG: f64 = 1250.0;

/// 4-stroke Otto cycle simulation state.
#[derive(Debug, Clone)]
pub struct IcEngineSim {
    /// Crank angle in `[0, 4*pi)`.
    pub crank_rad: f64,
    /// Compression ratio `r = V_max / V_min`.
    pub compression_ratio: f64,
    /// High compression ratio scenario toggle.
    pub high_cr: bool,
    /// Instantaneous normalized cylinder volume `V / V_min` in `[1.0, r]`.
    pub volume_norm: f64,
    /// Instantaneous cylinder pressure in bar.
    pub pressure_bar: f64,
    /// Air-standard Otto thermal efficiency `1 - r^(1-gamma)`.
    pub eta_otto: f64,
    /// Heat added `Q_in` (kJ/kg).
    pub q_in: f64,
    /// Heat rejected `Q_out` (kJ/kg).
    pub q_out: f64,
    /// Net cycle work `W_net = Q_in - Q_out` (kJ/kg).
    pub w_net: f64,
    /// Engine speed in RPM (visual angular velocity scaled for clarity).
    pub rpm: f64,
    pub steps: u64,
}

impl IcEngineSim {
    #[must_use]
    pub fn new() -> Self {
        let mut sim = Self {
            crank_rad: 0.0,
            compression_ratio: 10.5,
            high_cr: false,
            volume_norm: 1.0,
            pressure_bar: P1_BAR,
            eta_otto: 0.0,
            q_in: Q_IN_KJ_KG,
            q_out: 0.0,
            w_net: 0.0,
            rpm: 2400.0,
            steps: 0,
        };
        sim.recompute_cycle_thermo();
        sim.update_instantaneous_state();
        sim
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn toggle_scenario(&mut self) -> &'static str {
        self.high_cr = !self.high_cr;
        self.compression_ratio = if self.high_cr { 13.5 } else { 10.5 };
        self.recompute_cycle_thermo();
        self.update_instantaneous_state();
        if self.high_cr {
            "Standard CR 10.5"
        } else {
            "High CR 13.5"
        }
    }

    fn recompute_cycle_thermo(&mut self) {
        let r = self.compression_ratio;
        let t2 = T1_K * r.powf(GAMMA - 1.0);
        let t3 = t2 + self.q_in / CV_KJ_KG_K;
        let t4 = t3 * r.powf(1.0 - GAMMA);
        self.q_out = CV_KJ_KG_K * (t4 - T1_K);
        self.w_net = self.q_in - self.q_out;
        self.eta_otto = 1.0 - r.powf(1.0 - GAMMA);
    }

    /// Computes normalized cylinder volume `V / V_min` and pressure (bar) at `theta` in `[0, 4*pi)`.
    #[must_use]
    pub fn pv_at(&self, theta: f64) -> (f64, f64) {
        let safe_theta = if theta.is_finite() { theta } else { 0.0 };
        let ang = safe_theta.rem_euclid(4.0 * PI);
        let r = self.compression_ratio;
        // Piston displacement fraction `s` in `[0, 1]` (0 = TDC, 1 = BDC).
        let s = 0.5 * (1.0 - ang.cos());
        let v = 1.0 + (r - 1.0) * s;

        let t2 = T1_K * r.powf(GAMMA - 1.0);
        let t3 = t2 + self.q_in / CV_KJ_KG_K;
        let p2 = P1_BAR * r.powf(GAMMA);
        let p3 = p2 * (t3 / t2);

        let p = if ang < PI {
            // Intake stroke
            P1_BAR * 0.94
        } else if ang < 2.0 * PI {
            // Isentropic compression from BDC (v=r) to TDC (v=1)
            P1_BAR * (r / v).powf(GAMMA)
        } else if ang < 3.0 * PI {
            // Isentropic power expansion from TDC (v=1) to BDC (v=r)
            p3 * (1.0 / v).powf(GAMMA)
        } else {
            // Exhaust stroke
            P1_BAR * 1.08
        };
        (v, p)
    }

    fn update_instantaneous_state(&mut self) {
        let (v, p) = self.pv_at(self.crank_rad);
        self.volume_norm = v;
        self.pressure_bar = p;
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let h = dt.clamp(0.001, 0.05);
        self.steps += 1;
        // Smooth visual rotation: 4-stroke cycle every ~2.8 seconds.
        self.crank_rad = (self.crank_rad + h * 4.5).rem_euclid(4.0 * PI);
        self.update_instantaneous_state();
    }

    /// Stroke index: 0=Intake, 1=Compression, 2=Power, 3=Exhaust.
    #[must_use]
    pub fn stroke_index(&self) -> usize {
        ((self.crank_rad / PI).floor() as usize).min(3)
    }

    /// Exact thermodynamic identity error `|W_net - eta_otto * Q_in|`.
    #[must_use]
    pub fn thermo_error(&self) -> f64 {
        let expected_w = self.eta_otto * self.q_in;
        let first_law_w = self.q_in - self.q_out;
        (self.w_net - first_law_w)
            .abs()
            .max((self.w_net - expected_w).abs())
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        format!(
            "η={:.1}% (1-r^(1-γ)) · |W-(Qin-Qout)|={:.1e}",
            self.eta_otto * 100.0,
            self.thermo_error()
        )
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        let stroke = match self.stroke_index() {
            0 => "Intake",
            1 => "Compress",
            2 => "Power",
            _ => "Exhaust",
        };
        format!(
            "{stroke} · CR {:.1} · P {:.1} bar · Wnet {:.0} kJ/kg",
            self.compression_ratio, self.pressure_bar, self.w_net
        )
    }
}

impl Default for IcEngineSim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn otto_efficiency_and_first_law_work_identity_hold() {
        let mut sim = IcEngineSim::new();
        for _ in 0..200 {
            sim.step(0.02);
            let expected_eta = 1.0 - sim.compression_ratio.powf(1.0 - GAMMA);
            assert!((sim.eta_otto - expected_eta).abs() < 1e-12);
            assert!((sim.w_net - (sim.q_in - sim.q_out)).abs() < 1e-9);
            assert!(sim.thermo_error() < 1e-9);
        }
        let eta_low = sim.eta_otto;
        sim.toggle_scenario();
        assert!(sim.eta_otto > eta_low);
        assert!(sim.thermo_error() < 1e-9);
    }

    #[test]
    fn pv_at_handles_non_finite_theta() {
        let sim = IcEngineSim::new();
        for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            let (v, p) = sim.pv_at(bad);
            assert!(v.is_finite() && v >= 1.0);
            assert!(p.is_finite() && p > 0.0);
        }
    }
}

#[cfg(test)]
mod pv_at_branch_boundary_pins {
    use super::*;

    fn pressure_at(theta: f64) -> f64 {
        let (_, p) = IcEngineSim::new().pv_at(theta);
        p
    }

    #[test]
    fn intake_compression_boundary_at_pi_is_strict() {
        // Intake fixed 0.94 bar, far from PI.
        assert!((pressure_at(0.5) - 0.94).abs() < 1e-12);
        // Exactly PI: `ang < PI` is false, so compression runs with v = r, P = 1.0 bar.
        assert!((pressure_at(PI) - 1.0).abs() < 1e-12);
        // 3.2% below PI: intake, 0.94 bar.
        assert!((pressure_at(PI - 0.1) - 0.94).abs() < 1e-12);
        // 3.2% above PI: s = 0.5*(1 + cos 0.1), v = 10.476270, P = (10.5/v)^1.4 = 1.0031726 bar.
        assert!((pressure_at(PI + 0.1) - 1.003_173).abs() < 1e-4);
    }

    #[test]
    fn power_exhaust_boundary_at_three_pi() {
        // 3.3% below 3PI: power stroke, cos(2.9 PI) = -cos 18deg, v = 10.267518,
        // P = p3 * v^-1.4 with p3 = 87.8277 bar, so P = 3.36961 bar.
        assert!((pressure_at(2.9 * PI) - 3.3696).abs() < 1e-3);
        // 3.3% above 3PI: exhaust, fixed 1.08 bar.
        assert!((pressure_at(3.1 * PI) - 1.08).abs() < 1e-12);
    }
}

#[cfg(test)]
mod two_pi_boundary {
    use super::*;

    fn pressure_at(theta: f64) -> f64 {
        let (_, pressure) = IcEngineSim::new().pv_at(theta);
        pressure
    }

    #[test]
    fn exactly_two_pi_takes_power_arm_in_band() {
        // Strict `ang < 2 PI`: at exactly 2 PI the power arm runs, about 87.8 bar.
        assert!((80.0..95.0).contains(&pressure_at(2.0 * PI)));
    }

    #[test]
    fn just_over_two_pi_stays_in_power_band() {
        assert!((80.0..95.0).contains(&pressure_at(2.0 * PI + 1e-6)));
    }
}
