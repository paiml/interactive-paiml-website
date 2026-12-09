//! Heat Field Runner (`heat-field-runner-2d`): a grid whose floor is the hazard.
//!
//! Every cell holds a temperature in `[0, 1]`. Seeded heat sources switch on over time; each tick
//! the field takes one explicit diffusion step (insulated edges) and cools toward ambient. A
//! player and one computer rival move one cell per tick or stay. A cell above the burn threshold
//! drains a runner's integrity; coolant tokens score a point and cool the cells around them. The
//! rival rolls the field forward for each candidate move and scores the outcome with a small
//! `APR1` policy model. A fixed time step and seeded events make every run reproducible.

use crate::apr::{PolicyMlp, HIDDEN_DIM, INPUT_DIM, OUTPUT_DIM};
use crate::common::{
    check_param_range, clamp_f64_or, fmt_fixed2, parse_f64_decimal, parse_kv_pairs, GameStatus,
    InputState, Key, Palette, Rgb, Rng,
};

pub const GRID_W: usize = 16;
pub const GRID_H: usize = 8;
pub const CELLS: usize = GRID_W * GRID_H;
pub const GRID_LEFT: f64 = 48.0;
pub const GRID_TOP: f64 = 56.0;
pub const CELL_PX: f64 = 34.0;

/// Fixed simulation step in seconds (one tick = one move per runner).
pub const TICK_SECS: f64 = 0.2;
pub const ROUND_TICKS: u32 = 300;
/// Ticks the rival rolls the field forward for every candidate move.
pub const LOOKAHEAD: usize = 3;
pub const SOURCE_COUNT: usize = 6;
pub const MAX_COOLANT: usize = 3;
pub const COOLANT_EVERY: u32 = 10;
/// Temperature removed from the 3x3 block around a taken coolant token.
pub const COOL_DROP: f64 = 0.45;
pub const DRAIN_BASE: f64 = 0.06;
pub const DRAIN_SLOPE: f64 = 0.40;

pub const DIFFUSION_MIN: f64 = 0.02;
/// Explicit 2D diffusion is stable iff `4 * diffusion <= 1`.
pub const DIFFUSION_MAX: f64 = 0.25;
pub const COOLING_MIN: f64 = 0.0;
pub const COOLING_MAX: f64 = 0.20;
pub const BURN_MIN: f64 = 0.30;
pub const BURN_MAX: f64 = 0.90;
pub const SOURCE_MIN: f64 = 0.02;
pub const SOURCE_MAX: f64 = 0.40;

/// One runner action per tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Stay,
    Up,
    Down,
    Left,
    Right,
}

pub const MOVES: [Move; 5] = [Move::Stay, Move::Up, Move::Down, Move::Left, Move::Right];
const NEIGHBOURS: [Move; 4] = [Move::Up, Move::Down, Move::Left, Move::Right];

impl Move {
    const fn delta(self) -> (i32, i32) {
        match self {
            Self::Stay => (0, 0),
            Self::Up => (0, -1),
            Self::Down => (0, 1),
            Self::Left => (-1, 0),
            Self::Right => (1, 0),
        }
    }
}

/// Cell reached from `(x, y)` by `m` on a `w x h` grid; off-grid moves stay put.
pub fn dest(x: usize, y: usize, m: Move, w: usize, h: usize) -> (usize, usize) {
    let (dx, dy) = m.delta();
    let nx = x as i32 + dx;
    let ny = y as i32 + dy;
    if (0..w as i32).contains(&nx) && (0..h as i32).contains(&ny) {
        (nx as usize, ny as usize)
    } else {
        (x, y)
    }
}

/// Temperature grid with insulated edges.
#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub w: usize,
    pub h: usize,
    pub t: Vec<f64>,
}

impl Field {
    pub fn new(w: usize, h: usize) -> Self {
        Self {
            w,
            h,
            t: vec![0.0; w * h],
        }
    }

    pub fn at(&self, x: usize, y: usize) -> f64 {
        self.t[y * self.w + x]
    }

    pub fn total(&self) -> f64 {
        self.t.iter().sum()
    }

    /// One explicit step: diffuse with coefficient `k`, add `q` at each source, cool by `cooling`.
    pub fn step(&mut self, k: f64, cooling: f64, sources: &[(usize, usize)], q: f64) {
        let old = self.t.clone();
        for y in 0..self.h {
            for x in 0..self.w {
                let c = old[y * self.w + x];
                let around: f64 = NEIGHBOURS
                    .iter()
                    .map(|&m| {
                        let (nx, ny) = dest(x, y, m, self.w, self.h);
                        old[ny * self.w + nx]
                    })
                    .sum();
                self.t[y * self.w + x] = c + k * (around - 4.0 * c);
            }
        }
        for &(x, y) in sources {
            self.t[y * self.w + x] += q;
        }
        for v in &mut self.t {
            *v = (*v * (1.0 - cooling)).clamp(0.0, 1.0);
        }
    }

    /// Lower the 3x3 block centred on `(x, y)` by `drop`, never below zero.
    pub fn cool_around(&mut self, x: usize, y: usize, drop: f64) {
        for yy in y.saturating_sub(1)..=(y + 1).min(self.h - 1) {
            for xx in x.saturating_sub(1)..=(x + 1).min(self.w - 1) {
                let v = &mut self.t[yy * self.w + xx];
                *v = (*v - drop).max(0.0);
            }
        }
    }

    /// True iff every cell is finite and within `[0, 1]`.
    pub fn valid(&self) -> bool {
        self.t
            .iter()
            .all(|v| v.is_finite() && (0.0..=1.0).contains(v))
    }

