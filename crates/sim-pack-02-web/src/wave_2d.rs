//! 2D Wave Ripple Tank (`sim-wave-2d-v1`): explicit 2D CFL bound `c*dt/dx <= 0.7071` & energy recovery.

use crate::common::{
    check_param_range, clamp_f64_scaled, fmt_fixed2, fmt_fixed3, fmt_fixed4, parse_f64_decimal,
    parse_kv_pairs,
};

pub const NX: usize = 48;
pub const NY: usize = 28;
pub const CELLS: usize = NX * NY;
pub const CFL_2D_LIMIT: f64 = 7071.0 / 10_000.0;
pub const CFL_SAFE_PROJ: f64 = 0.7000;
pub const MIN_C: f64 = 1.0;
pub const MAX_C: f64 = 40.0;
pub const MIN_DT: f64 = 0.0005;
pub const MAX_DT: f64 = 0.2000;
pub const MIN_DX: f64 = 0.25;
pub const MAX_DX: f64 = 4.0;
pub const MAX_DAMPING: f64 = 0.200;
pub const MIN_MAX_ENERGY: f64 = 5.0;
pub const MAX_MAX_ENERGY: f64 = 200.0;
pub const MAX_ABS_AMP: f64 = 2.5;

/// Editable parameters for the 2D Wave Ripple Tank (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Wave2dParams {
    pub c: f64,
    pub dt: f64,
    pub dx: f64,
    pub damping: f64,
    pub max_energy: f64,
}

impl Default for Wave2dParams {
    fn default() -> Self {
        Self {
            c: 12.000,
            dt: 0.0400,
            dx: 1.000,
            damping: 0.005,
            max_energy: 40.000,
        }
    }
}

impl Wave2dParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "c={}\ndt={}\ndx={}\ndamping={}\nmax_energy={}",
            fmt_fixed3(self.c),
            fmt_fixed4(self.dt),
            fmt_fixed3(self.dx),
            fmt_fixed3(self.damping),
            fmt_fixed3(self.max_energy),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["c", "dt", "dx", "damping", "max_energy"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_f64_decimal(&val);
        }
        Ok(Self {
            c: slots[0].ok_or("missing/invalid c")?,
            dt: slots[1].ok_or("missing/invalid dt")?,
            dx: slots[2].ok_or("missing/invalid dx")?,
            damping: slots[3].ok_or("missing/invalid damping")?,
            max_energy: slots[4].ok_or("missing/invalid max_energy")?,
        })
    }

    /// 2D Courant-Friedrichs-Lewy number `c * dt / dx`.
    pub fn cfl(&self) -> f64 {
        if !self.c.is_finite() || !self.dt.is_finite() || !self.dx.is_finite() || self.dx <= 0.0 {
            return f64::INFINITY;
        }
        (self.c * self.dt) / self.dx
    }

    /// Return `true` when every parameter lies in range and 2D CFL <= 0.7071.
    pub fn bounds_valid(&self) -> bool {
        let checks = [
            (self.c, MIN_C, MAX_C),
            (self.dt, MIN_DT, MAX_DT),
            (self.dx, MIN_DX, MAX_DX),
            (self.damping, 0.0, MAX_DAMPING),
            (self.max_energy, MIN_MAX_ENERGY, MAX_MAX_ENERGY),
        ];
        let in_box = checks
            .into_iter()
            .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v));
        in_box && self.cfl() <= CFL_2D_LIMIT
    }
}

/// Interactive initial/boundary configurations for the 2D Wave Ripple Tank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaveScenario {
    CentralDrop,
    DoubleSlit,
    TwinSources,
}

impl WaveScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::CentralDrop => "Scenario: Central Ripple",
            Self::DoubleSlit => "Scenario: Double-Slit Interference",
            Self::TwinSources => "Scenario: Twin Phase Echo",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::CentralDrop => Self::DoubleSlit,
            Self::DoubleSlit => Self::TwinSources,
            Self::TwinSources => Self::CentralDrop,
        }
    }
}

fn cell_idx(x: usize, y: usize) -> usize {
    y * NX + x
}

fn build_walls(scenario: WaveScenario) -> Vec<u8> {
    let mut wall = vec![0u8; CELLS];
    for x in 0..NX {
        wall[cell_idx(x, 0)] = 1;
        wall[cell_idx(x, NY - 1)] = 1;
    }
    for y in 0..NY {
        wall[cell_idx(0, y)] = 1;
        wall[cell_idx(NX - 1, y)] = 1;
    }
    if scenario == WaveScenario::DoubleSlit {
        for y in 1..NY - 1 {
            let in_slit = (8..=10).contains(&y) || (17..=19).contains(&y);
            if !in_slit {
                wall[cell_idx(18, y)] = 1;
            }
        }
    }
    wall
}

