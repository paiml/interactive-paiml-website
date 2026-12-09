//! `dds-c1-web` — 11 bespoke WebGL2 WASM simulations for Databricks Data Science Course 1.
//!
//! Powered by `dds-sim-core` (deterministic 100% synthetic CC0 European-Soccer 7-table DB),
//! Sovereign AI Stack Obsidian + Amber-Gold tokens, and the `SIM-BRIDGE-001` `window.__paimlSim`
//! deterministic frame-stepping protocol (`embed=1&chrome=0` + `&alpha=1`).

pub mod geom3d;
pub mod math3d;
pub mod scenes_a;
pub mod scenes_b;
pub mod shaders;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

use dds_sim_core::queries::{
    FanoutStats, FilterCloudStats, JoinOutcome, LeagueMatchCount, ParquetColumnFootprint,
    PlayerSplitStats, SchemaSummary, SeasonGoalRow, TeamGoalTotal, TeamPoints, TeamSeasonMatrix,
};
use dds_sim_core::{LeagueSpec, SoccerDb, DEFAULT_SEED, LEAGUE_SPECS, SEASONS};

pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, CAMERA_MAX_DISTANCE,
    CAMERA_MIN_DISTANCE, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use scenes_a::SceneParams;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c1_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 1 WebGL2 simulation presets.
#[repr(u8)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC1Preset {
    GlobeLeagues = 0,
    TwoEngines = 1,
    SchemaGraph = 2,
    ParquetColumns = 3,
    WhereFilterCloud = 4,
    NormalizeExplode = 5,
    JoinParticles = 6,
    FanoutCheck = 7,
    GroupBars = 8,
    SeasonTeamTerrain = 9,
    PointsRace = 10,
}

/// Ordered slice of all 11 Course 1 presets.
pub const ALL_PRESETS: [DdsC1Preset; 11] = [
    DdsC1Preset::GlobeLeagues,
    DdsC1Preset::TwoEngines,
    DdsC1Preset::SchemaGraph,
    DdsC1Preset::ParquetColumns,
    DdsC1Preset::WhereFilterCloud,
    DdsC1Preset::NormalizeExplode,
    DdsC1Preset::JoinParticles,
    DdsC1Preset::FanoutCheck,
    DdsC1Preset::GroupBars,
    DdsC1Preset::SeasonTeamTerrain,
    DdsC1Preset::PointsRace,
];

const SCHEMA_SCENARIO_LABELS: [&str; 7] = [
    "Hub · Match",
    "Node · Player_Attrs",
    "Node · Player",
    "Node · Team_Attrs",
    "Node · Team",
    "Node · League",
    "Node · Country",
];

const SEASON_SCENARIO_LABELS: [&str; 8] = [
    "Season · 2008/2009",
    "Season · 2009/2010",
    "Season · 2010/2011",
    "Season · 2011/2012",
    "Season · 2012/2013",
    "Season · 2013/2014",
    "Season · 2014/2015",
    "Season · 2015/2016",
];

struct PresetMeta {
    slug: &'static str,
    aria_label: &'static str,
    cam: [f32; 6],
    orbit_rate: f32,
}

const PRESET_META: [PresetMeta; 11] = [
    PresetMeta {
        slug: "c1-globe-leagues",
        aria_label:
            "Stylized 3D European globe projection showing match counts across 11 soccer leagues",
        cam: [-0.42, 0.36, 6.4, 0.0, 0.18, 0.0],
        orbit_rate: 0.16,
    },
    PresetMeta {
        slug: "c1-two-engines",
        aria_label:
            "3D twin-plan parity lanes comparing bucket-scan and sort-group goal counts across 8 seasons",
        cam: [0.46, 0.48, 8.2, 0.0, 0.85, 0.0],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c1-schema-graph",
        aria_label: "3D force-directed European Soccer 7-table schema centered on Match hub",
        cam: [0.55, 0.36, 7.2, 0.0, 0.15, 0.0],
        orbit_rate: 0.18,
    },
    PresetMeta {
        slug: "c1-parquet-columns",
        aria_label: "3D estimated Parquet column byte slabs showing selective column projection",
        cam: [0.42, 0.32, 8.8, 0.0, 1.35, 0.25],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c1-where-filter-cloud",
        aria_label: "3D Match row particle cloud swept by a WHERE season predicate plane",
        cam: [0.32, 0.24, 8.2, 0.0, 0.45, 0.0],
        orbit_rate: 0.08,
    },
    PresetMeta {
        slug: "c1-normalize-explode",
        aria_label: "3D exploded Player and Player_Attributes layers linked by player_api_id seams",
        cam: [0.68, 0.28, 7.6, 0.0, 0.35, -0.55],
        orbit_rate: 0.10,
    },
    PresetMeta {
        slug: "c1-join-particles",
        aria_label: "3D inner join particles fusing matched keys and dropping unmatched rows",
        cam: [0.30, 0.54, 8.2, 0.0, 0.45, 0.0],
        orbit_rate: 0.08,
    },
    PresetMeta {
        slug: "c1-fanout-check",
        aria_label: "3D stacked join fan-out plates illustrating silent row multiplication",
        cam: [0.48, 0.32, 8.6, 0.2, 0.85, 0.0],
        orbit_rate: 0.08,
    },
    PresetMeta {
        slug: "c1-group-bars",
        aria_label: "3D goal particles sorting into team bins to raise stacked aggregate bars",
        cam: [0.34, 0.34, 8.8, 0.0, 1.05, 0.0],
        orbit_rate: 0.06,
    },
    PresetMeta {
        slug: "c1-season-team-terrain",
        aria_label: "3D team by season goals heightfield terrain showing multi-season ridges",
        cam: [0.66, 0.46, 9.2, 0.0, 0.85, 0.0],
        orbit_rate: 0.18,
    },
    PresetMeta {
        slug: "c1-points-race",
        aria_label: "3D animated points leaderboard bar race across 8 European soccer seasons",
        cam: [0.38, 0.44, 8.8, 0.0, 0.35, 0.10],
        orbit_rate: 0.06,
    },
];

fn slug_matches_attr(slug: &str, attr: &str) -> bool {
    slug.len() == attr.len()
        && slug
            .bytes()
            .zip(attr.bytes())
            .all(|(s, a)| s == a || (s == b'-' && a == b'_'))
}

