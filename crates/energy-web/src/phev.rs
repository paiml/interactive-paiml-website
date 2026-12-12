//! Power-split Plug-in Hybrid Electric Vehicle (PHEV) powertrain with ECMS
//! dispatch, regenerative braking, and CD -> CS transition
//! (Guzzella & Sciarretta 2013).

/// Operating mode of the PHEV powertrain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhevMode {
    /// Charge-Depleting (EV-dominant).
    ChargeDepleting,
    /// Charge-Sustaining (ECMS ICE + motor split).
    ChargeSustaining,
    /// Regenerative braking.
    RegenBraking,
}

/// PHEV power-split drivetrain state.
#[derive(Debug, Clone)]
pub struct PhevPowertrainSim {
    /// Drive-cycle elapsed time (s).
    pub sim_time: f64,
    /// Vehicle speed (m/s).
    pub speed_mps: f64,
    /// Road grade fraction (e.g. 0.06 = 6% hill climb).
    pub road_grade: f64,
    /// Steep hill-climb scenario toggle.
    pub hill_climb: bool,
    /// Battery State of Charge in `[SOC_MIN, SOC_MAX]`.
    pub soc: f64,
    /// Battery energy capacity (kJ).
    pub batt_cap_kj: f64,
    /// Initial battery energy (kJ).
    pub initial_batt_kj: f64,
    /// Instantaneous wheel traction power demand (kW, negative during braking).
    pub p_wheel_kw: f64,
    /// Instantaneous electric motor power at wheels (kW).
    pub p_motor_kw: f64,
    /// Instantaneous ICE mechanical power (kW).
    pub p_ice_kw: f64,
    /// Active operating mode.
    pub mode: PhevMode,
    /// Cumulative positive traction energy delivered to wheels (kJ).
    pub e_wheel_pos_kj: f64,
    /// Cumulative wheel braking energy entering powertrain/brakes (kJ).
    pub e_braking_kj: f64,
    /// Cumulative braking energy recovered into battery (kJ).
    pub e_regen_kj: f64,
    /// Cumulative independently modeled ICE + motor + generator + regen/friction losses (kJ).
    pub e_losses_kj: f64,
    /// Cumulative fuel chemical energy consumed (kJ).
    pub e_fuel_kj: f64,
    pub steps: u64,
}

pub const PHEV_SOC_MIN: f64 = 0.15;
pub const PHEV_SOC_MAX: f64 = 0.95;
const CS_THRESHOLD: f64 = 0.25;
const MASS_KG: f64 = 1650.0;
const G_ACCEL: f64 = 9.81;
const CRR: f64 = 0.011;
const CDA: f64 = 0.62;
const RHO_AIR: f64 = 1.225;
const ICE_EFF: f64 = 0.36;
const MOTOR_EFF: f64 = 0.90;
const REGEN_EFF: f64 = 0.72;

