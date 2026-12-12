//! SDF Raymarcher (`raymarch-sdf-3d`): sphere tracing where Lipschitz `|grad f| <= 1` makes every step `<= f(p)` safe.

use crate::common::{
    check_param_range, clamp_f64_scaled, fmt_fixed3, parse_f64_decimal, parse_kv_pairs,
};

pub const VIEW_W: usize = 72;
pub const VIEW_H: usize = 58;
pub const MAX_MARCH: usize = 80;
pub const TRACE_LEN: usize = 24;

pub const MIN_STEP: f64 = 0.300;
pub const SAFE_STEP: f64 = 1.000;
pub const MIN_RADIUS: f64 = 0.400;
pub const MAX_RADIUS: f64 = 1.200;
pub const MIN_BLEND: f64 = 0.050;
pub const MAX_BLEND: f64 = 0.800;
pub const MAX_SPIN: f64 = 2.000;

/// Largest multiplier the marcher will follow, so a falsified edit still terminates.
const STEP_CEILING: f64 = 3.0;
const HIT_EPS: f64 = 0.002;
const FAR: f64 = 12.0;
const OVERSHOOT_TOL: f64 = 1e-9;
const RATIO_TOL: f64 = 1e-6;
const GROUND: f64 = 1.0;
const EYE: V3 = [0.0, 0.9, -4.6];
const FORWARD: V3 = [0.0, -0.212_43, 0.977_18];
const UP: V3 = [0.0, 0.977_18, 0.212_43];
const LENS: f64 = 1.7;
const LIGHT: V3 = [-0.486_66, 0.729_99, -0.480_0];

/// Pixel buckets: one Canvas2D fill per bucket keeps the draw call count fixed.
pub const MISS: u8 = 0;
pub const GROUND_NEAR: u8 = 1;
pub const GROUND_DARK: u8 = 2;
pub const GROUND_LIGHT: u8 = 3;
pub const LIT_BASE: u8 = 4;
pub const LIT_LEVELS: u8 = 8;
pub const TUNNEL: u8 = LIT_BASE + LIT_LEVELS;

type V3 = [f64; 3];

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn length(a: V3) -> f64 {
    dot(a, a).sqrt()
}

fn along(o: V3, d: V3, t: f64) -> V3 {
    [o[0] + d[0] * t, o[1] + d[1] * t, o[2] + d[2] * t]
}

fn unit(a: V3) -> V3 {
    along([0.0; 3], a, 1.0 / length(a).max(1e-12))
}

fn sphere(q: V3, centre: V3, r: f64) -> f64 {
    length(along(q, centre, -1.0)) - r
}

fn cube(q: V3, half: f64) -> f64 {
    let d = q.map(|v| v.abs() - half);
    let inside = d[0].max(d[1]).max(d[2]).min(0.0);
    length(d.map(|v| v.max(0.0))) + inside
}

fn torus(q: V3, major: f64, minor: f64) -> f64 {
    let ring = (q[0] * q[0] + q[2] * q[2]).sqrt() - major;
    (ring * ring + q[1] * q[1]).sqrt() - minor
}

/// Polynomial smooth minimum: its gradient is a convex blend, so two 1-Lipschitz fields stay 1-Lipschitz.
fn smooth_min(a: f64, b: f64, k: f64) -> f64 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SdfScenario {
    BlendedOrbs,
    RingAndCube,
    CarvedBlock,
}

impl SdfScenario {
    pub fn next(self) -> Self {
        match self {
            Self::BlendedOrbs => Self::RingAndCube,
            Self::RingAndCube => Self::CarvedBlock,
            Self::CarvedBlock => Self::BlendedOrbs,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::BlendedOrbs => "Scenario: Blended Orbs (Next)",
            Self::RingAndCube => "Scenario: Ring & Cube (Next)",
            Self::CarvedBlock => "Scenario: Carved Block (Next)",
        }
    }
}

/// Editable parameters for the SDF raymarcher (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SdfParams {
    pub step_mult: f64,
    pub radius: f64,
    pub blend: f64,
    pub spin: f64,
}

impl Default for SdfParams {
    fn default() -> Self {
        Self {
            step_mult: 0.9,
            radius: 0.9,
            blend: 0.4,
            spin: 0.6,
        }
    }
}