impl DdsC1Preset {
    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.1.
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

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;
const FLAG_YAW_OVERRIDE: u8 = 1 << 5;
const FLAG_PAUSED_BY_REDUCED: u8 = 1 << 6;

#[derive(Clone, Copy, PartialEq, Eq)]
struct CacheKey {
    preset: DdsC1Preset,
    seed: u64,
    league_id: u16,
    season_idx: u8,
    dup_factor: u32,
    dropped_teams: usize,
}

enum CachedQuery {
    Globe(Vec<LeagueMatchCount>),
    TwoEngines(Box<([SeasonGoalRow; 8], [SeasonGoalRow; 8])>),
    Schema(Box<SchemaSummary>),
    Parquet(Box<[ParquetColumnFootprint; 10]>),
    WhereFilter(FilterCloudStats, Vec<u8>),
    Normalize(PlayerSplitStats),
    Join(JoinOutcome, usize),
    Fanout(FanoutStats),
    GroupBars(Vec<TeamGoalTotal>),
    Terrain(Box<TeamSeasonMatrix>),
    PointsRace(Box<[Vec<TeamPoints>; 8]>),
}

fn build_q_globe(db: &SoccerDb, _p: &SceneParams) -> CachedQuery {
    CachedQuery::Globe(db.league_match_counts())
}
fn build_q_engines(db: &SoccerDb, p: &SceneParams) -> CachedQuery {
    CachedQuery::TwoEngines(Box::new((
        db.goals_per_season_sql(p.league_id),
        db.goals_per_season_python(p.league_id),
    )))
}
fn build_q_schema(db: &SoccerDb, _p: &SceneParams) -> CachedQuery {
    CachedQuery::Schema(Box::new(db.schema_summary()))
}
fn build_q_parquet(db: &SoccerDb, _p: &SceneParams) -> CachedQuery {
    CachedQuery::Parquet(Box::new(db.match_parquet_column_bytes()))
}
fn build_q_where(db: &SoccerDb, p: &SceneParams) -> CachedQuery {
    let stride = (db.matches.len() / 2000).max(1);
    let sampled = db
        .matches
        .iter()
        .step_by(stride)
        .map(|m| m.season_idx)
        .collect();
    CachedQuery::WhereFilter(db.filter_matches_by_season(p.season_idx), sampled)
}
fn build_q_normalize(db: &SoccerDb, _p: &SceneParams) -> CachedQuery {
    CachedQuery::Normalize(db.player_attribute_split_stats())
}
fn build_q_join(db: &SoccerDb, p: &SceneParams) -> CachedQuery {
    let n_teams = db
        .teams
        .iter()
        .filter(|t| t.league_id == p.league_id)
        .count();
    let clamped_drop = p.dropped_teams.min(n_teams.saturating_sub(1));
    CachedQuery::Join(
        db.inner_join_matches_teams(p.league_id, clamped_drop),
        n_teams,
    )
}
fn build_q_fanout(db: &SoccerDb, p: &SceneParams) -> CachedQuery {
    CachedQuery::Fanout(db.fanout_simulation(p.league_id, 4, p.dup_factor))
}
fn build_q_group(db: &SoccerDb, p: &SceneParams) -> CachedQuery {
    CachedQuery::GroupBars(db.team_goal_totals(p.league_id, p.season_idx))
}
fn build_q_terrain(db: &SoccerDb, p: &SceneParams) -> CachedQuery {
    CachedQuery::Terrain(Box::new(db.team_season_goal_matrix(p.league_id)))
}
fn build_q_race(db: &SoccerDb, p: &SceneParams) -> CachedQuery {
    CachedQuery::PointsRace(Box::new(db.season_points_race(p.league_id)))
}

impl CachedQuery {
    fn build(preset: DdsC1Preset, db: &SoccerDb, p: &SceneParams) -> Self {
        const BUILDERS: [fn(&SoccerDb, &SceneParams) -> CachedQuery; 11] = [
            build_q_globe,
            build_q_engines,
            build_q_schema,
            build_q_parquet,
            build_q_where,
            build_q_normalize,
            build_q_join,
            build_q_fanout,
            build_q_group,
            build_q_terrain,
            build_q_race,
        ];
        BUILDERS[preset as usize](db, p)
    }
}

/// Unified pure-Rust controller for all 11 Course 1 WebGL2 simulations.
pub struct DdsC1Controller {
    preset: DdsC1Preset,
    db: SoccerDb,
    camera: Camera3D,
    params: SceneParams,
    cache_key: CacheKey,
    cached: CachedQuery,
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
    scaled
        .is_finite()
        .then_some(if neg { -scaled } else { scaled })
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

impl DdsC1Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC1Preset, reduced_motion: bool) -> Self {
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED | FLAG_PAUSED_BY_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        let db = SoccerDb::generate(DEFAULT_SEED);
        let params = SceneParams::default();
        let cache_key = CacheKey {
            preset,
            seed: db.seed,
            league_id: params.league_id,
            season_idx: params.season_idx,
            dup_factor: params.dup_factor,
            dropped_teams: params.dropped_teams,
        };
        let cached = CachedQuery::build(preset, &db, &params);
        Self {
            preset,
            db,
            camera: preset.default_camera(),
            params,
            cache_key,
            cached,
            batch: SceneBatch::new(),
            flags,
            speed: 1.0,
            steps: 0,
            scenario_idx: 0,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    fn current_cache_key(&self) -> CacheKey {
        CacheKey {
            preset: self.preset,
            seed: self.db.seed,
            league_id: self.params.league_id,
            season_idx: self.params.season_idx,
            dup_factor: self.params.dup_factor,
            dropped_teams: self.params.dropped_teams,
        }
    }

    fn sync_cache(&mut self) {
        let key = self.current_cache_key();
        if key != self.cache_key {
            self.cached = CachedQuery::build(self.preset, &self.db, &self.params);
            self.cache_key = key;
        }
    }

    #[must_use]
    pub const fn preset(&self) -> DdsC1Preset {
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

    /// Reset simulation time, steps, speed, camera, scenario, and parameters to defaults while
    /// intentionally preserving the currently active preset (including presets selected via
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
        self.flags |= FLAG_DIRTY;
        self.sync_cache();
    }

    const fn scenario_count(&self) -> u8 {
        match self.preset {
            DdsC1Preset::SchemaGraph => 7,
            _ => 4,
        }
    }

    fn apply_scenario(&mut self, idx: u8) {
        let s = idx % self.scenario_count();
        self.scenario_idx = s;
        let leagues = [1u16, 2, 5, 3];
        let s4 = s % 4;
        self.params.league_id = leagues[usize::from(s4)];
        self.params.season_idx = if s4 == 0 { 4 } else { (7 - s4 * 2).min(7) };
        self.params.dup_factor = if s4 == 0 { 3 } else { 2 + u32::from(s4) };
        self.params.dropped_teams = if s4 == 0 { 4 } else { usize::from(s4) * 2 + 2 };
        self.params.query_all_cols = s % 2 == 1;
        self.params.highlight_idx = usize::from(s);
        self.flags |= FLAG_DIRTY;
        self.sync_cache();
    }

    /// Cycle interactive learner scenario (league, season, highlight, or query mode).
    pub fn cycle_scenario(&mut self) {
        let next = (self.scenario_idx + 1) % self.scenario_count();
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

    fn set_dup_plates(&mut self, num: f32) {
        self.params.dup_factor = (num.max(1.0).round() as u32).clamp(1, 6);
    }

    fn set_merge(&mut self, num: f32) {
        self.params.merge = Some(num.clamp(0.0, 1.0));
    }

    fn set_height(&mut self, num: f32) {
        self.params.height = Some(num.clamp(0.0, 1.5));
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
        type NumHandler = fn(&mut DdsC1Controller, f32);
        const TABLE: &[(&str, NumHandler)] = &[
            ("speed", DdsC1Controller::set_speed),
            ("t", DdsC1Controller::set_time),
            ("time", DdsC1Controller::set_time),
            ("bar_scale", DdsC1Controller::set_bar_scale),
            ("plane_sweep", DdsC1Controller::set_plane_sweep),
            ("explode", DdsC1Controller::set_explode),
            ("dup_plates", DdsC1Controller::set_dup_plates),
            ("merge", DdsC1Controller::set_merge),
            ("height", DdsC1Controller::set_height),
            ("orbit_deg", DdsC1Controller::set_orbit_deg),
            ("yaw", DdsC1Controller::set_yaw),
            ("pitch", DdsC1Controller::set_pitch),
            ("zoom", DdsC1Controller::set_zoom),
        ];
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        if let Some(&(_, handler)) = TABLE.iter().find(|&&(k, _)| k == key) {
            handler(self, num);
        }
    }

    fn set_preset_str(&mut self, val: &str) {
        if let Some(p) = DdsC1Preset::from_attr(val) {
            let time_sec = self.params.time_sec;
            self.preset = p;
            self.camera = p.default_camera();
            self.params = SceneParams {
                time_sec,
                ..SceneParams::default()
            };
            self.scenario_idx = 0;
            self.flags &= !FLAG_YAW_OVERRIDE;
        }
    }

    fn set_scenario_str(&mut self, val: &str) {
        if let Some(idx) = parse_u32_simple(val) {
            let count = u32::from(self.scenario_count());
            self.apply_scenario((idx % count) as u8);
        }
    }

    fn set_league_str(&mut self, val: &str) {
        if let Some(id) = self.db.try_resolve_league_id(val) {
            self.params.league_id = id;
        }
    }

    fn set_seed_str(&mut self, val: &str) {
        if let Some(s) = parse_u32_simple(val) {
            self.db = SoccerDb::generate(u64::from(s));
        }
    }

    fn set_season_str(&mut self, val: &str) {
        if let Some(idx) = parse_u32_simple(val) {
            self.params.season_idx = idx.min(7) as u8;
        }
    }

    fn set_dup_factor_str(&mut self, val: &str) {
        if let Some(f) = parse_u32_simple(val) {
            self.params.dup_factor = f.clamp(1, 6);
        }
    }

    fn set_dropped_teams_str(&mut self, val: &str) {
        if let Some(d) = parse_u32_simple(val) {
            self.params.dropped_teams = (d as usize).min(12);
        }
    }

    fn set_query_str(&mut self, val: &str) {
        self.params.query_all_cols = val.eq_ignore_ascii_case("all");
    }

    fn set_step_str(&mut self, val: &str) {
        let n = parse_u32_simple(val).unwrap_or(0).min(600);
        for _ in 0..n {
            self.step_deterministic(1.0 / 60.0);
        }
    }

    fn apply_discrete_override(&mut self, key: &str, val: &str) {
        type StrHandler = fn(&mut DdsC1Controller, &str);
        const TABLE: &[(&str, StrHandler)] = &[
            ("scenario", DdsC1Controller::set_scenario_str),
            ("league", DdsC1Controller::set_league_str),
            ("seed", DdsC1Controller::set_seed_str),
            ("season", DdsC1Controller::set_season_str),
            ("season_idx", DdsC1Controller::set_season_str),
            ("dup_factor", DdsC1Controller::set_dup_factor_str),
            ("dropped_teams", DdsC1Controller::set_dropped_teams_str),
            ("query", DdsC1Controller::set_query_str),
            ("step", DdsC1Controller::set_step_str),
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
    /// Any `preset=` key is applied first (resetting preset-specific defaults) before remaining
    /// keys so `league=GER&preset=c1-points-race` and `preset=c1-points-race&league=GER` yield
    /// identical state.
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

    fn globe_focus_label(league_id: u16) -> String {
        let spec = Self::league_spec(league_id);
        let mut s = String::with_capacity(10 + spec.code.len());
        s.push_str("Focus · ");
        s.push_str(spec.code);
        s
    }

    fn parquet_scan_label(query_all_cols: bool) -> &'static str {
        if query_all_cols {
            "Scan · All 10 Cols"
        } else {
            "Scan · 3 Projected"
        }
    }

    fn normalize_strata_label(highlight_idx: usize) -> &'static str {
        const SNAP_LABELS: [&str; 3] = ["Focus · Snap 1/3", "Focus · Snap 2/3", "Focus · Snap 3/3"];
        if highlight_idx == 0 {
            "Strata · All 3"
        } else {
            SNAP_LABELS[highlight_idx % 3]
        }
    }

    fn static_scenario_label(&self) -> Option<&'static str> {
        match self.preset {
            DdsC1Preset::SchemaGraph => {
                Some(SCHEMA_SCENARIO_LABELS[self.params.highlight_idx.min(6)])
            }
            DdsC1Preset::ParquetColumns => {
                Some(Self::parquet_scan_label(self.params.query_all_cols))
            }
            DdsC1Preset::WhereFilterCloud => {
                Some(SEASON_SCENARIO_LABELS[usize::from(self.params.season_idx).min(7)])
            }
            DdsC1Preset::NormalizeExplode => {
                Some(Self::normalize_strata_label(self.params.highlight_idx))
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn scenario_label(&self) -> String {
        if let Some(label) = self.static_scenario_label() {
            return String::from(label);
        }
        if self.preset == DdsC1Preset::GlobeLeagues {
            Self::globe_focus_label(self.params.league_id)
        } else {
            Self::league_label(self.params.league_id)
        }
    }

    fn fmt_parquet_bytes(cols: &[ParquetColumnFootprint; 10], all_cols: bool, s: &mut String) {
        let total: u32 = cols.iter().map(|c| c.bytes).sum();
        let read: u32 = cols
            .iter()
            .filter(|c| all_cols || c.queried_default)
            .map(|c| c.bytes)
            .sum();
        s.push_str("Est. read ");
        push_u32(s, read);
        s.push_str(" / ");
        push_u32(s, total);
        s.push_str(" B");
    }

    fn count_matching_seasons(a: &[SeasonGoalRow; 8], b: &[SeasonGoalRow; 8]) -> u32 {
        a.iter()
            .zip(b.iter())
            .filter(|(lhs, rhs)| lhs == rhs)
            .count() as u32
    }

    fn format_cached_1(cached: &CachedQuery, params: &SceneParams, s: &mut String) {
        match cached {
            CachedQuery::Globe(counts) => {
                let total: u32 = counts.iter().map(|c| c.match_count).sum();
                s.push_str("11 leagues · ");
                push_u32(s, total);
                s.push_str(" matches");
            }
            CachedQuery::TwoEngines(pair) => {
                s.push_str("Scan vs Sort-Group: ");
                push_u32(s, Self::count_matching_seasons(&pair.0, &pair.1));
                s.push_str("/8 seasons");
            }
            CachedQuery::Schema(sc) => {
                s.push_str("7 tables · 7 FKs · hub=Match(");
                push_u32(s, sc.nodes[0].row_count);
                s.push(')');
            }
            CachedQuery::Parquet(cols) => Self::fmt_parquet_bytes(cols, params.query_all_cols, s),
            _ => {}
        }
    }

    fn format_cached_2(cached: &CachedQuery, s: &mut String) {
        match cached {
            CachedQuery::WhereFilter(f, _) => {
                s.push_str("WHERE ");
                s.push_str(SEASONS[usize::from(f.season_idx)]);
                s.push_str(" -> ");
                push_u32(s, f.survivor_rows);
                s.push_str(" / ");
                push_u32(s, f.total_rows);
            }
            CachedQuery::Normalize(sp) => {
                push_u32(s, sp.player_rows);
                s.push_str(" Players -> ");
                push_u32(s, sp.attr_rows);
                s.push_str(" Attrs (1:");
                push_u32(s, sp.snapshots_per_player);
                s.push(')');
            }
            CachedQuery::Join(j, _) => {
                s.push_str("Matched ");
                push_u32(s, j.matched_rows);
                s.push_str(" · Dropped ");
                push_u32(s, j.unmatched_left);
            }
            CachedQuery::Fanout(f) => {
                s.push_str("Rows ");
                push_u32(s, f.base_rows);
                s.push_str(" -> ");
                push_u32(s, f.output_rows);
                s.push_str(" (");
                push_u32(s, f.dup_factor);
                s.push_str("x dup)");
            }
            _ => {}
        }
    }

    fn format_cached_3(cached: &CachedQuery, params: &SceneParams, s: &mut String) {
        match cached {
            CachedQuery::GroupBars(t) => {
                let top = t.first().map_or(0, |r| r.total_goals);
                push_u32(s, t.len() as u32);
                s.push_str(" teams · leader ");
                push_u32(s, top);
                s.push_str(" goals");
            }
            CachedQuery::Terrain(m) => {
                push_u32(s, m.team_names.len() as u32);
                s.push_str("x8 grid · peak ");
                push_u32(s, u32::from(m.max_goals));
                s.push_str(" goals");
            }
            CachedQuery::PointsRace(r) => {
                let (si, _, _) = scenes_b::active_race_state(params.season_idx, params.time_sec);
                let lead = r[si].first().map_or(0, |x| x.points);
                s.push_str(SEASONS[si]);
                s.push_str(" · leader ");
                push_u32(s, u32::from(lead));
                s.push_str(" pts");
            }
            _ => {}
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(48);
        Self::format_cached_1(&self.cached, &self.params, &mut s);
        Self::format_cached_2(&self.cached, &mut s);
        Self::format_cached_3(&self.cached, &self.params, &mut s);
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

    fn dispatch_scene_1(cached: &CachedQuery, params: &SceneParams, batch: &mut SceneBatch) {
        match cached {
            CachedQuery::Globe(c) => scenes_a::build_globe_leagues(c, params, batch),
            CachedQuery::TwoEngines(pair) => {
                scenes_a::build_two_engines(&pair.0, &pair.1, params, batch);
            }
            CachedQuery::Schema(sc) => scenes_a::build_schema_graph(sc, params, batch),
            CachedQuery::Parquet(cols) => scenes_a::build_parquet_columns(cols, params, batch),
            _ => {}
        }
    }

    fn dispatch_scene_2(cached: &CachedQuery, params: &SceneParams, batch: &mut SceneBatch) {
        match cached {
            CachedQuery::WhereFilter(st, samp) => {
                scenes_a::build_where_filter_cloud(st, samp, params, batch);
            }
            CachedQuery::Normalize(sp) => scenes_a::build_normalize_explode(sp, params, batch),
            CachedQuery::Join(j, n_teams) => {
                scenes_b::build_join_particles(j, *n_teams, params, batch);
            }
            CachedQuery::Fanout(f) => scenes_b::build_fanout_check(f, params, batch),
            _ => {}
        }
    }

    fn dispatch_scene_3(cached: &CachedQuery, params: &SceneParams, batch: &mut SceneBatch) {
        match cached {
            CachedQuery::GroupBars(t) => scenes_b::build_group_bars(t, params, batch),
            CachedQuery::Terrain(m) => scenes_b::build_season_team_terrain(m, params, batch),
            CachedQuery::PointsRace(r) => scenes_b::build_points_race(r, params, batch),
            _ => {}
        }
    }

    /// Populate and return `(camera, scene_batch)` for WebGL2 rendering using cached query data.
    pub fn prepare_scene(&mut self) -> (&Camera3D, &SceneBatch) {
        self.sync_cache();
        self.batch.clear();
        Self::dispatch_scene_1(&self.cached, &self.params, &mut self.batch);
        Self::dispatch_scene_2(&self.cached, &self.params, &mut self.batch);
        Self::dispatch_scene_3(&self.cached, &self.params, &mut self.batch);
        (&self.camera, &self.batch)
    }
}

/// Extract optional `?manual_step=1` override from query string.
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
pub fn parse_sim_query(search: &str) -> Option<DdsC1Preset> {
    for pair in search.trim_start_matches('?').split('&') {
        if let Some(("sim", val)) = pair.split_once('=') {
            return DdsC1Preset::from_attr(val);
        }
    }
    None
}

/// Generate the 2-line ES module boot script (`dds_c1_boot.js`, zero hand-written JS).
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

    fn assert_batch_finite_and_bounded(batch: &SceneBatch, slug: &str) {
        for buf in [
            &batch.solid_tris,
            &batch.glass_tris,
            &batch.lines,
            &batch.points,
        ] {
            assert_eq!(buf.len() % VERTEX_FLOATS, 0, "{slug} unaligned vertex buf");
            for base in (0..buf.len()).step_by(VERTEX_FLOATS) {
                let chunk = &buf[base..base + VERTEX_FLOATS];
                for &v in chunk {
                    assert!(v.is_finite(), "{slug} emitted non-finite vertex float");
                }
                for &coord in &chunk[0..3] {
                    assert!(
                        coord.abs() < 25.0,
                        "{slug} vertex {coord} out of studio frustum bounds"
                    );
                }
            }
        }
    }

    #[test]
    fn all_11_presets_parse_render_and_report_invariants() {
        assert_eq!(ALL_PRESETS.len(), 11);
        for preset in ALL_PRESETS {
            let slug = preset.slug();
            assert_eq!(DdsC1Preset::from_attr(slug), Some(preset));
            let snake = slug.replace('-', "_");
            assert_eq!(DdsC1Preset::from_attr(&snake), Some(preset));
            assert_ne!(preset.aria_label(), "");

            let mut ctrl = DdsC1Controller::new(preset, false);
            assert_eq!(ctrl.preset(), preset);
            assert!(ctrl.is_playing());
            assert!(!ctrl.is_reduced_motion());
            ctrl.step_to(3.2);
            let (_cam, batch) = ctrl.prepare_scene();
            let verts = batch.total_vertices();
            assert!(verts > 150, "{slug} emitted too few vertices: {verts}");
            assert_batch_finite_and_bounded(batch, slug);
            assert_ne!(ctrl.invariant_readout(), "");
            assert!(ctrl.metric_readout().contains("seed=1208"));
        }
        assert_eq!(DdsC1Preset::from_attr("unknown"), None);
    }

    #[test]
    fn controller_lifecycle_params_embed_and_boot_js() {
        let mut ctrl = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, true);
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
        assert!(!ctrl.should_update_readout(f64::NAN));
        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(100.0));
        assert!(ctrl.should_update_readout(300.0));

        // Exercise scenario cycling + scenario=0 clean reset of stale scenario=2 state.
        for _ in 0..4 {
            ctrl.cycle_scenario();
            assert_ne!(ctrl.scenario_label(), "");
        }
        ctrl.apply_params("scenario=2");
        assert_eq!(ctrl.params.league_id, 5);
        assert_eq!(ctrl.params.dup_factor, 4);
        assert_eq!(ctrl.params.dropped_teams, 6);
        ctrl.apply_params("scenario=0");
        assert_eq!(ctrl.params.league_id, 1);
        assert_eq!(ctrl.params.season_idx, 4);
        assert_eq!(ctrl.params.dup_factor, 3);
        assert_eq!(ctrl.params.dropped_teams, 4);
        assert!(!ctrl.params.query_all_cols);

        // Verify every numeric and discrete override mutates its target field accurately.
        ctrl.apply_params("league=11");
        assert_eq!(ctrl.scenario_label(), "Focus · SUI");
        ctrl.apply_params("league=FRA");
        assert_eq!(ctrl.scenario_label(), "Focus · FRA");
        ctrl.apply_params(
            "preset=c1-two-engines&speed=1.5&bar_scale=0.8&plane_sweep=0.5&explode=0.7&\
             dup_plates=5&merge=0.6&height=0.9&league=GER&season=256&dropped_teams=3&\
             query=all&step=2&seed=1209",
        );
        assert_eq!(ctrl.preset(), DdsC1Preset::TwoEngines);
        assert_eq!(ctrl.aria_label(), DdsC1Preset::TwoEngines.aria_label());
        assert!((ctrl.speed - 1.5).abs() < 1e-5);
        assert!((ctrl.params.bar_scale.unwrap() - 0.8).abs() < 1e-5);
        assert!((ctrl.params.plane_sweep.unwrap() - 0.5).abs() < 1e-5);
        assert!((ctrl.params.explode.unwrap() - 0.7).abs() < 1e-5);
        assert_eq!(ctrl.params.dup_factor, 5);
        assert!((ctrl.params.merge.unwrap() - 0.6).abs() < 1e-5);
        assert!((ctrl.params.height.unwrap() - 0.9).abs() < 1e-5);
        assert_eq!(ctrl.params.league_id, 5);
        assert_eq!(ctrl.params.season_idx, 7); // 256 clamped before cast, never wraps to 0
        assert_eq!(ctrl.params.dropped_teams, 3);
        assert!(ctrl.params.query_all_cols);
        assert_eq!(ctrl.db.seed, 1209);

        // Verify custom camera overrides are absolute, idempotent, and survive subsequent step_to calls.
        let base_cam = ctrl.preset().default_camera();
        ctrl.apply_params("orbit_deg=45");
        assert!((ctrl.camera.yaw - (base_cam.yaw + 45.0_f32.to_radians())).abs() < 1e-4);
        ctrl.apply_params("yaw=0.1&pitch=0.05&zoom=1.1&zoom=0");
        let cam_yaw = ctrl.camera.yaw;
        let cam_pitch = ctrl.camera.pitch;
        let cam_dist = ctrl.camera.distance;
        assert!((cam_yaw - (base_cam.yaw + 0.1)).abs() < 1e-5);
        assert!((cam_pitch - (base_cam.pitch + 0.05)).abs() < 1e-5);
        // Re-sending the exact same setParams spec must be idempotent (zero drift).
        ctrl.apply_params("yaw=0.1&pitch=0.05&zoom=1.1");
        assert!((ctrl.camera.yaw - cam_yaw).abs() < 1e-6);
        assert!((ctrl.camera.pitch - cam_pitch).abs() < 1e-6);
        assert!((ctrl.camera.distance - cam_dist).abs() < 1e-6);
        ctrl.apply_params("t=2.0");
        assert!((ctrl.camera.yaw - cam_yaw).abs() < 1e-6);
        assert!((ctrl.camera.pitch - cam_pitch).abs() < 1e-6);
        assert!((ctrl.camera.distance - cam_dist).abs() < 1e-6);

        // Cover dup_factor explicit override & malformed inputs.
        ctrl.apply_params(
            "dup_factor=4&badpair&speed=+2.0&yaw=-0.1&speed=bad&season=&preset=unknown&\
             dup_factor=bad&dropped_teams=bad&seed=bad&unknown=1",
        );
        assert_eq!(ctrl.params.dup_factor, 4);
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
        assert_eq!(ctrl.steps_text(), "0");
        assert!((ctrl.speed - 1.0).abs() < 1e-6);
    }

    #[test]
    fn step_deterministic_preserves_camera_override_and_matches_step_to() {
        let mut stepped = DdsC1Controller::new(DdsC1Preset::TwoEngines, false);
        let mut jumped = DdsC1Controller::new(DdsC1Preset::TwoEngines, false);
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
    }

    #[test]
    fn camera_zoom_and_pitch_overrides_are_order_independent_with_step_to() {
        let mut a = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        let mut b = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);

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
        let mut ctrl = DdsC1Controller::new(DdsC1Preset::GroupBars, false);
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

        // Switching preset via setParams then calling reset() preserves the active preset while
        // restoring its default camera, scenario, time, speed, and parameters.
        ctrl.apply_params("preset=c1-points-race&league=GER&t=4.0&speed=2.0");
        ctrl.cycle_scenario();
        ctrl.reset();
        assert_eq!(ctrl.preset(), DdsC1Preset::PointsRace);
        assert_eq!(ctrl.steps(), 0);
        assert_eq!(ctrl.scenario_idx, 0);
        assert_eq!(ctrl.params.league_id, 1);
        assert!((ctrl.speed - 1.0).abs() < 1e-6);
        assert_eq!(ctrl.scenario_label(), "ENG · England");
    }

    #[test]
    fn set_zoom_clamps_to_camera3d_bounds_without_wheel_snap() {
        let mut ctrl = DdsC1Controller::new(DdsC1Preset::SeasonTeamTerrain, false);
        ctrl.apply_params("zoom=4");
        assert!((ctrl.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);
        assert!(ctrl.camera.distance >= CAMERA_MIN_DISTANCE);
        assert!(ctrl.camera.distance <= CAMERA_MAX_DISTANCE);

        // Next wheel zoom in must step smoothly from 28.0 without snapping.
        ctrl.zoom_camera(1.0 / 1.10);
        assert!((ctrl.camera.distance - (CAMERA_MAX_DISTANCE / 1.10)).abs() < 1e-4);

        // Lower bound check on closest preset.
        let mut close = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        close.apply_params("zoom=0.25");
        assert!((close.camera.distance - CAMERA_MIN_DISTANCE).abs() < 1e-5);
    }

    #[test]
    fn scenario_labels_match_non_league_presets() {
        let mut globe = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        assert_eq!(globe.scenario_label(), "Focus · ENG");
        globe.cycle_scenario();
        assert_eq!(globe.scenario_label(), "Focus · ESP");

        let mut schema = DdsC1Controller::new(DdsC1Preset::SchemaGraph, false);
        for label in SCHEMA_SCENARIO_LABELS {
            assert_eq!(schema.scenario_label(), label);
            schema.cycle_scenario();
        }
        assert_eq!(schema.scenario_label(), "Hub · Match");
        for (idx, label) in SCHEMA_SCENARIO_LABELS.iter().enumerate() {
            schema.apply_params(&format!("scenario={idx}"));
            assert_eq!(schema.scenario_label(), *label);
        }

        let mut parquet = DdsC1Controller::new(DdsC1Preset::ParquetColumns, false);
        assert_eq!(parquet.scenario_label(), "Scan · 3 Projected");
        assert!(parquet.invariant_readout().starts_with("Est. read "));
        parquet.cycle_scenario();
        assert_eq!(parquet.scenario_label(), "Scan · All 10 Cols");
        assert!(parquet.invariant_readout().starts_with("Est. read "));

        let mut where_c = DdsC1Controller::new(DdsC1Preset::WhereFilterCloud, false);
        assert_eq!(where_c.scenario_label(), "Season · 2012/2013");
        where_c.cycle_scenario();
        assert_eq!(where_c.scenario_label(), "Season · 2013/2014");

        let mut norm = DdsC1Controller::new(DdsC1Preset::NormalizeExplode, false);
        assert_eq!(norm.scenario_label(), "Strata · All 3");
        norm.cycle_scenario();
        assert_eq!(norm.scenario_label(), "Focus · Snap 2/3");
        norm.cycle_scenario();
        assert_eq!(norm.scenario_label(), "Focus · Snap 3/3");
        norm.cycle_scenario();
        assert_eq!(norm.scenario_label(), "Focus · Snap 1/3");
    }

    #[test]
    fn scenario_labels_match_league_filtered_presets() {
        for preset in [
            DdsC1Preset::TwoEngines,
            DdsC1Preset::JoinParticles,
            DdsC1Preset::FanoutCheck,
            DdsC1Preset::GroupBars,
            DdsC1Preset::SeasonTeamTerrain,
            DdsC1Preset::PointsRace,
        ] {
            let mut ctrl = DdsC1Controller::new(preset, false);
            assert_eq!(ctrl.scenario_label(), "ENG · England");
            ctrl.cycle_scenario();
            assert_eq!(ctrl.scenario_label(), "ESP · Spain");
            ctrl.apply_params("league=11");
            assert_eq!(ctrl.scenario_label(), "SUI · Switzerland");
        }

        let mut globe = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        let mut league_ctrl = DdsC1Controller::new(DdsC1Preset::TwoEngines, false);
        for spec in &LEAGUE_SPECS {
            let expected_globe = format!("Focus · {}", spec.code);
            let expected_league = format!("{} · {}", spec.code, spec.country);
            for param in [
                format!("league={}", spec.id),
                format!("league={}", spec.code),
            ] {
                globe.apply_params(&param);
                assert_eq!(globe.scenario_label(), expected_globe, "globe {param}");
                league_ctrl.apply_params(&param);
                let label = league_ctrl.scenario_label();
                assert!(
                    label.starts_with(spec.code),
                    "league {param}: {label} does not start with {}",
                    spec.code
                );
                assert_eq!(label, expected_league, "league {param}");
            }
        }
        assert_eq!(DdsC1Controller::league_label(0), "ENG · England");
        assert_eq!(DdsC1Controller::globe_focus_label(99), "Focus · ENG");
    }

    #[test]
    fn two_engines_parity_readout_counts_actual_matching_seasons() {
        let mut ctrl = DdsC1Controller::new(DdsC1Preset::TwoEngines, false);
        assert_eq!(ctrl.invariant_readout(), "Scan vs Sort-Group: 8/8 seasons");

        let sql = ctrl.db.goals_per_season_sql(1);
        let mut py = ctrl.db.goals_per_season_python(1);

        // Mutate a single season in one engine and verify partial parity reports 7/8 (not 0/8).
        py[3].total_goals += 1;
        ctrl.cached = CachedQuery::TwoEngines(Box::new((sql.clone(), py.clone())));
        assert_eq!(ctrl.invariant_readout(), "Scan vs Sort-Group: 7/8 seasons");

        // Mutate all remaining seasons and verify 0/8.
        for row in &mut py {
            row.home_goals += 1;
        }
        ctrl.cached = CachedQuery::TwoEngines(Box::new((sql, py)));
        assert_eq!(ctrl.invariant_readout(), "Scan vs Sort-Group: 0/8 seasons");
    }

    #[test]
    fn switching_preset_resets_scenario_and_focus_state() {
        let mut ctrl = DdsC1Controller::new(DdsC1Preset::SchemaGraph, false);
        for _ in 0..5 {
            ctrl.cycle_scenario();
        }
        assert_eq!(ctrl.scenario_idx, 5);
        assert_eq!(ctrl.params.highlight_idx, 5);
        assert!(ctrl.params.query_all_cols);
        assert_eq!(ctrl.scenario_label(), "Node · League");

        // Switching to NormalizeExplode must reset scenario/highlight/query state cleanly.
        ctrl.apply_params("preset=c1-normalize-explode");
        assert_eq!(ctrl.preset(), DdsC1Preset::NormalizeExplode);
        assert_eq!(ctrl.scenario_idx, 0);
        assert_eq!(ctrl.params.highlight_idx, 0);
        assert!(!ctrl.params.query_all_cols);
        assert_eq!(ctrl.scenario_label(), "Strata · All 3");

        // Cycling on NormalizeExplode then switching to ParquetColumns / WhereFilterCloud resets too.
        ctrl.cycle_scenario();
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "Focus · Snap 3/3");

        ctrl.apply_params("preset=c1-parquet-columns");
        assert_eq!(ctrl.scenario_idx, 0);
        assert_eq!(ctrl.params.highlight_idx, 0);
        assert!(!ctrl.params.query_all_cols);
        assert_eq!(ctrl.scenario_label(), "Scan · 3 Projected");

        ctrl.apply_params("preset=c1-where-filter-cloud");
        assert_eq!(ctrl.scenario_idx, 0);
        assert_eq!(ctrl.scenario_label(), "Season · 2012/2013");
    }

    #[test]
    fn apply_params_preset_is_order_independent_and_step_to_uses_absolute_time() {
        let mut preset_first = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        let mut league_first = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        preset_first.apply_params("preset=c1-points-race&league=GER&speed=2.0");
        league_first.apply_params("league=GER&preset=c1-points-race&speed=2.0");

        assert_eq!(preset_first.preset(), DdsC1Preset::PointsRace);
        assert_eq!(league_first.preset(), DdsC1Preset::PointsRace);
        assert_eq!(preset_first.params.league_id, 5);
        assert_eq!(league_first.params.league_id, 5);
        assert_eq!(preset_first.scenario_label(), league_first.scenario_label());
        assert_eq!(
            preset_first.invariant_readout(),
            league_first.invariant_readout()
        );

        // step_to(2.0) jumps directly to absolute time 2.0s and records canonical 60 Hz index 120
        // regardless of speed=2.0, whereas step_deterministic increments steps by 1 per call while
        // advancing time_sec by dt * speed (so 60 calls reach t=2.00s with steps == 60).
        preset_first.step_to(2.0);
        assert_eq!(preset_first.steps(), 120);
        assert!((preset_first.params.time_sec - 2.0).abs() < 1e-6);
        assert!(preset_first.metric_readout().starts_with("t=2.00s"));

        for _ in 0..60 {
            league_first.step_deterministic(1.0 / 60.0);
        }
        assert_eq!(league_first.steps(), 60);
        assert!((league_first.params.time_sec - 2.0).abs() < 1e-4);
        assert!(league_first.metric_readout().starts_with("t=2.00s"));

        // >45 fractional zeros must neither corrupt integer digits nor allow a second decimal point.
        let long_frac = format!("1.{}5", "0".repeat(50));
        let double_dot = format!("1.{}.5", "0".repeat(50));
        assert_eq!(parse_f32_simple(&long_frac), Some(1.0));
        assert_eq!(parse_f32_simple(&double_dot), None);
    }

    #[test]
    fn embed_bridge_selection_and_boot_js() {
        assert_eq!(select_bridge_canvas_index(&[]), None);
        assert_eq!(select_bridge_canvas_index(&[false, false]), Some(0));
        assert_eq!(select_bridge_canvas_index(&[false, true, false]), Some(1));
        assert_eq!(select_bridge_canvas_index(&[true, true]), Some(0));

        assert_eq!(
            parse_embed_flags("?embed=1&chrome=0&alpha=1&other"),
            (true, true, true)
        );
        assert_eq!(parse_embed_flags("?foo=bar"), (false, false, false));
        assert!(parse_manual_step_query("?embed=1&manual_step=1"));
        assert!(!parse_manual_step_query("?embed=1"));
        assert!(!parse_manual_step_query("?embed=1&chrome=0&alpha=1"));
        assert_eq!(
            parse_sim_query("?embed=1&sim=c1-points-race"),
            Some(DdsC1Preset::PointsRace)
        );
        assert_eq!(parse_sim_query("?embed=1"), None);

        assert_eq!(
            boot_js("dds_c1_web.js").unwrap(),
            "import init from \"./dds_c1_web.js\";\nvoid init();\n"
        );
        assert_eq!(
            boot_js("dds_c1_web.mjs").unwrap(),
            "import init from \"./dds_c1_web.mjs\";\nvoid init();\n"
        );
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("../evil.js").is_err());
    }

    #[test]
    fn wheel_zoom_factor_requires_modifier_and_guards_non_finite_deltas() {
        assert_eq!(wheel_zoom_factor(120.0, false), None);
        assert_eq!(wheel_zoom_factor(-120.0, false), None);
        assert_eq!(wheel_zoom_factor(0.0, true), None);
        assert_eq!(wheel_zoom_factor(-0.0, true), None);
        assert_eq!(wheel_zoom_factor(f64::NAN, true), None);
        assert_eq!(wheel_zoom_factor(f64::INFINITY, true), None);
        assert_eq!(wheel_zoom_factor(f64::NEG_INFINITY, true), None);
        assert_eq!(wheel_zoom_factor(10.0, true), Some(1.10));
        assert_eq!(wheel_zoom_factor(-10.0, true), Some(1.0 / 1.10));
    }

    #[test]
    fn reduced_motion_restores_playback_only_when_previously_playing() {
        // Playing -> reduced=true -> reduced=false auto-resumes.
        let mut playing = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        assert!(playing.is_playing());
        playing.set_reduced_motion(true);
        assert!(playing.is_reduced_motion());
        assert!(!playing.is_playing());
        playing.set_reduced_motion(false);
        assert!(!playing.is_reduced_motion());
        assert!(playing.is_playing());

        // Paused -> reduced=true -> reduced=false stays paused.
        let mut paused = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        paused.pause();
        assert!(!paused.is_playing());
        paused.set_reduced_motion(true);
        assert!(paused.is_reduced_motion());
        assert!(!paused.is_playing());
        paused.set_reduced_motion(false);
        assert!(!paused.is_reduced_motion());
        assert!(!paused.is_playing());

        // Explicit pause while reduced clears deferred resume.
        let mut explicit_pause = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        explicit_pause.set_reduced_motion(true);
        explicit_pause.pause();
        explicit_pause.set_reduced_motion(false);
        assert!(!explicit_pause.is_playing());

        // Mounted under reduced motion -> reduced=false resumes playback.
        let mut mounted_reduced = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, true);
        assert_eq!(
            mounted_reduced.aria_label(),
            DdsC1Preset::GlobeLeagues.aria_label()
        );
        assert!(!mounted_reduced.is_playing());
        mounted_reduced.set_reduced_motion(false);
        assert!(mounted_reduced.is_playing());
    }