impl PhevPowertrainSim {
    #[must_use]
    pub fn new() -> Self {
        let batt_cap_kj = 4_200.0; // Scaled for visible CD -> CS transition in live demo
        let soc = 0.42;
        Self {
            sim_time: 0.0,
            speed_mps: 16.0,
            road_grade: 0.0,
            hill_climb: false,
            soc,
            batt_cap_kj,
            initial_batt_kj: soc * batt_cap_kj,
            p_wheel_kw: 0.0,
            p_motor_kw: 0.0,
            p_ice_kw: 0.0,
            mode: PhevMode::ChargeDepleting,
            e_wheel_pos_kj: 0.0,
            e_braking_kj: 0.0,
            e_regen_kj: 0.0,
            e_losses_kj: 0.0,
            e_fuel_kj: 0.0,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn toggle_scenario(&mut self) -> &'static str {
        self.hill_climb = !self.hill_climb;
        self.road_grade = if self.hill_climb { 0.06 } else { 0.0 };
        if self.hill_climb {
            "Flat Highway"
        } else {
            "6% Hill Climb"
        }
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let h = dt.clamp(0.001, 0.05);
        self.steps += 1;
        self.sim_time += h;

        // Smooth periodic highway/arterial speed profile with acceleration & braking phases.
        let v_target =
            18.0 + 9.0 * (self.sim_time * 0.35).sin() + 3.5 * (self.sim_time * 0.85).cos();
        let accel = (v_target - self.speed_mps) / h.max(0.02);
        let accel_clamped = accel.clamp(-2.6, 2.2);
        self.speed_mps = (self.speed_mps + accel_clamped * h).clamp(2.0, 34.0);

        let f_aero = 0.5 * RHO_AIR * CDA * self.speed_mps * self.speed_mps;
        let f_roll = MASS_KG * G_ACCEL * CRR;
        let f_grade = MASS_KG * G_ACCEL * self.road_grade;
        let f_inert = MASS_KG * accel_clamped;
        self.p_wheel_kw = ((f_aero + f_roll + f_grade + f_inert) * self.speed_mps) / 1000.0;

        let batt_e = self.soc * self.batt_cap_kj;
        let min_e = PHEV_SOC_MIN * self.batt_cap_kj;
        let max_e = PHEV_SOC_MAX * self.batt_cap_kj;

        if self.p_wheel_kw < 0.0 {
            self.handle_regen(h, batt_e, max_e);
        } else {
            self.handle_traction(h, batt_e, min_e, max_e);
        }
    }

    fn handle_regen(&mut self, h: f64, batt_e: f64, max_e: f64) {
        self.mode = PhevMode::RegenBraking;
        self.p_ice_kw = 0.0;
        let braking_kj = (-self.p_wheel_kw) * h;
        let max_store = (max_e - batt_e).max(0.0);
        let stored_kj = (braking_kj * REGEN_EFF).min(max_store);
        let regen_and_friction_loss_kj = braking_kj - stored_kj;

        self.p_motor_kw = -(stored_kj / h);
        self.soc = ((batt_e + stored_kj) / self.batt_cap_kj).clamp(PHEV_SOC_MIN, PHEV_SOC_MAX);
        self.e_braking_kj += braking_kj;
        self.e_regen_kj += stored_kj;
        self.e_losses_kj += regen_and_friction_loss_kj;
    }

    fn handle_traction(&mut self, h: f64, batt_e: f64, min_e: f64, max_e: f64) {
        let demand_kj = self.p_wheel_kw * h;
        let avail_batt_kj = (batt_e - min_e).max(0.0);

        // ECMS power split: pure EV in CD mode (when SoC > threshold & power moderate),
        // ICE + motor charge-sustaining split when SoC <= threshold.
        let (motor_wheel_kj, ice_wheel_kj, recharge_kj) = if self.soc > CS_THRESHOLD {
            self.mode = PhevMode::ChargeDepleting;
            let max_ev_wheel = avail_batt_kj * MOTOR_EFF;
            let ev_w = demand_kj.min(max_ev_wheel).min(42.0 * h);
            (ev_w, (demand_kj - ev_w).max(0.0), 0.0)
        } else {
            self.mode = PhevMode::ChargeSustaining;
            let ev_assist = (demand_kj * 0.15).min(avail_batt_kj * MOTOR_EFF);
            let batt_after_assist = batt_e - (ev_assist / MOTOR_EFF);
            let recharge = ((CS_THRESHOLD * self.batt_cap_kj - batt_after_assist).max(0.0))
                .min(8.0 * h)
                .min((max_e - batt_after_assist).max(0.0));
            (ev_assist, (demand_kj - ev_assist).max(0.0), recharge)
        };

        let batt_draw_kj = motor_wheel_kj / MOTOR_EFF;
        let motor_loss_kj = batt_draw_kj * (1.0 - MOTOR_EFF);

        let gen_mech_kj = recharge_kj / MOTOR_EFF;
        let gen_loss_kj = gen_mech_kj * (1.0 - MOTOR_EFF);

        let ice_mech_kj = ice_wheel_kj + gen_mech_kj;
        let fuel_kj = ice_mech_kj / ICE_EFF;
        let ice_loss_kj = fuel_kj * (1.0 - ICE_EFF);

        let next_batt_e = (batt_e + recharge_kj - batt_draw_kj).clamp(min_e, max_e);
        self.soc = (next_batt_e / self.batt_cap_kj).clamp(PHEV_SOC_MIN, PHEV_SOC_MAX);

        self.p_motor_kw = motor_wheel_kj / h;
        self.p_ice_kw = ice_mech_kj / h;
        self.e_wheel_pos_kj += demand_kj;
        self.e_fuel_kj += fuel_kj;
        self.e_losses_kj += ice_loss_kj + motor_loss_kj + gen_loss_kj;
    }

    /// Wheel-to-(tank + battery) energy conservation residual (kJ).
    ///
    /// Compares total energy entering the powertrain (`fuel + net battery discharge + braking`)
    /// against total energy exiting (`wheel traction + independently modeled component losses`).
    #[must_use]
    pub fn energy_conservation_error(&self) -> f64 {
        let batt_net_drawn = self.initial_batt_kj - self.soc * self.batt_cap_kj;
        let energy_in = self.e_fuel_kj + batt_net_drawn + self.e_braking_kj;
        let energy_out = self.e_wheel_pos_kj + self.e_losses_kj;
        (energy_in - energy_out).abs()
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        format!(
            "|Ewheel-Etank+batt|={:.1e} kJ · SoC {:.1}%",
            self.energy_conservation_error(),
            self.soc * 100.0
        )
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        let mode_str = match self.mode {
            PhevMode::ChargeDepleting => "EV/CD",
            PhevMode::ChargeSustaining => "ECMS/CS",
            PhevMode::RegenBraking => "Regen",
        };
        format!(
            "{mode_str} · {:.0} km/h · EV {:.1} kW · ICE {:.1} kW",
            self.speed_mps * 3.6,
            self.p_motor_kw,
            self.p_ice_kw
        )
    }
}

impl Default for PhevPowertrainSim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wheel_to_tank_and_battery_energy_conserved_with_cd_to_cs_transition() {
        let mut sim = PhevPowertrainSim::new();
        let mut saw_cs = false;
        let mut saw_regen = false;
        for i in 0..3_000 {
            if i == 1_000 {
                sim.toggle_scenario(); // 6% hill climb
            }
            sim.step(0.02);
            if sim.mode == PhevMode::ChargeSustaining {
                saw_cs = true;
            }
            if sim.mode == PhevMode::RegenBraking {
                saw_regen = true;
            }
            assert!((PHEV_SOC_MIN..=PHEV_SOC_MAX).contains(&sim.soc));
            assert!(
                sim.energy_conservation_error() < 1e-7,
                "energy error: {}",
                sim.energy_conservation_error()
            );
        }
        assert!(saw_cs, "expected transition to Charge-Sustaining mode");
        assert!(saw_regen, "expected regenerative braking phase");
    }
}

