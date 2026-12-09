//! `dds-c5-web` — 11 bespoke WebGL2 WASM simulations for Databricks Data Science Course 5
//! (*SQL Production Pipelines & Window Analytics* / `dds-c5-sql-production-pipelines`:
//! recursive CTE Elo, check towers, SQL K-grid, floor cut, rank ribbons, and 7-view DAG).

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
    count_k_grid_parity, is_sql_shortlist, sql_check_towers, sql_date_slot_entries, sql_k_grid,
    sql_mvp_scores, sql_params_sweep_grid, sql_recursive_cte_layers, sql_view_dag_counts,
    C5CacheKey, C5QueryCache, SqlKGridResult, HA_GRID, K_GRID,
};
pub use scenes_a::SceneParams;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c5_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 5 WebGL2 simulation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC5Preset {
    UpdateRuleLayers,
    OrderDateSlots,
    RecursiveCteUnroll,
    CheckTowers,
    SqlKGrid,
    ScoreFloorCut,
    TeamEloColors,
    SqlParamsSweep,
    RankRibbons,
    ScoreBreakdownStacks,
    ViewDag,
}

/// Ordered slice of all 11 Course 5 presets.
pub const ALL_PRESETS: [DdsC5Preset; 11] = [
    DdsC5Preset::UpdateRuleLayers,
    DdsC5Preset::OrderDateSlots,
    DdsC5Preset::RecursiveCteUnroll,
    DdsC5Preset::CheckTowers,
    DdsC5Preset::SqlKGrid,
    DdsC5Preset::ScoreFloorCut,
    DdsC5Preset::TeamEloColors,
    DdsC5Preset::SqlParamsSweep,
    DdsC5Preset::RankRibbons,
    DdsC5Preset::ScoreBreakdownStacks,
    DdsC5Preset::ViewDag,
];

fn query_cte7(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.layers = sql_recursive_cte_layers(db, p.league_id, p.season_idx, 20.0, 100.0, 7).0;
}
fn query_date_slots(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.date_slots = sql_date_slot_entries(db, p.league_id, p.season_idx);
}
fn query_cte8(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.layers = sql_recursive_cte_layers(db, p.league_id, p.season_idx, 20.0, 100.0, 8).0;
}
fn query_checks(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.towers = sql_check_towers(db, p.league_id, p.season_idx, p.inject_fail);
}
fn query_k_grid(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.k_grid = sql_k_grid(db, p.league_id, p.season_idx);
}
fn query_mvp_floor(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.mvp_all = sql_mvp_scores(db, p.league_id, p.season_idx, 0.7, 0);
    c.mvp_elig = sql_mvp_scores(db, p.league_id, p.season_idx, 0.7, p.min_starts);
}
fn query_mvp_elig(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.mvp_elig = sql_mvp_scores(db, p.league_id, p.season_idx, 0.7, p.min_starts);
}
fn query_mvp_sweep(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.mvp_sweep = sql_params_sweep_grid(db, p.league_id, p.season_idx);
    c.mvp_elig = sql_mvp_scores(db, p.league_id, p.season_idx, 0.7, p.min_starts);
}
fn query_view_dag(db: &SoccerDb, p: &SceneParams, c: &mut C5QueryCache) {
    c.dag = sql_view_dag_counts(db, p.league_id, p.season_idx, p.min_starts);
}

struct PresetSpec {
    preset: DdsC5Preset,
    slug: &'static str,
    snake: &'static str,
    aria: &'static str,
    cam: [f32; 6],
    orbit: f32,
    query: fn(&SoccerDb, &SceneParams, &mut C5QueryCache),
    build: fn(&C5QueryCache, &SceneParams, &mut SceneBatch),
}

