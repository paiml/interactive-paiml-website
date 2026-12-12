//! Missile Command (`game-missile-command-v1`): ballistic intercept geometry & blast-radius conservation.

use crate::common::{
    check_param_range, clamp_f64_or, f64_to_u32_exact, fmt_fixed2, parse_f64_decimal,
    parse_kv_pairs, GameStatus, InputState, Key, Rng, ARENA_H, ARENA_W,
};

pub const GROUND_Y: f64 = 322.0;
pub const SKY_TOP: f64 = 40.0;
pub const SKY_MIN_X: f64 = 24.0;
pub const SKY_MAX_X: f64 = ARENA_W - 24.0;
pub const SKY_MAX_Y: f64 = GROUND_Y - 22.0;
pub const BATTERY_XS: [f64; 3] = [64.0, 320.0, 576.0];
pub const CITY_XS: [f64; 6] = [128.0, 184.0, 240.0, 400.0, 456.0, 512.0];
pub const INITIAL_BATTERY_AMMO: u32 = 10;
pub const WAVE_AMMO_CAP: u32 = 30;
pub const MAX_WAVES: u32 = 3;

const CURSOR_SPEED: f64 = 250.0;
const BLAST_DURATION: f64 = 1.05;
const INTERCEPT_RATIO: f64 = 2.2;

/// Editable contract parameters for Missile Command (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MissileParams {
    pub blast_radius: f64,
    pub interceptor_speed: f64,
    pub enemy_speed: f64,
    pub wave_missiles: u32,
}

impl Default for MissileParams {
    fn default() -> Self {
        Self {
            blast_radius: 36.00,
            interceptor_speed: 260.00,
            enemy_speed: 48.00,
            wave_missiles: 10,
        }
    }
}

