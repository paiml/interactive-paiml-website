//! Tron Lightcycles (`tron-cycles-2d`) with trail occupancy exclusion and `APR1` `PolicyMlp` lookahead.

use crate::apr::{PolicyMlp, HIDDEN_DIM, INPUT_DIM, OUTPUT_DIM};
use crate::common::{
    check_param_range, clamp_f64_or, fmt_fixed2, parse_f64_decimal, parse_kv_pairs, GameStatus,
    InputState, Key, Rng,
};

pub const GRID_W: i32 = 40;
pub const GRID_H: i32 = 24;
pub const GRID_LEN: usize = (GRID_W as usize) * (GRID_H as usize);
pub const CELL_PX: f64 = 12.0;
pub const ARENA_LEFT: f64 = 24.0;
pub const ARENA_TOP: f64 = 44.0;

pub const SPEED_MIN: f64 = 6.0;
pub const SPEED_MAX: f64 = 18.0;
pub const LOOKAHEAD_MIN: f64 = 2.0;
pub const LOOKAHEAD_MAX: f64 = 12.0;
pub const WEIGHT_MIN: f64 = -6.0;
pub const WEIGHT_MAX: f64 = 6.0;
pub const DEFAULT_W0: f64 = 2.40;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up = 0,
    Right = 1,
    Down = 2,
    Left = 3,
}

impl Dir {
    pub const fn delta(self) -> (i32, i32) {
        match self {
            Self::Up => (0, -1),
            Self::Right => (1, 0),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
        }
    }

    pub const fn turn_left(self) -> Self {
        match self {
            Self::Up => Self::Left,
            Self::Right => Self::Up,
            Self::Down => Self::Right,
            Self::Left => Self::Down,
        }
    }

    pub const fn turn_right(self) -> Self {
        match self {
            Self::Up => Self::Right,
            Self::Right => Self::Down,
            Self::Down => Self::Left,
            Self::Left => Self::Up,
        }
    }

    pub const fn opposite(self) -> Self {
        match self {
            Self::Up => Self::Down,
            Self::Right => Self::Left,
            Self::Down => Self::Up,
            Self::Left => Self::Right,
        }
    }
}

