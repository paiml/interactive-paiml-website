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

struct PresetMeta {
    slug: &'static str,
    aria_label: &'static str,
    cam: [f32; 6],
    orbit_rate: f32,
}

const PRESET_META: [PresetMeta; 11] = [
    PresetMeta {
        slug: "c1-globe-leagues",
        aria_label: "3D European globe showing match counts across 11 soccer leagues",
        cam: [-0.42, 0.36, 6.4, 0.0, 0.18, 0.0],
        orbit_rate: 0.16,
    },
    PresetMeta {
        slug: "c1-two-engines",
        aria_label: "3D side-by-side SQL and Python engines converging on identical goal counts",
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
        aria_label: "3D Parquet columnar byte slabs showing selective two-column projection",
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
        self.params.merge = Some(num.clamp(0.0, 1.0));
    }

    fn set_height(&mut self, num: f32) {
        self.params.height = Some(num.clamp(0.0, 1.5));
    }

    fn set_orbit_deg(&mut self, num: f32) {
        self.camera.yaw = self.preset.default_camera().yaw + num.to_radians();
    }

    fn set_yaw(&mut self, num: f32) {
        self.camera.orbit(num, 0.0);
    }

    fn set_pitch(&mut self, num: f32) {
        self.camera.orbit(0.0, num);
    }

    fn set_zoom(&mut self, num: f32) {
        if num > 0.0 {
            self.camera.zoom(num.clamp(0.25, 4.0));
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
            ("dup_plates", DdsC1Controller::set_explode),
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
            self.preset = p;
            self.camera = p.default_camera();
        }
    }

    fn set_scenario_str(&mut self, val: &str) {
        let target = parse_u32_simple(val).unwrap_or(0) % 4;
        self.scenario_idx = 0;
        for _ in 0..target {
            self.cycle_scenario();
        }
    }

    fn set_league_str(&mut self, val: &str) {
        self.params.league_id = self.db.resolve_league_id(val);
    }

    fn set_seed_str(&mut self, val: &str) {
        if let Some(s) = parse_u32_simple(val) {
            self.db = SoccerDb::generate(u64::from(s));
        }
    }

    fn set_season_str(&mut self, val: &str) {
        if let Some(idx) = parse_u32_simple(val) {
            self.params.season_idx = (idx as u8).min(7);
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
            ("preset", DdsC1Controller::set_preset_str),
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

    fn fmt_globe(&self, s: &mut String) {
        s.push_str("11 leagues · ");
        push_u32(s, self.db.matches.len() as u32);
        s.push_str(" matches");
    }

    fn fmt_two_engines(&self, s: &mut String) {
        let ok = self.db.two_engines_parity(self.params.league_id);
        s.push_str("SQL == Python: ");
        push_u32(s, u32::from(ok));
        s.push_str(" (8 seasons)");
    }

    fn fmt_schema(&self, s: &mut String) {
        let sc = self.db.schema_summary();
        s.push_str("7 tables · 7 FKs · hub=Match(");
        push_u32(s, sc.nodes[0].row_count);
        s.push(')');
    }

    fn fmt_parquet(&self, s: &mut String) {
        let cols = self.db.match_parquet_column_bytes();
        let total: u32 = cols.iter().map(|c| c.bytes).sum();
        let read: u32 = cols
            .iter()
            .filter(|c| self.params.query_all_cols || c.queried_default)
            .map(|c| c.bytes)
            .sum();
        s.push_str("Read ");
        push_u32(s, read);
        s.push_str(" / ");
        push_u32(s, total);
        s.push_str(" B");
    }

    fn fmt_where(&self, s: &mut String) {
        let f = self.db.filter_matches_by_season(self.params.season_idx);
        s.push_str("WHERE ");
        s.push_str(SEASONS[usize::from(f.season_idx)]);
        s.push_str(" -> ");
        push_u32(s, f.survivor_rows);
        s.push_str(" / ");
        push_u32(s, f.total_rows);
    }

    fn fmt_normalize(&self, s: &mut String) {
        let sp = self.db.player_attribute_split_stats();
        push_u32(s, sp.player_rows);
        s.push_str(" Players -> ");
        push_u32(s, sp.attr_rows);
        s.push_str(" Attrs (1:");
        push_u32(s, sp.snapshots_per_player);
        s.push(')');
    }

    fn fmt_join(&self, s: &mut String) {
        let j = self
            .db
            .inner_join_matches_teams(self.params.league_id, self.params.dropped_teams);
        s.push_str("Matched ");
        push_u32(s, j.matched_rows);
        s.push_str(" · Dropped ");
        push_u32(s, j.unmatched_left);
    }

    fn fmt_fanout(&self, s: &mut String) {
        let f = self
            .db
            .fanout_simulation(self.params.league_id, 4, self.params.dup_factor);
        s.push_str("Rows ");
        push_u32(s, f.base_rows);
        s.push_str(" -> ");
        push_u32(s, f.output_rows);
        s.push_str(" (");
        push_u32(s, f.dup_factor);
        s.push_str("x dup)");
    }

    fn fmt_group(&self, s: &mut String) {
        let t = self
            .db
            .team_goal_totals(self.params.league_id, self.params.season_idx);
        let top = t.first().map_or(0, |r| r.total_goals);
        push_u32(s, t.len() as u32);
        s.push_str(" teams · leader ");
        push_u32(s, top);
        s.push_str(" goals");
    }

    fn fmt_terrain(&self, s: &mut String) {
        let m = self.db.team_season_goal_matrix(self.params.league_id);
        push_u32(s, m.team_names.len() as u32);
        s.push_str("x8 grid · peak ");
        push_u32(s, u32::from(m.max_goals));
        s.push_str(" goals");
    }

    fn fmt_race(&self, s: &mut String) {
        let r = self.db.season_points_race(self.params.league_id);
        let si = usize::from(self.params.season_idx).min(7);
        let lead = r[si].first().map_or(0, |x| x.points);
        s.push_str(SEASONS[si]);
        s.push_str(" · leader ");
        push_u32(s, u32::from(lead));
        s.push_str(" pts");
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        const FORMATTERS: [fn(&DdsC1Controller, &mut String); 11] = [
            DdsC1Controller::fmt_globe,
            DdsC1Controller::fmt_two_engines,
            DdsC1Controller::fmt_schema,
            DdsC1Controller::fmt_parquet,
            DdsC1Controller::fmt_where,
            DdsC1Controller::fmt_normalize,
            DdsC1Controller::fmt_join,
            DdsC1Controller::fmt_fanout,
            DdsC1Controller::fmt_group,
            DdsC1Controller::fmt_terrain,
            DdsC1Controller::fmt_race,
        ];
        let mut s = String::with_capacity(48);
        FORMATTERS[self.preset as usize](self, &mut s);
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
        const BUILDERS: [fn(&SoccerDb, &SceneParams, &mut SceneBatch); 11] = [
            scenes_a::build_globe_leagues,
            scenes_a::build_two_engines,
            scenes_a::build_schema_graph,
            scenes_a::build_parquet_columns,
            scenes_a::build_where_filter_cloud,
            scenes_a::build_normalize_explode,
            scenes_b::build_join_particles,
            scenes_b::build_fanout_check,
            scenes_b::build_group_bars,
            scenes_b::build_season_team_terrain,
            scenes_b::build_points_race,
        ];
        self.batch.clear();
        BUILDERS[self.preset as usize](&self.db, &self.params, &mut self.batch);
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
            assert_ne!(preset.aria_label(), "");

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

        // Exercise every scenario & parameter override branch.
        for _ in 0..4 {
            ctrl.cycle_scenario();
            assert_ne!(ctrl.scenario_label(), "");
        }
        ctrl.apply_params("league=11");
        assert_eq!(ctrl.scenario_label(), "EUR · 11 Leagues");
        ctrl.apply_params(
            "speed=1.5&t=2.0&bar_scale=0.8&plane_sweep=0.5&explode=0.7&merge=0.6&height=0.9&\
             orbit_deg=45&yaw=0.1&pitch=0.05&zoom=1.1&zoom=0&preset=c1-two-engines&scenario=2&\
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
