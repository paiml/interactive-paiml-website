//! Brachistochrone Race (`sim-brachistochrone-v1`): cycloid minimum-time optimality `T_cycloid < T_parabola < T_line` & mechanical energy conservation `E == E0`.

use crate::common::{
    check_param_range, clamp_f64_scaled, fmt_fixed3, parse_f64_decimal, parse_kv_pairs,
};

pub const MIN_GRAVITY: f64 = 2.000;
pub const MAX_GRAVITY: f64 = 25.000;
pub const MIN_SPAN_X: f64 = 2.000;
pub const MAX_SPAN_X: f64 = 8.000;
pub const MIN_DROP_Y: f64 = 1.000;
pub const MAX_DROP_Y: f64 = 4.000;
pub const MIN_CURVATURE: f64 = 0.950;
pub const MAX_CURVATURE: f64 = 1.050;
pub const S_INIT: f64 = 1e-4;
pub const HISTORY_LEN: usize = 96;
pub const PODIUM_HOLD_SECS: f64 = 1.25;

/// Editable parameters for Brachistochrone Race (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BrachistochroneParams {
    pub gravity: f64,
    pub span_x: f64,
    pub drop_y: f64,
    pub curvature: f64,
    pub friction: f64,
}

impl Default for BrachistochroneParams {
    fn default() -> Self {
        Self {
            gravity: 9.810,
            span_x: 5.000,
            drop_y: 2.500,
            curvature: 1.000,
            friction: 0.000,
        }
    }
}

impl BrachistochroneParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "gravity={}\nspan_x={}\ndrop_y={}\ncurvature={}\nfriction={}",
            fmt_fixed3(self.gravity),
            fmt_fixed3(self.span_x),
            fmt_fixed3(self.drop_y),
            fmt_fixed3(self.curvature),
            fmt_fixed3(self.friction),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["gravity", "span_x", "drop_y", "curvature", "friction"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_f64_decimal(&val);
        }
        Ok(Self {
            gravity: slots[0].ok_or("missing/invalid gravity")?,
            span_x: slots[1].ok_or("missing/invalid span_x")?,
            drop_y: slots[2].ok_or("missing/invalid drop_y")?,
            curvature: slots[3].ok_or("missing/invalid curvature")?,
            friction: slots[4].ok_or("missing/invalid friction")?,
        })
    }

    /// Return `true` when parameters lie inside the conservative cycloid manifold.
    pub fn bounds_valid(&self) -> bool {
        let checks = [
            (self.gravity, MIN_GRAVITY, MAX_GRAVITY),
            (self.span_x, MIN_SPAN_X, MAX_SPAN_X),
            (self.drop_y, MIN_DROP_Y, MAX_DROP_Y),
            (self.curvature, MIN_CURVATURE, MAX_CURVATURE),
            (self.friction, 0.0, 1e-9),
        ];
        checks
            .into_iter()
            .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
    }
}

/// Interactive initial configurations for Brachistochrone Race.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BrachistochroneScenario {
    ClassicRace,
    DeepTautochrone,
    MarsDrop,
}

impl BrachistochroneScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::ClassicRace => "Scenario: Classic Race (5m x 2.5m)",
            Self::DeepTautochrone => "Scenario: Deep Tautochrone (6m x 2m)",
            Self::MarsDrop => "Scenario: Mars Drop (4m x 3m)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::ClassicRace => Self::DeepTautochrone,
            Self::DeepTautochrone => Self::MarsDrop,
            Self::MarsDrop => Self::ClassicRace,
        }
    }

    pub fn params(self) -> BrachistochroneParams {
        match self {
            Self::ClassicRace => BrachistochroneParams::default(),
            Self::DeepTautochrone => BrachistochroneParams {
                gravity: 9.810,
                span_x: 6.000,
                drop_y: 2.000,
                curvature: 1.000,
                friction: 0.000,
            },
            Self::MarsDrop => BrachistochroneParams {
                gravity: 3.720,
                span_x: 4.000,
                drop_y: 3.000,
                curvature: 1.000,
                friction: 0.000,
            },
        }
    }
}