    /// Force every cell into `[0, 1]` (non-finite becomes 0).
    pub fn sanitize(&mut self) {
        for v in &mut self.t {
            *v = if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }
}

/// Integrity lost in one tick standing on a cell at temperature `t`.
pub fn burn_drain(t: f64, burn: f64) -> f64 {
    if t > burn {
        DRAIN_BASE + DRAIN_SLOPE * (t - burn)
    } else {
        0.0
    }
}

/// Editable parameters (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HeatParams {
    pub diffusion: f64,
    pub cooling: f64,
    pub burn: f64,
    pub source_heat: f64,
}

impl Default for HeatParams {
    fn default() -> Self {
        Self {
            diffusion: 0.20,
            cooling: 0.03,
            burn: 0.60,
            source_heat: 0.10,
        }
    }
}

impl HeatParams {
    pub fn to_spec(self) -> String {
        format!(
            "diffusion={}\ncooling={}\nburn={}\nsource_heat={}",
            fmt_fixed2(self.diffusion),
            fmt_fixed2(self.cooling),
            fmt_fixed2(self.burn),
            fmt_fixed2(self.source_heat),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 4] = ["diffusion", "cooling", "burn", "source_heat"];
        let mut slots = [None; 4];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or("unknown key")?;
            slots[idx] = Some(parse_f64_decimal(&v).ok_or("invalid numeric value")?);
        }
        Ok(Self {
            diffusion: slots[0].ok_or("missing diffusion")?,
            cooling: slots[1].ok_or("missing cooling")?,
            burn: slots[2].ok_or("missing burn")?,
            source_heat: slots[3].ok_or("missing source_heat")?,
        })
    }

    /// First contract violation, if any.
    pub fn violation(&self) -> Option<String> {
        if self.diffusion.is_finite() && self.diffusion > DIFFUSION_MAX {
            return Some(format!(
                "4k={} > 1.00 explicit diffusion step is unstable",
                fmt_fixed2(4.0 * self.diffusion)
            ));
        }
        [
            ("diffusion", self.diffusion, DIFFUSION_MIN, DIFFUSION_MAX),
            ("cooling", self.cooling, COOLING_MIN, COOLING_MAX),
            ("burn", self.burn, BURN_MIN, BURN_MAX),
            ("source_heat", self.source_heat, SOURCE_MIN, SOURCE_MAX),
        ]
        .into_iter()
        .find_map(|(name, v, lo, hi)| check_param_range(name, v, lo, hi).err())
    }
}

/// Clamp parameters into their ranges and repair the field.
pub fn project_and_recover(p: &mut HeatParams, g: &mut HeatGame) {
    let d = HeatParams::default();
    p.diffusion = clamp_f64_or(p.diffusion, DIFFUSION_MIN, DIFFUSION_MAX, d.diffusion);
    p.cooling = clamp_f64_or(p.cooling, COOLING_MIN, COOLING_MAX, d.cooling);
    p.burn = clamp_f64_or(p.burn, BURN_MIN, BURN_MAX, d.burn);
    p.source_heat = clamp_f64_or(p.source_heat, SOURCE_MIN, SOURCE_MAX, d.source_heat);
    g.params = *p;
    g.field.sanitize();
}

/// Rival policy shipped as `site/assets/games-apr/heat-runner.apr`.
///
/// Inputs per candidate move: predicted temperature next tick, at the horizon, peak over the
/// horizon, mean of the four neighbours at the horizon, normalised distance to the nearest
/// coolant, own integrity. Output 0 is the move's desirability; outputs 1-3 are reserved.
pub fn default_policy() -> PolicyMlp {
    const W1: [[f32; INPUT_DIM]; HIDDEN_DIM] = [
        [5.0, 0.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 5.0, 0.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 6.0, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 4.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, -6.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, -3.0, -3.0],
        [0.0, 0.0, 4.0, 0.0, 0.0, -3.0],
        [1.0, 1.0, 1.0, 0.0, 0.0, 0.0],
    ];
    const B1: [f32; HIDDEN_DIM] = [-2.5, -2.5, -3.6, -2.0, 1.5, 3.0, -0.5, -1.2];
    let mut w2 = [[0.0f32; HIDDEN_DIM]; OUTPUT_DIM];
    w2[0] = [-2.0, -1.2, -2.5, -0.8, 2.0, 1.2, -1.5, -0.6];
    PolicyMlp::from_layers(W1, B1, w2, [0.0; OUTPUT_DIM])
}

/// A heat source that switches on at `on` and stays on for the round.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub x: usize,
    pub y: usize,
    pub on: u32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Runner {
    pub x: usize,
    pub y: usize,
    pub integrity: f64,
    pub score: u32,
    pub out: bool,
}