#[cfg(test)]
mod regen_store_cap_loss_split_pin {
    use super::*;

    #[test]
    fn handle_regen_stores_at_efficiency_when_headroom_is_ample() {
        let mut sim = PhevPowertrainSim::new();
        sim.p_wheel_kw = -100.0;
        sim.handle_regen(0.5, 1764.0, 3990.0);
        assert!((sim.soc - 3.0 / 7.0).abs() < 1e-9);
        assert!((sim.e_braking_kj - 50.0).abs() < 1e-9);
        assert!((sim.e_regen_kj - 36.0).abs() < 1e-9);
        assert!((sim.e_losses_kj - 14.0).abs() < 1e-9);
        assert!((sim.p_motor_kw + 72.0).abs() < 1e-9);
        assert_eq!(sim.mode, PhevMode::RegenBraking);
    }

    #[test]
    fn handle_regen_caps_store_at_soc_max_headroom() {
        let mut sim = PhevPowertrainSim::new();
        sim.p_wheel_kw = -100.0;
        sim.handle_regen(0.5, 3980.0, 3990.0);
        assert!((sim.soc - 0.95).abs() < 1e-9);
        assert!((sim.e_braking_kj - 50.0).abs() < 1e-9);
        assert!((sim.e_regen_kj - 10.0).abs() < 1e-9);
        assert!((sim.e_losses_kj - 40.0).abs() < 1e-9);
        assert!((sim.p_motor_kw + 20.0).abs() < 1e-9);
        assert_eq!(sim.mode, PhevMode::RegenBraking);
    }
}

#[cfg(test)]
mod cs_threshold_edge {
    use super::*;

    fn mode_after_traction(soc: f64) -> PhevMode {
        let mut sim = PhevPowertrainSim::new();
        sim.soc = soc;
        sim.p_wheel_kw = 10.0;
        let cap = sim.batt_cap_kj;
        sim.handle_traction(0.02, soc * cap, PHEV_SOC_MIN * cap, PHEV_SOC_MAX * cap);
        sim.mode
    }

    #[test]
    fn soc_exactly_at_cs_threshold_is_charge_sustaining() {
        assert_eq!(mode_after_traction(0.25), PhevMode::ChargeSustaining);
    }

    #[test]
    fn soc_below_cs_threshold_is_charge_sustaining() {
        assert_eq!(mode_after_traction(0.24), PhevMode::ChargeSustaining);
    }

    #[test]
    fn soc_one_tiny_step_above_cs_threshold_is_charge_depleting() {
        assert_eq!(mode_after_traction(0.25 + 1e-9), PhevMode::ChargeDepleting);
    }
}
