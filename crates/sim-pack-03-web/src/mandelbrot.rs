//! Mandelbrot & Julia Explorer (`sim-mandelbrot-v1`): complex escape-radius soundness `|z| > 2` & smooth iteration potential.

use crate::common::{
    check_param_range, clamp_f64_scaled, f64_to_u32_exact, fmt_fixed3, parse_f64_decimal,
    parse_kv_pairs,
};

pub const GRID_W: usize = 88;
pub const GRID_H: usize = 72;
pub const CELL_COUNT: usize = GRID_W * GRID_H;
pub const ORBIT_MAX: usize = 20;

pub const MIN_ESCAPE_RADIUS: f64 = 2.000;
pub const MAX_ESCAPE_RADIUS: f64 = 16.000;
pub const MIN_CENTER_X: f64 = -2.500;
pub const MAX_CENTER_X: f64 = 1.500;
pub const MIN_CENTER_Y: f64 = -1.500;
pub const MAX_CENTER_Y: f64 = 1.500;
pub const MIN_ZOOM: f64 = 0.500;
pub const MAX_ZOOM: f64 = 5000.000;
pub const MIN_ITER: u32 = 24;
pub const MAX_ITER: u32 = 256;

/// Editable parameters for Mandelbrot & Julia Explorer (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MandelbrotParams {
    pub escape_radius: f64,
    pub center_x: f64,
    pub center_y: f64,
    pub zoom: f64,
    pub max_iter: u32,
}

impl Default for MandelbrotParams {
    fn default() -> Self {
        Self {
            escape_radius: 4.000,
            center_x: -0.550,
            center_y: 0.000,
            zoom: 1.000,
            max_iter: 64,
        }
    }
}

impl MandelbrotParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "escape_radius={}\ncenter_x={}\ncenter_y={}\nzoom={}\nmax_iter={}",
            fmt_fixed3(self.escape_radius),
            fmt_fixed3(self.center_x),
            fmt_fixed3(self.center_y),
            fmt_fixed3(self.zoom),
            self.max_iter,
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["escape_radius", "center_x", "center_y", "zoom", "max_iter"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_f64_decimal(&val);
        }
        Ok(Self {
            escape_radius: slots[0].ok_or("missing/invalid escape_radius")?,
            center_x: slots[1].ok_or("missing/invalid center_x")?,
            center_y: slots[2].ok_or("missing/invalid center_y")?,
            zoom: slots[3].ok_or("missing/invalid zoom")?,
            max_iter: slots[4]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid max_iter")?,
        })
    }

    /// Return `true` when all parameters satisfy the `|z| > 2` escape-radius manifold.
    pub fn bounds_valid(&self) -> bool {
        let f_checks = [
            (self.escape_radius, MIN_ESCAPE_RADIUS, MAX_ESCAPE_RADIUS),
            (self.center_x, MIN_CENTER_X, MAX_CENTER_X),
            (self.center_y, MIN_CENTER_Y, MAX_CENTER_Y),
            (self.zoom, MIN_ZOOM, MAX_ZOOM),
        ];
        f_checks
            .into_iter()
            .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
            && (MIN_ITER..=MAX_ITER).contains(&self.max_iter)
    }
}

/// Interactive Mandelbrot and Julia presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MandelbrotScenario {
    MandelbrotSeahorse,
    JuliaDendrite,
    JuliaRabbit,
}

impl MandelbrotScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::MandelbrotSeahorse => "Scenario: Mandelbrot (Seahorse)",
            Self::JuliaDendrite => "Scenario: Julia (-0.727 + 0.189i)",
            Self::JuliaRabbit => "Scenario: Julia (Douady Rabbit)",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::MandelbrotSeahorse => Self::JuliaDendrite,
            Self::JuliaDendrite => Self::JuliaRabbit,
            Self::JuliaRabbit => Self::MandelbrotSeahorse,
        }
    }

    pub fn julia_c(self) -> Option<(f64, f64)> {
        match self {
            Self::MandelbrotSeahorse => None,
            Self::JuliaDendrite => Some((-0.727, 0.189)),
            Self::JuliaRabbit => Some((-0.123, 0.745)),
        }
    }

    pub fn params(self) -> MandelbrotParams {
        match self {
            Self::MandelbrotSeahorse => MandelbrotParams::default(),
            Self::JuliaDendrite | Self::JuliaRabbit => MandelbrotParams {
                escape_radius: 4.000,
                center_x: 0.000,
                center_y: 0.000,
                zoom: 1.000,
                max_iter: 64,
            },
        }
    }
}

