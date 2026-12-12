//! Gray-Scott Reaction-Diffusion (`sim-reaction-diffusion-gs-v1`): `(u, v)` concentration bounds in `[0, 1]` & `(F, k)` stability manifold.

use crate::common::{
    clamp_f64_scaled, fmt_fixed2, fmt_fixed3, fmt_fixed4, parse_f64_decimal, parse_kv_pairs,
};

pub const NX: usize = 48;
pub const NY: usize = 28;
pub const CELLS: usize = NX * NY;

pub const MIN_F: f64 = 0.0100;
pub const MAX_F: f64 = 0.0900;
pub const MIN_K: f64 = 0.0300;
pub const MAX_K: f64 = 0.0750;
pub const MIN_DU: f64 = 0.0400;
pub const MAX_DU: f64 = 0.3000;
pub const MIN_DV: f64 = 0.0100;
pub const MAX_DV: f64 = 0.2200;
pub const MIN_DT: f64 = 0.100;
pub const MAX_DT: f64 = 1.200;
pub const DIFF_CFL_LIMIT: f64 = 0.9600;
pub const SUBSTEPS: usize = 4;

/// Editable Gray-Scott reaction-diffusion parameters (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ReactionParams {
    pub f: f64,
    pub k: f64,
    pub du: f64,
    pub dv: f64,
    pub dt: f64,
}

impl Default for ReactionParams {
    fn default() -> Self {
        Self::for_scenario(ReactionScenario::CoralLabyrinth)
    }
}

impl ReactionParams {
    /// Canonical parameters for each Gray-Scott Turing regime.
    pub fn for_scenario(sc: ReactionScenario) -> Self {
        let (f, k) = match sc {
            ReactionScenario::CoralLabyrinth => (0.0545, 0.0620),
            ReactionScenario::MitosisSpots => (0.0367, 0.0649),
            ReactionScenario::SolitonWorms => (0.0300, 0.0600),
        };
        Self {
            f,
            k,
            du: 0.1600,
            dv: 0.0800,
            dt: 1.000,
        }
    }

    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "f={}\nk={}\ndu={}\ndv={}\ndt={}",
            fmt_fixed4(self.f),
            fmt_fixed4(self.k),
            fmt_fixed4(self.du),
            fmt_fixed4(self.dv),
            fmt_fixed3(self.dt),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["f", "k", "du", "dv", "dt"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_f64_decimal(&val);
        }
        Ok(Self {
            f: slots[0].ok_or("missing/invalid f")?,
            k: slots[1].ok_or("missing/invalid k")?,
            du: slots[2].ok_or("missing/invalid du")?,
            dv: slots[3].ok_or("missing/invalid dv")?,
            dt: slots[4].ok_or("missing/invalid dt")?,
        })
    }

    /// Saddle-node + spatial Turing upper bound on `k` as a function of `f`.
    pub fn k_upper_bound(f: f64) -> f64 {
        if !f.is_finite() || f <= 0.0 {
            return MIN_K;
        }
        let raw = 0.5 * f.sqrt() - f + 0.013;
        raw.clamp(MIN_K, MAX_K)
    }

    /// Explicit 2D diffusion stability number `4 * D_u * dt`.
    pub fn diff_number(&self) -> f64 {
        if !self.du.is_finite() || !self.dt.is_finite() {
            return f64::INFINITY;
        }
        4.0 * self.du * self.dt
    }

    /// Return `true` when `(F, k)` and `(du, dv, dt)` satisfy stability bounds.
    pub fn bounds_valid(&self) -> bool {
        let in_box = [
            (self.f, MIN_F, MAX_F),
            (self.k, MIN_K, MAX_K),
            (self.du, MIN_DU, MAX_DU),
            (self.dv, MIN_DV, MAX_DV),
            (self.dt, MIN_DT, MAX_DT),
        ]
        .into_iter()
        .all(|(v, lo, hi)| v.is_finite() && v >= lo && v <= hi);
        in_box
            && self.k <= Self::k_upper_bound(self.f) + 1e-12
            && self.dv <= 0.90 * self.du + 1e-12
            && self.diff_number() <= DIFF_CFL_LIMIT + 1e-12
    }
}

