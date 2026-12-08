//! `dds-c5-web` — 11 bespoke WebGL2 WASM simulations for Databricks Data Science Course 5
//! (Sports Analytics with SQL: recursive CTE Elo, check towers, SQL K-grid, floor cut, rank ribbons, 7-view DAG).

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
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use models::{
    sql_check_towers, sql_k_grid, sql_mvp_scores, sql_recursive_cte_layers, sql_view_dag_counts,
    HA_GRID, K_GRID,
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

impl DdsC5Preset {
    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.5.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::UpdateRuleLayers => "c5-update-rule-layers",
            Self::OrderDateSlots => "c5-order-date-slots",
            Self::RecursiveCteUnroll => "c5-recursive-cte-unroll",
            Self::CheckTowers => "c5-check-towers",
            Self::SqlKGrid => "c5-sql-k-grid",
            Self::ScoreFloorCut => "c5-score-floor-cut",
            Self::TeamEloColors => "c5-team-elo-colors",
            Self::SqlParamsSweep => "c5-sql-params-sweep",
            Self::RankRibbons => "c5-rank-ribbons",
            Self::ScoreBreakdownStacks => "c5-score-breakdown-stacks",
            Self::ViewDag => "c5-view-dag",
        }
    }

    /// Parse `data-sim-preset` (`kebab-case` or `snake_case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "c5-update-rule-layers" | "c5_update_rule_layers" => Some(Self::UpdateRuleLayers),
            "c5-order-date-slots" | "c5_order_date_slots" => Some(Self::OrderDateSlots),
            "c5-recursive-cte-unroll" | "c5_recursive_cte_unroll" => Some(Self::RecursiveCteUnroll),
            "c5-check-towers" | "c5_check_towers" => Some(Self::CheckTowers),
            "c5-sql-k-grid" | "c5_sql_k_grid" => Some(Self::SqlKGrid),
            "c5-score-floor-cut" | "c5_score_floor_cut" => Some(Self::ScoreFloorCut),
            "c5-team-elo-colors" | "c5_team_elo_colors" => Some(Self::TeamEloColors),
            "c5-sql-params-sweep" | "c5_sql_params_sweep" => Some(Self::SqlParamsSweep),
            "c5-rank-ribbons" | "c5_rank_ribbons" => Some(Self::RankRibbons),
            "c5-score-breakdown-stacks" | "c5_score_breakdown_stacks" => {
                Some(Self::ScoreBreakdownStacks)
            }
            "c5-view-dag" | "c5_view_dag" => Some(Self::ViewDag),
            _ => None,
        }
    }

    /// Accessible default `aria-label`.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::UpdateRuleLayers => "3D stacked SQL Elo update rule layers showing state after each match",
            Self::OrderDateSlots => "3D date-ordered match timeline slots with same-day match ID stacks",
            Self::RecursiveCteUnroll => "3D unrolled recursive CTE strata reading ratings from the layer below",
            Self::CheckTowers => "3D five SQL invariant check towers showing pass and fail guards",
            Self::SqlKGrid => "3D SQL elo_params K-factor error surface matching Python parity wireframe",
            Self::ScoreFloorCut => "3D player composite scores sliced by a minimum 10-starts floor plane",
            Self::TeamEloColors => "3D player MVP scores colored in depth bands by joined team Elo",
            Self::SqlParamsSweep => "3D SQL params CTE winner identity plateau over weight and minimum starts",
            Self::RankRibbons => "3D parallel rating rank and score rank rails connected by crossing ribbons",
            Self::ScoreBreakdownStacks => "3D stacked score breakdown blocks splitting 0.7 rating and 0.3 win share",
            Self::ViewDag => "3D seven-view SQL dependency DAG with row-volume scaled monoliths",
        }
    }

    /// Curated studio framing camera per preset.
    #[must_use]
    pub fn default_camera(self) -> Camera3D {
        match self {
            Self::UpdateRuleLayers => Camera3D::new(0.42, 0.34, 8.6, Vec3::new(0.0, 1.35, 0.0)),
            Self::OrderDateSlots => Camera3D::new(0.32, 0.36, 8.6, Vec3::new(0.0, 0.95, 0.0)),
            Self::RecursiveCteUnroll => Camera3D::new(0.46, 0.42, 8.8, Vec3::new(0.0, 1.35, 0.0)),
            Self::CheckTowers => Camera3D::new(0.24, 0.28, 8.4, Vec3::new(0.0, 1.20, 0.0)),
            Self::SqlKGrid => Camera3D::new(0.60, 0.48, 8.6, Vec3::new(0.0, 1.05, 0.0)),
            Self::ScoreFloorCut => Camera3D::new(0.48, 0.38, 8.6, Vec3::new(0.0, 1.15, 0.0)),
            Self::TeamEloColors => Camera3D::new(0.44, 0.34, 8.6, Vec3::new(0.0, 1.15, 0.0)),
            Self::SqlParamsSweep => Camera3D::new(0.58, 0.52, 9.8, Vec3::new(0.0, 1.15, 0.0)),
            Self::RankRibbons => Camera3D::new(0.22, 0.36, 8.6, Vec3::new(0.0, 1.15, 0.0)),
            Self::ScoreBreakdownStacks => Camera3D::new(0.26, 0.30, 8.6, Vec3::new(0.0, 1.10, 0.0)),
            Self::ViewDag => Camera3D::new(0.34, 0.42, 9.6, Vec3::new(0.0, 1.15, 0.0)),
        }
    }

    /// Slow ambient orbit speed (radians/sec) during free playback.
    #[must_use]
    pub const fn auto_orbit_rate(self) -> f32 {
        match self {
            Self::SqlKGrid | Self::SqlParamsSweep | Self::RecursiveCteUnroll => 0.16,
            Self::UpdateRuleLayers | Self::ScoreFloorCut | Self::TeamEloColors | Self::ViewDag => 0.10,
            Self::OrderDateSlots | Self::CheckTowers | Self::RankRibbons | Self::ScoreBreakdownStacks => 0.07,
        }
    }
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;

