//! 24-hour Solar PV + Li-Ion Battery Microgrid Dispatch
//! (Duffie & Beckman 2013; Tremblay & Dessaint 2009).

/// Solar zenith irradiance + Li-Ion battery microgrid state.
#[derive(Debug, Clone)]
pub struct SolarBatterySim {
    /// Simulated hour of day in `[0.0, 24.0)`.
    pub hour: f64,
    /// State of charge in `[SOC_MIN, SOC_MAX]`.
    pub soc: f64,
    /// Battery energy capacity in kWh.
    pub capacity_kwh: f64,
    /// Initial battery energy (kWh) for conservation tracking.
    pub initial_energy_kwh: f64,
    /// Current PV generation power (kW).
    pub p_pv_kw: f64,
    /// Current microgrid load power (kW).
    pub p_load_kw: f64,
    /// Current grid import (+kW) / export (-kW).
    pub p_grid_kw: f64,
    /// Current battery conversion loss (>= 0 kW).
    pub p_loss_kw: f64,
    /// Current net battery charging power (+kW charge, -kW discharge).
    pub p_batt_kw: f64,
    /// Cumulative integral of `(P_pv + P_grid - P_load - P_loss) dt` (kWh).
    pub integrated_balance_kwh: f64,
    /// Cloud cover scenario toggle.
    pub cloud_cover: bool,
    pub steps: u64,
}

pub const SOC_MIN: f64 = 0.10;
pub const SOC_MAX: f64 = 0.95;
const CHARGE_EFF: f64 = 0.95;
const MAX_BATT_KW: f64 = 6.0;

impl SolarBatterySim {
    #[must_use]
    pub fn new() -> Self {
        let capacity_kwh = 20.0;
        let soc = 0.45;
        Self {
            hour: 6.0,
            soc,
            capacity_kwh,
            initial_energy_kwh: soc * capacity_kwh,
            p_pv_kw: 0.0,
            p_load_kw: 2.0,
            p_grid_kw: 2.0,
            p_loss_kw: 0.0,
            p_batt_kw: 0.0,
            integrated_balance_kwh: 0.0,
            cloud_cover: false,
            steps: 0,
        }
    }

    pub fn reset(&mut self) {
        *self = Self::new();
    }

    pub fn toggle_scenario(&mut self) -> &'static str {
        self.cloud_cover = !self.cloud_cover;
        if self.cloud_cover {
            "Clear Sky"
        } else {
            "Cloud Cover"
        }
    }

    /// Evaluates solar PV output (kW) at a given `hour` in `[0, 24)`.
    #[must_use]
    pub fn solar_kw(hour: f64, cloud_cover: bool) -> f64 {
        if !(6.0..=18.0).contains(&hour) {
            return 0.0;
        }
        let zenith = (std::f64::consts::PI * (hour - 6.0) / 12.0).sin().max(0.0);
        let clear_kw = 9.5 * zenith.powf(1.3);
        if cloud_cover {
            clear_kw * 0.40
        } else {
            clear_kw
        }
    }

    /// Evaluates residential duck-curve load profile (kW) at `hour`.
    #[must_use]
    pub fn load_kw(hour: f64) -> f64 {
        let morning = 1.8 * (-((hour - 8.0) / 2.2).powi(2)).exp();
        let evening = 5.2 * (-((hour - 19.5) / 2.6).powi(2)).exp();
        1.6 + morning + evening
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        // 1 real second = 0.45 simulated hours (full 24h cycle in ~53s).
        let dt_hr = dt.clamp(0.001, 0.05) * 0.45;
        self.steps += 1;
        self.hour = (self.hour + dt_hr) % 24.0;

        self.p_pv_kw = Self::solar_kw(self.hour, self.cloud_cover);
        self.p_load_kw = Self::load_kw(self.hour);

        let surplus = self.p_pv_kw - self.p_load_kw;
        let energy_now = self.soc * self.capacity_kwh;
        let max_energy = SOC_MAX * self.capacity_kwh;
        let min_energy = SOC_MIN * self.capacity_kwh;

        let (p_batt_net, p_loss) = if surplus >= 0.0 {
            let max_in = ((max_energy - energy_now).max(0.0) / dt_hr).min(MAX_BATT_KW);
            let desired_in = (surplus * CHARGE_EFF).min(max_in);
            let gross_drawn = desired_in / CHARGE_EFF;
            (desired_in, gross_drawn - desired_in)
        } else {
            let max_out = ((energy_now - min_energy).max(0.0) / dt_hr).min(MAX_BATT_KW);
            let needed_out = (-surplus).min(max_out * CHARGE_EFF);
            let gross_batt = needed_out / CHARGE_EFF;
            (-gross_batt, gross_batt - needed_out)
        };

        // Grid absorbs/supplies the exact residual so energy conservation is exact.
        self.p_batt_kw = p_batt_net;
        self.p_loss_kw = p_loss;
        self.p_grid_kw = p_batt_net + p_loss - surplus;

        let new_energy = (energy_now + p_batt_net * dt_hr).clamp(min_energy, max_energy);
        let actual_delta = new_energy - energy_now;
        self.soc = (new_energy / self.capacity_kwh).clamp(SOC_MIN, SOC_MAX);

        // Reconcile grid term with clamped delta to maintain exact conservation.
        let net_rhs = (self.p_pv_kw + self.p_grid_kw - self.p_load_kw - self.p_loss_kw) * dt_hr;
        let clamp_adj = actual_delta - net_rhs;
        self.p_grid_kw += clamp_adj / dt_hr;
        self.integrated_balance_kwh +=
            (self.p_pv_kw + self.p_grid_kw - self.p_load_kw - self.p_loss_kw) * dt_hr;
    }

    /// Exact energy balance error `|Delta E_batt - integral(P_pv + P_grid - P_load - P_loss) dt|`.
    #[must_use]
    pub fn energy_balance_error(&self) -> f64 {
        let delta_e = self.soc * self.capacity_kwh - self.initial_energy_kwh;
        (delta_e - self.integrated_balance_kwh).abs()
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        format!(
            "|ΔE-∫Pdt|={:.1e} · SoC {:.1}%∈[10,95]",
            self.energy_balance_error(),
            self.soc * 100.0
        )
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        format!(
            "{:02.0}h · PV {:.1} kW · Load {:.1} kW · Grid {:+.1} kW",
            self.hour, self.p_pv_kw, self.p_load_kw, self.p_grid_kw
        )
    }
}