impl Runner {
    fn at(x: usize, y: usize) -> Self {
        Self {
            x,
            y,
            integrity: 1.0,
            score: 0,
            out: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Winner {
    Undecided,
    Player,
    Rival,
    Draw,
}

fn below(rng: &mut Rng, n: usize) -> usize {
    (rng.next_u64() % n as u64) as usize
}

/// Move requested by the keyboard or drag state: fresh presses first, then held keys.
fn input_move(input: InputState) -> Move {
    const KEYS: [(Key, Move); 4] = [
        (Key::Up, Move::Up),
        (Key::Down, Move::Down),
        (Key::Left, Move::Left),
        (Key::Right, Move::Right),
    ];
    KEYS.iter()
        .find(|&&(k, _)| input.was_pressed(k))
        .or_else(|| KEYS.iter().find(|&&(k, _)| input.is_held(k)))
        .map_or(Move::Stay, |&(_, m)| m)
}

/// Linear blend of two colours, `u` clamped to `[0, 1]`.
pub fn lerp_rgb(a: Rgb, b: Rgb, u: f64) -> Rgb {
    let u = u.clamp(0.0, 1.0);
    let mix = |p: u8, q: u8| (f64::from(p) + (f64::from(q) - f64::from(p)) * u).round() as u8;
    Rgb(mix(a.0, b.0), mix(a.1, b.1), mix(a.2, b.2))
}

/// Temperature colour ramp built from the site palette: surface, blue, amber, coral.
pub fn heat_color(pal: &Palette, t: f64) -> Rgb {
    let t = if t.is_finite() {
        t.clamp(0.0, 1.0)
    } else {
        0.0
    };
    let stops = [
        (0.0, pal.bg_surface),
        (0.35, pal.blue),
        (0.7, pal.accent),
        (1.0, pal.coral),
    ];
    stops
        .windows(2)
        .find(|w| t <= w[1].0)
        .map_or(pal.coral, |w| {
            lerp_rgb(w[0].1, w[1].1, (t - w[0].0) / (w[1].0 - w[0].0))
        })
}

#[derive(Clone, Debug)]
pub struct HeatGame {
    pub params: HeatParams,
    pub policy: PolicyMlp,
    pub apr_loaded: bool,
    pub apr_error: Option<String>,
    pub field: Field,
    pub sources: Vec<Source>,
    pub coolant: Vec<(usize, usize)>,
    /// `[player, rival]`.
    pub runners: [Runner; 2],
    pub tick: u32,
    pub steps: u64,
    pub status: GameStatus,
    pub winner: Winner,
    seed: u64,
    round: u32,
    accum: f64,
    queued: Move,
    rng: Rng,
}

impl HeatGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            params: HeatParams::default(),
            policy: default_policy(),
            apr_loaded: false,
            apr_error: None,
            field: Field::new(GRID_W, GRID_H),
            sources: Vec::new(),
            coolant: Vec::new(),
            runners: [Runner::at(1, 3), Runner::at(GRID_W - 2, 4)],
            tick: 0,
            steps: 0,
            status: GameStatus::Playing,
            winner: Winner::Undecided,
            seed,
            round: 0,
            accum: 0.0,
            queued: Move::Stay,
            rng: Rng::new(seed),
        };
        g.begin();
        g
    }

    /// Start the next seeded round (same seed and round index give the same layout).
    pub fn reset(&mut self, seed: u64) {
        self.seed = seed;
        self.round += 1;
        self.steps = 0;
        self.begin();
    }

    fn begin(&mut self) {
        let mut rng = Rng::new(self.seed ^ (u64::from(self.round) << 32));
        self.field = Field::new(GRID_W, GRID_H);
        self.sources = (0..SOURCE_COUNT as u32)
            .map(|i| Source {
                x: 4 + below(&mut rng, GRID_W - 8),
                y: below(&mut rng, GRID_H),
                on: 8 + i * 40 + below(&mut rng, 20) as u32,
            })
            .collect();
        self.rng = rng;
        self.runners = [Runner::at(1, 3), Runner::at(GRID_W - 2, 4)];
        self.coolant.clear();
        self.tick = 0;
        self.status = GameStatus::Playing;
        self.winner = Winner::Undecided;
        self.accum = 0.0;
        self.queued = Move::Stay;
        self.spawn_coolant();
        self.spawn_coolant();
    }

    pub fn apply_params(&mut self, params: HeatParams) {
        self.params = params;
    }

    pub fn apply_apr_result(&mut self, res: Result<PolicyMlp, &'static str>) {
        match res {
            Ok(policy) => {
                self.policy = policy;
                self.apr_loaded = true;
                self.apr_error = None;
            }
            Err(err) => {
                self.apr_loaded = false;
                self.apr_error = Some(err.to_string());
            }
        }
    }

    fn is_free(&self, x: usize, y: usize) -> bool {
        !self.coolant.contains(&(x, y)) && !self.runners.iter().any(|r| r.x == x && r.y == y)
    }

    fn spawn_coolant(&mut self) {
        let start = below(&mut self.rng, CELLS);
        let free = (0..CELLS)
            .map(|o| (start + o) % CELLS)
            .map(|c| (c % GRID_W, c / GRID_W))
            .find(|&(x, y)| self.is_free(x, y));
        if let Some(p) = free {
            self.coolant.push(p);
        }
    }

    /// Sources switched on at `tick`.
    pub fn active_sources(&self, tick: u32) -> Vec<(usize, usize)> {
        self.sources
            .iter()
            .filter(|s| s.on <= tick)
            .map(|s| (s.x, s.y))
            .collect()
    }

    pub fn invariant_ok(&self) -> bool {
        self.params.violation().is_none() && self.apr_error.is_none() && self.field.valid()
    }

    pub fn invariant_text(&self) -> String {
        if let Some(err) = self.params.violation().or_else(|| self.apr_error.clone()) {
            return format!("FALSIFIED: {err}");
        }
        if !self.field.valid() {
            return "FALSIFIED: temperature left [0, 1]".into();
        }
        format!(
            "OK: 4k={}<=1.00 T in [0,1] APR1={}",
            fmt_fixed2(4.0 * self.params.diffusion),
            if self.apr_loaded { "OK" } else { "built-in" }
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let [p, r] = self.runners;
        format!(
            "SCORE {} - RIVAL {} | HP {}% - {}% | TICK {}/{} | MODE {}",
            p.score,
            r.score,
            (p.integrity * 100.0).round() as u32,
            (r.integrity * 100.0).round() as u32,
            self.tick,
            ROUND_TICKS,
            if ai_mode { "AI" } else { "HUMAN" }
        )
    }

    pub fn win_label(&self) -> &'static str {
        match self.winner {
            Winner::Undecided => "",
            Winner::Player => "YOU WIN",
            Winner::Rival => "RIVAL WINS",
            Winner::Draw => "DRAW",
        }
    }