/// Evaluate `z_{n+1} = z_n^2 + c`, returning `(escaped, smooth_norm in [0, 1])`.
pub fn iterate_complex(z0: (f64, f64), c: (f64, f64), r2: f64, max_iter: u32) -> (bool, f64) {
    let (mut zr, mut zi) = z0;
    let (cr, ci) = c;
    for n in 0..max_iter {
        let norm2 = zr * zr + zi * zi;
        if norm2 > r2 {
            let log_zn = 0.5 * norm2.max(1.01).ln();
            let nu = f64::from(n + 1) - (log_zn.max(1e-6).ln() / core::f64::consts::LN_2);
            return (true, (nu / f64::from(max_iter.max(1))).clamp(0.0, 1.0));
        }
        let next_r = zr * zr - zi * zi + cr;
        let next_i = 2.0 * zr * zi + ci;
        zr = next_r;
        zi = next_i;
    }
    (false, 0.0)
}

/// Record complex orbit trajectory `(z_0, z_1, ...)` up to `steps` or escape beyond `r2`.
pub fn trace_orbit(
    z0: (f64, f64),
    c: (f64, f64),
    r2: f64,
    steps: usize,
) -> ([(f64, f64); ORBIT_MAX], usize, bool) {
    let mut pts = [(0.0, 0.0); ORBIT_MAX];
    let limit = steps.clamp(1, ORBIT_MAX);
    let (mut zr, mut zi) = z0;
    let (cr, ci) = c;
    let mut len = 0usize;
    let mut escaped = false;
    for slot in &mut pts[..limit] {
        *slot = (zr, zi);
        len += 1;
        if zr * zr + zi * zi > r2 {
            escaped = true;
            break;
        }
        let nr = zr * zr - zi * zi + cr;
        let ni = 2.0 * zr * zi + ci;
        zr = nr;
        zi = ni;
    }
    (pts, len, escaped)
}

/// Pure-Rust Mandelbrot & Julia Explorer verifying `|z| > 2` escape soundness.
#[derive(Clone, Debug)]
pub struct MandelbrotSim {
    pub params: MandelbrotParams,
    pub scenario: MandelbrotScenario,
    pub field: [u8; CELL_COUNT],
    pub escaped_frac: f64,
    pub anim_zoom: f64,
    pub view_x: f64,
    pub view_y: f64,
    pub phase: f64,
    pub steps: u64,
    pub probe_c: (f64, f64),
    pub probe_orbit: [(f64, f64); ORBIT_MAX],
    pub probe_len: usize,
    pub probe_escaped: bool,
    pub witness_escaped: bool,
}

impl MandelbrotSim {
    pub fn new(scenario: MandelbrotScenario) -> Self {
        let params = scenario.params();
        Self::with_params(scenario, params)
    }

    fn with_params(scenario: MandelbrotScenario, params: MandelbrotParams) -> Self {
        let mut sim = Self {
            params,
            scenario,
            field: [0; CELL_COUNT],
            escaped_frac: 0.0,
            anim_zoom: params.zoom.max(MIN_ZOOM),
            view_x: params.center_x,
            view_y: params.center_y,
            phase: 0.0,
            steps: 0,
            probe_c: (-0.75, 0.12),
            probe_orbit: [(0.0, 0.0); ORBIT_MAX],
            probe_len: 1,
            probe_escaped: false,
            witness_escaped: false,
        };
        sim.sync_view();
        sim.recompute_field();
        sim.update_probe_orbit();
        sim
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::new(sc);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: MandelbrotParams) {
        self.params = next;
        self.sync_view();
        self.recompute_field();
        self.update_probe_orbit();
    }

    fn safe_r2(&self) -> f64 {
        let r = if self.params.escape_radius.is_finite() {
            self.params.escape_radius.clamp(0.05, 64.0)
        } else {
            2.0
        };
        r * r
    }

    fn safe_iter(&self) -> u32 {
        self.params.max_iter.clamp(4, MAX_ITER)
    }

    fn sync_view(&mut self) {
        let base_z = if self.params.zoom.is_finite() {
            self.params.zoom.clamp(MIN_ZOOM, MAX_ZOOM)
        } else {
            1.0
        };
        let cx = if self.params.center_x.is_finite() {
            self.params.center_x.clamp(MIN_CENTER_X, MAX_CENTER_X)
        } else {
            -0.55
        };
        let cy = if self.params.center_y.is_finite() {
            self.params.center_y.clamp(MIN_CENTER_Y, MAX_CENTER_Y)
        } else {
            0.0
        };
        let pulse = 0.5 - 0.5 * self.phase.cos();
        let zoom_mul = 1.0 + 14.0 * pulse * pulse;
        self.anim_zoom = base_z * zoom_mul;
        if self.scenario == MandelbrotScenario::MandelbrotSeahorse {
            let blend = 0.72 * pulse;
            self.view_x = cx + (-0.745 - cx) * blend;
            self.view_y = cy + (0.130 - cy) * blend;
        } else {
            self.view_x = cx;
            self.view_y = cy;
        }
    }