/// Interactive Turing pattern regimes for Gray-Scott reaction-diffusion.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReactionScenario {
    CoralLabyrinth,
    MitosisSpots,
    SolitonWorms,
}

impl ReactionScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::CoralLabyrinth => "Scenario: Coral Labyrinth",
            Self::MitosisSpots => "Scenario: Mitosis Spots",
            Self::SolitonWorms => "Scenario: Soliton Worms",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::CoralLabyrinth => Self::MitosisSpots,
            Self::MitosisSpots => Self::SolitonWorms,
            Self::SolitonWorms => Self::CoralLabyrinth,
        }
    }
}

fn cell_idx(x: usize, y: usize) -> usize {
    y * NX + x
}

fn clamp_box(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if !v.is_finite() {
        return fallback;
    }
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn check_range4(name: &str, val: f64, lo: f64, hi: f64) -> Result<(), String> {
    if !val.is_finite() || val < lo || val > hi {
        return Err(format!(
            "{name}={} out of [{}, {}]",
            fmt_fixed4(val),
            fmt_fixed4(lo),
            fmt_fixed4(hi)
        ));
    }
    Ok(())
}

/// Pure-Rust periodic 2D Gray-Scott PDE solver and concentration/stability verifier.
#[derive(Clone, Debug)]
pub struct ReactionDiffusionSim {
    pub params: ReactionParams,
    pub scenario: ReactionScenario,
    pub u: Vec<f64>,
    pub v: Vec<f64>,
    pub t: f64,
    pub steps: u64,
}

impl ReactionDiffusionSim {
    pub fn new(scenario: ReactionScenario) -> Self {
        Self::with_params(scenario, ReactionParams::for_scenario(scenario))
    }

    fn with_params(scenario: ReactionScenario, params: ReactionParams) -> Self {
        let mut sim = Self {
            params,
            scenario,
            u: vec![1.0; CELLS],
            v: vec![0.0; CELLS],
            t: 0.0,
            steps: 0,
        };
        sim.seed_scenario();
        sim
    }

    fn seed_patch(&mut self, cx: usize, cy: usize, rad: usize) {
        let x0 = cx.saturating_sub(rad);
        let x1 = (cx + rad).min(NX - 1);
        let y0 = cy.saturating_sub(rad);
        let y1 = (cy + rad).min(NY - 1);
        for y in y0..=y1 {
            for x in x0..=x1 {
                let idx = cell_idx(x, y);
                self.u[idx] = 0.45;
                self.v[idx] = 0.32;
            }
        }
    }

    fn seed_scenario(&mut self) {
        self.u.fill(1.0);
        self.v.fill(0.0);
        match self.scenario {
            ReactionScenario::CoralLabyrinth => {
                self.seed_patch(16, 14, 2);
                self.seed_patch(24, 10, 2);
                self.seed_patch(31, 16, 2);
            }
            ReactionScenario::MitosisSpots => {
                self.seed_patch(13, 9, 2);
                self.seed_patch(35, 9, 2);
                self.seed_patch(13, 19, 2);
                self.seed_patch(35, 19, 2);
            }
            ReactionScenario::SolitonWorms => {
                self.seed_patch(24, 14, 3);
                self.seed_patch(19, 14, 1);
                self.seed_patch(29, 14, 1);
            }
        }
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::with_params(sc, ReactionParams::for_scenario(sc));
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: ReactionParams) {
        self.params = next;
    }

    fn substep(&mut self) {
        let du = clamp_box(self.params.du, 0.0, 2.0, 0.20);
        let dv = clamp_box(self.params.dv, 0.0, 2.0, 0.10);
        let f = clamp_box(self.params.f, -0.5, 1.0, 0.0545);
        let k = clamp_box(self.params.k, -0.5, 1.0, 0.0620);
        let h = 0.5 * clamp_box(self.params.dt, 0.05, 4.0, 1.0);

        let mut next_u = vec![0.0; CELLS];
        let mut next_v = vec![0.0; CELLS];
        for y in 0..NY {
            let ym = if y == 0 { NY - 1 } else { y - 1 };
            let yp = if y + 1 == NY { 0 } else { y + 1 };
            for x in 0..NX {
                let xm = if x == 0 { NX - 1 } else { x - 1 };
                let xp = if x + 1 == NX { 0 } else { x + 1 };
                let idx = cell_idx(x, y);
                let uc = self.u[idx];
                let vc = self.v[idx];
                let lap_u = self.u[cell_idx(xm, y)]
                    + self.u[cell_idx(xp, y)]
                    + self.u[cell_idx(x, ym)]
                    + self.u[cell_idx(x, yp)]
                    - 4.0 * uc;
                let lap_v = self.v[cell_idx(xm, y)]
                    + self.v[cell_idx(xp, y)]
                    + self.v[cell_idx(x, ym)]
                    + self.v[cell_idx(x, yp)]
                    - 4.0 * vc;
                let uvv = uc * vc * vc;
                let ru = uc + h * (du * lap_u - uvv + f * (1.0 - uc));
                let rv = vc + h * (dv * lap_v + uvv - (f + k) * vc);
                next_u[idx] = clamp_box(ru, -4.0, 4.0, 4.0);
                next_v[idx] = clamp_box(rv, -4.0, 4.0, 4.0);
            }
        }
        self.u = next_u;
        self.v = next_v;
    }

    pub fn step(&mut self, dt_frame: f64) {
        if !dt_frame.is_finite() || dt_frame <= 0.0 {
            return;
        }
        self.steps += 1;
        let step_dt = clamp_box(self.params.dt, MIN_DT, MAX_DT, 1.0);
        self.t += step_dt * 2.0;
        for _ in 0..SUBSTEPS {
            self.substep();
        }
    }

    /// Range `(min, max)` across all cells in field `buf`, or `(NAN, NAN)` if non-finite.
    pub fn field_extrema(buf: &[f64]) -> (f64, f64) {
        let mut lo = f64::INFINITY;
        let mut hi = f64::NEG_INFINITY;
        for &val in buf {
            if !val.is_finite() {
                return (f64::NAN, f64::NAN);
            }
            if val < lo {
                lo = val;
            }
            if val > hi {
                hi = val;
            }
        }
        (lo, hi)
    }

    pub fn u_min(&self) -> f64 {
        Self::field_extrema(&self.u).0
    }

    pub fn v_max(&self) -> f64 {
        Self::field_extrema(&self.v).1
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_range4("f", p.f, MIN_F, MAX_F)?;
        check_range4("k", p.k, MIN_K, MAX_K)?;
        check_range4("du", p.du, MIN_DU, MAX_DU)?;
        check_range4("dv", p.dv, MIN_DV, MAX_DV)?;
        check_range4("dt", p.dt, MIN_DT, MAX_DT)?;
        let k_up = ReactionParams::k_upper_bound(p.f);
        if p.k > k_up + 1e-12 {
            return Err(format!(
                "(F,k)=({},{}) exceeds stability k<={}",
                fmt_fixed4(p.f),
                fmt_fixed4(p.k),
                fmt_fixed4(k_up)
            ));
        }
        if p.dv > 0.90 * p.du + 1e-12 {
            return Err(format!(
                "dv={} exceeds 0.90*du={}",
                fmt_fixed4(p.dv),
                fmt_fixed4(0.90 * p.du)
            ));
        }
        let dnum = p.diff_number();
        if !dnum.is_finite() || dnum > DIFF_CFL_LIMIT + 1e-12 {
            return Err(format!(
                "4*du*dt={} > 0.9600 diffusion stability",
                fmt_fixed4(dnum)
            ));
        }
        Ok(())
    }

    fn unit_bounds_ok(lo: f64, hi: f64) -> bool {
        lo.is_finite() && hi.is_finite() && lo >= 0.0 && hi <= 1.0
    }

    fn concentration_contract_error(&self) -> Result<(), String> {
        let (u_lo, u_hi) = Self::field_extrema(&self.u);
        let (v_lo, v_hi) = Self::field_extrema(&self.v);
        if !Self::unit_bounds_ok(u_lo, u_hi) || !Self::unit_bounds_ok(v_lo, v_hi) {
            return Err(format!(
                "concentration out of [0,1]: u=[{},{}] v=[{},{}]",
                fmt_fixed3(u_lo),
                fmt_fixed3(u_hi),
                fmt_fixed3(v_lo),
                fmt_fixed3(v_hi)
            ));
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        self.concentration_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: F={} k={} u,v in [0,1] v_max={}",
                fmt_fixed4(self.params.f),
                fmt_fixed4(self.params.k),
                fmt_fixed3(self.v_max())
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "F={} k={} u_min={} v_max={} t={}",
            fmt_fixed4(self.params.f),
            fmt_fixed4(self.params.k),
            fmt_fixed3(self.u_min()),
            fmt_fixed3(self.v_max()),
            fmt_fixed2(self.t)
        )
    }
}

fn floor4(v: f64) -> f64 {
    (v * 10_000.0).floor() / 10_000.0
}

fn floor3(v: f64) -> f64 {
    (v * 1000.0).floor() / 1000.0
}

/// Project `(F, k)` and diffusion rates `(du, dv, dt)` onto the Gray-Scott stability manifold and clamp `(u, v)` to `[0, 1]`.
pub fn project_and_recover(params: &mut ReactionParams, sim: &mut ReactionDiffusionSim) {
    params.f = clamp_f64_scaled(params.f, MIN_F, MAX_F, 0.0545, 10_000.0);
    let k_up = floor4(ReactionParams::k_upper_bound(params.f)).max(MIN_K);
    params.k = clamp_f64_scaled(params.k, MIN_K, k_up, 0.0620_f64.min(k_up), 10_000.0);
    params.du = clamp_f64_scaled(params.du, MIN_DU, MAX_DU, 0.1600, 10_000.0);
    let dv_up = floor4((0.90 * params.du).min(MAX_DV)).max(MIN_DV);
    params.dv = clamp_f64_scaled(
        params.dv,
        MIN_DV,
        dv_up,
        (0.5 * params.du).min(dv_up),
        10_000.0,
    );
    let dt_up = floor3((DIFF_CFL_LIMIT / (4.0 * params.du)).min(MAX_DT)).max(MIN_DT);
    params.dt = clamp_f64_scaled(params.dt, MIN_DT, dt_up, dt_up, 1000.0);
    sim.params = *params;

    let mut had_non_finite = false;
    for idx in 0..CELLS {
        let u = sim.u[idx];
        let v = sim.v[idx];
        if !u.is_finite() || !v.is_finite() {
            had_non_finite = true;
        }
        sim.u[idx] = clamp_box(u, 0.0, 1.0, 1.0);
        sim.v[idx] = clamp_box(v, 0.0, 1.0, 0.0);
    }
    if had_non_finite && sim.v_max() < 0.01 {
        sim.seed_patch(NX / 2, NY / 2, 2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_scenarios_and_concentration_bounds_work() {
        let p = ReactionParams::default();
        assert!(p.bounds_valid());
        let spec = p.to_spec();
        assert_eq!(ReactionParams::from_spec(&spec).unwrap(), p);
        assert!(ReactionParams::from_spec("unknown=1").is_err());
        assert!(ReactionParams::from_spec("f=0.0545").is_err());
        assert_eq!(ReactionParams::k_upper_bound(f64::NAN), MIN_K);
        assert_eq!(ReactionParams::k_upper_bound(0.0010), MIN_K);
        assert_eq!(ReactionParams::k_upper_bound(0.0625), MAX_K);

        for sc in [
            ReactionScenario::CoralLabyrinth,
            ReactionScenario::MitosisSpots,
            ReactionScenario::SolitonWorms,
        ] {
            let mut sim = ReactionDiffusionSim::new(sc);
            assert!(!sc.label().is_empty());
            for _ in 0..160 {
                sim.step(1.0 / 60.0);
                assert!(sim.invariant_ok(), "{}", sim.invariant_text());
            }
            assert!(sim.v_max() > 0.05);
        }

        let mut sim = ReactionDiffusionSim::new(ReactionScenario::CoralLabyrinth);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, ReactionScenario::MitosisSpots);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, ReactionScenario::SolitonWorms);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, ReactionScenario::CoralLabyrinth);
        assert!(sim.metric_text().contains("v_max="));
        assert!(sim.invariant_text().starts_with("OK: F="));
        sim.step(f64::NAN);
    }

    #[test]
    fn fk_diffusion_falsification_and_manifold_recovery_work() {
        let mut sim = ReactionDiffusionSim::new(ReactionScenario::CoralLabyrinth);
        let mut bad = ReactionParams {
            f: 0.1600,
            k: 0.0950,
            du: 0.4500,
            dv: 0.2500,
            dt: 1.500,
        };
        assert!(!bad.bounds_valid());
        sim.apply_params(bad);
        assert!(sim.invariant_text().starts_with("FALSIFIED: f="));

        bad.f = 0.0150;
        bad.k = 0.0720;
        bad.du = 0.2000;
        bad.dv = 0.1000;
        bad.dt = 1.000;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("exceeds stability"));

        bad.f = 0.0545;
        bad.k = 0.0620;
        bad.du = 0.1600;
        bad.dv = 0.1700;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("0.90*du"));

        bad.dv = 0.0500;
        bad.du = 0.2800;
        bad.dt = 1.000;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("0.9600"));

        bad.du = 0.2000;
        sim.apply_params(bad);
        sim.u[0] = 1.45;
        sim.v[1] = -0.25;
        assert!(sim.invariant_text().contains("concentration out of [0,1]"));

        sim.u[0] = f64::NAN;
        sim.v[1] = f64::INFINITY;
        assert!(!sim.u_min().is_finite());
        assert!(!sim.v_max().is_finite());

        let mut nan_p = ReactionParams {
            f: f64::NAN,
            k: 0.0950,
            du: 0.5000,
            dv: 0.3000,
            dt: f64::NAN,
        };
        assert!(!nan_p.diff_number().is_finite());
        sim.u.fill(f64::NAN);
        sim.v.fill(f64::NAN);
        sim.u[0] = -0.5;
        sim.v[0] = -0.5;
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        assert!(nan_p.bounds_valid());
        assert!(sim.v_max() > 0.1);
    }
}

#[cfg(test)]
mod dv_and_cfl_edges {
    use super::*;

    const BASE: ReactionParams = ReactionParams {
        f: 0.0545,
        k: 0.0620,
        du: 0.2,
        dv: 0.18,
        dt: 1.0,
    };

    #[test]
    fn dv_exactly_ninety_percent_of_du_accepted() {
        assert!(BASE.bounds_valid());
    }

    #[test]
    fn dv_five_percent_above_ninety_percent_of_du_refused() {
        let over = ReactionParams { dv: 0.189, ..BASE };
        assert!(BASE.bounds_valid());
        assert!(!over.bounds_valid());
    }

    #[test]
    fn diff_number_exactly_at_cfl_limit_accepted() {
        let at = ReactionParams {
            du: 0.2,
            dt: 1.2,
            ..BASE
        };
        assert!(at.bounds_valid());
    }

    #[test]
    fn diff_number_five_percent_above_cfl_limit_refused() {
        let over = ReactionParams {
            du: 0.21,
            dt: 1.2,
            ..BASE
        };
        assert!(!over.bounds_valid());
    }
}
