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

use dds_sim_core::{SoccerDb, DEFAULT_SEED, SEASONS};

pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use scenes_a::SceneParams;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c1_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 1 WebGL2 simulation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC1Preset {
    GlobeLeagues,
    TwoEngines,
    SchemaGraph,
    ParquetColumns,
    WhereFilterCloud,
    NormalizeExplode,
    JoinParticles,
    FanoutCheck,
    GroupBars,
    SeasonTeamTerrain,
    PointsRace,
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

impl DdsC1Preset {
    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.1.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::GlobeLeagues => "c1-globe-leagues",
            Self::TwoEngines => "c1-two-engines",
            Self::SchemaGraph => "c1-schema-graph",
            Self::ParquetColumns => "c1-parquet-columns",
            Self::WhereFilterCloud => "c1-where-filter-cloud",
            Self::NormalizeExplode => "c1-normalize-explode",
            Self::JoinParticles => "c1-join-particles",
            Self::FanoutCheck => "c1-fanout-check",
            Self::GroupBars => "c1-group-bars",
            Self::SeasonTeamTerrain => "c1-season-team-terrain",
            Self::PointsRace => "c1-points-race",
        }
    }

    /// Parse `data-sim-preset` (`kebab-case` or `snake_case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "c1-globe-leagues" | "c1_globe_leagues" => Some(Self::GlobeLeagues),
            "c1-two-engines" | "c1_two_engines" => Some(Self::TwoEngines),
            "c1-schema-graph" | "c1_schema_graph" => Some(Self::SchemaGraph),
            "c1-parquet-columns" | "c1_parquet_columns" => Some(Self::ParquetColumns),
            "c1-where-filter-cloud" | "c1_where_filter_cloud" => Some(Self::WhereFilterCloud),
            "c1-normalize-explode" | "c1_normalize_explode" => Some(Self::NormalizeExplode),
            "c1-join-particles" | "c1_join_particles" => Some(Self::JoinParticles),
            "c1-fanout-check" | "c1_fanout_check" => Some(Self::FanoutCheck),
            "c1-group-bars" | "c1_group_bars" => Some(Self::GroupBars),
            "c1-season-team-terrain" | "c1_season_team_terrain" => Some(Self::SeasonTeamTerrain),
            "c1-points-race" | "c1_points_race" => Some(Self::PointsRace),
            _ => None,
        }
    }

    /// Accessible default `aria-label`.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::GlobeLeagues => "3D European globe showing match counts across 11 soccer leagues",
            Self::TwoEngines => {
                "3D side-by-side SQL and Python engines converging on identical goal counts"
            }
            Self::SchemaGraph => {
                "3D force-directed European Soccer 7-table schema centered on Match hub"
            }
            Self::ParquetColumns => {
                "3D Parquet columnar byte slabs showing selective two-column projection"
            }
            Self::WhereFilterCloud => {
                "3D Match row particle cloud swept by a WHERE season predicate plane"
            }
            Self::NormalizeExplode => {
                "3D exploded Player and Player_Attributes layers linked by player_api_id seams"
            }
            Self::JoinParticles => {
                "3D inner join particles fusing matched keys and dropping unmatched rows"
            }
            Self::FanoutCheck => {
                "3D stacked join fan-out plates illustrating silent row multiplication"
            }
            Self::GroupBars => {
                "3D goal particles sorting into team bins to raise stacked aggregate bars"
            }
            Self::SeasonTeamTerrain => {
                "3D team by season goals heightfield terrain showing multi-season ridges"
            }
            Self::PointsRace => {
                "3D animated points leaderboard bar race across 8 European soccer seasons"
            }
        }
    }

    /// Curated studio framing camera per preset.
    #[must_use]
    pub fn default_camera(self) -> Camera3D {
        match self {
            Self::GlobeLeagues => Camera3D::new(-0.42, 0.36, 6.4, Vec3::new(0.0, 0.18, 0.0)),
            Self::TwoEngines => Camera3D::new(0.46, 0.48, 8.2, Vec3::new(0.0, 0.85, 0.0)),
            Self::SchemaGraph => Camera3D::new(0.55, 0.36, 7.2, Vec3::new(0.0, 0.15, 0.0)),
            Self::ParquetColumns => Camera3D::new(0.42, 0.32, 8.8, Vec3::new(0.0, 1.35, 0.25)),
            Self::WhereFilterCloud => Camera3D::new(0.32, 0.24, 8.2, Vec3::new(0.0, 0.45, 0.0)),
            Self::NormalizeExplode => Camera3D::new(0.68, 0.28, 7.6, Vec3::new(0.0, 0.35, -0.55)),
            Self::JoinParticles => Camera3D::new(0.30, 0.54, 8.2, Vec3::new(0.0, 0.45, 0.0)),
            Self::FanoutCheck => Camera3D::new(0.48, 0.32, 8.6, Vec3::new(0.2, 0.85, 0.0)),
            Self::GroupBars => Camera3D::new(0.34, 0.34, 8.8, Vec3::new(0.0, 1.05, 0.0)),
            Self::SeasonTeamTerrain => Camera3D::new(0.66, 0.46, 9.2, Vec3::new(0.0, 0.85, 0.0)),
            Self::PointsRace => Camera3D::new(0.38, 0.44, 8.8, Vec3::new(0.0, 0.35, 0.10)),
        }
    }

    /// Slow ambient orbit speed (radians/sec) during free playback.
    #[must_use]
    pub const fn auto_orbit_rate(self) -> f32 {
        match self {
            Self::GlobeLeagues => 0.16,
            Self::SchemaGraph | Self::SeasonTeamTerrain => 0.18,
            Self::TwoEngines | Self::ParquetColumns | Self::NormalizeExplode => 0.10,
            Self::WhereFilterCloud | Self::JoinParticles | Self::FanoutCheck => 0.08,
            Self::GroupBars | Self::PointsRace => 0.06,
        }
    }
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;