/// Pure-Rust 2D leapfrog finite-difference wave tank and CFL/energy verifier.
#[derive(Clone, Debug)]
pub struct Wave2dSim {
    pub params: Wave2dParams,
    pub scenario: WaveScenario,
    pub u: Vec<f64>,
    pub u_prev: Vec<f64>,
    pub wall: Vec<u8>,
    pub t: f64,
    pub steps: u64,
}

impl Wave2dSim {
    pub fn new(scenario: WaveScenario) -> Self {
        Self::with_params(scenario, Wave2dParams::default())
    }

    fn with_params(scenario: WaveScenario, params: Wave2dParams) -> Self {
        let wall = build_walls(scenario);
        let mut sim = Self {
            params,
            scenario,
            u: vec![0.0; CELLS],
            u_prev: vec![0.0; CELLS],
            wall,
            t: 0.0,
            steps: 0,
        };
        sim.seed_scenario();
        sim
    }

    fn add_gaussian(&mut self, cx: f64, cy: f64, sigma: f64, amp: f64) {
        let inv2s2 = 0.5 / (sigma * sigma);
        for y in 1..NY - 1 {
            for x in 1..NX - 1 {
                let idx = cell_idx(x, y);
                if self.wall[idx] != 0 {
                    continue;
                }
                let dx = (x as f64) - cx;
                let dy = (y as f64) - cy;
                let val = amp * (-(dx * dx + dy * dy) * inv2s2).exp();
                self.u[idx] += val;
                self.u_prev[idx] += val;
            }
        }
    }

    fn seed_scenario(&mut self) {
        self.u.fill(0.0);
        self.u_prev.fill(0.0);
        match self.scenario {
            WaveScenario::CentralDrop => {
                self.add_gaussian(24.0, 14.0, 2.8, 1.0);
            }
            WaveScenario::DoubleSlit => {
                self.add_gaussian(9.5, 14.0, 2.6, 1.05);
            }
            WaveScenario::TwinSources => {
                self.add_gaussian(15.0, 14.0, 2.5, 0.90);
                self.add_gaussian(33.0, 14.0, 2.5, -0.90);
            }
        }
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::with_params(sc, Wave2dParams::default());
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: Wave2dParams) {
        self.params = next;
    }

    fn substep_coeffs(&self) -> (f64, f64, f64) {
        let lam = if self.params.dx > 0.0 && self.params.c.is_finite() && self.params.dt.is_finite()
        {
            ((self.params.c * self.params.dt) / self.params.dx).clamp(0.0, 2.4)
        } else {
            0.48
        };
        let damp = clamp_finite(self.params.damping, 0.0, 0.5, 0.005);
        let dt_s = clamp_finite(self.params.dt, MIN_DT, MAX_DT, 0.04);
        let half_g = 0.5 * damp * dt_s;
        (lam * lam, 1.0 - half_g, 1.0 / (1.0 + half_g))
    }

    fn substep_fdtd(&mut self) {
        let (lam2, prev_mul, inv_den) = self.substep_coeffs();
        let mut next = vec![0.0; CELLS];
        for y in 1..NY - 1 {
            for x in 1..NX - 1 {
                let idx = cell_idx(x, y);
                if self.wall[idx] != 0 {
                    continue;
                }
                let lap = self.u[idx - 1] + self.u[idx + 1] + self.u[idx - NX] + self.u[idx + NX]
                    - 4.0 * self.u[idx];
                let raw = (2.0 * self.u[idx] - prev_mul * self.u_prev[idx] + lam2 * lap) * inv_den;
                next[idx] = clamp_finite(raw, -12.0, 12.0, 12.0);
            }
        }
        self.u_prev = std::mem::replace(&mut self.u, next);
    }

    pub fn step(&mut self, dt_frame: f64) {
        if !dt_frame.is_finite() || dt_frame <= 0.0 {
            return;
        }
        self.steps += 1;
        self.t += self.params.dt.clamp(MIN_DT, MAX_DT);
        self.substep_fdtd();
        if self.invariant_ok() && self.discrete_energy() < 0.14 {
            let phase = (self.steps % 3) as f64;
            let cx = match self.scenario {
                WaveScenario::DoubleSlit => 9.5,
                _ => 18.0 + phase * 6.0,
            };
            self.add_gaussian(cx, 14.0, 2.4, 0.72);
        }
    }