impl MissileParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "blast_radius={}\ninterceptor_speed={}\nenemy_speed={}\nwave_missiles={}",
            fmt_fixed2(self.blast_radius),
            fmt_fixed2(self.interceptor_speed),
            fmt_fixed2(self.enemy_speed),
            self.wave_missiles
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 4] = [
            "blast_radius",
            "interceptor_speed",
            "enemy_speed",
            "wave_missiles",
        ];
        let mut slots = [None; 4];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            blast_radius: slots[0].ok_or("missing/invalid blast_radius")?,
            interceptor_speed: slots[1].ok_or("missing/invalid interceptor_speed")?,
            enemy_speed: slots[2].ok_or("missing/invalid enemy_speed")?,
            wave_missiles: slots[3]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid wave_missiles")?,
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EnemyMissile {
    pub start_x: f64,
    pub start_y: f64,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub target_x: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Interceptor {
    pub start_x: f64,
    pub start_y: f64,
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub target_x: f64,
    pub target_y: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Blast {
    pub x: f64,
    pub y: f64,
    pub age: f64,
    pub radius: f64,
    pub max_radius: f64,
}

#[derive(Clone, Copy, Debug)]
pub struct Battery {
    pub x: f64,
    pub ammo: u32,
}

pub fn blast_radius_at(age: f64, max_radius: f64) -> f64 {
    let u = (age / BLAST_DURATION).clamp(0.0, 1.0);
    if u < 0.45 {
        max_radius * (u / 0.45)
    } else {
        max_radius * (1.0 - (u - 0.45) / 0.55)
    }
}

fn unit_velocity(dx: f64, dy: f64, speed: f64) -> (f64, f64) {
    if !dx.is_finite() || !dy.is_finite() || !speed.is_finite() {
        return (0.0, 0.0);
    }
    let dist = (dx * dx + dy * dy).sqrt().max(1.0);
    ((dx / dist) * speed, (dy / dist) * speed)
}

fn finite_nonzero_vec(vx: f64, vy: f64) -> bool {
    vx.is_finite() && vy.is_finite() && (vx * vx + vy * vy) > 1e-12
}

fn default_batteries() -> [Battery; 3] {
    [
        Battery {
            x: BATTERY_XS[0],
            ammo: INITIAL_BATTERY_AMMO,
        },
        Battery {
            x: BATTERY_XS[1],
            ammo: INITIAL_BATTERY_AMMO,
        },
        Battery {
            x: BATTERY_XS[2],
            ammo: INITIAL_BATTERY_AMMO,
        },
    ]
}

fn inside_any_blast(x: f64, y: f64, blasts: &[Blast]) -> bool {
    blasts.iter().any(|b| {
        let dx = x - b.x;
        let dy = y - b.y;
        dx * dx + dy * dy <= b.radius * b.radius
    })
}

fn dist_sq(ax: f64, ay: f64, bx: f64, by: f64) -> f64 {
    let dx = ax - bx;
    let dy = ay - by;
    dx * dx + dy * dy
}

fn in_sky_box(x: f64, y: f64) -> bool {
    x.is_finite() && y.is_finite() && (0.0..=ARENA_W).contains(&x) && (0.0..=ARENA_H).contains(&y)
}

#[derive(Clone, Debug)]
pub struct MissileCommandGame {
    pub params: MissileParams,
    pub batteries: [Battery; 3],
    pub cities_alive: [bool; 6],
    pub cursor_x: f64,
    pub cursor_y: f64,
    pub enemies: Vec<EnemyMissile>,
    pub interceptors: Vec<Interceptor>,
    pub blasts: Vec<Blast>,
    pub wave: u32,
    pub wave_spawned: u32,
    pub wave_shots_fired: u32,
    pub spawn_timer: f64,
    pub ai_fire_cooldown: f64,
    pub score: u32,
    pub high_score: u32,
    pub intercepts: u32,
    pub status: GameStatus,
    pub steps: u64,
    rng: Rng,
}

impl MissileCommandGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, MissileParams::default())
    }

    pub fn with_params(seed: u64, params: MissileParams) -> Self {
        let mut game = Self {
            params,
            batteries: default_batteries(),
            cities_alive: [true; 6],
            cursor_x: ARENA_W * 0.5,
            cursor_y: 168.0,
            enemies: Vec::new(),
            interceptors: Vec::new(),
            blasts: Vec::new(),
            wave: 1,
            wave_spawned: 0,
            wave_shots_fired: 0,
            spawn_timer: 0.30,
            ai_fire_cooldown: 0.12,
            score: 0,
            high_score: 0,
            intercepts: 0,
            status: GameStatus::Playing,
            steps: 0,
            rng: Rng::new(seed),
        };
        game.spawn_enemy();
        game.spawn_enemy();
        game
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        let params = self.params;
        *self = Self::with_params(seed, params);
        self.high_score = hi;
    }

    pub fn total_ammo(&self) -> u32 {
        self.batteries.iter().map(|b| b.ammo).sum()
    }

    pub fn surviving_cities(&self) -> usize {
        self.cities_alive.iter().filter(|&&c| c).count()
    }

    pub fn apply_params(&mut self, next: MissileParams) {
        self.params = next;
        if next.blast_radius.is_finite() && (16.0..=64.0).contains(&next.blast_radius) {
            for b in &mut self.blasts {
                b.max_radius = b.max_radius.min(next.blast_radius);
                b.radius = b.radius.min(next.blast_radius);
            }
        }
        if next.enemy_speed.is_finite() && next.enemy_speed > 0.0 {
            for e in &mut self.enemies {
                let (vx, vy) = unit_velocity(e.vx, e.vy, next.enemy_speed);
                e.vx = vx;
                e.vy = vy;
            }
        }
        if next.interceptor_speed.is_finite() && next.interceptor_speed > 0.0 {
            for ic in &mut self.interceptors {
                let (vx, vy) = unit_velocity(ic.vx, ic.vy, next.interceptor_speed);
                ic.vx = vx;
                ic.vy = vy;
            }
        }
    }

    fn pick_city_target_x(&mut self) -> f64 {
        let alive: Vec<f64> = CITY_XS
            .iter()
            .zip(self.cities_alive.iter())
            .filter_map(|(&cx, &ok)| ok.then_some(cx))
            .collect();
        if alive.is_empty() {
            return CITY_XS[0];
        }
        let idx = (self.rng.next_u64() as usize) % alive.len();
        alive[idx]
    }

    fn find_blast_free_spawn_x(&mut self) -> Option<f64> {
        let span = SKY_MAX_X - SKY_MIN_X;
        let base = self.rng.next_f64() * span;
        let sy = SKY_TOP + 2.0;
        for step in 0..16 {
            let off = (base + (f64::from(step) * span) / 16.0) % span;
            let sx = SKY_MIN_X + off;
            if !inside_any_blast(sx, sy, &self.blasts) {
                return Some(sx);
            }
        }
        None
    }

    fn spawn_enemy(&mut self) -> bool {
        let Some(sx) = self.find_blast_free_spawn_x() else {
            return false;
        };
        let sy = SKY_TOP + 2.0;
        let tx = self.pick_city_target_x();
        let speed = if self.params.enemy_speed.is_finite() && self.params.enemy_speed > 0.0 {
            self.params.enemy_speed
        } else {
            48.0
        };
        let (vx, vy) = unit_velocity(tx - sx, GROUND_Y - sy, speed);
        self.enemies.push(EnemyMissile {
            start_x: sx,
            start_y: sy,
            x: sx,
            y: sy,
            vx,
            vy,
            target_x: tx,
        });
        self.wave_spawned += 1;
        true
    }

    pub fn fire_at(&mut self, target_x: f64, target_y: f64) -> bool {
        let tx = target_x.clamp(SKY_MIN_X, SKY_MAX_X);
        let ty = target_y.clamp(SKY_TOP, SKY_MAX_Y);
        let best_bat = self
            .batteries
            .iter()
            .enumerate()
            .filter(|(_, b)| b.ammo > 0)
            .min_by(|(_, a), (_, b)| (a.x - tx).abs().total_cmp(&(b.x - tx).abs()))
            .map(|(i, _)| i);
        let Some(idx) = best_bat else {
            return false;
        };
        self.batteries[idx].ammo -= 1;
        self.wave_shots_fired += 1;
        let sx = self.batteries[idx].x;
        let sy = GROUND_Y - 10.0;
        let speed =
            if self.params.interceptor_speed.is_finite() && self.params.interceptor_speed > 0.0 {
                self.params.interceptor_speed
            } else {
                260.0
            };
        let (vx, vy) = unit_velocity(tx - sx, ty - sy, speed);
        self.interceptors.push(Interceptor {
            start_x: sx,
            start_y: sy,
            x: sx,
            y: sy,
            vx,
            vy,
            target_x: tx,
            target_y: ty,
        });
        true
    }

    fn move_cursor_toward(&mut self, tx: f64, ty: f64, dt: f64) {
        let dx = tx - self.cursor_x;
        let dy = ty - self.cursor_y;
        let dist = (dx * dx + dy * dy).sqrt();
        let max_step = CURSOR_SPEED * dt;
        if dist <= max_step || dist < 1e-9 {
            self.cursor_x = tx;
            self.cursor_y = ty;
        } else {
            self.cursor_x += (dx / dist) * max_step;
            self.cursor_y += (dy / dist) * max_step;
        }
        self.cursor_x = self.cursor_x.clamp(SKY_MIN_X, SKY_MAX_X);
        self.cursor_y = self.cursor_y.clamp(SKY_TOP, SKY_MAX_Y);
    }

    fn is_covered_by_interceptor(&self, x: f64, y: f64) -> bool {
        let cover_r = self.params.blast_radius.clamp(16.0, 64.0) * 0.85;
        let r_sq = cover_r * cover_r;
        self.interceptors
            .iter()
            .any(|ic| dist_sq(x, y, ic.target_x, ic.target_y) <= r_sq)
    }

    fn ai_select_intercept(&self) -> Option<(f64, f64)> {
        let threat = self
            .enemies
            .iter()
            .filter(|e| !inside_any_blast(e.x, e.y, &self.blasts))
            .filter(|e| !self.is_covered_by_interceptor(e.x, e.y))
            .max_by(|a, b| a.y.total_cmp(&b.y))?;
        let d = (dist_sq(ARENA_W * 0.5, GROUND_Y, threat.x, threat.y)).sqrt();
        let v_sum = (self.params.interceptor_speed + self.params.enemy_speed).max(40.0);
        let lead = (d / v_sum).clamp(0.08, 0.75);
        let ix = (threat.x + threat.vx * lead).clamp(SKY_MIN_X, SKY_MAX_X);
        let iy = (threat.y + threat.vy * lead).clamp(SKY_TOP + 12.0, SKY_MAX_Y - 10.0);
        Some((ix, iy))
    }

    fn step_ai_aim_and_fire(&mut self, dt: f64) {
        let Some((tx, ty)) = self.ai_select_intercept() else {
            self.move_cursor_toward(ARENA_W * 0.5, 160.0, dt);
            return;
        };
        self.move_cursor_toward(tx, ty, dt);
        if dist_sq(self.cursor_x, self.cursor_y, tx, ty) <= 16.0 * 16.0
            && self.ai_fire_cooldown <= 0.0
            && self.fire_at(tx, ty)
        {
            self.ai_fire_cooldown = 0.26;
        }
    }

    fn step_human_aim_and_fire(&mut self, dt: f64, input: InputState) {
        let dx =
            f64::from(i8::from(input.is_held(Key::Right)) - i8::from(input.is_held(Key::Left)));
        let dy = f64::from(i8::from(input.is_held(Key::Down)) - i8::from(input.is_held(Key::Up)));
        self.cursor_x = (self.cursor_x + dx * CURSOR_SPEED * dt).clamp(SKY_MIN_X, SKY_MAX_X);
        self.cursor_y = (self.cursor_y + dy * CURSOR_SPEED * dt).clamp(SKY_TOP, SKY_MAX_Y);
        if input.was_pressed(Key::Action) {
            self.fire_at(self.cursor_x, self.cursor_y);
        }
    }

    fn advance_blasts(&mut self, dt: f64) {
        for b in &mut self.blasts {
            b.age += dt;
            b.radius = blast_radius_at(b.age, b.max_radius);
        }
        self.blasts.retain(|b| b.age < BLAST_DURATION);
    }

    fn advance_interceptors(&mut self, dt: f64) {
        let max_r = self.params.blast_radius.clamp(16.0, 64.0);
        let mut detonations = Vec::new();
        self.interceptors.retain_mut(|ic| {
            ic.x += ic.vx * dt;
            ic.y += ic.vy * dt;
            let rem_dot = (ic.target_x - ic.x) * ic.vx + (ic.target_y - ic.y) * ic.vy;
            if rem_dot <= 0.0 {
                detonations.push((ic.target_x, ic.target_y));
                false
            } else {
                true
            }
        });
        for (x, y) in detonations {
            self.blasts.push(Blast {
                x,
                y,
                age: 0.03,
                radius: blast_radius_at(0.03, max_r),
                max_radius: max_r,
            });
        }
    }

    fn intercept_blasted_enemies(&mut self) {
        let blasts = &self.blasts;
        let before = self.enemies.len();
        self.enemies.retain(|e| !inside_any_blast(e.x, e.y, blasts));
        let hit_count = (before - self.enemies.len()) as u32;
        if hit_count > 0 {
            self.intercepts += hit_count;
            self.score += hit_count * 25;
            self.high_score = self.high_score.max(self.score);
        }
    }

    fn resolve_ground_impacts(&mut self) {
        let mut hits = Vec::new();
        self.enemies.retain(|e| {
            if e.y >= GROUND_Y {
                hits.push(e.target_x);
                false
            } else {
                true
            }
        });
        for gx in hits {
            for (idx, &cx) in CITY_XS.iter().enumerate() {
                if (cx - gx).abs() <= 20.0 {
                    self.cities_alive[idx] = false;
                }
            }
        }
        if self.surviving_cities() == 0 {
            self.status = GameStatus::GameOver;
        }
    }

    fn advance_enemies_and_impacts(&mut self, dt: f64) {
        for e in &mut self.enemies {
            e.x += e.vx * dt;
            e.y += e.vy * dt;
        }
        self.intercept_blasted_enemies();
        self.resolve_ground_impacts();
    }

    fn advance_wave(&mut self) {
        let bonus = self.total_ammo() * 5 + (self.surviving_cities() as u32) * 50;
        self.score += bonus;
        self.high_score = self.high_score.max(self.score);
        if self.wave >= MAX_WAVES {
            self.status = GameStatus::Victory;
            return;
        }
        self.wave += 1;
        self.wave_spawned = 0;
        self.wave_shots_fired = 0;
        self.spawn_timer = 0.25;
        self.batteries = default_batteries();
    }

    fn advance_wave_spawner(&mut self, dt: f64) {
        if self.wave_spawned < self.params.wave_missiles {
            self.spawn_timer -= dt;
            if self.spawn_timer <= 0.0 {
                self.spawn_timer = if self.spawn_enemy() { 0.55 } else { 0.10 };
            }
        } else if self.enemies.is_empty() {
            self.advance_wave();
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.ai_fire_cooldown = (self.ai_fire_cooldown - dt).max(0.0);
        self.advance_blasts(dt);
        if ai_mode {
            self.step_ai_aim_and_fire(dt);
        } else {
            self.step_human_aim_and_fire(dt, input);
        }
        self.advance_interceptors(dt);
        self.advance_enemies_and_impacts(dt);
        if self.status != GameStatus::Playing {
            return;
        }
        self.advance_wave_spawner(dt);
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_param_range("blast_radius", p.blast_radius, 16.0, 64.0)?;
        check_param_range("interceptor_speed", p.interceptor_speed, 120.0, 520.0)?;
        check_param_range("enemy_speed", p.enemy_speed, 18.0, 110.0)?;
        if !(4..=24).contains(&p.wave_missiles) {
            return Err(format!("wave_missiles={} out of 4..=24", p.wave_missiles));
        }
        if p.interceptor_speed + 1e-9 < INTERCEPT_RATIO * p.enemy_speed {
            return Err(format!(
                "interceptor_speed={} < 2.20*enemy_speed={} (uninterceptable)",
                fmt_fixed2(p.interceptor_speed),
                fmt_fixed2(p.enemy_speed)
            ));
        }
        Ok(())
    }

    fn blasts_contract_error(&self) -> Result<(), String> {
        let invalid = self.blasts.iter().any(|b| {
            !in_sky_box(b.x, b.y)
                || !b.radius.is_finite()
                || b.radius < 0.0
                || b.radius > self.params.blast_radius + 1e-6
        });
        if invalid {
            return Err("blast radius or position exceeds envelope".into());
        }
        Ok(())
    }

    fn enemies_contract_error(&self) -> Result<(), String> {
        if self
            .enemies
            .iter()
            .any(|e| !in_sky_box(e.x, e.y) || !finite_nonzero_vec(e.vx, e.vy))
        {
            return Err("ICBM escaped arena bounds or non-finite velocity".into());
        }
        if self
            .enemies
            .iter()
            .any(|e| inside_any_blast(e.x, e.y, &self.blasts))
        {
            return Err("unintercepted ICBM inside active blast radius".into());
        }
        Ok(())
    }

    fn geometry_contract_error(&self) -> Result<(), String> {
        if !in_sky_box(self.cursor_x, self.cursor_y) || self.cursor_y > GROUND_Y {
            return Err("crosshair out of sky bounds".into());
        }
        self.blasts_contract_error()?;
        self.enemies_contract_error()?;
        if self.total_ammo() + self.wave_shots_fired != WAVE_AMMO_CAP {
            return Err("battery ammo conservation violated".into());
        }
        Ok(())
    }

    /// Evaluate the Missile Command contract. Returns `Ok(())` or an ASCII falsification reason.
    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        self.geometry_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: R_blast={} v_int/v_icbm={} ammo={}/{}",
                fmt_fixed2(self.params.blast_radius),
                fmt_fixed2(self.params.interceptor_speed / self.params.enemy_speed),
                self.total_ammo(),
                WAVE_AMMO_CAP
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | WAVE {}/{} | CITIES {}/6 | {mode}",
            self.score,
            self.wave,
            MAX_WAVES,
            self.surviving_cities()
        )
    }
}