impl SdfParams {
    pub fn to_spec(&self) -> String {
        format!(
            "step_mult={}\nradius={}\nblend={}\nspin={}",
            fmt_fixed3(self.step_mult),
            fmt_fixed3(self.radius),
            fmt_fixed3(self.blend),
            fmt_fixed3(self.spin),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 4] = ["step_mult", "radius", "blend", "spin"];
        let mut slots = [None; 4];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            step_mult: slots[0].ok_or("missing/invalid step_mult")?,
            radius: slots[1].ok_or("missing/invalid radius")?,
            blend: slots[2].ok_or("missing/invalid blend")?,
            spin: slots[3].ok_or("missing/invalid spin")?,
        })
    }

    pub fn violation_reason(&self) -> Option<String> {
        if self.step_mult > SAFE_STEP {
            return Some(format!(
                "step_mult={} > 1.000 (Lipschitz step unsafe)",
                fmt_fixed3(self.step_mult)
            ));
        }
        [
            ("step_mult", self.step_mult, MIN_STEP, SAFE_STEP),
            ("radius", self.radius, MIN_RADIUS, MAX_RADIUS),
            ("blend", self.blend, MIN_BLEND, MAX_BLEND),
            ("spin", self.spin, 0.0, MAX_SPIN),
        ]
        .into_iter()
        .find_map(|(name, val, lo, hi)| check_param_range(name, val, lo, hi).err())
    }

    pub fn bounds_valid(&self) -> bool {
        self.violation_reason().is_none()
    }

    /// Nearest parameters that satisfy every bound.
    pub fn projected(&self) -> Self {
        let d = Self::default();
        let fit = |v, lo, hi, fallback| clamp_f64_scaled(v, lo, hi, fallback, 1000.0);
        Self {
            step_mult: fit(self.step_mult, MIN_STEP, SAFE_STEP, d.step_mult),
            radius: fit(self.radius, MIN_RADIUS, MAX_RADIUS, d.radius),
            blend: fit(self.blend, MIN_BLEND, MAX_BLEND, d.blend),
            spin: fit(self.spin, 0.0, MAX_SPIN, d.spin),
        }
    }
}

/// One frame's distance field: the shape turned by `(sin, cos)` above a ground plane.
#[derive(Clone, Copy, Debug)]
struct Field {
    scenario: SdfScenario,
    shape: SdfParams,
    step: f64,
    turn: (f64, f64),
}

impl Field {
    fn new(scenario: SdfScenario, params: &SdfParams, angle: f64) -> Self {
        let step = clamp_f64_scaled(params.step_mult, MIN_STEP, STEP_CEILING, 1.0, 1000.0);
        Self {
            scenario,
            shape: params.projected(),
            step,
            turn: angle.sin_cos(),
        }
    }

    fn turned(&self, p: V3) -> V3 {
        let (s, c) = self.turn;
        let (x, z) = (c * p[0] - s * p[2], s * p[0] + c * p[2]);
        // Fixed 0.8/0.6 tilt so the spin shows every face.
        [x, 0.8 * p[1] - 0.6 * z, 0.6 * p[1] + 0.8 * z]
    }

    fn body(&self, p: V3) -> f64 {
        let q = self.turned(p);
        let (r, k) = (self.shape.radius, self.shape.blend);
        match self.scenario {
            SdfScenario::BlendedOrbs => {
                let pair = smooth_min(
                    sphere(q, [-0.75, 0.1, 0.0], r * 0.72),
                    sphere(q, [0.75, -0.1, 0.0], r * 0.6),
                    k,
                );
                smooth_min(pair, sphere(q, [0.0, 0.55, 0.6], r * 0.45), k)
            }
            SdfScenario::RingAndCube => smooth_min(torus(q, r * 1.2, 0.2), cube(q, r * 0.5), k),
            SdfScenario::CarvedBlock => {
                -smooth_min(-cube(q, r * 0.85), sphere(q, [0.0; 3], r * 1.08), k * 0.5)
            }
        }
    }

    fn dist(&self, p: V3) -> f64 {
        self.body(p).min(p[1] + GROUND)
    }

    fn normal(&self, p: V3) -> V3 {
        const E: f64 = 1e-4;
        let base = self.body(p);
        let slope = |axis: usize| {
            let mut q = p;
            q[axis] += E;
            self.body(q) - base
        };
        unit([slope(0), slope(1), slope(2)])
    }