/// Unified pure-Rust controller for all 11 Course 1 WebGL2 simulations.
pub struct DdsC1Controller {
    preset: DdsC1Preset,
    db: SoccerDb,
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

impl DdsC1Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC1Preset, reduced_motion: bool) -> Self {
        let mut flags = FLAG_DIRTY;
        if reduced_motion {
            flags |= FLAG_REDUCED;
        } else {
            flags |= FLAG_PLAYING;
        }
        Self {
            preset,
            db: SoccerDb::generate(DEFAULT_SEED),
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
    pub const fn preset(&self) -> DdsC1Preset {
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

    /// Cycle interactive learner scenario (league, season, or query mode depending on sim).
    pub fn cycle_scenario(&mut self) {
        self.scenario_idx = (self.scenario_idx + 1) % 4;
        let leagues = [1u16, 2, 5, 3];
        self.params.league_id = leagues[usize::from(self.scenario_idx)];
        self.params.season_idx = (7 - self.scenario_idx * 2).min(7);
        self.params.dup_factor = 2 + u32::from(self.scenario_idx);
        self.params.dropped_teams = usize::from(self.scenario_idx) * 2 + 2;
        self.params.query_all_cols = self.scenario_idx % 2 == 1;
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

    /// Deterministic absolute jump to `t_sec` (`SIM-BRIDGE-001` convenience `stepTo(t_sec)`).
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
            "bar_scale" => self.params.bar_scale = Some(num.clamp(0.0, 2.0)),
            "plane_sweep" => self.params.plane_sweep = Some(num.clamp(0.0, 1.0)),
            "explode" | "dup_plates" => self.params.explode = Some(num.clamp(0.0, 1.0)),
            "merge" => self.params.merge = Some(num.clamp(0.0, 1.0)),
            "height" => self.params.height = Some(num.clamp(0.0, 1.5)),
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
                if let Some(p) = DdsC1Preset::from_attr(val) {
                    self.preset = p;
                    self.camera = p.default_camera();
                }
            }
            "scenario" => {
                let target = parse_u32_simple(val).unwrap_or(0) % 4;
                self.scenario_idx = 0;
                for _ in 0..target {
                    self.cycle_scenario();
                }
            }
            "league" => self.params.league_id = self.db.resolve_league_id(val),
            "season" | "season_idx" => {
                if let Some(idx) = parse_u32_simple(val) {
                    self.params.season_idx = (idx as u8).min(7);
                }
            }
            "dup_factor" => {
                if let Some(f) = parse_u32_simple(val) {
                    self.params.dup_factor = f.clamp(1, 6);
                }
            }
            "dropped_teams" => {
                if let Some(d) = parse_u32_simple(val) {
                    self.params.dropped_teams = (d as usize).min(12);
                }
            }
            "query" => self.params.query_all_cols = val.eq_ignore_ascii_case("all"),
            "step" => {
                let n = parse_u32_simple(val).unwrap_or(0).min(600);
                for _ in 0..n {
                    self.step_deterministic(1.0 / 60.0);
                }
            }
            "seed" => {
                if let Some(s) = parse_u32_simple(val) {
                    self.db = SoccerDb::generate(u64::from(s));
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
        match self.preset {
            DdsC1Preset::GlobeLeagues => {
                s.push_str("11 leagues · ");
                push_u32(&mut s, self.db.matches.len() as u32);
                s.push_str(" matches");
            }
            DdsC1Preset::TwoEngines => {
                let ok = self.db.two_engines_parity(self.params.league_id);
                s.push_str("SQL == Python: ");
                push_u32(&mut s, u32::from(ok));
                s.push_str(" (8 seasons)");
            }
            DdsC1Preset::SchemaGraph => {
                let sc = self.db.schema_summary();
                s.push_str("7 tables · 7 FKs · hub=Match(");
                push_u32(&mut s, sc.nodes[0].row_count);
                s.push(')');
            }
            DdsC1Preset::ParquetColumns => {
                let cols = self.db.match_parquet_column_bytes();
                let total: u32 = cols.iter().map(|c| c.bytes).sum();
                let read: u32 = cols
                    .iter()
                    .filter(|c| self.params.query_all_cols || c.queried_default)
                    .map(|c| c.bytes)
                    .sum();
                s.push_str("Read ");
                push_u32(&mut s, read);
                s.push_str(" / ");
                push_u32(&mut s, total);
                s.push_str(" B");
            }
            DdsC1Preset::WhereFilterCloud => {
                let f = self.db.filter_matches_by_season(self.params.season_idx);
                s.push_str("WHERE ");
                s.push_str(SEASONS[usize::from(f.season_idx)]);
                s.push_str(" -> ");
                push_u32(&mut s, f.survivor_rows);
                s.push_str(" / ");
                push_u32(&mut s, f.total_rows);
            }
            DdsC1Preset::NormalizeExplode => {
                let sp = self.db.player_attribute_split_stats();
                push_u32(&mut s, sp.player_rows);
                s.push_str(" Players -> ");
                push_u32(&mut s, sp.attr_rows);
                s.push_str(" Attrs (1:");
                push_u32(&mut s, sp.snapshots_per_player);
                s.push(')');
            }
            DdsC1Preset::JoinParticles => {
                let j = self
                    .db
                    .inner_join_matches_teams(self.params.league_id, self.params.dropped_teams);
                s.push_str("Matched ");
                push_u32(&mut s, j.matched_rows);
                s.push_str(" · Dropped ");
                push_u32(&mut s, j.unmatched_left);
            }
            DdsC1Preset::FanoutCheck => {
                let f = self
                    .db
                    .fanout_simulation(self.params.league_id, 4, self.params.dup_factor);
                s.push_str("Rows ");
                push_u32(&mut s, f.base_rows);
                s.push_str(" -> ");
                push_u32(&mut s, f.output_rows);
                s.push_str(" (");
                push_u32(&mut s, f.dup_factor);
                s.push_str("x dup)");
            }
            DdsC1Preset::GroupBars => {
                let t = self
                    .db
                    .team_goal_totals(self.params.league_id, self.params.season_idx);
                let top = t.first().map_or(0, |r| r.total_goals);
                push_u32(&mut s, t.len() as u32);
                s.push_str(" teams · leader ");
                push_u32(&mut s, top);
                s.push_str(" goals");
            }
            DdsC1Preset::SeasonTeamTerrain => {
                let m = self.db.team_season_goal_matrix(self.params.league_id);
                push_u32(&mut s, m.team_names.len() as u32);
                s.push_str("x8 grid · peak ");
                push_u32(&mut s, u32::from(m.max_goals));
                s.push_str(" goals");
            }
            DdsC1Preset::PointsRace => {
                let r = self.db.season_points_race(self.params.league_id);
                let si = usize::from(self.params.season_idx).min(7);
                let lead = r[si].first().map_or(0, |x| x.points);
                s.push_str(SEASONS[si]);
                s.push_str(" · leader ");
                push_u32(&mut s, u32::from(lead));
                s.push_str(" pts");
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
        match self.preset {
            DdsC1Preset::GlobeLeagues => {
                scenes_a::build_globe_leagues(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::TwoEngines => {
                scenes_a::build_two_engines(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::SchemaGraph => {
                scenes_a::build_schema_graph(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::ParquetColumns => {
                scenes_a::build_parquet_columns(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::WhereFilterCloud => {
                scenes_a::build_where_filter_cloud(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::NormalizeExplode => {
                scenes_a::build_normalize_explode(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::JoinParticles => {
                scenes_b::build_join_particles(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::FanoutCheck => {
                scenes_b::build_fanout_check(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::GroupBars => {
                scenes_b::build_group_bars(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::SeasonTeamTerrain => {
                scenes_b::build_season_team_terrain(&self.db, &self.params, &mut self.batch);
            }
            DdsC1Preset::PointsRace => {
                scenes_b::build_points_race(&self.db, &self.params, &mut self.batch);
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

    #[test]
    fn all_11_presets_parse_render_and_report_invariants() {
        assert_eq!(ALL_PRESETS.len(), 11);
        for preset in ALL_PRESETS {
            let slug = preset.slug();
            assert_eq!(DdsC1Preset::from_attr(slug), Some(preset));
            let snake = slug.replace('-', "_");
            assert_eq!(DdsC1Preset::from_attr(&snake), Some(preset));
            assert!(!preset.aria_label().is_empty());

            let mut ctrl = DdsC1Controller::new(preset, false);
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
            assert!(!ctrl.invariant_readout().is_empty());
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

        // Exercise every scenario & parameter override branch.
        for _ in 0..4 {
            ctrl.cycle_scenario();
            assert!(!ctrl.scenario_label().is_empty());
        }
        ctrl.apply_params("league=11");
        assert_eq!(ctrl.scenario_label(), "EUR · 11 Leagues");
        ctrl.apply_params(
            "speed=1.5&t=2.0&bar_scale=0.8&plane_sweep=0.5&explode=0.7&merge=0.6&height=0.9&\
             orbit_deg=45&yaw=0.1&pitch=0.05&zoom=1.1&preset=c1-two-engines&scenario=2&\
             league=GER&season=4&dup_factor=4&dropped_teams=3&query=all&step=2&seed=1208&\
             badpair&speed=+2.0&yaw=-0.1&speed=bad&season=&preset=unknown&\
             dup_factor=bad&dropped_teams=bad&seed=bad&unknown=1",
        );
        assert_eq!(ctrl.preset(), DdsC1Preset::TwoEngines);
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
        assert_eq!(ctrl.steps_text(), "0");

        assert_eq!(
            parse_embed_flags("?embed=1&chrome=0&alpha=1&other"),
            (true, true, true)
        );
        assert_eq!(parse_embed_flags("?foo=bar"), (false, false, false));
        assert_eq!(
            parse_sim_query("?embed=1&sim=c1-points-race"),
            Some(DdsC1Preset::PointsRace)
        );
        assert_eq!(parse_sim_query("?embed=1"), None);

        assert!(boot_js("dds_c1_web.js").unwrap().contains("dds_c1_web.js"));
        assert!(boot_js("dds_c1_web.mjs").is_ok());
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("../evil.js").is_err());
    }
}