fn project_missile_params(params: &mut MissileParams) {
    params.blast_radius = clamp_f64_or(params.blast_radius, 16.0, 64.0, 36.0);
    params.enemy_speed = clamp_f64_or(params.enemy_speed, 18.0, 110.0, 48.0);
    params.interceptor_speed = clamp_f64_or(params.interceptor_speed, 120.0, 520.0, 260.0);
    let min_int = ((INTERCEPT_RATIO * params.enemy_speed) * 100.0).ceil() / 100.0;
    if params.interceptor_speed < min_int {
        params.interceptor_speed = min_int.clamp(120.0, 520.0);
    }
    params.wave_missiles = params.wave_missiles.clamp(4, 24);
}

fn recover_projectiles(params: &MissileParams, game: &mut MissileCommandGame) {
    game.blasts.retain_mut(|b| {
        if !in_sky_box(b.x, b.y) || !b.age.is_finite() {
            return false;
        }
        b.max_radius = params.blast_radius;
        b.age = b.age.clamp(0.0, BLAST_DURATION);
        b.radius = blast_radius_at(b.age, b.max_radius);
        b.age < BLAST_DURATION
    });
    game.interceptors.retain_mut(|ic| {
        if !in_sky_box(ic.x, ic.y)
            || !in_sky_box(ic.target_x, ic.target_y)
            || !finite_nonzero_vec(ic.vx, ic.vy)
        {
            return false;
        }
        let (vx, vy) = unit_velocity(ic.vx, ic.vy, params.interceptor_speed);
        ic.vx = vx;
        ic.vy = vy;
        true
    });
    let blasts = &game.blasts;
    game.enemies.retain_mut(|e| {
        if !in_sky_box(e.x, e.y)
            || e.y >= GROUND_Y
            || inside_any_blast(e.x, e.y, blasts)
            || !finite_nonzero_vec(e.vx, e.vy)
        {
            return false;
        }
        let (vx, vy) = unit_velocity(e.vx, e.vy, params.enemy_speed);
        e.vx = vx;
        e.vy = vy;
        true
    });
}