    pub fn complex_at_cell(&self, gx: usize, gy: usize) -> (f64, f64) {
        let span_y = 2.6 / self.anim_zoom.max(0.25);
        let span_x = span_y * (GRID_W as f64 / GRID_H as f64);
        let u = (gx as f64 + 0.5) / (GRID_W as f64) - 0.5;
        let v = (gy as f64 + 0.5) / (GRID_H as f64) - 0.5;
        (self.view_x + u * span_x, self.view_y + v * span_y)
    }

    pub fn recompute_field(&mut self) {
        let r2 = self.safe_r2();
        let iters = self.safe_iter();
        let julia = self.scenario.julia_c();
        let mut escaped_count = 0usize;
        for gy in 0..GRID_H {
            for gx in 0..GRID_W {
                let pt = self.complex_at_cell(gx, gy);
                let (z0, c) = match julia {
                    Some(jc) => (pt, jc),
                    None => ((0.0, 0.0), pt),
                };
                let (esc, smooth) = iterate_complex(z0, c, r2, iters);
                let bucket = if esc {
                    escaped_count += 1;
                    ((smooth * 14.0).floor() as u8).min(14) + 1
                } else {
                    0
                };
                self.field[gy * GRID_W + gx] = bucket;
            }
        }
        self.escaped_frac = (escaped_count as f64) / (CELL_COUNT as f64);
        let (witness_esc, _) = iterate_complex((0.0, 0.0), (-2.0, 0.0), r2, iters);
        self.witness_escaped = witness_esc;
    }

    fn update_probe_orbit(&mut self) {
        let r2 = self.safe_r2();
        let (st, ct) = (self.phase * 2.1).sin_cos();
        let span = 0.28 / self.anim_zoom.sqrt().max(1.0);
        let px = self.view_x + span * ct;
        let py = self.view_y + span * st;
        let (z0, c) = match self.scenario.julia_c() {
            Some(jc) => ((px, py), jc),
            None => ((0.0, 0.0), (px, py)),
        };
        let (pts, len, esc) = trace_orbit(z0, c, r2, ORBIT_MAX);
        self.probe_c = (px, py);
        self.probe_orbit = pts;
        self.probe_len = len;
        self.probe_escaped = esc;
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.0, 0.04);
        self.steps += 1;
        self.phase = (self.phase + dt * 0.65) % core::f64::consts::TAU;
        self.sync_view();
        if self.steps.is_multiple_of(3) {
            self.recompute_field();
        }
        self.update_probe_orbit();
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !p.escape_radius.is_finite() || p.escape_radius < MIN_ESCAPE_RADIUS {
            return Err(format!(
                "escape_radius={} < 2.000 breaks |z|>2 soundness (c=-2 escapes)",
                fmt_fixed3(p.escape_radius)
            ));
        }
        if p.escape_radius > MAX_ESCAPE_RADIUS {
            return Err(format!(
                "escape_radius={} out of [2.000, 16.000]",
                fmt_fixed3(p.escape_radius)
            ));
        }
        check_param_range("center_x", p.center_x, MIN_CENTER_X, MAX_CENTER_X)?;
        check_param_range("center_y", p.center_y, MIN_CENTER_Y, MAX_CENTER_Y)?;
        check_param_range("zoom", p.zoom, MIN_ZOOM, MAX_ZOOM)?;
        if !(MIN_ITER..=MAX_ITER).contains(&p.max_iter) {
            return Err(format!(
                "max_iter={} out of [{MIN_ITER}, {MAX_ITER}]",
                p.max_iter
            ));
        }
        if self.witness_escaped {
            return Err("counterexample c=-2.0 escaped bounded disk".into());
        }
        Ok(())
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: |z|>2.000 R={} iter={} zoom={}x",
                fmt_fixed3(self.params.escape_radius),
                self.params.max_iter,
                fmt_fixed3(self.anim_zoom)
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "R={} zoom={}x esc={} iter={}",
            fmt_fixed3(self.params.escape_radius),
            fmt_fixed3(self.anim_zoom),
            fmt_fixed3(self.escaped_frac),
            self.params.max_iter
        )
    }
}

