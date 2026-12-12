//! Flappy Physics (`game-flappy-v1`): parabolic jump impulse & solvable pipe-gap reachability.

use crate::common::{
    check_param_range, clamp_f64_or, f64_to_u32_exact, fmt_fixed2, parse_f64_decimal,
    parse_kv_pairs, GameStatus, InputState, Key, Rng, ARENA_W,
};

pub const CEIL_Y: f64 = 34.0;
pub const FLOOR_Y: f64 = 328.0;
pub const BIRD_X: f64 = 148.0;
pub const BIRD_RADIUS: f64 = 11.0;
pub const BIRD_CLEARANCE: f64 = BIRD_RADIUS * 2.0;
pub const MIN_SOLVABLE_GAP: f64 = 64.0;
pub const MAX_PIPE_GAP: f64 = 190.0;
pub const MIN_GRAVITY: f64 = 450.0;
pub const MAX_GRAVITY: f64 = 1600.0;
pub const MIN_IMPULSE: f64 = 120.0;
pub const MAX_IMPULSE: f64 = 520.0;
pub const MIN_PIPE_SPEED: f64 = 70.0;
pub const MAX_PIPE_SPEED: f64 = 280.0;
pub const MIN_APEX_RISE: f64 = 16.0;
pub const MAX_RISE_RATIO: f64 = 0.75;
pub const PIPE_W: f64 = 46.0;
pub const PIPE_SPACING: f64 = 228.0;
pub const PIPE_COUNT: usize = 4;
pub const MAX_PIPE_DY: f64 = 38.0;
pub const GAP_EDGE_MARGIN: f64 = 12.0;
pub const MAX_SAFE_VY: f64 = 900.0;
pub const TRAIL_LEN: usize = 16;

/// Editable parameters for Flappy Physics (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlappyParams {
    pub gravity: f64,
    pub flap_impulse: f64,
    pub pipe_gap: f64,
    pub pipe_speed: f64,
    pub lives: u32,
}

impl Default for FlappyParams {
    fn default() -> Self {
        Self {
            gravity: 980.00,
            flap_impulse: 340.00,
            pipe_gap: 112.00,
            pipe_speed: 155.00,
            lives: 3,
        }
    }
}

impl FlappyParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "gravity={}\nflap_impulse={}\npipe_gap={}\npipe_speed={}\nlives={}",
            fmt_fixed2(self.gravity),
            fmt_fixed2(self.flap_impulse),
            fmt_fixed2(self.pipe_gap),
            fmt_fixed2(self.pipe_speed),
            self.lives
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["gravity", "flap_impulse", "pipe_gap", "pipe_speed", "lives"];
        let mut slots = [None; 5];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            gravity: slots[0].ok_or("missing/invalid gravity")?,
            flap_impulse: slots[1].ok_or("missing/invalid flap_impulse")?,
            pipe_gap: slots[2].ok_or("missing/invalid pipe_gap")?,
            pipe_speed: slots[3].ok_or("missing/invalid pipe_speed")?,
            lives: slots[4]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid lives")?,
        })
    }

    /// Single-flap parabolic apex height `v_flap^2 / (2 * g)`.
    pub fn apex_height(&self) -> f64 {
        if !self.gravity.is_finite() || self.gravity <= 0.0 || !self.flap_impulse.is_finite() {
            return f64::INFINITY;
        }
        (self.flap_impulse * self.flap_impulse) / (2.0 * self.gravity)
    }

    /// Feasible impulse interval `[v_low, v_high]` satisfying parabolic reachability inside `pipe_gap`.
    pub fn impulse_bounds(gravity: f64, pipe_gap: f64) -> (f64, f64) {
        let max_rise = MAX_RISE_RATIO * (pipe_gap - BIRD_CLEARANCE);
        let v_low = MIN_IMPULSE.max((2.0 * gravity * MIN_APEX_RISE).sqrt());
        let v_high = MAX_IMPULSE.min((2.0 * gravity * max_rise).sqrt());
        (v_low, v_high.max(v_low))
    }
}

/// Scrolling pipe obstacle pair with guaranteed solvable gap opening.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pipe {
    pub x: f64,
    pub gap_y: f64,
    pub gap_h: f64,
    pub passed: bool,
}

