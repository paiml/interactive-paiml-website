//! `dds-c4-web` — 11 bespoke WebGL2 WASM simulations for Databricks Data Science Course 4
//! (*Metrics, Ratings & Ranking Systems* / `dds-c4-metrics-ratings-ranking`: Elo ratings,
//! K-factor tuning, MVP scoring, undervalued shortlist, and 5-stage pipeline flow).

pub mod geom3d;
pub mod math3d;
pub mod models;
pub mod scenes_a;
pub mod scenes_b;
pub mod shaders;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

use dds_sim_core::{LeagueSpec, SoccerDb, DEFAULT_SEED, LEAGUE_SPECS, SEASONS};

pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, CAMERA_MAX_DISTANCE,
    CAMERA_MIN_DISTANCE, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use models::{
    compute_k_ha_surface, compute_player_values, compute_season_mvp_history,
    compute_weight_sweep_grid, is_underrated_shortlist, pipeline_stage_volumes, replay_season_elo,
    sample_decisive_match_goals, C4CacheKey, C4QueryCache, ELO_HOME_ADV_DEFAULT, ELO_K_DEFAULT,
    HA_GRID, K_GRID, SHORTLIST_MAX_SCORE_RANK, UNDERRATED_MIN_GAP,
};
pub use scenes_a::SceneParams;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c4_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 4 WebGL2 simulation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC4Preset {
    EloTrajectory,
    EloUpdateVector,
    SeasonReplayRatingSpace,
    KErrorSurface,
    EloVsPoints3d,
    ScoreWeightPlane,
    MvpSeasonLollipops,
    WeightSweepSurface,
    ScoreVsRatingRank,
    GapVectors,
    PipelineFlow,
}

/// Ordered slice of all 11 Course 4 presets.
pub const ALL_PRESETS: [DdsC4Preset; 11] = [
    DdsC4Preset::EloTrajectory,
    DdsC4Preset::EloUpdateVector,
    DdsC4Preset::SeasonReplayRatingSpace,
    DdsC4Preset::KErrorSurface,
    DdsC4Preset::EloVsPoints3d,
    DdsC4Preset::ScoreWeightPlane,
    DdsC4Preset::MvpSeasonLollipops,
    DdsC4Preset::WeightSweepSurface,
    DdsC4Preset::ScoreVsRatingRank,
    DdsC4Preset::GapVectors,
    DdsC4Preset::PipelineFlow,
];

fn query_elo(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    c.elo = replay_season_elo(db, p.league_id, p.season_idx, p.k_factor, p.home_adv);
}
fn query_sample_match(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    c.sample_goals = sample_decisive_match_goals(db, p.league_id, p.season_idx);
}
fn query_k_surface(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    c.k_surface = compute_k_ha_surface(db, p.league_id, p.season_idx);
}
fn query_players(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    c.players = compute_player_values(
        db,
        p.league_id,
        p.season_idx,
        p.w_quality.unwrap_or(0.7),
        p.min_appearances,
        p.k_factor,
        p.home_adv,
    );
}
fn query_mvp_seasons(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    let wq = p.w_quality.unwrap_or(0.7);
    c.players = compute_player_values(
        db,
        p.league_id,
        p.season_idx,
        wq,
        p.min_appearances,
        p.k_factor,
        p.home_adv,
    );
    c.season_mvps = compute_season_mvp_history(
        db,
        p.league_id,
        wq,
        p.min_appearances,
        p.k_factor,
        p.home_adv,
    );
}
fn query_weight_sweep(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    c.weight_sweep =
        compute_weight_sweep_grid(db, p.league_id, p.season_idx, p.k_factor, p.home_adv);
    c.players = compute_player_values(
        db,
        p.league_id,
        p.season_idx,
        p.w_quality.unwrap_or(0.7),
        p.min_appearances,
        p.k_factor,
        p.home_adv,
    );
}
fn query_pipeline(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    c.pipeline = pipeline_stage_volumes(
        db,
        p.league_id,
        p.season_idx,
        p.w_quality.unwrap_or(0.7),
        p.min_appearances,
        p.k_factor,
        p.home_adv,
    );
}

struct PresetSpec {
    preset: DdsC4Preset,
    slug: &'static str,
    snake: &'static str,
    aria: &'static str,
    cam: [f32; 6],
    orbit: f32,
    query: fn(&SoccerDb, &SceneParams, &mut C4QueryCache),
    build: fn(&C4QueryCache, &SceneParams, &mut SceneBatch),
}

const PRESET_SPECS: [PresetSpec; 11] = [
    PresetSpec {
        preset: DdsC4Preset::EloTrajectory,
        slug: "c4-elo-trajectory",
        snake: "c4_elo_trajectory",
        aria: "3D Elo rating trajectories stepping match by match for two clubs",
        cam: [0.28, 0.30, 8.2, 0.0, 1.25, 0.0],
        orbit: 0.08,
        query: query_elo,
        build: scenes_a::build_elo_trajectory,
    },
    PresetSpec {
        preset: DdsC4Preset::EloUpdateVector,
        slug: "c4-elo-update-vector",
        snake: "c4_elo_update_vector",
        aria: "3D zero-sum Elo update vectors with equal and opposite deltas",
        cam: [0.24, 0.28, 6.8, 0.0, 1.15, 0.0],
        orbit: 0.06,
        query: query_sample_match,
        build: scenes_a::build_elo_update_vector,
    },
    PresetSpec {
        preset: DdsC4Preset::SeasonReplayRatingSpace,
        slug: "c4-season-replay-rating-space",
        snake: "c4_season_replay_rating_space",
        aria: "3D season replay of teams moving through rating, points, and matches played",
        cam: [0.58, 0.36, 8.6, 0.0, 1.15, 0.0],
        orbit: 0.12,
        query: query_elo,
        build: scenes_a::build_season_replay_rating_space,
    },
    PresetSpec {
        preset: DdsC4Preset::KErrorSurface,
        slug: "c4-k-error-surface",
        snake: "c4_k_error_surface",
        aria: "3D K-factor and home advantage error basin with pulsing minimum",
        cam: [0.62, 0.48, 8.4, 0.0, 1.05, 0.0],
        orbit: 0.16,
        query: query_k_surface,
        build: scenes_a::build_k_error_surface,
    },
    PresetSpec {
        preset: DdsC4Preset::EloVsPoints3d,
        slug: "c4-elo-vs-points-3d",
        snake: "c4_elo_vs_points_3d",
        aria: "3D scatter comparing points rank against Elo rank around a Spearman plane",
        cam: [-0.48, 0.44, 7.8, 0.0, 1.15, 0.0],
        orbit: 0.12,
        query: query_elo,
        build: scenes_a::build_elo_vs_points_3d,
    },
    PresetSpec {
        preset: DdsC4Preset::ScoreWeightPlane,
        slug: "c4-score-weight-plane",
        snake: "c4_score_weight_plane",
        aria: "3D tilting composite score plane across player quality and impact z-scores",
        cam: [-0.55, 0.46, 8.2, 0.0, 1.15, 0.0],
        orbit: 0.16,
        query: query_players,
        build: scenes_a::build_score_weight_plane,
    },
    PresetSpec {
        preset: DdsC4Preset::MvpSeasonLollipops,
        slug: "c4-mvp-season-lollipops",
        snake: "c4_mvp_season_lollipops",
        aria: "3D MVP season lollipops tracking top six player scores across eight seasons",
        cam: [0.32, 0.34, 8.8, 0.0, 1.20, 0.0],
        orbit: 0.08,
        query: query_mvp_seasons,
        build: scenes_b::build_mvp_season_lollipops,
    },
    PresetSpec {
        preset: DdsC4Preset::WeightSweepSurface,
        slug: "c4-weight-sweep-surface",
        snake: "c4_weight_sweep_surface",
        aria:
            "3D sensitivity plateau showing MVP winner identity flips across weight and appearances",
        cam: [0.58, 0.52, 9.8, 0.0, 1.15, 0.0],
        orbit: 0.16,
        query: query_weight_sweep,
        build: scenes_b::build_weight_sweep_surface,
    },
    PresetSpec {
        preset: DdsC4Preset::ScoreVsRatingRank,
        slug: "c4-score-vs-rating-rank",
        snake: "c4_score_vs_rating_rank",
        aria: "3D rating rank versus score rank space sliced by undervalued threshold planes",
        cam: [0.46, 0.52, 8.6, 0.0, 1.10, 0.0],
        orbit: 0.12,
        query: query_players,
        build: scenes_b::build_score_vs_rating_rank,
    },
    PresetSpec {
        preset: DdsC4Preset::GapVectors,
        slug: "c4-gap-vectors",
        snake: "c4_gap_vectors",
        aria: "3D vertical rank gap vectors highlighting the undervalued player shortlist",
        cam: [0.24, 0.24, 8.6, 0.0, 1.15, 0.0],
        orbit: 0.06,
        query: query_players,
        build: scenes_b::build_gap_vectors,
    },
    PresetSpec {
        preset: DdsC4Preset::PipelineFlow,
        slug: "c4-pipeline-flow",
        snake: "c4_pipeline_flow",
        aria:
            "3D five-stage analytics pipeline showing row volume narrowing from connect to report",
        cam: [0.26, 0.34, 9.2, 0.0, 1.05, 0.0],
        orbit: 0.08,
        query: query_pipeline,
        build: scenes_b::build_pipeline_flow,
    },
];