    /// Features of runner `who` taking move `m`, after rolling the field forward.
    pub fn move_features(&self, who: usize, m: Move) -> [f32; INPUT_DIM] {
        let r = self.runners[who];
        let (x, y) = dest(r.x, r.y, m, GRID_W, GRID_H);
        let p = &self.params;
        let mut f = self.field.clone();
        if self.coolant.contains(&(x, y)) {
            f.cool_around(x, y, COOL_DROP);
        }
        let temps: [f64; LOOKAHEAD] = core::array::from_fn(|i| {
            f.step(
                p.diffusion,
                p.cooling,
                &self.active_sources(self.tick + i as u32),
                p.source_heat,
            );
            f.at(x, y)
        });
        let around: f64 = NEIGHBOURS
            .iter()
            .map(|&mv| {
                let (nx, ny) = dest(x, y, mv, GRID_W, GRID_H);
                f.at(nx, ny)
            })
            .sum();
        let far = GRID_W + GRID_H;
        let near = self
            .coolant
            .iter()
            .map(|&(cx, cy)| x.abs_diff(cx) + y.abs_diff(cy))
            .min()
            .unwrap_or(far);
        [
            temps[0] as f32,
            temps[LOOKAHEAD - 1] as f32,
            temps.iter().copied().fold(0.0, f64::max) as f32,
            (around / 4.0) as f32,
            (near as f64 / far as f64) as f32,
            r.integrity as f32,
        ]
    }

    pub fn score_move(&self, who: usize, m: Move) -> f32 {
        self.policy.forward(&self.move_features(who, m))[0]
    }

    /// Best-scoring move for runner `who` (ties keep the earlier move in `MOVES`).
    pub fn choose_move(&self, who: usize) -> Move {
        let mut best = Move::Stay;
        let mut best_score = f32::NEG_INFINITY;
        for &m in &MOVES {
            let s = self.score_move(who, m);
            if s > best_score {
                best_score = s;
                best = m;
            }
        }
        best
    }

    fn collect(&mut self, who: usize) {
        let (x, y) = (self.runners[who].x, self.runners[who].y);
        if let Some(pos) = self.coolant.iter().position(|&c| c == (x, y)) {
            self.coolant.swap_remove(pos);
            self.runners[who].score += 1;
            self.field.cool_around(x, y, COOL_DROP);
        }
    }

    /// Advance one tick: both runners move, the field steps, burns apply, the round may end.
    pub fn tick(&mut self, player_move: Move) {
        let rival_move = self.choose_move(1);
        for (who, m) in [player_move, rival_move].into_iter().enumerate() {
            let r = &mut self.runners[who];
            (r.x, r.y) = dest(r.x, r.y, m, GRID_W, GRID_H);
            self.collect(who);
        }
        self.diffuse_and_burn();
        self.tick += 1;
        self.steps += 1;
        if self.tick.is_multiple_of(COOLANT_EVERY) && self.coolant.len() < MAX_COOLANT {
            self.spawn_coolant();
        }
        if self.tick >= ROUND_TICKS || self.runners.iter().any(|r| r.out) {
            self.status = GameStatus::GameOver;
            self.winner = decide_winner(&self.runners);
        }
    }

    /// One explicit diffusion step, then each runner loses integrity on a hot cell.
    fn diffuse_and_burn(&mut self) {
        let p = self.params;
        let active = self.active_sources(self.tick);
        self.field
            .step(p.diffusion, p.cooling, &active, p.source_heat);
        for r in &mut self.runners {
            r.integrity = (r.integrity - burn_drain(self.field.at(r.x, r.y), p.burn)).max(0.0);
            r.out = r.integrity <= 0.0;
        }
    }

    /// Fixed-step driver: accumulates `dt` and runs whole ticks.
    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let wanted = input_move(input);
        if wanted != Move::Stay {
            self.queued = wanted;
        }
        self.accum += dt;
        while self.accum >= TICK_SECS && self.status == GameStatus::Playing {
            self.accum -= TICK_SECS;
            let held = core::mem::replace(&mut self.queued, Move::Stay);
            let m = if ai_mode { self.choose_move(0) } else { held };
            self.tick(m);
        }
    }

    /// Canvas tap or click: steer the player toward the tapped cell. False if off the grid.
    pub fn handle_tap(&mut self, ax: f64, ay: f64) -> bool {
        let cx = ((ax - GRID_LEFT) / CELL_PX).floor();
        let cy = ((ay - GRID_TOP) / CELL_PX).floor();
        if !(0.0..GRID_W as f64).contains(&cx) || !(0.0..GRID_H as f64).contains(&cy) {
            return false;
        }
        let dx = cx as i64 - self.runners[0].x as i64;
        let dy = cy as i64 - self.runners[0].y as i64;
        self.queued = tap_move(dx, dy);
        true
    }
}

/// Dominant-axis step toward a tapped cell offset `(dx, dy)`; the horizontal axis wins ties.
fn tap_move(dx: i64, dy: i64) -> Move {
    if (dx, dy) == (0, 0) {
        Move::Stay
    } else if dx.abs() >= dy.abs() {
        axis_move(dx, Move::Right, Move::Left)
    } else {
        axis_move(dy, Move::Down, Move::Up)
    }
}

fn axis_move(offset: i64, positive: Move, negative: Move) -> Move {
    if offset > 0 {
        positive
    } else {
        negative
    }
}

