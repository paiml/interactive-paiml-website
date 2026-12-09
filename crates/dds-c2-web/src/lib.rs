//! `dds-c2-web` — 11 bespoke WebGL2 WASM simulations for Databricks Data Science Course 2
//! (`dds-c2-statistics-from-zero`).
//!
//! Powered by `dds-sim-core` (deterministic 100% synthetic CC0 European-Soccer 7-table DB),
//! Sovereign Obsidian + Amber-Gold tokens, and the `SIM-BRIDGE-001` `window.__paimlSim`
//! deterministic frame-stepping protocol (`embed=1&chrome=0` + `&alpha=1`).

pub mod geom3d;
pub mod math3d;
pub mod scenes_a;
pub mod scenes_b;
pub mod shaders;
pub mod stats;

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
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c2_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 2 WebGL2 simulation presets.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC2Preset {
    PercentileStaircase = 0,
    SkewTailsHist = 1,
    LeagueBoxArray = 2,
    HomeAdvantagePairs = 3,
    RunningRateRibbon = 4,
    PoissonFitBars = 5,
    SeasonMonteCarloCloud = 6,
    ConfounderPlanes = 7,
    ZscoreShelf = 8,
    LeagueZTerrain = 9,
    BootstrapCloud = 10,
}

/// Ordered slice of all 11 Course 2 presets.
pub const ALL_PRESETS: [DdsC2Preset; 11] = [
    DdsC2Preset::PercentileStaircase,
    DdsC2Preset::SkewTailsHist,
    DdsC2Preset::LeagueBoxArray,
    DdsC2Preset::HomeAdvantagePairs,
    DdsC2Preset::RunningRateRibbon,
    DdsC2Preset::PoissonFitBars,
    DdsC2Preset::SeasonMonteCarloCloud,
    DdsC2Preset::ConfounderPlanes,
    DdsC2Preset::ZscoreShelf,
    DdsC2Preset::LeagueZTerrain,
    DdsC2Preset::BootstrapCloud,
];

struct PresetMeta {
    slug: &'static str,
    aria_label: &'static str,
    cam: [f32; 6],
    orbit_rate: f32,
}

const PRESET_META: [PresetMeta; 11] = [
    PresetMeta {
        slug: "c2-percentile-staircase",
        aria_label: "3D empirical CDF staircase of match goals sliced by 25th, 50th, and 75th percentile planes",
        cam: [0.48, 0.34, 8.6, 0.0, 1.35, 0.0],
        orbit_rate: 0.14,
    },
    PresetMeta {
        slug: "c2-skew-tails-hist",
        aria_label: "3D extruded player rating histogram showing physical distance between mean and median",
        cam: [0.36, 0.30, 8.8, 0.0, 1.35, 0.20],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c2-league-box-array",
        aria_label: "3D side-by-side box-and-whisker array across 11 soccer leagues with floating outliers",
        cam: [0.28, 0.28, 9.6, 0.0, 1.35, 0.0],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c2-home-advantage-pairs",
        aria_label: "3D paired home-win and away-win pillars per league capped with Wilson 95 percent intervals",
        cam: [0.48, 0.44, 9.8, 0.0, 1.20, 0.0],
        orbit_rate: 0.14,
    },
    PresetMeta {
        slug: "c2-running-rate-ribbon",
        aria_label: "3D cumulative home-win rate path with narrowing Wilson 95 percent confidence ribbon",
        cam: [0.42, 0.36, 9.2, 0.0, 1.35, 0.0],
        orbit_rate: 0.08,
    },
    PresetMeta {
        slug: "c2-poisson-fit-bars",
        aria_label: "3D fitted Poisson PMF bars alongside observed European soccer goal frequencies",
        cam: [0.38, 0.36, 8.4, 0.0, 1.25, 0.0],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c2-season-monte-carlo-cloud",
        aria_label: "3D Monte Carlo cloud of 1000 seeded Poisson seasons on the outcome simplex with 2D covariance ellipses",
        cam: [0.56, 0.34, 7.2, 0.0, 1.45, 0.0],
        orbit_rate: 0.18,
    },
    PresetMeta {
        slug: "c2-confounder-planes",
        aria_label: "3D scatter cloud comparing pooled regression plane against within-league slope planes",
        cam: [-0.32, 0.34, 8.8, 0.0, 1.55, 0.0],
        orbit_rate: 0.18,
    },
    PresetMeta {
        slug: "c2-zscore-shelf",
        aria_label: "3D player z-score ranking shelf dynamically re-sorting as overall and potential weights shift",
        cam: [0.26, 0.30, 9.2, 0.0, 1.30, 0.15],
        orbit_rate: 0.08,
    },
    PresetMeta {
        slug: "c2-league-z-terrain",
        aria_label: "3D league by season goals heightfield terrain comparing within-league z-scores and raw goals per match",
        cam: [0.64, 0.44, 9.4, 0.0, 1.15, 0.0],
        orbit_rate: 0.14,
    },
    PresetMeta {
        slug: "c2-bootstrap-cloud",
        aria_label: "3D cloud of 2000 bootstrap resamples of match rates enclosed by a 95 percent interval box",
        cam: [0.54, 0.34, 7.6, 0.0, 1.50, 0.0],
        orbit_rate: 0.18,
    },
];

fn slug_matches_attr(slug: &str, attr: &str) -> bool {
    slug.len() == attr.len()
        && slug
            .bytes()
            .zip(attr.bytes())
            .all(|(s, a)| s == a || (s == b'-' && a == b'_'))
}

