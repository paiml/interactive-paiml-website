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

use dds_sim_core::{SoccerDb, DEFAULT_SEED};

pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use scenes_a::SceneParams;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c3_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 3 WebGL2 simulation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC3Preset {
    NullVoids,
    DuplicateStacks,
    FormTrails,
    RestSurface,
    LeakageBeams,
    RandomSplitConveyor,
    TimeCutoffPlane,
    RatingPlaneFit,
    ResidualWall,
    CalibrationSurface,
    ModelCompareBars,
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

impl DdsC3Preset {
    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.3.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::NullVoids => "c3-null-voids",
            Self::DuplicateStacks => "c3-duplicate-stacks",
            Self::FormTrails => "c3-form-trails",
            Self::RestSurface => "c3-rest-surface",
            Self::LeakageBeams => "c3-leakage-beams",
            Self::RandomSplitConveyor => "c3-random-split-conveyor",
            Self::TimeCutoffPlane => "c3-time-cutoff-plane",
            Self::RatingPlaneFit => "c3-rating-plane-fit",
            Self::ResidualWall => "c3-residual-wall",
            Self::CalibrationSurface => "c3-calibration-surface",
            Self::ModelCompareBars => "c3-model-compare-bars",
        }
    }

    /// Parse `data-sim-preset` (`kebab-case` or `snake_case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "c3-null-voids" | "c3_null_voids" => Some(Self::NullVoids),
            "c3-duplicate-stacks" | "c3_duplicate_stacks" => Some(Self::DuplicateStacks),
            "c3-form-trails" | "c3_form_trails" => Some(Self::FormTrails),
            "c3-rest-surface" | "c3_rest_surface" => Some(Self::RestSurface),
            "c3-leakage-beams" | "c3_leakage_beams" => Some(Self::LeakageBeams),
            "c3-random-split-conveyor" | "c3_random_split_conveyor" => {
                Some(Self::RandomSplitConveyor)
            }
            "c3-time-cutoff-plane" | "c3_time_cutoff_plane" => Some(Self::TimeCutoffPlane),
            "c3-rating-plane-fit" | "c3_rating_plane_fit" => Some(Self::RatingPlaneFit),
            "c3-residual-wall" | "c3_residual_wall" => Some(Self::ResidualWall),
            "c3-calibration-surface" | "c3_calibration_surface" => Some(Self::CalibrationSurface),
            "c3-model-compare-bars" | "c3_model_compare_bars" => Some(Self::ModelCompareBars),
            _ => None,
        }
    }

    /// Accessible default `aria-label`.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::NullVoids => {
                "3D player attribute rating grid with missing null values dropping out as glowing voids"
            }
            Self::DuplicateStacks => {
                "3D match date timeline where duplicate match keys stack vertically and gaps leave empty track"
            }
            Self::FormTrails => {
                "3D rolling five-game team form trails highlighting early partial-window start bias"
            }
            Self::RestSurface => {
                "3D home-win rate surface by rest-day advantage across 11 European soccer leagues"
            }
            Self::LeakageBeams => {
                "3D temporal cutoff wall showing future-to-past data leakage beams severed in clean mode"
            }
            Self::RandomSplitConveyor => {
                "3D random 80/20 split conveyor showing interleaved future test matches along the timeline"
            }
            Self::TimeCutoffPlane => {
                "3D chronological train and test cloud cleanly separated by a time cutoff plane"
            }
            Self::RatingPlaneFit => {
                "3D OLS linear regression plane fitting overall rating with vertical residual error sticks"
            }
            Self::ResidualWall => {
                "3D OLS residual histogram wall extruded across 11 leagues showing tail asymmetry"
            }
            Self::CalibrationSurface => {
                "3D predicted probability versus observed frequency calibration columns along the diagonal"
            }
            Self::ModelCompareBars => {
                "3D per-season accuracy and log-loss bar pairs comparing baseline against logistic regression"
            }
        }
    }

    /// Curated studio framing camera per preset.
    #[must_use]
    pub fn default_camera(self) -> Camera3D {
        match self {
            Self::NullVoids => Camera3D::new(0.44, 0.60, 10.4, Vec3::new(0.0, 0.35, 0.0)),
            Self::DuplicateStacks => Camera3D::new(0.32, 0.34, 9.6, Vec3::new(0.0, 0.85, 0.0)),
            Self::FormTrails => Camera3D::new(0.46, 0.34, 9.6, Vec3::new(0.0, 1.15, 0.0)),
            Self::RestSurface => Camera3D::new(0.64, 0.44, 9.2, Vec3::new(0.0, 1.05, 0.0)),
            Self::LeakageBeams => Camera3D::new(0.34, 0.28, 9.4, Vec3::new(0.0, 1.35, 0.0)),
            Self::RandomSplitConveyor => Camera3D::new(0.36, 0.44, 9.4, Vec3::new(0.0, 0.65, 0.30)),
            Self::TimeCutoffPlane => Camera3D::new(0.36, 0.30, 9.6, Vec3::new(0.0, 1.25, 0.0)),
            Self::RatingPlaneFit => Camera3D::new(0.54, 0.38, 10.6, Vec3::new(0.0, 1.35, 0.0)),
            Self::ResidualWall => Camera3D::new(0.54, 0.42, 11.4, Vec3::new(0.0, 1.15, 0.0)),
            Self::CalibrationSurface => Camera3D::new(-0.48, 0.44, 10.4, Vec3::new(0.0, 1.05, 0.0)),
            Self::ModelCompareBars => Camera3D::new(0.34, 0.36, 9.6, Vec3::new(0.0, 1.25, 0.0)),
        }
    }

    /// Slow ambient orbit speed (radians/sec) during free playback.
    #[must_use]
    pub const fn auto_orbit_rate(self) -> f32 {
        match self {
            Self::RestSurface | Self::RatingPlaneFit | Self::CalibrationSurface => 0.16,
            Self::NullVoids | Self::ResidualWall | Self::TimeCutoffPlane => 0.14,
            Self::LeakageBeams | Self::FormTrails | Self::RandomSplitConveyor => 0.10,
            Self::DuplicateStacks | Self::ModelCompareBars => 0.08,
        }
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

impl CachedData {
    fn build(preset: DdsC3Preset, db: &SoccerDb, league_id: u16) -> Self {
        match preset {
            DdsC3Preset::NullVoids => Self::NullGrid(analytics::compute_null_grid(db)),
            DdsC3Preset::DuplicateStacks => {
                Self::Duplicates(analytics::compute_duplicate_timeline(db))
            }
            DdsC3Preset::FormTrails => {
                Self::FormTrails(analytics::compute_form_trails(db, league_id))
            }
            DdsC3Preset::RestSurface => {
                Self::RestSurface(Box::new(analytics::compute_rest_surface(db)))
            }
            DdsC3Preset::LeakageBeams
            | DdsC3Preset::RandomSplitConveyor
            | DdsC3Preset::TimeCutoffPlane => {
                Self::Split(analytics::compute_split_summary(db, db.seed))
            }
            DdsC3Preset::RatingPlaneFit | DdsC3Preset::ResidualWall => {
                Self::Ols(Box::new(analytics::compute_rating_ols(db)))
            }
            DdsC3Preset::CalibrationSurface | DdsC3Preset::ModelCompareBars => {
                Self::Eval(Box::new(analytics::compute_model_eval(db)))
            }
        }
    }
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;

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

fn parse_unsigned_f32(rest: &[u8]) -> Option<f32> {
    let mut val = 0.0_f32;
    let mut frac = 0.0_f32;
    let mut seen = false;
    for &b in rest {
        if b == b'.' && frac == 0.0 {
            frac = 0.1;
            continue;
        }
        if !b.is_ascii_digit() {
            return None;
        }
        seen = true;
        let d = f32::from(b - b'0');
        val = if frac == 0.0 {
            val * 10.0 + d
        } else {
            val + d * frac
        };
        if frac != 0.0 {
            frac *= 0.1;
        }
    }
    seen.then_some(val)
}

fn parse_f32_simple(s: &str) -> Option<f32> {
    let (neg, rest) = match s.as_bytes().split_first()? {
        (b'-', r) => (true, r),
        (b'+', r) => (false, r),
        _ => (false, s.as_bytes()),
    };
    let val = parse_unsigned_f32(rest)?;
    Some(if neg { -val } else { val })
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
        let cached = CachedData::build(preset, &db, 1);
        Self {
            preset,
            db,
            cached,
            camera: preset.default_camera(),
            params: SceneParams::default(),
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
    }

    pub fn pause(&mut self) {
        self.flags &= !FLAG_PLAYING;
    }

    pub fn toggle_play(&mut self) {
        self.flags ^= FLAG_PLAYING;
        self.flags |= FLAG_DIRTY;
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        if reduced {
            self.flags |= FLAG_REDUCED;
            self.flags &= !FLAG_PLAYING;
        } else {
            self.flags &= !FLAG_REDUCED;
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

    pub fn reset(&mut self) {
        self.camera = self.preset.default_camera();
        self.params = SceneParams::default();
        self.steps = 0;
        self.scenario_idx = 0;
        self.flags |= FLAG_DIRTY;
    }

    /// Cycle interactive learner scenario.
    pub fn cycle_scenario(&mut self) {
        self.scenario_idx = (self.scenario_idx + 1) % 4;
        let leagues = [1u16, 2, 5, 3];
        self.params.league_id = leagues[usize::from(self.scenario_idx)];
        self.params.clean_mode = !self.scenario_idx.is_multiple_of(2);
        if self.preset == DdsC3Preset::FormTrails {
            self.cached = CachedData::build(self.preset, &self.db, self.params.league_id);
        }
        self.flags |= FLAG_DIRTY;
    }

    pub fn orbit_camera(&mut self, d_yaw: f32, d_pitch: f32) {
        self.camera.orbit(d_yaw, d_pitch);
        self.flags |= FLAG_DIRTY;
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
    pub fn step_to(&mut self, t_sec: f32) {
        if !t_sec.is_finite() || t_sec < 0.0 {
            return;
        }
        self.camera = self.preset.default_camera();
        self.params.time_sec = t_sec;
        self.camera
            .orbit(t_sec * self.preset.auto_orbit_rate(), 0.0);
        self.steps = (t_sec * 60.0).round() as u64;
        self.flags |= FLAG_DIRTY;
    }

    fn step_inner(&mut self, dt_sec: f32) {
        self.params.time_sec += dt_sec;
        self.steps = self.steps.saturating_add(1);
        if (self.flags & FLAG_DRAGGING) == 0 {
            self.camera
                .orbit(dt_sec * self.preset.auto_orbit_rate(), 0.0);
        }
        self.flags |= FLAG_DIRTY;
    }

    fn apply_numeric_override(&mut self, key: &str, val: &str) {
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        match key {
            "speed" => self.speed = num.clamp(0.05, 8.0),
            "t" | "time" => self.step_to(num.max(0.0)),
            "bar_scale" | "pairs" | "stack" => self.params.bar_scale = Some(num.clamp(0.0, 2.0)),
            "plane_sweep" | "trail" | "plane" => {
                self.params.plane_sweep = Some(num.clamp(0.0, 1.0));
            }
            "explode" | "holes" | "sticks" | "divert_test" => {
                self.params.explode = Some(num.clamp(0.0, 1.0));
            }
            "merge" | "leak" => self.params.merge = Some(num.clamp(0.0, 1.0)),
            "height" | "surface" | "wall" => self.params.height = Some(num.clamp(0.0, 2.0)),
            "orbit_deg" => self.camera.yaw = self.preset.default_camera().yaw + num.to_radians(),
            "yaw" => self.camera.orbit(num, 0.0),
            "pitch" => self.camera.orbit(0.0, num),
            "zoom" if num > 0.0 => self.camera.zoom(num.clamp(0.25, 4.0)),
            _ => {}
        }
    }

    fn apply_discrete_override(&mut self, key: &str, val: &str) {
        match key {
            "preset" => {
                if let Some(p) = DdsC3Preset::from_attr(val) {
                    self.preset = p;
                    self.camera = p.default_camera();
                    self.cached = CachedData::build(p, &self.db, self.params.league_id);
                }
            }
            "scenario" => {
                let target = parse_u32_simple(val).unwrap_or(0) % 4;
                self.scenario_idx = 0;
                for _ in 0..target {
                    self.cycle_scenario();
                }
            }
            "league" => {
                self.params.league_id = self.db.resolve_league_id(val);
                if self.preset == DdsC3Preset::FormTrails {
                    self.cached = CachedData::build(self.preset, &self.db, self.params.league_id);
                }
            }
            "mode" | "beams" => self.params.clean_mode = val.eq_ignore_ascii_case("clean"),
            "step" => {
                let n = parse_u32_simple(val).unwrap_or(0).min(600);
                for _ in 0..n {
                    self.step_deterministic(1.0 / 60.0);
                }
            }
            "seed" => {
                if let Some(s) = parse_u32_simple(val) {
                    self.db = SoccerDb::generate(u64::from(s));
                    self.cached = CachedData::build(self.preset, &self.db, self.params.league_id);
                }
            }
            _ => {}
        }
    }

    /// Apply `SIM-BRIDGE-001` `key=val&key2=val2` parameter specification string.
    pub fn apply_params(&mut self, spec: &str) {
        for pair in spec.split(['&', ';', ',', '\n', ' ']) {
            let Some((k, v)) = pair.trim().split_once('=') else {
                continue;
            };
            let (key, val) = (k.trim(), v.trim());
            self.apply_discrete_override(key, val);
            self.apply_numeric_override(key, val);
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

    #[must_use]
    pub fn scenario_label(&self) -> &'static str {
        match self.params.league_id {
            1 => "ENG · Premier",
            2 => "ESP · Primera",
            3 => "ITA · Serie Uno",
            5 => "GER · Federal",
            _ => "EUR · 11 Leagues",
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(48);
        match &self.cached {
            CachedData::NullGrid(g) => {
                s.push_str("Null voids=");
                push_u32(&mut s, g.null_count);
                s.push_str(" · grid=");
                push_u32(&mut s, g.total_cells);
            }
            CachedData::Duplicates(d) => {
                s.push_str("Dup rows=");
                push_u32(&mut s, d.dup_rows);
                s.push_str(" · gaps=");
                push_u32(&mut s, d.gap_slots);
            }
            CachedData::FormTrails(f) => {
                push_u32(&mut s, f.trails.len() as u32);
                s.push_str(" teams · 5-game window");
            }
            CachedData::RestSurface(r) => {
                s.push_str("11 leagues · base=");
                push_fixed2(&mut s, r.baseline_rate * 100.0);
                s.push('%');
            }
            CachedData::Split(sp) => {
                s.push_str("Train=");
                push_u32(&mut s, sp.train_rows);
                s.push_str(" · Test=");
                push_u32(&mut s, sp.test_rows);
            }
            CachedData::Ols(o) => {
                s.push_str("OLS RMSE=");
                push_fixed2(&mut s, o.rmse);
                s.push_str(" · b1=");
                push_fixed2(&mut s, o.b1);
            }
            CachedData::Eval(e) => {
                s.push_str("ECE=");
                push_fixed2(&mut s, e.ece);
                s.push_str(" · logLoss=");
                push_fixed2(&mut s, e.log_loss[7]);
            }
        }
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

    /// Populate and return `(camera, scene_batch)` for WebGL2 rendering.
    pub fn prepare_scene(&mut self) -> (&Camera3D, &SceneBatch) {
        self.batch.clear();
        match &self.cached {
            CachedData::NullGrid(g) => {
                scenes_a::build_null_voids(g, &self.params, &mut self.batch);
            }
            CachedData::Duplicates(d) => {
                scenes_a::build_duplicate_stacks(d, &self.params, &mut self.batch);
            }
            CachedData::FormTrails(f) => {
                scenes_a::build_form_trails(f, &self.params, &mut self.batch);
            }
            CachedData::RestSurface(r) => {
                scenes_a::build_rest_surface(r, &self.params, &mut self.batch);
            }
            CachedData::Split(sp) => match self.preset {
                DdsC3Preset::LeakageBeams => {
                    scenes_a::build_leakage_beams(sp, &self.params, &mut self.batch);
                }
                DdsC3Preset::RandomSplitConveyor => {
                    scenes_a::build_random_split_conveyor(&self.params, &mut self.batch);
                }
                _ => {
                    scenes_b::build_time_cutoff_plane(sp, &self.params, &mut self.batch);
                }
            },
            CachedData::Ols(o) => {
                if self.preset == DdsC3Preset::RatingPlaneFit {
                    scenes_b::build_rating_plane_fit(o, &self.params, &mut self.batch);
                } else {
                    scenes_b::build_residual_wall(o, &self.params, &mut self.batch);
                }
            }
            CachedData::Eval(e) => {
                if self.preset == DdsC3Preset::CalibrationSurface {
                    scenes_b::build_calibration_surface(e, &self.params, &mut self.batch);
                } else {
                    scenes_b::build_model_compare_bars(e, &self.params, &mut self.batch);
                }
            }
        }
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
            assert_ne!(ctrl.invariant_readout(), "");
            assert!(ctrl.metric_readout().contains("seed=1208"));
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
        ctrl.set_reduced_motion(false);
        ctrl.set_reduced_motion(true);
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

        // Exercise both leaky (t=2.5) and clean (t=5.5 + mode=clean) phases on LeakageBeams.
        ctrl.step_to(5.5);
        let _ = ctrl.prepare_scene();
        ctrl.apply_params("mode=clean");
        let _ = ctrl.prepare_scene();

        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(100.0));
        assert!(ctrl.should_update_readout(300.0));
        assert!(!ctrl.should_update_readout(f64::NAN));
        assert_ne!(ctrl.steps_text(), "");

        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "ESP · Primera");
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "GER · Federal");
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "ITA · Serie Uno");
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "ENG · Premier");

        ctrl.apply_params("league=ESP");
        ctrl.apply_params(
            "preset=bad&seed=bad&preset=c3-form-trails&scenario=1&league=FRA&mode=leaky&speed=2.0\
             &t=2.0&bar_scale=0.8&plane_sweep=0.6&explode=0.7&merge=0.5&height=1.1\
             &orbit_deg=30&yaw=+0.1&pitch=-0.05&zoom=1.1&step=3&seed=1209&bad=xyz&noop",
        );
        assert_eq!(ctrl.preset(), DdsC3Preset::FormTrails);
        assert_eq!(ctrl.scenario_label(), "EUR · 11 Leagues");
        let (_c, b) = ctrl.prepare_scene();
        assert!(b.total_vertices() > 100);
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
        assert_eq!(ctrl.steps_text(), "0");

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
        assert!(boot_js(DEFAULT_LOADER_FILENAME).is_ok());
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bad/name.js").is_err());
    }
}