/// Deterministic `6 -> 8 tanh -> 4 sigmoid` lookahead steering policy (`412 B` `APR1` blob).
pub fn default_tron_policy() -> PolicyMlp {
    let w1: [[f32; INPUT_DIM]; HIDDEN_DIM] = [
        [2.40, -0.45, -0.45, 0.25, 0.00, 0.15],
        [-0.35, 2.20, -0.80, -0.15, 0.25, 1.35],
        [-0.35, -0.80, 2.20, 0.15, -0.25, -1.35],
        [1.10, 0.65, 0.65, -0.40, 0.40, 0.00],
        [-1.80, 1.40, 0.20, 0.30, -0.20, 0.90],
        [-1.80, 0.20, 1.40, -0.30, 0.20, -0.90],
        [0.40, 0.30, -0.30, 1.20, 0.85, 0.50],
        [0.40, -0.30, 0.30, -1.20, -0.85, -0.50],
    ];
    let b1: [f32; HIDDEN_DIM] = [-0.20, -0.15, -0.15, 0.10, 0.25, 0.25, 0.00, 0.00];
    let w2: [[f32; HIDDEN_DIM]; OUTPUT_DIM] = [
        [2.10, -0.40, -0.40, 0.90, -1.10, -1.10, 0.25, 0.25],
        [-0.60, 2.05, -0.75, 0.25, 1.35, -0.50, 0.45, -0.35],
        [-0.60, -0.75, 2.05, 0.25, -0.50, 1.35, -0.35, 0.45],
        [0.50, 0.35, 0.35, 0.80, 0.20, 0.20, 0.60, 0.60],
    ];
    let b2: [f32; OUTPUT_DIM] = [0.35, 0.05, 0.05, -0.10];
    PolicyMlp::from_layers(w1, b1, w2, b2)
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TronParams {
    pub grid_speed: f64,
    pub lookahead_depth: f64,
    pub mlp_w0: f64,
    pub trail_check: f64,
}

impl Default for TronParams {
    fn default() -> Self {
        Self {
            grid_speed: 11.0,
            lookahead_depth: 6.0,
            mlp_w0: DEFAULT_W0,
            trail_check: 1.0,
        }
    }
}

impl TronParams {
    pub fn to_spec(self) -> String {
        format!(
            "grid_speed={}\nlookahead_depth={}\nmlp_w0={}\ntrail_check={}",
            fmt_fixed2(self.grid_speed),
            fmt_fixed2(self.lookahead_depth),
            fmt_fixed2(self.mlp_w0),
            fmt_fixed2(self.trail_check),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 4] = ["grid_speed", "lookahead_depth", "mlp_w0", "trail_check"];
        let mut slots = [None; 4];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = Some(
                parse_f64_decimal(&v)
                    .ok_or_else(|| format!("invalid numeric value for '{k}': '{v}'"))?,
            );
        }
        Ok(Self {
            grid_speed: slots[0].ok_or("missing/invalid grid_speed")?,
            lookahead_depth: slots[1].ok_or("missing/invalid lookahead_depth")?,
            mlp_w0: slots[2].ok_or("missing/invalid mlp_w0")?,
            trail_check: slots[3].ok_or("missing/invalid trail_check")?,
        })
    }

    pub fn violation_reason(&self) -> Option<String> {
        for (name, val, lo, hi) in [
            ("grid_speed", self.grid_speed, SPEED_MIN, SPEED_MAX),
            (
                "lookahead_depth",
                self.lookahead_depth,
                LOOKAHEAD_MIN,
                LOOKAHEAD_MAX,
            ),
            ("mlp_w0", self.mlp_w0, WEIGHT_MIN, WEIGHT_MAX),
        ] {
            if let Err(e) = check_param_range(name, val, lo, hi) {
                return Some(e);
            }
        }
        if !self.trail_check.is_finite() || (self.trail_check - 1.0).abs() > 1e-6 {
            return Some(format!(
                "trail_check={} disables trail occupancy exclusion (must be 1.00)",
                fmt_fixed2(self.trail_check)
            ));
        }
        None
    }
}

#[derive(Clone, Debug)]
pub struct TronGame {
    pub params: TronParams,
    pub policy: PolicyMlp,
    pub apr_loaded: bool,
    pub apr_error: Option<String>,
    pub grid: Vec<u8>,
    pub player_x: i32,
    pub player_y: i32,
    pub player_dir: Dir,
    pub rival_x: i32,
    pub rival_y: i32,
    pub rival_dir: Dir,
    pub player_score: u32,
    pub rival_score: u32,
    pub round: u32,
    pub winner: u8,
    pub trail_overlap: bool,
    pub last_obs: [f32; INPUT_DIM],
    pub last_out: [f32; OUTPUT_DIM],
    pub steps: u64,
    pub status: GameStatus,
    accum: f64,
    rng: Rng,
}