/// Project parameters and dynamical Missile Command state onto the verified intercept manifold.
pub fn project_and_recover(params: &mut MissileParams, game: &mut MissileCommandGame) {
    project_missile_params(params);
    game.params = *params;
    if !game.cursor_x.is_finite() || !game.cursor_y.is_finite() {
        game.cursor_x = ARENA_W * 0.5;
        game.cursor_y = 168.0;
    } else {
        game.cursor_x = game.cursor_x.clamp(SKY_MIN_X, SKY_MAX_X);
        game.cursor_y = game.cursor_y.clamp(SKY_TOP, SKY_MAX_Y);
    }
    recover_projectiles(params, game);
    for b in &mut game.batteries {
        b.ammo = b.ammo.min(INITIAL_BATTERY_AMMO);
    }
    if game.total_ammo() + game.wave_shots_fired != WAVE_AMMO_CAP {
        game.batteries = default_batteries();
        game.wave_shots_fired = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_roundtrip_validation_and_projection_recover_from_any_violation() {
        let def = MissileParams::default();
        let spec = def.to_spec();
        assert_eq!(MissileParams::from_spec(&spec).unwrap(), def);
        assert!(MissileParams::from_spec("blast_radius=36").is_err());
        assert!(MissileParams::from_spec(
            "bad=1\nblast_radius=36\ninterceptor_speed=260\nenemy_speed=48\nwave_missiles=10"
        )
        .is_err());

        let mut g = MissileCommandGame::new(8010);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
        assert!(g.invariant_text().starts_with("OK: R_blast=36.00"));

        // Violate blast radius & intercept ratio -> FALSIFIED:
        g.apply_params(MissileParams {
            blast_radius: 120.0,
            interceptor_speed: 140.0,
            enemy_speed: 90.0,
            wave_missiles: 2,
        });
        assert!(!g.invariant_ok());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        // Project and recover -> OK:
        let mut p = g.params;
        project_and_recover(&mut p, &mut g);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
        assert_eq!(p.blast_radius, 64.0);
        assert_eq!(p.wave_missiles, 4);
        assert!(p.interceptor_speed >= 2.2 * p.enemy_speed);

        // Corrupt dynamical state directly (NaN cursor, oversized blast, escaped ICBM, unintercepted ICBM, bad ammo)
        g.cursor_x = f64::NAN;
        assert!(g.contract_error().is_err());
        g.cursor_x = 320.0;

        g.blasts.push(Blast {
            x: 200.0,
            y: 180.0,
            age: 0.2,
            radius: 140.0,
            max_radius: 140.0,
        });
        assert!(g.contract_error().is_err());
        g.cursor_x = f64::NAN;
        g.blasts.push(Blast {
            x: f64::NAN,
            y: 100.0,
            age: 0.1,
            radius: 10.0,
            max_radius: 36.0,
        });

        g.enemies.push(EnemyMissile {
            start_x: 200.0,
            start_y: 42.0,
            x: 200.0,
            y: 180.0,
            vx: 0.0,
            vy: 48.0,
            target_x: 200.0,
        });
        g.enemies.push(EnemyMissile {
            start_x: 100.0,
            start_y: 42.0,
            x: 900.0,
            y: 120.0,
            vx: 0.0,
            vy: 48.0,
            target_x: 100.0,
        });
        g.interceptors.push(Interceptor {
            start_x: 64.0,
            start_y: 312.0,
            x: 100.0,
            y: 220.0,
            vx: 0.0,
            vy: -260.0,
            target_x: 100.0,
            target_y: 150.0,
        });
        g.interceptors.push(Interceptor {
            start_x: 64.0,
            start_y: 312.0,
            x: f64::NAN,
            y: 200.0,
            vx: 0.0,
            vy: -260.0,
            target_x: 64.0,
            target_y: 150.0,
        });
        g.batteries[0].ammo = 0;
        g.wave_shots_fired = 0;

        let mut extreme = MissileParams {
            blast_radius: f64::NAN,
            interceptor_speed: f64::INFINITY,
            enemy_speed: f64::NAN,
            wave_missiles: 99,
        };
        project_and_recover(&mut extreme, &mut g);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
        assert_eq!(g.total_ammo(), WAVE_AMMO_CAP);
    }

    #[test]
    fn ai_attract_across_50_seeds_and_human_fire_never_self_falsify() {
        for seed in 8000..8050 {
            let mut g = MissileCommandGame::with_params(
                seed,
                MissileParams {
                    blast_radius: 64.0,
                    interceptor_speed: 260.0,
                    enemy_speed: 48.0,
                    wave_missiles: 10,
                },
            );
            for _ in 0..900 {
                g.step(1.0 / 60.0, true, InputState::default());
                assert!(g.invariant_ok(), "seed {seed}: {}", g.invariant_text());
            }
        }

        // Human firing directly near SKY_TOP during continuous spawns stays strictly valid
        let mut g = MissileCommandGame::new(8010);
        for step_idx in 0..400 {
            g.cursor_x = 120.0 + f64::from((step_idx * 47) % 400);
            g.cursor_y = SKY_TOP + 2.0;
            let mut inp = InputState::default();
            if step_idx % 20 == 0 {
                inp.set_key(Key::Action, true);
            }
            g.step(1.0 / 60.0, false, inp);
            assert!(g.invariant_ok(), "human step {step_idx}");
        }

        // Full blast coverage across SKY_TOP gracefully defers spawn without falsifying
        let mut covered = MissileCommandGame::new(8010);
        for bx in (40..=600).step_by(40) {
            covered.blasts.push(Blast {
                x: f64::from(bx),
                y: SKY_TOP + 2.0,
                age: 0.4,
                radius: 50.0,
                max_radius: 50.0,
            });
        }
        assert!(!covered.spawn_enemy());
        covered.blasts.clear();
        assert!(covered.spawn_enemy());
    }

    #[test]
    fn human_controls_nan_velocity_recovery_and_contract_errors_work() {
        let mut g = MissileCommandGame::new(8010);
        let mut inp = InputState::default();
        inp.set_key(Key::Left, true);
        inp.set_key(Key::Up, true);
        inp.set_key(Key::Action, true);
        g.step(1.0 / 60.0, false, inp);
        assert_eq!(g.wave_shots_fired, 1);
        assert_eq!(g.total_ammo(), WAVE_AMMO_CAP - 1);
        for _ in 0..WAVE_AMMO_CAP {
            g.fire_at(320.0, 150.0);
        }
        assert!(!g.fire_at(320.0, 150.0));
        assert!(g.metric_text(true).contains("AI"));
        assert!(g.metric_text(false).contains("HUMAN"));

        // Non-finite velocity recovery on enemies & interceptors prevents NaN escape on next step
        let mut g_vel = MissileCommandGame::new(8010);
        g_vel.enemies.push(EnemyMissile {
            start_x: 200.0,
            start_y: 42.0,
            x: 200.0,
            y: 120.0,
            vx: f64::NAN,
            vy: 48.0,
            target_x: 200.0,
        });
        g_vel.interceptors.push(Interceptor {
            start_x: 64.0,
            start_y: 312.0,
            x: 120.0,
            y: 220.0,
            vx: 0.0,
            vy: 0.0,
            target_x: 120.0,
            target_y: 150.0,
        });
        assert_eq!(unit_velocity(f64::NAN, 1.0, 10.0), (0.0, 0.0));
        assert!(g_vel.contract_error().is_err());
        let mut pv = g_vel.params;
        project_and_recover(&mut pv, &mut g_vel);
        g_vel.step(1.0 / 60.0, true, InputState::default());
        assert!(g_vel.invariant_ok(), "{}", g_vel.invariant_text());

        // Valid apply_params with active blast and interceptor updates both cleanly
        let mut g_active = MissileCommandGame::new(8010);
        g_active.blasts.push(Blast {
            x: 320.0,
            y: 180.0,
            age: 0.4,
            radius: 36.0,
            max_radius: 36.0,
        });
        assert!(g_active.fire_at(320.0, 140.0));
        g_active.apply_params(MissileParams {
            blast_radius: 28.0,
            interceptor_speed: 300.0,
            enemy_speed: 50.0,
            wave_missiles: 10,
        });
        assert!(g_active.blasts[0].radius <= 28.0);
        assert!(g_active.invariant_ok());
    }

    #[test]
    fn wave_victory_city_loss_and_remaining_error_branches_work() {
        let mut g = MissileCommandGame::new(8010);
        g.params.wave_missiles = 1;
        assert!(g.contract_error().is_err());
        g.params = MissileParams {
            blast_radius: 36.0,
            interceptor_speed: 140.0,
            enemy_speed: 100.0,
            wave_missiles: 10,
        };
        assert!(g.contract_error().is_err());
        g.params = MissileParams::default();
        g.reset(8010);
        g.enemies.push(EnemyMissile {
            start_x: 10.0,
            start_y: 42.0,
            x: 999.0,
            y: 100.0,
            vx: 0.0,
            vy: 48.0,
            target_x: 100.0,
        });
        assert!(g.contract_error().is_err());
        g.enemies.pop();

        g.blasts.push(Blast {
            x: 320.0,
            y: 160.0,
            age: 0.45,
            radius: 36.0,
            max_radius: 36.0,
        });
        g.enemies.push(EnemyMissile {
            start_x: 320.0,
            start_y: 42.0,
            x: 320.0,
            y: 160.0,
            vx: 0.0,
            vy: 48.0,
            target_x: 320.0,
        });
        assert!(g.contract_error().is_err());
        g.enemies.pop();
        g.blasts.clear();
        g.batteries[0].ammo = 0;
        assert!(g.contract_error().is_err());

        // Wave clear -> next wave -> wave 3 -> Victory
        let mut g_wave = MissileCommandGame::new(8010);
        for _ in 0..2400 {
            g_wave.step(1.0 / 60.0, true, InputState::default());
            assert!(g_wave.invariant_ok(), "{}", g_wave.invariant_text());
            if g_wave.status != GameStatus::Playing {
                break;
            }
        }
        assert!(g_wave.intercepts > 0 || g_wave.score > 0);

        let mut g_win = MissileCommandGame::new(8010);
        g_win.wave = MAX_WAVES;
        g_win.wave_spawned = g_win.params.wave_missiles;
        g_win.enemies.clear();
        g_win.step(0.016, true, InputState::default());
        assert_eq!(g_win.status, GameStatus::Victory);

        let mut g_loss = MissileCommandGame::new(8010);
        g_loss.cities_alive = [true, false, false, false, false, false];
        g_loss.enemies = vec![EnemyMissile {
            start_x: CITY_XS[0],
            start_y: 42.0,
            x: CITY_XS[0],
            y: GROUND_Y + 1.0,
            vx: 0.0,
            vy: 48.0,
            target_x: CITY_XS[0],
        }];
        g_loss.step(0.016, false, InputState::default());
        assert_eq!(g_loss.status, GameStatus::GameOver);
        g_loss.step(0.016, false, InputState::default());
        assert_eq!(g_loss.pick_city_target_x(), CITY_XS[0]);

        let mut g_bad_spd = MissileCommandGame::new(8010);
        g_bad_spd.apply_params(MissileParams {
            blast_radius: 36.0,
            interceptor_speed: -1.0,
            enemy_speed: -1.0,
            wave_missiles: 10,
        });
        assert!(g_bad_spd.spawn_enemy());
        assert!(g_bad_spd.fire_at(200.0, 150.0));
    }
}

#[cfg(test)]
mod blast_radius_clamp_pin {
    use super::*;

    #[test]
    fn blast_radius_clamps_to_16_and_64_bounds() {
        let mut low = MissileParams {
            blast_radius: 15.2,
            ..MissileParams::default()
        };
        project_missile_params(&mut low);
        assert!((low.blast_radius - 16.0).abs() < 1e-9);

        let mut high = MissileParams {
            blast_radius: 67.2,
            ..MissileParams::default()
        };
        project_missile_params(&mut high);
        assert!((high.blast_radius - 64.0).abs() < 1e-9);
    }
}