    /// Peak absolute field amplitude `max |u|`, or `f64::INFINITY` if any cell is non-finite.
    pub fn peak_amplitude(&self) -> f64 {
        let mut peak = 0.0_f64;
        for (&a, &b) in self.u.iter().zip(&self.u_prev) {
            if !a.is_finite() || !b.is_finite() {
                return f64::INFINITY;
            }
            peak = peak.max(a.abs()).max(b.abs());
        }
        peak
    }

    /// Total discrete wave energy `E_kin + E_pot`.
    pub fn discrete_energy(&self) -> f64 {
        let lam = self.params.cfl();
        if !lam.is_finite() || lam <= 1e-6 {
            return f64::INFINITY;
        }
        let inv_lam2 = 1.0 / (lam * lam);
        let mut ke = 0.0_f64;
        let mut pe = 0.0_f64;
        for y in 0..NY - 1 {
            for x in 0..NX - 1 {
                let idx = cell_idx(x, y);
                let u0 = self.u[idx];
                let up = self.u_prev[idx];
                if !u0.is_finite() || !up.is_finite() {
                    return f64::INFINITY;
                }
                if self.wall[idx] == 0 {
                    let du = u0 - up;
                    ke += 0.5 * du * du * inv_lam2;
                }
                let gx = self.u[idx + 1] - u0;
                let gy = self.u[idx + NX] - u0;
                pe += 0.5 * (gx * gx + gy * gy);
            }
        }
        ke + pe
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_param_range("c", p.c, MIN_C, MAX_C)?;
        check_param_range("dt", p.dt, MIN_DT, MAX_DT)?;
        check_param_range("dx", p.dx, MIN_DX, MAX_DX)?;
        check_param_range("damping", p.damping, 0.0, MAX_DAMPING)?;
        check_param_range("max_energy", p.max_energy, MIN_MAX_ENERGY, MAX_MAX_ENERGY)?;

        let cfl = p.cfl();
        if !cfl.is_finite() || cfl > CFL_2D_LIMIT {
            return Err(format!("CFL={} > 0.7071 (2D limit)", fmt_fixed4(cfl)));
        }
        let peak = self.peak_amplitude();
        if !peak.is_finite() || peak > MAX_ABS_AMP {
            return Err(format!(
                "wave peak |u|={} > {}",
                fmt_fixed3(peak),
                fmt_fixed2(MAX_ABS_AMP)
            ));
        }
        let e = self.discrete_energy();
        if !e.is_finite() || e > p.max_energy {
            return Err(format!(
                "wave energy E={} > max_energy={}",
                fmt_fixed2(e),
                fmt_fixed2(p.max_energy)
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
                "OK: cfl={} <= 0.7071 E={}",
                fmt_fixed4(self.params.cfl()),
                fmt_fixed2(self.discrete_energy())
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "CFL={} E={} |u|={} t={}",
            fmt_fixed3(self.params.cfl()),
            fmt_fixed2(self.discrete_energy()),
            fmt_fixed2(self.peak_amplitude()),
            fmt_fixed2(self.t)
        )
    }
}

fn clamp_finite(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

fn sanitize_wave_cell(v: f64, is_wall: bool) -> f64 {
    if is_wall || !v.is_finite() {
        0.0
    } else {
        v.clamp(-1.8, 1.8)
    }
}

fn smooth_interior_pass(u: &mut [f64], wall: &[u8]) {
    let old = u.to_vec();
    for y in 1..NY - 1 {
        for x in 1..NX - 1 {
            let idx = cell_idx(x, y);
            let open = f64::from(u8::from(wall[idx] == 0));
            let smoothed = 0.5 * old[idx]
                + 0.125 * (old[idx - 1] + old[idx + 1] + old[idx - NX] + old[idx + NX]);
            u[idx] = open * smoothed + (1.0 - open) * u[idx];
        }
    }
}

/// Project wave speed / time-step parameters inside the 2D CFL cone and sanitize the `(u, u_prev)` wave field.
pub fn project_and_recover(params: &mut Wave2dParams, sim: &mut Wave2dSim) {
    params.c = clamp_f64_scaled(params.c, MIN_C, MAX_C, 12.0, 1000.0);
    params.dx = clamp_f64_scaled(params.dx, MIN_DX, MAX_DX, 1.0, 1000.0);
    params.damping = clamp_f64_scaled(params.damping, 0.0, MAX_DAMPING, 0.005, 1000.0);
    params.max_energy = clamp_f64_scaled(
        params.max_energy,
        MIN_MAX_ENERGY,
        MAX_MAX_ENERGY,
        40.0,
        1000.0,
    );
    let dt_clamped = clamp_f64_scaled(params.dt, MIN_DT, MAX_DT, 0.04, 10000.0);
    let dt_cfl_max =
        (((CFL_SAFE_PROJ * params.dx / params.c) * 10000.0).floor() / 10000.0).max(MIN_DT);
    params.dt = dt_clamped.min(dt_cfl_max);
    sim.params = *params;

    for idx in 0..CELLS {
        let w = sim.wall[idx] != 0;
        sim.u[idx] = sanitize_wave_cell(sim.u[idx], w);
        sim.u_prev[idx] = sanitize_wave_cell(sim.u_prev[idx], w);
    }
    smooth_interior_pass(&mut sim.u, &sim.wall);
    smooth_interior_pass(&mut sim.u_prev, &sim.wall);

    let e = sim.discrete_energy();
    let target_e = 0.60 * params.max_energy;
    if e > target_e && e.is_finite() {
        let scale = (target_e / e).sqrt();
        for idx in 0..CELLS {
            sim.u[idx] *= scale;
            sim.u_prev[idx] *= scale;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_scenarios_and_cfl_stability_work() {
        let p = Wave2dParams::default();
        assert!(p.bounds_valid());
        assert!(p.cfl() < CFL_2D_LIMIT);
        let spec = p.to_spec();
        assert_eq!(Wave2dParams::from_spec(&spec).unwrap(), p);
        assert!(Wave2dParams::from_spec("unknown=1").is_err());
        assert!(Wave2dParams::from_spec("c=12.0").is_err());

        for sc in [
            WaveScenario::CentralDrop,
            WaveScenario::DoubleSlit,
            WaveScenario::TwinSources,
        ] {
            let mut sim = Wave2dSim::new(sc);
            assert!(!sc.label().is_empty());
            for _ in 0..320 {
                sim.step(1.0 / 60.0);
                assert!(sim.invariant_ok(), "{}", sim.invariant_text());
            }
            assert!(sim.discrete_energy() > 0.05);
        }

        let mut sim = Wave2dSim::new(WaveScenario::CentralDrop);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, WaveScenario::DoubleSlit);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, WaveScenario::TwinSources);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, WaveScenario::CentralDrop);
        assert!(sim.metric_text().contains("CFL="));

        // Low-energy replenishment branch
        sim.u.fill(0.0);
        sim.u_prev.fill(0.0);
        sim.step(1.0 / 60.0);
        assert!(sim.discrete_energy() > 0.1);
        sim.scenario = WaveScenario::DoubleSlit;
        sim.u.fill(0.0);
        sim.u_prev.fill(0.0);
        sim.step(1.0 / 60.0);
        assert!(sim.discrete_energy() > 0.1);
        sim.step(f64::NAN);
    }

    #[test]
    fn cfl_violation_wave_blowup_and_manifold_recovery_work() {
        let mut sim = Wave2dSim::new(WaveScenario::CentralDrop);
        let mut bad = Wave2dParams {
            c: 24.000,
            dt: 0.0800,
            dx: 1.000,
            damping: 0.005,
            max_energy: 40.000,
        };
        assert!(!bad.bounds_valid());
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("CFL=1.9200 > 0.7071"));

        // Stepping past 2D CFL stays numerically guarded and remains falsified
        for _ in 0..25 {
            sim.step(1.0 / 60.0);
        }
        assert!(!sim.invariant_ok());

        // Inject NaN / extreme amplitude / huge energy to test every contract & recovery path
        sim.params = Wave2dParams::default();
        sim.u[cell_idx(12, 12)] = f64::NAN;
        assert!(!sim.peak_amplitude().is_finite());
        assert!(!sim.discrete_energy().is_finite());
        assert!(sim.invariant_text().contains("wave peak"));

        sim.u.fill(0.0);
        sim.u_prev.fill(0.0);
        for y in 4..24 {
            for x in 4..44 {
                sim.u[cell_idx(x, y)] = if (x + y) % 2 == 0 { 1.8 } else { -1.8 };
                sim.u_prev[cell_idx(x, y)] = -sim.u[cell_idx(x, y)];
            }
        }
        assert!(sim.invariant_text().contains("wave energy"));

        sim.u[cell_idx(12, 12)] = f64::NAN;
        sim.u_prev[cell_idx(12, 12)] = f64::INFINITY;
        sim.params.dx = -1.0;
        sim.params.damping = f64::NAN;
        sim.params.dt = f64::NAN;
        assert!(!sim.params.cfl().is_finite());
        assert!(!sim.discrete_energy().is_finite());
        sim.substep_fdtd();

        project_and_recover(&mut bad, &mut sim);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        assert!(bad.cfl() <= CFL_2D_LIMIT);
        assert!(bad.dt <= 0.0292);
        assert!(sim.discrete_energy() <= bad.max_energy);
    }
}

#[cfg(test)]
mod substep_coeffs_pin_tests {
    use super::*;