impl DdsC2Preset {
    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.2.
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

/// Cached statistical payloads computed once per `(preset, seed)` for 60fps real-time rendering.
enum CachedData {
    Ecdf(stats::EcdfGoals),
    Hist(stats::RatingHistogram),
    Boxes(Vec<stats::LeagueBoxStats>),
    HomeAway([stats::HomeAwayPair; 11]),
    Ribbon(Vec<stats::RunningRatePoint>),
    Poisson(stats::PoissonFit),
    MonteCarlo(stats::MonteCarloSeasons),
    Confounder(stats::ConfounderData),
    ZScores(Vec<stats::PlayerZRow>),
    LeagueZ(Box<stats::LeagueZMatrix>),
    Bootstrap(stats::BootstrapCloud),
}

fn build_ecdf(db: &SoccerDb) -> CachedData {
    CachedData::Ecdf(stats::compute_ecdf_goals(db))
}
fn build_hist(db: &SoccerDb) -> CachedData {
    CachedData::Hist(stats::compute_rating_histogram(db))
}
fn build_boxes(db: &SoccerDb) -> CachedData {
    CachedData::Boxes(stats::compute_league_boxes(db))
}
fn build_home_away(db: &SoccerDb) -> CachedData {
    CachedData::HomeAway(stats::compute_home_advantage_pairs(db))
}
fn build_ribbon(db: &SoccerDb) -> CachedData {
    CachedData::Ribbon(stats::compute_running_rate_ribbon(db))
}
fn build_poisson(db: &SoccerDb) -> CachedData {
    CachedData::Poisson(stats::compute_poisson_fit(db))
}
fn build_mc(db: &SoccerDb) -> CachedData {
    CachedData::MonteCarlo(stats::simulate_monte_carlo_seasons(db, db.seed, 1000))
}
fn build_conf(db: &SoccerDb) -> CachedData {
    CachedData::Confounder(stats::compute_confounder_data(db))
}
fn build_zscores(db: &SoccerDb) -> CachedData {
    CachedData::ZScores(stats::compute_top_player_zscores(db))
}
fn build_league_z(db: &SoccerDb) -> CachedData {
    CachedData::LeagueZ(Box::new(stats::compute_league_z_matrix(db)))
}
fn build_boot(db: &SoccerDb) -> CachedData {
    CachedData::Bootstrap(stats::compute_bootstrap_cloud(db, db.seed, 2000))
}

impl CachedData {
    fn build(preset: DdsC2Preset, db: &SoccerDb) -> Self {
        const BUILDERS: [fn(&SoccerDb) -> CachedData; 11] = [
            build_ecdf,
            build_hist,
            build_boxes,
            build_home_away,
            build_ribbon,
            build_poisson,
            build_mc,
            build_conf,
            build_zscores,
            build_league_z,
            build_boot,
        ];
        BUILDERS[preset as usize](db)
    }
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;
const FLAG_YAW_OVERRIDE: u8 = 1 << 5;
const FLAG_PAUSED_BY_REDUCED: u8 = 1 << 6;

/// Unified pure-Rust controller for all 11 Course 2 WebGL2 simulations.
pub struct DdsC2Controller {
    preset: DdsC2Preset,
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

impl DdsC2Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC2Preset, reduced_motion: bool) -> Self {
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        let db = SoccerDb::generate(DEFAULT_SEED);
        let cached = CachedData::build(preset, &db);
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
    pub const fn preset(&self) -> DdsC2Preset {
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
    /// User-initiated playback is an explicit override of `prefers-reduced-motion: reduce`:
    /// pressing Play resumes time advancement and camera auto-orbit in `step_inner` while keeping
    /// `is_reduced_motion()` true so reduced-motion geometry-freeze cues remain active.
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
            self.cached = CachedData::build(self.preset, &self.db);
        }
        self.flags &= !(FLAG_YAW_OVERRIDE | FLAG_PAUSED_BY_REDUCED);
        self.flags |= FLAG_DIRTY;
    }

    const fn is_seed_scenario_preset(&self) -> bool {
        matches!(
            self.preset,
            DdsC2Preset::PercentileStaircase
                | DdsC2Preset::SkewTailsHist
                | DdsC2Preset::RunningRateRibbon
                | DdsC2Preset::PoissonFitBars
                | DdsC2Preset::SeasonMonteCarloCloud
                | DdsC2Preset::BootstrapCloud
        )
    }