    #[test]
    fn latest_entry_intersecting_uses_final_batch_state() {
        assert_eq!(latest_entry_intersecting(&[]), None);
        assert_eq!(latest_entry_intersecting(&[true, false]), Some(false));
        assert_eq!(latest_entry_intersecting(&[false, true]), Some(true));
        assert_eq!(latest_entry_intersecting(&[true]), Some(true));
        assert_eq!(latest_entry_intersecting(&[false]), Some(false));
    }

    #[test]
    fn malformed_scenario_ignored_and_scientific_notation_parsed() {
        let mut ctrl = DdsC1Controller::new(DdsC1Preset::GlobeLeagues, false);
        ctrl.apply_params("scenario=2");
        assert_eq!(ctrl.params.league_id, 5);
        assert_eq!(ctrl.params.season_idx, 3);
        assert_eq!(ctrl.params.dup_factor, 4);
        assert_eq!(ctrl.params.dropped_teams, 6);
        assert!(!ctrl.params.query_all_cols);
        assert_eq!(ctrl.params.highlight_idx, 2);

        // Malformed or empty scenario and league values must leave all params untouched.
        ctrl.apply_params("scenario=bad");
        ctrl.apply_params("scenario=");
        ctrl.apply_params("scenario=-1");
        ctrl.apply_params("league=bad");
        ctrl.apply_params("league=");
        assert_eq!(ctrl.params.league_id, 5);
        assert_eq!(ctrl.params.season_idx, 3);
        assert_eq!(ctrl.params.dup_factor, 4);
        assert_eq!(ctrl.params.dropped_teams, 6);
        assert!(!ctrl.params.query_all_cols);
        assert_eq!(ctrl.params.highlight_idx, 2);

        // Scientific notation (e.g. JS-formatted tiny floats) must parse cleanly.
        let base_cam = ctrl.preset().default_camera();
        ctrl.apply_params("yaw=1e-7&speed=2.5E+0&zoom=1e0");
        assert!((ctrl.camera.yaw - (base_cam.yaw + 1e-7)).abs() < 1e-9);
        assert!((ctrl.speed - 2.5).abs() < 1e-5);
        assert!((ctrl.camera.distance - base_cam.distance).abs() < 1e-5);

        // Non-finite, overflow, and malformed exponent float strings must be rejected.
        ctrl.apply_params("yaw=NaN&yaw=inf&yaw=-inf&yaw=1e99&yaw=1e&yaw=1ebad");
        assert!((ctrl.camera.yaw - (base_cam.yaw + 1e-7)).abs() < 1e-9);
    }
}
