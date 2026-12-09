//! `dds-c3-web` — 11 bespoke WebGL2 WASM simulations for Databricks Data Science Course 3
//! (`dds-c3-data-science-from-zero`).
//!
//! Powered by `dds-sim-core` (deterministic 100% synthetic CC0 European-Soccer 7-table DB),
//! Sovereign Obsidian + Amber-Gold tokens, and the `SIM-BRIDGE-001` `window.__paimlSim`
//! deterministic frame-stepping protocol (`embed=1&chrome=0` + `&alpha=1`).

pub mod analytics;
pub mod geom3d;
pub mod math3d;
pub mod scenes_a;
pub mod scenes_b;
pub mod shaders;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

use dds_sim_core::{LeagueSpec, SoccerDb, DEFAULT_SEED, LEAGUE_SPECS};

pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, CAMERA_MAX_DISTANCE,
    CAMERA_MIN_DISTANCE, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use scenes_a::SceneParams;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c3_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 3 WebGL2 simulation presets.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC3Preset {
    NullVoids = 0,
    DuplicateStacks = 1,
    FormTrails = 2,
    RestSurface = 3,
    LeakageBeams = 4,
    RandomSplitConveyor = 5,
    TimeCutoffPlane = 6,
    RatingPlaneFit = 7,
    ResidualWall = 8,
    CalibrationSurface = 9,
    ModelCompareBars = 10,
}

/// Ordered slice of all 11 Course 3 presets.
pub const ALL_PRESETS: [DdsC3Preset; 11] = [
    DdsC3Preset::NullVoids,
    DdsC3Preset::DuplicateStacks,
    DdsC3Preset::FormTrails,
    DdsC3Preset::RestSurface,
    DdsC3Preset::LeakageBeams,
    DdsC3Preset::RandomSplitConveyor,
    DdsC3Preset::TimeCutoffPlane,
    DdsC3Preset::RatingPlaneFit,
    DdsC3Preset::ResidualWall,
    DdsC3Preset::CalibrationSurface,
    DdsC3Preset::ModelCompareBars,
];

struct PresetMeta {
    slug: &'static str,
    aria_label: &'static str,
    cam: [f32; 6],
    orbit_rate: f32,
}

const PRESET_META: [PresetMeta; 11] = [
    PresetMeta {
        slug: "c3-null-voids",
        aria_label: "3D 18x8 grid of 144 sampled player stamina records with missing null values dropping out as glowing voids",
        cam: [0.44, 0.60, 10.4, 0.0, 0.35, 0.0],
        orbit_rate: 0.14,
    },
    PresetMeta {
        slug: "c3-duplicate-stacks",
        aria_label: "3D ETL teaching fixture on match date timeline where injected duplicate keys stack vertically and schedule gaps leave empty track",
        cam: [0.32, 0.34, 9.6, 0.0, 0.85, 0.0],
        orbit_rate: 0.08,
    },
    PresetMeta {
        slug: "c3-form-trails",
        aria_label: "3D rolling five-game team form trails highlighting early partial-window start bias",
        cam: [0.46, 0.34, 9.6, 0.0, 1.15, 0.0],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c3-rest-surface",
        aria_label: "3D home-win rate surface by synthetic kickoff rest-day advantage across 11 European soccer leagues",
        cam: [0.64, 0.44, 9.2, 0.0, 1.05, 0.0],
        orbit_rate: 0.16,
    },
    PresetMeta {
        slug: "c3-leakage-beams",
        aria_label: "3D temporal cutoff wall showing future-to-past data leakage beams severed in clean mode",
        cam: [0.34, 0.28, 9.4, 0.0, 1.35, 0.0],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c3-random-split-conveyor",
        aria_label: "3D random 80/20 split conveyor showing interleaved future test matches along the timeline",
        cam: [0.36, 0.44, 9.4, 0.0, 0.65, 0.30],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c3-time-cutoff-plane",
        aria_label: "3D chronological train and test cloud cleanly separated by a time cutoff plane",
        cam: [0.36, 0.30, 9.6, 0.0, 1.25, 0.0],
        orbit_rate: 0.14,
    },
    PresetMeta {
        slug: "c3-rating-plane-fit",
        aria_label: "3D OLS linear regression plane fitting overall rating with vertical residual error sticks",
        cam: [0.54, 0.38, 10.6, 0.0, 1.35, 0.0],
        orbit_rate: 0.16,
    },
    PresetMeta {
        slug: "c3-residual-wall",
        aria_label: "3D OLS residual histogram wall of 15 two-point bins spanning -15 to +15 rating points (centers -14 to +14, clamped edge bins) across 11 leagues",
        cam: [0.54, 0.42, 11.4, 0.0, 1.15, 0.0],
        orbit_rate: 0.14,
    },
    PresetMeta {
        slug: "c3-calibration-surface",
        aria_label: "3D predicted probability versus observed frequency calibration columns along the diagonal",
        cam: [-0.48, 0.44, 10.4, 0.0, 1.05, 0.0],
        orbit_rate: 0.16,
    },
    PresetMeta {
        slug: "c3-model-compare-bars",
        aria_label: "3D per-season accuracy and log-loss bar pairs comparing baseline against logistic regression, separated into in-sample seasons 0-5 and held-out seasons 6-7",
        cam: [0.34, 0.36, 9.6, 0.0, 1.25, 0.0],
        orbit_rate: 0.08,
    },
];

fn slug_matches_attr(slug: &str, attr: &str) -> bool {
    slug.len() == attr.len()
        && slug
            .bytes()
            .zip(attr.bytes())
            .all(|(s, a)| s == a || (s == b'-' && a == b'_'))
}

impl DdsC3Preset {
    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.3.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        PRESET_META[self as usize].slug
    }

    /// Parse `data-sim-preset` (`kebab-case` or `snake_case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        let trimmed = attr.trim();
        ALL_PRESETS
            .iter()
            .copied()
            .find(|p| slug_matches_attr(p.slug(), trimmed))
    }

    /// Accessible default `aria-label`.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        PRESET_META[self as usize].aria_label
    }

    /// Curated studio framing camera per preset.
    #[must_use]
    pub fn default_camera(self) -> Camera3D {
        let c = PRESET_META[self as usize].cam;
        Camera3D::new(c[0], c[1], c[2], Vec3::new(c[3], c[4], c[5]))
    }

    /// Slow ambient orbit speed (radians/sec) during free playback.
    #[must_use]
    pub const fn auto_orbit_rate(self) -> f32 {
        PRESET_META[self as usize].orbit_rate
    }
}

/// Cached analytical payloads computed once per `(preset, seed, league)`.
enum CachedData {
    NullGrid(analytics::NullGridData),
    Duplicates(analytics::TimelineDupData),
    FormTrails(analytics::FormTrailsData),
    RestSurface(Box<analytics::RestSurfaceData>),
    Split(analytics::SplitSummary),
    Ols(Box<analytics::RatingOlsData>),
    Eval(Box<analytics::ModelEvalData>),
}

fn build_null_grid(db: &SoccerDb, _lid: u16, _sc: u8) -> CachedData {
    CachedData::NullGrid(analytics::compute_null_grid(db))
}
fn build_dups(db: &SoccerDb, _lid: u16, sc: u8) -> CachedData {
    CachedData::Duplicates(analytics::compute_duplicate_timeline(db, sc))
}
fn build_trails(db: &SoccerDb, lid: u16, _sc: u8) -> CachedData {
    CachedData::FormTrails(analytics::compute_form_trails(db, lid))
}
fn build_rest(db: &SoccerDb, _lid: u16, _sc: u8) -> CachedData {
    CachedData::RestSurface(Box::new(analytics::compute_rest_surface(db)))
}
fn build_split(db: &SoccerDb, _lid: u16, _sc: u8) -> CachedData {
    CachedData::Split(analytics::compute_split_summary(db, db.seed))
}
fn build_ols(db: &SoccerDb, _lid: u16, _sc: u8) -> CachedData {
    CachedData::Ols(Box::new(analytics::compute_rating_ols(db)))
}
fn build_eval(db: &SoccerDb, _lid: u16, _sc: u8) -> CachedData {
    CachedData::Eval(Box::new(analytics::compute_model_eval(db)))
}

impl CachedData {
    fn build(preset: DdsC3Preset, db: &SoccerDb, league_id: u16, scenario_idx: u8) -> Self {
        const BUILDERS: [fn(&SoccerDb, u16, u8) -> CachedData; 11] = [
            build_null_grid,
            build_dups,
            build_trails,
            build_rest,
            build_split,
            build_split,
            build_split,
            build_ols,
            build_ols,
            build_eval,
            build_eval,
        ];
        BUILDERS[preset as usize](db, league_id, scenario_idx)
    }
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;
const FLAG_YAW_OVERRIDE: u8 = 1 << 5;
const FLAG_PAUSED_BY_REDUCED: u8 = 1 << 6;

/// Unified pure-Rust controller for all 11 Course 3 WebGL2 simulations.
pub struct DdsC3Controller {
    preset: DdsC3Preset,
    db: SoccerDb,
    cached: CachedData,
    camera: Camera3D,
    params: SceneParams,
    batch: SceneBatch,
    flags: u8,
    speed: f32,
    steps: u64,
    scenario_idx: u8,
    last_readout_ms: f64,
}

fn parse_u32_simple(s: &str) -> Option<u32> {
    if s.is_empty() {
        return None;
    }
    let mut acc = 0u32;
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.saturating_mul(10).saturating_add(u32::from(b - b'0'));
    }
    Some(acc)
}