    fn coeffs(dt: f64, damping: f64) -> (f64, f64, f64) {
        let mut sim = Wave2dSim::new(WaveScenario::CentralDrop);
        sim.params = Wave2dParams {
            c: 12.0,
            dt,
            dx: 1.0,
            damping,
            max_energy: 40.0,
        };
        sim.substep_coeffs()
    }

    #[test]
    fn substep_coeffs_pins_lam_damping_and_dt_caps() {
        // lam = 12 * 0.19 = 2.28, below the 2.4 cap (5 percent under it)
        let (lam2_below, prev_below, _) = coeffs(0.19, 0.005);
        assert!((lam2_below - 5.1984).abs() < 1e-9);
        assert!((prev_below - 0.999_525).abs() < 1e-9);

        // lam = 12 * 0.21 = 2.52 clamps to 2.4; dt clamps to MAX_DT 0.2
        let (lam2_capped, prev_dt_capped, _) = coeffs(0.21, 0.005);
        assert!((lam2_capped - 5.76).abs() < 1e-9);
        assert!((prev_dt_capped - 0.9995).abs() < 1e-9);

        // damping 0.525 clamps to 0.5
        let (_, prev_damp_capped, inv_den_capped) = coeffs(0.04, 0.525);
        assert!((prev_damp_capped - 0.99).abs() < 1e-9);
        assert!((inv_den_capped - 0.990_099_0).abs() < 1e-6);

        // damping 0.475 is below the 0.5 cap, used as-is
        let (_, prev_damp_below, inv_den_below) = coeffs(0.04, 0.475);
        assert!((prev_damp_below - 0.9905).abs() < 1e-9);
        assert!((inv_den_below - 0.990_589_4).abs() < 1e-6);
    }
}

#[cfg(test)]
mod wave_sanitize_slit_edges {
    use super::*;