impl TronGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            params: TronParams::default(),
            policy: default_tron_policy(),
            apr_loaded: false,
            apr_error: None,
            grid: vec![0u8; GRID_LEN],
            player_x: 8,
            player_y: GRID_H / 2,
            player_dir: Dir::Right,
            rival_x: GRID_W - 9,
            rival_y: GRID_H / 2,
            rival_dir: Dir::Left,
            player_score: 0,
            rival_score: 0,
            round: 1,
            winner: 0,
            trail_overlap: false,
            last_obs: [0.0; INPUT_DIM],
            last_out: [0.5; OUTPUT_DIM],
            steps: 0,
            status: GameStatus::Playing,
            accum: 0.0,
            rng: Rng::new(seed),
        };
        g.start_round();
        g
    }

    pub fn reset(&mut self, seed: u64) {
        self.rng = Rng::new(seed);
        self.player_score = 0;
        self.rival_score = 0;
        self.round = 1;
        self.steps = 0;
        self.accum = 0.0;
        self.start_round();
    }

    fn start_round(&mut self) {
        self.grid.fill(0);
        self.player_x = 8;
        self.player_y = GRID_H / 2;
        self.player_dir = Dir::Right;
        self.rival_x = GRID_W - 9;
        self.rival_y = GRID_H / 2;
        self.rival_dir = Dir::Left;
        self.winner = 0;
        self.trail_overlap = false;
        self.status = GameStatus::Playing;
        self.set_cell(self.player_x, self.player_y, 1);
        self.set_cell(self.rival_x, self.rival_y, 2);
        let obs = self.build_obs(
            self.rival_x,
            self.rival_y,
            self.rival_dir,
            self.player_x,
            self.player_y,
        );
        self.last_obs = obs;
        self.last_out = self.policy.forward(&obs);
    }

    #[inline]
    pub fn in_bounds(x: i32, y: i32) -> bool {
        (0..GRID_W).contains(&x) && (0..GRID_H).contains(&y)
    }

    #[inline]
    pub fn cell(&self, x: i32, y: i32) -> u8 {
        if !Self::in_bounds(x, y) {
            return 3;
        }
        self.grid[(y as usize) * (GRID_W as usize) + (x as usize)]
    }

    #[inline]
    fn set_cell(&mut self, x: i32, y: i32, val: u8) {
        if Self::in_bounds(x, y) {
            self.grid[(y as usize) * (GRID_W as usize) + (x as usize)] = val;
        }
    }

    pub fn apply_params(&mut self, params: TronParams) {
        self.params = params;
        self.policy.weights[0] = params.mlp_w0 as f32;
    }

    pub fn apply_apr_result(&mut self, res: Result<PolicyMlp, &'static str>) {
        match res {
            Ok(mut brain) => {
                brain.weights[0] = self.params.mlp_w0 as f32;
                self.policy = brain;
                self.apr_loaded = true;
                self.apr_error = None;
            }
            Err(err) => {
                self.apr_loaded = false;
                self.apr_error = Some(err.to_string());
            }
        }
    }

    pub fn weights_valid(&self) -> bool {
        self.policy
            .weights
            .iter()
            .all(|&w| w.is_finite() && (WEIGHT_MIN as f32..=WEIGHT_MAX as f32).contains(&w))
    }

    pub fn trail_count(&self) -> usize {
        self.grid.iter().filter(|&&c| c != 0).count()
    }

    pub fn heads_valid(&self) -> bool {
        Self::in_bounds(self.player_x, self.player_y)
            && Self::in_bounds(self.rival_x, self.rival_y)
            && !(self.player_x == self.rival_x && self.player_y == self.rival_y)
    }

    pub fn invariant_ok(&self) -> bool {
        self.params.violation_reason().is_none()
            && self.apr_error.is_none()
            && self.weights_valid()
            && self.heads_valid()
            && !self.trail_overlap
    }

    fn falsification_reason(&self) -> Option<String> {
        self.params
            .violation_reason()
            .or_else(|| self.apr_error.clone())
            .or_else(|| {
                (!self.weights_valid())
                    .then(|| "APR1 PolicyMlp weight outside [-6.00, 6.00]".to_string())
            })
            .or_else(|| {
                (self.trail_overlap || !self.heads_valid())
                    .then(|| "trail occupancy exclusion violated".to_string())
            })
    }

    pub fn invariant_text(&self) -> String {
        if let Some(reason) = self.falsification_reason() {
            return format!("FALSIFIED: {reason}");
        }
        let tag = if self.apr_loaded { "APR1" } else { "MLP" };
        format!(
            "OK: trail_excl=1 {tag}=OK w0={} look={} trails={}",
            fmt_fixed2(self.params.mlp_w0),
            fmt_fixed2(self.params.lookahead_depth),
            self.trail_count()
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "Human" };
        let state = match self.winner {
            1 => "WIN",
            2 => "LOSS",
            3 => "DRAW",
            _ => "LIVE",
        };
        format!(
            "Mode:{mode} R{} P1:{} AI:{} [{state}]",
            self.round, self.player_score, self.rival_score
        )
    }

    fn safe_lookahead(&self) -> f64 {
        if self.params.lookahead_depth.is_finite() {
            self.params.lookahead_depth.clamp(1.0, LOOKAHEAD_MAX)
        } else {
            TronParams::default().lookahead_depth
        }
    }

    pub fn ray_clearance(&self, x: i32, y: i32, dir: Dir) -> i32 {
        let max_d = self.safe_lookahead().round() as i32;
        let (dx, dy) = dir.delta();
        let mut dist = 0;
        let mut cx = x;
        let mut cy = y;
        while dist < max_d {
            cx += dx;
            cy += dy;
            if self.cell(cx, cy) != 0 {
                break;
            }
            dist += 1;
        }
        dist
    }

    fn local_open_count(&self, x: i32, y: i32, dir: Dir) -> i32 {
        let (dx, dy) = dir.delta();
        let sx = x + dx;
        let sy = y + dy;
        if self.cell(sx, sy) != 0 {
            return 0;
        }
        let mut count = 1;
        for d in [dir, dir.turn_left(), dir.turn_right()] {
            let (ox, oy) = d.delta();
            if self.cell(sx + ox, sy + oy) == 0 {
                count += 1;
            }
        }
        count
    }

    fn build_obs(&self, x: i32, y: i32, dir: Dir, opp_x: i32, opp_y: i32) -> [f32; INPUT_DIM] {
        let denom = self.safe_lookahead() as f32;
        let fwd = (self.ray_clearance(x, y, dir) as f32 / denom) * 2.0 - 1.0;
        let left = (self.ray_clearance(x, y, dir.turn_left()) as f32 / denom) * 2.0 - 1.0;
        let right = (self.ray_clearance(x, y, dir.turn_right()) as f32 / denom) * 2.0 - 1.0;
        let dx = ((opp_x - x) as f32 / (GRID_W as f32)).clamp(-1.0, 1.0);
        let dy = ((opp_y - y) as f32 / (GRID_H as f32)).clamp(-1.0, 1.0);
        let l_open = self.local_open_count(x, y, dir.turn_left()) as f32;
        let r_open = self.local_open_count(x, y, dir.turn_right()) as f32;
        let flood = ((l_open - r_open) / 4.0).clamp(-1.0, 1.0);
        [fwd, left, right, dx, dy, flood]
    }

    fn choose_ai_dir(&mut self, x: i32, y: i32, dir: Dir, opp_x: i32, opp_y: i32) -> Dir {
        let obs = self.build_obs(x, y, dir, opp_x, opp_y);
        let out = self.policy.forward(&obs);
        self.last_obs = obs;
        self.last_out = out;

        let candidates = [dir, dir.turn_left(), dir.turn_right()];
        let mut best_dir = dir;
        let mut best_score = f32::NEG_INFINITY;
        for (i, &cand) in candidates.iter().enumerate() {
            let (dx, dy) = cand.delta();
            let free_now = self.cell(x + dx, y + dy) == 0;
            let clear = self.ray_clearance(x, y, cand) as f32;
            let open = self.local_open_count(x, y, cand) as f32;
            let jitter = ((self.rng.next_u64() & 0xff) as f32) * 0.0005;
            let base = if free_now { 10.0 } else { -10.0 };
            let score = base + out[i] * 3.0 + clear * 0.45 + open * 0.35 + jitter;
            if score > best_score {
                best_score = score;
                best_dir = cand;
            }
        }
        best_dir
    }

    pub fn steer_human(&mut self, target: Dir) {
        let check_on = (self.params.trail_check - 1.0).abs() <= 1e-6;
        if check_on && target == self.player_dir.opposite() {
            return;
        }
        self.player_dir = target;
    }

    pub fn handle_tap(&mut self, arena_x: f64, arena_y: f64) -> bool {
        let px = ARENA_LEFT + (f64::from(self.player_x) + 0.5) * CELL_PX;
        let py = ARENA_TOP + (f64::from(self.player_y) + 0.5) * CELL_PX;
        let dx = arena_x - px;
        let dy = arena_y - py;
        let dir = if dx.abs() >= dy.abs() {
            if dx >= 0.0 {
                Dir::Right
            } else {
                Dir::Left
            }
        } else if dy >= 0.0 {
            Dir::Down
        } else {
            Dir::Up
        };
        self.steer_human(dir);
        true
    }

    fn apply_human_input(&mut self, input: InputState) {
        const BINDINGS: [(Key, Dir); 4] = [
            (Key::Up, Dir::Up),
            (Key::Down, Dir::Down),
            (Key::Left, Dir::Left),
            (Key::Right, Dir::Right),
        ];
        if let Some((_, dir)) = BINDINGS.iter().find(|&&(k, _)| input.is_held(k)) {
            self.steer_human(*dir);
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status == GameStatus::GameOver {
            if input.is_held(Key::Action) || input.was_pressed(Key::Action) {
                self.round += 1;
                self.start_round();
            }
            return;
        }
        if !ai_mode {
            self.apply_human_input(input);
        }

        let speed = self.params.grid_speed.clamp(1.0, 40.0);
        let tick_dt = 1.0 / speed;
        self.accum += dt.clamp(0.0, 0.1);
        while self.accum >= tick_dt && self.status == GameStatus::Playing {
            self.accum -= tick_dt;
            self.tick(ai_mode);
        }
    }

    fn resolve_crash(&mut self, p_crash: bool, r_crash: bool) {
        self.status = GameStatus::GameOver;
        match (p_crash, r_crash) {
            (true, true) => self.winner = 3,
            (false, true) => {
                self.winner = 1;
                self.player_score += 1;
            }
            _ => {
                self.winner = 2;
                self.rival_score += 1;
            }
        }
    }

    fn next_pos(x: i32, y: i32, dir: Dir) -> (i32, i32) {
        let (dx, dy) = dir.delta();
        (x + dx, y + dy)
    }

    fn eval_crashes(&mut self, next_p: (i32, i32), next_r: (i32, i32)) -> (bool, bool) {
        let check_on = (self.params.trail_check - 1.0).abs() <= 1e-6;
        let head_on = next_p == next_r;
        let p_occ = self.cell(next_p.0, next_p.1) != 0;
        let r_occ = self.cell(next_r.0, next_r.1) != 0;
        self.trail_overlap |= !check_on && (p_occ || r_occ);
        let hit = |pos: (i32, i32), occ: bool| {
            !Self::in_bounds(pos.0, pos.1) || head_on || (check_on && occ)
        };
        (hit(next_p, p_occ), hit(next_r, r_occ))
    }

    fn tick(&mut self, ai_mode: bool) {
        if ai_mode {
            self.player_dir = self.choose_ai_dir(
                self.player_x,
                self.player_y,
                self.player_dir,
                self.rival_x,
                self.rival_y,
            );
        }
        self.rival_dir = self.choose_ai_dir(
            self.rival_x,
            self.rival_y,
            self.rival_dir,
            self.player_x,
            self.player_y,
        );

        let next_p = Self::next_pos(self.player_x, self.player_y, self.player_dir);
        let next_r = Self::next_pos(self.rival_x, self.rival_y, self.rival_dir);
        let (p_crash, r_crash) = self.eval_crashes(next_p, next_r);
        self.steps += 1;
        if p_crash || r_crash {
            self.resolve_crash(p_crash, r_crash);
            return;
        }

        (self.player_x, self.player_y) = next_p;
        (self.rival_x, self.rival_y) = next_r;
        self.set_cell(next_p.0, next_p.1, 1);
        self.set_cell(next_r.0, next_r.1, 2);
    }
}

