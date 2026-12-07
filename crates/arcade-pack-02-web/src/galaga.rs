//! Galaga Formation (`game-galaga-v1`): cubic Bezier dive-path bounds & active projectile conservation.

use crate::common::{
    check_param_range, clamp_f64_or, f64_to_u32_exact, fmt_fixed2, parse_f64_decimal,
    parse_kv_pairs, GameStatus, InputState, Key, Rng, ARENA_W,
};

pub const ARENA_MIN_X: f64 = 24.0;
pub const ARENA_MAX_X: f64 = ARENA_W - 24.0;
pub const ARENA_MIN_Y: f64 = 40.0;
pub const ARENA_MAX_Y: f64 = 326.0;
pub const SHIP_R: f64 = 11.0;
pub const ENEMY_R: f64 = 10.0;
pub const PLAYER_Y: f64 = 306.0;
pub const PLAYER_SPEED: f64 = 240.0;
pub const PLAYER_BOLT_SPEED: f64 = 360.0;
pub const ENEMY_BOLT_SPEED: f64 = 175.0;
pub const FORM_ROWS: usize = 3;
pub const FORM_COLS: usize = 6;
pub const ENEMY_COUNT: usize = FORM_ROWS * FORM_COLS;
pub const ENEMY_SHOT_CAP: usize = 4;
pub const MAX_DIVERS: usize = 2;
pub const MAX_WAVES: u32 = 3;

pub const MIN_DIVE_SPEED: f64 = 50.0;
pub const MAX_DIVE_SPEED: f64 = 240.0;
pub const MIN_DIVE_SPAN: f64 = 24.0;
pub const MAX_DIVE_SPAN: f64 = 160.0;
pub const MIN_DIVE_MAX_Y: f64 = 140.0;
pub const MAX_DIVE_MAX_Y: f64 = ARENA_MAX_Y - ENEMY_R;
pub const MIN_SHOT_CAP: u32 = 1;
pub const MAX_SHOT_CAP: u32 = 4;

const FORM_START_Y: f64 = 68.0;
const FORM_DX: f64 = 48.0;
const FORM_DY: f64 = 32.0;

/// Editable contract parameters for Galaga Formation (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GalagaParams {
    pub dive_speed: f64,
    pub dive_span: f64,
    pub dive_max_y: f64,
    pub shot_cap: u32,
    pub lives: u32,
}

impl Default for GalagaParams {
    fn default() -> Self {
        Self {
            dive_speed: 135.00,
            dive_span: 110.00,
            dive_max_y: 286.00,
            shot_cap: 2,
            lives: 3,
        }
    }
}

impl GalagaParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "dive_speed={}\ndive_span={}\ndive_max_y={}\nshot_cap={}\nlives={}",
            fmt_fixed2(self.dive_speed),
            fmt_fixed2(self.dive_span),
            fmt_fixed2(self.dive_max_y),
            self.shot_cap,
            self.lives
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["dive_speed", "dive_span", "dive_max_y", "shot_cap", "lives"];
        let mut slots = [None; 5];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            dive_speed: slots[0].ok_or("missing/invalid dive_speed")?,
            dive_span: slots[1].ok_or("missing/invalid dive_span")?,
            dive_max_y: slots[2].ok_or("missing/invalid dive_max_y")?,
            shot_cap: slots[3]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid shot_cap")?,
            lives: slots[4]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid lives")?,
        })
    }
}

/// 2D arena coordinate.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vec2 {
    pub x: f64,
    pub y: f64,
}

impl Vec2 {
    pub fn in_arena(self) -> bool {
        self.x.is_finite()
            && self.y.is_finite()
            && self.x >= ARENA_MIN_X
            && self.x <= ARENA_MAX_X
            && self.y >= ARENA_MIN_Y
            && self.y <= ARENA_MAX_Y
    }
}

/// Cubic Bezier dive trajectory returning an enemy alien smoothly to formation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BezierDive {
    pub p0: Vec2,
    pub p1: Vec2,
    pub p2: Vec2,
    pub p3: Vec2,
    pub t: f64,
}

impl BezierDive {
    /// Evaluate cubic Bernstein polynomial B(t) for `t` in `[0, 1]`.
    pub fn eval(&self, t: f64) -> Vec2 {
        let u = 1.0 - t;
        let u2 = u * u;
        let t2 = t * t;
        let b0 = u2 * u;
        let b1 = 3.0 * u2 * t;
        let b2 = 3.0 * u * t2;
        let b3 = t2 * t;
        Vec2 {
            x: b0 * self.p0.x + b1 * self.p1.x + b2 * self.p2.x + b3 * self.p3.x,
            y: b0 * self.p0.y + b1 * self.p1.y + b2 * self.p2.y + b3 * self.p3.y,
        }
    }