    fn apply_scenario(&mut self, idx: u8) {
        let s = idx % 4;
        self.scenario_idx = s;
        self.params.merge = None;
        let leagues = [1u16, 2, 5, 3];
        if self.preset == DdsC2Preset::LeagueZTerrain {
            // Scenarios 0..=2 compare leagues on the SAME z-score scale; scenario 3 switches ENG to raw GPM.
            let z_leagues = [1u16, 2, 5, 1];
            self.params.league_id = z_leagues[usize::from(s)];
            self.params.z_mode = s != 3;
        } else {
            self.params.league_id = leagues[usize::from(s)];
            self.params.z_mode = true;
        }
        let weights = [0.50_f32, 0.70, 0.30, 0.85];
        self.params.weight_override = if s == 0 {
            None
        } else {
            Some(weights[usize::from(s)])
        };
        if self.is_seed_scenario_preset() {
            let new_seed = DEFAULT_SEED + u64::from(s);
            if self.db.seed != new_seed {
                self.db = SoccerDb::generate(new_seed);
                self.cached = CachedData::build(self.preset, &self.db);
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

    fn set_season_count(&mut self, num: f32) {
        if self.preset == DdsC2Preset::SeasonMonteCarloCloud {
            self.params.bar_scale = Some((num / 1000.0).clamp(0.001, 1.0));
        }
    }

    fn set_points(&mut self, num: f32) {
        if self.preset == DdsC2Preset::BootstrapCloud {
            self.params.bar_scale = Some((num / 2000.0).clamp(0.01, 1.0));
        }
    }

    fn set_plane_sweep(&mut self, num: f32) {
        self.params.plane_sweep = Some(num.clamp(0.0, 1.0));
    }

    fn set_explode(&mut self, num: f32) {
        self.params.explode = Some(num.clamp(0.0, 1.0));
    }

    fn set_merge(&mut self, num: f32) {
        self.params.merge = Some(num.clamp(0.0, 1.0));
        self.params.weight_override = None;
    }

    fn set_height(&mut self, num: f32) {
        self.params.height = Some(num.clamp(0.0, 2.0));
    }

    fn set_weight(&mut self, num: f32) {
        self.params.weight_override = Some(num.clamp(0.0, 1.0));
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
        type NumHandler = fn(&mut DdsC2Controller, f32);
        const TABLE: &[(&str, NumHandler)] = &[
            ("speed", DdsC2Controller::set_speed),
            ("t", DdsC2Controller::set_time),
            ("time", DdsC2Controller::set_time),
            ("bar_scale", DdsC2Controller::set_bar_scale),
            ("step_rise", DdsC2Controller::set_bar_scale),
            ("season_count", DdsC2Controller::set_season_count),
            ("points", DdsC2Controller::set_points),
            ("plane_sweep", DdsC2Controller::set_plane_sweep),
            ("path_len", DdsC2Controller::set_plane_sweep),
            ("plane_pooled", DdsC2Controller::set_plane_sweep),
            ("explode", DdsC2Controller::set_explode),
            ("ellipse", DdsC2Controller::set_explode),
            ("box", DdsC2Controller::set_explode),
            ("outliers", DdsC2Controller::set_explode),
            ("cap", DdsC2Controller::set_explode),
            ("merge", DdsC2Controller::set_merge),
            ("obs_bars", DdsC2Controller::set_merge),
            ("plane_within", DdsC2Controller::set_merge),
            ("height", DdsC2Controller::set_height),
            ("ribbon_w", DdsC2Controller::set_height),
            ("weight", DdsC2Controller::set_weight),
            ("orbit_deg", DdsC2Controller::set_orbit_deg),
            ("yaw", DdsC2Controller::set_yaw),
            ("pitch", DdsC2Controller::set_pitch),
            ("zoom", DdsC2Controller::set_zoom),
        ];
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        if let Some(&(_, handler)) = TABLE.iter().find(|&&(k, _)| k == key) {
            handler(self, num);
        }
    }

    fn set_preset_str(&mut self, val: &str) {
        if let Some(p) = DdsC2Preset::from_attr(val) {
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
                ..SceneParams::default()
            };
            self.scenario_idx = 0;
            self.cached = CachedData::build(p, &self.db);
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
            self.cached = CachedData::build(self.preset, &self.db);
        }
    }

    fn set_league_str(&mut self, val: &str) {
        if let Some(id) = self.db.try_resolve_league_id(val) {
            self.params.league_id = id;
        }
    }

    fn set_mode_str(&mut self, val: &str) {
        self.params.z_mode = !val.eq_ignore_ascii_case("raw");
        self.params.merge = None;
    }

    fn set_step_str(&mut self, val: &str) {
        let n = parse_u32_simple(val).unwrap_or(0).min(600);
        for _ in 0..n {
            self.step_deterministic(1.0 / 60.0);
        }
    }

    fn apply_discrete_override(&mut self, key: &str, val: &str) {
        type StrHandler = fn(&mut DdsC2Controller, &str);
        const TABLE: &[(&str, StrHandler)] = &[
            ("scenario", DdsC2Controller::set_scenario_str),
            ("seed", DdsC2Controller::set_seed_str),
            ("league", DdsC2Controller::set_league_str),
            ("mode", DdsC2Controller::set_mode_str),
            ("step", DdsC2Controller::set_step_str),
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
    /// Processes `preset=` in pass 1 (resetting preset defaults and `db.seed`) and `scenario=` in
    /// pass 2 before remaining keys in pass 3, so `league=GER&preset=c2-league-z-terrain`,
    /// `league=FRA&scenario=1`, and their reversed forms yield identical state. Remaining keys in
    /// pass 3 apply left-to-right with standard last-write-wins semantics.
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
            if key == "scenario" {
                self.set_scenario_str(val);
            }
        }
        for (key, val) in spec
            .split(['&', ';', ',', '\n', ' '])
            .filter_map(Self::split_param_pair)
        {
            if key != "preset" && key != "scenario" {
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

    fn terrain_mode_label(league_id: u16, morph: f32) -> String {
        let spec = Self::league_spec(league_id);
        let prefix = if morph >= 1.0 {
            "Z · "
        } else if morph <= 0.0 {
            "Raw · "
        } else {
            "Mix · "
        };
        let mut s = String::with_capacity(prefix.len() + spec.code.len());
        s.push_str(prefix);
        s.push_str(spec.code);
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

    fn league_label(league_id: u16) -> String {
        let spec = Self::league_spec(league_id);
        let mut s = String::with_capacity(spec.code.len() + 5 + spec.country.len());
        s.push_str(spec.code);
        s.push_str(" · ");
        s.push_str(spec.country);
        s
    }

    fn zscore_weight_label(p: &SceneParams) -> String {
        if p.weight_override.is_none() && p.merge.is_none() {
            return String::from("Wt · Sweep");
        }
        let w = scenes_b::zscore_weight(p);
        let pct = (w * 100.0).round().clamp(0.0, 100.0) as u64;
        let rem = 100u64.saturating_sub(pct);
        let mut s = String::with_capacity(12);
        s.push_str("Wt ");
        if pct == 100 {
            s.push_str("100");
        } else {
            push_two_digits(&mut s, pct);
        }
        s.push('/');
        if rem == 100 {
            s.push_str("100");
        } else {
            push_two_digits(&mut s, rem);
        }
        s
    }

    #[must_use]
    pub fn scenario_label(&self) -> String {
        match self.preset {
            DdsC2Preset::ZscoreShelf => Self::zscore_weight_label(&self.params),
            DdsC2Preset::LeagueZTerrain => Self::terrain_mode_label(
                self.params.league_id,
                scenes_b::terrain_morph(&self.params),
            ),
            DdsC2Preset::LeagueBoxArray
            | DdsC2Preset::HomeAdvantagePairs
            | DdsC2Preset::ConfounderPlanes => Self::league_label(self.params.league_id),
            _ => String::from(Self::seed_label(self.db.seed)),
        }
    }

    fn format_cached_1(cached: &CachedData, league_idx: usize, s: &mut String) {
        match cached {
            CachedData::Ecdf(e) => {
                s.push_str("P50=");
                push_fixed2(s, e.p50);
                s.push_str(" · n=");
                push_u32(s, e.total_matches);
            }
            CachedData::Hist(h) => {
                s.push_str("mean=");
                push_fixed2(s, h.mean);
                s.push_str(" · med=");
                push_fixed2(s, h.median);
            }
            CachedData::Boxes(b) => {
                let row = &b[league_idx.min(b.len().saturating_sub(1))];
                s.push_str("Q1=");
                push_fixed2(s, row.q1);
                s.push_str(" Med=");
                push_fixed2(s, row.median);
                s.push_str(" Q3=");
                push_fixed2(s, row.q3);
                s.push_str(" · out=");
                push_u32(s, row.outlier_count);
            }
            CachedData::HomeAway(p) => {
                let row = p[league_idx.min(10)];
                s.push_str("Home=");
                push_fixed2(s, row.home_rate * 100.0);
                s.push_str("% vs Away=");
                push_fixed2(s, row.away_rate * 100.0);
                s.push('%');
            }
            _ => {}
        }
    }

    fn format_ribbon_readout(r: &[stats::RunningRatePoint], s: &mut String) {
        if let Some(&last) = r.last() {
            s.push_str("p=");
            push_fixed2(s, last.rate * 100.0);
            s.push_str("% ±");
            push_fixed2(s, last.ci_half_width * 100.0);
            s.push('%');
        }
    }

    fn format_cached_2(
        cached: &CachedData,
        league_idx: usize,
        params: &SceneParams,
        s: &mut String,
    ) {
        match cached {
            CachedData::Ribbon(r) => Self::format_ribbon_readout(r, s),
            CachedData::Poisson(po) => {
                s.push_str("Poisson lambda=");
                push_fixed2(s, po.lambda);
                s.push_str(" (0..6,7+)");
            }
            CachedData::MonteCarlo(mc) => {
                push_u32(s, scenes_b::monte_carlo_shown(mc, params) as u32);
                s.push_str(" seasons · HW=");
                push_fixed2(s, mc.mean_hw);
                s.push_str(" ±");
                push_fixed2(s, mc.sd_hw);
            }
            CachedData::Confounder(cf) => {
                let (w_sl, _) = cf.league_fits[league_idx.min(10)];
                s.push_str("Pooled=");
                push_fixed2(s, cf.pooled_slope);
                s.push_str(" · Within=");
                push_fixed2(s, w_sl);
            }
            _ => {}
        }
    }

    fn format_league_z_readout(m: &stats::LeagueZMatrix, li: usize, morph: f32, s: &mut String) {
        if morph >= 1.0 {
            s.push_str("11x8 z-grid · z=");
            push_fixed2(s, m.z_scores[li][0]);
        } else if morph <= 0.0 {
            s.push_str("11x8 raw · gpm=");
            push_fixed2(s, m.raw_gpm[li][0]);
        } else {
            s.push_str("11x8 mix · z=");
            push_fixed2(s, m.z_scores[li][0]);
            s.push_str(" gpm=");
            push_fixed2(s, m.raw_gpm[li][0]);
        }
    }

    fn format_cached_3(
        cached: &CachedData,
        league_idx: usize,
        params: &SceneParams,
        s: &mut String,
    ) {
        let morph = scenes_b::terrain_morph(params);
        match cached {
            CachedData::ZScores(z) => {
                s.push_str("Top ");
                push_u32(s, z.len() as u32);
                s.push_str(" players · w=");
                push_fixed2(s, scenes_b::zscore_weight(params));
            }
            CachedData::LeagueZ(m) => {
                Self::format_league_z_readout(m, league_idx.min(10), morph, s);
            }
            CachedData::Bootstrap(b) => {
                s.push_str("B=");
                push_u32(s, scenes_b::bootstrap_shown(b, params) as u32);
                s.push_str(" (n=");
                push_u32(s, b.draw_n);
                s.push_str(") CI [");
                push_fixed2(s, b.ci_lo[0]);
                s.push(',');
                push_fixed2(s, b.ci_hi[0]);
                s.push(']');
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let li = usize::from(self.params.league_id.saturating_sub(1)).min(10);
        let mut s = String::with_capacity(56);
        Self::format_cached_1(&self.cached, li, &mut s);
        Self::format_cached_2(&self.cached, li, &self.params, &mut s);
        Self::format_cached_3(&self.cached, li, &self.params, &mut s);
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

    fn dispatch_scene_1(cached: &CachedData, params: &SceneParams, batch: &mut SceneBatch) {
        match cached {
            CachedData::Ecdf(e) => scenes_a::build_percentile_staircase(e, params, batch),
            CachedData::Hist(h) => scenes_a::build_skew_tails_hist(h, params, batch),
            CachedData::Boxes(b) => scenes_a::build_league_box_array(b, params, batch),
            CachedData::HomeAway(p) => scenes_a::build_home_advantage_pairs(p, params, batch),
            _ => {}
        }
    }

    fn dispatch_scene_2(cached: &CachedData, params: &SceneParams, batch: &mut SceneBatch) {
        match cached {
            CachedData::Ribbon(r) => scenes_a::build_running_rate_ribbon(r, params, batch),
            CachedData::Poisson(po) => scenes_a::build_poisson_fit_bars(po, params, batch),
            CachedData::MonteCarlo(mc) => {
                scenes_b::build_season_monte_carlo_cloud(mc, params, batch);
            }
            CachedData::Confounder(cf) => scenes_b::build_confounder_planes(cf, params, batch),
            _ => {}
        }
    }

    fn dispatch_scene_3(cached: &CachedData, params: &SceneParams, batch: &mut SceneBatch) {
        match cached {
            CachedData::ZScores(z) => scenes_b::build_zscore_shelf(z, params, batch),
            CachedData::LeagueZ(m) => scenes_b::build_league_z_terrain(m, params, batch),
            CachedData::Bootstrap(b) => scenes_b::build_bootstrap_cloud(b, params, batch),
            _ => {}
        }
    }

    /// Populate and return `(camera, scene_batch)` for WebGL2 rendering.
    pub fn prepare_scene(&mut self) -> (&Camera3D, &SceneBatch) {
        self.batch.clear();
        Self::dispatch_scene_1(&self.cached, &self.params, &mut self.batch);
        Self::dispatch_scene_2(&self.cached, &self.params, &mut self.batch);
        Self::dispatch_scene_3(&self.cached, &self.params, &mut self.batch);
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
pub fn parse_sim_query(search: &str) -> Option<DdsC2Preset> {
    for pair in search.trim_start_matches('?').split('&') {
        if let Some(("sim", val)) = pair.split_once('=') {
            return DdsC2Preset::from_attr(val);
        }
    }
    None
}

/// Generate the 2-line ES module boot script (`dds_c2_boot.js`, zero hand-written JS).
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
    fn all_11_c2_presets_parse_render_and_report_invariants() {
        assert_eq!(ALL_PRESETS.len(), 11);
        for preset in ALL_PRESETS {
            let slug = preset.slug();
            assert_eq!(DdsC2Preset::from_attr(slug), Some(preset));
            let snake = slug.replace('-', "_");
            assert_eq!(DdsC2Preset::from_attr(&snake), Some(preset));
            assert_ne!(preset.aria_label(), "");

            let mut ctrl = DdsC2Controller::new(preset, false);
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
            let mut rm = DdsC2Controller::new(preset, true);
            let (_cam_rm, batch_rm) = rm.prepare_scene();
            let rm_solid = batch_rm.solid_tris.clone();
            let rm_glass = batch_rm.glass_tris.clone();
            let rm_lines = batch_rm.lines.clone();
            let rm_pts = batch_rm.points.clone();
            if preset == DdsC2Preset::ZscoreShelf {
                assert!(!rm.is_playing());
                let mut eq = DdsC2Controller::new(preset, false);
                eq.apply_params("weight=0.5");
                let (_, b_eq) = eq.prepare_scene();
                assert_eq!(rm_solid, b_eq.solid_tris);
                assert_eq!(rm_pts, b_eq.points);
            } else {
                let mut final_ctrl = DdsC2Controller::new(preset, false);
                final_ctrl.step_to(10.0);
                let (_, b_fin) = final_ctrl.prepare_scene();
                assert_eq!(rm_solid, b_fin.solid_tris, "{slug} rm solid != final");
                assert_eq!(rm_glass, b_fin.glass_tris, "{slug} rm glass != final");
                assert_eq!(rm_lines, b_fin.lines, "{slug} rm lines != final");
                assert_eq!(rm_pts, b_fin.points, "{slug} rm points != final");

                let mut start_ctrl = DdsC2Controller::new(preset, false);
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
        assert_eq!(DdsC2Preset::from_attr("unknown"), None);
    }

    #[test]
    fn controller_lifecycle_and_scenario_cycling() {
        let mut ctrl = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, true);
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

        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(100.0));
        assert!(ctrl.should_update_readout(300.0));
        assert!(!ctrl.should_update_readout(f64::NAN));
        assert_ne!(ctrl.steps_text(), "");

        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "EUR · Seed 1209");
        assert_eq!(ctrl.db.seed, 1209);
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "EUR · Seed 1210");
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "EUR · Seed 1211");
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "EUR · Seed 1208");
        ctrl.apply_params("seed=42");
        assert_eq!(ctrl.scenario_label(), "EUR · Custom Seed");
        ctrl.apply_params("scenario=0");
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
        ctrl.apply_params("scenario=0");
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
    }

    #[test]
    fn params_override_idempotency_and_reset_restore_speed() {
        let mut box_ctrl = DdsC2Controller::new(DdsC2Preset::LeagueBoxArray, false);
        assert_eq!(box_ctrl.scenario_label(), "ENG · England");
        box_ctrl.cycle_scenario();
        assert_eq!(box_ctrl.scenario_label(), "ESP · Spain");
        box_ctrl.cycle_scenario();
        assert_eq!(box_ctrl.scenario_label(), "GER · Germany");
        box_ctrl.cycle_scenario();
        assert_eq!(box_ctrl.scenario_label(), "ITA · Italy");
        box_ctrl.reset();
        assert_eq!(box_ctrl.scenario_label(), "ENG · England");

        let mut ctrl = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
        ctrl.apply_params(
            "preset=bad&seed=bad&preset=c2-league-z-terrain&scenario=1&league=FRA&mode=raw&speed=2.0\
             &bar_scale=0.8&plane_sweep=0.6&explode=0.7&merge=0.5&height=1.1&weight=0.7\
             &orbit_deg=30&yaw=+0.1&pitch=-0.05&zoom=1.1&zoom=0&step=3&seed=1209&bad=xyz&noop",
        );
        assert_eq!(ctrl.preset(), DdsC2Preset::LeagueZTerrain);
        assert_eq!(ctrl.scenario_label(), "Mix · FRA");
        assert!(ctrl.invariant_readout().contains("11x8 mix · z="));
        assert!((ctrl.speed - 2.0).abs() < 1e-5);
        assert!((ctrl.params.bar_scale.unwrap() - 0.8).abs() < 1e-5);
        assert!((ctrl.params.plane_sweep.unwrap() - 0.6).abs() < 1e-5);
        assert!((ctrl.params.explode.unwrap() - 0.7).abs() < 1e-5);
        assert!((ctrl.params.merge.unwrap() - 0.5).abs() < 1e-5);
        assert!((ctrl.params.height.unwrap() - 1.1).abs() < 1e-5);
        assert!((ctrl.params.weight_override.unwrap() - 0.7).abs() < 1e-5);
        assert!(!ctrl.params.z_mode);
        assert_eq!(ctrl.db.seed, 1209);
        // Switching back to mode=raw clears merge=0.5 so raw label and geometry align.
        ctrl.apply_params("mode=raw");
        assert_eq!(ctrl.params.merge, None);
        assert_eq!(ctrl.scenario_label(), "Raw · FRA");
        assert!(ctrl.invariant_readout().contains("raw · gpm="));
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
        assert_eq!(ctrl.params.weight_override, None);
        assert!(ctrl.params.z_mode);
        let (_c, b) = ctrl.prepare_scene();
        assert!(b.total_vertices() > 100);
        for buf in [&b.solid_tris, &b.glass_tris, &b.lines, &b.points] {
            for &v in buf {
                assert!(v.is_finite());
            }
        }
        assert!(parse_manual_step_query("?embed=1&manual_step=1"));
        assert!(!parse_manual_step_query("?embed=1"));
        assert!(!parse_manual_step_query("?embed=1&chrome=0&alpha=1"));
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
        assert_eq!(ctrl.steps_text(), "0");
        assert!((ctrl.speed - 1.0).abs() < 1e-6);
    }

    #[test]
    fn parsers_zscore_rank_swap_embed_and_boot_js() {
        // Verify LeagueZTerrain highlights selected league & ConfounderPlanes shows within-league slope.
        let mut tz = DdsC2Controller::new(DdsC2Preset::LeagueZTerrain, false);
        assert_eq!(tz.scenario_label(), "Z · ENG");
        let l1_lines = tz.prepare_scene().1.lines.clone();
        tz.apply_params("league=GER");
        assert_eq!(tz.scenario_label(), "Z · GER");
        assert_ne!(tz.prepare_scene().1.lines, l1_lines);
        // Cycling LeagueZTerrain keeps z-scores for league comparison (0..=2) and labels Raw · ENG explicitly on 3.
        let mut tzc = DdsC2Controller::new(DdsC2Preset::LeagueZTerrain, false);
        assert_eq!(tzc.scenario_label(), "Z · ENG");
        assert!(tzc.params.z_mode);
        tzc.cycle_scenario();
        assert_eq!(tzc.scenario_label(), "Z · ESP");
        assert!(tzc.params.z_mode);
        tzc.cycle_scenario();
        assert_eq!(tzc.scenario_label(), "Z · GER");
        assert!(tzc.params.z_mode);
        tzc.cycle_scenario();
        assert_eq!(tzc.scenario_label(), "Raw · ENG");
        assert!(!tzc.params.z_mode);
        let mut cf = DdsC2Controller::new(DdsC2Preset::ConfounderPlanes, false);
        let cf_eng = cf.invariant_readout();
        assert!(cf_eng.contains("Within="));
        cf.apply_params("league=GER");
        assert_ne!(cf.invariant_readout(), cf_eng);

        // Cover negative push_fixed2, parse_u32_simple empty/non-digit, parse_f32_simple empty/bad.
        let mut neg_buf = String::new();
        push_fixed2(&mut neg_buf, -1.25);
        assert_eq!(neg_buf, "-1.25");
        assert_eq!(parse_u32_simple(""), None);
        assert_eq!(parse_u32_simple("12a"), None);
        assert_eq!(parse_f32_simple(""), None);
        assert_eq!(parse_f32_simple("1.2.3"), None);
    }

    #[test]
    fn zscore_rank_swap_bridge_canvas_selection_and_boot_js() {
        // Cover zscore shelf live ranking, scenario label, merge-driven weight, and stationary rank.
        let mut zs = DdsC2Controller::new(DdsC2Preset::ZscoreShelf, false);
        assert_eq!(zs.scenario_label(), "Wt · Sweep");
        zs.apply_params("merge=0.65&t=1.2");
        let _ = zs.prepare_scene();
        zs.cycle_scenario();
        assert_eq!(zs.scenario_label(), "Wt 70/30");
        zs.apply_params("weight=0.95&t=1.8");
        let b_hi = zs.prepare_scene().1.solid_tris.clone();
        zs.apply_params("weight=0.05&t=2.4");
        let b_lo = zs.prepare_scene().1.solid_tris.clone();
        assert_ne!(
            b_hi, b_lo,
            "changing weight must reposition z-score pillars"
        );
        // Verify sort_player_ranks orders strictly by live weighted score (rank swap between w=0.2 and w=0.8).
        let swap_rows = [
            stats::PlayerZRow {
                id: 1,
                z_overall: 3.0,
                z_potential: 0.5,
            },
            stats::PlayerZRow {
                id: 2,
                z_overall: 0.5,
                z_potential: 3.0,
            },
            stats::PlayerZRow {
                id: 3,
                z_overall: 1.0,
                z_potential: 1.0,
            },
            stats::PlayerZRow {
                id: 4,
                z_overall: 0.0,
                z_potential: 0.0,
            },
        ];
        let r_pot = scenes_b::sort_player_ranks(&swap_rows, 0.20);
        let r_cur = scenes_b::sort_player_ranks(&swap_rows, 0.80);
        assert_eq!(&r_pot[..4], &[1, 0, 2, 3]);
        assert_eq!(&r_cur[..4], &[0, 1, 2, 3]);
        let mut steady_batch = SceneBatch::new();
        scenes_b::build_zscore_shelf(&swap_rows, &SceneParams::default(), &mut steady_batch);
        assert!(steady_batch.total_vertices() > 100);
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
        // Unrecognized primary canvas falls back to next valid canvas when no ?sim= override is given.
        assert_eq!(
            select_bridge_canvas_index(&[(true, false), (false, true)], false),
            Some(1)
        );
        // With ?sim= override, primary canvas is mountable via query preset and keeps the bridge.
        assert_eq!(
            select_bridge_canvas_index(&[(true, false), (false, true)], true),
            Some(0)
        );
        assert_eq!(
            select_bridge_canvas_index(&[(true, false), (false, false)], false),
            None
        );

        // Cover embed flags & sim query parsing & boot_js.
        assert_eq!(
            parse_embed_flags("?embed=1&chrome=0&alpha=1&foo=bar&noval"),
            (true, true, true)
        );
        assert_eq!(parse_embed_flags(""), (false, false, false));
        assert_eq!(
            parse_sim_query("?foo=1&sim=c2-bootstrap-cloud"),
            Some(DdsC2Preset::BootstrapCloud)
        );
        assert_eq!(parse_sim_query("?foo=1"), None);
        assert_eq!(
            boot_js(DEFAULT_LOADER_FILENAME).unwrap(),
            "import init from \"./dds_c2_web.js\";\nvoid init();\n"
        );
        assert_eq!(
            boot_js("dds_c2_web.mjs").unwrap(),
            "import init from \"./dds_c2_web.mjs\";\nvoid init();\n"
        );
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bad/name.js").is_err());
    }

    #[test]
    fn step_deterministic_preserves_camera_override_and_matches_step_to() {
        let mut stepped = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
        let mut jumped = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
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

        // Also verify non-override auto-orbit path: step(dt) * N matches stepTo(N * dt) in yaw & geometry.
        let mut free_step = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
        let mut free_jump = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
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
        let mut a = DdsC2Controller::new(DdsC2Preset::LeagueZTerrain, false);
        let mut b = DdsC2Controller::new(DdsC2Preset::LeagueZTerrain, false);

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
    fn reset_restores_default_seed_and_readouts() {
        let mut ctrl = DdsC2Controller::new(DdsC2Preset::PoissonFitBars, false);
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

        ctrl.reset();
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
        assert_eq!(ctrl.invariant_readout(), default_invariant);
    }

    #[test]
    fn league_labels_match_league_specs_and_terrain_merge_stays_synchronized() {
        let mut box_ctrl = DdsC2Controller::new(DdsC2Preset::LeagueBoxArray, false);
        let mut z_ctrl = DdsC2Controller::new(DdsC2Preset::LeagueZTerrain, true);
        for spec in &LEAGUE_SPECS {
            let expected_box = format!("{} · {}", spec.code, spec.country);
            let expected_z = format!("Z · {}", spec.code);
            for param in [
                format!("league={}", spec.id),
                format!("league={}", spec.code),
            ] {
                box_ctrl.apply_params(&param);
                assert_eq!(box_ctrl.scenario_label(), expected_box, "box {param}");
                z_ctrl.apply_params(&param);
                assert_eq!(z_ctrl.scenario_label(), expected_z, "z {param}");
            }
        }
        assert_eq!(DdsC2Controller::league_label(0), "ENG · England");
        assert_eq!(DdsC2Controller::terrain_mode_label(99, 0.0), "Raw · ENG");

        // Verify merge=0 / merge=1 / cycle_scenario keep terrain label, readout, and geometry synchronized.
        let mut t = DdsC2Controller::new(DdsC2Preset::LeagueZTerrain, true);
        let z_tris = t.prepare_scene().1.solid_tris.clone();
        t.apply_params("merge=0");
        assert_eq!(t.scenario_label(), "Raw · ENG");
        assert!(t.invariant_readout().contains("11x8 raw · gpm="));
        let raw_merge_tris = t.prepare_scene().1.solid_tris.clone();
        assert_ne!(raw_merge_tris, z_tris);

        // Set merge=1, then cycle to scenario 3 (Raw · ENG): apply_scenario MUST clear merge so raw draws!
        t.apply_params("merge=1");
        assert_eq!(t.scenario_label(), "Z · ENG");
        assert_eq!(t.prepare_scene().1.solid_tris, z_tris);
        t.apply_params("scenario=3");
        assert_eq!(t.params.merge, None);
        assert_eq!(t.scenario_label(), "Raw · ENG");
        assert!(t.invariant_readout().contains("11x8 raw · gpm="));
        assert_eq!(t.prepare_scene().1.solid_tris, raw_merge_tris);

        // Guard empty ribbon scene & readout branches cleanly.
        let mut empty_batch = SceneBatch::new();
        scenes_a::build_running_rate_ribbon(&[], &SceneParams::default(), &mut empty_batch);
        assert!(empty_batch.total_vertices() > 0);
        let mut empty_str = String::new();
        DdsC2Controller::format_cached_2(
            &CachedData::Ribbon(Vec::new()),
            0,
            &SceneParams::default(),
            &mut empty_str,
        );
        assert_eq!(empty_str, "");
    }

    #[test]
    fn set_zoom_clamps_to_camera3d_bounds_without_wheel_snap() {
        let mut ctrl = DdsC2Controller::new(DdsC2Preset::HomeAdvantagePairs, false);
        ctrl.apply_params("zoom=4");
        assert!((ctrl.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);
        ctrl.zoom_camera(1.0 / 1.10);
        assert!((ctrl.camera.distance - (CAMERA_MAX_DISTANCE / 1.10)).abs() < 1e-4);

        let mut close = DdsC2Controller::new(DdsC2Preset::SeasonMonteCarloCloud, false);
        close.apply_params("zoom=0.25");
        assert!((close.camera.distance - 1.8).abs() < 1e-4);
        assert!(close.camera.distance >= CAMERA_MIN_DISTANCE);
    }

    #[test]
    fn season_count_and_points_control_exact_rendered_cloud_sizes() {
        let mut mc = DdsC2Controller::new(DdsC2Preset::SeasonMonteCarloCloud, false);
        mc.apply_params("season_count=100");
        assert_eq!(mc.prepare_scene().1.points.len() / VERTEX_FLOATS, 100);
        assert!(
            mc.invariant_readout().starts_with("100 seasons · "),
            "mc readout must reflect rendered season_count=100: {}",
            mc.invariant_readout()
        );
        mc.apply_params("season_count=1000");
        assert_eq!(mc.prepare_scene().1.points.len() / VERTEX_FLOATS, 1000);
        assert!(
            mc.invariant_readout().starts_with("1000 seasons · "),
            "mc readout must reflect rendered season_count=1000: {}",
            mc.invariant_readout()
        );

        let mut boot = DdsC2Controller::new(DdsC2Preset::BootstrapCloud, false);
        boot.apply_params("points=200");
        assert_eq!(boot.prepare_scene().1.points.len() / VERTEX_FLOATS, 200);
        assert!(
            boot.invariant_readout().starts_with("B=200 (n=380)"),
            "bootstrap readout must reflect rendered points=200: {}",
            boot.invariant_readout()
        );
        boot.apply_params("points=2000");
        assert_eq!(boot.prepare_scene().1.points.len() / VERTEX_FLOATS, 2000);
        assert!(
            boot.invariant_readout().starts_with("B=2000 (n=380)"),
            "bootstrap readout must reflect rendered points=2000: {}",
            boot.invariant_readout()
        );
    }

    #[test]
    fn zscore_shelf_full_ordering_and_zero_overlap_across_weight_sweep() {
        let db = SoccerDb::generate(DEFAULT_SEED);
        let rows = stats::compute_top_player_zscores(&db);
        assert_eq!(rows.len(), 16);

        for step in 0..=10 {
            let w = (step as f32) * 0.1;
            let ranks = scenes_b::sort_player_ranks(&rows, w);
            // Every rank slot 0..16 must appear exactly once (strict bijection).
            let mut slot_to_player = [usize::MAX; 16];
            for (player_idx, &slot) in ranks.iter().enumerate() {
                assert!(slot < 16);
                assert_eq!(slot_to_player[slot], usize::MAX, "duplicate rank slot");
                slot_to_player[slot] = player_idx;
            }
            // Verify non-increasing weighted score order across all 16 slots.
            for slot in 0..15 {
                let a = rows[slot_to_player[slot]];
                let b = rows[slot_to_player[slot + 1]];
                let sa = w * a.z_overall + (1.0 - w) * a.z_potential;
                let sb = w * b.z_overall + (1.0 - w) * b.z_potential;
                assert!(sa >= sb - 1e-6, "rank order violated at w={w}, slot={slot}");
            }
            // Verify emitted pillar tips have strictly non-overlapping x coordinates (> 0.34 bar width).
            let mut batch = SceneBatch::new();
            let params = SceneParams {
                weight_override: Some(w),
                ..SceneParams::default()
            };
            scenes_b::build_zscore_shelf(&rows, &params, &mut batch);
            let mut xs: Vec<f32> = batch
                .points
                .as_chunks::<VERTEX_FLOATS>()
                .0
                .iter()
                .map(|c| c[0])
                .collect();
            assert_eq!(xs.len(), 16);
            xs.sort_by(f32::total_cmp);
            for pair in xs.windows(2) {
                assert!(
                    pair[1] - pair[0] > 0.50,
                    "pillars overlapped at w={w}: {} vs {}",
                    pair[0],
                    pair[1]
                );
            }
        }

        // Verify parse_f32_simple does not corrupt integer part after >45 fractional digits.
        let long_frac = "1.0000000000000000000000000000000000000000000000009";
        let parsed = parse_f32_simple(long_frac).unwrap();
        assert!((parsed - 1.0).abs() < 1e-6);
        // Scientific notation & malformed exponents.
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
    }

    #[test]
    fn zscore_label_and_readout_sync_with_weight_and_merge_overrides() {
        let mut zs = DdsC2Controller::new(DdsC2Preset::ZscoreShelf, false);
        assert_eq!(zs.scenario_label(), "Wt · Sweep");
        assert!(zs.invariant_readout().contains("w=0.50"));

        zs.apply_params("weight=0.95");
        assert_eq!(zs.scenario_label(), "Wt 95/05");
        assert_eq!(zs.invariant_readout(), "Top 16 players · w=0.95");

        zs.apply_params("weight=1.0");
        assert_eq!(zs.scenario_label(), "Wt 100/00");
        assert_eq!(zs.invariant_readout(), "Top 16 players · w=1.00");

        zs.apply_params("weight=0.0");
        assert_eq!(zs.scenario_label(), "Wt 00/100");
        assert_eq!(zs.invariant_readout(), "Top 16 players · w=0.00");

        // merge= clears weight_override and maps [0, 1] -> [0.20, 0.85].
        zs.apply_params("merge=1.0");
        assert_eq!(zs.scenario_label(), "Wt 85/15");
        assert_eq!(zs.invariant_readout(), "Top 16 players · w=0.85");

        zs.apply_params("scenario=0");
        assert_eq!(zs.scenario_label(), "Wt · Sweep");
    }

    #[test]
    fn league_box_outliers_sit_at_exact_data_y_and_zero_iqr_whisker_starts_at_q3() {
        let synth = vec![stats::LeagueBoxStats {
            league_id: 1,
            whisker_lo: 2.0,
            q1: 2.0,
            median: 2.0,
            q3: 2.0,
            whisker_hi: 2.0,
            outliers: vec![6.0, 6.0, 7.0, 8.0],
            outlier_count: 4,
        }];
        let params = SceneParams {
            reduced_motion: true,
            ..SceneParams::default()
        };
        let mut batch = SceneBatch::new();
        scenes_a::build_league_box_array(&synth, &params, &mut batch);
        let y_scale = 0.36_f32;
        let pts: Vec<f32> = batch
            .points
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .map(|c| c[1])
            .collect();
        assert_eq!(pts.len(), 4);
        for (&got_y, &expected_goals) in pts.iter().zip(&[6.0_f32, 6.0, 7.0, 8.0]) {
            let want = expected_goals * y_scale;
            assert!(
                (got_y - want).abs() < 1e-5,
                "outlier Y {got_y} != exact data height {want} (no Y jitter allowed)"
            );
        }
        // Verify whisker lines for zero-IQR box start/end at exact q1 == q3 == 2.0 * y_scale.
        // Each line segment stores 2 vertices * 10 floats (pos3, norm3, rgba4).
        let exact_q = 2.0 * y_scale;
        let has_exact_whisker = batch
            .lines
            .as_chunks::<20>()
            .0
            .iter()
            .any(|seg| (seg[1] - exact_q).abs() < 1e-5 && (seg[11] - exact_q).abs() < 1e-5);
        assert!(has_exact_whisker, "zero-IQR whisker must sit at exact Q3");
    }

    #[test]
    fn preset_order_independence_reset_preserves_preset_and_browser_helpers() {
        // Order-independent preset= in apply_params.
        let mut a = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
        let mut b = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
        a.apply_params("league=GER&preset=c2-league-z-terrain");
        b.apply_params("preset=c2-league-z-terrain&league=GER");
        assert_eq!(a.preset(), DdsC2Preset::LeagueZTerrain);
        assert_eq!(a.scenario_label(), "Z · GER");
        assert_eq!(a.scenario_label(), b.scenario_label());
        assert_eq!(a.aria_label(), DdsC2Preset::LeagueZTerrain.aria_label());

        // Malformed scenario/league ignored.
        a.apply_params("scenario=bad&league=INVALID&league=");
        assert_eq!(a.scenario_label(), "Z · GER");

        // Switching preset resets scenario-modified db.seed back to DEFAULT_SEED so scenario_idx
        // and seed stay aligned, while explicit seed= in the same call still applies in pass 2.
        let mut seed_sw = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
        seed_sw.apply_params("scenario=2");
        assert_eq!(seed_sw.db.seed, 1210);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1210");
        seed_sw.apply_params("preset=c2-poisson-fit-bars");
        assert_eq!(seed_sw.db.seed, DEFAULT_SEED);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1208");
        seed_sw.cycle_scenario();
        assert_eq!(seed_sw.db.seed, 1209);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1209");
        seed_sw.apply_params("preset=c2-poisson-fit-bars&seed=1210");
        assert_eq!(seed_sw.db.seed, 1210);
        assert_eq!(seed_sw.scenario_label(), "EUR · Seed 1210");

        // reset() intentionally preserves the active preset selected via setParams("preset=...").
        a.step_to(3.0);
        a.reset();
        assert_eq!(a.preset(), DdsC2Preset::LeagueZTerrain);
        assert_eq!(a.steps(), 0);
        assert_eq!(a.scenario_label(), "Z · ENG");

        // prefers-reduced-motion auto-resume only when paused by reduced-motion.
        let mut rm = DdsC2Controller::new(DdsC2Preset::SkewTailsHist, false);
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
        let mut s = DdsC2Controller::new(DdsC2Preset::SkewTailsHist, false);
        s.apply_params("speed=2.0");
        s.step_deterministic(0.5);
        assert_eq!(s.steps(), 1);
        assert!(s.metric_readout().starts_with("t=1.00s"));
        s.step_to(1.0);
        assert_eq!(s.steps(), 60);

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
    fn scientific_exponent_edges_preset_param_isolation_and_seed_cycle_skip() {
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

        // season_count= and points= only mutate bar_scale on their owning presets.
        let mut mc = DdsC2Controller::new(DdsC2Preset::SeasonMonteCarloCloud, false);
        mc.apply_params("points=200");
        assert!(mc.params.bar_scale.is_none());
        let mut boot = DdsC2Controller::new(DdsC2Preset::BootstrapCloud, false);
        boot.apply_params("season_count=100");
        assert!(boot.params.bar_scale.is_none());

        // Order-independent scenario= in apply_params (pass 2 runs before pass-3 league=).
        let mut s_ab = DdsC2Controller::new(DdsC2Preset::LeagueBoxArray, false);
        let mut s_ba = DdsC2Controller::new(DdsC2Preset::LeagueBoxArray, false);
        s_ab.apply_params("scenario=1&league=FRA");
        s_ba.apply_params("league=FRA&scenario=1");
        assert_eq!(s_ab.scenario_label(), "FRA · France");
        assert_eq!(s_ab.scenario_label(), s_ba.scenario_label());

        // Explicit seed=1209 at scenario 0 causes next cycle_scenario() to skip 1209 -> 1210.
        let mut sc = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, false);
        sc.apply_params("seed=1209");
        assert_eq!(sc.db.seed, 1209);
        sc.cycle_scenario();
        assert_eq!(sc.db.seed, 1210);
        assert_eq!(sc.scenario_label(), "EUR · Seed 1210");
    }
}