    fn march(&self, dir: V3, mut visit: impl FnMut(f64, f64)) -> March {
        let mut out = March::default();
        let mut f = self.dist(EYE);
        while out.steps < MAX_MARCH && out.t < FAR && f >= HIT_EPS {
            visit(out.t, f);
            let hop = self.step * f;
            out.t += hop;
            let next = self.dist(along(EYE, dir, out.t));
            out.ratio = out.ratio.max((next - f).abs() / hop);
            out.steps += 1;
            f = next;
        }
        out.hit = f < HIT_EPS;
        out.tunnelled = f < -OVERSHOOT_TOL;
        out
    }

    fn ground_bucket(&self, p: V3) -> u8 {
        if self.body(p) < 0.5 {
            return GROUND_NEAR;
        }
        let odd = (p[0].floor() + p[2].floor()) as i64 & 1 != 0;
        if odd {
            GROUND_DARK
        } else {
            GROUND_LIGHT
        }
    }

    fn bucket(&self, dir: V3, m: &March) -> u8 {
        if m.tunnelled {
            return TUNNEL;
        }
        if !m.hit {
            return MISS;
        }
        let p = along(EYE, dir, m.t);
        if p[1] + GROUND < self.body(p) {
            return self.ground_bucket(p);
        }
        let lambert = dot(self.normal(p), LIGHT).max(0.0);
        let top = f64::from(LIT_LEVELS - 1);
        LIT_BASE + (lambert * top + 0.5).min(top) as u8
    }
}

/// Outcome of sphere tracing one ray.
#[derive(Clone, Copy, Debug, Default)]
struct March {
    t: f64,
    steps: usize,
    ratio: f64,
    hit: bool,
    tunnelled: bool,
}

/// Unit direction of the ray through pixel centre `(x, y)`.
fn ray_dir(x: usize, y: usize) -> V3 {
    let half = VIEW_H as f64 * 0.5;
    let u = (x as f64 + 0.5 - VIEW_W as f64 * 0.5) / half;
    let v = (half - y as f64 - 0.5) / half;
    let aim = along([0.0; 3], FORWARD, LENS);
    unit(along(along(aim, UP, v), [1.0, 0.0, 0.0], u))
}

/// Everything measured while tracing one frame.
#[derive(Clone, Debug, Default)]
pub struct SdfFrame {
    pub buckets: Vec<u8>,
    /// Largest observed secant slope `|f(b) - f(a)| / |b - a|`.
    pub lipschitz: f64,
    /// Rays that stepped through a surface.
    pub tunnelled: u32,
    pub hits: u32,
    /// Mean field evaluations per ray.
    pub mean_steps: f64,
    /// `(t, safe radius)` along the probe ray.
    pub trace: Vec<(f64, f64)>,
}

fn trace_frame(field: &Field) -> SdfFrame {
    let mut out = SdfFrame {
        buckets: Vec::with_capacity(VIEW_W * VIEW_H),
        ..SdfFrame::default()
    };
    let mut total = 0usize;
    for i in 0..VIEW_W * VIEW_H {
        let dir = ray_dir(i % VIEW_W, i / VIEW_W);
        let m = field.march(dir, |_, _| {});
        out.buckets.push(field.bucket(dir, &m));
        out.lipschitz = out.lipschitz.max(m.ratio);
        out.tunnelled += u32::from(m.tunnelled);
        out.hits += u32::from(m.hit);
        total += m.steps;
    }
    out.mean_steps = total as f64 / (VIEW_W * VIEW_H) as f64;
    let probe = ray_dir(VIEW_W * 5 / 8, VIEW_H * 3 / 8);
    field.march(probe, |t, f| {
        if out.trace.len() < TRACE_LEN {
            out.trace.push((t, f));
        }
    });
    out
}

#[derive(Clone, Debug)]
pub struct RaymarchSdfSim {
    pub scenario: SdfScenario,
    pub params: SdfParams,
    pub frame: SdfFrame,
    pub steps: u64,
    angle: f64,
}

impl RaymarchSdfSim {
    pub fn new(scenario: SdfScenario) -> Self {
        let mut sim = Self {
            scenario,
            params: SdfParams::default(),
            frame: SdfFrame::default(),
            steps: 0,
            angle: 0.5,
        };
        sim.retrace();
        sim
    }

    fn retrace(&mut self) {
        self.frame = trace_frame(&Field::new(self.scenario, &self.params, self.angle));
    }

    pub fn reset(&mut self) {
        *self = Self::new(self.scenario);
    }

    pub fn cycle_scenario(&mut self) {
        *self = Self::new(self.scenario.next());
    }