    /// Convex-hull check: all 4 control points lie inside the verified arena.
    pub fn control_points_in_bounds(&self) -> bool {
        [self.p0, self.p1, self.p2, self.p3]
            .into_iter()
            .all(Vec2::in_arena)
    }
}

/// Formation alien entity with optional active Bezier dive state.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Alien {
    pub row: u8,
    pub col: u8,
    pub hp: u8,
    pub alive: bool,
    pub x: f64,
    pub y: f64,
    pub dive: Option<BezierDive>,
    pub fired_in_dive: bool,
}

/// Vertical plasma bolt (player upward or enemy downward).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bolt {
    pub x: f64,
    pub y: f64,
    pub vy: f64,
}

fn clamp_box(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if !v.is_finite() {
        return fallback;
    }
    if v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

fn slot_pos(form_cx: f64, row: u8, col: u8) -> Vec2 {
    let half_w = 0.5 * ((FORM_COLS - 1) as f64) * FORM_DX;
    Vec2 {
        x: form_cx - half_w + f64::from(col) * FORM_DX,
        y: FORM_START_Y + f64::from(row) * FORM_DY,
    }
}

fn build_formation(form_cx: f64) -> Vec<Alien> {
    let mut out = Vec::with_capacity(ENEMY_COUNT);
    for r in 0..FORM_ROWS {
        let hp = if r == 0 { 2 } else { 1 };
        for c in 0..FORM_COLS {
            let pos = slot_pos(form_cx, r as u8, c as u8);
            out.push(Alien {
                row: r as u8,
                col: c as u8,
                hp,
                alive: true,
                x: pos.x,
                y: pos.y,
                dive: None,
                fired_in_dive: false,
            });
        }
    }
    out
}

/// Pure-Rust Galaga Formation game state and Bezier/projectile contract verifier.
#[derive(Clone, Debug)]
pub struct GalagaGame {
    pub params: GalagaParams,
    pub player_x: f64,
    pub player_shots: Vec<Bolt>,
    pub enemy_shots: Vec<Bolt>,
    pub ready_player_shots: u32,
    pub total_player_fired: u64,
    pub total_player_retired: u64,
    pub total_enemy_fired: u64,
    pub total_enemy_retired: u64,
    pub aliens: Vec<Alien>,
    pub form_cx: f64,
    pub form_dir: f64,
    pub dive_timer: f64,
    pub fire_cooldown: f64,
    pub invuln_timer: f64,
    pub lives_left: u32,
    pub wave: u32,
    pub score: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub steps: u64,
    rng: Rng,
}

impl GalagaGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, GalagaParams::default())
    }

    pub fn with_params(seed: u64, params: GalagaParams) -> Self {
        let form_cx = ARENA_W * 0.5;
        let shot_cap = params.shot_cap.clamp(MIN_SHOT_CAP, MAX_SHOT_CAP);
        Self {
            params,
            player_x: form_cx,
            player_shots: Vec::with_capacity(MAX_SHOT_CAP as usize),
            enemy_shots: Vec::with_capacity(ENEMY_SHOT_CAP),
            ready_player_shots: shot_cap,
            total_player_fired: 0,
            total_player_retired: 0,
            total_enemy_fired: 0,
            total_enemy_retired: 0,
            aliens: build_formation(form_cx),
            form_cx,
            form_dir: 1.0,
            dive_timer: 0.45,
            fire_cooldown: 0.0,
            invuln_timer: 0.0,
            lives_left: params.lives.max(1),
            wave: 1,
            score: 0,
            high_score: 0,
            status: GameStatus::Playing,
            steps: 0,
            rng: Rng::new(seed),
        }
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::with_params(seed, self.params);
        self.high_score = hi;
    }

    pub fn apply_params(&mut self, next: GalagaParams) {
        self.params = next;
        if (1..=5).contains(&next.lives) {
            self.lives_left = self.lives_left.min(next.lives);
        }
        if (MIN_SHOT_CAP..=MAX_SHOT_CAP).contains(&next.shot_cap)
            && self.player_shots.len() <= next.shot_cap as usize
        {
            self.ready_player_shots = next.shot_cap - self.player_shots.len() as u32;
        }
    }

    pub fn alive_count(&self) -> usize {
        self.aliens.iter().filter(|a| a.alive).count()
    }

    pub fn active_diver_count(&self) -> usize {
        self.aliens
            .iter()
            .filter(|a| a.alive && a.dive.is_some())
            .count()
    }

    fn ai_desired_move(&self) -> f64 {
        let threat_x = self
            .enemy_shots
            .iter()
            .filter(|b| b.y > 165.0 && (b.x - self.player_x).abs() < 28.0)
            .max_by(|a, b| a.y.total_cmp(&b.y))
            .map(|b| b.x)
            .or_else(|| {
                self.aliens
                    .iter()
                    .filter(|a| a.alive && a.dive.is_some() && a.y > 220.0)
                    .filter(|a| (a.x - self.player_x).abs() < 34.0)
                    .max_by(|a, b| a.y.total_cmp(&b.y))
                    .map(|a| a.x)
            });
        if let Some(tx) = threat_x {
            return if self.player_x <= tx && self.player_x > ARENA_MIN_X + 46.0 {
                -1.0
            } else if self.player_x < ARENA_MAX_X - 46.0 {
                1.0
            } else {
                -1.0
            };
        }
        let target = self
            .aliens
            .iter()
            .filter(|a| a.alive)
            .max_by(|a, b| {
                let da = a.dive.is_some() as u8;
                let db = b.dive.is_some() as u8;
                da.cmp(&db).then_with(|| a.y.total_cmp(&b.y))
            })
            .map_or(ARENA_W * 0.5, |a| a.x);
        let dx = target - self.player_x;
        if dx.abs() < 6.0 {
            0.0
        } else {
            dx.signum()
        }
    }

    fn ai_wants_fire(&self) -> bool {
        self.aliens
            .iter()
            .any(|a| a.alive && (a.x - self.player_x).abs() < 16.0)
    }

    fn move_and_fire_player(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        let dir = if ai_mode {
            self.ai_desired_move()
        } else {
            f64::from(i8::from(input.is_held(Key::Right)) - i8::from(input.is_held(Key::Left)))
        };
        let next_x = self.player_x + dir * PLAYER_SPEED * dt;
        self.player_x = clamp_box(
            next_x,
            ARENA_MIN_X + SHIP_R,
            ARENA_MAX_X - SHIP_R,
            ARENA_W * 0.5,
        );

        let want_fire = if ai_mode {
            self.ai_wants_fire()
        } else {
            input.was_pressed(Key::Action) || input.was_pressed(Key::Up)
        };
        if want_fire && self.fire_cooldown <= 0.0 && self.ready_player_shots > 0 {
            self.ready_player_shots -= 1;
            self.player_shots.push(Bolt {
                x: self.player_x,
                y: PLAYER_Y - 10.0,
                vy: -PLAYER_BOLT_SPEED,
            });
            self.total_player_fired += 1;
            self.fire_cooldown = 0.14;
        }
    }

    fn advance_formation(&mut self, dt: f64) {
        let min_cx = ARENA_MIN_X + ENEMY_R + 0.5 * ((FORM_COLS - 1) as f64) * FORM_DX + 18.0;
        let max_cx = ARENA_W - min_cx;
        self.form_cx += self.form_dir * 42.0 * dt;
        if self.form_cx >= max_cx {
            self.form_cx = max_cx;
            self.form_dir = -1.0;
        } else if self.form_cx <= min_cx {
            self.form_cx = min_cx;
            self.form_dir = 1.0;
        }
    }

    fn maybe_launch_diver(&mut self, dt: f64) {
        self.dive_timer -= dt;
        if self.dive_timer > 0.0 || self.active_diver_count() >= MAX_DIVERS {
            return;
        }
        self.dive_timer = 1.05;
        let candidates: Vec<usize> = self
            .aliens
            .iter()
            .enumerate()
            .filter(|(_, a)| a.alive && a.dive.is_none())
            .map(|(i, _)| i)
            .collect();
        if candidates.is_empty() {
            return;
        }
        let pick = (self.rng.next_u64() as usize) % candidates.len();
        let idx = candidates[pick];
        let a = &mut self.aliens[idx];
        let p0 = slot_pos(self.form_cx, a.row, a.col);
        let dir = if p0.x < ARENA_W * 0.5 { 1.0 } else { -1.0 };
        let span = clamp_box(self.params.dive_span, 0.0, 260.0, 110.0);
        let max_y = clamp_box(self.params.dive_max_y, 80.0, 420.0, 286.0);
        let p1 = Vec2 {
            x: clamp_box(
                p0.x + dir * span,
                ARENA_MIN_X + ENEMY_R,
                ARENA_MAX_X - ENEMY_R,
                ARENA_W * 0.5,
            ),
            y: clamp_box(p0.y + 42.0, ARENA_MIN_Y + ENEMY_R, max_y, 120.0),
        };
        let p2 = Vec2 {
            x: clamp_box(
                self.player_x - 0.35 * dir * span,
                ARENA_MIN_X + ENEMY_R,
                ARENA_MAX_X - ENEMY_R,
                ARENA_W * 0.5,
            ),
            y: max_y,
        };
        a.dive = Some(BezierDive {
            p0,
            p1,
            p2,
            p3: p0,
            t: 0.0,
        });
        a.fired_in_dive = false;
    }

    fn step_alien(a: &mut Alien, form_cx: f64, t_rate: f64, dt: f64) -> Option<Bolt> {
        let home = slot_pos(form_cx, a.row, a.col);
        let Some(ref mut d) = a.dive else {
            a.x = home.x;
            a.y = home.y;
            return None;
        };
        d.p3 = home;
        d.t += t_rate * dt;
        if d.t >= 1.0 {
            a.dive = None;
            a.x = home.x;
            a.y = home.y;
            return None;
        }
        let pos = d.eval(d.t);
        a.x = pos.x;
        a.y = pos.y;
        if !a.fired_in_dive && d.t >= 0.32 && a.y < 230.0 {
            a.fired_in_dive = true;
            return Some(Bolt {
                x: a.x,
                y: a.y + 8.0,
                vy: ENEMY_BOLT_SPEED,
            });
        }
        None
    }

    fn update_aliens(&mut self, dt: f64) {
        let t_rate = clamp_box(self.params.dive_speed, 30.0, 320.0, 135.0) / 540.0;
        let form_cx = self.form_cx;
        let mut spawn_shots: Vec<Bolt> = Vec::new();
        for a in self.aliens.iter_mut().filter(|a| a.alive) {
            if let Some(b) = Self::step_alien(a, form_cx, t_rate, dt) {
                spawn_shots.push(b);
            }
        }
        let take_n = ENEMY_SHOT_CAP.saturating_sub(self.enemy_shots.len());
        let before = self.enemy_shots.len();
        self.enemy_shots
            .extend(spawn_shots.into_iter().take(take_n));
        self.total_enemy_fired += (self.enemy_shots.len() - before) as u64;
    }

    fn hit_alien_at(&mut self, b: Bolt) -> bool {
        let Some(a) = self.aliens.iter_mut().find(|a| {
            a.alive && (b.x - a.x).abs() <= ENEMY_R + 3.0 && (b.y - a.y).abs() <= ENEMY_R + 4.0
        }) else {
            return false;
        };
        a.hp = a.hp.saturating_sub(1);
        if a.hp == 0 {
            a.alive = false;
            a.dive = None;
            let pts = match a.row {
                0 => 150,
                1 => 80,
                _ => 50,
            };
            self.score += pts;
            self.high_score = self.high_score.max(self.score);
        }
        true
    }

    fn advance_player_bolts(&mut self, dt: f64) {
        let shots = std::mem::take(&mut self.player_shots);
        let mut kept = Vec::with_capacity(shots.len());
        let mut retired = 0u32;
        for mut b in shots {
            b.y += b.vy * dt;
            if b.y < ARENA_MIN_Y || self.hit_alien_at(b) {
                retired += 1;
                self.total_player_retired += 1;
            } else {
                kept.push(b);
            }
        }
        self.player_shots = kept;
        if retired > 0
            && (MIN_SHOT_CAP..=MAX_SHOT_CAP).contains(&self.params.shot_cap)
            && self.player_shots.len() <= self.params.shot_cap as usize
        {
            self.ready_player_shots = self.params.shot_cap - self.player_shots.len() as u32;
        }
    }

    fn advance_enemy_bolts(&mut self, dt: f64) {
        let shots = std::mem::take(&mut self.enemy_shots);
        let mut kept = Vec::with_capacity(shots.len());
        for mut b in shots {
            b.y += b.vy * dt;
            if b.y > ARENA_MAX_Y {
                self.total_enemy_retired += 1;
            } else {
                kept.push(b);
            }
        }
        self.enemy_shots = kept;
    }

    fn advance_bolts_and_hits(&mut self, dt: f64) {
        self.advance_player_bolts(dt);
        self.advance_enemy_bolts(dt);
    }

    fn hit_player(&mut self) {
        self.lives_left = self.lives_left.saturating_sub(1);
        if self.lives_left == 0 {
            self.status = GameStatus::GameOver;
            return;
        }
        self.invuln_timer = 1.2;
    }

    fn bolt_hits_player(&mut self) -> bool {
        let px = self.player_x;
        let shots = std::mem::take(&mut self.enemy_shots);
        let mut hit = false;
        let mut kept = Vec::with_capacity(shots.len());
        for b in shots {
            if !hit && (b.x - px).abs() <= SHIP_R + 3.0 && (b.y - PLAYER_Y).abs() <= SHIP_R + 4.0 {
                hit = true;
                self.total_enemy_retired += 1;
            } else {
                kept.push(b);
            }
        }
        self.enemy_shots = kept;
        hit
    }

    fn check_player_collisions(&mut self) {
        if self.invuln_timer > 0.0 {
            return;
        }
        if self.bolt_hits_player() {
            self.hit_player();
            return;
        }
        let px = self.player_x;
        let body_hit = self.aliens.iter().any(|a| {
            a.alive
                && a.dive.is_some()
                && (a.x - px).abs() <= SHIP_R + ENEMY_R - 2.0
                && (a.y - PLAYER_Y).abs() <= SHIP_R + ENEMY_R - 2.0
        });
        if body_hit {
            self.hit_player();
        }
    }

    fn check_wave_clear(&mut self) {
        if self.status != GameStatus::Playing || self.alive_count() > 0 {
            return;
        }
        if self.wave >= MAX_WAVES {
            self.status = GameStatus::Victory;
        } else {
            self.wave += 1;
            self.form_cx = ARENA_W * 0.5;
            self.aliens = build_formation(self.form_cx);
            self.dive_timer = 0.5;
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = clamp_box(dt, 0.0, 0.05, 0.016);
        self.steps += 1;
        self.fire_cooldown = (self.fire_cooldown - dt).max(0.0);
        self.invuln_timer = (self.invuln_timer - dt).max(0.0);

        self.move_and_fire_player(dt, ai_mode, input);
        self.advance_formation(dt);
        self.maybe_launch_diver(dt);
        self.update_aliens(dt);
        self.advance_bolts_and_hits(dt);
        self.check_player_collisions();
        self.check_wave_clear();
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_param_range("dive_speed", p.dive_speed, MIN_DIVE_SPEED, MAX_DIVE_SPEED)?;
        check_param_range("dive_span", p.dive_span, MIN_DIVE_SPAN, MAX_DIVE_SPAN)?;
        if !p.dive_max_y.is_finite()
            || p.dive_max_y < MIN_DIVE_MAX_Y
            || p.dive_max_y > MAX_DIVE_MAX_Y
        {
            return Err(format!(
                "dive_max_y={} outside arena [{}, {}]",
                fmt_fixed2(p.dive_max_y),
                fmt_fixed2(MIN_DIVE_MAX_Y),
                fmt_fixed2(MAX_DIVE_MAX_Y)
            ));
        }
        if !(MIN_SHOT_CAP..=MAX_SHOT_CAP).contains(&p.shot_cap) {
            return Err(format!(
                "shot_cap={} out of {}..={}",
                p.shot_cap, MIN_SHOT_CAP, MAX_SHOT_CAP
            ));
        }
        if !(1..=5).contains(&p.lives) {
            return Err(format!("lives={} out of 1..=5", p.lives));
        }
        Ok(())
    }

    fn check_alien_dive(i: usize, a: &Alien) -> Result<(), String> {
        if !(Vec2 { x: a.x, y: a.y }).in_arena() {
            return Err(format!("alien[{i}] outside arena"));
        }
        if let Some(d) = &a.dive {
            if !d.control_points_in_bounds() || !d.t.is_finite() || d.t < 0.0 || d.t > 1.0 {
                return Err(format!("alien[{i}] Bezier dive path out of arena bounds"));
            }
        }
        Ok(())
    }

    fn dive_path_contract_error(&self) -> Result<(), String> {
        if self.aliens.is_empty() {
            return Err("empty formation".into());
        }
        for (i, a) in self.aliens.iter().enumerate() {
            if a.alive {
                Self::check_alien_dive(i, a)?;
            }
        }
        if !(Vec2 {
            x: self.player_x,
            y: PLAYER_Y,
        })
        .in_arena()
        {
            return Err("player ship outside arena".into());
        }
        Ok(())
    }

    fn projectiles_contract_error(&self) -> Result<(), String> {
        let cap = self.params.shot_cap as usize;
        let active_p = self.player_shots.len();
        if active_p > cap {
            return Err(format!("active player shots {active_p} > shot_cap {cap}"));
        }
        if self.ready_player_shots as usize + active_p != cap {
            return Err(format!(
                "shot conservation {} + {} != {}",
                self.ready_player_shots, active_p, cap
            ));
        }
        if self.total_player_fired != self.total_player_retired + active_p as u64 {
            return Err("player projectile count conservation drift".into());
        }
        let active_e = self.enemy_shots.len();
        if active_e > ENEMY_SHOT_CAP
            || self.total_enemy_fired != self.total_enemy_retired + active_e as u64
        {
            return Err("enemy projectile conservation drift".into());
        }
        for b in self.player_shots.iter().chain(&self.enemy_shots) {
            if !(Vec2 { x: b.x, y: b.y }).in_arena() {
                return Err("projectile outside arena".into());
            }
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        self.dive_path_contract_error()?;
        self.projectiles_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: dive_y<={} shots={}/{} conv=0",
                fmt_fixed2(self.params.dive_max_y),
                self.player_shots.len(),
                self.params.shot_cap
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | WAVE {} | SHOTS {}/{} | {mode}",
            self.score, self.wave, self.ready_player_shots, self.params.shot_cap
        )
    }
}