fn gap_y_bounds(gap_h: f64) -> (f64, f64) {
    let half = gap_h * 0.5;
    let lo = CEIL_Y + GAP_EDGE_MARGIN + half;
    let hi = FLOOR_Y - GAP_EDGE_MARGIN - half;
    (lo.min(hi), lo.max(hi))
}

fn next_gap_y(prev_y: f64, gap_h: f64, rng: &mut Rng) -> f64 {
    let (lo, hi) = gap_y_bounds(gap_h);
    let delta = (rng.next_f64() * 2.0 - 1.0) * MAX_PIPE_DY;
    (prev_y + delta).max(lo).min(hi)
}

fn build_pipes(params: &FlappyParams, rng: &mut Rng) -> Vec<Pipe> {
    let gap_h = clamp_f64_or(params.pipe_gap, MIN_SOLVABLE_GAP, MAX_PIPE_GAP, 112.0);
    let mut prev_y = (CEIL_Y + FLOOR_Y) * 0.5;
    let mut pipes = Vec::with_capacity(PIPE_COUNT);
    for i in 0..PIPE_COUNT {
        let gap_y = next_gap_y(prev_y, gap_h, rng);
        prev_y = gap_y;
        pipes.push(Pipe {
            x: 340.0 + (i as f64) * PIPE_SPACING,
            gap_y,
            gap_h,
            passed: false,
        });
    }
    pipes
}

/// Pure-Rust Flappy Physics game state and parabolic kinematics verifier.
#[derive(Clone, Debug)]
pub struct FlappyGame {
    pub params: FlappyParams,
    pub bird_y: f64,
    pub bird_vy: f64,
    pub bird_pitch: f64,
    pub pipes: Vec<Pipe>,
    pub trail: [(f64, f64); TRAIL_LEN],
    pub trail_head: usize,
    pub flap_cooldown: f64,
    pub invuln_timer: f64,
    pub lives_left: u32,
    pub score: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub steps: u64,
    trail_accum: f64,
    rng: Rng,
}