impl DdsC4Preset {
    fn spec(self) -> &'static PresetSpec {
        &PRESET_SPECS[self as usize]
    }

    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.4.
    #[must_use]
    pub fn slug(self) -> &'static str {
        self.spec().slug
    }

    /// Parse `data-sim-preset` (`kebab-case` or `snake_case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        let trimmed = attr.trim();
        PRESET_SPECS
            .iter()
            .find(|s| s.slug == trimmed || s.snake == trimmed)
            .map(|s| s.preset)
    }

    /// Accessible default `aria-label`.
    #[must_use]
    pub fn aria_label(self) -> &'static str {
        self.spec().aria
    }

    /// Curated studio framing camera per preset.
    #[must_use]
    pub fn default_camera(self) -> Camera3D {
        let c = self.spec().cam;
        Camera3D::new(c[0], c[1], c[2], Vec3::new(c[3], c[4], c[5]))
    }

    /// Slow ambient orbit speed (radians/sec) during free playback.
    #[must_use]
    pub fn auto_orbit_rate(self) -> f32 {
        self.spec().orbit
    }
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;
const FLAG_YAW_OVERRIDE: u8 = 1 << 5;
const FLAG_PAUSED_BY_REDUCED: u8 = 1 << 6;

/// Unified pure-Rust controller for all 11 Course 4 WebGL2 simulations.
pub struct DdsC4Controller {
    preset: DdsC4Preset,
    db: SoccerDb,
    camera: Camera3D,
    params: SceneParams,
    cache: C4QueryCache,
    batch: SceneBatch,
    flags: u8,
    speed: f32,
    steps: u64,
    scenario_idx: u8,
    last_readout_ms: f64,
}

fn parse_u32_bytes(bytes: &[u8]) -> Option<u32> {
    if bytes.is_empty() {
        return None;
    }
    let mut acc = 0u32;
    for &b in bytes {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.saturating_mul(10).saturating_add(u32::from(b - b'0'));
    }
    Some(acc)
}

fn parse_u32_simple(s: &str) -> Option<u32> {
    parse_u32_bytes(s.as_bytes())
}

fn split_sign_bytes(bytes: &[u8]) -> (bool, &[u8]) {
    match bytes.split_first() {
        Some((b'-', r)) => (true, r),
        Some((b'+', r)) => (false, r),
        _ => (false, bytes),
    }
}