fn clamp_vec_to_arena(v: Vec2, max_y: f64, fallback: Vec2) -> Vec2 {
    Vec2 {
        x: clamp_box(
            v.x,
            ARENA_MIN_X + ENEMY_R,
            ARENA_MAX_X - ENEMY_R,
            fallback.x,
        ),
        y: clamp_box(v.y, ARENA_MIN_Y + ENEMY_R, max_y, fallback.y),
    }
}

fn project_params(params: &mut GalagaParams) {
    params.dive_speed = clamp_f64_or(params.dive_speed, MIN_DIVE_SPEED, MAX_DIVE_SPEED, 135.0);
    params.dive_span = clamp_f64_or(params.dive_span, MIN_DIVE_SPAN, MAX_DIVE_SPAN, 110.0);
    params.dive_max_y = clamp_f64_or(params.dive_max_y, MIN_DIVE_MAX_Y, MAX_DIVE_MAX_Y, 286.0);
    params.shot_cap = params.shot_cap.clamp(MIN_SHOT_CAP, MAX_SHOT_CAP);
    params.lives = params.lives.clamp(1, 5);
}

fn recover_aliens(params: &GalagaParams, game: &mut GalagaGame) {
    let min_cx = ARENA_MIN_X + ENEMY_R + 0.5 * ((FORM_COLS - 1) as f64) * FORM_DX + 18.0;
    let max_cx = ARENA_W - min_cx;
    game.form_cx = clamp_box(game.form_cx, min_cx, max_cx, ARENA_W * 0.5);
    if game.aliens.is_empty() {
        game.aliens = build_formation(game.form_cx);
        return;
    }
    for a in &mut game.aliens {
        if !a.alive {
            continue;
        }
        let home = slot_pos(game.form_cx, a.row.min(2), a.col.min(5));
        if let Some(ref mut d) = a.dive {
            d.p0 = clamp_vec_to_arena(d.p0, params.dive_max_y, home);
            d.p1 = clamp_vec_to_arena(d.p1, params.dive_max_y, home);
            d.p2 = clamp_vec_to_arena(d.p2, params.dive_max_y, home);
            d.p3 = clamp_vec_to_arena(d.p3, params.dive_max_y, home);
            d.t = clamp_box(d.t, 0.0, 1.0, 0.0);
            let pos = d.eval(d.t);
            a.x = pos.x;
            a.y = pos.y;
        } else {
            a.x = home.x;
            a.y = home.y;
        }
    }
}