/// Project Mandelbrot/Julia parameters onto the `|z| > 2` soundness manifold and re-render the fractal field.
pub fn project_and_recover(params: &mut MandelbrotParams, sim: &mut MandelbrotSim) {
    params.escape_radius = clamp_f64_scaled(
        params.escape_radius,
        MIN_ESCAPE_RADIUS,
        MAX_ESCAPE_RADIUS,
        MIN_ESCAPE_RADIUS,
        1000.0,
    );
    params.center_x = clamp_f64_scaled(params.center_x, MIN_CENTER_X, MAX_CENTER_X, -0.550, 1000.0);
    params.center_y = clamp_f64_scaled(params.center_y, MIN_CENTER_Y, MAX_CENTER_Y, 0.000, 1000.0);
    params.zoom = clamp_f64_scaled(params.zoom, MIN_ZOOM, MAX_ZOOM, 1.000, 1000.0);
    params.max_iter = params.max_iter.clamp(MIN_ITER, MAX_ITER);
    if !sim.phase.is_finite() {
        sim.phase = 0.0;
    }
    sim.apply_params(*params);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_scenarios_and_escape_proof_work() {
        let p = MandelbrotParams::default();
        assert!(p.bounds_valid());
        let spec = p.to_spec();
        assert_eq!(MandelbrotParams::from_spec(&spec).unwrap(), p);
        assert!(MandelbrotParams::from_spec("unknown=1").is_err());
        assert!(MandelbrotParams::from_spec("escape_radius=4.0").is_err());
        assert!(MandelbrotParams::from_spec(
            "escape_radius=4\ncenter_x=-0.5\ncenter_y=0\nzoom=1\nmax_iter=64.5"
        )
        .is_err());

        for sc in [
            MandelbrotScenario::MandelbrotSeahorse,
            MandelbrotScenario::JuliaDendrite,
            MandelbrotScenario::JuliaRabbit,
        ] {
            let mut sim = MandelbrotSim::new(sc);
            assert!(!sc.label().is_empty());
            assert!(sim.invariant_ok());
            assert!(sim.escaped_frac > 0.05 && sim.escaped_frac < 0.99);
            for _ in 0..12 {
                sim.step(1.0 / 60.0);
                assert!(sim.invariant_ok());
            }
            assert!(sim.metric_text().contains("zoom="));
            assert!(sim.invariant_text().starts_with("OK: |z|>2.000"));
        }

        let mut sim = MandelbrotSim::new(MandelbrotScenario::MandelbrotSeahorse);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, MandelbrotScenario::JuliaDendrite);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, MandelbrotScenario::JuliaRabbit);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, MandelbrotScenario::MandelbrotSeahorse);
        sim.step(f64::NAN);
    }

    #[test]
    fn sub2_escape_radius_falsification_and_manifold_recovery_work() {
        let mut sim = MandelbrotSim::new(MandelbrotScenario::MandelbrotSeahorse);
        let mut bad = MandelbrotParams {
            escape_radius: 1.200,
            center_x: -0.550,
            center_y: 0.000,
            zoom: 1.000,
            max_iter: 64,
        };
        assert!(!bad.bounds_valid());
        sim.apply_params(bad);
        assert!(sim.witness_escaped);
        assert!(sim.invariant_text().contains("escape_radius=1.200 < 2.000"));

        // Verify counterexample c = -2 stays bounded for R >= 2 and escapes for R < 2
        assert!(!iterate_complex((0.0, 0.0), (-2.0, 0.0), 4.0, 64).0);
        assert!(iterate_complex((0.0, 0.0), (-2.0, 0.0), 1.44, 64).0);
        let (_, len_esc, esc_flag) = trace_orbit((0.0, 0.0), (2.5, 0.0), 4.0, ORBIT_MAX);
        assert!(esc_flag && len_esc == 2);

        // Parameter range error branches
        bad.escape_radius = 20.0;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("out of [2.000, 16.000]"));

        bad.escape_radius = 4.0;
        bad.max_iter = 10;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("max_iter=10"));

        bad.max_iter = 64;
        sim.apply_params(bad);
        sim.witness_escaped = true;
        assert!(sim.invariant_text().contains("c=-2.0 escaped"));

        // Non-finite inputs + projection back to escape_radius >= 2.0
        bad = MandelbrotParams {
            escape_radius: f64::NAN,
            center_x: f64::NAN,
            center_y: f64::NAN,
            zoom: f64::NAN,
            max_iter: 400,
        };
        sim.phase = f64::NAN;
        sim.apply_params(bad);
        assert!(sim.invariant_text().contains("escape_radius=NaN"));
        bad.escape_radius = 1.200;
        sim.apply_params(bad);
        project_and_recover(&mut bad, &mut sim);
        assert!(bad.escape_radius >= 2.0);
        assert_eq!(bad.escape_radius, 2.0);
        assert!(sim.invariant_ok());
        assert!(!sim.witness_escaped);
    }
}
