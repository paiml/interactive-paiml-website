//! `dds-c4-web` — 11 bespoke WebGL2 WASM simulations for Databricks Data Science Course 4
//! (*Data Engineering Foundations* / `dds-c4-data-engineering-foundations`: Elo ratings,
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

use dds_sim_core::{SoccerDb, DEFAULT_SEED, SEASONS};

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
        p.w_quality.unwrap_or(0.7),
        p.min_appearances,
    );
}
fn query_mvp_seasons(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    let wq = p.w_quality.unwrap_or(0.7);
    c.players = compute_player_values(db, p.league_id, wq, p.min_appearances);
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
    c.weight_sweep = compute_weight_sweep_grid(db, p.league_id);
    c.players = compute_player_values(
        db,
        p.league_id,
        p.w_quality.unwrap_or(0.7),
        p.min_appearances,
    );
}
fn query_pipeline(db: &SoccerDb, p: &SceneParams, c: &mut C4QueryCache) {
    c.pipeline = pipeline_stage_volumes(
        db,
        p.league_id,
        p.w_quality.unwrap_or(0.7),
        p.min_appearances,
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
const FLAG_CAM_OVERRIDE: u8 = 1 << 5;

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

impl DdsC4Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC4Preset, reduced_motion: bool) -> Self {
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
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
        C4CacheKey {
            preset_idx: self.preset as u8,
            seed: self.db.seed,
            league_id: self.params.league_id,
            season_idx: self.params.season_idx,
            k_bits: self.params.k_factor.to_bits(),
            ha_bits: self.params.home_adv.to_bits(),
            wq_bits: self.params.w_quality.unwrap_or(0.7).to_bits(),
            min_appearances: self.params.min_appearances,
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
            self.flags |= FLAG_REDUCED | FLAG_DIRTY;
            self.flags &= !FLAG_PLAYING;
        } else {
            self.flags &= !FLAG_REDUCED;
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

    pub fn reset(&mut self) {
        self.camera = self.preset.default_camera();
        self.params = SceneParams::default();
        self.speed = 1.0;
        self.steps = 0;
        self.scenario_idx = 0;
        self.flags &= !FLAG_CAM_OVERRIDE;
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
        self.flags |= FLAG_CAM_OVERRIDE | FLAG_DIRTY;
    }

    pub fn zoom_camera(&mut self, factor: f32) {
        self.camera.zoom(factor);
        self.flags |= FLAG_CAM_OVERRIDE | FLAG_DIRTY;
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

    /// Deterministic absolute jump to `t_sec` (`SIM-BRIDGE-001` convenience `stepTo(t_sec)`).
    /// Preserves custom camera overrides (`yaw`/`pitch`/`zoom`/`orbit_deg`) when active.
    pub fn step_to(&mut self, t_sec: f32) {
        if !t_sec.is_finite() || t_sec < 0.0 {
            return;
        }
        self.params.time_sec = t_sec;
        if (self.flags & FLAG_CAM_OVERRIDE) == 0 {
            self.camera = self.preset.default_camera();
            self.camera
                .orbit(t_sec * self.preset.auto_orbit_rate(), 0.0);
        }
        self.steps = (t_sec * 60.0).round() as u64;
        self.flags |= FLAG_DIRTY;
    }

    fn step_inner(&mut self, dt_sec: f32) {
        self.params.time_sec += dt_sec;
        self.steps = self.steps.saturating_add(1);
        if (self.flags & (FLAG_DRAGGING | FLAG_CAM_OVERRIDE)) == 0 {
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
        self.flags |= FLAG_CAM_OVERRIDE;
    }
    fn set_yaw(&mut self, n: f32) {
        self.camera.yaw = self.preset.default_camera().yaw + n;
        self.flags |= FLAG_CAM_OVERRIDE;
    }
    fn set_pitch(&mut self, n: f32) {
        self.camera.pitch = (self.preset.default_camera().pitch + n).clamp(-1.35, 1.35);
        self.flags |= FLAG_CAM_OVERRIDE;
    }
    fn set_zoom(&mut self, n: f32) {
        if n > 0.0 {
            self.camera.distance = (self.preset.default_camera().distance * n.clamp(0.25, 4.0))
                .clamp(CAMERA_MIN_DISTANCE, CAMERA_MAX_DISTANCE);
            self.flags |= FLAG_CAM_OVERRIDE;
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
            self.preset = p;
            self.camera = p.default_camera();
            self.flags &= !FLAG_CAM_OVERRIDE;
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
        self.params.league_id = self.db.resolve_league_id(val);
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
            ("preset", DdsC4Controller::set_preset_str),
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

    #[must_use]
    pub fn scenario_label(&self) -> &'static str {
        const LABELS: [&str; 11] = [
            "ENG · Premier",
            "ESP · Primera",
            "ITA · Serie Uno",
            "FRA · Ligue Un",
            "GER · Federal",
            "NED · Eerste",
            "POR · Liga Norte",
            "BEL · Pro League",
            "SCO · Highland",
            "POL · Ekstra",
            "SUI · Alpine",
        ];
        LABELS[usize::from(self.params.league_id.saturating_sub(1)).min(10)]
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(48);
        match self.preset {
            DdsC4Preset::EloTrajectory | DdsC4Preset::EloUpdateVector => {
                s.push_str("K=");
                push_u32(&mut s, self.params.k_factor as u32);
                s.push_str(" · HA=");
                push_u32(&mut s, self.params.home_adv as u32);
                s.push_str(" · sum(delta)=0");
            }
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
            DdsC4Preset::ScoreWeightPlane
            | DdsC4Preset::MvpSeasonLollipops
            | DdsC4Preset::WeightSweepSurface
            | DdsC4Preset::ScoreVsRatingRank
            | DdsC4Preset::GapVectors => {
                push_u32(&mut s, self.cache.players.len() as u32);
                s.push_str(" players · min_app=");
                push_u32(&mut s, u32::from(self.params.min_appearances));
            }
            DdsC4Preset::PipelineFlow => {
                let v = self.cache.pipeline;
                push_u32(&mut s, v[0]);
                s.push_str(" -> ");
                push_u32(&mut s, v[1]);
                s.push_str(" -> ");
                push_u32(&mut s, v[4]);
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
        assert!(ctrl.should_render_frame());
        ctrl.mark_frame_rendered();
        ctrl.set_reduced_motion(true);
        assert!(ctrl.should_render_frame());
        ctrl.play();
        assert!(ctrl.is_playing());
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
            assert!(!ctrl.scenario_label().is_empty());
        }
        ctrl.apply_params("league=FRA");
        assert_eq!(ctrl.scenario_label(), "FRA · Ligue Un");
        ctrl.apply_params("league=11");
        assert_eq!(ctrl.scenario_label(), "SUI · Alpine");
        ctrl.reset();
        assert_eq!(ctrl.steps_text(), "0");
    }

    #[test]
    fn c4_parse_embed_bridge_and_boot_js() {
        // Cover default parse helpers & edge branches
        assert_eq!(parse_u32_simple(""), None);
        assert_eq!(parse_u32_simple("12a"), None);
        assert_eq!(parse_f32_simple(""), None);
        assert_eq!(parse_f32_simple("+1.25"), Some(1.25));
        assert_eq!(parse_f32_simple("-0.5"), Some(-0.5));
        assert_eq!(parse_f32_simple("1.2.3"), None);

        // Embed, manual_step, bridge canvas selection, sim query & boot_js
        assert_eq!(select_bridge_canvas_index(&[]), None);
        assert_eq!(select_bridge_canvas_index(&[false, false]), Some(0));
        assert_eq!(select_bridge_canvas_index(&[false, true, false]), Some(1));
        assert_eq!(select_bridge_canvas_index(&[true, true]), Some(0));
        assert!(parse_manual_step_query("?manual_step=1"));
        assert!(parse_manual_step_query("?embed=1&manual_step=true"));
        assert!(!parse_manual_step_query("?manual_step=0"));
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
        assert!(boot_js("dds_c4_web.js").unwrap().contains("dds_c4_web.js"));
        assert!(boot_js("dds_c4_web.mjs").is_ok());
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("../evil.js").is_err());
    }

    #[test]
    fn c4_round3_behavioral_and_safety_invariants() {
        // 1. step_deterministic preserves FLAG_CAM_OVERRIDE & matches step_to; reset restores speed.
        let mut a = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        let mut b = DdsC4Controller::new(DdsC4Preset::EloTrajectory, false);
        a.apply_params("yaw=0.25&speed=4");
        b.apply_params("yaw=0.25");
        let yaw_req = a.camera.yaw;
        a.step_deterministic(0.5);
        b.step_to(2.0);
        assert!((a.camera.yaw - yaw_req).abs() < 1e-6);
        assert!((b.camera.yaw - yaw_req).abs() < 1e-6);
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

        // 4. One-entry Elo histories never panic in trajectory or replay builders.
        let mut tiny_cache = C4QueryCache::default();
        tiny_cache.elo.0.push(models::TeamSeasonState {
            team_api_id: 1,
            elo: models::ELO_BASE,
            points: 0,
            played: 0,
            goal_diff: 0,
            history: vec![(models::ELO_BASE, 0, 0)],
        });
        let mut batch = SceneBatch::new();
        let params = SceneParams::default();
        scenes_a::build_elo_trajectory(&tiny_cache, &params, &mut batch);
        scenes_a::build_season_replay_rating_space(&tiny_cache, &params, &mut batch);

        // 5. ScoreVsRatingRank keeps all plotted sphere/line points strictly within [-2.9, 2.9].
        let mut rctrl = DdsC4Controller::new(DdsC4Preset::ScoreVsRatingRank, false);
        rctrl.step_to(3.0);
        let (_, rbatch) = rctrl.prepare_scene();
        for v in rbatch.solid_tris.as_chunks::<VERTEX_FLOATS>().0 {
            assert!(
                v[0].abs() <= 3.1 && v[2].abs() <= 3.1,
                "vertex out of plot: {:?}",
                &v[..3]
            );
        }

        // 6. GapVectors covers the <= 28 branch as well as > 28 without skipping #1/#2 shortlist.
        let gcache = C4QueryCache {
            players: rctrl.cache.players.iter().take(12).cloned().collect(),
            ..C4QueryCache::default()
        };
        let mut gbatch = SceneBatch::new();
        scenes_b::build_gap_vectors(&gcache, &params, &mut gbatch);
        assert!(gbatch.total_vertices() > 50);

        // 7. EloUpdateVector draws both winner & loser slabs unobstructed on top of monoliths
        //    (covering both dh >= 0 and dh < 0 branches).
        let ucache = C4QueryCache {
            sample_goals: (0, 3),
            ..C4QueryCache::default()
        };
        let mut ubatch = SceneBatch::new();
        scenes_a::build_elo_update_vector(&ucache, &params, &mut ubatch);
        assert!(ubatch.total_vertices() > 150);
    }
}