/// Solved cycloid endpoint angle `theta_f` and rolling circle radius `R`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CycloidGeom {
    pub theta_f: f64,
    pub radius: f64,
}

/// Solve `(theta - sin(theta)) / (1 - cos(theta)) = span_x / drop_y` via bisection on `(0, 2*pi)`.
pub fn solve_cycloid(span_x: f64, drop_y: f64) -> CycloidGeom {
    let sx = if span_x.is_finite() && span_x > 0.1 {
        span_x
    } else {
        5.0
    };
    let dy = if drop_y.is_finite() && drop_y > 0.1 {
        drop_y
    } else {
        2.5
    };
    let target = sx / dy;
    let mut lo = 1e-4_f64;
    let mut hi = core::f64::consts::TAU - 1e-4;
    for _ in 0..56 {
        let mid = 0.5 * (lo + hi);
        let ratio = (mid - mid.sin()) / (1.0 - mid.cos()).max(1e-12);
        if ratio < target {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    let theta_f = 0.5 * (lo + hi);
    let radius = dy / (1.0 - theta_f.cos()).max(1e-12);
    CycloidGeom { theta_f, radius }
}

/// Evaluate `(x, y, dx/ds, dy/ds)` along track `0=Cycloid`, `1=Parabola`, `2=Line` for `s in [0, 1]`.
pub fn eval_track(
    track: usize,
    s: f64,
    params: &BrachistochroneParams,
    geom: CycloidGeom,
) -> (f64, f64, f64, f64) {
    let sc = s.clamp(0.0, 1.0);
    match track {
        0 => {
            let th = sc * geom.theta_f;
            let (st, ct) = th.sin_cos();
            let x = geom.radius * (th - st);
            let yc = geom.radius * (1.0 - ct);
            let dx_ds = geom.radius * (1.0 - ct) * geom.theta_f;
            let dy_cyc = geom.radius * st * geom.theta_f;
            let k = if params.curvature.is_finite() {
                params.curvature.clamp(-4.0, 4.0)
            } else {
                1.0
            };
            let alpha = 0.9 * (1.0 - k);
            let env = 1.0 + alpha * (1.0 - sc);
            let y = yc * env;
            let dy_ds = dy_cyc * env - alpha * yc;
            (x, y, dx_ds, dy_ds)
        }
        1 => (
            params.span_x * sc,
            params.drop_y * (1.55 * sc - 0.55 * sc * sc),
            params.span_x,
            params.drop_y * (1.55 - 1.10 * sc),
        ),
        _ => (
            params.span_x * sc,
            params.drop_y * sc,
            params.span_x,
            params.drop_y,
        ),
    }
}

fn valid_race_geometry(params: &BrachistochroneParams) -> bool {
    params.gravity.is_finite()
        && params.gravity > 0.0
        && params.span_x.is_finite()
        && params.drop_y.is_finite()
        && params.drop_y > 0.0
}

fn quadrature_time(track: usize, params: &BrachistochroneParams, geom: CycloidGeom) -> f64 {
    let panels = 160usize;
    let du = 1.0 / (panels as f64);
    let mut sum = 0.0_f64;
    for i in 0..panels {
        let u = (i as f64 + 0.5) * du;
        let (_, y, dx_ds, dy_ds) = eval_track(track, u * u, params, geom);
        if !y.is_finite() || y <= 0.0 {
            return f64::INFINITY;
        }
        let sigma = (dx_ds * dx_ds + dy_ds * dy_ds).sqrt();
        sum += 2.0 * u * du * sigma / (2.0 * params.gravity * y).sqrt();
    }
    sum
}

/// Compute analytical/quadrature frictionless descent time for track `0=Cycloid`, `1=Parabola`, `2=Line`.
pub fn descent_time(track: usize, params: &BrachistochroneParams, geom: CycloidGeom) -> f64 {
    if !valid_race_geometry(params) {
        return f64::INFINITY;
    }
    if track == 0 && (params.curvature - 1.0).abs() <= 1e-9 {
        return geom.theta_f * (geom.radius / params.gravity).sqrt();
    }
    if track == 2 {
        let len2 = params.span_x * params.span_x + params.drop_y * params.drop_y;
        return (2.0 * len2 / (params.gravity * params.drop_y)).sqrt();
    }
    quadrature_time(track, params, geom)
}

/// Single sliding bead state `(s in [S_INIT, 1], tangential speed v)`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeadState {
    pub s: f64,
    pub v: f64,
    pub finished_at: Option<f64>,
}

impl BeadState {
    fn start(track: usize, params: &BrachistochroneParams, geom: CycloidGeom) -> Self {
        let (_, y, _, _) = eval_track(track, S_INIT, params, geom);
        let v0 = if params.gravity.is_finite() && params.gravity > 0.0 && y > 0.0 {
            (2.0 * params.gravity * y).sqrt()
        } else {
            0.0
        };
        Self {
            s: S_INIT,
            v: v0,
            finished_at: None,
        }
    }

    /// Specific mechanical energy `0.5 * v^2 + g * (Y - y(s))`.
    pub fn energy(self, track: usize, params: &BrachistochroneParams, geom: CycloidGeom) -> f64 {
        let (_, y, _, _) = eval_track(track, self.s, params, geom);
        0.5 * self.v * self.v + params.gravity * (params.drop_y - y)
    }
}

/// Pure-Rust Brachistochrone Race solver comparing Cycloid, Parabola, and Straight Line tracks.
#[derive(Clone, Debug)]
pub struct BrachistochroneSim {
    pub params: BrachistochroneParams,
    pub scenario: BrachistochroneScenario,
    pub geom: CycloidGeom,
    pub beads: [BeadState; 3],
    pub t: f64,
    pub podium_timer: f64,
    pub race_num: u32,
    pub steps: u64,
    pub hist_e: [f32; HISTORY_LEN],
    pub hist_head: usize,
}

impl BrachistochroneSim {
    pub fn new(scenario: BrachistochroneScenario) -> Self {
        let params = scenario.params();
        Self::with_params(scenario, params)
    }

    fn with_params(scenario: BrachistochroneScenario, params: BrachistochroneParams) -> Self {
        let geom = solve_cycloid(params.span_x, params.drop_y);
        let beads = [
            BeadState::start(0, &params, geom),
            BeadState::start(1, &params, geom),
            BeadState::start(2, &params, geom),
        ];
        Self {
            params,
            scenario,
            geom,
            beads,
            t: 0.0,
            podium_timer: 0.0,
            race_num: 1,
            steps: 0,
            hist_e: [1.0; HISTORY_LEN],
            hist_head: 0,
        }
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::new(sc);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    fn rescale_beads_conservative(&mut self) {
        for (i, b) in self.beads.iter_mut().enumerate() {
            if !b.s.is_finite() {
                *b = BeadState::start(i, &self.params, self.geom);
            } else {
                b.s = b.s.clamp(S_INIT, 1.0);
                let (_, y, _, _) = eval_track(i, b.s, &self.params, self.geom);
                b.v = (2.0 * self.params.gravity * y.max(0.0)).sqrt();
            }
        }
    }

    pub fn apply_params(&mut self, next: BrachistochroneParams) {
        self.params = next;
        if next.span_x.is_finite()
            && next.drop_y.is_finite()
            && next.span_x > 0.1
            && next.drop_y > 0.1
        {
            self.geom = solve_cycloid(next.span_x, next.drop_y);
        }
        if next.bounds_valid() {
            self.rescale_beads_conservative();
        }
    }

    pub fn e0(&self) -> f64 {
        self.params.gravity * self.params.drop_y
    }

    /// Maximum relative mechanical energy drift `max |E_i - E0|` across all 3 beads.
    pub fn max_energy_drift(&self) -> f64 {
        let e0 = self.e0();
        let mut worst = 0.0_f64;
        for (i, b) in self.beads.iter().enumerate() {
            let e = b.energy(i, &self.params, self.geom);
            if !e.is_finite() {
                return f64::INFINITY;
            }
            worst = worst.max((e - e0).abs());
        }
        worst
    }

    fn record_history(&mut self) {
        let e0 = self.e0().max(1e-6);
        let e_cyc = self.beads[0].energy(0, &self.params, self.geom);
        let ratio = if e_cyc.is_finite() {
            (e_cyc / e0).clamp(0.0, 2.0) as f32
        } else {
            2.0
        };
        self.hist_e[self.hist_head] = ratio;
        self.hist_head = (self.hist_head + 1) % HISTORY_LEN;
    }

    fn is_track_conservative(&self, _track: usize) -> bool {
        self.params.friction.is_finite() && self.params.friction.abs() <= 1e-9
    }

    fn advance_bead_conservative(&mut self, track: usize, dt: f64) {
        if self.beads[track].finished_at.is_some() {
            return;
        }
        let g = self.params.gravity.max(0.5);
        if track == 0 && (self.params.curvature - 1.0).abs() <= 1e-9 {
            let omega = (g / self.geom.radius.max(1e-6)).sqrt();
            let mut th = self.beads[0].s * self.geom.theta_f;
            th += omega * dt;
            if th >= self.geom.theta_f {
                self.beads[0].s = 1.0;
                self.beads[0].finished_at = Some(self.t);
            } else {
                self.beads[0].s = th / self.geom.theta_f;
            }
            let (_, y, _, _) = eval_track(0, self.beads[0].s, &self.params, self.geom);
            self.beads[0].v = (2.0 * g * y.max(0.0)).sqrt();
            return;
        }
        let ds_dt = |s_val: f64| -> f64 {
            let (_, y, dx_ds, dy_ds) = eval_track(track, s_val, &self.params, self.geom);
            let sigma = (dx_ds * dx_ds + dy_ds * dy_ds).sqrt().max(1e-4);
            (2.0 * g * y.max(1e-9)).sqrt() / sigma
        };
        let s = self.beads[track].s;
        let k1 = ds_dt(s);
        let k2 = ds_dt(s + 0.5 * dt * k1);
        let k3 = ds_dt(s + 0.5 * dt * k2);
        let k4 = ds_dt(s + dt * k3);
        let next_s = s + (dt / 6.0) * (k1 + 2.0 * k2 + 2.0 * k3 + k4);
        if next_s >= 1.0 {
            self.beads[track].s = 1.0;
            self.beads[track].finished_at = Some(self.t);
        } else {
            self.beads[track].s = next_s.max(S_INIT);
        }
        let (_, y, _, _) = eval_track(track, self.beads[track].s, &self.params, self.geom);
        self.beads[track].v = (2.0 * g * y.max(0.0)).sqrt();
    }

    fn advance_bead_perturbed(&mut self, track: usize, dt: f64) {
        if self.beads[track].finished_at.is_some() {
            return;
        }
        let g = if self.params.gravity.is_finite() && self.params.gravity > 0.0 {
            self.params.gravity.clamp(0.5, 50.0)
        } else {
            9.81
        };
        let mu = if self.params.friction.is_finite() {
            self.params.friction.clamp(-2.0, 2.0)
        } else {
            0.0
        };
        let deriv = |s_val: f64, v_val: f64| -> (f64, f64) {
            let (_, _, dx_ds, dy_ds) = eval_track(track, s_val, &self.params, self.geom);
            let sigma = (dx_ds * dx_ds + dy_ds * dy_ds).sqrt().max(1e-3);
            let ds = v_val / sigma;
            let dv = g * (dy_ds / sigma) - mu * g * (dx_ds.abs() / sigma) - 0.12 * mu * v_val;
            (ds, dv)
        };
        let (s, v) = (self.beads[track].s, self.beads[track].v);
        let (k1s, k1v) = deriv(s, v);
        let (k2s, k2v) = deriv(s + 0.5 * dt * k1s, v + 0.5 * dt * k1v);
        let (k3s, k3v) = deriv(s + 0.5 * dt * k2s, v + 0.5 * dt * k2v);
        let (k4s, k4v) = deriv(s + dt * k3s, v + dt * k3v);
        let next_s = (s + (dt / 6.0) * (k1s + 2.0 * k2s + 2.0 * k3s + k4s)).clamp(0.0, 1.0);
        let next_v = (v + (dt / 6.0) * (k1v + 2.0 * k2v + 2.0 * k3v + k4v)).clamp(0.0, 60.0);
        self.beads[track].s = next_s;
        self.beads[track].v = next_v;
        if next_s >= 1.0 {
            self.beads[track].finished_at = Some(self.t);
        }
    }

    fn restart_race(&mut self) {
        self.t = 0.0;
        self.podium_timer = 0.0;
        self.race_num = self.race_num.saturating_add(1);
        for (i, b) in self.beads.iter_mut().enumerate() {
            *b = BeadState::start(i, &self.params, self.geom);
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.0, 0.04);
        self.steps += 1;
        if self.beads.iter().all(|b| b.finished_at.is_some()) {
            self.podium_timer += dt;
            if self.podium_timer >= PODIUM_HOLD_SECS {
                self.restart_race();
            }
            self.record_history();
            return;
        }
        let sub = 4;
        let sub_dt = dt / f64::from(sub);
        for _ in 0..sub {
            self.t += sub_dt;
            for i in 0..3 {
                if self.is_track_conservative(i) {
                    self.advance_bead_conservative(i, sub_dt);
                } else {
                    self.advance_bead_perturbed(i, sub_dt);
                }
            }
        }
        self.record_history();
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_param_range("gravity", p.gravity, MIN_GRAVITY, MAX_GRAVITY)?;
        check_param_range("span_x", p.span_x, MIN_SPAN_X, MAX_SPAN_X)?;
        check_param_range("drop_y", p.drop_y, MIN_DROP_Y, MAX_DROP_Y)?;
        if !p.curvature.is_finite() || !(MIN_CURVATURE..=MAX_CURVATURE).contains(&p.curvature) {
            return Err(format!(
                "invalid curvature={} off cycloid [0.950, 1.050]",
                fmt_fixed3(p.curvature)
            ));
        }
        if !p.friction.is_finite() || p.friction < 0.0 {
            return Err(format!(
                "negative friction={} injects mechanical energy",
                fmt_fixed3(p.friction)
            ));
        }
        if p.friction > 1e-9 {
            return Err(format!(
                "friction={} != 0 violates E==E0",
                fmt_fixed3(p.friction)
            ));
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        let tc = descent_time(0, &self.params, self.geom);
        let tp = descent_time(1, &self.params, self.geom);
        let tl = descent_time(2, &self.params, self.geom);
        if !tc.is_finite() || tc >= tp || tc >= tl {
            return Err(format!(
                "optimality violated T_cyc={} >= min(T_para={}, T_line={})",
                fmt_fixed3(tc),
                fmt_fixed3(tp),
                fmt_fixed3(tl)
            ));
        }
        let drift = self.max_energy_drift();
        let tol = 1e-3 * self.e0().max(1.0);
        if !drift.is_finite() || drift > tol {
            return Err(format!(
                "energy conservation drift={} > tol={}",
                fmt_fixed3(drift),
                fmt_fixed3(tol)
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
                "OK: T_cyc={} < T_para={} < T_line={} E={}",
                fmt_fixed3(descent_time(0, &self.params, self.geom)),
                fmt_fixed3(descent_time(1, &self.params, self.geom)),
                fmt_fixed3(descent_time(2, &self.params, self.geom)),
                fmt_fixed3(self.e0())
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "T_cyc={}s T_line={}s |E-E0|={} t={}s",
            fmt_fixed3(descent_time(0, &self.params, self.geom)),
            fmt_fixed3(descent_time(2, &self.params, self.geom)),
            fmt_fixed3(self.max_energy_drift()),
            fmt_fixed3(self.t)
        )
    }
}

/// Project Brachistochrone parameters to the frictionless cycloid and rescale bead velocities onto `E == E0`.
pub fn project_and_recover(params: &mut BrachistochroneParams, sim: &mut BrachistochroneSim) {
    params.gravity = clamp_f64_scaled(params.gravity, MIN_GRAVITY, MAX_GRAVITY, 9.810, 1000.0);
    params.span_x = clamp_f64_scaled(params.span_x, MIN_SPAN_X, MAX_SPAN_X, 5.000, 1000.0);
    params.drop_y = clamp_f64_scaled(params.drop_y, MIN_DROP_Y, MAX_DROP_Y, 2.500, 1000.0);
    params.curvature = 1.000;
    params.friction = 0.000;
    sim.params = *params;
    sim.geom = solve_cycloid(params.span_x, params.drop_y);

    let all_done = sim.beads.iter().all(|b| b.finished_at.is_some());
    if all_done {
        sim.t = 0.0;
        sim.podium_timer = 0.0;
        for (i, bead) in sim.beads.iter_mut().enumerate() {
            *bead = BeadState::start(i, params, sim.geom);
        }
    } else {
        sim.rescale_beads_conservative();
    }
    sim.hist_e[sim.hist_head] = 1.0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_cycloid_optimality_and_energy_conservation_work() {
        let p = BrachistochroneParams::default();
        assert!(p.bounds_valid());
        let spec = p.to_spec();
        assert_eq!(BrachistochroneParams::from_spec(&spec).unwrap(), p);
        assert!(BrachistochroneParams::from_spec("unknown=1").is_err());
        assert!(BrachistochroneParams::from_spec("gravity=9.81").is_err());

        for sc in [
            BrachistochroneScenario::ClassicRace,
            BrachistochroneScenario::DeepTautochrone,
            BrachistochroneScenario::MarsDrop,
        ] {
            let mut sim = BrachistochroneSim::new(sc);
            assert!(!sc.label().is_empty());
            let tc = descent_time(0, &sim.params, sim.geom);
            let tp = descent_time(1, &sim.params, sim.geom);
            let tl = descent_time(2, &sim.params, sim.geom);
            assert!(
                tc < tp && tp < tl,
                "failed optimality on {sc:?}: {tc} < {tp} < {tl}"
            );
            for _ in 0..260 {
                sim.step(1.0 / 60.0);
                assert!(sim.invariant_ok(), "{}", sim.invariant_text());
            }
            assert!(sim.race_num >= 2);
            assert!(sim.metric_text().contains("T_cyc="));
        }

        // Sweep across entire parameter box to confirm T_cyc < T_para < T_line
        for sx in [2.0, 4.0, 6.0, 8.0] {
            for dy in [1.0, 2.5, 4.0] {
                let p_box = BrachistochroneParams {
                    span_x: sx,
                    drop_y: dy,
                    ..BrachistochroneParams::default()
                };
                let g = solve_cycloid(sx, dy);
                let tc = descent_time(0, &p_box, g);
                let tp = descent_time(1, &p_box, g);
                let tl = descent_time(2, &p_box, g);
                assert!(tc < tp && tp < tl, "{sx}x{dy}: {tc}, {tp}, {tl}");
            }
        }

        let mut sim = BrachistochroneSim::new(BrachistochroneScenario::ClassicRace);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, BrachistochroneScenario::DeepTautochrone);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, BrachistochroneScenario::MarsDrop);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, BrachistochroneScenario::ClassicRace);
        sim.step(f64::NAN);
    }

    #[test]
    fn negative_friction_invalid_curvature_and_manifold_recovery_work() {
        let mut sim = BrachistochroneSim::new(BrachistochroneScenario::ClassicRace);
        let mut bad = BrachistochroneParams {
            gravity: 9.810,
            span_x: 5.000,
            drop_y: 2.500,
            curvature: 1.000,
            friction: -0.200,
        };
        assert!(!bad.bounds_valid());
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("negative friction=-0.200"));

        for _ in 0..120 {
            sim.step(1.0 / 60.0);
        }
        assert!(!sim.invariant_ok());
        assert!(sim.beads[0].finished_at.is_some());
        assert!(sim.max_energy_drift() > 0.05);

        bad.friction = 0.120;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("friction=0.120"));

        bad.friction = 0.000;
        bad.curvature = 0.200;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("invalid curvature=0.200"));

        // Over-curved deform causing y < 0 (unphysical initial rise) and optimality check
        let extreme = BrachistochroneParams {
            curvature: 2.800,
            ..BrachistochroneParams::default()
        };
        assert!(!descent_time(0, &extreme, sim.geom).is_finite());

        // Inject invalid non-finite kinematics + invalid params, then project and recover
        sim.params.curvature = 1.000;
        sim.params.friction = 0.000;
        sim.beads[0].v = f64::NAN;
        assert!(!sim.max_energy_drift().is_finite());
        sim.record_history();
        assert!(sim.invariant_text().contains("energy conservation drift"));

        // Exercise optimality failure branch directly
        let mut sim_opt = BrachistochroneSim::new(BrachistochroneScenario::ClassicRace);
        sim_opt.geom = CycloidGeom {
            theta_f: 5.0,
            radius: 10.0,
        };
        assert!(sim_opt.invariant_text().contains("optimality violated"));
        // Exercise non-positive gravity fallback
        sim_opt.geom = solve_cycloid(5.0, 2.5);
        let mut p_zero = BrachistochroneParams {
            gravity: 0.0,
            ..BrachistochroneParams::default()
        };
        assert!(!descent_time(0, &p_zero, sim_opt.geom).is_finite());
        let g_fb = solve_cycloid(-1.0, -1.0);
        assert!(g_fb.radius > 0.0);
        p_zero.curvature = f64::NAN;
        let _ = eval_track(0, 0.5, &p_zero, g_fb);
        let b_zero = BeadState::start(0, &p_zero, g_fb);
        assert_eq!(b_zero.v, 0.0);

        // Step perturbed with non-finite gravity/friction
        sim_opt.params.gravity = f64::NAN;
        sim_opt.params.friction = f64::NAN;
        sim_opt.advance_bead_perturbed(0, 0.016);

        // Finished bead early return & recovery on finished vs active beads
        bad.curvature = 0.200;
        bad.friction = -0.200;
        sim.beads[0].s = 0.45;
        sim.beads[0].v = 20.0;
        sim.beads[0].finished_at = None;
        sim.beads[1].s = 0.35;
        sim.beads[1].v = 0.1;
        sim.beads[1].finished_at = None;
        sim.beads[2].s = f64::NAN;
        sim.beads[2].v = f64::NAN;
        sim.beads[2].finished_at = None;
        project_and_recover(&mut bad, &mut sim);
        assert_eq!(bad.curvature, 1.000);
        assert_eq!(bad.friction, 0.000);
        assert!(sim.invariant_ok());

        for b in &mut sim.beads {
            b.s = 1.0;
            b.finished_at = Some(1.0);
        }
        sim.advance_bead_conservative(0, 0.016);
        sim.advance_bead_perturbed(0, 0.016);
        sim.apply_params(BrachistochroneParams {
            span_x: 0.0,
            ..BrachistochroneParams::default()
        });
        project_and_recover(&mut bad, &mut sim);
        assert!(sim.invariant_ok());
        assert_eq!(sim.t, 0.0);
    }

    #[test]
    fn curvature_sweep_and_live_edits_conserve_energy() {
        for curv in [MIN_CURVATURE, 0.975, 1.000, 1.049, MAX_CURVATURE] {
            let mut sim_k = BrachistochroneSim::new(BrachistochroneScenario::ClassicRace);
            sim_k.apply_params(BrachistochroneParams {
                curvature: curv,
                ..BrachistochroneParams::default()
            });
            for _ in 0..260 {
                sim_k.step(1.0 / 60.0);
                assert!(sim_k.invariant_ok());
            }
            assert!(sim_k.race_num >= 2, "curv={curv} failed to finish");
        }

        let mut live = BrachistochroneSim::new(BrachistochroneScenario::ClassicRace);
        for _ in 0..20 {
            live.step(1.0 / 60.0);
        }
        live.apply_params(BrachistochroneParams {
            gravity: 16.500,
            span_x: 6.500,
            drop_y: 3.200,
            curvature: 1.035,
            friction: 0.000,
        });
        assert!(live.invariant_ok());
        for b in &mut live.beads {
            b.s = 1.0;
            b.finished_at = Some(1.0);
        }
        live.apply_params(BrachistochroneParams {
            gravity: 5.000,
            span_x: 3.500,
            drop_y: 1.800,
            curvature: 0.960,
            friction: 0.000,
        });
        assert!(live.invariant_ok());
    }
}

