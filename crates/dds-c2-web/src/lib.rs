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

use dds_sim_core::{SoccerDb, DEFAULT_SEED};

pub use math3d::{
    bounded_canvas_dims, capped_dpr, Camera3D, SceneBatch, Vec3, MAX_DPR, MIN_DPR, VERTEX_FLOATS,
};
pub use scenes_a::SceneParams;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "dds_c2_web.js";

/// Default DOM readout throttle interval (`4 Hz` = `250 ms`).
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 250.0;

/// All 11 bespoke Course 2 WebGL2 simulation presets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DdsC2Preset {
    PercentileStaircase,
    SkewTailsHist,
    LeagueBoxArray,
    HomeAdvantagePairs,
    RunningRateRibbon,
    PoissonFitBars,
    SeasonMonteCarloCloud,
    ConfounderPlanes,
    ZscoreShelf,
    LeagueZTerrain,
    BootstrapCloud,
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

impl DdsC2Preset {
    /// Canonical kebab-case slug matching `C1-C5-WEBGL-SIM-PLAN.md` §2.2.
    #[must_use]
    pub const fn slug(self) -> &'static str {
        match self {
            Self::PercentileStaircase => "c2-percentile-staircase",
            Self::SkewTailsHist => "c2-skew-tails-hist",
            Self::LeagueBoxArray => "c2-league-box-array",
            Self::HomeAdvantagePairs => "c2-home-advantage-pairs",
            Self::RunningRateRibbon => "c2-running-rate-ribbon",
            Self::PoissonFitBars => "c2-poisson-fit-bars",
            Self::SeasonMonteCarloCloud => "c2-season-monte-carlo-cloud",
            Self::ConfounderPlanes => "c2-confounder-planes",
            Self::ZscoreShelf => "c2-zscore-shelf",
            Self::LeagueZTerrain => "c2-league-z-terrain",
            Self::BootstrapCloud => "c2-bootstrap-cloud",
        }
    }

    /// Parse `data-sim-preset` (`kebab-case` or `snake_case`).
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "c2-percentile-staircase" | "c2_percentile_staircase" => {
                Some(Self::PercentileStaircase)
            }
            "c2-skew-tails-hist" | "c2_skew_tails_hist" => Some(Self::SkewTailsHist),
            "c2-league-box-array" | "c2_league_box_array" => Some(Self::LeagueBoxArray),
            "c2-home-advantage-pairs" | "c2_home_advantage_pairs" => Some(Self::HomeAdvantagePairs),
            "c2-running-rate-ribbon" | "c2_running_rate_ribbon" => Some(Self::RunningRateRibbon),
            "c2-poisson-fit-bars" | "c2_poisson_fit_bars" => Some(Self::PoissonFitBars),
            "c2-season-monte-carlo-cloud" | "c2_season_monte_carlo_cloud" => {
                Some(Self::SeasonMonteCarloCloud)
            }
            "c2-confounder-planes" | "c2_confounder_planes" => Some(Self::ConfounderPlanes),
            "c2-zscore-shelf" | "c2_zscore_shelf" => Some(Self::ZscoreShelf),
            "c2-league-z-terrain" | "c2_league_z_terrain" => Some(Self::LeagueZTerrain),
            "c2-bootstrap-cloud" | "c2_bootstrap_cloud" => Some(Self::BootstrapCloud),
            _ => None,
        }
    }

    /// Accessible default `aria-label`.
    #[must_use]
    pub const fn aria_label(self) -> &'static str {
        match self {
            Self::PercentileStaircase => {
                "3D empirical CDF staircase of match goals sliced by 25th, 50th, and 75th percentile planes"
            }
            Self::SkewTailsHist => {
                "3D extruded player rating histogram showing physical distance between mean and median"
            }
            Self::LeagueBoxArray => {
                "3D side-by-side box-and-whisker array across 11 soccer leagues with floating outliers"
            }
            Self::HomeAdvantagePairs => {
                "3D paired home-win and away-win pillars per league capped with Wilson 95 percent intervals"
            }
            Self::RunningRateRibbon => {
                "3D cumulative home-win rate path with narrowing Wilson 95 percent confidence ribbon"
            }
            Self::PoissonFitBars => {
                "3D fitted Poisson PMF bars alongside observed European soccer goal frequencies"
            }
            Self::SeasonMonteCarloCloud => {
                "3D Monte Carlo cloud of 1000 seeded Poisson seasons with mean and one-SD ellipsoid"
            }
            Self::ConfounderPlanes => {
                "3D scatter cloud comparing pooled regression plane against within-league slope planes"
            }
            Self::ZscoreShelf => {
                "3D player z-score ranking shelf dynamically re-sorting as overall and potential weights shift"
            }
            Self::LeagueZTerrain => {
                "3D league by season goals z-score heightfield terrain sliced by a zero equilibrium plane"
            }
            Self::BootstrapCloud => {
                "3D cloud of 2000 bootstrap resamples of match rates enclosed by a 95 percent interval box"
            }
        }
    }

    /// Curated studio framing camera per preset.
    #[must_use]
    pub fn default_camera(self) -> Camera3D {
        match self {
            Self::PercentileStaircase => Camera3D::new(0.48, 0.34, 8.6, Vec3::new(0.0, 1.35, 0.0)),
            Self::SkewTailsHist => Camera3D::new(0.36, 0.30, 8.8, Vec3::new(0.0, 1.35, 0.20)),
            Self::LeagueBoxArray => Camera3D::new(0.28, 0.28, 9.6, Vec3::new(0.0, 1.35, 0.0)),
            Self::HomeAdvantagePairs => Camera3D::new(0.48, 0.44, 9.8, Vec3::new(0.0, 1.20, 0.0)),
            Self::RunningRateRibbon => Camera3D::new(0.42, 0.36, 9.2, Vec3::new(0.0, 1.35, 0.0)),
            Self::PoissonFitBars => Camera3D::new(0.38, 0.36, 8.4, Vec3::new(0.0, 1.25, 0.0)),
            Self::SeasonMonteCarloCloud => {
                Camera3D::new(0.56, 0.34, 7.2, Vec3::new(0.0, 1.45, 0.0))
            }
            Self::ConfounderPlanes => Camera3D::new(-0.32, 0.34, 8.8, Vec3::new(0.0, 1.55, 0.0)),
            Self::ZscoreShelf => Camera3D::new(0.26, 0.30, 9.2, Vec3::new(0.0, 1.30, 0.15)),
            Self::LeagueZTerrain => Camera3D::new(0.64, 0.44, 9.4, Vec3::new(0.0, 1.15, 0.0)),
            Self::BootstrapCloud => Camera3D::new(0.54, 0.34, 7.6, Vec3::new(0.0, 1.50, 0.0)),
        }
    }

    /// Slow ambient orbit speed (radians/sec) during free playback.
    #[must_use]
    pub const fn auto_orbit_rate(self) -> f32 {
        match self {
            Self::SeasonMonteCarloCloud | Self::ConfounderPlanes | Self::BootstrapCloud => 0.18,
            Self::LeagueZTerrain | Self::PercentileStaircase | Self::HomeAdvantagePairs => 0.14,
            Self::SkewTailsHist | Self::LeagueBoxArray | Self::PoissonFitBars => 0.10,
            Self::RunningRateRibbon | Self::ZscoreShelf => 0.08,
        }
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

impl CachedData {
    fn build(preset: DdsC2Preset, db: &SoccerDb) -> Self {
        match preset {
            DdsC2Preset::PercentileStaircase => Self::Ecdf(stats::compute_ecdf_goals(db)),
            DdsC2Preset::SkewTailsHist => Self::Hist(stats::compute_rating_histogram(db)),
            DdsC2Preset::LeagueBoxArray => Self::Boxes(stats::compute_league_boxes(db)),
            DdsC2Preset::HomeAdvantagePairs => {
                Self::HomeAway(stats::compute_home_advantage_pairs(db))
            }
            DdsC2Preset::RunningRateRibbon => Self::Ribbon(stats::compute_running_rate_ribbon(db)),
            DdsC2Preset::PoissonFitBars => Self::Poisson(stats::compute_poisson_fit(db)),
            DdsC2Preset::SeasonMonteCarloCloud => {
                Self::MonteCarlo(stats::simulate_monte_carlo_seasons(db, db.seed, 1000))
            }
            DdsC2Preset::ConfounderPlanes => Self::Confounder(stats::compute_confounder_data(db)),
            DdsC2Preset::ZscoreShelf => Self::ZScores(stats::compute_top_player_zscores(db)),
            DdsC2Preset::LeagueZTerrain => {
                Self::LeagueZ(Box::new(stats::compute_league_z_matrix(db)))
            }
            DdsC2Preset::BootstrapCloud => {
                Self::Bootstrap(stats::compute_bootstrap_cloud(db, db.seed, 2000))
            }
        }
    }
}

const FLAG_PLAYING: u8 = 1 << 0;
const FLAG_REDUCED: u8 = 1 << 1;
const FLAG_DRAGGING: u8 = 1 << 2;
const FLAG_DIRTY: u8 = 1 << 3;
const FLAG_FIRST_FRAME: u8 = 1 << 4;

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
    pub const fn preset(&self) -> DdsC2Preset {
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
        let weights = [0.50_f32, 0.70, 0.30, 0.85];
        self.params.weight_override = Some(weights[usize::from(self.scenario_idx)]);
        self.params.z_mode = self.scenario_idx.is_multiple_of(2);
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
            "bar_scale" | "step_rise" | "season_count" | "points" => {
                self.params.bar_scale = Some(num.clamp(0.0, 2.0));
            }
            "plane_sweep" | "path_len" | "plane_pooled" => {
                self.params.plane_sweep = Some(num.clamp(0.0, 1.0));
            }
            "explode" | "ellipse" | "box" | "outliers" | "cap" => {
                self.params.explode = Some(num.clamp(0.0, 1.0));
            }
            "merge" | "obs_bars" | "plane_within" => {
                self.params.merge = Some(num.clamp(0.0, 1.0));
            }
            "height" | "ribbon_w" => self.params.height = Some(num.clamp(0.0, 2.0)),
            "weight" => self.params.weight_override = Some(num.clamp(0.0, 1.0)),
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
                if let Some(p) = DdsC2Preset::from_attr(val) {
                    self.preset = p;
                    self.camera = p.default_camera();
                    self.cached = CachedData::build(p, &self.db);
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
            "mode" => self.params.z_mode = !val.eq_ignore_ascii_case("raw"),
            "step" => {
                let n = parse_u32_simple(val).unwrap_or(0).min(600);
                for _ in 0..n {
                    self.step_deterministic(1.0 / 60.0);
                }
            }
            "seed" => {
                if let Some(s) = parse_u32_simple(val) {
                    self.db = SoccerDb::generate(u64::from(s));
                    self.cached = CachedData::build(self.preset, &self.db);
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
            CachedData::Ecdf(e) => {
                s.push_str("P50=");
                push_fixed2(&mut s, e.p50);
                s.push_str(" · n=");
                push_u32(&mut s, e.total_matches);
            }
            CachedData::Hist(h) => {
                s.push_str("mean=");
                push_fixed2(&mut s, h.mean);
                s.push_str(" · med=");
                push_fixed2(&mut s, h.median);
            }
            CachedData::Boxes(b) => {
                s.push_str("11 leagues · Q1/Med/Q3=");
                push_fixed2(&mut s, b[0].median);
            }
            CachedData::HomeAway(p) => {
                s.push_str("Home=");
                push_fixed2(&mut s, p[0].home_rate * 100.0);
                s.push_str("% vs Away=");
                push_fixed2(&mut s, p[0].away_rate * 100.0);
                s.push('%');
            }
            CachedData::Ribbon(r) => {
                let last = r[r.len() - 1];
                s.push_str("p=");
                push_fixed2(&mut s, last.rate * 100.0);
                s.push_str("% ±");
                push_fixed2(&mut s, last.ci_half_width * 100.0);
                s.push('%');
            }
            CachedData::Poisson(po) => {
                s.push_str("Poisson lambda=");
                push_fixed2(&mut s, po.lambda);
                s.push_str(" (k=0..7)");
            }
            CachedData::MonteCarlo(mc) => {
                s.push_str("1000 seasons · HW=");
                push_fixed2(&mut s, mc.mean_hw);
                s.push_str(" ±");
                push_fixed2(&mut s, mc.sd_hw);
            }
            CachedData::Confounder(cf) => {
                s.push_str("Pooled slope=");
                push_fixed2(&mut s, cf.pooled_slope);
                s.push_str(" · 11 leagues");
            }
            CachedData::ZScores(z) => {
                s.push_str("Top ");
                push_u32(&mut s, z.len() as u32);
                s.push_str(" players · z-rank");
            }
            CachedData::LeagueZ(m) => {
                s.push_str("11x8 z-grid · ENG z=");
                push_fixed2(&mut s, m.z_scores[0][0]);
            }
            CachedData::Bootstrap(b) => {
                s.push_str("B=");
                push_u32(&mut s, b.samples.len() as u32);
                s.push_str(" · 95% CI [");
                push_fixed2(&mut s, b.ci_lo[0]);
                s.push(',');
                push_fixed2(&mut s, b.ci_hi[0]);
                s.push(']');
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
            CachedData::Ecdf(e) => {
                scenes_a::build_percentile_staircase(e, &self.params, &mut self.batch);
            }
            CachedData::Hist(h) => {
                scenes_a::build_skew_tails_hist(h, &self.params, &mut self.batch);
            }
            CachedData::Boxes(b) => {
                scenes_a::build_league_box_array(b, &self.params, &mut self.batch);
            }
            CachedData::HomeAway(p) => {
                scenes_a::build_home_advantage_pairs(p, &self.params, &mut self.batch);
            }
            CachedData::Ribbon(r) => {
                scenes_a::build_running_rate_ribbon(r, &self.params, &mut self.batch);
            }
            CachedData::Poisson(po) => {
                scenes_a::build_poisson_fit_bars(po, &self.params, &mut self.batch);
            }
            CachedData::MonteCarlo(mc) => {
                scenes_b::build_season_monte_carlo_cloud(mc, &self.params, &mut self.batch);
            }
            CachedData::Confounder(cf) => {
                scenes_b::build_confounder_planes(cf, &self.params, &mut self.batch);
            }
            CachedData::ZScores(z) => {
                scenes_b::build_zscore_shelf(z, &self.params, &mut self.batch);
            }
            CachedData::LeagueZ(m) => {
                scenes_b::build_league_z_terrain(m, &self.params, &mut self.batch);
            }
            CachedData::Bootstrap(b) => {
                scenes_b::build_bootstrap_cloud(b, &self.params, &mut self.batch);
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
            assert_ne!(ctrl.invariant_readout(), "");
            assert!(ctrl.metric_readout().contains("seed=1208"));
        }
        assert_eq!(DdsC2Preset::from_attr("unknown"), None);
    }

    #[test]
    fn controller_lifecycle_params_embed_and_boot_js() {
        let mut ctrl = DdsC2Controller::new(DdsC2Preset::PercentileStaircase, true);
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

        ctrl.apply_params(
            "preset=bad&seed=bad&preset=c2-league-z-terrain&scenario=1&league=FRA&mode=raw&speed=2.0&t=2.0\
             &bar_scale=0.8&plane_sweep=0.6&explode=0.7&merge=0.5&height=1.1&weight=0.7\
             &orbit_deg=30&yaw=+0.1&pitch=-0.05&zoom=1.1&step=3&seed=1209&bad=xyz&noop",
        );
        assert_eq!(ctrl.preset(), DdsC2Preset::LeagueZTerrain);
        assert_eq!(ctrl.scenario_label(), "EUR · 11 Leagues");
        let (_c, b) = ctrl.prepare_scene();
        assert!(b.total_vertices() > 100);
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
        assert_eq!(ctrl.steps_text(), "0");

        // Cover negative push_fixed2, parse_u32_simple empty/non-digit, parse_f32_simple empty/bad.
        let mut neg_buf = String::new();
        push_fixed2(&mut neg_buf, -1.25);
        assert_eq!(neg_buf, "-1.25");
        assert_eq!(parse_u32_simple(""), None);
        assert_eq!(parse_u32_simple("12a"), None);
        assert_eq!(parse_f32_simple(""), None);
        assert_eq!(parse_f32_simple("1.2.3"), None);

        // Cover zscore shelf rank-swap and merge-driven weight branches explicitly.
        let mut zs = DdsC2Controller::new(DdsC2Preset::ZscoreShelf, false);
        zs.apply_params("merge=0.65&t=1.2");
        let _ = zs.prepare_scene();
        zs.apply_params("weight=0.95&t=1.8");
        let _ = zs.prepare_scene();
        zs.apply_params("weight=0.05&t=2.4");
        let _ = zs.prepare_scene();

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
        assert!(boot_js(DEFAULT_LOADER_FILENAME).is_ok());
        assert!(boot_js("bad.txt").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bad/name.js").is_err());
    }
}