/// Unified pure-Rust controller for all 11 Course 5 WebGL2 simulations.
pub struct DdsC5Controller {
    preset: DdsC5Preset,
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

impl DdsC5Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC5Preset, reduced_motion: bool) -> Self {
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
    pub const fn preset(&self) -> DdsC5Preset {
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

    /// Cycle interactive learner scenario across leagues and check-tower failure mode.
    pub fn cycle_scenario(&mut self) {
        self.scenario_idx = (self.scenario_idx + 1) % 4;
        let leagues = [1u16, 2, 5, 3];
        self.params.league_id = leagues[usize::from(self.scenario_idx)];
        self.params.inject_fail = self.scenario_idx % 2 == 1;
        self.params.min_starts = 10 + self.scenario_idx * 4;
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
            "progress" | "phase" => self.params.progress = Some(num.clamp(0.0, 1.0)),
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
                if let Some(p) = DdsC5Preset::from_attr(val) {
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
            "min_starts" => {
                if let Some(m) = parse_u32_simple(val) {
                    self.params.min_starts = (m as u8).clamp(4, 30);
                }
            }
            "inject_fail" => self.params.inject_fail = val == "1" || val == "true",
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
            1 => "ENG · SQL",
            2 => "ESP · SQL",
            5 => "GER · SQL",
            3 => "ITA · SQL",
            _ => "EUR · SQL",
        }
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
                let tw = sql_check_towers(
                    &self.db,
                    self.params.league_id,
                    self.params.season_idx,
                    self.params.inject_fail,
                );
                let ok = tw.iter().filter(|c| c.passed).count() as u32;
                push_u32(&mut s, ok);
                s.push_str(" / 5 SQL checks pass");
            }
            DdsC5Preset::SqlKGrid => {
                let (_, bk, bh, _) =
                    sql_k_grid(&self.db, self.params.league_id, self.params.season_idx);
                s.push_str("SQL==Py K=");
                push_u32(&mut s, K_GRID[bk] as u32);
                s.push_str(" · HA=");
                push_u32(&mut s, HA_GRID[bh] as u32);
            }
            DdsC5Preset::ScoreFloorCut
            | DdsC5Preset::TeamEloColors
            | DdsC5Preset::SqlParamsSweep
            | DdsC5Preset::RankRibbons
            | DdsC5Preset::ScoreBreakdownStacks => {
                let rows = sql_mvp_scores(&self.db, self.params.league_id, 0.7, self.params.min_starts);
                push_u32(&mut s, rows.len() as u32);
                s.push_str(" eligible · starts>=");
                push_u32(&mut s, u32::from(self.params.min_starts));
            }
            DdsC5Preset::ViewDag => {
                let c = sql_view_dag_counts(&self.db, self.params.league_id);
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
    pub fn prepare_scene(&mut self) -> (&Camera3D, &SceneBatch) {
        self.batch.clear();
        match self.preset {
            DdsC5Preset::UpdateRuleLayers => {
                scenes_a::build_update_rule_layers(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::OrderDateSlots => {
                scenes_a::build_order_date_slots(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::RecursiveCteUnroll => {
                scenes_a::build_recursive_cte_unroll(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::CheckTowers => {
                scenes_a::build_check_towers(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::SqlKGrid => {
                scenes_a::build_sql_k_grid(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::ScoreFloorCut => {
                scenes_a::build_score_floor_cut(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::TeamEloColors => {
                scenes_b::build_team_elo_colors(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::SqlParamsSweep => {
                scenes_b::build_sql_params_sweep(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::RankRibbons => {
                scenes_b::build_rank_ribbons(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::ScoreBreakdownStacks => {
                scenes_b::build_score_breakdown_stacks(&self.db, &self.params, &mut self.batch);
            }
            DdsC5Preset::ViewDag => {
                scenes_b::build_view_dag(&self.db, &self.params, &mut self.batch);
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
            let (_cam, batch) = ctrl.prepare_scene();
            assert!(
                batch.total_vertices() > 150,
                "{slug} emitted too few vertices: {}",
                batch.total_vertices()
            );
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
        ctrl.set_reduced_motion(false);
        ctrl.set_reduced_motion(true);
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

        ctrl.apply_params("preset=nope&season=bad&min_starts=bad&seed=bad");
        ctrl.apply_params("preset=c5-view-dag&progress=0.5&height=1.0&orbit_deg=15&yaw=0.1&pitch=0.05&zoom=1.1&speed=1.5&t=1.2&league=ESP&season=3&min_starts=14&inject_fail=true&scenario=2&step=3&seed=1208&bad&x=+1.5&y=-2.5&z=abc&u=&v=1x&zero=0&badf=.");
        assert_eq!(ctrl.preset(), DdsC5Preset::ViewDag);
        for _ in 0..4 {
            ctrl.cycle_scenario();
            assert!(!ctrl.scenario_label().is_empty());
        }
        ctrl.apply_params("league=FRA");
        assert_eq!(ctrl.scenario_label(), "EUR · SQL");
        ctrl.reset();
        assert_eq!(ctrl.steps_text(), "0");

        assert_eq!(parse_u32_simple(""), None);
        assert_eq!(parse_u32_simple("12a"), None);
        assert_eq!(parse_f32_simple(""), None);
        assert_eq!(parse_f32_simple("+1.25"), Some(1.25));
        assert_eq!(parse_f32_simple("-0.5"), Some(-0.5));
        assert_eq!(parse_f32_simple("1.2.3"), None);

        assert_eq!(parse_embed_flags("?embed=1&chrome=0&alpha=1&x&foo=bar"), (true, true, true));
        assert_eq!(parse_embed_flags(""), (false, false, false));
        assert_eq!(parse_sim_query("?sim=c5-rank-ribbons"), Some(DdsC5Preset::RankRibbons));
        assert_eq!(parse_sim_query("?x=1"), None);
        assert!(boot_js("dds_c5_web.js").unwrap().contains("dds_c5_web.js"));
        assert!(boot_js("dds_c5_web.mjs").is_ok());
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("../evil.js").is_err());
    }
}
