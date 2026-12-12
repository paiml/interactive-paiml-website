//! Delayed-neutron point kinetics with Doppler temperature feedback
//! (Keepin 1965; Duderstadt & Hamilton 1976).

/// History buffer capacity for power trace rendering.
pub const TRACE_LEN: usize = 96;

/// Point-kinetics nuclear reactor state.
#[derive(Debug, Clone)]
pub struct NuclearReactorSim {
    /// Relative neutron density / thermal power `n(t)` (nominal = 1.0).
    pub neutron_density: f64,
    /// Delayed-neutron precursor concentration `C(t)`.
    pub precursor: f64,
    /// Fuel temperature in Kelvin.
    pub fuel_temp_k: f64,
    /// External control-rod reactivity insertion `rho_ext`.
    pub rho_ext: f64,
    /// Net reactivity `rho = rho_ext - alpha_d * (T_f - T_f0)`.
    pub net_reactivity: f64,
    /// Control-rod insertion fraction in `[0.0, 1.0]` (1.0 = full SCRAM).
    pub rod_insertion: f64,
    /// Whether SCRAM scenario is active.
    pub scram_active: bool,
    /// Simulation time in seconds.
    pub sim_time: f64,
    /// Step counter.
    pub steps: u64,
    /// Ring buffer of recent neutron density values.
    pub power_trace: [f64; TRACE_LEN],
    pub trace_head: usize,
}

const BETA: f64 = 0.0065; // Delayed neutron fraction (U-235)
const LAMBDA_GEN: f64 = 1.0e-4; // Prompt neutron generation time (s)
const DECAY_CONST: f64 = 0.08; // Effective 1-group precursor decay constant (1/s)
const ALPHA_DOPPLER: f64 = 3.5e-5; // Negative Doppler feedback (1/K)
const T_REF_K: f64 = 900.0; // Nominal fuel temperature (K)
const T_COOL_K: f64 = 580.0; // Coolant temperature (K)
const THERMAL_TAU: f64 = 3.2; // Fuel thermal time constant (s)

impl NuclearReactorSim {
    #[must_use]
    pub fn new() -> Self {
        let n0 = 1.0;
        let c0 = (BETA / (LAMBDA_GEN * DECAY_CONST)) * n0;
        Self {
            neutron_density: n0,
            precursor: c0,
            fuel_temp_k: T_REF_K,
            rho_ext: 0.0018,
            net_reactivity: 0.0018,
            rod_insertion: 0.32,
            scram_active: false,
            sim_time: 0.0,
            steps: 0,
            power_trace: [n0; TRACE_LEN],
            trace_head: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    /// Toggles emergency control-rod SCRAM scenario.
    pub fn toggle_scenario(&mut self) -> &'static str {
        self.scram_active = !self.scram_active;
        if self.scram_active {
            self.rho_ext = -0.025;
            "Withdraw Rods"
        } else {
            self.rho_ext = 0.0018;
            "SCRAM Rods"
        }
    }

    /// Advances the stiff point-kinetics system using an unconditionally stable
    /// 2x2 implicit backward Euler step, guaranteeing `n >= 0` and `C >= 0`.
    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let h = dt.clamp(0.001, 0.05);
        self.steps += 1;
        self.sim_time += h;

        let target_rod = if self.scram_active { 1.0 } else { 0.32 };
        self.rod_insertion += (target_rod - self.rod_insertion) * (h * 4.5).min(1.0);

        let rho = self.rho_ext - ALPHA_DOPPLER * (self.fuel_temp_k - T_REF_K);
        self.net_reactivity = rho;

        // Implicit backward Euler on:
        //   (1 - h*(rho - beta)/Lambda) * n_{k+1} - (h*lambda) * C_{k+1} = n_k
        //   -(h*beta/Lambda) * n_{k+1} + (1 + h*lambda) * C_{k+1} = C_k
        let a11 = 1.0 - h * ((rho - BETA) / LAMBDA_GEN);
        let a12 = -h * DECAY_CONST;
        let a21 = -h * (BETA / LAMBDA_GEN);
        let a22 = 1.0 + h * DECAY_CONST;
        let det = a11 * a22 - a12 * a21;

        if det.is_finite() && det.abs() > 1e-12 {
            let n_next = (a22 * self.neutron_density - a12 * self.precursor) / det;
            let c_next = (-a21 * self.neutron_density + a11 * self.precursor) / det;
            self.neutron_density = n_next.clamp(0.0, 5.0);
            self.precursor = c_next.max(0.0);
        }

        // Fuel thermal balance: dT/dt = (n * (T_ref - T_cool) - (T - T_cool)) / tau
        let eq_temp = T_COOL_K + self.neutron_density * (T_REF_K - T_COOL_K);
        self.fuel_temp_k += (eq_temp - self.fuel_temp_k) * (h / THERMAL_TAU).min(1.0);
        self.fuel_temp_k = self.fuel_temp_k.clamp(T_COOL_K, 2400.0);

        self.power_trace[self.trace_head] = self.neutron_density;
        self.trace_head = (self.trace_head + 1) % TRACE_LEN;
    }

