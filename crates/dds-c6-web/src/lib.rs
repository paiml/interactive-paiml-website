//! `dds-c6-web` — 12 bespoke WebGL2 WASM simulations for Databricks Data Science Course 6
//! (*Harness Engineering for Data Science* / `dds-c6-harness-engineering-for-data-science`:
//! proposal shells, permission lattice, context knee, stage hold DAG, gate detection surface,
//! score vs comply, receipt fork tree, andon parallel lines, nested eval loops,
//! leakage gap cloud, baseline beat region, and drift rollback stairs).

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

use dds_sim_core::{SoccerDb, DEFAULT_SEED};

pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, CAMERA_MAX_DISTANCE,
    CAMERA_MIN_DISTANCE, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use models::{
    baseline_beat_surface, context_se_surface, drift_rollback_indices, gate_detection_surface,
    league_quality_scores, leakage_split_clouds, permission_lattice_grid, se_threshold_crossing,
    season_psi_and_versions, simulate_proposal_stream, C6CacheKey, C6QueryCache, PermDecision,
    ShellVerdict, BRIER_GATE_LIMIT,
};
pub use scenes_a::{context_target_se, SceneParams};
pub use scenes_b::{
    find_baseline_grid_peak, leakage_acc_to_axis, leakage_acc_to_y, LEAKAGE_ACC_MIN,
    LEAKAGE_ACC_SPAN,
};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c6_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 12 bespoke Course 6 WebGL2 simulation presets (`S01..S12`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC6Preset {
    ProposalShells,
    PermissionLattice,
    ContextKnee,
    StageHoldDag,
    GateDetectionSurface,
    ScoreVsComply,
    ReceiptForkTree,
    AndonParallelLines,
    NestedEvalLoops,
    LeakageGapCloud,
    BaselineBeatRegion,
    DriftRollbackStairs,
}

/// Ordered slice of all 12 Course 6 presets.
pub const ALL_PRESETS: [DdsC6Preset; 12] = [
    DdsC6Preset::ProposalShells,
    DdsC6Preset::PermissionLattice,
    DdsC6Preset::ContextKnee,
    DdsC6Preset::StageHoldDag,
    DdsC6Preset::GateDetectionSurface,
    DdsC6Preset::ScoreVsComply,
    DdsC6Preset::ReceiptForkTree,
    DdsC6Preset::AndonParallelLines,
    DdsC6Preset::NestedEvalLoops,
    DdsC6Preset::LeakageGapCloud,
    DdsC6Preset::BaselineBeatRegion,
    DdsC6Preset::DriftRollbackStairs,
];

fn query_noop(_db: &SoccerDb, _p: &SceneParams, _c: &mut C6QueryCache) {}
fn query_proposals(db: &SoccerDb, p: &SceneParams, c: &mut C6QueryCache) {
    c.proposals = simulate_proposal_stream(db, p.swap_shells, p.gate_margin);
}
fn query_perm(db: &SoccerDb, p: &SceneParams, c: &mut C6QueryCache) {
    c.perm_grid = permission_lattice_grid(db.seed, p.scenario_idx, p.flip_allow);
}
fn query_se(db: &SoccerDb, _p: &SceneParams, c: &mut C6QueryCache) {
    c.se_grid = context_se_surface(db);
}
fn query_det(db: &SoccerDb, p: &SceneParams, c: &mut C6QueryCache) {
    let mult = [1usize, 2, 4, 8][usize::from(p.scenario_idx % 4)];
    let n_rows = ((db.matches.len() / 8) * mult).max(1) as f32;
    c.det_grid = gate_detection_surface(n_rows);
}
fn query_scores(db: &SoccerDb, p: &SceneParams, c: &mut C6QueryCache) {
    c.league_scores = league_quality_scores(db, p.fail_day);
}
fn query_leakage(db: &SoccerDb, p: &SceneParams, c: &mut C6QueryCache) {
    c.leakage_pts = leakage_split_clouds(db, p.scenario_idx);
}
fn query_baseline(db: &SoccerDb, p: &SceneParams, c: &mut C6QueryCache) {
    let eval_s = [7u8, 5, 3, 1][usize::from(p.scenario_idx % 4)];
    c.baseline_grid = baseline_beat_surface(db, eval_s);
}
fn query_drift(db: &SoccerDb, p: &SceneParams, c: &mut C6QueryCache) {
    c.drift = season_psi_and_versions(db, p.scenario_idx % 4);
}

struct PresetSpec {
    preset: DdsC6Preset,
    slug: &'static str,
    snake: &'static str,
    aria: &'static str,
    scenario_labels: [&'static str; 4],
    cam: [f32; 6],
    orbit: f32,
    query: fn(&SoccerDb, &SceneParams, &mut C6QueryCache),
    build: fn(&C6QueryCache, &SceneParams, &mut SceneBatch),
    readout: fn(&DdsC6Controller, &mut String),
}

const PRESET_SPECS: [PresetSpec; 12] = [
    PresetSpec {
        preset: DdsC6Preset::ProposalShells,
        slug: "c6-proposal-shells",
        snake: "c6_proposal_shells",
        aria: "3D concentric harness filter shells around a soccer proposal stream",
        scenario_labels: [
            "Shells · Base",
            "Shells · Swapped",
            "Gate · Strict 0.08",
            "Swapped · Strict",
        ],
        cam: [0.45, 0.42, 8.6, 0.0, 1.25, 0.0],
        orbit: 0.14,
        query: query_proposals,
        build: scenes_a::build_proposal_shells,
        readout: DdsC6Controller::format_proposal_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::PermissionLattice,
        slug: "c6-permission-lattice",
        snake: "c6_permission_lattice",
        aria: "3D 5x4 permission lattice highlighting allow, ask, deny, and policy gap cells",
        scenario_labels: [
            "Lattice · Base",
            "Allow · Dev+1",
            "Lock · Prod Deny",
            "Fill · Gap Audit",
        ],
        cam: [0.50, 0.56, 8.6, 0.0, 0.95, 0.0],
        orbit: 0.11,
        query: query_perm,
        build: scenes_a::build_permission_lattice,
        readout: DdsC6Controller::format_perm_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::ContextKnee,
        slug: "c6-context-knee",
        snake: "c6_context_knee",
        aria: "3D analytic standard error surface across sample sizes and 11 leagues sliced by target SE plane",
        scenario_labels: [
            "SE Target · 0.08",
            "SE Target · 0.06",
            "SE Target · 0.10",
            "SE Target · 0.12",
        ],
        cam: [0.62, 0.46, 8.8, 0.0, 1.05, 0.0],
        orbit: 0.14,
        query: query_se,
        build: scenes_a::build_context_knee,
        readout: DdsC6Controller::format_context_se_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::StageHoldDag,
        slug: "c6-stage-hold-dag",
        snake: "c6_stage_hold_dag",
        aria: "3D five-node pipeline DAG showing failed stage red, held dependents amber, and healthy stages green",
        scenario_labels: [
            "Fault · team_form",
            "Fault · match",
            "Fault · season_tbl",
            "DAG · All Green",
        ],
        cam: [0.28, 0.42, 9.2, 0.0, 1.05, 0.0],
        orbit: 0.07,
        query: query_noop,
        build: scenes_a::build_stage_hold_dag,
        readout: DdsC6Controller::format_stage_hold_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::GateDetectionSurface,
        slug: "c6-gate-detection-surface",
        snake: "c6_gate_detection_surface",
        aria: "3D analytic defect detection probability surface contrasting full scan with 5 percent sample",
        scenario_labels: [
            "N · 1 Season",
            "N · 2 Seasons",
            "N · 4 Seasons",
            "N · 8 Seasons",
        ],
        cam: [-2.45, 0.44, 8.6, 0.0, 1.15, 0.0],
        orbit: 0.14,
        query: query_det,
        build: scenes_a::build_gate_detection_surface,
        readout: DdsC6Controller::format_gate_det_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::ScoreVsComply,
        slug: "c6-score-vs-comply",
        snake: "c6_score_vs_comply",
        aria: "3D league quality score bars with amber warn band and red comply blocking plane",
        scenario_labels: [
            "Gate · Day 7",
            "Gate · Day 2",
            "Gate · Day 4",
            "Gate · Day 6",
        ],
        cam: [0.22, 0.28, 9.0, 0.0, 1.20, 0.0],
        orbit: 0.07,
        query: query_scores,
        build: scenes_a::build_score_vs_comply,
        readout: DdsC6Controller::format_comply_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::ReceiptForkTree,
        slug: "c6-receipt-fork-tree",
        snake: "c6_receipt_fork_tree",
        aria: "3D hashed receipt cube tree forking on a single edited input row",
        scenario_labels: [
            "Fork · Season 3",
            "Fork · Season 2",
            "Fork · Season 4",
            "Fork · Season 5",
        ],
        cam: [0.32, 0.58, 8.8, 0.2, 1.10, 0.0],
        orbit: 0.07,
        query: query_noop,
        build: scenes_b::build_receipt_fork_tree,
        readout: DdsC6Controller::format_receipt_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::AndonParallelLines,
        slug: "c6-andon-parallel-lines",
        snake: "c6_andon_parallel_lines",
        aria: "3D three parallel conveyor lines showing andon halt isolation on the faulted line",
        scenario_labels: [
            "Andon · Line 2",
            "Andon · Line 1",
            "Andon · Line 3",
            "Andon · All Green",
        ],
        cam: [0.32, 0.42, 9.2, 0.0, 0.95, 0.0],
        orbit: 0.07,
        query: query_noop,
        build: scenes_b::build_andon_parallel_lines,
        readout: DdsC6Controller::format_andon_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::NestedEvalLoops,
        slug: "c6-nested-eval-loops",
        snake: "c6_nested_eval_loops",
        aria: "3D six concentric evaluation loop rings where each outer ring verifies the inner ring",
        scenario_labels: [
            "Focus · All L0..L4",
            "Focus · L1 Unit",
            "Focus · L2 Gate",
            "Focus · L4 Drift",
        ],
        cam: [0.42, 0.62, 8.8, 0.0, 0.95, 0.0],
        orbit: 0.11,
        query: query_noop,
        build: scenes_b::build_nested_eval_loops,
        readout: DdsC6Controller::format_nested_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::LeakageGapCloud,
        slug: "c6-leakage-gap-cloud",
        snake: "c6_leakage_gap_cloud",
        aria: "3D scatter comparing clean splits below the train-test diagonal against leaky splits collapsed onto the diagonal at elevated test accuracy",
        scenario_labels: [
            "Split · All 8s",
            "Split · Early 0..3",
            "Split · Late 4..7",
            "Split · Top 5 Lgs",
        ],
        cam: [-0.48, 0.42, 8.4, 0.0, 1.20, 0.0],
        orbit: 0.11,
        query: query_leakage,
        build: scenes_b::build_leakage_gap_cloud,
        readout: DdsC6Controller::format_leakage_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::BaselineBeatRegion,
        slug: "c6-baseline-beat-region",
        snake: "c6_baseline_beat_region",
        aria: "3D strict past-only held-out accuracy surface over shrinkage and data fraction sliced by majority-class baseline plane",
        scenario_labels: [
            "Eval · 2015/2016",
            "Eval · 2013/2014",
            "Eval · 2011/2012",
            "Eval · 2009/2010",
        ],
        cam: [0.60, 0.48, 8.8, 0.0, 1.10, 0.0],
        orbit: 0.14,
        query: query_baseline,
        build: scenes_b::build_baseline_beat_region,
        readout: DdsC6Controller::format_baseline_readout,
    },
    PresetSpec {
        preset: DdsC6Preset::DriftRollbackStairs,
        slug: "c6-drift-rollback-stairs",
        snake: "c6_drift_rollback_stairs",
        aria: "3D PSI drift ribbon above Brier-scaled model version stairs with dynamic rollback arc from breaching release to best prior version",
        scenario_labels: [
            "Ref · 2008/2009",
            "Ref · 2009/2010",
            "Ref · 2010/2011",
            "Ref · 2011/2012",
        ],
        cam: [0.26, 0.34, 9.0, 0.0, 1.15, 0.0],
        orbit: 0.07,
        query: query_drift,
        build: scenes_b::build_drift_rollback_stairs,
        readout: DdsC6Controller::format_drift_readout,
    },
];

impl DdsC6Preset {
    fn spec(self) -> &'static PresetSpec {
        &PRESET_SPECS[self as usize]
    }

    /// Canonical kebab-case slug matching `C6-42-OUTLINE-AND-SIMS.md` §2.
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

/// Unified pure-Rust controller for all 12 Course 6 WebGL2 simulations.
pub struct DdsC6Controller {
    preset: DdsC6Preset,
    db: SoccerDb,
    camera: Camera3D,
    params: SceneParams,
    cache: C6QueryCache,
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

fn push_f32_2dp(dst: &mut String, val: f32) {
    let cs = (val.max(0.0) * 100.0).round() as u64;
    push_u64(dst, cs / 100);
    dst.push('.');
    push_two_digits(dst, cs % 100);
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

impl DdsC6Controller {
    /// Construct a controller for `preset`, honoring `prefers-reduced-motion`.
    #[must_use]
    pub fn new(preset: DdsC6Preset, reduced_motion: bool) -> Self {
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
            cache: C6QueryCache::default(),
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

    fn cache_key(&self) -> C6CacheKey {
        C6CacheKey {
            preset_idx: self.preset as u8,
            seed: self.db.seed,
            scenario_idx: self.scenario_idx,
            swap_shells: self.params.swap_shells,
            flip_allow: self.params.flip_allow,
            fail_day: self.params.fail_day,
            gate_margin_bits: self.params.gate_margin.to_bits(),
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
    pub const fn preset(&self) -> DdsC6Preset {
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

    /// Toggle play/pause state.
    ///
    /// User-initiated playback is an explicit override of `prefers-reduced-motion: reduce`:
    /// pressing Play resumes time advancement and camera auto-orbit in `step_inner` while keeping
    /// `is_reduced_motion()` true so reduced-motion cues remain active.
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
        self.params.scenario_idx = def.scenario_idx;
        self.params.swap_shells = def.swap_shells;
        self.params.flip_allow = def.flip_allow;
        self.params.fail_day = def.fail_day;
        self.params.gate_margin = def.gate_margin;
    }

    /// Cycle the 4 interactive learner scenarios within the active preset.
    /// Index 0 matches `SceneParams::default()` so cycling 4 times returns to the initial state.
    pub fn cycle_scenario(&mut self) {
        const SCENARIO_DAYS: [u8; 4] = [7, 2, 4, 6];
        const SCENARIO_MARGINS: [f32; 4] = [0.05, 0.05, 0.08, 0.08];
        self.scenario_idx = (self.scenario_idx + 1) % 4;
        self.params.scenario_idx = self.scenario_idx;
        self.params.swap_shells = self.scenario_idx % 2 == 1;
        self.params.flip_allow = self.scenario_idx == 1 || self.scenario_idx == 3;
        self.params.fail_day = SCENARIO_DAYS[usize::from(self.scenario_idx)];
        self.params.gate_margin = SCENARIO_MARGINS[usize::from(self.scenario_idx)];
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
    fn set_gate_margin(&mut self, n: f32) {
        self.params.gate_margin = n.clamp(0.01, 0.25);
    }
    fn set_progress(&mut self, n: f32) {
        self.params.progress = Some(n.clamp(0.0, 1.0));
    }
    fn set_height(&mut self, n: f32) {
        self.params.height = Some(n.clamp(0.0, 1.5));
    }

    fn set_preset_str(&mut self, val: &str) {
        if let Some(p) = DdsC6Preset::from_attr(val) {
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
    fn set_swap_shells_str(&mut self, val: &str) {
        self.params.swap_shells = val == "1" || val == "true";
    }
    fn set_flip_allow_str(&mut self, val: &str) {
        self.params.flip_allow = val == "1" || val == "true";
    }
    fn set_fail_day_str(&mut self, val: &str) {
        if let Some(d) = parse_u32_simple(val) {
            self.params.fail_day = d.min(7) as u8;
        }
    }
    fn set_seed_str(&mut self, val: &str) {
        if let Some(s) = parse_u32_simple(val) {
            self.db = SoccerDb::generate(u64::from(s));
        }
    }

    fn apply_numeric_override(&mut self, key: &str, val: &str) {
        type NumSetter = fn(&mut DdsC6Controller, f32);
        const TABLE: &[(&str, NumSetter)] = &[
            ("speed", DdsC6Controller::set_speed),
            ("t", DdsC6Controller::set_time),
            ("time", DdsC6Controller::set_time),
            ("orbit_deg", DdsC6Controller::set_orbit_deg),
            ("yaw", DdsC6Controller::set_yaw),
            ("pitch", DdsC6Controller::set_pitch),
            ("zoom", DdsC6Controller::set_zoom),
            ("gate_margin", DdsC6Controller::set_gate_margin),
            ("progress", DdsC6Controller::set_progress),
            ("phase", DdsC6Controller::set_progress),
            ("height", DdsC6Controller::set_height),
        ];
        let Some(num) = parse_f32_simple(val) else {
            return;
        };
        if let Some((_, f)) = TABLE.iter().find(|(k, _)| *k == key) {
            f(self, num);
        }
    }

    fn apply_discrete_override(&mut self, key: &str, val: &str) {
        type StrSetter = fn(&mut DdsC6Controller, &str);
        const TABLE: &[(&str, StrSetter)] = &[
            ("scenario", DdsC6Controller::set_scenario_str),
            ("step", DdsC6Controller::set_step_str),
            ("swap_shells", DdsC6Controller::set_swap_shells_str),
            ("flip_allow", DdsC6Controller::set_flip_allow_str),
            ("fail_day", DdsC6Controller::set_fail_day_str),
            ("seed", DdsC6Controller::set_seed_str),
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
    /// Processes `preset=` in pass 1 (resetting preset defaults and `db.seed`) and `scenario=` in
    /// pass 2 before all remaining overrides in pass 3, so `scenario=2&preset=c6-drift-rollback-stairs`,
    /// `fail_day=5&scenario=2`, and their reversed forms yield identical state. Pass-3 keys
    /// (including `speed=`, `t=`/`time=`, and `step=`) apply left-to-right with standard
    /// last-write-wins semantics (pass `speed=` before `step=` and `t=` before `step=` when
    /// combining them).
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

    #[must_use]
    pub fn scenario_label(&self) -> &'static str {
        self.preset.spec().scenario_labels[usize::from(self.scenario_idx % 4)]
    }

    fn format_gate_det_readout(&self, s: &mut String) {
        let full_pct = (self.cache.det_grid[0][5] * 100.0).round() as u32;
        let samp_pct = (self.cache.det_grid[0][0] * 100.0).round() as u32;
        s.push_str("r=1e-4: full ");
        push_u32(s, full_pct);
        s.push_str("% vs 5%=");
        push_u32(s, samp_pct);
        s.push('%');
    }

    fn format_context_se_readout(&self, s: &mut String) {
        let target_se = context_target_se(self.scenario_idx);
        let crossed = self
            .cache
            .se_grid
            .iter()
            .filter(|row| se_threshold_crossing(row, target_se).1)
            .count() as u32;
        push_u32(s, crossed);
        s.push_str("/11 leagues <= SE ");
        let hs = (target_se * 100.0).round() as u64;
        s.push_str("0.");
        push_two_digits(s, hs);
    }

    fn format_perm_readout(&self, s: &mut String) {
        let mut allow = 0u32;
        let mut gaps = 0u32;
        for row in &self.cache.perm_grid {
            for &(dec, cnt) in row {
                if dec == PermDecision::Allow {
                    allow += 1;
                }
                if cnt == 0 {
                    gaps += 1;
                }
            }
        }
        s.push_str("5x4: ");
        push_u32(s, allow);
        s.push_str(" allow · ");
        push_u32(s, gaps);
        s.push_str(" gaps");
    }

    fn format_leakage_readout(&self, s: &mut String) {
        let pts = &self.cache.leakage_pts;
        let (mut c_sum, mut c_n, mut l_sum, mut l_n) = (0.0_f32, 0u32, 0.0_f32, 0u32);
        for &(_, te, leaky) in pts {
            if leaky {
                l_sum += te;
                l_n += 1;
            } else {
                c_sum += te;
                c_n += 1;
            }
        }
        let c_m = c_sum / (c_n.max(1) as f32);
        let l_m = l_sum / (l_n.max(1) as f32);
        let diff_pp = ((l_m - c_m).abs() * 100.0).round() as u32;
        push_u32(s, pts.len() as u32);
        s.push_str(" splits · leaky test ");
        s.push(if l_m >= c_m { '+' } else { '-' });
        push_u32(s, diff_pp);
        s.push_str("pp vs clean");
    }

    fn format_baseline_readout(&self, s: &mut String) {
        let (grid, base) = self.cache.baseline_grid;
        let beats = grid.iter().flatten().filter(|&&v| v >= base).count() as u32;
        s.push_str("8x8: ");
        push_u32(s, beats);
        s.push_str("/64 beat base (");
        push_u32(s, (base * 100.0).round() as u32);
        s.push_str("%)");
    }

    fn format_drift_readout(&self, s: &mut String) {
        let (_, brier) = self.cache.drift;
        let (bi, ri, bc) = drift_rollback_indices(&brier);
        if bc == 0 {
            s.push_str("0 breach (all <= ");
            push_f32_2dp(s, models::BRIER_GATE_LIMIT);
            s.push(')');
            return;
        }
        push_u32(s, bc);
        s.push_str(" breach (v");
        push_u32(s, (bi + 1) as u32);
        s.push('>');
        push_f32_2dp(s, models::BRIER_GATE_LIMIT);
        s.push_str(") -> v");
        push_u32(s, (ri + 1) as u32);
    }

    fn format_receipt_readout(&self, s: &mut String) {
        let trunk = scenes_b::receipt_trunk_len(self.scenario_idx) as u32;
        s.push_str("Fork @ s");
        push_u32(s, trunk);
        s.push_str(" · ");
        push_u32(s, trunk);
        s.push_str(" shared + ");
        push_u32(s, 8 - trunk);
        s.push_str(" recomputed");
    }

    fn format_nested_readout(&self, s: &mut String) {
        s.push_str("6 rings L0..L4 · focus=");
        let label = scenes_b::nested_eval_focus(self.scenario_idx).map_or("All", |(_, lbl)| lbl);
        s.push_str(label);
    }

    fn format_proposal_readout(&self, s: &mut String) {
        let items = &self.cache.proposals;
        let surv = items
            .iter()
            .filter(|p| p.verdict == ShellVerdict::Survived)
            .count() as u32;
        push_u32(s, surv);
        s.push_str(" / ");
        push_u32(s, items.len() as u32);
        s.push_str(" survived");
    }

    fn format_stage_hold_readout(&self, s: &mut String) {
        let states = scenes_a::stage_hold_node_states(self.scenario_idx);
        let failed = states
            .iter()
            .filter(|&&st| st == scenes_a::StageNodeState::Failed)
            .count() as u32;
        let held = states
            .iter()
            .filter(|&&st| st == scenes_a::StageNodeState::Held)
            .count() as u32;
        let green = states
            .iter()
            .filter(|&&st| st == scenes_a::StageNodeState::Green)
            .count() as u32;
        push_u32(s, states.len() as u32);
        s.push_str(" nodes: ");
        push_u32(s, failed);
        s.push_str(" failed · ");
        push_u32(s, held);
        s.push_str(" held · ");
        push_u32(s, green);
        s.push_str(" green");
    }

    fn format_comply_readout(&self, s: &mut String) {
        let blocked = self
            .cache
            .league_scores
            .iter()
            .filter(|&&v| v < 95.0)
            .count() as u32;
        s.push_str("Day ");
        push_u32(s, u32::from(self.params.fail_day));
        s.push_str(" · blocked=");
        push_u32(s, blocked);
    }

    fn format_andon_readout(&self, s: &mut String) {
        let Some(idx) = scenes_b::andon_halted_line(self.scenario_idx) else {
            s.push_str("All 3 lines running · 0 andon halts");
            return;
        };
        let others = match idx {
            0 => "Lines 2 & 3",
            1 => "Lines 1 & 3",
            _ => "Lines 1 & 2",
        };
        s.push_str("Line ");
        push_u32(s, (idx + 1) as u32);
        s.push_str(" stopped · ");
        s.push_str(others);
        s.push_str(" running");
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(48);
        (self.preset.spec().readout)(self, &mut s);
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
pub fn parse_sim_query(search: &str) -> Option<DdsC6Preset> {
    for pair in search.trim_start_matches('?').split('&') {
        if let Some(("sim", val)) = pair.split_once('=') {
            return DdsC6Preset::from_attr(val);
        }
    }
    None
}

/// Generate the 2-line ES module boot script (`dds_c6_boot.js`, zero hand-written JS).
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
    fn all_12_c6_presets_parse_render_and_report_invariants() {
        assert_eq!(ALL_PRESETS.len(), 12);
        for preset in ALL_PRESETS {
            let slug = preset.slug();
            assert_eq!(DdsC6Preset::from_attr(slug), Some(preset));
            let snake = slug.replace('-', "_");
            assert_eq!(DdsC6Preset::from_attr(&snake), Some(preset));
            assert!(!preset.aria_label().is_empty());

            let mut ctrl = DdsC6Controller::new(preset, false);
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
        assert_eq!(DdsC6Preset::from_attr("unknown"), None);
    }

    #[test]
    fn c6_controller_lifecycle_params_embed_and_boot_js() {
        let mut ctrl = DdsC6Controller::new(DdsC6Preset::ProposalShells, true);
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
        assert_eq!(ctrl.aria_label(), DdsC6Preset::ProposalShells.aria_label());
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

        ctrl.apply_params("preset=nope&fail_day=bad&seed=bad&zoom=0");
        ctrl.apply_params("preset=c6-drift-rollback-stairs&scenario=2&gate_margin=0.06&progress=0.5&height=1.0&orbit_deg=15&yaw=0.1&pitch=0.05&zoom=1.1&speed=1.5&t=1.2&swap_shells=1&flip_allow=true&fail_day=5&step=3&seed=1208&bad&x=+1.5&y=-2.5&z=abc&u=&v=1x&zero=0&badf=.");
        assert_eq!(ctrl.preset(), DdsC6Preset::DriftRollbackStairs);
        assert!((ctrl.params.gate_margin - 0.06).abs() < 1e-5);
        assert_eq!(ctrl.params.progress, Some(0.5));
        assert_eq!(ctrl.params.height, Some(1.0));
        // u32 -> u8 clamp safety (256 must clamp to 7, not wrap to 0)
        ctrl.apply_params("fail_day=256");
        assert_eq!(ctrl.params.fail_day, 7);
        // scenario=0 restores scenario defaults deterministically
        ctrl.apply_params("scenario=0");
        assert!(!ctrl.params.swap_shells);
        assert!(!ctrl.params.flip_allow);
        assert_eq!(ctrl.params.fail_day, 7);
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
        ctrl.reset();
        assert_eq!(ctrl.steps_text(), "0");
    }

    #[test]
    fn c6_parse_embed_bridge_and_boot_js() {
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
            parse_sim_query("?sim=c6-nested-eval-loops"),
            Some(DdsC6Preset::NestedEvalLoops)
        );
        assert_eq!(parse_sim_query("?x=1"), None);
        assert_eq!(
            boot_js("dds_c6_web.js").unwrap(),
            "import init from \"./dds_c6_web.js\";\nvoid init();\n"
        );
        assert_eq!(
            boot_js("dds_c6_web.mjs").unwrap(),
            "import init from \"./dds_c6_web.mjs\";\nvoid init();\n"
        );
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("../evil.js").is_err());
    }

    #[test]
    fn camera_zoom_and_pitch_overrides_match_step_and_step_to() {
        // Order independence with step_to:
        let mut a = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        let mut b = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        a.step_to(5.0);
        a.apply_params("zoom=1.2&pitch=0.05");
        b.apply_params("zoom=1.2&pitch=0.05");
        b.step_to(5.0);
        assert_eq!(a.camera.yaw.to_bits(), b.camera.yaw.to_bits());
        assert_eq!(a.camera.pitch.to_bits(), b.camera.pitch.to_bits());
        assert_eq!(a.camera.distance.to_bits(), b.camera.distance.to_bits());

        // Stepping 60 frames at speed == 1.0 agrees with step_to(1.0) within 1e-5 (not bit-exact
        // due to repeated f32 addition, while step_to itself is bit-exact and order-independent).
        let mut stepped = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        let mut jumped = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        stepped.apply_params("zoom=1.2&pitch=0.05");
        jumped.apply_params("zoom=1.2&pitch=0.05");
        for _ in 0..60 {
            stepped.step_deterministic(1.0 / 60.0);
        }
        jumped.step_to(1.0);
        assert!((stepped.camera.yaw - jumped.camera.yaw).abs() < 1e-5);
        assert!((stepped.camera.pitch - jumped.camera.pitch).abs() < 1e-6);
        assert!((stepped.camera.distance - jumped.camera.distance).abs() < 1e-6);

        // Wheel zoom preserves ambient auto-orbit (does not lock yaw).
        let yaw_before = stepped.camera.yaw;
        stepped.zoom_camera(1.10);
        stepped.step_deterministic(1.0);
        assert!((stepped.camera.yaw - yaw_before).abs() > 0.05);
    }

    #[test]
    fn reset_restores_default_seed_and_readouts() {
        let mut ctrl = DdsC6Controller::new(DdsC6Preset::LeakageGapCloud, false);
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
        ctrl.apply_params("preset=c6-drift-rollback-stairs&scenario=2&t=2.5");
        assert_eq!(ctrl.preset(), DdsC6Preset::DriftRollbackStairs);
        assert_eq!(ctrl.scenario_label(), "Ref · 2010/2011");
        ctrl.reset();
        assert_eq!(ctrl.preset(), DdsC6Preset::DriftRollbackStairs);
        assert_eq!(ctrl.scenario_label(), "Ref · 2008/2009");
        assert_eq!(ctrl.steps(), 0);

        // apply_params processes preset= first for order independence.
        let mut p1 = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        let mut p2 = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        p1.apply_params("scenario=2&preset=c6-drift-rollback-stairs");
        p2.apply_params("preset=c6-drift-rollback-stairs&scenario=2");
        assert_eq!(p1.preset(), p2.preset());
        assert_eq!(p1.scenario_label(), "Ref · 2010/2011");
        assert_eq!(p2.scenario_label(), "Ref · 2010/2011");
    }

    #[test]
    fn all_12_presets_have_4_distinct_active_scenarios() {
        for preset in ALL_PRESETS {
            let mut ctrl = DdsC6Controller::new(preset, false);
            let mut labels: Vec<&'static str> = Vec::with_capacity(4);
            let mut prev_batch_snap: Option<(Vec<f32>, Vec<f32>, Vec<f32>)> = None;
            let init_label = ctrl.scenario_label();
            let init_readout = ctrl.invariant_readout();
            for s in 0..4 {
                let lbl = ctrl.scenario_label();
                assert!(
                    !labels.contains(&lbl),
                    "{preset:?} scenario {s} repeated label {lbl:?}"
                );
                labels.push(lbl);
                let (_, b) = ctrl.prepare_scene();
                let snap = (b.solid_tris.clone(), b.glass_tris.clone(), b.lines.clone());
                if let Some(prev) = prev_batch_snap.as_ref() {
                    assert_ne!(
                        prev, &snap,
                        "{preset:?} scenario {s} did not change scene geometry"
                    );
                }
                prev_batch_snap = Some(snap);
                assert!(!ctrl.invariant_readout().is_empty());
                ctrl.cycle_scenario();
            }
            assert_eq!(ctrl.scenario_label(), init_label);
            assert_eq!(ctrl.invariant_readout(), init_readout);
        }
    }

    #[test]
    fn c6_round3_behavioral_and_safety_invariants() {
        // 1. step_deterministic preserves yaw override; reset restores speed=1.0; set_zoom clamps cleanly.
        let mut a = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        a.apply_params("yaw=0.25&speed=4&zoom=4");
        let yaw_req = a.camera.yaw;
        assert!((a.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);
        a.zoom_camera(1.0);
        assert!((a.camera.distance - CAMERA_MAX_DISTANCE).abs() < 1e-5);
        a.step_deterministic(0.5);
        assert!((a.camera.yaw - yaw_req).abs() < 1e-6);
        a.reset();
        assert!((a.speed - 1.0).abs() < 1e-6);

        // 2. S04 readout honestly names 5 nodes & 2 green in default scenario.
        let s04 = DdsC6Controller::new(DdsC6Preset::StageHoldDag, false);
        assert_eq!(
            s04.invariant_readout(),
            "5 nodes: 1 failed · 2 held · 2 green"
        );

        // 3. S05 readout reports exact computed detection % at r=1e-4 (not fabricated 1.00).
        let s05 = DdsC6Controller::new(DdsC6Preset::GateDetectionSurface, false);
        assert!(s05.invariant_readout().starts_with("r=1e-4: full "));
        assert!(!s05.invariant_readout().contains("1.00"));

        // 4. S10 unified [0.25, 1.00] domain keeps train==test > 0.72 right on the equality plane.
        assert!((leakage_acc_to_axis(0.25) - 0.0).abs() < 1e-6);
        assert!((leakage_acc_to_axis(1.00) - 1.0).abs() < 1e-6);
        assert!((leakage_acc_to_y(0.80) - (0.20 + leakage_acc_to_axis(0.80) * 2.55)).abs() < 1e-6);
        // Also cover negative-delta sign branch in format_leakage_readout.
        let mut s10 = DdsC6Controller::new(DdsC6Preset::LeakageGapCloud, false);
        s10.cache.leakage_pts = vec![(0.80, 0.75, false), (0.60, 0.60, true)];
        assert!(s10.invariant_readout().contains("-15pp"));

        // 5. S11 peak search inspects all 8x8 cells including ki=7, fi=7.
        let mut g = [[0.4_f32; 8]; 8];
        g[7][7] = 0.72;
        assert_eq!(find_baseline_grid_peak(&g), (7, 7));

        // 6. S12 stair heights encode Brier empirically (breaching v4 taller than passing v3).
        let mut s12 = DdsC6Controller::new(DdsC6Preset::DriftRollbackStairs, false);
        let (_, b12) = s12.prepare_scene();
        let max_y_at = |x_target: f32| -> f32 {
            b12.solid_tris
                .as_chunks::<VERTEX_FLOATS>()
                .0
                .iter()
                .filter(|v| (v[0] - x_target).abs() < 0.42 && (v[2] - 0.55).abs() < 0.42)
                .map(|v| v[1])
                .fold(0.0_f32, f32::max)
        };
        let v3_h = max_y_at(-3.0 + 2.0 * 1.20);
        let v4_h = max_y_at(-3.0 + 3.0 * 1.20);
        assert!(
            v4_h > v3_h + 0.20,
            "S12 breaching v4 height ({v4_h}) must visibly exceed v3 ({v3_h})"
        );
    }

    #[test]
    fn c6_zero_breach_drift_and_shared_scene_readouts() {
        // S12 zero-breach readout & scene omit rollback arc/orb cleanly.
        let mut s12 = DdsC6Controller::new(DdsC6Preset::DriftRollbackStairs, false);
        let (_, b_breach) = s12.prepare_scene();
        let breach_lines = b_breach.lines.len();
        let breach_tris = b_breach.solid_tris.len();
        s12.cache.drift.1 = [0.20, 0.21, 0.22, 0.23, 0.24, 0.22];
        assert_eq!(s12.invariant_readout(), "0 breach (all <= 0.25)");
        let mut zero_batch = SceneBatch::new();
        scenes_b::build_drift_rollback_stairs(&s12.cache, &s12.params, &mut zero_batch);
        assert!(zero_batch.lines.len() < breach_lines);
        assert!(zero_batch.solid_tris.len() < breach_tris);

        // S04/S07/S08/S09 readouts match shared scene helpers across all 4 scenarios.
        let mut s07 = DdsC6Controller::new(DdsC6Preset::ReceiptForkTree, false);
        let mut s08 = DdsC6Controller::new(DdsC6Preset::AndonParallelLines, false);
        let mut s09 = DdsC6Controller::new(DdsC6Preset::NestedEvalLoops, false);
        for s in 0..4u8 {
            assert!(s07
                .invariant_readout()
                .starts_with(&format!("Fork @ s{}", scenes_b::receipt_trunk_len(s))));
            match scenes_b::andon_halted_line(s) {
                None => assert!(s08.invariant_readout().contains("0 andon halts")),
                Some(idx) => assert!(s08
                    .invariant_readout()
                    .starts_with(&format!("Line {} stopped", idx + 1))),
            }
            let expected = scenes_b::nested_eval_focus(s).map_or("All", |(_, lbl)| lbl);
            assert!(s09.invariant_readout().ends_with(expected));
            s07.cycle_scenario();
            s08.cycle_scenario();
            s09.cycle_scenario();
        }
    }

    #[test]
    fn c6_studio_grid_axes_sci_exponent_and_preset_seed_reset() {
        // Non-integer half-extents still emit exact x=0 and z=0 amber origin axes.
        for (hx, hz, step) in [(4.2_f32, 3.6_f32, 0.7_f32), (3.8, 3.6, 0.65)] {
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
            assert_eq!(axes.len(), 2);
            assert!(axes.iter().any(|(a, b)| a[0] == 0.0 && b[0] == 0.0));
            assert!(axes.iter().any(|(a, b)| a[2] == 0.0 && b[2] == 0.0));
        }

        // Extreme scientific notation never loops / hangs; preset switch resets custom seed & speed.
        assert_eq!(parse_f32_simple("1e2147483647"), None);
        assert_eq!(parse_f32_simple("0e2147483647"), Some(0.0));
        assert_eq!(parse_f32_simple("1e-2147483647"), Some(0.0));
        let mut ctrl = DdsC6Controller::new(DdsC6Preset::ProposalShells, false);
        ctrl.apply_params("seed=1209&speed=2.5&scenario=2");
        assert_eq!(ctrl.db.seed, 1209);
        ctrl.apply_params("preset=c6-drift-rollback-stairs");
        assert_eq!(ctrl.db.seed, DEFAULT_SEED);
        assert!((ctrl.speed - 1.0).abs() < 1e-6);
        assert_eq!(ctrl.scenario_idx, 0);
        ctrl.apply_params("seed=1211&preset=c6-proposal-shells");
        assert_eq!(ctrl.db.seed, 1211);
        for (i, spec) in PRESET_SPECS.iter().enumerate() {
            assert_eq!(spec.preset as usize, i);
        }
        let mut o1 = DdsC6Controller::new(DdsC6Preset::ScoreVsComply, false);
        let mut o2 = DdsC6Controller::new(DdsC6Preset::ScoreVsComply, false);
        o1.apply_params("fail_day=5&scenario=2");
        o2.apply_params("scenario=2&fail_day=5");
        assert_eq!(o1.params.fail_day, 5);
        assert_eq!(o2.params.fail_day, 5);
    }
}