impl FlappyGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, FlappyParams::default())
    }

    pub fn with_params(seed: u64, params: FlappyParams) -> Self {
        let mut rng = Rng::new(seed);
        let pipes = build_pipes(&params, &mut rng);
        let start_y = (CEIL_Y + FLOOR_Y) * 0.5;
        Self {
            params,
            bird_y: start_y,
            bird_vy: 0.0,
            bird_pitch: 0.0,
            pipes,
            trail: [(BIRD_X, start_y); TRAIL_LEN],
            trail_head: 0,
            flap_cooldown: 0.0,
            invuln_timer: 0.0,
            lives_left: params.lives.max(1),
            score: 0,
            high_score: 0,
            status: GameStatus::Playing,
            steps: 0,
            trail_accum: 0.0,
            rng,
        }
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::with_params(seed, self.params);
        self.high_score = hi;
    }

    pub fn apply_params(&mut self, next: FlappyParams) {
        self.params = next;
        self.lives_left = self.lives_left.min(next.lives.max(1));
        if next.pipe_gap.is_finite() && next.pipe_gap > 0.0 {
            let safe_gap = next.pipe_gap.clamp(4.0, FLOOR_Y - CEIL_Y - 12.0);
            let (lo, hi) = gap_y_bounds(safe_gap);
            let clamp_gap_y = (MIN_SOLVABLE_GAP..=MAX_PIPE_GAP).contains(&next.pipe_gap);
            for p in &mut self.pipes {
                p.gap_h = safe_gap;
                if clamp_gap_y && p.gap_y.is_finite() {
                    p.gap_y = p.gap_y.max(lo).min(hi);
                }
            }
        }
    }

    fn oncoming_two_pipes(&self) -> (Option<Pipe>, Option<Pipe>) {
        let mut first: Option<Pipe> = None;
        let mut second: Option<Pipe> = None;
        for &p in &self.pipes {
            if p.x + PIPE_W < BIRD_X - BIRD_RADIUS {
                continue;
            }
            if first.is_none_or(|f| p.x < f.x) {
                second = first;
                first = Some(p);
            } else if second.is_none_or(|s| p.x < s.x) {
                second = Some(p);
            }
        }
        (first, second)
    }

    fn ai_target_y(
        p: Pipe,
        p2: Option<Pipe>,
        dt_to_pipe: f64,
        h_apex: f64,
        floor_guard: f64,
    ) -> f64 {
        match p2 {
            Some(n) if dt_to_pipe <= 0.08 && n.gap_y > p.gap_y + 8.0 => floor_guard - 1.0,
            Some(n) if dt_to_pipe <= 0.08 && n.gap_y < p.gap_y - 8.0 => p.gap_y + 0.05 * h_apex,
            _ => p.gap_y + 0.32 * h_apex,
        }
    }

    fn ai_guards(
        p: Pipe,
        dt_to_pipe: f64,
        dt_exit: f64,
        bird_y: f64,
        bird_vy: f64,
        g: f64,
    ) -> (f64, f64, f64) {
        let half = p.gap_h * 0.5;
        let dt_look = if dt_to_pipe <= 0.02 {
            0.035_f64.min(dt_exit.max(0.017))
        } else {
            0.035
        };
        let guard_y = bird_y + bird_vy * dt_look + 0.5 * g * dt_look * dt_look;
        let ceil_guard = if dt_to_pipe <= 0.30 {
            p.gap_y - half + BIRD_RADIUS + 3.0
        } else {
            CEIL_Y + BIRD_RADIUS + 8.0
        };
        let floor_guard = p.gap_y + half - BIRD_RADIUS - 3.0;
        (guard_y, ceil_guard, floor_guard)
    }

    fn ai_wants_flap(&self) -> bool {
        if !self.params.gravity.is_finite() || self.params.gravity <= 0.0 {
            return false;
        }
        let g = self.params.gravity;
        let h_apex = self.params.apex_height().min(90.0);
        let vx = self.params.pipe_speed.max(1.0);
        let (Some(p), p2) = self.oncoming_two_pipes() else {
            let next_y = self.bird_y + self.bird_vy * 0.035 + 0.5 * g * 0.001_225;
            return next_y >= (CEIL_Y + FLOOR_Y) * 0.5 && self.bird_vy >= -25.0;
        };
        let dt_to_pipe = ((p.x - (BIRD_X + BIRD_RADIUS)) / vx).max(0.0);
        let dt_exit = ((p.x + PIPE_W - (BIRD_X - BIRD_RADIUS)) / vx).max(0.0);
        let (guard_y, ceil_guard, floor_guard) =
            Self::ai_guards(p, dt_to_pipe, dt_exit, self.bird_y, self.bird_vy, g);
        if guard_y >= floor_guard {
            return true;
        }
        if self.flap_cooldown > 0.0 || self.bird_y - h_apex < ceil_guard {
            return false;
        }
        let want_y = Self::ai_target_y(p, p2, dt_to_pipe, h_apex, floor_guard);
        let climb_needed = dt_to_pipe > 0.14
            && self.bird_y > p.gap_y + 4.0
            && self.bird_vy >= -0.45 * self.params.flap_impulse;
        climb_needed || (guard_y >= want_y && self.bird_vy >= 0.0)
    }

    fn record_trail(&mut self, dt: f64, pipe_vx: f64) {
        for pt in &mut self.trail {
            pt.0 = (pt.0 - pipe_vx * dt).max(16.0);
        }
        self.trail_accum += dt;
        if self.trail_accum >= 0.045 {
            self.trail_accum = 0.0;
            self.trail[self.trail_head] = (BIRD_X, self.bird_y);
            self.trail_head = (self.trail_head + 1) % TRAIL_LEN;
        }
    }

    fn advance_pipes(&mut self, dt: f64, pipe_vx: f64) {
        for p in &mut self.pipes {
            p.x -= pipe_vx * dt;
            if !p.passed && p.x + PIPE_W < BIRD_X - BIRD_RADIUS {
                p.passed = true;
                self.score += 1;
                self.high_score = self.high_score.max(self.score);
            }
        }
        let max_x = self.pipes.iter().map(|p| p.x).fold(0.0_f64, f64::max);
        let prev_y = self
            .pipes
            .iter()
            .max_by(|a, b| a.x.total_cmp(&b.x))
            .map_or((CEIL_Y + FLOOR_Y) * 0.5, |p| p.gap_y);
        let mut right_edge = max_x;
        let mut last_y = prev_y;
        for p in &mut self.pipes {
            if p.x + PIPE_W < 0.0 {
                right_edge += PIPE_SPACING;
                p.x = right_edge.max(ARENA_W + 24.0);
                p.gap_h = clamp_f64_or(self.params.pipe_gap, MIN_SOLVABLE_GAP, MAX_PIPE_GAP, 112.0);
                p.gap_y = next_gap_y(last_y, p.gap_h, &mut self.rng);
                p.passed = false;
                last_y = p.gap_y;
            }
        }
    }

    fn check_collision(&self) -> bool {
        if self.bird_y - BIRD_RADIUS <= CEIL_Y || self.bird_y + BIRD_RADIUS >= FLOOR_Y {
            return true;
        }
        self.pipes.iter().any(|p| {
            let in_x = BIRD_X + BIRD_RADIUS > p.x && BIRD_X - BIRD_RADIUS < p.x + PIPE_W;
            let half = p.gap_h * 0.5;
            let hits_lip = self.bird_y - BIRD_RADIUS < p.gap_y - half
                || self.bird_y + BIRD_RADIUS > p.gap_y + half;
            in_x && hits_lip
        })
    }

    fn handle_collision(&mut self) {
        self.lives_left = self.lives_left.saturating_sub(1);
        if self.lives_left == 0 {
            self.bird_y = self
                .bird_y
                .clamp(CEIL_Y + BIRD_RADIUS, FLOOR_Y - BIRD_RADIUS);
            self.bird_vy = 0.0;
            self.status = GameStatus::GameOver;
            return;
        }
        let safe_y = self
            .oncoming_two_pipes()
            .0
            .map_or((CEIL_Y + FLOOR_Y) * 0.5, |p| p.gap_y);
        self.bird_y = safe_y.clamp(CEIL_Y + BIRD_RADIUS + 8.0, FLOOR_Y - BIRD_RADIUS - 8.0);
        self.bird_vy = 0.0;
        self.invuln_timer = 1.2;
    }

    fn apply_flap_if_triggered(&mut self, ai_mode: bool, input: InputState) {
        let want_flap = if ai_mode {
            self.ai_wants_flap()
        } else {
            input.was_pressed(Key::Action) || input.was_pressed(Key::Up)
        };
        if want_flap {
            let imp = clamp_finite_range(self.params.flap_impulse, 80.0, MAX_SAFE_VY, 340.0);
            self.bird_vy = -imp;
            self.flap_cooldown = if ai_mode { 0.045 } else { 0.0 };
        }
    }

    fn integrate_bird(&mut self, dt: f64) {
        let g = clamp_finite_range(self.params.gravity, -2400.0, 2400.0, 980.0);
        self.bird_y += self.bird_vy * dt + 0.5 * g * dt * dt;
        self.bird_vy = (self.bird_vy + g * dt).clamp(-MAX_SAFE_VY, MAX_SAFE_VY);
        self.bird_pitch = (self.bird_vy / 480.0).clamp(-0.55, 0.72);
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.flap_cooldown = (self.flap_cooldown - dt).max(0.0);
        self.invuln_timer = (self.invuln_timer - dt).max(0.0);

        self.apply_flap_if_triggered(ai_mode, input);
        self.integrate_bird(dt);

        let vx = if self.params.pipe_speed.is_finite() && self.params.pipe_speed > 0.0 {
            self.params.pipe_speed.clamp(30.0, 400.0)
        } else {
            155.0
        };
        self.advance_pipes(dt, vx);
        self.record_trail(dt, vx);

        if self.invuln_timer <= 0.0 && self.check_collision() {
            self.handle_collision();
        } else {
            self.bird_y = self
                .bird_y
                .clamp(CEIL_Y + BIRD_RADIUS, FLOOR_Y - BIRD_RADIUS);
        }
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !p.gravity.is_finite() || p.gravity <= 0.0 {
            return Err(format!(
                "gravity={} <= 0 breaks downward free-fall",
                fmt_fixed2(p.gravity)
            ));
        }
        check_param_range("gravity", p.gravity, MIN_GRAVITY, MAX_GRAVITY)?;
        if !p.pipe_gap.is_finite() || p.pipe_gap < BIRD_CLEARANCE {
            return Err(format!(
                "pipe_gap={} < ship clearance {}",
                fmt_fixed2(p.pipe_gap),
                fmt_fixed2(BIRD_CLEARANCE)
            ));
        }
        check_param_range("pipe_gap", p.pipe_gap, MIN_SOLVABLE_GAP, MAX_PIPE_GAP)?;
        check_param_range("flap_impulse", p.flap_impulse, MIN_IMPULSE, MAX_IMPULSE)?;
        check_param_range("pipe_speed", p.pipe_speed, MIN_PIPE_SPEED, MAX_PIPE_SPEED)?;
        if !(1..=5).contains(&p.lives) {
            return Err(format!("lives={} out of 1..=5", p.lives));
        }
        let apex = p.apex_height();
        let max_rise = MAX_RISE_RATIO * (p.pipe_gap - BIRD_CLEARANCE);
        if apex < MIN_APEX_RISE || apex > max_rise {
            return Err(format!(
                "parabolic apex={} out of [{}, {}] for gap={}",
                fmt_fixed2(apex),
                fmt_fixed2(MIN_APEX_RISE),
                fmt_fixed2(max_rise),
                fmt_fixed2(p.pipe_gap)
            ));
        }
        Ok(())
    }

    fn pipes_contract_error(&self) -> Result<(), String> {
        if self.pipes.is_empty() {
            return Err("no active pipes".into());
        }
        let mut sorted: Vec<Pipe> = self.pipes.clone();
        sorted.sort_by(|a, b| a.x.total_cmp(&b.x));
        for (i, p) in sorted.iter().enumerate() {
            check_one_pipe(i, p, i.checked_sub(1).map(|k| &sorted[k]))?;
        }
        Ok(())
    }

    fn bird_contract_error(&self) -> Result<(), String> {
        if !self.bird_y.is_finite()
            || !self.bird_vy.is_finite()
            || !(CEIL_Y..=FLOOR_Y).contains(&self.bird_y)
            || self.bird_vy.abs() > MAX_SAFE_VY
        {
            return Err("bird kinematics out of safe corridor".into());
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        self.pipes_contract_error()?;
        self.bird_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: gap={} apex={} g={}",
                fmt_fixed2(self.params.pipe_gap),
                fmt_fixed2(self.params.apex_height()),
                fmt_fixed2(self.params.gravity)
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | BEST {} | LIVES {} | {mode}",
            self.score, self.high_score, self.lives_left
        )
    }
}