const PRESET_SPECS: [PresetSpec; 11] = [
    PresetSpec {
        preset: DdsC5Preset::UpdateRuleLayers,
        slug: "c5-update-rule-layers",
        snake: "c5_update_rule_layers",
        aria: "3D stacked SQL Elo rating checkpoints across 8 tracked clubs sampled evenly across a season",
        cam: [0.42, 0.34, 8.6, 0.0, 1.35, 0.0],
        orbit: 0.10,
        query: query_cte7,
        build: scenes_a::build_update_rule_layers,
    },
    PresetSpec {
        preset: DdsC5Preset::OrderDateSlots,
        slug: "c5-order-date-slots",
        snake: "c5_order_date_slots",
        aria: "3D date-ordered matchday slots with same-day match ID stacks",
        cam: [0.32, 0.36, 8.6, 0.0, 0.95, 0.0],
        orbit: 0.07,
        query: query_date_slots,
        build: scenes_a::build_order_date_slots,
    },
    PresetSpec {
        preset: DdsC5Preset::RecursiveCteUnroll,
        slug: "c5-recursive-cte-unroll",
        snake: "c5_recursive_cte_unroll",
        aria: "3D unrolled recursive CTE season checkpoints across 8 tracked clubs linking each stratum to the prior checkpoint",
        cam: [0.46, 0.42, 8.8, 0.0, 1.35, 0.0],
        orbit: 0.16,
        query: query_cte8,
        build: scenes_a::build_recursive_cte_unroll,
    },
    PresetSpec {
        preset: DdsC5Preset::CheckTowers,
        slug: "c5-check-towers",
        snake: "c5_check_towers",
        aria: "3D five SQL invariant check towers showing pass and fail guards",
        cam: [0.24, 0.28, 8.4, 0.0, 1.20, 0.0],
        orbit: 0.07,
        query: query_checks,
        build: scenes_a::build_check_towers,
    },
    PresetSpec {
        preset: DdsC5Preset::SqlKGrid,
        slug: "c5-sql-k-grid",
        snake: "c5_sql_k_grid",
        aria: "3D SQL elo_params K-factor error surface with f64 numerical precision-check wireframe",
        cam: [0.60, 0.48, 8.6, 0.0, 1.05, 0.0],
        orbit: 0.16,
        query: query_k_grid,
        build: scenes_a::build_sql_k_grid,
    },
    PresetSpec {
        preset: DdsC5Preset::ScoreFloorCut,
        slug: "c5-score-floor-cut",
        snake: "c5_score_floor_cut",
        aria: "3D player composite scores sliced by a minimum-starts floor plane",
        cam: [0.48, 0.38, 8.6, 0.0, 1.15, 0.0],
        orbit: 0.10,
        query: query_mvp_floor,
        build: scenes_a::build_score_floor_cut,
    },
    PresetSpec {
        preset: DdsC5Preset::TeamEloColors,
        slug: "c5-team-elo-colors",
        snake: "c5_team_elo_colors",
        aria: "3D player MVP scores colored in depth bands by joined team Elo",
        cam: [0.44, 0.34, 8.6, 0.0, 1.15, 0.0],
        orbit: 0.10,
        query: query_mvp_elig,
        build: scenes_b::build_team_elo_colors,
    },
    PresetSpec {
        preset: DdsC5Preset::SqlParamsSweep,
        slug: "c5-sql-params-sweep",
        snake: "c5_sql_params_sweep",
        aria: "3D SQL params CTE winner identity plateau over weight and minimum starts",
        cam: [0.58, 0.52, 9.8, 0.0, 1.15, 0.0],
        orbit: 0.16,
        query: query_mvp_sweep,
        build: scenes_b::build_sql_params_sweep,
    },
    PresetSpec {
        preset: DdsC5Preset::RankRibbons,
        slug: "c5-rank-ribbons",
        snake: "c5_rank_ribbons",
        aria: "3D parallel rating rank and score rank rails connected by crossing ribbons",
        cam: [0.22, 0.36, 8.6, 0.0, 1.15, 0.0],
        orbit: 0.07,
        query: query_mvp_elig,
        build: scenes_b::build_rank_ribbons,
    },
    PresetSpec {
        preset: DdsC5Preset::ScoreBreakdownStacks,
        slug: "c5-score-breakdown-stacks",
        snake: "c5_score_breakdown_stacks",
        aria: "3D stacked score breakdown blocks splitting 0.7 rating and 0.3 win share",
        cam: [0.26, 0.30, 8.6, 0.0, 1.10, 0.0],
        orbit: 0.07,
        query: query_mvp_elig,
        build: scenes_b::build_score_breakdown_stacks,
    },
    PresetSpec {
        preset: DdsC5Preset::ViewDag,
        slug: "c5-view-dag",
        snake: "c5_view_dag",
        aria: "3D seven-view SQL dependency DAG with row-volume scaled monoliths",
        cam: [0.34, 0.42, 9.6, 0.0, 1.15, 0.0],
        orbit: 0.10,
        query: query_view_dag,
        build: scenes_b::build_view_dag,
    },
];

impl DdsC5Preset {
    fn spec(self) -> &'static PresetSpec {
        &PRESET_SPECS[self as usize]
    }

    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.5.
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

/// Unified pure-Rust controller for all 11 Course 5 WebGL2 simulations.
pub struct DdsC5Controller {
    preset: DdsC5Preset,
    db: SoccerDb,
    camera: Camera3D,
    params: SceneParams,
    cache: C5QueryCache,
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

impl DdsC5Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC5Preset, reduced_motion: bool) -> Self {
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
            cache: C5QueryCache::default(),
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