fn split_sign_bytes(bytes: &[u8]) -> (bool, &[u8]) {
    match bytes.split_first() {
        Some((b'-', rest)) => (true, rest),
        Some((b'+', rest)) => (false, rest),
        _ => (false, bytes),
    }
}

fn parse_exp_i32(bytes: &[u8]) -> Option<i32> {
    let (neg, digits) = split_sign_bytes(bytes);
    if digits.is_empty() {
        return None;
    }
    let mut mag = 0i32;
    for &b in digits {
        if !b.is_ascii_digit() {
            return None;
        }
        mag = mag.saturating_mul(10).saturating_add(i32::from(b - b'0'));
    }
    Some(if neg { -mag } else { mag })
}

fn parse_unsigned_f32(rest: &[u8]) -> Option<f32> {
    let mut val = 0.0_f32;
    let mut frac = 0.1_f32;
    let mut seen_dot = false;
    let mut seen = false;
    for &b in rest {
        if b == b'.' && !seen_dot {
            seen_dot = true;
            continue;
        }
        if !b.is_ascii_digit() {
            return None;
        }
        seen = true;
        let d = f32::from(b - b'0');
        if seen_dot {
            val += d * frac;
            frac *= 0.1;
        } else {
            val = val * 10.0 + d;
        }
    }
    seen.then_some(val)
}

fn scale_pow10(mut val: f32, exp: i32) -> f32 {
    if val == 0.0 {
        return 0.0;
    }
    if exp > 85 {
        return f32::INFINITY;
    }
    if exp < -85 {
        return 0.0;
    }
    let (step, count) = if exp >= 0 {
        (10.0_f32, exp)
    } else {
        (0.1_f32, -exp)
    };
    for _ in 0..count {
        val *= step;
    }
    val
}

fn parse_f32_simple(s: &str) -> Option<f32> {
    let (neg, rest) = split_sign_bytes(s.as_bytes());
    let (mantissa, exp) = match rest.iter().position(|&b| b == b'e' || b == b'E') {
        Some(pos) => (&rest[..pos], parse_exp_i32(&rest[pos + 1..])?),
        None => (rest, 0),
    };
    let base = parse_unsigned_f32(mantissa)?;
    let scaled = scale_pow10(base, exp);
    scaled.is_finite().then_some(if neg && scaled != 0.0 {
        -scaled
    } else {
        scaled
    })
}