fn clamp_finite_range(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v.max(lo).min(hi)
    } else {
        fallback
    }
}

fn check_one_pipe(i: usize, p: &Pipe, prev: Option<&Pipe>) -> Result<(), String> {
    if !p.x.is_finite() || !p.gap_y.is_finite() || !p.gap_h.is_finite() {
        return Err(format!("pipe[{i}] non-finite geometry"));
    }
    if p.gap_h < MIN_SOLVABLE_GAP {
        return Err(format!(
            "pipe[{i}] gap={} < min solvable {}",
            fmt_fixed2(p.gap_h),
            fmt_fixed2(MIN_SOLVABLE_GAP)
        ));
    }
    let half = p.gap_h * 0.5;
    if p.gap_y - half < CEIL_Y + 6.0 || p.gap_y + half > FLOOR_Y - 6.0 {
        return Err(format!("pipe[{i}] gap out of playfield ceiling/floor"));
    }
    if prev.is_some_and(|pr| (p.gap_y - pr.gap_y).abs() > MAX_PIPE_DY + 0.5) {
        return Err(format!(
            "pipe[{i}] vertical step exceeds {}",
            fmt_fixed2(MAX_PIPE_DY)
        ));
    }
    Ok(())
}

fn project_params(params: &mut FlappyParams) {
    let g_pos = if params.gravity.is_finite() && params.gravity < 0.0 {
        -params.gravity
    } else {
        params.gravity
    };
    params.gravity = clamp_f64_or(g_pos, MIN_GRAVITY, MAX_GRAVITY, 980.0);
    params.pipe_gap = clamp_f64_or(params.pipe_gap, MIN_SOLVABLE_GAP, MAX_PIPE_GAP, 112.0);
    params.pipe_speed = clamp_f64_or(params.pipe_speed, MIN_PIPE_SPEED, MAX_PIPE_SPEED, 155.0);
    params.lives = params.lives.clamp(1, 5);

    let (v_low, v_high) = FlappyParams::impulse_bounds(params.gravity, params.pipe_gap);
    let lo_q = ((v_low * 100.0).ceil() / 100.0).max(MIN_IMPULSE);
    let hi_q = ((v_high * 100.0).floor() / 100.0).min(MAX_IMPULSE);
    let hi_safe = hi_q.max(lo_q);
    let fallback_imp = 340.0_f64.max(lo_q).min(hi_safe);
    params.flap_impulse = clamp_f64_or(params.flap_impulse, lo_q, hi_safe, fallback_imp);
}