#[cfg(test)]
mod solve_cycloid_span_floor_tests {
    use super::*;

    #[test]
    fn solve_cycloid_span_floor_falls_back_to_five_at_threshold() {
        let fallback = solve_cycloid(5.0, 2.5);

        // Just below the 0.1 floor: span is replaced by 5.0, so the result matches the fallback.
        let below = solve_cycloid(0.095, 2.5);
        assert!((below.theta_f - fallback.theta_f).abs() < 1e-12);
        assert!((below.radius - fallback.radius).abs() < 1e-12);

        // Exactly at the floor: the check is strict (> 0.1), so it also falls back.
        let at_floor = solve_cycloid(0.1, 2.5);
        assert!((at_floor.theta_f - fallback.theta_f).abs() < 1e-12);

        // Just above the floor: span 0.105 is used. Series gives theta_f = 0.125_933.
        let above = solve_cycloid(0.105, 2.5);
        assert!((above.theta_f - 0.125_93).abs() < 1e-4);
        assert!((above.theta_f - fallback.theta_f).abs() > 0.05);
    }
}

#[cfg(test)]
mod eval_track_curvature_clamp_tests {
    use super::*;

    fn quarter_geom() -> CycloidGeom {
        CycloidGeom {
            theta_f: core::f64::consts::FRAC_PI_2,
            radius: 1.0,
        }
    }

    fn params_with_curvature(curvature: f64) -> BrachistochroneParams {
        BrachistochroneParams {
            curvature,
            ..BrachistochroneParams::default()
        }
    }

    #[test]
    fn eval_track_cycloid_curvature_clamps_at_four() {
        let geom = quarter_geom();
        let cycloid_drop = 1.0 - 2.0_f64.sqrt() / 2.0;

        // Case A: 4.19 is above the 4.0 clamp (within 5%), so it is clamped to 4.0.
        // alpha = 0.9 * (1 - 4.0) = -2.7, env = 1 + (-2.7) * 0.5 = -0.35.
        let (_, y_clamped, _, _) = eval_track(0, 0.5, &params_with_curvature(4.19), geom);
        assert!((y_clamped - (-0.35 * cycloid_drop)).abs() < 1e-12);

        // Case B: 3.81 is below the 4.0 clamp (within 5%), so it is not clamped.
        // alpha = 0.9 * (1 - 3.81) = -2.529, env = 1 + (-2.529) * 0.5 = -0.2645.
        let (_, y_free, _, _) = eval_track(0, 0.5, &params_with_curvature(3.81), geom);
        assert!((y_free - (-0.2645 * cycloid_drop)).abs() < 1e-12);
    }
}