fn push_u64(dst: &mut String, mut n: u64) {
    if n == 0 {
        dst.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut len = 0usize;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    while len > 0 {
        len -= 1;
        dst.push(char::from(buf[len]));
    }
}

fn push_u32(dst: &mut String, n: u32) {
    push_u64(dst, u64::from(n));
}

fn push_two_digits(dst: &mut String, n: u64) {
    dst.push(char::from(b'0' + ((n / 10) % 10) as u8));
    dst.push(char::from(b'0' + (n % 10) as u8));
}

fn push_fixed2(dst: &mut String, v: f32) {
    let scaled = (v.abs() * 100.0).round() as u64;
    if v < 0.0 {
        dst.push('-');
    }
    push_u64(dst, scaled / 100);
    dst.push('.');
    push_two_digits(dst, scaled % 100);
}

impl DdsC3Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC3Preset, reduced_motion: bool) -> Self {
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        let db = SoccerDb::generate(DEFAULT_SEED);
        let cached = CachedData::build(preset, &db, 1, 0);
        let params = SceneParams {
            reduced_motion,
            ..SceneParams::default()
        };
        Self {
            preset,
            db,
            cached,
            camera: preset.default_camera(),
            params,
            batch: SceneBatch::new(),
            flags,
            speed: 1.0,
            steps: 0,
            scenario_idx: 0,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    #[must_use]
    pub const fn preset(&self) -> DdsC3Preset {
        self.preset
    }

    #[must_use]
    pub const fn aria_label(&self) -> &'static str {
        self.preset.aria_label()
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        (self.flags & FLAG_PLAYING) != 0
    }

    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        (self.flags & FLAG_REDUCED) != 0
    }

    #[must_use]
    pub const fn steps(&self) -> u64 {
        self.steps
    }

    #[must_use]
    pub fn steps_text(&self) -> String {
        let mut s = String::with_capacity(12);
        push_u64(&mut s, self.steps);
        s
    }

    pub fn play(&mut self) {
        self.flags |= FLAG_PLAYING;
        self.flags &= !FLAG_PAUSED_BY_REDUCED;
    }

    pub fn pause(&mut self) {
        self.flags &= !(FLAG_PLAYING | FLAG_PAUSED_BY_REDUCED);
    }

    /// Toggle play/pause state.
    ///
    /// User-initiated playback explicitly overrides `prefers-reduced-motion: reduce` (leaving
    /// `is_reduced_motion()` true so reduced-motion geometry cues stay active while allowing
    /// the learner to animate on demand).
    pub fn toggle_play(&mut self) {
        self.flags ^= FLAG_PLAYING;
        self.flags &= !FLAG_PAUSED_BY_REDUCED;
        self.flags |= FLAG_DIRTY;
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.params.reduced_motion = reduced;
        if reduced {
            if (self.flags & FLAG_PLAYING) != 0 {
                self.flags |= FLAG_PAUSED_BY_REDUCED;
            }
            self.flags |= FLAG_REDUCED | FLAG_DIRTY;
            self.flags &= !FLAG_PLAYING;
        } else {
            self.flags &= !FLAG_REDUCED;
            if (self.flags & FLAG_PAUSED_BY_REDUCED) != 0 {
                self.flags &= !FLAG_PAUSED_BY_REDUCED;
                self.flags |= FLAG_PLAYING;
            }
            self.flags |= FLAG_DIRTY;
        }
    }

    pub fn set_dragging(&mut self, dragging: bool) {
        if dragging {
            self.flags |= FLAG_DRAGGING;
        } else {
            self.flags &= !FLAG_DRAGGING;
        }
    }

    pub fn mark_dirty(&mut self) {
        self.flags |= FLAG_DIRTY;
    }

    /// Reset simulation time, steps, speed, camera, scenario, seed, and parameters to defaults
    /// while intentionally preserving the currently active preset (including presets selected via
    /// `setParams("preset=...")`).
    pub fn reset(&mut self) {
        self.camera = self.preset.default_camera();
        self.params = SceneParams {
            reduced_motion: self.is_reduced_motion(),
            ..SceneParams::default()
        };
        self.speed = 1.0;
        self.steps = 0;
        self.scenario_idx = 0;
        if self.db.seed != DEFAULT_SEED {
            self.db = SoccerDb::generate(DEFAULT_SEED);
        }
        self.cached = CachedData::build(self.preset, &self.db, self.params.league_id, 0);
        self.flags &= !(FLAG_YAW_OVERRIDE | FLAG_PAUSED_BY_REDUCED);
        self.flags |= FLAG_DIRTY;
    }

    const fn is_seed_scenario_preset(&self) -> bool {
        !matches!(
            self.preset,
            DdsC3Preset::DuplicateStacks
                | DdsC3Preset::FormTrails
                | DdsC3Preset::RestSurface
                | DdsC3Preset::LeakageBeams
        )
    }

    fn apply_scenario(&mut self, idx: u8) {
        let s = idx % 4;
        self.scenario_idx = s;
        self.params.merge = None;
        let leagues = [1u16, 2, 5, 3];
        self.params.league_id = leagues[usize::from(s)];
        self.params.clean_mode = !s.is_multiple_of(2);
        match self.preset {
            DdsC3Preset::DuplicateStacks | DdsC3Preset::FormTrails => {
                self.cached = CachedData::build(self.preset, &self.db, self.params.league_id, s);
            }
            DdsC3Preset::RestSurface | DdsC3Preset::LeakageBeams => {}
            _ => {
                let new_seed = DEFAULT_SEED + u64::from(s);
                if self.db.seed != new_seed {
                    self.db = SoccerDb::generate(new_seed);
                    self.params.seed = new_seed;
                    self.cached =
                        CachedData::build(self.preset, &self.db, self.params.league_id, s);
                }
            }
        }
        self.flags |= FLAG_DIRTY;
    }

    /// Cycle interactive learner scenario.
    ///
    /// On seed-cycling presets, if an explicit `seed=` parameter already selected the next
    /// scenario's seed, advance one extra slot so every Scenario click visibly transitions.
    pub fn cycle_scenario(&mut self) {
        let mut next = (self.scenario_idx + 1) % 4;
        if self.is_seed_scenario_preset() && self.db.seed == DEFAULT_SEED + u64::from(next) {
            next = (next + 1) % 4;
        }
        self.apply_scenario(next);
    }

    pub fn orbit_camera(&mut self, d_yaw: f32, d_pitch: f32) {
        self.camera.orbit(d_yaw, d_pitch);
        self.flags |= FLAG_YAW_OVERRIDE | FLAG_DIRTY;
    }

    pub fn zoom_camera(&mut self, factor: f32) {
        self.camera.zoom(factor);
        self.flags |= FLAG_DIRTY;
    }

    pub fn advance_frame(&mut self, dt_sec: f32) {
        if !self.is_playing() || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.step_inner(dt_sec * self.speed);
    }

    /// Deterministic frame advance (`SIM-BRIDGE-001` `step(dt_sec)`).
    pub fn step_deterministic(&mut self, dt_sec: f32) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.step_inner(dt_sec * self.speed);
    }

    /// Deterministic absolute jump to `t_sec` (`SIM-BRIDGE-001` `stepTo(t_sec)`).
    ///
    /// Sets `steps` to the canonical 60 Hz frame index `(t_sec * 60.0).round() as u64`, whereas
    /// `step_deterministic(dt_sec)` increments `steps` by `1` per call while advancing `time_sec`
    /// by `dt_sec * speed`, so `steps` differs between the two APIs when `speed != 1.0`.
    /// Preserves custom pitch/zoom overrides and locks yaw only when `FLAG_YAW_OVERRIDE` is active.
    pub fn step_to(&mut self, t_sec: f32) {
        if !t_sec.is_finite() || t_sec < 0.0 {
            return;
        }
        self.params.time_sec = t_sec;
        if (self.flags & FLAG_YAW_OVERRIDE) == 0 {
            self.camera.yaw = self.preset.default_camera().yaw;
            self.camera
                .orbit(t_sec * self.preset.auto_orbit_rate(), 0.0);
        }
        self.steps = (t_sec * 60.0).round() as u64;
        self.flags |= FLAG_DIRTY;
    }

    fn step_inner(&mut self, dt_sec: f32) {
        self.params.time_sec += dt_sec;
        self.steps = self.steps.saturating_add(1);
        if (self.flags & (FLAG_DRAGGING | FLAG_YAW_OVERRIDE)) == 0 {
            self.camera.yaw = self.preset.default_camera().yaw;
            self.camera
                .orbit(self.params.time_sec * self.preset.auto_orbit_rate(), 0.0);
        }
        self.flags |= FLAG_DIRTY;
    }

    fn set_speed(&mut self, num: f32) {
        self.speed = num.clamp(0.05, 8.0);
    }

    fn set_time(&mut self, num: f32) {
        self.step_to(num.max(0.0));
    }

    fn set_bar_scale(&mut self, num: f32) {
        self.params.bar_scale = Some(num.clamp(0.0, 2.0));
    }

    fn set_plane_sweep(&mut self, num: f32) {
        self.params.plane_sweep = Some(num.clamp(0.0, 1.0));
    }

    fn set_explode(&mut self, num: f32) {
        self.params.explode = Some(num.clamp(0.0, 1.0));
    }

    fn set_merge(&mut self, num: f32) {
        let clamped = num.clamp(0.0, 1.0);
        self.params.merge = Some(clamped);
        if self.preset == DdsC3Preset::LeakageBeams {
            self.params.clean_mode = clamped <= 0.03;
        }
    }

    fn set_height(&mut self, num: f32) {
        self.params.height = Some(num.clamp(0.0, 2.0));
    }

    fn set_orbit_deg(&mut self, num: f32) {
        self.camera.yaw = self.preset.default_camera().yaw + num.to_radians();
        self.flags |= FLAG_YAW_OVERRIDE;
    }

    fn set_yaw(&mut self, num: f32) {
        self.camera.yaw = self.preset.default_camera().yaw + num;
        self.flags |= FLAG_YAW_OVERRIDE;
    }

    fn set_pitch(&mut self, num: f32) {
        self.camera.pitch = (self.preset.default_camera().pitch + num).clamp(-1.35, 1.35);
    }

    fn set_zoom(&mut self, num: f32) {
        if num > 0.0 {
            self.camera.distance = (self.preset.default_camera().distance * num.clamp(0.25, 4.0))
                .clamp(CAMERA_MIN_DISTANCE, CAMERA_MAX_DISTANCE);
        }
    }

    fn apply_numeric_override(&mut self, key: &str, val: &str) {
        type NumHandler = fn(&mut DdsC3Controller, f32);
        const TABLE: &[(&str, NumHandler)] = &[
            ("speed", DdsC3Controller::set_speed),
            ("t", DdsC3Controller::set_time),
            ("time", DdsC3Controller::set_time),
            ("bar_scale", DdsC3Controller::set_bar_scale),
            ("pairs", DdsC3Controller::set_bar_scale),
            ("stack", DdsC3Controller::set_bar_scale),
            ("plane_sweep", DdsC3Controller::set_plane_sweep),
            ("trail", DdsC3Controller::set_plane_sweep),
            ("plane", DdsC3Controller::set_plane_sweep),
            ("explode", DdsC3Controller::set_explode),
            ("holes", DdsC3Controller::set_explode),
            ("sticks", DdsC3Controller::set_explode),
            ("divert_test", DdsC3Controller::set_explode),
            ("merge", DdsC3Controller::set_merge),
            ("leak", DdsC3Controller::set_merge),
            ("height", DdsC3Controller::set_height),
            ("surface", DdsC3Controller::set_height),
            ("wall", DdsC3Controller::set_height),
            ("orbit_deg", DdsC3Controller::set_orbit_deg),
            ("yaw", DdsC3Controller::set_yaw),
            ("pitch", DdsC3Controller::set_pitch),
            ("zoom", DdsC3Controller::set_zoom),
        ];
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        if let Some(&(_, handler)) = TABLE.iter().find(|&&(k, _)| k == key) {
            handler(self, num);
        }
    }

    fn set_preset_str(&mut self, val: &str) {
        if let Some(p) = DdsC3Preset::from_attr(val) {
            let time_sec = self.params.time_sec;
            let reduced_motion = self.is_reduced_motion();
            if self.db.seed != DEFAULT_SEED {
                self.db = SoccerDb::generate(DEFAULT_SEED);
            }
            self.preset = p;
            self.camera = p.default_camera();
            self.params = SceneParams {
                time_sec,
                reduced_motion,
                seed: self.db.seed,
                ..SceneParams::default()
            };
            self.scenario_idx = 0;
            self.cached = CachedData::build(p, &self.db, self.params.league_id, 0);
            self.flags &= !FLAG_YAW_OVERRIDE;
        }
    }

    fn set_scenario_str(&mut self, val: &str) {
        if let Some(idx) = parse_u32_simple(val) {
            self.apply_scenario((idx % 4) as u8);
        }
    }

    fn set_seed_str(&mut self, val: &str) {
        if let Some(s) = parse_u32_simple(val) {
            self.db = SoccerDb::generate(u64::from(s));
            self.params.seed = u64::from(s);
            self.cached = CachedData::build(
                self.preset,
                &self.db,
                self.params.league_id,
                self.scenario_idx,
            );
        }
    }

    fn set_league_str(&mut self, val: &str) {
        if let Some(id) = self.db.try_resolve_league_id(val) {
            self.params.league_id = id;
            if self.preset == DdsC3Preset::FormTrails {
                self.cached = CachedData::build(
                    self.preset,
                    &self.db,
                    self.params.league_id,
                    self.scenario_idx,
                );
            }
        }
    }

    fn set_mode_str(&mut self, val: &str) {
        self.params.clean_mode = val.eq_ignore_ascii_case("clean");
        self.params.merge = None;
    }

    fn set_step_str(&mut self, val: &str) {
        let n = parse_u32_simple(val).unwrap_or(0).min(600);
        for _ in 0..n {
            self.step_deterministic(1.0 / 60.0);
        }
    }

    fn apply_discrete_override(&mut self, key: &str, val: &str) {
        type StrHandler = fn(&mut DdsC3Controller, &str);
        const TABLE: &[(&str, StrHandler)] = &[
            ("scenario", DdsC3Controller::set_scenario_str),
            ("seed", DdsC3Controller::set_seed_str),
            ("league", DdsC3Controller::set_league_str),
            ("mode", DdsC3Controller::set_mode_str),
            ("beams", DdsC3Controller::set_mode_str),
            ("step", DdsC3Controller::set_step_str),
        ];
        if let Some(&(_, handler)) = TABLE.iter().find(|&&(k, _)| k == key) {
            handler(self, val);
        }
    }

    fn split_param_pair(pair: &str) -> Option<(&str, &str)> {
        let (k, v) = pair.trim().split_once('=')?;
        Some((k.trim(), v.trim()))
    }

    /// Apply `SIM-BRIDGE-001` `key=val&key2=val2` parameter specification string.
    ///
    /// Any `preset=` key is applied first (resetting preset-specific defaults and `db.seed`)
    /// before remaining keys so `league=GER&preset=c3-form-trails` and
    /// `preset=c3-form-trails&league=GER` yield identical state. Remaining keys apply
    /// left-to-right with standard last-write-wins semantics (e.g. `merge=0.8&mode=clean` ends in
    /// Clean mode, whereas `mode=clean&merge=0.8` ends in Leaky mode at `merge=0.8`, keeping
    /// `clean_mode`, `merge`, `scenario_label()`, and beam geometry synchronized in both orders).
    pub fn apply_params(&mut self, spec: &str) {
        for (key, val) in spec
            .split(['&', ';', ',', '\n', ' '])
            .filter_map(Self::split_param_pair)
        {
            if key == "preset" {
                self.set_preset_str(val);
            }
        }
        for (key, val) in spec
            .split(['&', ';', ',', '\n', ' '])
            .filter_map(Self::split_param_pair)
        {
            if key != "preset" {
                self.apply_discrete_override(key, val);
                self.apply_numeric_override(key, val);
            }
        }
        self.flags |= FLAG_DIRTY;
    }

    #[must_use]
    pub const fn should_render_frame(&self) -> bool {
        (self.flags & FLAG_DIRTY) != 0 || (self.flags & FLAG_FIRST_FRAME) == 0
    }

    pub fn mark_frame_rendered(&mut self) {
        self.flags &= !FLAG_DIRTY;
        self.flags |= FLAG_FIRST_FRAME;
    }

    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        if !now_ms.is_finite() {
            return false;
        }
        if now_ms - self.last_readout_ms >= DEFAULT_READOUT_INTERVAL_MS {
            self.last_readout_ms = now_ms;
            true
        } else {
            false
        }
    }

    fn league_spec(league_id: u16) -> &'static LeagueSpec {
        LEAGUE_SPECS
            .iter()
            .find(|s| s.id == league_id)
            .unwrap_or(&LEAGUE_SPECS[0])
    }

    fn league_label(league_id: u16) -> String {
        let spec = Self::league_spec(league_id);
        let mut s = String::with_capacity(spec.code.len() + 5 + spec.country.len());
        s.push_str(spec.code);
        s.push_str(" · ");
        s.push_str(spec.country);
        s
    }

    fn seed_label(seed: u64) -> &'static str {
        match seed {
            1208 => "EUR · Seed 1208",
            1209 => "EUR · Seed 1209",
            1210 => "EUR · Seed 1210",
            1211 => "EUR · Seed 1211",
            _ => "EUR · Custom Seed",
        }
    }

    #[must_use]
    pub fn scenario_label(&self) -> String {
        const FIXTURES: [&str; 4] = [
            "Fixture · Base",
            "Fixture · Burst",
            "Fixture · Sparse",
            "Fixture · Heavy",
        ];
        match self.preset {
            DdsC3Preset::DuplicateStacks => {
                String::from(FIXTURES[usize::from(self.scenario_idx % 4)])
            }
            DdsC3Preset::LeakageBeams => String::from(if self.params.clean_mode {
                "Mode · Clean"
            } else {
                "Mode · Leaky"
            }),
            DdsC3Preset::FormTrails | DdsC3Preset::RestSurface => {
                Self::league_label(self.params.league_id)
            }
            _ => String::from(Self::seed_label(self.db.seed)),
        }
    }

    fn format_cached_a(cached: &CachedData, s: &mut String) {
        match cached {
            CachedData::NullGrid(g) => {
                s.push_str("Null voids=");
                push_u32(s, g.null_count);
                s.push_str(" / ");
                push_u32(s, g.total_cells);
            }
            CachedData::Duplicates(d) => {
                s.push_str("Fixture · dup=");
                push_u32(s, d.dup_rows);
                s.push_str(" · gaps=");
                push_u32(s, d.gap_slots);
            }
            CachedData::FormTrails(f) => {
                push_u32(s, f.trails.len() as u32);
                s.push_str(" teams · 5-game window");
            }
            CachedData::RestSurface(r) => {
                s.push_str("Synth rest · base=");
                push_fixed2(s, r.baseline_rate * 100.0);
                s.push('%');
            }
            _ => {}
        }
    }

    fn format_cached_b(preset: DdsC3Preset, cached: &CachedData, s: &mut String) {
        match cached {
            CachedData::Split(sp) => {
                if preset == DdsC3Preset::RandomSplitConveyor {
                    s.push_str("Rand 80/20 · Leaked=");
                    push_u32(s, sp.random_leaked_future);
                } else {
                    s.push_str("Train=");
                    push_u32(s, sp.train_rows);
                    s.push_str(" · Test=");
                    push_u32(s, sp.test_rows);
                }
            }
            CachedData::Ols(o) => {
                s.push_str("OLS RMSE=");
                push_fixed2(s, o.rmse);
                s.push_str(" · b1=");
                push_fixed2(s, o.b1);
            }
            CachedData::Eval(e) => {
                s.push_str("Held-out ECE=");
                push_fixed2(s, e.ece);
                s.push_str(" · S7 LL=");
                push_fixed2(s, e.log_loss[7]);
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(48);
        Self::format_cached_a(&self.cached, &mut s);
        Self::format_cached_b(self.preset, &self.cached, &mut s);
        s
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        let cs = (self.params.time_sec.max(0.0) * 100.0).round() as u64;
        let mut s = String::with_capacity(28);
        s.push_str("t=");
        push_u64(&mut s, cs / 100);
        s.push('.');
        push_two_digits(&mut s, cs % 100);
        s.push_str("s · seed=");
        push_u64(&mut s, self.db.seed);
        s
    }

    fn dispatch_split(
        preset: DdsC3Preset,
        sp: &analytics::SplitSummary,
        params: &SceneParams,
        batch: &mut SceneBatch,
    ) {
        match preset {
            DdsC3Preset::LeakageBeams => scenes_a::build_leakage_beams(sp, params, batch),
            DdsC3Preset::RandomSplitConveyor => {
                scenes_a::build_random_split_conveyor(sp, params, batch);
            }
            _ => scenes_b::build_time_cutoff_plane(sp, params, batch),
        }
    }

    fn dispatch_ols(
        preset: DdsC3Preset,
        ols: &analytics::RatingOlsData,
        params: &SceneParams,
        batch: &mut SceneBatch,
    ) {
        if preset == DdsC3Preset::RatingPlaneFit {
            scenes_b::build_rating_plane_fit(ols, params, batch);
        } else {
            scenes_b::build_residual_wall(ols, params, batch);
        }
    }

    fn dispatch_eval(
        preset: DdsC3Preset,
        eval: &analytics::ModelEvalData,
        params: &SceneParams,
        batch: &mut SceneBatch,
    ) {
        if preset == DdsC3Preset::CalibrationSurface {
            scenes_b::build_calibration_surface(eval, params, batch);
        } else {
            scenes_b::build_model_compare_bars(eval, params, batch);
        }
    }

    fn dispatch_scene_a(cached: &CachedData, params: &SceneParams, batch: &mut SceneBatch) {
        match cached {
            CachedData::NullGrid(g) => scenes_a::build_null_voids(g, params, batch),
            CachedData::Duplicates(d) => scenes_a::build_duplicate_stacks(d, params, batch),
            CachedData::FormTrails(f) => scenes_a::build_form_trails(f, params, batch),
            CachedData::RestSurface(r) => scenes_a::build_rest_surface(r, params, batch),
            _ => {}
        }
    }

    fn dispatch_scene_b(
        preset: DdsC3Preset,
        cached: &CachedData,
        params: &SceneParams,
        batch: &mut SceneBatch,
    ) {
        match cached {
            CachedData::Split(sp) => Self::dispatch_split(preset, sp, params, batch),
            CachedData::Ols(o) => Self::dispatch_ols(preset, o, params, batch),
            CachedData::Eval(e) => Self::dispatch_eval(preset, e, params, batch),
            _ => {}
        }
    }

    /// Populate and return `(camera, scene_batch)` for WebGL2 rendering.
    pub fn prepare_scene(&mut self) -> (&Camera3D, &SceneBatch) {
        self.batch.clear();
        Self::dispatch_scene_a(&self.cached, &self.params, &mut self.batch);
        Self::dispatch_scene_b(self.preset, &self.cached, &self.params, &mut self.batch);
        (&self.camera, &self.batch)
    }
}

/// Parse URL query string (`?embed=1&chrome=0&alpha=1`) into `(embed, chrome_zero, alpha)`.
#[must_use]
pub fn parse_embed_flags(search: &str) -> (bool, bool, bool) {
    let mut embed = false;
    let mut chrome_zero = false;
    let mut alpha = false;
    for pair in search.trim_start_matches('?').split('&') {
        let Some((k, v)) = pair.split_once('=') else {
            continue;
        };
        match (k, v) {
            ("embed", "1" | "true") => embed = true,
            ("chrome", "0" | "false") => chrome_zero = true,
            ("alpha", "1" | "true") => alpha = true,
            _ => {}
        }
    }
    (embed, chrome_zero, alpha)
}

/// Extract optional `?manual_step=1` override from query string.
#[must_use]
pub fn parse_manual_step_query(search: &str) -> bool {
    search
        .trim_start_matches('?')
        .split('&')
        .any(|pair| matches!(pair.split_once('='), Some(("manual_step", "1" | "true"))))
}

/// Return the latest (last) intersection state in an `IntersectionObserver` callback batch.
/// Using the last entry ensures a fast-scroll batch `[true, false]` resolves to `Some(false)`.
#[must_use]
pub fn latest_entry_intersecting(entries: &[bool]) -> Option<bool> {
    entries.last().copied()
}

/// Convert a Ctrl/Cmd+wheel (or trackpad pinch) delta into a camera zoom factor.
///
/// Plain vertical wheel scrolling (`modifier_held == false`), horizontal-only (`0.0`),
/// and non-finite deltas return `None` so normal page scrolling over embedded canvases is
/// never hijacked.
#[must_use]
pub fn wheel_zoom_factor(dy: f64, modifier_held: bool) -> Option<f32> {
    if !modifier_held || !dy.is_finite() || dy == 0.0 {
        None
    } else if dy > 0.0 {
        Some(1.10)
    } else {
        Some(1.0 / 1.10)
    }
}

/// Select which canvas index receives `window.__paimlSim` and `?sim=` overrides.
///
/// Each entry in `candidates` is `(is_primary, has_valid_attr)`. Prefers the first mountable
/// primary canvas, falling back to the first mountable canvas so an unrecognized
/// `data-sim-preset` on a primary element never strands the bridge unbound.
#[must_use]
pub fn select_bridge_canvas_index(
    candidates: &[(bool, bool)],
    has_query_preset: bool,
) -> Option<usize> {
    candidates
        .iter()
        .position(|&(is_primary, valid_attr)| is_primary && (valid_attr || has_query_preset))
        .or_else(|| {
            candidates
                .iter()
                .position(|&(_, valid_attr)| valid_attr || has_query_preset)
        })
}

/// Extract optional `?sim=<slug>` override from query string.
#[must_use]
pub fn parse_sim_query(search: &str) -> Option<DdsC3Preset> {
    for pair in search.trim_start_matches('?').split('&') {
        if let Some(("sim", val)) = pair.split_once('=') {
            return DdsC3Preset::from_attr(val);
        }
    }
    None
}

/// Generate the 2-line ES module boot script (`dds_c3_boot.js`, zero hand-written JS).
pub fn boot_js(loader_filename: &str) -> Result<String, String> {
    let stem = loader_filename
        .strip_suffix(".js")
        .or_else(|| loader_filename.strip_suffix(".mjs"))
        .ok_or_else(|| String::from("invalid loader filename: must end with .js or .mjs"))?;
    if stem.is_empty()
        || !stem
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'))
    {
        return Err(String::from("invalid loader filename"));
    }
    let mut out = String::with_capacity(loader_filename.len() + 36);
    out.push_str("import init from \"./");
    out.push_str(loader_filename);
    out.push_str("\";\nvoid init();\n");
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_11_c3_presets_parse_render_and_report_invariants() {
        assert_eq!(ALL_PRESETS.len(), 11);
        for preset in ALL_PRESETS {
            let slug = preset.slug();
            assert_eq!(DdsC3Preset::from_attr(slug), Some(preset));
            let snake = slug.replace('-', "_");
            assert_eq!(DdsC3Preset::from_attr(&snake), Some(preset));
            assert_ne!(preset.aria_label(), "");

            let mut ctrl = DdsC3Controller::new(preset, false);
            assert_eq!(ctrl.preset(), preset);
            assert!(ctrl.is_playing());
            assert!(!ctrl.is_reduced_motion());
            ctrl.step_to(3.2);
            let (_cam, batch) = ctrl.prepare_scene();
            assert!(
                batch.total_vertices() > 150,
                "{slug} emitted too few vertices: {}",
                batch.total_vertices()
            );
            for buf in [
                &batch.solid_tris,
                &batch.glass_tris,
                &batch.lines,
                &batch.points,
            ] {
                for &v in buf {
                    assert!(v.is_finite(), "{slug} emitted non-finite vertex");
                }
            }
            assert_ne!(ctrl.invariant_readout(), "");
            assert!(ctrl.metric_readout().contains("seed=1208"));

            // Reduced-motion renders exact final-state geometry even at t=0.
            let mut rm = DdsC3Controller::new(preset, true);
            let (_cam_rm, batch_rm) = rm.prepare_scene();
            let rm_solid = batch_rm.solid_tris.clone();
            let rm_glass = batch_rm.glass_tris.clone();
            let rm_lines = batch_rm.lines.clone();
            let rm_pts = batch_rm.points.clone();
            if preset == DdsC3Preset::LeakageBeams {
                let mut peak = DdsC3Controller::new(preset, false);
                peak.apply_params("merge=1.0");
                let (_, b_peak) = peak.prepare_scene();
                assert_eq!(rm_solid, b_peak.solid_tris, "{slug} rm solid != peak");
                assert_eq!(rm_glass, b_peak.glass_tris, "{slug} rm glass != peak");
                assert_eq!(rm_lines, b_peak.lines, "{slug} rm lines != peak");
                assert_eq!(rm_pts, b_peak.points, "{slug} rm points != peak");
            } else {
                let mut final_ctrl = DdsC3Controller::new(preset, false);
                final_ctrl.step_to(10.0);
                let (_, b_fin) = final_ctrl.prepare_scene();
                assert_eq!(rm_solid, b_fin.solid_tris, "{slug} rm solid != final");
                assert_eq!(rm_glass, b_fin.glass_tris, "{slug} rm glass != final");
                assert_eq!(rm_lines, b_fin.lines, "{slug} rm lines != final");
                assert_eq!(rm_pts, b_fin.points, "{slug} rm points != final");

                let mut start_ctrl = DdsC3Controller::new(preset, false);
                let (_, b_start) = start_ctrl.prepare_scene();
                let differs = (&rm_solid, &rm_glass, &rm_lines, &rm_pts)
                    != (
                        &b_start.solid_tris,
                        &b_start.glass_tris,
                        &b_start.lines,
                        &b_start.points,
                    );
                assert!(
                    differs,
                    "{slug} rm geometry must differ from t=0 non-reduced-motion frame"
                );
            }
        }
        assert_eq!(DdsC3Preset::from_attr("unknown"), None);
    }

    #[test]
    fn controller_lifecycle_params_embed_and_boot_js() {
        let mut ctrl = DdsC3Controller::new(DdsC3Preset::LeakageBeams, true);
        assert!(ctrl.is_reduced_motion());
        assert!(!ctrl.is_playing());
        ctrl.advance_frame(0.1);
        assert_eq!(ctrl.steps(), 0);
        // Verify set_reduced_motion marks dirty on BOTH transitions after a rendered frame.
        ctrl.mark_frame_rendered();
        assert!(!ctrl.should_render_frame());
        ctrl.set_reduced_motion(false);
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.should_render_frame());
        ctrl.mark_frame_rendered();
        assert!(!ctrl.should_render_frame());
        ctrl.set_reduced_motion(true);
        assert!(ctrl.is_reduced_motion());
        assert!(!ctrl.is_playing());
        assert!(ctrl.should_render_frame());
        ctrl.play();
        assert!(ctrl.is_playing());
        ctrl.advance_frame(1.0 / 60.0);
        assert_eq!(ctrl.steps(), 1);
        ctrl.pause();
        assert!(!ctrl.is_playing());
        ctrl.toggle_play();
        assert!(ctrl.is_playing());
        ctrl.set_dragging(true);
        ctrl.orbit_camera(0.1, 0.1);
        ctrl.zoom_camera(1.05);
        ctrl.step_deterministic(0.05);
        ctrl.step_deterministic(-1.0);
        ctrl.step_to(-1.0);
        ctrl.set_dragging(false);
        ctrl.mark_dirty();
        assert!(ctrl.should_render_frame());
        ctrl.mark_frame_rendered();
        assert!(!ctrl.should_render_frame());

        // Exercise leaky (t=2.5), decay (t=5.5), clean (mode=clean), and explicit merge override on LeakageBeams.
        ctrl.step_to(5.5);
        let _ = ctrl.prepare_scene();
        ctrl.apply_params("mode=clean");
        let clean_lines_cnt = ctrl.prepare_scene().1.lines.len();
        assert_eq!(ctrl.scenario_label(), "Mode · Clean");
        ctrl.apply_params("merge=0.8");
        assert_eq!(ctrl.scenario_label(), "Mode · Leaky");
        let merge_lines_cnt = ctrl.prepare_scene().1.lines.len();
        assert!(
            merge_lines_cnt > clean_lines_cnt,
            "merge=0.8 must draw leakage beams"
        );
        // Switching to clean mode via Scenario button or mode=clean MUST clear merge and remove beams!
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "Mode · Clean");
        assert_eq!(ctrl.params.merge, None);
        assert_eq!(ctrl.prepare_scene().1.lines.len(), clean_lines_cnt);
        ctrl.apply_params("merge=0.8&mode=clean");
        assert_eq!(ctrl.scenario_label(), "Mode · Clean");
        assert_eq!(ctrl.prepare_scene().1.lines.len(), clean_lines_cnt);
        // Last-write-wins: mode=clean followed by merge=0.8 re-enables leaky beams & label.
        ctrl.apply_params("mode=clean&merge=0.8");
        assert_eq!(ctrl.scenario_label(), "Mode · Leaky");
        assert_eq!(ctrl.prepare_scene().1.lines.len(), merge_lines_cnt);
        ctrl.apply_params("merge=0");
        assert_eq!(ctrl.scenario_label(), "Mode · Clean");
        assert_eq!(ctrl.prepare_scene().1.lines.len(), clean_lines_cnt);

        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(100.0));
        assert!(ctrl.should_update_readout(300.0));
        assert!(!ctrl.should_update_readout(f64::NAN));
        assert_ne!(ctrl.steps_text(), "");

        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "Mode · Leaky");

        // Verify FormTrails reset rebuilds cached trails back to league 1.
        let mut ft_ctrl = DdsC3Controller::new(DdsC3Preset::FormTrails, false);
        let eng_lines = ft_ctrl.prepare_scene().1.lines.clone();
        ft_ctrl.cycle_scenario();
        assert_eq!(ft_ctrl.scenario_label(), "ESP · Spain");
        let esp_lines = ft_ctrl.prepare_scene().1.lines.clone();
        assert_ne!(eng_lines, esp_lines);
        ft_ctrl.reset();
        assert_eq!(ft_ctrl.scenario_label(), "ENG · England");
        assert_eq!(ft_ctrl.prepare_scene().1.lines, eng_lines);
    }

    #[test]
    fn params_override_idempotency_and_reset_restore_speed() {
        let mut ctrl = DdsC3Controller::new(DdsC3Preset::LeakageBeams, false);
        ctrl.apply_params("league=ESP");
        ctrl.apply_params(
            "preset=bad&seed=bad&preset=c3-form-trails&scenario=1&league=FRA&mode=leaky&speed=2.0\
             &bar_scale=0.8&plane_sweep=0.6&explode=0.7&merge=0.5&height=1.1\
             &orbit_deg=30&yaw=+0.1&pitch=-0.05&zoom=1.1&zoom=0&step=3&seed=1209&bad=xyz&noop",
        );
        assert_eq!(ctrl.preset(), DdsC3Preset::FormTrails);
        assert_eq!(ctrl.scenario_label(), "FRA · France");
        assert!((ctrl.speed - 2.0).abs() < 1e-5);
        assert!((ctrl.params.bar_scale.unwrap() - 0.8).abs() < 1e-5);
        assert!((ctrl.params.plane_sweep.unwrap() - 0.6).abs() < 1e-5);
        assert!((ctrl.params.explode.unwrap() - 0.7).abs() < 1e-5);
        assert!((ctrl.params.merge.unwrap() - 0.5).abs() < 1e-5);
        assert!((ctrl.params.height.unwrap() - 1.1).abs() < 1e-5);
        assert!(!ctrl.params.clean_mode);
        assert_eq!(ctrl.db.seed, 1209);
        ctrl.apply_params("yaw=+0.1&pitch=-0.05&zoom=1.1");
        let cam_yaw = ctrl.camera.yaw;
        let cam_pitch = ctrl.camera.pitch;
        let cam_dist = ctrl.camera.distance;
        ctrl.apply_params("yaw=+0.1&pitch=-0.05&zoom=1.1");
        assert!((ctrl.camera.yaw - cam_yaw).abs() < 1e-6);
        assert!((ctrl.camera.pitch - cam_pitch).abs() < 1e-6);
        assert!((ctrl.camera.distance - cam_dist).abs() < 1e-6);
        ctrl.apply_params("t=2.0");
        assert!((ctrl.camera.yaw - cam_yaw).abs() < 1e-6);
        ctrl.apply_params("scenario=0");
        assert_eq!(ctrl.params.league_id, 1);
        assert!(!ctrl.params.clean_mode);
        let (_c, b) = ctrl.prepare_scene();
        assert!(b.total_vertices() > 100);
        assert!(parse_manual_step_query("?embed=1&manual_step=1"));
        assert!(!parse_manual_step_query("?embed=1"));
        assert!(!parse_manual_step_query("?embed=1&chrome=0&alpha=1"));
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
        assert_eq!(ctrl.steps_text(), "0");
        assert!((ctrl.speed - 1.0).abs() < 1e-6);
    }

    #[test]
    fn parsers_split_cutoff_embed_and_boot_js() {
        // All-league preset cycles deterministic seeds cleanly & reflects custom seeds accurately.
        let mut null_ctrl = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        assert_eq!(null_ctrl.scenario_label(), "EUR · Seed 1208");
        null_ctrl.cycle_scenario();
        assert_eq!(null_ctrl.scenario_label(), "EUR · Seed 1209");
        assert_eq!(null_ctrl.db.seed, 1209);
        null_ctrl.cycle_scenario();
        assert_eq!(null_ctrl.scenario_label(), "EUR · Seed 1210");
        null_ctrl.cycle_scenario();
        assert_eq!(null_ctrl.scenario_label(), "EUR · Seed 1211");
        null_ctrl.apply_params("seed=42");
        assert_eq!(null_ctrl.scenario_label(), "EUR · Custom Seed");
        null_ctrl.apply_params("scenario=0");
        assert_eq!(null_ctrl.db.seed, DEFAULT_SEED);
        null_ctrl.apply_params("scenario=0");
        null_ctrl.cycle_scenario();
        null_ctrl.reset();
        assert_eq!(null_ctrl.db.seed, DEFAULT_SEED);

        // Verify LeakageBeams reduced-motion renders full beams, clean mode removes them, and phase decay works.
        let mut lk = DdsC3Controller::new(DdsC3Preset::LeakageBeams, true);
        let leaky_lines = lk.prepare_scene().1.lines.len();
        lk.set_reduced_motion(false);
        lk.step_to(5.5);
        let _ = lk.prepare_scene();
        lk.apply_params("mode=clean");
        let clean_lines = lk.prepare_scene().1.lines.len();
        assert!(leaky_lines > clean_lines);

        // Verify TimeCutoffPlane keeps all points strictly separated from cut_x = 1.45.
        let mut tc = DdsC3Controller::new(DdsC3Preset::TimeCutoffPlane, true);
        let tc_pts = &tc.prepare_scene().1.points;
        assert_ne!(tc_pts.as_slice(), []);
        for i in (0..tc_pts.len()).step_by(math3d::VERTEX_FLOATS) {
            assert!((tc_pts[i] - 1.45).abs() >= 0.15);
        }

        // Verify RandomSplitConveyor readout reports leaked future count and calibration skips empty bins.
        let rsc = DdsC3Controller::new(DdsC3Preset::RandomSplitConveyor, true);
        assert!(rsc.invariant_readout().contains("Leaked="));
    }

    #[test]
    fn bridge_canvas_selection_calibration_and_boot_js() {
        assert_eq!(select_bridge_canvas_index(&[], false), None);
        assert_eq!(
            select_bridge_canvas_index(&[(false, true), (false, true)], false),
            Some(0)
        );
        assert_eq!(
            select_bridge_canvas_index(&[(false, true), (true, true), (false, true)], false),
            Some(1)
        );
        assert_eq!(
            select_bridge_canvas_index(&[(true, true), (true, true)], false),
            Some(0)
        );
        assert_eq!(
            select_bridge_canvas_index(&[(true, false), (false, true)], false),
            Some(1)
        );
        assert_eq!(
            select_bridge_canvas_index(&[(true, false), (false, true)], true),
            Some(0)
        );
        assert_eq!(
            select_bridge_canvas_index(&[(true, false), (false, false)], false),
            None
        );

        let mut cal_eval = analytics::ModelEvalData {
            cal_pred_mean: [0.0; 10],
            cal_obs_rate: [0.0; 10],
            cal_counts: [0; 10],
            max_cal_count: 100,
            ece: 0.08,
            w0: 0.0,
            w1: 1.0,
            p_base: 0.46,
            base_acc: [0.5; 8],
            log_acc: [0.6; 8],
            base_loss: [0.69; 8],
            log_loss: [0.64; 8],
        };
        cal_eval.cal_counts[7] = 100;
        cal_eval.cal_pred_mean[7] = 0.78;
        cal_eval.cal_obs_rate[7] = 0.65;
        let mut cal_batch = SceneBatch::new();
        scenes_b::build_calibration_surface(&cal_eval, &SceneParams::default(), &mut cal_batch);
        assert!(cal_batch.total_vertices() > 40);

        let mut neg_buf = String::new();
        push_fixed2(&mut neg_buf, -1.25);
        assert_eq!(neg_buf, "-1.25");
        assert_eq!(parse_u32_simple(""), None);
        assert_eq!(parse_u32_simple("12a"), None);
        assert_eq!(parse_f32_simple(""), None);
        assert_eq!(parse_f32_simple("1.2.3"), None);

        assert_eq!(
            parse_embed_flags("?embed=1&chrome=0&alpha=1&foo=bar&noval"),
            (true, true, true)
        );
        assert_eq!(parse_embed_flags(""), (false, false, false));
        assert_eq!(
            parse_sim_query("?foo=1&sim=c3-calibration-surface"),
            Some(DdsC3Preset::CalibrationSurface)
        );
        assert_eq!(parse_sim_query("?foo=1"), None);
        assert_eq!(
            boot_js(DEFAULT_LOADER_FILENAME).unwrap(),
            "import init from \"./dds_c3_web.js\";\nvoid init();\n"
        );
        assert_eq!(
            boot_js("dds_c3_web.mjs").unwrap(),
            "import init from \"./dds_c3_web.mjs\";\nvoid init();\n"
        );
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bad/name.js").is_err());
    }

    #[test]
    fn step_deterministic_preserves_camera_override_and_matches_step_to() {
        let mut stepped = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        let mut jumped = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        stepped.apply_params("yaw=0.1&pitch=0.05&zoom=1.1");
        jumped.apply_params("yaw=0.1&pitch=0.05&zoom=1.1");
        let expected_yaw = stepped.camera.yaw;

        for _ in 0..120 {
            stepped.step_deterministic(1.0 / 60.0);
        }
        jumped.step_to(2.0);

        assert!((stepped.camera.yaw - expected_yaw).abs() < 1e-6);
        assert!((stepped.camera.yaw - jumped.camera.yaw).abs() < 1e-6);
        assert!((stepped.camera.pitch - jumped.camera.pitch).abs() < 1e-6);
        assert!((stepped.camera.distance - jumped.camera.distance).abs() < 1e-6);

        let (_, b_step) = stepped.prepare_scene();
        let (_, b_jump) = jumped.prepare_scene();
        for (lhs, rhs) in [
            (&b_step.solid_tris, &b_jump.solid_tris),
            (&b_step.glass_tris, &b_jump.glass_tris),
            (&b_step.lines, &b_jump.lines),
            (&b_step.points, &b_jump.points),
        ] {
            assert_eq!(lhs.len(), rhs.len());
            for (&a, &b) in lhs.iter().zip(rhs.iter()) {
                assert!((a - b).abs() < 1e-4, "vertex mismatch: {a} vs {b}");
            }
        }

        // Non-override auto-orbit path: step(dt) * N matches stepTo(N * dt) in yaw & vertex geometry.
        let mut free_step = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        let mut free_jump = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        for _ in 0..120 {
            free_step.step_deterministic(1.0 / 60.0);
        }
        free_jump.step_to(2.0);
        assert!(
            (free_step.camera.yaw - free_jump.camera.yaw).abs() < 1e-5,
            "non-override yaw drift: {} vs {}",
            free_step.camera.yaw,
            free_jump.camera.yaw
        );
        let (_, free_step_batch) = free_step.prepare_scene();
        let (_, free_jump_batch) = free_jump.prepare_scene();
        for (lhs, rhs) in [
            (&free_step_batch.solid_tris, &free_jump_batch.solid_tris),
            (&free_step_batch.glass_tris, &free_jump_batch.glass_tris),
            (&free_step_batch.lines, &free_jump_batch.lines),
            (&free_step_batch.points, &free_jump_batch.points),
        ] {
            assert_eq!(lhs.len(), rhs.len());
            for (&a, &b) in lhs.iter().zip(rhs.iter()) {
                assert!(
                    (a - b).abs() < 1e-4,
                    "non-override vertex mismatch: {a} vs {b}"
                );
            }
        }
    }

    #[test]
    fn camera_zoom_and_pitch_overrides_are_order_independent_with_step_to() {
        let mut a = DdsC3Controller::new(DdsC3Preset::RestSurface, false);
        let mut b = DdsC3Controller::new(DdsC3Preset::RestSurface, false);

        a.step_to(5.0);
        a.apply_params("zoom=1.1&pitch=0.05");

        b.apply_params("zoom=1.1&pitch=0.05");
        b.step_to(5.0);

        assert_eq!(a.camera.yaw.to_bits(), b.camera.yaw.to_bits());
        assert_eq!(a.camera.pitch.to_bits(), b.camera.pitch.to_bits());
        assert_eq!(a.camera.distance.to_bits(), b.camera.distance.to_bits());

        let (_, ba) = a.prepare_scene();
        let (_, bb) = b.prepare_scene();
        assert_eq!(ba.solid_tris, bb.solid_tris);
        assert_eq!(ba.glass_tris, bb.glass_tris);
        assert_eq!(ba.lines, bb.lines);
        assert_eq!(ba.points, bb.points);

        // Ambient orbit remains active after wheel zoom or zoom/pitch setParams (no yaw lock).
        let yaw_before = a.camera.yaw;
        a.zoom_camera(1.10);
        a.step_deterministic(1.0);
        assert!((a.camera.yaw - yaw_before).abs() > 0.05);
    }

    #[test]
    fn reset_restores_default_seed_and_league_labels_match_specs() {
        let mut ctrl = DdsC3Controller::new(DdsC3Preset::RatingPlaneFit, false);
        let default_metric = ctrl.metric_readout();
        let default_invariant = ctrl.invariant_readout();
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);

        ctrl.apply_params("seed=1209&t=3.0&speed=2.0");
        assert_eq!(ctrl.db.seed, 1209);
        assert!(ctrl.metric_readout().contains("seed=1209"));

        ctrl.reset();
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
        assert_eq!(ctrl.metric_readout(), default_metric);
        assert_eq!(ctrl.invariant_readout(), default_invariant);
        assert!((ctrl.speed - 1.0).abs() < 1e-6);

        // Verify ALL 11 league IDs & codes match LEAGUE_SPECS (catching POL=9 / SCO=10).
        let mut rest = DdsC3Controller::new(DdsC3Preset::RestSurface, false);
        let mut trails = DdsC3Controller::new(DdsC3Preset::FormTrails, false);
        for spec in &LEAGUE_SPECS {
            let expected = format!("{} · {}", spec.code, spec.country);
            for param in [
                format!("league={}", spec.id),
                format!("league={}", spec.code),
            ] {
                rest.apply_params(&param);
                assert_eq!(rest.scenario_label(), expected, "rest {param}");
                trails.apply_params(&param);
                assert_eq!(trails.scenario_label(), expected, "trails {param}");
            }
        }
        assert_eq!(DdsC3Controller::league_label(0), "ENG · England");
    }

    #[test]
    fn set_zoom_clamps_to_camera3d_bounds_without_wheel_snap() {
        let mut ctrl = DdsC3Controller::new(DdsC3Preset::ResidualWall, false);
        ctrl.apply_params("zoom=4");
        assert!((ctrl.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);
        ctrl.zoom_camera(1.0 / 1.10);
        assert!((ctrl.camera.distance - (CAMERA_MAX_DISTANCE / 1.10)).abs() < 1e-4);

        let mut close = DdsC3Controller::new(DdsC3Preset::RestSurface, false);
        close.apply_params("zoom=0.25");
        assert!(close.camera.distance >= CAMERA_MIN_DISTANCE);
        assert!(close.camera.distance <= CAMERA_MAX_DISTANCE);

        // Verify parse_f32_simple does not corrupt integer part after >45 fractional digits.
        let long_frac = "2.0000000000000000000000000000000000000000000000009";
        let parsed = parse_f32_simple(long_frac).unwrap();
        assert!((parsed - 2.0).abs() < 1e-6);
    }

    #[test]
    fn duplicate_stacks_scenario_cycling_mutates_geometry_and_readout() {
        let mut dup = DdsC3Controller::new(DdsC3Preset::DuplicateStacks, true);
        let mut seen_labels = Vec::new();
        let mut seen_readouts = Vec::new();
        let mut seen_tris = Vec::new();
        for _ in 0..4 {
            let label = dup.scenario_label();
            let readout = dup.invariant_readout();
            assert!(readout.starts_with("Fixture · dup="));
            let tris = dup.prepare_scene().1.solid_tris.clone();
            assert!(!seen_labels.contains(&label));
            assert!(!seen_readouts.contains(&readout));
            assert!(!seen_tris.contains(&tris));
            seen_labels.push(label);
            seen_readouts.push(readout);
            seen_tris.push(tris);
            dup.cycle_scenario();
        }
        assert_eq!(dup.scenario_label(), "Fixture · Base");
    }

    #[test]
    fn scene_controls_actually_mutate_emitted_geometry() {
        // bar_scale mutates DuplicateStacks & ModelCompareBars solid geometry.
        let mut dup = DdsC3Controller::new(DdsC3Preset::DuplicateStacks, false);
        dup.apply_params("bar_scale=0.2");
        let dup_lo = dup.prepare_scene().1.solid_tris.clone();
        dup.apply_params("bar_scale=1.0");
        assert_ne!(dup.prepare_scene().1.solid_tris, dup_lo);

        let mut mc = DdsC3Controller::new(DdsC3Preset::ModelCompareBars, false);
        mc.apply_params("bar_scale=0.2");
        let mc_lo = mc.prepare_scene().1.solid_tris.clone();
        mc.apply_params("bar_scale=1.0");
        let (_, mc_hi) = mc.prepare_scene();
        assert_ne!(mc_hi.solid_tris, mc_lo);
        // Only held-out seasons 6 & 7 emit luminous top beacons (2 decks * 2 seasons = 4 points).
        assert_eq!(mc_hi.points.len() / VERTEX_FLOATS, 4);
        assert!(mc.invariant_readout().starts_with("Held-out ECE="));

        // explode mutates NullVoids, RandomSplitConveyor, and RatingPlaneFit geometry.
        let mut nv = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        nv.apply_params("explode=0.1");
        let nv_lo = nv.prepare_scene().1.points.clone();
        nv.apply_params("explode=1.0");
        assert_ne!(nv.prepare_scene().1.points, nv_lo);

        let mut rsc = DdsC3Controller::new(DdsC3Preset::RandomSplitConveyor, false);
        rsc.apply_params("explode=0.1");
        let rsc_lo = rsc.prepare_scene().1.solid_tris.clone();
        rsc.apply_params("explode=1.0");
        assert_ne!(rsc.prepare_scene().1.solid_tris, rsc_lo);

        let mut ols = DdsC3Controller::new(DdsC3Preset::RatingPlaneFit, false);
        ols.apply_params("explode=0.1");
        let ols_lo = ols.prepare_scene().1.lines.clone();
        ols.apply_params("explode=1.0");
        assert_ne!(ols.prepare_scene().1.lines, ols_lo);

        // height mutates RestSurface, ResidualWall, and CalibrationSurface geometry.
        let mut rs = DdsC3Controller::new(DdsC3Preset::RestSurface, false);
        assert!(rs.invariant_readout().starts_with("Synth rest · "));
        rs.apply_params("height=0.2");
        let rest_lo = rs.prepare_scene().1.solid_tris.clone();
        rs.apply_params("height=1.2");
        assert_ne!(rs.prepare_scene().1.solid_tris, rest_lo);

        let mut rw = DdsC3Controller::new(DdsC3Preset::ResidualWall, false);
        rw.apply_params("height=0.2");
        let rw_lo = rw.prepare_scene().1.solid_tris.clone();
        rw.apply_params("height=1.2");
        assert_ne!(rw.prepare_scene().1.solid_tris, rw_lo);

        // plane_sweep mutates FormTrails and TimeCutoffPlane geometry.
        let mut ft = DdsC3Controller::new(DdsC3Preset::FormTrails, false);
        ft.apply_params("plane_sweep=0.2");
        let ft_lo = ft.prepare_scene().1.lines.len();
        ft.apply_params("plane_sweep=1.0");
        assert!(ft.prepare_scene().1.lines.len() > ft_lo);

        let mut tc = DdsC3Controller::new(DdsC3Preset::TimeCutoffPlane, false);
        tc.apply_params("plane_sweep=0.1");
        let tc_lo = tc.prepare_scene().1.glass_tris.clone();
        tc.apply_params("plane_sweep=1.0");
        assert_ne!(tc.prepare_scene().1.glass_tris, tc_lo);
    }

    #[test]
    fn form_trails_partial_zone_aligns_with_short_league_rounds() {
        // 20-round synthetic league (fewer than 38 rounds): partial_cutoff=4 must sit at 4/19 of x_span.
        let short_data = analytics::FormTrailsData {
            trails: vec![vec![
                3, 6, 7, 10, 12, 11, 9, 8, 10, 13, 12, 10, 9, 8, 7, 6, 9, 10, 11, 12,
            ]],
            partial_cutoff: 4,
        };
        let mut batch = SceneBatch::new();
        let params = SceneParams {
            reduced_motion: true,
            ..SceneParams::default()
        };
        scenes_a::build_form_trails(&short_data, &params, &mut batch);
        let expected_part_x = -4.2_f32 + (4.0_f32 / 19.0_f32) * 8.4_f32;
        // After the 6 glass floor vertices from push_studio_grid, the next 36 vertices form the partial-window box.
        let max_glass_x = batch
            .glass_tris
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .skip(6)
            .take(36)
            .map(|v| v[0])
            .fold(f32::NEG_INFINITY, f32::max);
        assert!(
            (max_glass_x - expected_part_x).abs() < 1e-4,
            "partial zone right edge {max_glass_x} != expected {expected_part_x}"
        );

        // Short trails (len 0 and len 1) must never panic when rendered.
        let edge_trails = analytics::FormTrailsData {
            trails: vec![vec![], vec![6], vec![3, 6, 9]],
            partial_cutoff: 4,
        };
        let mut edge_batch = SceneBatch::new();
        scenes_a::build_form_trails(&edge_trails, &params, &mut edge_batch);
        assert!(edge_batch.total_vertices() > 50);
        for buf in [
            &edge_batch.solid_tris,
            &edge_batch.glass_tris,
            &edge_batch.lines,
            &edge_batch.points,
        ] {
            for &v in buf {
                assert!(v.is_finite());
            }
        }
    }

    #[test]
    fn preset_order_independence_reset_preserves_preset_and_browser_helpers() {
        // Order-independent preset= in apply_params.
        let mut a = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        let mut b = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        a.apply_params("league=GER&preset=c3-form-trails");
        b.apply_params("preset=c3-form-trails&league=GER");
        assert_eq!(a.preset(), DdsC3Preset::FormTrails);
        assert_eq!(a.scenario_label(), "GER · Germany");
        assert_eq!(a.scenario_label(), b.scenario_label());
        assert_eq!(a.aria_label(), DdsC3Preset::FormTrails.aria_label());

        // Malformed scenario/league ignored.
        a.apply_params("scenario=bad&league=INVALID&league=");
        assert_eq!(a.scenario_label(), "GER · Germany");

        // Switching preset resets scenario-modified db.seed back to DEFAULT_SEED so scenario_idx
        // and seed stay aligned, while explicit seed= in the same call still applies in pass 2.
        let mut seed_sw = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        seed_sw.apply_params("scenario=2");
        assert_eq!(seed_sw.db.seed, 1210);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1210");
        seed_sw.apply_params("preset=c3-rating-plane-fit");
        assert_eq!(seed_sw.db.seed, DEFAULT_SEED);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1208");
        seed_sw.cycle_scenario();
        assert_eq!(seed_sw.db.seed, 1209);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1209");
        seed_sw.apply_params("preset=c3-rating-plane-fit&seed=1210");
        assert_eq!(seed_sw.db.seed, 1210);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1210");

        // reset() intentionally preserves the active preset selected via setParams("preset=...").
        a.step_to(3.0);
        a.reset();
        assert_eq!(a.preset(), DdsC3Preset::FormTrails);
        assert_eq!(a.steps(), 0);
        assert_eq!(a.scenario_label(), "ENG · England");

        // prefers-reduced-motion auto-resume only when paused by reduced-motion.
        let mut rm = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        assert!(rm.is_playing());
        rm.set_reduced_motion(true);
        assert!(!rm.is_playing());
        rm.set_reduced_motion(false);
        assert!(rm.is_playing(), "must auto-resume after reduced-motion off");
        rm.pause();
        rm.set_reduced_motion(true);
        rm.set_reduced_motion(false);
        assert!(
            !rm.is_playing(),
            "user-paused canvas must stay paused after reduced-motion cycle"
        );

        // step_to canonical 60 Hz steps vs speed-scaled step_deterministic.
        let mut s = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        s.apply_params("speed=2.0");
        s.step_deterministic(0.5);
        assert_eq!(s.steps(), 1);
        assert!(s.metric_readout().starts_with("t=1.00s"));
        s.step_to(1.0);
        assert_eq!(s.steps(), 60);

        // parse_f32_simple: >45 fractional zeros, scientific notation, malformed exponents.
        let long_frac = "1.0000000000000000000000000000000000000000000000009";
        assert!((parse_f32_simple(long_frac).unwrap() - 1.0).abs() < 1e-6);
        assert!((parse_f32_simple("1e-7").unwrap() - 1e-7).abs() < 1e-12);
        assert!((parse_f32_simple("-2.5E+2").unwrap() + 250.0).abs() < 1e-4);
        assert_eq!(parse_f32_simple("1e"), None);
        assert_eq!(parse_f32_simple("1e+"), None);
        assert_eq!(parse_f32_simple("1e1a"), None);
        assert_eq!(parse_f32_simple("."), None);
        assert_eq!(parse_f32_simple("1e999"), None);
        // Extreme exponents must return in O(1) without spinning (DoS guard).
        assert_eq!(parse_f32_simple("1e2147483647"), None);
        assert_eq!(parse_f32_simple("0e2147483647"), Some(0.0));
        assert_eq!(parse_f32_simple("1e-2147483647"), Some(0.0));

        // wheel_zoom_factor & latest_entry_intersecting.
        assert_eq!(wheel_zoom_factor(120.0, false), None);
        assert_eq!(wheel_zoom_factor(0.0, true), None);
        assert_eq!(wheel_zoom_factor(f64::NAN, true), None);
        assert_eq!(wheel_zoom_factor(f64::INFINITY, true), None);
        assert!((wheel_zoom_factor(120.0, true).unwrap() - 1.10).abs() < 1e-6);
        assert!((wheel_zoom_factor(-120.0, true).unwrap() - (1.0 / 1.10)).abs() < 1e-6);

        assert_eq!(latest_entry_intersecting(&[]), None);
        assert_eq!(latest_entry_intersecting(&[true, false]), Some(false));
        assert_eq!(latest_entry_intersecting(&[false, true]), Some(true));
    }

    #[test]
    fn scientific_exponent_edges_and_seed_cycle_skip() {
        // Mantissa-aware exponent scaling up to +-85 handles representable f32 extremes & avoids -0.0.
        let big = parse_f32_simple("0.001e41").unwrap();
        assert!(big.is_finite() && big > 9e37);
        let mid = parse_f32_simple("0.00001e41").unwrap();
        assert!(mid.is_finite() && (mid - 1e36).abs() / 1e36 < 1e-4);
        let sub = parse_f32_simple("1000e-46").unwrap();
        assert!(sub > 0.0 && sub < 1e-42);
        let neg_under = parse_f32_simple("-1e-50").unwrap();
        assert_eq!(neg_under, 0.0);
        assert!(!neg_under.is_sign_negative());
        assert_eq!(parse_f32_simple("1e2147483647"), None);
        assert_eq!(parse_f32_simple("0e2147483647"), Some(0.0));
        assert_eq!(parse_f32_simple("1e-2147483647"), Some(0.0));

        // Explicit seed=1209 at scenario 0 causes next cycle_scenario() to skip 1209 -> 1210.
        let mut sc = DdsC3Controller::new(DdsC3Preset::NullVoids, false);
        sc.apply_params("seed=1209");
        assert_eq!(sc.db.seed, 1209);
        sc.cycle_scenario();
        assert_eq!(sc.db.seed, 1210);
        assert_eq!(sc.scenario_label(), "EUR · Seed 1210");
    }
}