fn parse_exp_i32(bytes: &[u8]) -> Option<i32> {
    let (neg, digits) = split_sign_bytes(bytes);
    let mag = parse_u32_bytes(digits)?.min(50) as i32;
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
    if exp > 40 {
        return if val == 0.0 { 0.0 } else { f32::INFINITY };
    }
    if exp < -40 {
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

/// Parse simple decimal/scientific `f32` without pulling in `core::fmt`.
/// Sub-`f32` underflow (e.g. `1e-2147483647` or >45 leading fractional zeros) rounds to `0.0`
/// matching IEEE-754 `f32` underflow; overflow (e.g. `1e2147483647`) returns `None`.
fn parse_f32_simple(s: &str) -> Option<f32> {
    let (neg, rest) = split_sign_bytes(s.as_bytes());
    let (mantissa, exp) = match rest.iter().position(|&b| b == b'e' || b == b'E') {
        Some(pos) => (&rest[..pos], parse_exp_i32(&rest[pos + 1..])?),
        None => (rest, 0),
    };
    let base = parse_unsigned_f32(mantissa)?;
    let scaled = scale_pow10(base, exp);
    scaled
        .is_finite()
        .then_some(if neg { -scaled } else { scaled })
}

fn push_trimmed_1dp(dst: &mut String, val: f32) {
    let tenths = (val.max(0.0) * 10.0).round() as u64;
    push_u64(dst, tenths / 10);
    let frac = tenths % 10;
    if frac != 0 {
        dst.push('.');
        dst.push(char::from(b'0' + frac as u8));
    }
}

fn push_signed_2dp(dst: &mut String, val: f32) {
    let centi = (val * 100.0).round() as i64;
    if centi < 0 {
        dst.push('-');
    } else if centi > 0 {
        dst.push('+');
    }
    let mag = centi.unsigned_abs();
    push_u64(dst, mag / 100);
    dst.push('.');
    push_two_digits(dst, mag % 100);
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

impl DdsC4Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC4Preset, reduced_motion: bool) -> Self {
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED | FLAG_PAUSED_BY_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        let mut ctrl = Self {
            preset,
            db: SoccerDb::generate(DEFAULT_SEED),
            camera: preset.default_camera(),
            params: SceneParams::default(),
            cache: C4QueryCache::default(),
            batch: SceneBatch::new(),
            flags,
            speed: 1.0,
            steps: 0,
            scenario_idx: 0,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        };
        ctrl.sync_cache();
        ctrl
    }

    fn cache_key(&self) -> C4CacheKey {
        let (k_bits, ha_bits, wq_bits, min_appearances) =
            if self.preset == DdsC4Preset::KErrorSurface {
                (0, 0, 0, 0)
            } else {
                (
                    self.params.k_factor.to_bits(),
                    self.params.home_adv.to_bits(),
                    self.params.w_quality.unwrap_or(0.7).to_bits(),
                    self.params.min_appearances,
                )
            };
        C4CacheKey {
            preset_idx: self.preset as u8,
            seed: self.db.seed,
            league_id: self.params.league_id,
            season_idx: self.params.season_idx,
            k_bits,
            ha_bits,
            wq_bits,
            min_appearances,
        }
    }

    fn sync_cache(&mut self) {
        let key = self.cache_key();
        if self.cache.key == Some(key) {
            return;
        }
        (self.preset.spec().query)(&self.db, &self.params, &mut self.cache);
        self.cache.key = Some(key);
        self.cache.rebuilds = self.cache.rebuilds.saturating_add(1);
    }

    /// Number of times `SoccerDb` query outputs were recomputed (0 on pure animation frames).
    #[must_use]
    pub const fn cache_rebuilds(&self) -> u32 {
        self.cache.rebuilds
    }

    #[must_use]
    pub const fn preset(&self) -> DdsC4Preset {
        self.preset
    }

    #[must_use]
    pub fn aria_label(&self) -> &'static str {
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

    pub fn toggle_play(&mut self) {
        self.flags ^= FLAG_PLAYING;
        self.flags &= !FLAG_PAUSED_BY_REDUCED;
        self.flags |= FLAG_DIRTY;
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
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
        if self.db.seed != DEFAULT_SEED {
            self.db = SoccerDb::generate(DEFAULT_SEED);
        }
        self.camera = self.preset.default_camera();
        self.params = SceneParams::default();
        self.speed = 1.0;
        self.steps = 0;
        self.scenario_idx = 0;
        self.flags &= !FLAG_YAW_OVERRIDE;
        self.sync_cache();
        self.flags |= FLAG_DIRTY;
    }

    fn reset_scenario_params(&mut self) {
        let def = SceneParams::default();
        self.params.league_id = def.league_id;
        self.params.k_factor = def.k_factor;
        self.params.season_idx = def.season_idx;
    }

    /// Cycle interactive learner scenario across leagues, Elo K-factors, and seasons.
    /// Index 0 matches `SceneParams::default()` so cycling 4 times returns to the initial state.
    pub fn cycle_scenario(&mut self) {
        self.scenario_idx = (self.scenario_idx + 1) % 4;
        let leagues = [1u16, 2, 5, 3];
        let ks = [20.0_f32, 30.0, 10.0, 40.0];
        let seasons = [5u8, 3, 7, 1];
        self.params.league_id = leagues[usize::from(self.scenario_idx)];
        self.params.k_factor = ks[usize::from(self.scenario_idx)];
        self.params.season_idx = seasons[usize::from(self.scenario_idx)];
        self.sync_cache();
        self.flags |= FLAG_DIRTY;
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

    /// Deterministic absolute jump to simulation time `t_sec` (`SIM-BRIDGE-001` `stepTo(t_sec)`).
    ///
    /// Sets `time_sec = t_sec` directly regardless of playback `speed` and records the canonical
    /// 60 Hz frame index `steps = round(t_sec * 60.0)` for that timestamp. By contrast,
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
            self.camera
                .orbit(dt_sec * self.preset.auto_orbit_rate(), 0.0);
        }
        self.flags |= FLAG_DIRTY;
    }

    fn set_speed(&mut self, n: f32) {
        self.speed = n.clamp(0.05, 8.0);
    }
    fn set_time(&mut self, n: f32) {
        self.step_to(n.max(0.0));
    }
    fn set_orbit_deg(&mut self, n: f32) {
        self.camera.yaw = self.preset.default_camera().yaw + n.to_radians();
        self.flags |= FLAG_YAW_OVERRIDE;
    }
    fn set_yaw(&mut self, n: f32) {
        self.camera.yaw = self.preset.default_camera().yaw + n;
        self.flags |= FLAG_YAW_OVERRIDE;
    }
    fn set_pitch(&mut self, n: f32) {
        self.camera.pitch = (self.preset.default_camera().pitch + n).clamp(-1.35, 1.35);
    }
    fn set_zoom(&mut self, n: f32) {
        if n > 0.0 {
            self.camera.distance = (self.preset.default_camera().distance * n.clamp(0.25, 4.0))
                .clamp(CAMERA_MIN_DISTANCE, CAMERA_MAX_DISTANCE);
        }
    }
    fn set_k_factor(&mut self, n: f32) {
        self.params.k_factor = n.clamp(5.0, 80.0);
    }
    fn set_home_adv(&mut self, n: f32) {
        self.params.home_adv = n.clamp(0.0, 250.0);
    }
    fn set_w_quality(&mut self, n: f32) {
        self.params.w_quality = Some(n.clamp(0.1, 0.95));
    }
    fn set_progress(&mut self, n: f32) {
        self.params.progress = Some(n.clamp(0.0, 1.0));
    }
    fn set_height(&mut self, n: f32) {
        self.params.height = Some(n.clamp(0.0, 1.5));
    }

    fn set_preset_str(&mut self, val: &str) {
        if let Some(p) = DdsC4Preset::from_attr(val) {
            let time_sec = self.params.time_sec;
            if self.db.seed != DEFAULT_SEED {
                self.db = SoccerDb::generate(DEFAULT_SEED);
            }
            self.preset = p;
            self.camera = p.default_camera();
            self.params = SceneParams {
                time_sec,
                ..SceneParams::default()
            };
            self.speed = 1.0;
            self.scenario_idx = 0;
            self.flags &= !FLAG_YAW_OVERRIDE;
        }
    }
    fn set_scenario_str(&mut self, val: &str) {
        let target = parse_u32_simple(val).unwrap_or(0) % 4;
        self.scenario_idx = 0;
        self.reset_scenario_params();
        for _ in 0..target {
            self.cycle_scenario();
        }
    }
    fn set_step_str(&mut self, val: &str) {
        let n = parse_u32_simple(val).unwrap_or(0).min(600);
        for _ in 0..n {
            self.step_deterministic(1.0 / 60.0);
        }
    }
    fn set_league_str(&mut self, val: &str) {
        if let Some(id) = self.db.try_resolve_league_id(val) {
            self.params.league_id = id;
        }
    }
    fn set_season_str(&mut self, val: &str) {
        if let Some(idx) = parse_u32_simple(val) {
            self.params.season_idx = idx.min(7) as u8;
        }
    }
    fn set_min_app_str(&mut self, val: &str) {
        if let Some(m) = parse_u32_simple(val) {
            self.params.min_appearances = m.clamp(5, 34) as u8;
        }
    }
    fn set_seed_str(&mut self, val: &str) {
        if let Some(s) = parse_u32_simple(val) {
            self.db = SoccerDb::generate(u64::from(s));
        }
    }

    fn apply_numeric_override(&mut self, key: &str, val: &str) {
        type NumSetter = fn(&mut DdsC4Controller, f32);
        const TABLE: &[(&str, NumSetter)] = &[
            ("speed", DdsC4Controller::set_speed),
            ("t", DdsC4Controller::set_time),
            ("time", DdsC4Controller::set_time),
            ("orbit_deg", DdsC4Controller::set_orbit_deg),
            ("yaw", DdsC4Controller::set_yaw),
            ("pitch", DdsC4Controller::set_pitch),
            ("zoom", DdsC4Controller::set_zoom),
            ("k", DdsC4Controller::set_k_factor),
            ("k_factor", DdsC4Controller::set_k_factor),
            ("home_adv", DdsC4Controller::set_home_adv),
            ("w_quality", DdsC4Controller::set_w_quality),
            ("progress", DdsC4Controller::set_progress),
            ("phase", DdsC4Controller::set_progress),
            ("height", DdsC4Controller::set_height),
        ];
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        if let Some((_, f)) = TABLE.iter().find(|(k, _)| *k == key) {
            f(self, num);
        }
    }

    fn apply_discrete_override(&mut self, key: &str, val: &str) {
        type StrSetter = fn(&mut DdsC4Controller, &str);
        const TABLE: &[(&str, StrSetter)] = &[
            ("scenario", DdsC4Controller::set_scenario_str),
            ("step", DdsC4Controller::set_step_str),
            ("league", DdsC4Controller::set_league_str),
            ("season", DdsC4Controller::set_season_str),
            ("season_idx", DdsC4Controller::set_season_str),
            ("min_appearances", DdsC4Controller::set_min_app_str),
            ("seed", DdsC4Controller::set_seed_str),
        ];
        if let Some((_, f)) = TABLE.iter().find(|(k, _)| *k == key) {
            f(self, val);
        }
    }

    fn split_param_pair(pair: &str) -> Option<(&str, &str)> {
        let (k, v) = pair.trim().split_once('=')?;
        Some((k.trim(), v.trim()))
    }

    /// Apply `SIM-BRIDGE-001` `key=val&key2=val2` parameter specification string.
    ///
    /// Processes `preset=` in pass 1 (resetting preset defaults) and `scenario=` in pass 2 before
    /// all remaining overrides in pass 3, so `league=GER&preset=c4-gap-vectors`,
    /// `k=40&scenario=1`, and their reversed forms yield identical state.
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
        self.sync_cache();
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

    #[must_use]
    pub fn scenario_label(&self) -> String {
        Self::league_label(self.params.league_id)
    }

    fn format_elo_readout(&self, s: &mut String) -> bool {
        match self.preset {
            DdsC4Preset::EloTrajectory => {
                let sum_delta: f32 = self
                    .cache
                    .elo
                    .0
                    .iter()
                    .map(|t| t.elo - models::ELO_BASE)
                    .sum();
                s.push_str("K=");
                push_trimmed_1dp(s, self.params.k_factor);
                s.push_str(" · HA=");
                push_trimmed_1dp(s, self.params.home_adv);
                s.push_str(" · sum(d)=");
                push_signed_2dp(s, sum_delta);
                true
            }
            DdsC4Preset::EloUpdateVector => {
                let (hg, ag) = self.cache.sample_goals;
                let (dh, da) = scenes_a::elo_update_vector_deltas(
                    self.params.k_factor,
                    self.params.home_adv,
                    hg,
                    ag,
                );
                s.push_str("K=");
                push_trimmed_1dp(s, self.params.k_factor);
                s.push_str(" · dH=");
                push_signed_2dp(s, dh);
                s.push_str(" · net=");
                push_signed_2dp(s, dh + da);
                true
            }
            _ => false,
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(48);
        if self.format_elo_readout(&mut s) {
            return s;
        }
        match self.preset {
            DdsC4Preset::SeasonReplayRatingSpace | DdsC4Preset::EloVsPoints3d => {
                s.push_str(SEASONS[usize::from(self.params.season_idx.min(7))]);
                s.push_str(" · ");
                push_u32(&mut s, self.cache.elo.0.len() as u32);
                s.push_str(" teams");
            }
            DdsC4Preset::KErrorSurface => {
                let (_, bk, bh, _) = self.cache.k_surface;
                s.push_str("Best K=");
                push_u32(&mut s, K_GRID[bk] as u32);
                s.push_str(" · HA=");
                push_u32(&mut s, HA_GRID[bh] as u32);
            }
            DdsC4Preset::PipelineFlow => {
                let v = self.cache.pipeline;
                push_u32(&mut s, v[0]);
                s.push_str(" -> ");
                push_u32(&mut s, v[1]);
                s.push_str(" -> ");
                push_u32(&mut s, v[4]);
            }
            _ => {
                push_u32(&mut s, self.cache.players.len() as u32);
                s.push_str(" players · min_app=");
                push_u32(&mut s, u32::from(self.params.min_appearances));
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
        self.sync_cache();
        self.batch.clear();
        (self.preset.spec().build)(&self.cache, &self.params, &mut self.batch);
        (&self.camera, &self.batch)
    }
}

/// Return true when `?manual_step=1` or `?manual_step=true` requests paused deterministic capture.
#[must_use]
pub fn parse_manual_step_query(search: &str) -> bool {
    search
        .trim_start_matches('?')
        .split('&')
        .any(|pair| matches!(pair.split_once('='), Some(("manual_step", "1" | "true"))))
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

/// Select which canvas index receives `window.__paimlSim` and `?sim=` overrides:
/// prefers the first canvas marked `data-sim-primary="1"`, falling back to canvas `0` only if none is marked.
#[must_use]
pub fn select_bridge_canvas_index(is_primary: &[bool]) -> Option<usize> {
    if is_primary.is_empty() {
        return None;
    }
    is_primary.iter().position(|&p| p).or(Some(0))
}

/// Extract optional `?sim=<slug>` override from query string.
#[must_use]
pub fn parse_sim_query(search: &str) -> Option<DdsC4Preset> {
    for pair in search.trim_start_matches('?').split('&') {
        if let Some(("sim", val)) = pair.split_once('=') {
            return DdsC4Preset::from_attr(val);
        }
    }
    None
}

/// Generate the 2-line ES module boot script (`dds_c4_boot.js`, zero hand-written JS).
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
    fn all_11_c4_presets_parse_render_and_report_invariants() {
        assert_eq!(ALL_PRESETS.len(), 11);
        for preset in ALL_PRESETS {
            let slug = preset.slug();
            assert_eq!(DdsC4Preset::from_attr(slug), Some(preset));
            let snake = slug.replace('-', "_");
            assert_eq!(DdsC4Preset::from_attr(&snake), Some(preset));
            assert!(!preset.aria_label().is_empty());

            let mut ctrl = DdsC4Controller::new(preset, false);
            assert_eq!(ctrl.preset(), preset);
            assert!(ctrl.is_playing());
            assert!(!ctrl.is_reduced_motion());
            ctrl.step_to(2.8);
            let rebuilds_before = ctrl.cache_rebuilds();
            let (_cam, batch) = ctrl.prepare_scene();
            assert!(
                batch.total_vertices() > 150,
                "{slug} emitted too few vertices: {}",
                batch.total_vertices()
            );
            assert!(batch.solid_tris.iter().all(|v| v.is_finite()));
            assert!(batch.glass_tris.iter().all(|v| v.is_finite()));
            assert!(batch.lines.iter().all(|v| v.is_finite()));
            assert!(batch.points.iter().all(|v| v.is_finite()));
            ctrl.step_deterministic(1.0 / 60.0);
            let _ = ctrl.prepare_scene();
            assert_eq!(ctrl.cache_rebuilds(), rebuilds_before);
            assert!(!ctrl.invariant_readout().is_empty());
            assert!(ctrl.metric_readout().contains("seed=1208"));
        }
        assert_eq!(DdsC4Preset::from_attr("unknown"), None);
    }

    #[test]
    fn c4_controller_lifecycle_params_embed_and_boot_js() {
        let mut ctrl = DdsC4Controller::new(DdsC4Preset::EloTrajectory, true);
        assert!(ctrl.is_reduced_motion());
        assert!(!ctrl.is_playing());
        ctrl.advance_frame(0.1);
        assert_eq!(ctrl.steps(), 0);
        ctrl.mark_frame_rendered();
        assert!(!ctrl.should_render_frame());
        ctrl.set_reduced_motion(false);
        assert!(ctrl.is_playing(), "auto-resume after reduced-motion mount");
        assert!(ctrl.should_render_frame());
        ctrl.mark_frame_rendered();
        ctrl.set_reduced_motion(true);
        assert!(!ctrl.is_playing());
        assert!(ctrl.should_render_frame());
        // Manual pause while reduced prevents unwanted auto-resume on reduce -> no-preference.
        ctrl.pause();
        ctrl.set_reduced_motion(true);
        ctrl.set_reduced_motion(false);
        assert!(!ctrl.is_playing());
        ctrl.play();
        assert!(ctrl.is_playing());
        assert_eq!(ctrl.aria_label(), DdsC4Preset::EloTrajectory.aria_label());
        ctrl.advance_frame(1.0 / 60.0);
        assert_eq!(ctrl.steps(), 1);
        assert_eq!(ctrl.steps_text(), "1");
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
        assert!(!ctrl.should_update_readout(f64::NAN));
        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(100.0));
        assert!(ctrl.should_update_readout(300.0));

        // Params, u8 overflow clamps, scenario=0 determinism, and step_to camera preservation
        ctrl.apply_params("preset=nope&season=bad&min_appearances=bad&seed=bad&zoom=0");
        ctrl.apply_params("preset=c4-elo-update-vector&k=25&home_adv=90&w_quality=0.65&progress=0.5&height=1.0&orbit_deg=15&yaw=0.1&pitch=0.05&zoom=1.1&speed=1.5&t=1.2&league=ESP&season=3&min_appearances=14&scenario=2&step=3&seed=1208&bad&x=+1.5&y=-2.5&z=abc&u=&v=1x&zero=0&badf=.");
        assert_eq!(ctrl.preset(), DdsC4Preset::EloUpdateVector);
        assert!((ctrl.params.home_adv - 90.0).abs() < 1e-4);
        assert!((ctrl.params.w_quality.unwrap() - 0.65).abs() < 1e-4);
        assert_eq!(ctrl.params.progress, Some(0.5));
        assert_eq!(ctrl.params.height, Some(1.0));
        assert_eq!(ctrl.params.min_appearances, 14);
        // u32 -> u8 clamp safety (256 must clamp to 7, not wrap to 0)
        ctrl.apply_params("season=256&min_appearances=300");
        assert_eq!(ctrl.params.season_idx, 7);
        assert_eq!(ctrl.params.min_appearances, 34);
        // scenario=0 restores scenario defaults deterministically
        ctrl.apply_params("scenario=0");
        assert_eq!(ctrl.params.league_id, 1);
        assert!((ctrl.params.k_factor - ELO_K_DEFAULT).abs() < 1e-4);
        assert_eq!(ctrl.params.season_idx, 5);
        // Absolute, idempotent camera overrides + preservation across step_to
        ctrl.reset();
        let base_cam = ctrl.preset().default_camera();
        ctrl.apply_params("orbit_deg=20");
        assert!((ctrl.camera.yaw - (base_cam.yaw + 20.0_f32.to_radians())).abs() < 1e-4);
        ctrl.apply_params("yaw=0.1&pitch=0.12&zoom=1.25");
        let yaw_before = ctrl.camera.yaw;
        let pitch_before = ctrl.camera.pitch;
        let dist_before = ctrl.camera.distance;
        assert!((yaw_before - (base_cam.yaw + 0.1)).abs() < 1e-5);
        assert!((pitch_before - (base_cam.pitch + 0.12)).abs() < 1e-5);
        // Double-application must be strictly idempotent (zero drift).
        ctrl.apply_params("yaw=0.1&pitch=0.12&zoom=1.25");
        assert!((ctrl.camera.yaw - yaw_before).abs() < 1e-6);
        assert!((ctrl.camera.pitch - pitch_before).abs() < 1e-6);
        assert!((ctrl.camera.distance - dist_before).abs() < 1e-6);
        ctrl.step_to(2.0);
        assert!((ctrl.camera.yaw - yaw_before).abs() < 1e-5);
        assert!((ctrl.camera.pitch - pitch_before).abs() < 1e-5);
        assert!((ctrl.camera.distance - dist_before).abs() < 1e-5);
        for _ in 0..4 {
            ctrl.cycle_scenario();
        }
        ctrl.apply_params("league=FRA");
        assert_eq!(ctrl.scenario_label(), "FRA · France");
        ctrl.apply_params("league=11");
        assert_eq!(ctrl.scenario_label(), "SUI · Switzerland");
        // Verify ALL 11 league IDs & codes match LEAGUE_SPECS (catching POL=9 / SCO=10).
        for spec in &LEAGUE_SPECS {
            let expected = format!("{} · {}", spec.code, spec.country);
            for param in [
                format!("league={}", spec.id),
                format!("league={}", spec.code),
            ] {
                ctrl.apply_params(&param);
                assert_eq!(ctrl.scenario_label(), expected, "league {param}");
            }
        }
        assert_eq!(DdsC4Controller::league_label(0), "ENG · England");
        assert_eq!(DdsC4Controller::league_label(99), "ENG · England");
        ctrl.reset();
        assert_eq!(ctrl.steps_text(), "0");
    }

    #[test]
    fn c4_parse_embed_bridge_and_boot_js() {
        // Cover default parse helpers, scientific notation, >45 fractional zeros, & edge branches
        assert_eq!(parse_u32_simple(""), None);
        assert_eq!(parse_u32_simple("12a"), None);
        assert_eq!(parse_f32_simple(""), None);
        assert_eq!(parse_f32_simple("+1.25"), Some(1.25));
        assert_eq!(parse_f32_simple("-0.5"), Some(-0.5));
        assert_eq!(parse_f32_simple("1.2.3"), None);
        assert!((parse_f32_simple("1.5e-2").unwrap() - 0.015).abs() < 1e-6);
        assert!((parse_f32_simple("2E+2").unwrap() - 200.0).abs() < 1e-4);
        assert_eq!(parse_f32_simple("1e"), None);
        let many_zeros = format!("0.{}1", "0".repeat(50));
        assert_eq!(parse_f32_simple(&many_zeros), Some(0.0));
        let bad_second_dot = format!("0.{}.1", "0".repeat(50));
        assert_eq!(parse_f32_simple(&bad_second_dot), None);
        assert_eq!(latest_entry_intersecting(&[]), None);
        assert_eq!(latest_entry_intersecting(&[true, false]), Some(false));
        assert_eq!(wheel_zoom_factor(120.0, false), None);
        assert_eq!(wheel_zoom_factor(0.0, true), None);
        assert_eq!(wheel_zoom_factor(f64::NAN, true), None);
        assert_eq!(wheel_zoom_factor(120.0, true), Some(1.10));
        assert_eq!(wheel_zoom_factor(-120.0, true), Some(1.0 / 1.10));

        // Embed, manual_step, bridge canvas selection, sim query & boot_js
        assert_eq!(select_bridge_canvas_index(&[]), None);
        assert_eq!(select_bridge_canvas_index(&[false, false]), Some(0));
        assert_eq!(select_bridge_canvas_index(&[false, true, false]), Some(1));
        assert_eq!(select_bridge_canvas_index(&[true, true]), Some(0));
        assert!(parse_manual_step_query("?manual_step=1"));
        assert!(parse_manual_step_query("?embed=1&manual_step=true"));
        assert!(!parse_manual_step_query("?manual_step=0"));
        assert!(!parse_manual_step_query("?embed=1&chrome=0&alpha=1"));
        assert!(!parse_manual_step_query(""));
        assert_eq!(
            parse_embed_flags("?embed=1&chrome=0&alpha=1&x&foo=bar"),
            (true, true, true)
        );
        assert_eq!(parse_embed_flags(""), (false, false, false));
        assert_eq!(
            parse_sim_query("?sim=c4-gap-vectors"),
            Some(DdsC4Preset::GapVectors)
        );
        assert_eq!(parse_sim_query("?x=1"), None);
        assert_eq!(
            boot_js("dds_c4_web.js").unwrap(),
            "import init from \"./dds_c4_web.js\";\nvoid init();\n"
        );
        assert_eq!(
            boot_js("dds_c4_web.mjs").unwrap(),
            "import init from \"./dds_c4_web.mjs\";\nvoid init();\n"
        );
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("../evil.js").is_err());
    }

    #[test]
    fn camera_zoom_and_pitch_overrides_are_order_independent_with_step_to() {
        let mut a = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        let mut b = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);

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
        let mut ctrl = DdsC4Controller::new(DdsC4Preset::PipelineFlow, false);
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

        // Calling reset again when already on DEFAULT_SEED is a clean no-op for the DB.
        ctrl.reset();
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
        assert_eq!(ctrl.invariant_readout(), default_invariant);

        // reset() intentionally preserves the active preset selected via setParams("preset=...").
        ctrl.apply_params("preset=c4-gap-vectors&league=GER&t=2.5");
        assert_eq!(ctrl.preset(), DdsC4Preset::GapVectors);
        assert_eq!(ctrl.scenario_label(), "GER · Germany");
        ctrl.reset();
        assert_eq!(ctrl.preset(), DdsC4Preset::GapVectors);
        assert_eq!(ctrl.scenario_label(), "ENG · England");
        assert_eq!(ctrl.steps(), 0);

        // apply_params processes preset= first for order independence; invalid league= leaves state.
        let mut p1 = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        let mut p2 = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        p1.apply_params("league=GER&preset=c4-gap-vectors");
        p2.apply_params("preset=c4-gap-vectors&league=GER");
        assert_eq!(p1.preset(), p2.preset());
        assert_eq!(p1.scenario_label(), "GER · Germany");
        assert_eq!(p2.scenario_label(), "GER · Germany");
        p1.apply_params("league=bad");
        assert_eq!(p1.scenario_label(), "GER · Germany");
    }

    fn rgb_matches(v: &[f32; VERTEX_FLOATS], col: [f32; 3]) -> bool {
        (v[6] - col[0]).abs() < 0.03 && (v[7] - col[1]).abs() < 0.03 && (v[8] - col[2]).abs() < 0.03
    }

    fn y_range_for_side_color(
        batch: &SceneBatch,
        x_center: f32,
        col: [f32; 3],
    ) -> Option<(f32, f32)> {
        let mut lo = f32::MAX;
        let mut hi = f32::MIN;
        for v in batch.solid_tris.as_chunks::<VERTEX_FLOATS>().0 {
            if (v[0] - x_center).abs() <= 0.45 && v[2].abs() <= 0.45 && rgb_matches(v, col) {
                lo = lo.min(v[1]);
                hi = hi.max(v[1]);
            }
        }
        (lo <= hi).then_some((lo, hi))
    }

    fn assert_elo_slabs_equal_and_unobstructed(
        goals: (u8, u8),
        k_factor: f32,
        expect_home_gain: bool,
    ) -> f32 {
        let ucache = C4QueryCache {
            sample_goals: goals,
            ..C4QueryCache::default()
        };
        let params = SceneParams {
            k_factor,
            progress: Some(1.0),
            ..SceneParams::default()
        };
        let mut ubatch = SceneBatch::new();
        scenes_a::build_elo_update_vector(&ucache, &params, &mut ubatch);

        let (h_slab_col, a_slab_col) = if expect_home_gain {
            (math3d::EMERALD, math3d::CORAL)
        } else {
            (math3d::CORAL, math3d::EMERALD)
        };
        let (home_base_lo, home_base_hi) =
            y_range_for_side_color(&ubatch, -1.55, math3d::BLUE).expect("home monolith must exist");
        let (away_base_lo, away_base_hi) =
            y_range_for_side_color(&ubatch, 1.55, math3d::AMBER).expect("away monolith must exist");
        let (home_slab_lo, home_slab_hi) =
            y_range_for_side_color(&ubatch, -1.55, h_slab_col).expect("home slab must exist");
        let (away_slab_lo, away_slab_hi) =
            y_range_for_side_color(&ubatch, 1.55, a_slab_col).expect("away slab must exist");

        assert!(home_base_lo >= -1e-5 && away_base_lo >= -1e-5);
        // Unobstructed stacking: each delta slab rests strictly on top of its monolith.
        assert!(
            home_slab_lo >= home_base_hi - 1e-4,
            "home slab occluded: slab_lo={home_slab_lo} monolith_hi={home_base_hi}"
        );
        assert!(
            away_slab_lo >= away_base_hi - 1e-4,
            "away slab occluded: slab_lo={away_slab_lo} monolith_hi={away_base_hi}"
        );
        let h_slab_h = home_slab_hi - home_slab_lo;
        let a_slab_h = away_slab_hi - away_slab_lo;
        assert!(h_slab_h > 0.05, "slab too small: {h_slab_h}");
        assert!(
            (h_slab_h - a_slab_h).abs() < 1e-4,
            "unequal slabs for goals={goals:?} K={k_factor}: home={h_slab_h} away={a_slab_h}"
        );
        h_slab_h
    }

    #[test]
    fn c4_round3_behavioral_and_safety_invariants() {
        // 1. step_deterministic(0.5) at speed=4 reaches identical time, camera, and rendered
        //    SceneBatch as step_to(2.0), while steps records call count (1) vs 60 Hz frame (120).
        let mut a = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        let mut b = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        a.apply_params("yaw=0.25&speed=4");
        b.apply_params("yaw=0.25");
        let yaw_req = a.camera.yaw;
        a.step_deterministic(0.5);
        b.step_to(2.0);
        assert!((a.params.time_sec - 2.0).abs() < 1e-6);
        assert!((b.params.time_sec - 2.0).abs() < 1e-6);
        assert_eq!(a.steps(), 1);
        assert_eq!(b.steps(), 120);
        assert!((a.camera.yaw - yaw_req).abs() < 1e-6);
        assert!((b.camera.yaw - yaw_req).abs() < 1e-6);
        let (cam_a, batch_a) = a.prepare_scene();
        let (cam_b, batch_b) = b.prepare_scene();
        assert_eq!(cam_a.yaw.to_bits(), cam_b.yaw.to_bits());
        assert_eq!(cam_a.pitch.to_bits(), cam_b.pitch.to_bits());
        assert_eq!(cam_a.distance.to_bits(), cam_b.distance.to_bits());
        assert_eq!(batch_a.solid_tris, batch_b.solid_tris);
        assert_eq!(batch_a.glass_tris, batch_b.glass_tris);
        assert_eq!(batch_a.lines, batch_b.lines);
        assert_eq!(batch_a.points, batch_b.points);
        a.reset();
        assert!((a.speed - 1.0).abs() < 1e-6);

        // 2. set_zoom clamps to CAMERA_MAX_DISTANCE so wheel zoom never snaps.
        let mut zc = DdsC4Controller::new(DdsC4Preset::WeightSweepSurface, false);
        zc.apply_params("zoom=4");
        assert!((zc.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);
        zc.zoom_camera(1.0);
        assert!((zc.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);

        // 3. Cycling scenario 4 times returns to the exact initial state.
        let mut sc = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        let init_league = sc.params.league_id;
        let init_k = sc.params.k_factor;
        let init_season = sc.params.season_idx;
        let init_label = sc.scenario_label();
        for _ in 0..4 {
            sc.cycle_scenario();
        }
        assert_eq!(sc.params.league_id, init_league);
        assert!((sc.params.k_factor - init_k).abs() < 1e-6);
        assert_eq!(sc.params.season_idx, init_season);
        assert_eq!(sc.scenario_label(), init_label);

        // 4. Empty and one-entry Elo histories never panic in trajectory, replay, or elo-vs-points.
        let mut batch = SceneBatch::new();
        let params = SceneParams::default();
        let empty_cache = C4QueryCache::default();
        scenes_a::build_elo_trajectory(&empty_cache, &params, &mut batch);
        scenes_a::build_season_replay_rating_space(&empty_cache, &params, &mut batch);
        scenes_a::build_elo_vs_points_3d(&empty_cache, &params, &mut batch);
        let mut tiny_cache = C4QueryCache::default();
        tiny_cache.elo.0.push(models::TeamSeasonState {
            team_api_id: 1,
            elo: models::ELO_BASE,
            points: 0,
            played: 0,
            goal_diff: 0,
            history: vec![(models::ELO_BASE, 0, 0)],
        });
        scenes_a::build_elo_trajectory(&tiny_cache, &params, &mut batch);
        scenes_a::build_season_replay_rating_space(&tiny_cache, &params, &mut batch);
        scenes_a::build_elo_vs_points_3d(&tiny_cache, &params, &mut batch);

        // 5. ScoreVsRatingRank keeps ALL plotted solid/glass/point/line geometry (above the floor
        //    slab at y <= 0.0) strictly within [-2.8, 2.8].
        let mut rctrl = DdsC4Controller::new(DdsC4Preset::ScoreVsRatingRank, false);
        rctrl.step_to(3.0);
        let (_, rbatch) = rctrl.prepare_scene();
        let mut checked = 0usize;
        for v in rbatch
            .solid_tris
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .chain(rbatch.glass_tris.as_chunks::<VERTEX_FLOATS>().0.iter())
            .chain(rbatch.lines.as_chunks::<VERTEX_FLOATS>().0.iter())
            .chain(rbatch.points.as_chunks::<VERTEX_FLOATS>().0.iter())
        {
            if v[1] > 0.0 {
                checked += 1;
                assert!(
                    v[0].abs() <= 2.80 && v[2].abs() <= 2.80,
                    "plotted vertex out of [-2.8, 2.8]: {:?}",
                    &v[..3]
                );
            }
        }
        assert!(checked > 200, "too few plotted vertices checked: {checked}");
    }

    fn build_gap_vector_fixture() -> Vec<models::PlayerValue> {
        let mut players = Vec::new();
        for i in 0..22u16 {
            players.push(models::PlayerValue {
                player_api_id: 1000 + u32::from(i),
                quality_z: 0.0,
                impact_z: 0.0,
                appearances: 20,
                rating_rank: 65 + i,
                score: 0.1,
                score_rank: 30 + i,
            });
        }
        players.push(models::PlayerValue {
            player_api_id: 1,
            quality_z: 0.5,
            impact_z: 1.5,
            appearances: 28,
            rating_rank: 21,
            score: 1.2,
            score_rank: 1,
        });
        players.push(models::PlayerValue {
            player_api_id: 2,
            quality_z: 0.4,
            impact_z: 1.1,
            appearances: 28,
            rating_rank: 12,
            score: 1.0,
            score_rank: 2,
        });
        for i in 0..7u16 {
            players.push(models::PlayerValue {
                player_api_id: 2000 + u32::from(i),
                quality_z: 1.0,
                impact_z: -1.0,
                appearances: 25,
                rating_rank: 5,
                score: -0.5,
                score_rank: 10 + i,
            });
        }
        players.push(models::PlayerValue {
            player_api_id: 2007,
            quality_z: 0.2,
            impact_z: 0.1,
            appearances: 25,
            rating_rank: 27,
            score: 0.0,
            score_rank: 26,
        });
        players
    }

    #[test]
    fn c4_gap_vectors_and_elo_slab_geometry_invariants() {
        let gcache = C4QueryCache {
            players: build_gap_vector_fixture(),
            ..C4QueryCache::default()
        };
        let gparams = SceneParams {
            progress: Some(1.0),
            ..SceneParams::default()
        };
        let mut gbatch = SceneBatch::new();
        scenes_b::build_gap_vectors(&gcache, &gparams, &mut gbatch);
        let mut emerald_tips_by_x: Vec<(f32, f32)> = Vec::new();
        for v in gbatch.solid_tris.as_chunks::<VERTEX_FLOATS>().0 {
            if rgb_matches(v, math3d::EMERALD) {
                if let Some(slot) = emerald_tips_by_x
                    .iter_mut()
                    .find(|(x, _)| (*x - v[0]).abs() < 0.25)
                {
                    slot.1 = slot.1.max(v[1]);
                } else {
                    emerald_tips_by_x.push((v[0], v[1]));
                }
            }
        }
        emerald_tips_by_x.sort_by(|a, b| a.0.total_cmp(&b.0));
        assert_eq!(emerald_tips_by_x.len(), 2);
        assert!((emerald_tips_by_x[0].1 - (1.45 + 1.25)).abs() < 1e-4);
        assert!((emerald_tips_by_x[1].1 - (1.45 + 0.625)).abs() < 1e-4);
        let mut empty_gbatch = SceneBatch::new();
        scenes_b::build_gap_vectors(&C4QueryCache::default(), &gparams, &mut empty_gbatch);
        assert!(empty_gbatch.solid_tris.is_empty());
    }

    #[test]
    fn c4_elo_slabs_equal_unobstructed_and_k_scaled() {
        let h20 = assert_elo_slabs_equal_and_unobstructed((3, 0), 20.0, true);
        let h40 = assert_elo_slabs_equal_and_unobstructed((3, 0), 40.0, true);
        let h80 = assert_elo_slabs_equal_and_unobstructed((3, 0), 80.0, true);
        assert!(h20 < h40 && h40 < h80);
        let a20 = assert_elo_slabs_equal_and_unobstructed((0, 3), 20.0, false);
        let a40 = assert_elo_slabs_equal_and_unobstructed((0, 3), 40.0, false);
        let a80 = assert_elo_slabs_equal_and_unobstructed((0, 3), 80.0, false);
        assert!(a20 < a40 && a40 < a80);
        // Even at extreme home_adv=250 home loss (0, 3), K=80 must stay strictly distinct from K=60.
        let ext_cache = C4QueryCache {
            sample_goals: (0, 3),
            ..C4QueryCache::default()
        };
        let ext_slab = |k: f32| {
            let mut b = SceneBatch::new();
            scenes_a::build_elo_update_vector(
                &ext_cache,
                &SceneParams {
                    k_factor: k,
                    home_adv: 250.0,
                    progress: Some(1.0),
                    ..SceneParams::default()
                },
                &mut b,
            );
            let (lo, hi) = y_range_for_side_color(&b, -1.55, math3d::CORAL).unwrap();
            hi - lo
        };
        assert!(ext_slab(80.0) > ext_slab(60.0) + 0.10);
    }

    fn has_seam_at(seams: &[(f32, f32)], tx: f32, tz: f32) -> bool {
        seams
            .iter()
            .any(|&(x, z)| (x - tx).abs() < 1e-4 && (z - tz).abs() < 1e-4)
    }

    #[test]
    fn c4_weight_sweep_seams_exact_orientations_and_coords() {
        let mut sweep_cache = C4QueryCache::default();
        sweep_cache.weight_sweep.0[1][0] = 1;
        sweep_cache.weight_sweep.0[0][1] = 2;
        let gparams = SceneParams {
            progress: Some(1.0),
            ..SceneParams::default()
        };
        let mut sw_batch = SceneBatch::new();
        scenes_b::build_weight_sweep_surface(&sweep_cache, &gparams, &mut sw_batch);
        let mut wi_seams = Vec::new();
        let mut mi_seams = Vec::new();
        for seg in sw_batch
            .lines
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .as_chunks::<2>()
            .0
        {
            if !rgb_matches(&seg[0], math3d::TEXT_PRIMARY) {
                continue;
            }
            if (seg[0][0] - seg[1][0]).abs() < 1e-4 {
                wi_seams.push((seg[0][0], (seg[0][2] + seg[1][2]) * 0.5));
            } else {
                assert!((seg[0][2] - seg[1][2]).abs() < 1e-4);
                mi_seams.push(((seg[0][0] + seg[1][0]) * 0.5, seg[0][2]));
            }
        }
        assert_eq!(wi_seams.len(), 3);
        assert_eq!(mi_seams.len(), 3);
        for (tx, tz) in [(-2.0, -2.0), (-1.2, -2.0), (-2.0, -1.2)] {
            assert!(has_seam_at(&wi_seams, tx, tz));
        }
        for (tx, tz) in [(-2.4, -1.6), (-2.4, -0.8), (-1.6, -1.6)] {
            assert!(has_seam_at(&mi_seams, tx, tz));
        }
    }

    #[test]
    fn c4_readouts_and_k_surface_invariants() {
        let mut tr = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        assert!(tr.invariant_readout().contains("sum(d)=0.00"));
        tr.cache.elo.0[0].elo += 1.25;
        assert!(tr.invariant_readout().contains("sum(d)=+1.25"));
        tr.cache.elo.0[0].elo -= 2.50;
        assert!(tr.invariant_readout().contains("sum(d)=-1.25"));
        let mut uv = DdsC4Controller::new(DdsC4Preset::EloUpdateVector, false);
        let r20 = uv.invariant_readout();
        uv.apply_params("k=40");
        let r40 = uv.invariant_readout();
        assert_ne!(r20, r40);
        assert!(r40.contains("net=0.00"));
        uv.apply_params("k=12.5");
        assert!(uv.invariant_readout().starts_with("K=12.5"));

        let mut ks = DdsC4Controller::new(DdsC4Preset::KErrorSurface, false);
        let rb = ks.cache_rebuilds();
        ks.apply_params("k=40&home_adv=120&w_quality=0.5&min_appearances=20");
        assert_eq!(ks.cache_rebuilds(), rb);

        ks.apply_params("height=0.25");
        let (_, b_lo) = ks.prepare_scene();
        let cols_lo: Vec<[f32; 3]> = b_lo
            .solid_tris
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .take(6 * 36)
            .map(|v| [v[6], v[7], v[8]])
            .collect();
        ks.apply_params("height=1.0");
        let (_, b_hi) = ks.prepare_scene();
        let cols_hi: Vec<[f32; 3]> = b_hi
            .solid_tris
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .take(6 * 36)
            .map(|v| [v[6], v[7], v[8]])
            .collect();
        assert_eq!(cols_lo, cols_hi);
    }

    #[test]
    fn c4_lollipops_gap_and_studio_grid_axes() {
        let mut adj_cache = C4QueryCache::default();
        adj_cache.season_mvps[0] = vec![(1, 1.0)];
        adj_cache.season_mvps[1] = vec![(2, 1.2)];
        let mut adj_batch = SceneBatch::new();
        scenes_b::build_mvp_season_lollipops(
            &adj_cache,
            &SceneParams {
                progress: Some(1.0),
                ..SceneParams::default()
            },
            &mut adj_batch,
        );
        let has_arc_between = |batch: &SceneBatch, lo: f32, hi: f32| {
            batch
                .lines
                .as_chunks::<VERTEX_FLOATS>()
                .0
                .as_chunks::<2>()
                .0
                .iter()
                .any(|seg| {
                    let mid_x = 0.5 * (seg[0][0] + seg[1][0]);
                    seg[0][1] > 0.1 && seg[1][1] > 0.1 && mid_x > lo && mid_x < hi
                })
        };
        // Adjacent populated seasons s0 (-3.15) -> s1 (-2.25) MUST emit an elevated 12-segment arc
        // across (-2.85, -2.55), clear of both 0.26-radius lollipop rings (-2.89 and -2.51).
        assert!(has_arc_between(&adj_batch, -2.85, -2.55));

        // Missing s1 (only s0 and s2 populated) MUST NOT bridge the (-2.85, -1.65) gap above the floor.
        let mut gap_cache = C4QueryCache::default();
        gap_cache.season_mvps[0] = vec![(1, 1.0)];
        gap_cache.season_mvps[2] = vec![(2, 1.2)];
        let mut gap_batch = SceneBatch::new();
        scenes_b::build_mvp_season_lollipops(
            &gap_cache,
            &SceneParams {
                progress: Some(1.0),
                ..SceneParams::default()
            },
            &mut gap_batch,
        );
        assert!(!has_arc_between(&gap_batch, -2.85, -1.65));
        assert_eq!(
            adj_batch.lines.len(),
            gap_batch.lines.len() + 12 * 2 * VERTEX_FLOATS
        );

        let mut gb = SceneBatch::new();
        geom3d::push_studio_grid(&mut gb, 0.0, 4.4, 3.8, 0.7);
        let amber_axes: Vec<([f32; 3], [f32; 3])> = gb
            .lines
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .as_chunks::<2>()
            .0
            .iter()
            .filter(|s| rgb_matches(&s[0], math3d::AMBER))
            .map(|s| ([s[0][0], s[0][1], s[0][2]], [s[1][0], s[1][1], s[1][2]]))
            .collect();
        assert_eq!(amber_axes.len(), 2);
        assert!(amber_axes.iter().any(|(a, b)| a[0] == 0.0 && b[0] == 0.0));
        assert!(amber_axes.iter().any(|(a, b)| a[2] == 0.0 && b[2] == 0.0));
    }

    #[test]
    fn c4_extreme_sci_exponent_and_preset_seed_reset() {
        assert_eq!(parse_f32_simple("1e2147483647"), None);
        assert_eq!(parse_f32_simple("0e2147483647"), Some(0.0));
        assert_eq!(parse_f32_simple("1e-2147483647"), Some(0.0));
        let mut ctrl = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        ctrl.apply_params("seed=1209&speed=2.5&scenario=2");
        assert_eq!(ctrl.db.seed, 1209);
        ctrl.apply_params("preset=c4-gap-vectors");
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
        assert!((ctrl.speed - 1.0).abs() < 1e-6);
        assert_eq!(ctrl.scenario_idx, 0);
        ctrl.apply_params("seed=1211&preset=c4-elo-trajectory");
        assert_eq!(ctrl.db.seed, 1211);
        for (i, spec) in PRESET_SPECS.iter().enumerate() {
            assert_eq!(spec.preset as usize, i);
        }
        let mut o1 = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        let mut o2 = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        o1.apply_params("k=45&scenario=1");
        o2.apply_params("scenario=1&k=45");
        assert!((o1.params.k_factor - 45.0).abs() < 1e-6);
        assert!((o2.params.k_factor - 45.0).abs() < 1e-6);
        let mut sc = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        for expected in [
            "ENG · England",
            "ESP · Spain",
            "GER · Germany",
            "ITA · Italy",
        ] {
            assert_eq!(sc.scenario_label(), expected);
            sc.cycle_scenario();
        }
        assert_eq!(sc.scenario_label(), "ENG · England");
    }
}