    pub fn apply_params(&mut self, params: SdfParams) {
        self.params = params;
        self.retrace();
    }

    /// Why the frame is unsafe, or `None` when every step respected the Lipschitz bound.
    fn fault(&self) -> Option<String> {
        self.params.violation_reason().or_else(|| {
            let safe = self.frame.tunnelled == 0 && self.frame.lipschitz <= 1.0 + RATIO_TOL;
            (!safe).then(|| {
                format!(
                    "{} rays tunnel, slope={}",
                    self.frame.tunnelled,
                    fmt_fixed3(self.frame.lipschitz)
                )
            })
        })
    }

    pub fn invariant_ok(&self) -> bool {
        self.fault().is_none()
    }

    pub fn invariant_text(&self) -> String {
        match self.fault() {
            Some(reason) => format!("FALSIFIED: {reason}"),
            None => format!(
                "OK: step={} <= 1.000 slope={} tunnel=0",
                fmt_fixed3(self.params.step_mult),
                fmt_fixed3(self.frame.lipschitz)
            ),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "rays={} hits={} steps/ray={}",
            VIEW_W * VIEW_H,
            self.frame.hits,
            fmt_fixed3(self.frame.mean_steps)
        )
    }

    pub fn step(&mut self, dt_sec: f64) {
        self.angle += self.params.projected().spin * dt_sec.clamp(0.0, 0.05);
        self.steps += 1;
        self.retrace();
    }
}