    fn cache_key(&self) -> C5CacheKey {
        C5CacheKey {
            preset_idx: self.preset as u8,
            seed: self.db.seed,
            league_id: self.params.league_id,
            season_idx: self.params.season_idx,
            min_starts: self.params.min_starts,
            inject_fail: self.params.inject_fail,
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
    pub const fn preset(&self) -> DdsC5Preset {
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
        self.params.inject_fail = def.inject_fail;
        self.params.min_starts = def.min_starts;
    }

    /// Cycle interactive learner scenario across leagues and check-tower failure mode.
    pub fn cycle_scenario(&mut self) {
        self.scenario_idx = (self.scenario_idx + 1) % 4;
        let leagues = [1u16, 2, 5, 3];
        self.params.league_id = leagues[usize::from(self.scenario_idx)];
        self.params.inject_fail = self.scenario_idx % 2 == 1;
        self.params.min_starts = 10 + self.scenario_idx * 4;
        self.sync_cache();
        self.flags |= FLAG_DIRTY;
    }

    /// Orbit camera interactively; intentionally sets `FLAG_YAW_OVERRIDE` so manual user
    /// inspection stays fixed rather than fighting ambient auto-orbit until `reset()` or `preset=`.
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
    fn set_progress(&mut self, n: f32) {
        self.params.progress = Some(n.clamp(0.0, 1.0));
    }
    fn set_height(&mut self, n: f32) {
        self.params.height = Some(n.clamp(0.0, 1.5));
    }

    fn set_preset_str(&mut self, val: &str) {
        if let Some(p) = DdsC5Preset::from_attr(val) {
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
    fn set_min_starts_str(&mut self, val: &str) {
        if let Some(m) = parse_u32_simple(val) {
            self.params.min_starts = m.clamp(4, 30) as u8;
        }
    }
    fn set_inject_fail_str(&mut self, val: &str) {
        self.params.inject_fail = val == "1" || val == "true";
    }
    fn set_seed_str(&mut self, val: &str) {
        if let Some(s) = parse_u32_simple(val) {
            self.db = SoccerDb::generate(u64::from(s));
        }
    }

    fn apply_numeric_override(&mut self, key: &str, val: &str) {
        type NumSetter = fn(&mut DdsC5Controller, f32);
        const TABLE: &[(&str, NumSetter)] = &[
            ("speed", DdsC5Controller::set_speed),
            ("t", DdsC5Controller::set_time),
            ("time", DdsC5Controller::set_time),
            ("orbit_deg", DdsC5Controller::set_orbit_deg),
            ("yaw", DdsC5Controller::set_yaw),
            ("pitch", DdsC5Controller::set_pitch),
            ("zoom", DdsC5Controller::set_zoom),
            ("progress", DdsC5Controller::set_progress),
            ("phase", DdsC5Controller::set_progress),
            ("height", DdsC5Controller::set_height),
        ];
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        if let Some((_, f)) = TABLE.iter().find(|(k, _)| *k == key) {
            f(self, num);
        }
    }

    fn apply_discrete_override(&mut self, key: &str, val: &str) {
        type StrSetter = fn(&mut DdsC5Controller, &str);
        const TABLE: &[(&str, StrSetter)] = &[
            ("scenario", DdsC5Controller::set_scenario_str),
            ("step", DdsC5Controller::set_step_str),
            ("league", DdsC5Controller::set_league_str),
            ("season", DdsC5Controller::set_season_str),
            ("season_idx", DdsC5Controller::set_season_str),
            ("min_starts", DdsC5Controller::set_min_starts_str),
            ("inject_fail", DdsC5Controller::set_inject_fail_str),
            ("seed", DdsC5Controller::set_seed_str),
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
    /// all remaining overrides in pass 3, so `league=GER&preset=c5-view-dag`,
    /// `min_starts=20&scenario=1`, and their reversed forms yield identical state.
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

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(48);
        match self.preset {
            DdsC5Preset::UpdateRuleLayers
            | DdsC5Preset::OrderDateSlots
            | DdsC5Preset::RecursiveCteUnroll => {
                s.push_str(SEASONS[usize::from(self.params.season_idx.min(7))]);
                s.push_str(" · CTE order=(date,id)");
            }
            DdsC5Preset::CheckTowers => {
                let ok = self.cache.towers.iter().filter(|c| c.passed).count() as u32;
                push_u32(&mut s, ok);
                s.push_str(" / 5 SQL checks pass");
            }
            DdsC5Preset::SqlKGrid => {
                let kg = &self.cache.k_grid;
                s.push_str("Parity ");
                push_u32(&mut s, kg.parity_cells);
                s.push_str("/49 · K=");
                push_u32(&mut s, K_GRID[kg.best_k] as u32);
                s.push_str(" · HA=");
                push_u32(&mut s, HA_GRID[kg.best_h] as u32);
            }
            DdsC5Preset::ScoreFloorCut
            | DdsC5Preset::TeamEloColors
            | DdsC5Preset::SqlParamsSweep
            | DdsC5Preset::RankRibbons
            | DdsC5Preset::ScoreBreakdownStacks => {
                push_u32(&mut s, self.cache.mvp_elig.len() as u32);
                s.push_str(" eligible · starts>=");
                push_u32(&mut s, u32::from(self.params.min_starts));
            }
            DdsC5Preset::ViewDag => {
                let c = self.cache.dag;
                s.push_str("7 views · ");
                push_u32(&mut s, c[1]);
                s.push_str(" -> ");
                push_u32(&mut s, c[6]);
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
    /// Under `prefers-reduced-motion`, defaults unset `progress`/`height` to `1.0` so static
    /// frames show the completed analytical state rather than a partially built animation.
    pub fn prepare_scene(&mut self) -> (&Camera3D, &SceneBatch) {
        self.sync_cache();
        self.batch.clear();
        let mut effective = self.params.clone();
        if self.is_reduced_motion() {
            effective.progress.get_or_insert(1.0);
            effective.height.get_or_insert(1.0);
        }
        (self.preset.spec().build)(&self.cache, &effective, &mut self.batch);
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
pub fn parse_sim_query(search: &str) -> Option<DdsC5Preset> {
    for pair in search.trim_start_matches('?').split('&') {
        if let Some(("sim", val)) = pair.split_once('=') {
            return DdsC5Preset::from_attr(val);
        }
    }
    None
}

/// Generate the 2-line ES module boot script (`dds_c5_boot.js`, zero hand-written JS).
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
    fn all_11_c5_presets_parse_render_and_report_invariants() {
        assert_eq!(ALL_PRESETS.len(), 11);
        for preset in ALL_PRESETS {
            let slug = preset.slug();
            assert_eq!(DdsC5Preset::from_attr(slug), Some(preset));
            let snake = slug.replace('-', "_");
            assert_eq!(DdsC5Preset::from_attr(&snake), Some(preset));
            assert!(!preset.aria_label().is_empty());

            let mut ctrl = DdsC5Controller::new(preset, false);
            assert_eq!(ctrl.preset(), preset);
            assert!(ctrl.is_playing());
            assert!(!ctrl.is_reduced_motion());
            ctrl.step_to(3.2);
            let rebuilds_before = ctrl.cache_rebuilds();
            let (_cam, batch) = ctrl.prepare_scene();
            assert!(
                batch.total_vertices() > 150,
                "{slug} emitted too few vertices: {}",
                batch.total_vertices()
            );
            assert!(batch
                .solid_tris
                .iter()
                .chain(&batch.glass_tris)
                .chain(&batch.lines)
                .chain(&batch.points)
                .all(|v| v.is_finite()));
            ctrl.step_deterministic(1.0 / 60.0);
            let _ = ctrl.prepare_scene();
            assert_eq!(ctrl.cache_rebuilds(), rebuilds_before);
            assert!(!ctrl.invariant_readout().is_empty());
            assert!(ctrl.metric_readout().contains("seed=1208"));
        }
        // Also exercise failed check tower visual path
        let mut fail_ctrl = DdsC5Controller::new(DdsC5Preset::CheckTowers, false);
        fail_ctrl.apply_params("inject_fail=1");
        let (_c, b) = fail_ctrl.prepare_scene();
        assert!(b.total_vertices() > 150);
        assert_eq!(DdsC5Preset::from_attr("unknown"), None);
    }

    #[test]
    fn c5_controller_lifecycle_params_embed_and_boot_js() {
        let mut ctrl = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, true);
        assert!(ctrl.is_reduced_motion());
        assert!(!ctrl.is_playing());
        ctrl.advance_frame(0.1);
        assert_eq!(ctrl.steps(), 0);
        ctrl.mark_frame_rendered();
        assert!(!ctrl.should_render_frame());
        ctrl.set_reduced_motion(false);
        assert!(ctrl.is_playing());
        assert!(ctrl.should_render_frame());
        ctrl.mark_frame_rendered();
        ctrl.set_reduced_motion(true);
        assert!(!ctrl.is_playing());
        assert!(ctrl.should_render_frame());
        ctrl.pause();
        ctrl.set_reduced_motion(true);
        ctrl.set_reduced_motion(false);
        assert!(!ctrl.is_playing());
        ctrl.play();
        assert!(ctrl.is_playing());
        assert_eq!(
            ctrl.aria_label(),
            DdsC5Preset::UpdateRuleLayers.aria_label()
        );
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

        ctrl.apply_params("preset=nope&season=bad&min_starts=bad&seed=bad&zoom=0");
        ctrl.apply_params("preset=c5-view-dag&progress=0.5&height=1.0&orbit_deg=15&yaw=0.1&pitch=0.05&zoom=1.1&speed=1.5&t=1.2&league=ESP&season=3&min_starts=14&inject_fail=true&scenario=2&step=3&seed=1208&bad&x=+1.5&y=-2.5&z=abc&u=&v=1x&zero=0&badf=.");
        assert_eq!(ctrl.preset(), DdsC5Preset::ViewDag);
        assert_eq!(ctrl.params.progress, Some(0.5));
        assert_eq!(ctrl.params.height, Some(1.0));
        // u32 -> u8 clamp safety (256 must clamp to 7, not wrap to 0)
        ctrl.apply_params("season=256&min_starts=300");
        assert_eq!(ctrl.params.season_idx, 7);
        assert_eq!(ctrl.params.min_starts, 30);
        // scenario=0 restores scenario defaults deterministically
        ctrl.apply_params("scenario=0");
        assert_eq!(ctrl.params.league_id, 1);
        assert!(!ctrl.params.inject_fail);
        assert_eq!(ctrl.params.min_starts, 10);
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
        assert_eq!(DdsC5Controller::league_label(0), "ENG · England");
        assert_eq!(DdsC5Controller::league_label(99), "ENG · England");
        ctrl.reset();
        assert_eq!(ctrl.steps_text(), "0");
    }

    #[test]
    fn c5_parse_embed_bridge_and_boot_js() {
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
            parse_sim_query("?sim=c5-rank-ribbons"),
            Some(DdsC5Preset::RankRibbons)
        );
        assert_eq!(parse_sim_query("?x=1"), None);
        assert_eq!(
            boot_js("dds_c5_web.js").unwrap(),
            "import init from \"./dds_c5_web.js\";\nvoid init();\n"
        );
        assert_eq!(
            boot_js("dds_c5_web.mjs").unwrap(),
            "import init from \"./dds_c5_web.mjs\";\nvoid init();\n"
        );
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("../evil.js").is_err());
    }

    #[test]
    fn camera_zoom_and_pitch_overrides_are_order_independent_with_step_to() {
        let mut a = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);
        let mut b = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);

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

        let yaw_before = a.camera.yaw;
        a.zoom_camera(1.10);
        a.step_deterministic(1.0);
        assert!((a.camera.yaw - yaw_before).abs() > 0.05);
    }

    #[test]
    fn reset_restores_default_seed_and_readouts() {
        let mut ctrl = DdsC5Controller::new(DdsC5Preset::ViewDag, false);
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

        // reset() intentionally preserves the active preset selected via setParams("preset=...").
        ctrl.apply_params("preset=c5-rank-ribbons&league=GER&t=2.5");
        assert_eq!(ctrl.preset(), DdsC5Preset::RankRibbons);
        assert_eq!(ctrl.scenario_label(), "GER · Germany");
        ctrl.reset();
        assert_eq!(ctrl.preset(), DdsC5Preset::RankRibbons);
        assert_eq!(ctrl.scenario_label(), "ENG · England");
        assert_eq!(ctrl.steps(), 0);

        // apply_params processes preset= first for order independence; invalid league= leaves state.
        let mut p1 = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);
        let mut p2 = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);
        p1.apply_params("league=GER&preset=c5-view-dag");
        p2.apply_params("preset=c5-view-dag&league=GER");
        assert_eq!(p1.preset(), p2.preset());
        assert_eq!(p1.scenario_label(), "GER · Germany");
        assert_eq!(p2.scenario_label(), "GER · Germany");
        p1.apply_params("league=bad");
        assert_eq!(p1.scenario_label(), "GER · Germany");
    }

    fn count_line_color(batch: &SceneBatch, col: [f32; 3]) -> usize {
        batch
            .lines
            .as_chunks::<VERTEX_FLOATS>()
            .0
            .iter()
            .filter(|v| {
                (v[6] - col[0]).abs() < 0.03
                    && (v[7] - col[1]).abs() < 0.03
                    && (v[8] - col[2]).abs() < 0.03
            })
            .count()
    }

    #[test]
    fn c5_k_grid_wireframe_colors_all_49_cells_including_far_edges() {
        let mut kg = DdsC5Controller::new(DdsC5Preset::SqlKGrid, false);
        assert!(kg.invariant_readout().starts_with("Parity 49/49"));
        let (_, clean_batch) = kg.prepare_scene();
        assert_eq!(count_line_color(clean_batch, math3d::CORAL), 0);
        assert_eq!(count_line_color(clean_batch, math3d::EMERALD), 168);

        // Mutate interior corner [0][0] -> incident wireframe segments turn CORAL.
        let orig_00 = kg.cache.k_grid.ref_grid[0][0];
        kg.cache.k_grid.ref_grid[0][0] += 0.05;
        kg.cache.k_grid.parity_cells =
            count_k_grid_parity(&kg.cache.k_grid.grid, &kg.cache.k_grid.ref_grid, 1e-4);
        assert!(kg.invariant_readout().starts_with("Parity 48/49"));
        let (_, batch_00) = kg.prepare_scene();
        assert_eq!(count_line_color(batch_00, math3d::CORAL), 4);

        // Restore [0][0] and mutate far corner [6][6] -> far-edge wireframe segments turn CORAL!
        kg.cache.k_grid.ref_grid[0][0] = orig_00;
        kg.cache.k_grid.ref_grid[6][6] += 0.05;
        kg.cache.k_grid.parity_cells =
            count_k_grid_parity(&kg.cache.k_grid.grid, &kg.cache.k_grid.ref_grid, 1e-4);
        assert!(kg.invariant_readout().starts_with("Parity 48/49"));
        let (_, batch_66) = kg.prepare_scene();
        assert_eq!(count_line_color(batch_66, math3d::CORAL), 4);
    }

    #[test]
    fn c5_reduced_motion_and_shortlist_consistency() {
        // Reduced-motion users get the completed analytical state at t=0 (not partial build).
        for preset in [
            DdsC5Preset::UpdateRuleLayers,
            DdsC5Preset::RecursiveCteUnroll,
            DdsC5Preset::CheckTowers,
            DdsC5Preset::ScoreFloorCut,
        ] {
            let mut reduced = DdsC5Controller::new(preset, true);
            let mut full = DdsC5Controller::new(preset, false);
            full.apply_params("progress=1.0&height=1.0");
            let (_, br) = reduced.prepare_scene();
            let (_, bf) = full.prepare_scene();
            assert_eq!(
                br.solid_tris, bf.solid_tris,
                "reduced != full for {preset:?}"
            );
            assert_eq!(
                br.glass_tris, bf.glass_tris,
                "reduced != full for {preset:?}"
            );
        }

        // ScoreBreakdownStacks draws ONLY is_sql_shortlist players (consistent with ViewDag).
        let cache = C5QueryCache {
            mvp_elig: vec![
                // Non-shortlisted #1 (rating_rank == score_rank, gap == 0)
                models::SqlMvpRow {
                    player_api_id: 1,
                    rating_norm: 0.95,
                    win_share: 0.90,
                    starts: 30,
                    team_elo: 1600.0,
                    score: 0.935,
                    rating_rank: 1,
                    score_rank: 1,
                },
                // Shortlisted player (score_rank <= 24 && rating_rank - score_rank >= 2)
                models::SqlMvpRow {
                    player_api_id: 2,
                    rating_norm: 0.60,
                    win_share: 0.85,
                    starts: 26,
                    team_elo: 1580.0,
                    score: 0.675,
                    rating_rank: 10,
                    score_rank: 2,
                },
            ],
            ..C5QueryCache::default()
        };
        let params = SceneParams {
            progress: Some(1.0),
            ..SceneParams::default()
        };
        let mut batch = SceneBatch::new();
        scenes_b::build_score_breakdown_stacks(&cache, &params, &mut batch);
        // Only 1 stack should be drawn -> centered at x = -3.25 (none at x = -1.95).
        let verts = batch.solid_tris.as_chunks::<VERTEX_FLOATS>().0;
        let slot1_verts = verts
            .iter()
            .filter(|v| v[1] > 0.0 && (v[0] - (-1.95)).abs() < 0.35)
            .count();
        assert_eq!(slot1_verts, 0, "non-shortlisted player must not be stacked");
        let slot0_blue_max_y = verts
            .iter()
            .filter(|v| {
                (v[0] - (-3.25)).abs() < 0.40
                    && v[2].abs() < 0.40
                    && (v[6] - math3d::BLUE[0]).abs() < 0.05
                    && (v[8] - math3d::BLUE[2]).abs() < 0.05
            })
            .map(|v| v[1])
            .fold(0.0_f32, f32::max);
        let slot0_amber_max_y = verts
            .iter()
            .filter(|v| {
                (v[0] - (-3.25)).abs() < 0.40
                    && v[2].abs() < 0.40
                    && (v[6] - math3d::AMBER[0]).abs() < 0.05
                    && (v[7] - math3d::AMBER[1]).abs() < 0.05
            })
            .map(|v| v[1])
            .fold(0.0_f32, f32::max);
        // Shortlisted player #2 (rating_norm=0.60, win_share=0.85) exact block heights:
        // h_rat = 0.7 * 0.60 * 2.4 = 1.008; h_win = 0.3 * 0.85 * 2.4 = 0.612; top = h_rat + 0.04 + h_win = 1.660
        assert!((slot0_blue_max_y - 1.008).abs() < 1e-3);
        assert!((slot0_amber_max_y - 1.660).abs() < 1e-3);
    }

    #[test]
    fn c5_studio_grid_always_draws_origin_axes() {
        for (hx, hz, step) in [
            (3.8_f32, 2.4_f32, 0.65_f32),
            (4.6, 2.8, 0.75),
            (4.4, 2.2, 0.7),
        ] {
            let mut gb = SceneBatch::new();
            geom3d::push_studio_grid(&mut gb, 0.0, hx, hz, step);
            let axes: Vec<([f32; 3], [f32; 3])> = gb
                .lines
                .as_chunks::<VERTEX_FLOATS>()
                .0
                .as_chunks::<2>()
                .0
                .iter()
                .filter(|s| {
                    (s[0][6] - math3d::AMBER[0]).abs() < 0.03
                        && (s[0][7] - math3d::AMBER[1]).abs() < 0.03
                        && (s[0][8] - math3d::AMBER[2]).abs() < 0.03
                })
                .map(|s| ([s[0][0], s[0][1], s[0][2]], [s[1][0], s[1][1], s[1][2]]))
                .collect();
            assert_eq!(
                axes.len(),
                2,
                "expected x=0 & z=0 amber axes for {hx}/{step}"
            );
            assert!(axes.iter().any(|(a, b)| a[0] == 0.0 && b[0] == 0.0));
            assert!(axes.iter().any(|(a, b)| a[2] == 0.0 && b[2] == 0.0));
        }
    }

    #[test]
    fn c5_round3_behavioral_and_safety_invariants() {
        // 1. step_deterministic preserves FLAG_YAW_OVERRIDE & matches step_to; reset restores speed.
        let mut a = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);
        let mut b = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);
        a.apply_params("yaw=0.25&speed=4");
        b.apply_params("yaw=0.25");
        let yaw_req = a.camera.yaw;
        a.step_deterministic(0.5);
        b.step_to(2.0);
        assert!((a.camera.yaw - yaw_req).abs() < 1e-6);
        assert!((b.camera.yaw - yaw_req).abs() < 1e-6);
        a.reset();
        assert!((a.speed - 1.0).abs() < 1e-6);

        // 2. set_zoom clamps to CAMERA_MAX_DISTANCE without wheel snap.
        let mut zc = DdsC5Controller::new(DdsC5Preset::SqlParamsSweep, false);
        zc.apply_params("zoom=4");
        assert!((zc.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);
        zc.zoom_camera(1.0);
        assert!((zc.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);

        // 3. CheckTowers genuinely fails zero-sum invariant under inject_fail=1 and emits bokeh points.
        let mut chk = DdsC5Controller::new(DdsC5Preset::CheckTowers, false);
        assert_eq!(chk.invariant_readout(), "5 / 5 SQL checks pass");
        chk.apply_params("inject_fail=1");
        assert_eq!(chk.invariant_readout(), "4 / 5 SQL checks pass");
        let (_, cbatch) = chk.prepare_scene();
        assert!(!cbatch.points.is_empty());

        // 4. build_rank_ribbons handles 0 rows and 1 row without panicking.
        let params = SceneParams::default();
        let mut empty_cache = C5QueryCache::default();
        let mut rbatch = SceneBatch::new();
        scenes_b::build_rank_ribbons(&empty_cache, &params, &mut rbatch);
        assert!(rbatch.total_vertices() > 20);
        empty_cache.mvp_elig.push(models::SqlMvpRow {
            player_api_id: 101,
            rating_norm: 0.7,
            win_share: 0.6,
            starts: 20,
            team_elo: 1550.0,
            score: 0.67,
            rating_rank: 1,
            score_rank: 1,
        });
        rbatch.clear();
        scenes_b::build_rank_ribbons(&empty_cache, &params, &mut rbatch);
        assert!(!rbatch.points.is_empty());

        // 5. season_idx genuinely updates MVP scenes' cached rows.
        let mut mvp = DdsC5Controller::new(DdsC5Preset::ScoreBreakdownStacks, false);
        let s5_top = mvp.cache.mvp_elig[0].score;
        mvp.apply_params("season=0");
        assert_ne!(mvp.cache.mvp_elig[0].score.to_bits(), s5_top.to_bits());

        // 6. Cover low-Elo coral band in TeamEloColors and vertical seam in SqlParamsSweep.
        let mut low_cache = C5QueryCache {
            mvp_elig: vec![models::SqlMvpRow {
                player_api_id: 202,
                rating_norm: 0.4,
                win_share: 0.3,
                starts: 12,
                team_elo: 1380.0,
                score: 0.37,
                rating_rank: 1,
                score_rank: 1,
            }],
            ..C5QueryCache::default()
        };
        low_cache.mvp_sweep.0[0][1] = 1;
        let mut sbatch = SceneBatch::new();
        scenes_b::build_team_elo_colors(&low_cache, &params, &mut sbatch);
        scenes_b::build_sql_params_sweep(&low_cache, &params, &mut sbatch);
        assert!(sbatch.total_vertices() > 150);
    }

    #[test]
    fn c5_extreme_sci_exponent_and_preset_seed_reset() {
        assert_eq!(parse_f32_simple("1e2147483647"), None);
        assert_eq!(parse_f32_simple("0e2147483647"), Some(0.0));
        assert_eq!(parse_f32_simple("1e-2147483647"), Some(0.0));
        let mut ctrl = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);
        ctrl.apply_params("seed=1209&speed=2.5&scenario=2");
        assert_eq!(ctrl.db.seed, 1209);
        ctrl.apply_params("preset=c5-view-dag");
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
        assert!((ctrl.speed - 1.0).abs() < 1e-6);
        assert_eq!(ctrl.scenario_idx, 0);
        ctrl.apply_params("seed=1211&preset=c5-check-towers");
        assert_eq!(ctrl.db.seed, 1211);
        for (i, spec) in PRESET_SPECS.iter().enumerate() {
            assert_eq!(spec.preset as usize, i);
        }
        let mut o1 = DdsC5Controller::new(DdsC5Preset::ScoreFloorCut, false);
        let mut o2 = DdsC5Controller::new(DdsC5Preset::ScoreFloorCut, false);
        o1.apply_params("min_starts=20&scenario=1");
        o2.apply_params("scenario=1&min_starts=20");
        assert_eq!(o1.params.min_starts, 20);
        assert_eq!(o2.params.min_starts, 20);
        let mut sc = DdsC5Controller::new(DdsC5Preset::UpdateRuleLayers, false);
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

    #[test]
    fn c5_rank_ribbons_use_global_rating_rank_on_left_rail() {
        let mut cache = C5QueryCache::default();
        // 60 eligible rows where score_rank=1 has global rating_rank=50 (far down the left rail)
        // and the remaining rows fill global rating_rank=1..60.
        for i in 0..60u16 {
            let score_rank = i + 1;
            let rating_rank = if i == 0 {
                50
            } else if i < 50 {
                i
            } else {
                i + 1
            };
            cache.mvp_elig.push(models::SqlMvpRow {
                player_api_id: u32::from(i + 1),
                rating_norm: 0.7,
                win_share: 0.6,
                starts: 20,
                team_elo: 1550.0,
                score: 0.9 - f32::from(i) * 0.005,
                rating_rank,
                score_rank,
            });
        }
        let mut batch = SceneBatch::new();
        scenes_b::build_rank_ribbons(&cache, &SceneParams::default(), &mut batch);
        let expected_zl = -2.1 + (49.0_f32 / 59.0_f32) * 4.2;
        // Ribbon 0's midpoint control point sits at z = 0.5 * (expected_zl + (-2.1)) with EMERALD color.
        let pts = batch.points.as_chunks::<VERTEX_FLOATS>().0;
        let expected_mid_z = 0.5 * (expected_zl - 2.1);
        assert!((pts[0][2] - expected_mid_z).abs() < 1e-4);
        assert!((pts[0][6] - math3d::EMERALD[0]).abs() < 0.03);
        assert!((pts[0][7] - math3d::EMERALD[1]).abs() < 0.03);
    }
}