/// Project both parameters and dynamical trail/policy state back onto the verified manifold.
pub fn project_and_recover(params: &mut TronParams, game: &mut TronGame) {
    let def = TronParams::default();
    params.grid_speed = clamp_f64_or(params.grid_speed, SPEED_MIN, SPEED_MAX, def.grid_speed);
    params.lookahead_depth = clamp_f64_or(
        params.lookahead_depth,
        LOOKAHEAD_MIN,
        LOOKAHEAD_MAX,
        def.lookahead_depth,
    );
    params.mlp_w0 = clamp_f64_or(params.mlp_w0, WEIGHT_MIN, WEIGHT_MAX, DEFAULT_W0);
    params.trail_check = 1.0;

    let fallback = default_tron_policy();
    for (w, &fb) in game.policy.weights.iter_mut().zip(fallback.weights.iter()) {
        *w = if w.is_finite() {
            w.clamp(WEIGHT_MIN as f32, WEIGHT_MAX as f32)
        } else {
            fb
        };
    }
    game.policy.weights[0] = params.mlp_w0 as f32;
    game.params = *params;
    game.apr_error = None;

    if game.trail_overlap || !game.heads_valid() {
        game.start_round();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dir_turns_and_opposites_cover_all_four_cardinals() {
        for d in [Dir::Up, Dir::Right, Dir::Down, Dir::Left] {
            assert_eq!(d.turn_left().turn_right(), d);
            assert_eq!(d.turn_right().turn_left(), d);
            assert_eq!(d.opposite().opposite(), d);
            assert_eq!(d.turn_left().turn_left(), d.opposite());
            let (dx, dy) = d.delta();
            assert_eq!(dx.abs() + dy.abs(), 1);
        }
    }

    #[test]
    fn params_parse_validate_and_falsify_all_fields() {
        let def = TronParams::default();
        assert!(def.violation_reason().is_none());
        let rt = TronParams::from_spec(&def.to_spec()).expect("roundtrip");
        assert_eq!(rt, def);

        assert!(TronParams::from_spec("grid_speed=bad").is_err());
        assert!(TronParams::from_spec("bogus=1").is_err());
        assert!(TronParams::from_spec("").is_err());
        assert!(TronParams::from_spec("grid_speed=11.00\nlookahead_depth=6.00").is_err());

        let mut p = def;
        p.grid_speed = 99.0;
        assert!(p.violation_reason().unwrap().contains("grid_speed"));
        p = def;
        p.lookahead_depth = 0.5;
        assert!(p.violation_reason().unwrap().contains("lookahead_depth"));
        p = def;
        p.mlp_w0 = 12.0;
        assert!(p.violation_reason().unwrap().contains("mlp_w0"));
        p = def;
        p.trail_check = 0.0;
        assert!(p.violation_reason().unwrap().contains("trail_check"));
    }

    #[test]
    fn gameplay_apr_loading_falsification_and_projection_recovery() {
        let mut g = TronGame::new(8018);
        assert!(g.invariant_ok());
        assert!(g.invariant_text().starts_with("OK:"));
        assert!(g.metric_text(true).contains("Mode:AI"));
        assert!(g.metric_text(false).contains("Mode:Human"));

        // Apply valid APR1 policy and error path
        let brain = default_tron_policy();
        g.apply_apr_result(Ok(brain));
        assert!(g.apr_loaded);
        assert!(g.invariant_text().contains("APR1=OK"));

        g.apply_apr_result(Err("APR1 bad hash"));
        assert!(!g.invariant_ok());
        assert!(g.invariant_text().contains("FALSIFIED: APR1 bad hash"));

        let mut p = g.params;
        project_and_recover(&mut p, &mut g);
        assert!(g.invariant_ok());

        g.params.lookahead_depth = f64::NAN;
        assert!(g.ray_clearance(g.player_x, g.player_y, g.player_dir) >= 0);
        g.params.lookahead_depth = TronParams::default().lookahead_depth;

        // Weight out-of-bounds falsification & non-finite projection
        g.policy.weights[5] = 99.0;
        assert!(!g.invariant_ok());
        assert!(g.invariant_text().contains("weight outside"));
        g.policy.weights[5] = f32::NAN;
        let mut nan_p = TronParams {
            grid_speed: f64::NAN,
            lookahead_depth: f64::INFINITY,
            mlp_w0: f64::NAN,
            trail_check: 0.0,
        };
        project_and_recover(&mut nan_p, &mut g);
        assert!(g.invariant_ok());

        // Tap steering all 4 quadrants + human keys + opposite guard
        assert!(g.handle_tap(ARENA_LEFT + 500.0, ARENA_TOP + 144.0));
        assert!(g.handle_tap(ARENA_LEFT + 10.0, ARENA_TOP + 144.0)); // opposite blocked
        assert!(g.handle_tap(ARENA_LEFT + 96.0, ARENA_TOP + 5.0)); // Up
        assert!(g.handle_tap(ARENA_LEFT + 96.0, ARENA_TOP + 300.0)); // Down blocked (opposite of Up)
        assert!(g.handle_tap(ARENA_LEFT + 10.0, ARENA_TOP + 144.0)); // Left
        assert!(g.handle_tap(ARENA_LEFT + 96.0, ARENA_TOP + 300.0)); // Down

        let mut inp = InputState::default();
        inp.set_key(Key::Up, true);
        g.step(0.05, false, inp);
        inp.clear_all();
        inp.set_key(Key::Down, true);
        g.step(0.05, false, inp);
        inp.clear_all();
        inp.set_key(Key::Left, true);
        g.step(0.05, false, inp);
        inp.clear_all();
        inp.set_key(Key::Right, true);
        g.step(0.05, false, inp);

        // Run AI match until GameOver, then replay via Action key
        let mut ticks = 0;
        while g.status == GameStatus::Playing && ticks < 2000 {
            g.step(0.1, true, InputState::default());
            ticks += 1;
        }
        assert_eq!(g.status, GameStatus::GameOver);
        // Idle while GameOver without Action
        g.step(0.1, true, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);
        // Replay with Action
        let mut act = InputState::default();
        act.set_key(Key::Action, true);
        g.step(0.1, true, act);
        assert_eq!(g.status, GameStatus::Playing);

        // Cover all winner labels (1, 2, 3) and reset
        g.winner = 1;
        assert!(g.metric_text(true).contains("WIN"));
        g.winner = 2;
        assert!(g.metric_text(true).contains("LOSS"));
        g.winner = 3;
        assert!(g.metric_text(true).contains("DRAW"));
        g.reset(8018);

        // Disable trail_check -> advance 1 cell -> reverse onto own trail -> falsify -> recover
        let bad = TronParams {
            trail_check: 0.0,
            ..TronParams::default()
        };
        g.apply_params(bad);
        g.step(0.1, false, InputState::default());
        g.steer_human(Dir::Left); // reverse onto own trail!
        g.step(0.1, false, InputState::default());
        assert!(g.trail_overlap);
        g.params.trail_check = 1.0; // even if param restored, trail_overlap still falsifies
        assert!(g.invariant_text().contains("trail occupancy exclusion"));
        let mut fix_p = g.params;
        project_and_recover(&mut fix_p, &mut g);
        assert!(g.invariant_ok());
        assert!(!g.trail_overlap);

        // Cover head-on draw and player-only/rival-only crash outcomes
        g.reset(8018);
        g.player_x = 10;
        g.player_y = 10;
        g.player_dir = Dir::Right;
        g.rival_x = 12;
        g.rival_y = 10;
        g.rival_dir = Dir::Left;
        g.step(0.1, false, InputState::default());
        assert_eq!(g.winner, 3);

        g.reset(8018);
        g.player_x = 0;
        g.player_y = 10;
        g.player_dir = Dir::Left;
        g.step(0.1, false, InputState::default());
        assert_eq!(g.winner, 2);

        g.reset(8018);
        g.rival_x = GRID_W - 1;
        g.rival_y = 10;
        g.rival_dir = Dir::Right;
        // Surround rival so AI must crash into wall
        g.set_cell(GRID_W - 1, 9, 1);
        g.set_cell(GRID_W - 1, 11, 1);
        g.set_cell(GRID_W - 2, 10, 1);
        g.step(0.1, false, InputState::default());
        assert_eq!(g.winner, 1);
    }
}