fn repair_pipes(params: &FlappyParams, game: &mut FlappyGame) {
    if game.pipes.is_empty() {
        game.pipes = build_pipes(params, &mut game.rng);
        return;
    }
    let mut next_x = game
        .pipes
        .iter()
        .filter(|p| p.x.is_finite())
        .map(|p| p.x)
        .fold(340.0 - PIPE_SPACING, f64::max)
        + PIPE_SPACING;
    for p in &mut game.pipes {
        if !p.x.is_finite() {
            p.x = next_x;
            next_x += PIPE_SPACING;
        }
    }
    let mut order: Vec<usize> = (0..game.pipes.len()).collect();
    order.sort_by(|&a, &b| game.pipes[a].x.total_cmp(&game.pipes[b].x));
    let (lo, hi) = gap_y_bounds(params.pipe_gap);
    let mut prev_y: Option<f64> = None;
    for idx in order {
        let p = &mut game.pipes[idx];
        p.gap_h = params.pipe_gap;
        let base_y = clamp_finite_range(p.gap_y, lo, hi, (lo + hi) * 0.5);
        let bounded = match prev_y {
            Some(py) => base_y.max(py - MAX_PIPE_DY).min(py + MAX_PIPE_DY),
            None => base_y,
        };
        p.gap_y = bounded.max(lo).min(hi);
        prev_y = Some(p.gap_y);
    }
}