/// Round result: a burned-out runner loses; otherwise the higher score wins.
fn decide_winner(runners: &[Runner; 2]) -> Winner {
    let [a, b] = *runners;
    match (a.out, b.out) {
        (true, false) => Winner::Rival,
        (false, true) => Winner::Player,
        _ => score_winner(a.score, b.score),
    }
}

fn score_winner<T: Ord>(player: T, rival: T) -> Winner {
    match player.cmp(&rival) {
        core::cmp::Ordering::Greater => Winner::Player,
        core::cmp::Ordering::Less => Winner::Rival,
        core::cmp::Ordering::Equal => Winner::Draw,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apr::B2_OFF;

    fn quiet_game() -> HeatGame {
        let mut g = HeatGame::new(8018);
        g.sources.clear();
        g.coolant.clear();
        g
    }

    fn hot_column(g: &mut HeatGame, x: usize) {
        for y in 0..GRID_H {
            g.field.t[y * GRID_W + x] = 1.0;
        }
    }

    #[test]
    fn field_step_conserves_heat_and_obeys_the_maximum_principle() {
        let mut f = Field::new(3, 3);
        f.t[4] = 1.0;
        f.step(0.2, 0.0, &[], 0.0);
        assert!((f.at(1, 1) - 0.2).abs() < 1e-12);
        assert!((f.at(1, 0) - 0.2).abs() < 1e-12);
        assert!((f.at(0, 0) - 0.0).abs() < 1e-12);
        assert!((f.total() - 1.0).abs() < 1e-12);

        let mut u = Field::new(4, 2);
        u.t.fill(0.5);
        u.step(0.25, 0.0, &[], 0.0);
        assert!(u.t.iter().all(|&v| (v - 0.5).abs() < 1e-12));

        let mut s = Field::new(5, 4);
        s.t[0] = 1.0;
        s.t[7] = 0.3;
        for _ in 0..60 {
            s.step(0.25, 0.0, &[], 0.0);
            assert!(s.valid());
            assert!(s.t.iter().all(|&v| v <= 1.0 + 1e-12));
            assert!((s.total() - 1.3).abs() < 1e-9);
        }
        let spread =
            s.t.iter().copied().fold(0.0, f64::max) - s.t.iter().copied().fold(1.0, f64::min);
        assert!(spread < 0.2);
    }

    #[test]
    fn cooling_decays_toward_ambient_and_sources_inject_heat() {
        let mut f = Field::new(3, 3);
        f.t[4] = 1.0;
        f.step(0.2, 0.1, &[], 0.0);
        assert!((f.total() - 0.9).abs() < 1e-12);
        let mut prev = f.total();
        for _ in 0..200 {
            f.step(0.2, 0.1, &[], 0.0);
            assert!(f.total() < prev);
            prev = f.total();
        }
        assert!(prev < 1e-6);

        let mut g = Field::new(3, 3);
        g.step(0.2, 0.0, &[(1, 1)], 0.4);
        assert!((g.at(1, 1) - 0.4).abs() < 1e-12);
        g.step(0.2, 0.0, &[(1, 1), (1, 1)], 0.9);
        assert!((g.at(1, 1) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn coolant_cools_the_block_around_it_and_edges_clip() {
        let mut f = Field::new(4, 4);
        f.t.fill(0.8);
        f.cool_around(0, 0, 0.5);
        assert!((f.at(0, 0) - 0.3).abs() < 1e-12);
        assert!((f.at(1, 1) - 0.3).abs() < 1e-12);
        assert!((f.at(2, 0) - 0.8).abs() < 1e-12);
        f.cool_around(3, 3, 2.0);
        assert!(f.at(3, 3).abs() < 1e-12 && f.at(2, 2).abs() < 1e-12);
        assert!((f.at(1, 3) - 0.8).abs() < 1e-12);
        f.t[0] = f64::NAN;
        f.t[1] = 2.0;
        assert!(!f.valid());
        f.sanitize();
        assert!(f.valid() && f.t[0] == 0.0 && f.t[1] == 1.0);
    }

    #[test]
    fn burn_drain_is_zero_at_or_below_threshold() {
        assert_eq!(burn_drain(0.6, 0.6), 0.0);
        assert_eq!(burn_drain(0.1, 0.6), 0.0);
        assert!((burn_drain(1.0, 0.6) - (DRAIN_BASE + DRAIN_SLOPE * 0.4)).abs() < 1e-12);
        assert!(burn_drain(0.9, 0.6) > burn_drain(0.7, 0.6));
    }

    #[test]
    fn dest_clamps_at_the_edges() {
        assert_eq!(dest(0, 0, Move::Left, 4, 4), (0, 0));
        assert_eq!(dest(0, 0, Move::Up, 4, 4), (0, 0));
        assert_eq!(dest(3, 3, Move::Right, 4, 4), (3, 3));
        assert_eq!(dest(3, 3, Move::Down, 4, 4), (3, 3));
        assert_eq!(dest(1, 1, Move::Right, 4, 4), (2, 1));
        assert_eq!(dest(1, 1, Move::Stay, 4, 4), (1, 1));
    }

    #[test]
    fn params_parse_validate_and_project() {
        let d = HeatParams::default();
        assert_eq!(HeatParams::from_spec(&d.to_spec()), Ok(d));
        assert!(d.violation().is_none());
        assert!(
            HeatParams::from_spec("diffusion=0.2\ncooling=0.03\nburn=0.6\nbogus=1")
                .unwrap_err()
                .contains("unknown key")
        );
        assert!(
            HeatParams::from_spec("diffusion=x\ncooling=0.03\nburn=0.6\nsource_heat=0.1")
                .unwrap_err()
                .contains("invalid numeric")
        );
        assert!(HeatParams::from_spec("diffusion=0.2")
            .unwrap_err()
            .contains("missing"));
        assert!(HeatParams::from_spec("nonsense").is_err());

        let unstable = HeatParams {
            diffusion: 0.30,
            ..d
        };
        assert!(unstable.violation().unwrap().starts_with("4k=1.20 > 1.00"));
        let cold = HeatParams { burn: 0.1, ..d };
        assert!(cold.violation().unwrap().contains("burn"));
        let nan = HeatParams {
            diffusion: f64::NAN,
            ..d
        };
        assert!(nan.violation().unwrap().contains("diffusion"));

        let mut g = HeatGame::new(1);
        g.field.t[3] = f64::NAN;
        let mut bad = HeatParams {
            diffusion: 0.9,
            cooling: f64::NAN,
            burn: -1.0,
            source_heat: 5.0,
        };
        project_and_recover(&mut bad, &mut g);
        assert!(bad.violation().is_none());
        assert_eq!(bad.cooling, 0.03);
        assert_eq!(g.params, bad);
        assert!(g.invariant_ok());
    }

    #[test]
    fn invariant_and_metric_text_report_the_contract() {
        let mut g = HeatGame::new(8018);
        assert_eq!(
            g.invariant_text(),
            "OK: 4k=0.80<=1.00 T in [0,1] APR1=built-in"
        );
        g.apply_apr_result(Ok(default_policy()));
        assert!(g.invariant_text().ends_with("APR1=OK"));
        g.apply_apr_result(Err("APR1 HTTP error"));
        assert_eq!(g.invariant_text(), "FALSIFIED: APR1 HTTP error");
        assert!(!g.invariant_ok());
        g.reset(8018);
        assert!(!g.invariant_ok());
        g.apply_apr_result(Ok(default_policy()));
        assert!(g.invariant_ok());
        g.apply_params(HeatParams {
            diffusion: 0.5,
            ..HeatParams::default()
        });
        assert!(g.invariant_text().starts_with("FALSIFIED: 4k=2.00"));
        g.apply_params(HeatParams::default());
        g.field.t[0] = 3.0;
        assert_eq!(g.invariant_text(), "FALSIFIED: temperature left [0, 1]");
        let m = HeatGame::new(8018).metric_text(true);
        assert_eq!(
            m,
            "SCORE 0 - RIVAL 0 | HP 100% - 100% | TICK 0/300 | MODE AI"
        );
        assert!(HeatGame::new(8018).metric_text(false).ends_with("HUMAN"));
    }

    #[test]
    fn seeded_layout_is_reproducible_and_rounds_differ() {
        let a = HeatGame::new(8018);
        let b = HeatGame::new(8018);
        assert_eq!(a.sources, b.sources);
        assert_eq!(a.coolant, b.coolant);
        assert_eq!(a.coolant.len(), 2);
        assert_eq!(a.sources.len(), SOURCE_COUNT);
        assert!(a
            .sources
            .iter()
            .all(|s| (4..GRID_W - 4).contains(&s.x) && s.y < GRID_H));
        assert!(a.sources.windows(2).all(|w| w[0].on < w[1].on));
        assert_ne!(HeatGame::new(8019).sources, a.sources);
        let mut c = HeatGame::new(8018);
        c.reset(8018);
        assert_ne!(c.sources, a.sources);
        let mut d = HeatGame::new(8018);
        d.reset(8018);
        assert_eq!(c.sources, d.sources);
        assert_eq!(c.steps, 0);
    }

    #[test]
    fn same_seed_and_inputs_give_the_same_run() {
        let run = |seed: u64| {
            let mut g = HeatGame::new(seed);
            let mut input = InputState::default();
            for i in 0..240 {
                let key = [Key::Left, Key::Up, Key::Right, Key::Down][(i / 7) % 4];
                input.set_key(key, true);
                g.step(0.05, i % 5 == 0, input);
                input.consume_edges();
                input.set_key(key, false);
            }
            g
        };
        let (a, b) = (run(8018), run(8018));
        assert_eq!(a.field.t, b.field.t);
        assert_eq!(a.runners, b.runners);
        assert_eq!(a.coolant, b.coolant);
        assert_eq!((a.tick, a.steps, a.winner), (b.tick, b.steps, b.winner));
        assert!(a.tick > 0);
        assert_ne!(run(8019).field.t, a.field.t);
    }

    #[test]
    fn ai_round_ends_by_timer_or_burnout_with_a_valid_field() {
        let mut g = HeatGame::new(8018);
        let mut guard = 0;
        while g.status == GameStatus::Playing {
            g.step(TICK_SECS, true, InputState::default());
            assert!(g.field.valid());
            guard += 1;
            assert!(guard <= ROUND_TICKS);
        }
        assert!(g.tick <= ROUND_TICKS);
        assert_ne!(g.winner, Winner::Undecided);
        assert!(g.runners[0].score + g.runners[1].score > 0);
        let before = g.tick;
        g.step(1.0, true, InputState::default());
        assert_eq!(g.tick, before);
    }

    #[test]
    fn taking_coolant_scores_and_cools_nearby_cells() {
        let mut g = quiet_game();
        g.runners[1] = Runner::at(GRID_W - 1, 0);
        g.coolant = vec![(2, 3)];
        g.field.t.fill(0.5);
        g.tick(Move::Right);
        assert_eq!(g.runners[0].score, 1);
        assert_eq!((g.runners[0].x, g.runners[0].y), (2, 3));
        assert!(g.coolant.is_empty());
        assert!(g.field.at(2, 3) < 0.1);
        assert!(g.field.at(8, 3) > 0.4);
        assert_eq!(g.runners[1].score, 0);
    }

    #[test]
    fn burning_drains_integrity_until_the_runner_is_out() {
        let mut g = quiet_game();
        g.field.t.fill(1.0);
        g.tick(Move::Stay);
        let hot = 1.0 * (1.0 - g.params.cooling);
        let expect = 1.0 - burn_drain(hot, g.params.burn);
        assert!((g.runners[0].integrity - expect).abs() < 1e-12);
        assert_eq!(g.status, GameStatus::Playing);
        g.runners[0].score = 2;
        for _ in 0..40 {
            if g.status != GameStatus::Playing {
                break;
            }
            g.field.t.fill(1.0);
            g.tick(Move::Stay);
        }
        assert_eq!(g.status, GameStatus::GameOver);
        assert!(g.runners[0].out && g.runners[0].integrity == 0.0);
        assert_eq!(g.winner, Winner::Player);

        let mut cool = quiet_game();
        cool.tick(Move::Stay);
        assert_eq!(cool.runners[0].integrity, 1.0);
        assert!(!cool.runners[0].out);
    }

    #[test]
    fn a_burned_out_runner_loses_to_a_survivor_whatever_the_score() {
        for (hp, score, want) in [
            ([0.1, 5.0], [9, 0], Winner::Rival),
            ([5.0, 0.1], [0, 9], Winner::Player),
            ([0.1, 0.1], [1, 2], Winner::Rival),
            ([0.1, 0.1], [2, 1], Winner::Player),
            ([0.1, 0.1], [2, 2], Winner::Draw),
        ] {
            let mut g = quiet_game();
            g.field.t.fill(1.0);
            for i in 0..2 {
                g.runners[i].integrity = hp[i];
                g.runners[i].score = score[i];
            }
            g.tick(Move::Stay);
            assert_eq!(g.status, GameStatus::GameOver);
            assert_eq!(g.winner, want);
        }
        let mut g = quiet_game();
        g.runners[0].score = 0;
        g.runners[1].score = 3;
        g.tick(Move::Stay);
        assert_eq!(g.status, GameStatus::Playing);
        assert!(!g.runners[0].out && !g.runners[1].out);
    }

    #[test]
    fn reset_keeps_a_falsified_policy_until_a_verified_one_loads() {
        let mut g = quiet_game();
        g.apply_apr_result(Err("APR1 sha mismatch"));
        g.reset(8018);
        assert_eq!(g.invariant_text(), "FALSIFIED: APR1 sha mismatch");
        assert!(!g.invariant_ok());
        g.apply_apr_result(Ok(default_policy()));
        g.reset(8018);
        assert!(g.invariant_text().ends_with("APR1=OK"));
    }

    #[test]
    fn the_timer_ends_the_round_and_the_higher_score_wins() {
        for (a, b, want) in [
            (3, 1, Winner::Player),
            (1, 3, Winner::Rival),
            (2, 2, Winner::Draw),
        ] {
            let mut g = quiet_game();
            g.runners[0].score = a;
            g.runners[1].score = b;
            g.tick = ROUND_TICKS - 1;
            g.tick(Move::Stay);
            assert_eq!(g.status, GameStatus::GameOver);
            assert_eq!(g.winner, want);
        }
        let mut g = quiet_game();
        g.tick(Move::Stay);
        assert_eq!(g.status, GameStatus::Playing);
        assert_eq!(g.win_label(), "");
        let labels: Vec<_> = [Winner::Player, Winner::Rival, Winner::Draw]
            .into_iter()
            .map(|w| {
                g.winner = w;
                g.win_label()
            })
            .collect();
        assert_eq!(labels, ["YOU WIN", "RIVAL WINS", "DRAW"]);
    }

    #[test]
    fn coolant_spawns_on_schedule_up_to_the_cap_on_free_cells() {
        let mut g = quiet_game();
        g.tick = COOLANT_EVERY - 1;
        g.tick(Move::Stay);
        assert_eq!(g.coolant.len(), 1);
        g.coolant = vec![(5, 5); MAX_COOLANT];
        g.tick = COOLANT_EVERY * 2 - 1;
        g.tick(Move::Stay);
        assert_eq!(g.coolant.len(), MAX_COOLANT);
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                if (x, y) != (3, 3) {
                    g.coolant.push((x, y));
                }
            }
        }
        g.runners[0] = Runner::at(0, 0);
        g.runners[1] = Runner::at(1, 0);
        g.spawn_coolant();
        assert_eq!(g.coolant.last(), Some(&(3, 3)));
        g.spawn_coolant();
        assert_eq!(g.coolant.last(), Some(&(3, 3)));
    }

    #[test]
    fn rival_walks_to_coolant_on_a_cold_field() {
        for (cell, want) in [
            ((8, 1), Move::Up),
            ((8, 7), Move::Down),
            ((3, 4), Move::Left),
            ((13, 4), Move::Right),
        ] {
            let mut g = quiet_game();
            g.runners[1] = Runner::at(8, 4);
            g.coolant = vec![cell];
            assert_eq!(g.choose_move(1), want, "coolant at {cell:?}");
        }
    }

    #[test]
    fn rival_steps_away_from_a_hot_wall() {
        let mut g = quiet_game();
        g.runners[1] = Runner::at(8, 4);
        hot_column(&mut g, 9);
        assert_eq!(g.choose_move(1), Move::Left);
        let mut h = quiet_game();
        h.runners[1] = Runner::at(8, 4);
        hot_column(&mut h, 7);
        assert_eq!(h.choose_move(1), Move::Right);
        let hot = h.score_move(1, Move::Left);
        assert!(hot < h.score_move(1, Move::Right));
    }

    #[test]
    fn rival_choice_follows_the_policy_model() {
        let mut g = quiet_game();
        g.runners[1] = Runner::at(8, 4);
        hot_column(&mut g, 9);
        let mut flipped = default_policy();
        for w in &mut flipped.weights[B2_OFF - HIDDEN_DIM * OUTPUT_DIM..] {
            *w = -*w;
        }
        g.policy = flipped;
        assert_eq!(g.choose_move(1), Move::Right);
        g.policy = PolicyMlp::from_layers(
            [[0.0; INPUT_DIM]; HIDDEN_DIM],
            [0.0; HIDDEN_DIM],
            [[0.0; HIDDEN_DIM]; OUTPUT_DIM],
            [0.0; OUTPUT_DIM],
        );
        assert_eq!(g.choose_move(1), Move::Stay);
    }

    #[test]
    fn move_features_predict_the_field_and_the_coolant_effect() {
        let mut g = quiet_game();
        g.runners[1] = Runner::at(8, 4);
        g.field.t.fill(0.5);
        let plain = g.move_features(1, Move::Stay);
        assert_eq!(plain[4], 1.0);
        assert_eq!(plain[5], 1.0);
        let mut actual = g.field.clone();
        actual.step(0.2, 0.03, &[], 0.1);
        assert!((f64::from(plain[0]) - actual.at(8, 4)).abs() < 1e-6);
        assert!(plain[2] >= plain[1]);
        g.coolant = vec![(8, 4)];
        let cooled = g.move_features(1, Move::Stay);
        assert_eq!(cooled[4], 0.0);
        assert!(cooled[0] < plain[0]);
        let far = g.move_features(1, Move::Left);
        assert!((far[4] - 1.0 / 24.0).abs() < 1e-6);
        let mut src = quiet_game();
        src.sources = vec![Source { x: 8, y: 4, on: 1 }];
        src.runners[0] = Runner::at(8, 4);
        assert!(src.move_features(0, Move::Stay)[1] > 0.0);
    }

    #[test]
    fn keyboard_drag_and_tap_input_move_the_player_one_cell_per_tick() {
        let mut input = InputState::default();
        assert_eq!(input_move(input), Move::Stay);
        input.set_key(Key::Left, true);
        assert_eq!(input_move(input), Move::Left);
        input.consume_edges();
        assert_eq!(input_move(input), Move::Left);
        input.set_key(Key::Down, true);
        assert_eq!(input_move(input), Move::Down);

        let mut g = quiet_game();
        let (x0, y0) = (g.runners[0].x, g.runners[0].y);
        let mut press = InputState::default();
        press.set_key(Key::Right, true);
        g.step(0.05, false, press);
        assert_eq!(g.tick, 0);
        g.step(0.15, false, InputState::default());
        assert_eq!(g.tick, 1);
        assert_eq!((g.runners[0].x, g.runners[0].y), (x0 + 1, y0));
        g.step(0.45, false, InputState::default());
        assert_eq!(g.tick, 3);
        assert_eq!((g.runners[0].x, g.runners[0].y), (x0 + 1, y0));

        assert!(!g.handle_tap(10.0, 100.0));
        assert!(!g.handle_tap(100.0, 10.0));
        assert!(!g.handle_tap(GRID_LEFT + CELL_PX * GRID_W as f64, 100.0));
        let (px, py) = (g.runners[0].x, g.runners[0].y);
        let at = |cx: usize, cy: usize| {
            (
                GRID_LEFT + (cx as f64 + 0.5) * CELL_PX,
                GRID_TOP + (cy as f64 + 0.5) * CELL_PX,
            )
        };
        for (cx, cy, want) in [
            (px + 3, py, (px + 1, py)),
            (0, py, (px - 1, py)),
            (px, py + 3, (px, py + 1)),
            (px, 0, (px, py - 1)),
            (px, py, (px, py)),
        ] {
            let (ax, ay) = at(cx, cy);
            g.runners[0] = Runner::at(px, py);
            assert!(g.handle_tap(ax, ay));
            g.step(TICK_SECS, false, InputState::default());
            assert_eq!((g.runners[0].x, g.runners[0].y), want);
        }
    }

    #[test]
    fn colour_ramp_runs_from_surface_through_blue_and_amber_to_coral() {
        let pal = Palette::default();
        assert_eq!(heat_color(&pal, 0.0), pal.bg_surface);
        assert_eq!(heat_color(&pal, -3.0), pal.bg_surface);
        assert_eq!(heat_color(&pal, f64::NAN), pal.bg_surface);
        assert_eq!(heat_color(&pal, 0.35), pal.blue);
        assert_eq!(heat_color(&pal, 0.7), pal.accent);
        assert_eq!(heat_color(&pal, 1.0), pal.coral);
        assert_eq!(heat_color(&pal, 9.0), pal.coral);
        assert_ne!(heat_color(&pal, 0.5), heat_color(&pal, 0.6));
        assert_eq!(
            lerp_rgb(Rgb(0, 0, 0), Rgb(100, 200, 50), 0.5),
            Rgb(50, 100, 25)
        );
        assert_eq!(
            lerp_rgb(Rgb(0, 0, 0), Rgb(100, 200, 50), 2.0),
            Rgb(100, 200, 50)
        );
    }

    #[test]
    fn shipped_apr_file_matches_the_built_in_policy() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../site/assets/games-apr/heat-runner.apr"
        );
        let bytes = std::fs::read(path).expect("heat-runner.apr is shipped");
        let policy = default_policy();
        assert_eq!(bytes, policy.encode_apr());
        let sums = std::fs::read_to_string(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../site/assets/games-apr/SHA256SUMS"
        ))
        .expect("SHA256SUMS");
        assert!(sums.contains(&format!("{}  heat-runner.apr", policy.file_sha256_hex())));
        assert_eq!(PolicyMlp::decode_apr(&bytes, None), Ok(policy));
    }
}