/// Project edited parameters onto the safe set (`step_mult <= 1`) and retrace.
pub fn project_and_recover(params: &mut SdfParams, sim: &mut RaymarchSdfSim) {
    *params = params.projected();
    sim.apply_params(*params);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [SdfScenario; 3] = [
        SdfScenario::BlendedOrbs,
        SdfScenario::RingAndCube,
        SdfScenario::CarvedBlock,
    ];

    fn with_step(step_mult: f64) -> SdfParams {
        SdfParams {
            step_mult,
            ..SdfParams::default()
        }
    }

    #[test]
    fn scenarios_cycle_and_label() {
        let mut sim = RaymarchSdfSim::new(SdfScenario::BlendedOrbs);
        for (sc, name) in ALL
            .into_iter()
            .zip(["Blended Orbs", "Ring & Cube", "Carved Block"])
        {
            assert_eq!(sim.scenario, sc);
            assert!(sc.label().contains(name));
            sim.cycle_scenario();
        }
        assert_eq!(sim.scenario, SdfScenario::BlendedOrbs);
    }

    #[test]
    fn spec_round_trips_and_rejects_bad_input() {
        let p = SdfParams::default();
        assert_eq!(SdfParams::from_spec(&p.to_spec()), Ok(p));
        for (raw, why) in [
            ("bogus=1", "unknown key"),
            ("junk", "missing '='"),
            ("radius=1\nblend=1\nspin=1", "step_mult"),
            ("step_mult=1\nblend=1\nspin=1", "radius"),
            ("step_mult=1\nradius=1\nspin=1", "blend"),
            ("step_mult=1\nradius=1\nblend=1", "spin"),
        ] {
            let err = SdfParams::from_spec(raw).unwrap_err();
            assert!(err.contains(why), "{raw:?} -> {err}");
        }
    }

    #[test]
    fn every_bound_is_reported() {
        assert!(SdfParams::default().bounds_valid());
        for (p, why) in [
            (with_step(1.001), "Lipschitz step unsafe"),
            (with_step(0.1), "step_mult="),
            (with_step(f64::NAN), "step_mult="),
            (
                SdfParams {
                    radius: 9.0,
                    ..SdfParams::default()
                },
                "radius=",
            ),
            (
                SdfParams {
                    blend: 0.0,
                    ..SdfParams::default()
                },
                "blend=",
            ),
            (
                SdfParams {
                    spin: -1.0,
                    ..SdfParams::default()
                },
                "spin=",
            ),
        ] {
            assert!(p.violation_reason().unwrap().contains(why));
            assert!(p.projected().bounds_valid());
        }
    }

    #[test]
    fn primitives_match_known_distances() {
        assert!((sphere([3.0, 0.0, 0.0], [0.0; 3], 1.0) - 2.0).abs() < 1e-12);
        assert!((cube([3.0, 0.0, 0.0], 1.0) - 2.0).abs() < 1e-12);
        assert!((cube([0.0; 3], 1.0) + 1.0).abs() < 1e-12);
        assert!((torus([2.0, 0.0, 0.0], 1.0, 0.25) - 0.75).abs() < 1e-12);
        assert!((smooth_min(1.0, 1.0, 0.4) - 0.9).abs() < 1e-12);
        assert!((smooth_min(1.0, 5.0, 0.4) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn field_is_one_lipschitz_between_arbitrary_points() {
        for sc in ALL {
            let field = Field::new(sc, &SdfParams::default(), 0.7);
            for i in 0..400 {
                let a = ray_dir(i % VIEW_W, i % VIEW_H).map(|v| v * 0.01 * i as f64);
                let b = [a[2] * 0.9 - 0.3, a[0] + 0.2, a[1] * 1.1];
                let gap = length(along(a, b, -1.0));
                assert!(
                    (field.dist(a) - field.dist(b)).abs() <= gap + 1e-9,
                    "{sc:?}"
                );
            }
        }
    }

    #[test]
    fn safe_steps_never_tunnel_and_unsafe_steps_do() {
        for sc in ALL {
            let mut sim = RaymarchSdfSim::new(sc);
            for mult in [MIN_STEP, 0.9, SAFE_STEP] {
                sim.apply_params(with_step(mult));
                assert!(sim.invariant_ok(), "{sc:?} {}", sim.invariant_text());
                assert_eq!(sim.frame.tunnelled, 0);
                assert!(!sim.frame.buckets.contains(&TUNNEL));
                assert!(sim.frame.lipschitz <= 1.0 + RATIO_TOL);
            }
            sim.apply_params(with_step(1.6));
            assert!(sim.frame.tunnelled > 0);
            assert!(sim.frame.buckets.contains(&TUNNEL));
            assert!(sim
                .invariant_text()
                .starts_with("FALSIFIED: step_mult=1.600 > 1.000"));
        }
    }

    #[test]
    fn frame_shows_sky_ground_and_lit_body() {
        let sim = RaymarchSdfSim::new(SdfScenario::BlendedOrbs);
        let f = &sim.frame;
        assert_eq!(f.buckets.len(), VIEW_W * VIEW_H);
        for want in [MISS, GROUND_NEAR, GROUND_DARK, GROUND_LIGHT] {
            assert!(f.buckets.contains(&want), "bucket {want}");
        }
        assert!(f.buckets.iter().any(|&b| b >= LIT_BASE + 5));
        assert!(!f.trace.is_empty() && f.trace.len() <= TRACE_LEN);
        assert!(sim.metric_text().starts_with("rays=4176 hits="));
        assert!(sim.invariant_text().starts_with("OK: step=0.900 <= 1.000"));
    }

    #[test]
    fn measured_fault_is_reported_even_with_valid_parameters() {
        let mut sim = RaymarchSdfSim::new(SdfScenario::CarvedBlock);
        sim.frame.tunnelled = 3;
        assert!(sim.invariant_text().starts_with("FALSIFIED: 3 rays tunnel"));
    }

    #[test]
    fn stepping_spins_and_recovery_restores_a_safe_multiplier() {
        let mut sim = RaymarchSdfSim::new(SdfScenario::RingAndCube);
        let before = sim.frame.buckets.clone();
        for _ in 0..30 {
            sim.step(1.0 / 60.0);
        }
        assert_eq!(sim.steps, 30);
        assert_ne!(sim.frame.buckets, before);
        let mut p = with_step(1.6);
        sim.apply_params(p);
        assert!(!sim.invariant_ok());
        project_and_recover(&mut p, &mut sim);
        assert!(p.to_spec().contains("step_mult=1.000"));
        assert!(sim.invariant_ok());
        sim.reset();
        assert_eq!(sim.frame.buckets, before);
        assert_eq!(sim.params, SdfParams::default());
    }
}

#[cfg(test)]
mod max_radius_projection_pins {
    use super::*;

    #[test]
    fn radius_projects_to_max_radius_only_above_it() {
        // 1.248 is 4 percent above MAX_RADIUS 1.2, so it clamps to 1.2.
        let above = SdfParams {
            radius: 1.248,
            ..SdfParams::default()
        };
        assert!((above.projected().radius - 1.2).abs() < 1e-9);
        // 1.152 is 4 percent below MAX_RADIUS 1.2, so it passes through.
        let below = SdfParams {
            radius: 1.152,
            ..SdfParams::default()
        };
        assert!((below.projected().radius - 1.152).abs() < 1e-9);
    }
}