fn recover_projectiles(params: &GalagaParams, game: &mut GalagaGame) {
    let keep = |b: &Bolt| (Vec2 { x: b.x, y: b.y }).in_arena();
    game.player_shots.retain(keep);
    game.player_shots.truncate(params.shot_cap as usize);
    let active_p = game.player_shots.len() as u64;
    game.ready_player_shots = params.shot_cap - active_p as u32;
    game.total_player_fired = game.total_player_fired.max(active_p);
    game.total_player_retired = game.total_player_fired - active_p;

    game.enemy_shots.retain(keep);
    game.enemy_shots.truncate(ENEMY_SHOT_CAP);
    let active_e = game.enemy_shots.len() as u64;
    game.total_enemy_fired = game.total_enemy_fired.max(active_e);
    game.total_enemy_retired = game.total_enemy_fired - active_e;
}

/// Project Galaga dive-path bounds, projectile caps, and entity positions back onto the verified manifold.
pub fn project_and_recover(params: &mut GalagaParams, game: &mut GalagaGame) {
    project_params(params);
    game.params = *params;
    recover_aliens(params, game);
    recover_projectiles(params, game);
    game.player_x = clamp_box(
        game.player_x,
        ARENA_MIN_X + SHIP_R,
        ARENA_MAX_X - SHIP_R,
        ARENA_W * 0.5,
    );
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
    fn params_spec_bezier_bounds_and_ai_conservation_work() {
        let p = GalagaParams::default();
        let spec = p.to_spec();
        assert_eq!(GalagaParams::from_spec(&spec).unwrap(), p);
        assert!(GalagaParams::from_spec("unknown=1").is_err());
        assert!(GalagaParams::from_spec("dive_speed=135.0").is_err());

        let mut g = GalagaGame::new(8013);
        assert!(g.invariant_text().starts_with("OK: dive_y<="));
        assert!(g.metric_text(true).contains("AI"));
        assert!(g.metric_text(false).contains("HUMAN"));

        for _ in 0..900 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.score > 0);
        assert!(g.total_player_fired > 0);

        g.reset(8013);
        assert_eq!(g.steps, 0);
        assert_eq!(g.alive_count(), ENEMY_COUNT);
    }

    #[test]
    fn human_input_collisions_wave_clear_and_recovery_work() {
        let mut g = GalagaGame::new(8013);
        let mut inp = InputState::default();
        inp.set_key(Key::Right, true);
        inp.set_key(Key::Action, true);
        g.step(1.0 / 60.0, false, inp);
        assert_eq!(g.player_shots.len(), 1);
        assert_eq!(g.ready_player_shots, 1);
        inp.consume_edges();
        inp.set_key(Key::Right, false);
        inp.set_key(Key::Left, true);
        g.step(1.0 / 60.0, false, inp);
        g.step(f64::NAN, false, inp);

        // Wave progression & Victory
        for a in &mut g.aliens {
            a.alive = false;
        }
        g.step(1.0 / 60.0, false, InputState::default());
        assert_eq!(g.wave, 2);
        g.wave = MAX_WAVES;
        for a in &mut g.aliens {
            a.alive = false;
        }
        g.step(1.0 / 60.0, false, InputState::default());
        assert_eq!(g.status, GameStatus::Victory);
        g.step(1.0 / 60.0, false, InputState::default());

        // Collision with enemy bolt and diver -> GameOver
        g.reset(8013);
        g.lives_left = 2;
        g.enemy_shots.push(Bolt {
            x: g.player_x,
            y: PLAYER_Y,
            vy: ENEMY_BOLT_SPEED,
        });
        g.total_enemy_fired += 1;
        g.step(0.001, false, InputState::default());
        assert_eq!(g.lives_left, 1);

        g.invuln_timer = 0.0;
        g.aliens[0].dive = Some(BezierDive {
            p0: Vec2 {
                x: g.player_x,
                y: PLAYER_Y,
            },
            p1: Vec2 {
                x: g.player_x,
                y: PLAYER_Y,
            },
            p2: Vec2 {
                x: g.player_x,
                y: PLAYER_Y,
            },
            p3: Vec2 {
                x: g.player_x,
                y: PLAYER_Y,
            },
            t: 0.35,
        });
        g.step(0.001, false, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);
    }

    #[test]
    fn falsification_and_project_and_recover_repair_all_galaga_faults() {
        let mut g = GalagaGame::new(8013);
        let mut bad = GalagaParams {
            dive_speed: 320.0,
            dive_span: 240.0,
            dive_max_y: 390.0,
            shot_cap: 12,
            lives: 9,
        };
        g.apply_params(bad);
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        bad.dive_speed = 135.0;
        bad.dive_span = 110.0;
        g.apply_params(bad);
        assert!(g.invariant_text().contains("dive_max_y="));

        bad.dive_max_y = 286.0;
        g.apply_params(bad);
        assert!(g.invariant_text().contains("shot_cap="));

        bad.shot_cap = 2;
        g.apply_params(bad);
        assert!(g.invariant_text().contains("lives="));

        bad.lives = 3;
        g.apply_params(bad);
        g.player_shots = vec![
            Bolt {
                x: 200.0,
                y: 200.0,
                vy: -360.0,
            },
            Bolt {
                x: 220.0,
                y: 200.0,
                vy: -360.0,
            },
            Bolt {
                x: 240.0,
                y: 200.0,
                vy: -360.0,
            },
        ];
        assert!(g.projectiles_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        g.player_shots.truncate(2);
        g.ready_player_shots = 2;
        assert!(g.projectiles_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        g.ready_player_shots = 0;
        g.total_player_fired = 99;
        assert!(g.projectiles_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        g.total_player_fired = 2;
        g.total_player_retired = 0;
        g.total_enemy_fired = 99;
        assert!(g.projectiles_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        g.total_enemy_fired = g.total_enemy_retired;
        g.enemy_shots.clear();
        g.player_shots[0].y = -20.0;
        assert!(g.projectiles_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        g.player_shots.clear();
        g.ready_player_shots = 2;
        g.total_player_retired = g.total_player_fired;
        g.player_x = 999.0;
        assert!(g.dive_path_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        g.player_x = ARENA_W * 0.5;
        g.aliens[0].alive = true;
        g.aliens[0].x = -20.0;
        assert!(g.dive_path_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        g.aliens[0].x = 200.0;
        g.aliens[0].dive = Some(BezierDive {
            p0: Vec2 { x: 200.0, y: 80.0 },
            p1: Vec2 { x: 240.0, y: 120.0 },
            p2: Vec2 { x: 240.0, y: 410.0 },
            p3: Vec2 { x: 200.0, y: 80.0 },
            t: 0.5,
        });
        assert!(g.dive_path_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));
    }

    #[test]
    fn project_and_recover_repairs_all_galaga_faults() {
        let mut g = GalagaGame::new(8013);
        let mut broken = GalagaParams {
            dive_speed: f64::NAN,
            dive_span: 240.0,
            dive_max_y: 410.0,
            shot_cap: 12,
            lives: 0,
        };
        g.status = GameStatus::GameOver;
        g.aliens[0].alive = false;
        g.aliens[1].alive = true;
        g.aliens[1].dive = Some(BezierDive {
            p0: Vec2 { x: 200.0, y: 80.0 },
            p1: Vec2 { x: 700.0, y: 120.0 },
            p2: Vec2 { x: -10.0, y: 410.0 },
            p3: Vec2 { x: 200.0, y: 80.0 },
            t: 1.4,
        });
        g.player_x = f64::NAN;
        g.form_cx = -10.0;
        g.player_shots.push(Bolt {
            x: 200.0,
            y: 200.0,
            vy: -360.0,
        });
        g.enemy_shots.push(Bolt {
            x: 220.0,
            y: 220.0,
            vy: 175.0,
        });
        project_and_recover(&mut broken, &mut g);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
        assert_eq!(g.status, GameStatus::Playing);

        // Cover AI right-edge evasion, multi-bolt & multi-diver tie comparators, diver return, and no-candidate launch
        g.player_x = ARENA_MAX_X - 20.0;
        g.enemy_shots.push(Bolt {
            x: ARENA_MAX_X - 35.0,
            y: 230.0,
            vy: 175.0,
        });
        g.enemy_shots.push(Bolt {
            x: ARENA_MAX_X - 30.0,
            y: 250.0,
            vy: 175.0,
        });
        assert_eq!(g.ai_desired_move(), -1.0);
        g.enemy_shots.clear();
        g.player_x = 300.0;
        for (idx, y_val) in [(2, 245.0), (3, 255.0)] {
            g.aliens[idx].alive = true;
            g.aliens[idx].x = 310.0;
            g.aliens[idx].y = y_val;
            g.aliens[idx].dive = Some(BezierDive {
                p0: Vec2 { x: 310.0, y: 68.0 },
                p1: Vec2 { x: 310.0, y: 150.0 },
                p2: Vec2 { x: 310.0, y: 260.0 },
                p3: Vec2 { x: 310.0, y: 68.0 },
                t: 0.5,
            });
        }
        assert_eq!(g.ai_desired_move(), -1.0);
        g.aliens[1].dive = Some(BezierDive {
            p0: Vec2 { x: 200.0, y: 68.0 },
            p1: Vec2 { x: 240.0, y: 120.0 },
            p2: Vec2 { x: 240.0, y: 240.0 },
            p3: Vec2 { x: 200.0, y: 68.0 },
            t: 0.999,
        });
        g.update_aliens(0.05);
        assert!(g.aliens[1].dive.is_none());
        for a in &mut g.aliens {
            a.alive = false;
        }
        g.dive_timer = 0.0;
        g.maybe_launch_diver(0.016);

        g.aliens.clear();
        assert!(g.dive_path_contract_error().is_err());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));
        project_and_recover(&mut broken, &mut g);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
    }
}