    /// Returns `true` when non-negativity invariant (`n >= 0, C >= 0`) holds.
    #[must_use]
    pub fn invariant_holds(&self) -> bool {
        self.neutron_density.is_finite()
            && self.precursor.is_finite()
            && self.neutron_density >= 0.0
            && self.precursor >= 0.0
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        let pcm = self.net_reactivity * 1.0e5;
        format!(
            "n={:.3}≥0 · C={:.1}≥0 · ρ={pcm:+.0} pcm",
            self.neutron_density, self.precursor
        )
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        let mw = self.neutron_density * 1000.0;
        format!(
            "{mw:.0} MWth · Tf {:.0} K · Rods {:.0}%",
            self.fuel_temp_k,
            self.rod_insertion * 100.0
        )
    }
}

impl Default for NuclearReactorSim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn subcritical_scram_decays_and_stays_non_negative() {
        let mut sim = NuclearReactorSim::new();
        let initial_n = sim.neutron_density;
        sim.toggle_scenario(); // SCRAM: rho_ext = -0.025
        for _ in 0..400 {
            sim.step(0.02);
            assert!(sim.invariant_holds());
        }
        assert!(sim.net_reactivity < 0.0);
        assert!(
            sim.neutron_density < initial_n * 0.35,
            "expected subcritical decay, got {}",
            sim.neutron_density
        );
    }

    #[test]
    fn doppler_feedback_stabilizes_positive_reactivity() {
        let mut sim = NuclearReactorSim::new();
        for _ in 0..800 {
            sim.step(0.02);
            assert!(sim.invariant_holds());
        }
        assert!(sim.fuel_temp_k > T_REF_K);
        assert!(sim.net_reactivity.abs() < 0.002);
    }

    #[test]
    fn ignores_non_finite_dt() {
        let mut sim = NuclearReactorSim::new();
        let before = sim.steps;
        sim.step(f64::NAN);
        sim.step(f64::INFINITY);
        sim.step(-1.0);
        assert_eq!(sim.steps, before);
        assert!(sim.invariant_holds());
    }
}

#[cfg(test)]
mod dt_clamp_bounds {
    use super::*;

    const TOLERANCE: f64 = 1.0e-12;

    fn stepped_once(dt: f64) -> NuclearReactorSim {
        let mut sim = NuclearReactorSim::new();
        sim.step(dt);
        sim
    }

    #[test]
    fn upper_clamp_caps_dt_at_0_05() {
        let clamped = stepped_once(0.0525);
        assert!((clamped.sim_time - 0.05).abs() < TOLERANCE);
        assert_eq!(clamped.steps, 1);
        let inside = stepped_once(0.0475);
        assert!((inside.sim_time - 0.0475).abs() < TOLERANCE);
        assert_eq!(inside.steps, 1);
        let mut two = stepped_once(0.0525);
        two.step(0.0475);
        assert!((two.sim_time - 0.0975).abs() < TOLERANCE);
        assert_eq!(two.steps, 2);
    }

    #[test]
    fn lower_clamp_floors_dt_at_0_001() {
        let clamped = stepped_once(0.000_95);
        assert!((clamped.sim_time - 0.001).abs() < TOLERANCE);
        assert_eq!(clamped.steps, 1);
        let inside = stepped_once(0.001_05);
        assert!((inside.sim_time - 0.001_05).abs() < TOLERANCE);
        assert_eq!(inside.steps, 1);
        let mut two = stepped_once(0.000_95);
        two.step(0.001_05);
        assert!((two.sim_time - 0.002_05).abs() < TOLERANCE);
        assert_eq!(two.steps, 2);
    }
}