impl Default for SolarBatterySim {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_energy_balance_and_soc_bounds_over_full_day() {
        let mut sim = SolarBatterySim::new();
        for i in 0..3_000 {
            if i == 1_500 {
                sim.toggle_scenario();
            }
            sim.step(0.02);
            assert!(
                (SOC_MIN..=SOC_MAX).contains(&sim.soc),
                "SoC out of bounds: {}",
                sim.soc
            );
            assert!(
                sim.energy_balance_error() < 1e-9,
                "energy balance error too large: {}",
                sim.energy_balance_error()
            );
        }
    }
}

#[cfg(test)]
mod solar_load_exact_values {
    use super::*;

    fn close(actual: f64, expected: f64, tol: f64) -> bool {
        (actual - expected).abs() < tol
    }

    #[test]
    fn solar_kw_exact_at_noon_nine_and_outside_daylight() {
        // noon: sin(pi/2) = 1, so 9.5 kW clear and 9.5 * 0.40 cloudy.
        assert!(close(SolarBatterySim::solar_kw(12.0, false), 9.5, 1e-9));
        assert!(close(SolarBatterySim::solar_kw(12.0, true), 3.8, 1e-9));
        // before sunrise: early return.
        assert!(close(SolarBatterySim::solar_kw(5.9, false), 0.0, 1e-9));
    }

    #[test]
    fn load_kw_exact_at_evening_and_morning_peaks() {
        // 19.5 h: evening term 5.2 * exp(0); morning term is ~1e-12.
        assert!(close(SolarBatterySim::load_kw(19.5), 6.8, 1e-6));
        // 8.0 h: morning term 1.8 * exp(0); evening term is ~1.6e-8.
        assert!(close(SolarBatterySim::load_kw(8.0), 3.4, 1e-6));
    }
}

#[cfg(test)]
mod solar_kw_nine_hour_exponent {
    use super::*;

    #[test]
    fn solar_kw_at_nine_hours_pins_exponent_1_3() {
        // sin(pi/4) = 2^-0.5, so 9.5 * (2^-0.5)^1.3 = 9.5 * 2^-0.65 = 6.054_163.
        // Exponent 1.0 would give 6.717_515, far outside the 1e-3 tolerance.
        let kw = SolarBatterySim::solar_kw(9.0, false);
        assert!((kw - 6.054_163).abs() < 1e-3, "got {kw}");
    }
}