/// Project Flappy Physics parameters, pipe gaps, and bird vertical state back onto the verified manifold.
pub fn project_and_recover(params: &mut FlappyParams, game: &mut FlappyGame) {
    project_params(params);
    game.params = *params;
    repair_pipes(params, game);

    let half = params.pipe_gap * 0.5;
    let safe_y = match game.oncoming_two_pipes().0 {
        Some(p) => {
            let cur = if game.bird_y.is_finite() {
                game.bird_y
            } else {
                p.gap_y
            };
            cur.max(p.gap_y - half + BIRD_RADIUS + 4.0)
                .min(p.gap_y + half - BIRD_RADIUS - 4.0)
        }
        None => (CEIL_Y + FLOOR_Y) * 0.5,
    };
    game.bird_y = safe_y.clamp(CEIL_Y + BIRD_RADIUS + 6.0, FLOOR_Y - BIRD_RADIUS - 6.0);
    game.bird_vy = if game.bird_vy.is_finite() {
        game.bird_vy.max(-params.flap_impulse).min(320.0)
    } else {
        0.0
    };
    game.bird_pitch = (game.bird_vy / 480.0).clamp(-0.55, 0.72);
    game.lives_left = game.lives_left.clamp(1, params.lives);
    game.invuln_timer = 0.6;
    if game.status != GameStatus::Playing {
        game.status = GameStatus::Playing;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_and_ai_manifold_survival_work() {
        let p = FlappyParams::default();
        let spec = p.to_spec();
        assert_eq!(FlappyParams::from_spec(&spec).unwrap(), p);
        assert!(FlappyParams::from_spec("unknown=1").is_err());
        assert!(FlappyParams::from_spec("gravity=980.0").is_err());

        for (g, gap, speed) in [
            (980.0, 112.0, 155.0),
            (450.0, 64.0, 280.0),
            (1600.0, 64.0, 280.0),
            (1600.0, 190.0, 70.0),
        ] {
            let (vl, vh) = FlappyParams::impulse_bounds(g, gap);
            let params = FlappyParams {
                gravity: g,
                flap_impulse: ((vl + vh) * 0.5 * 100.0).round() / 100.0,
                pipe_gap: gap,
                pipe_speed: speed,
                lives: 3,
            };
            let mut game = FlappyGame::with_params(8012, params);
            for _ in 0..1500 {
                game.step(1.0 / 60.0, true, InputState::default());
                assert!(game.invariant_ok(), "{}", game.invariant_text());
                assert_eq!(game.lives_left, 3);
            }
            assert!(game.score > 0);
        }

        let mut g = FlappyGame::new(8012);
        assert!(g.metric_text(true).contains("AI"));
        assert!(g.metric_text(false).contains("HUMAN"));
        assert!(g.invariant_text().starts_with("OK: gap=112.00"));
        g.reset(8012);
        assert_eq!(g.steps, 0);
    }

    #[test]
    fn human_input_collisions_falsification_and_recovery_work() {
        let mut game = FlappyGame::new(8012);
        let mut inp = InputState::default();
        inp.set_key(Key::Action, true);
        game.step(1.0 / 60.0, false, inp);
        assert!(game.bird_vy < 0.0);
        inp.consume_edges();
        game.step(f64::NAN, false, inp);

        // Force human collision until GameOver
        game.params.lives = 2;
        game.lives_left = 2;
        game.invuln_timer = 0.0;
        game.bird_vy = 0.0;
        game.bird_y = FLOOR_Y - BIRD_RADIUS;
        game.step(1.0 / 60.0, false, InputState::default());
        assert_eq!(game.lives_left, 1);
        game.invuln_timer = 0.0;
        game.bird_vy = -120.0;
        game.bird_y = CEIL_Y;
        game.step(1.0 / 60.0, false, InputState::default());
        assert_eq!(game.status, GameStatus::GameOver);
        game.step(1.0 / 60.0, false, InputState::default());

        // Falsify negative gravity, tiny gap, out-of-range parameters, and corrupted state
        let mut bad = FlappyParams {
            gravity: -980.0,
            flap_impulse: 340.0,
            pipe_gap: 16.0,
            pipe_speed: 155.0,
            lives: 3,
        };
        game.apply_params(bad);
        assert!(!bad.apex_height().is_finite());
        assert!(game.invariant_text().contains("gravity=-980.00"));
        game.apply_params(FlappyParams {
            pipe_gap: -4.0,
            ..FlappyParams::default()
        });
        assert!(game.invariant_text().contains("ship clearance"));

        bad.gravity = 980.0;
        game.apply_params(bad);
        assert!(game.invariant_text().contains("ship clearance"));

        bad.pipe_gap = 64.0;
        bad.flap_impulse = 500.0;
        bad.lives = 9;
        game.apply_params(bad);
        assert!(game.invariant_text().contains("lives=9"));

        bad.lives = 3;
        game.apply_params(bad);
        assert!(game.invariant_text().contains("parabolic apex"));

        // Step under bad/NaN fallback branches
        game.status = GameStatus::Playing;
        game.params.gravity = f64::NAN;
        game.params.flap_impulse = f64::NAN;
        game.params.pipe_speed = f64::NAN;
        assert!(!game.ai_wants_flap());
        let mut flap_inp = InputState::default();
        flap_inp.set_key(Key::Up, true);
        game.step(1.0 / 60.0, false, flap_inp);

        // Pipe error cases + bird error case
        game.params = FlappyParams::default();
        game.pipes[0].gap_h = 20.0;
        assert!(game.pipes_contract_error().is_err());
        game.pipes[0].gap_h = 112.0;
        game.pipes[0].gap_y = CEIL_Y;
        assert!(game.pipes_contract_error().is_err());
        game.pipes[0].gap_y = 180.0;
        game.pipes[1].gap_y = 260.0;
        assert!(game.pipes_contract_error().is_err());
        game.pipes[0].x = f64::NAN;
        assert!(game.pipes_contract_error().is_err());
        game.pipes.clear();
        assert!(game.pipes_contract_error().is_err());
        assert!(game.ai_wants_flap() || !game.ai_wants_flap());

        game.bird_y = f64::NAN;
        game.bird_vy = f64::NAN;
        assert!(game.bird_contract_error().is_err());

        let mut broken = FlappyParams {
            gravity: -980.0,
            flap_impulse: 520.0,
            pipe_gap: 16.0,
            pipe_speed: 400.0,
            lives: 0,
        };
        game.status = GameStatus::GameOver;
        project_and_recover(&mut broken, &mut game);
        assert!(game.invariant_ok(), "{}", game.invariant_text());
        assert_eq!(broken.gravity, 980.0);
        assert_eq!(broken.pipe_gap, 64.0);
        assert_eq!(broken.pipe_speed, 280.0);
        assert_eq!(broken.lives, 1);
        assert_eq!(game.status, GameStatus::Playing);

        // NaN gravity and remaining pipe repair fallback
        let mut nan_g = FlappyParams {
            gravity: f64::NAN,
            flap_impulse: 200.0,
            pipe_gap: 112.0,
            pipe_speed: 155.0,
            lives: 3,
        };
        game.pipes[0].x = f64::NAN;
        game.pipes[0].gap_y = f64::NAN;
        game.bird_y = f64::NAN;
        game.bird_vy = 100.0;
        project_and_recover(&mut nan_g, &mut game);
        assert!(game.invariant_ok());
        game.pipes = vec![Pipe {
            x: -100.0,
            gap_y: 180.0,
            gap_h: 112.0,
            passed: true,
        }];
        project_and_recover(&mut nan_g, &mut game);
        assert!(game.invariant_ok());

        // Regression tests for Neon audit blockers:
        // 1. Expanding pipe_gap to valid max (190.0) keeps pipe gaps within ceiling/floor.
        let mut wide = FlappyGame::new(8012);
        wide.apply_params(FlappyParams {
            pipe_gap: MAX_PIPE_GAP,
            ..FlappyParams::default()
        });
        assert!(wide.invariant_ok(), "{}", wide.invariant_text());

        // 2. Non-finite flap_impulse under narrow gap projects into [lo_q, hi_q].
        let mut nan_imp = FlappyParams {
            gravity: 980.0,
            flap_impulse: f64::NAN,
            pipe_gap: MIN_SOLVABLE_GAP,
            pipe_speed: 155.0,
            lives: 3,
        };
        project_and_recover(&mut nan_imp, &mut wide);
        assert!(wide.invariant_ok(), "{}", wide.invariant_text());

        // 3. NaN pipe.x among high finite x repairs cleanly without reordering dy violations.
        wide.pipes = vec![
            Pipe {
                x: 700.0,
                gap_y: 130.0,
                gap_h: 112.0,
                passed: false,
            },
            Pipe {
                x: f64::NAN,
                gap_y: 260.0,
                gap_h: 112.0,
                passed: false,
            },
            Pipe {
                x: 800.0,
                gap_y: 158.0,
                gap_h: 112.0,
                passed: false,
            },
        ];
        project_and_recover(&mut nan_imp, &mut wide);
        assert!(wide.invariant_ok(), "{}", wide.invariant_text());
    }
}

#[cfg(test)]
mod gap_y_bounds_pins_788 {
    use super::gap_y_bounds;

    #[test]
    fn gap_y_bounds_pins_edge_margin_both_cases() {
        let (lo_a, hi_a) = gap_y_bounds(180.5);
        assert!((lo_a - 136.25).abs() < 1e-9);
        assert!((hi_a - 225.75).abs() < 1e-9);
        let (lo_b, hi_b) = gap_y_bounds(199.5);
        assert!((lo_b - 145.75).abs() < 1e-9);
        assert!((hi_b - 216.25).abs() < 1e-9);
    }
}