    #[test]
    fn sanitize_clamps_at_plus_and_minus_1_8() {
        assert!((sanitize_wave_cell(1.8, false) - 1.8).abs() < 1e-12);
        assert!((sanitize_wave_cell(-1.8, false) + 1.8).abs() < 1e-12);
        assert!((sanitize_wave_cell(1.81, false) - 1.8).abs() < 1e-12);
        assert!((sanitize_wave_cell(-1.81, false) + 1.8).abs() < 1e-12);
    }

    #[test]
    fn sanitize_keeps_values_inside_bound() {
        assert!((sanitize_wave_cell(1.79, false) - 1.79).abs() < 1e-12);
    }

    #[test]
    fn sanitize_zeroes_wall_cells() {
        assert!(sanitize_wave_cell(1.0, true).abs() < 1e-12);
    }

    #[test]
    fn double_slit_open_rows_at_8_10_17_19() {
        let wall = build_walls(WaveScenario::DoubleSlit);
        assert_eq!(wall[cell_idx(18, 8)], 0);
        assert_eq!(wall[cell_idx(18, 10)], 0);
        assert_eq!(wall[cell_idx(18, 17)], 0);
        assert_eq!(wall[cell_idx(18, 19)], 0);
    }

    #[test]
    fn double_slit_wall_rows_at_7_11_16_20() {
        let wall = build_walls(WaveScenario::DoubleSlit);
        assert_eq!(wall[cell_idx(18, 7)], 1);
        assert_eq!(wall[cell_idx(18, 11)], 1);
        assert_eq!(wall[cell_idx(18, 16)], 1);
        assert_eq!(wall[cell_idx(18, 20)], 1);
    }
}
