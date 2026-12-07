//! Asteroids (`game-asteroids-v1`): exact T^2 wrap, nearest-image periodic SAT, 4L+2M+S+destroyed == 4L0.

use crate::common::{
    spawn_sparks, step_sparks, GameStatus, InputState, Key, Rng, Spark, Trail, ARENA_H, ARENA_W,
};
use core::f64::consts::TAU;

const INITIAL_LARGE: usize = 4;
const SHIP_R: f64 = 12.0;
const SHIP_ACCEL: f64 = 240.0;
const SHIP_ROT: f64 = 3.8;
const BULLET_SPEED: f64 = 420.0;
const BULLET_TTL: f64 = 1.15;
const FIRE_COOLDOWN: f64 = 0.22;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AsteroidSize {
    Large,
    Medium,
    Small,
}

impl AsteroidSize {
    pub fn radius(self) -> f64 {
        match self {
            Self::Large => 34.0,
            Self::Medium => 20.0,
            Self::Small => 11.0,
        }
    }

    pub fn units(self) -> usize {
        match self {
            Self::Large => 4,
            Self::Medium => 2,
            Self::Small => 1,
        }
    }

    pub fn score(self) -> u32 {
        match self {
            Self::Large => 20,
            Self::Medium => 50,
            Self::Small => 100,
        }
    }
}

#[derive(Clone, Debug)]
pub struct Asteroid {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub angle: f64,
    pub spin: f64,
    pub size: AsteroidSize,
    pub rx_scale: f64,
    pub ry_scale: f64,
    pub profile: [f64; 8],
}

impl Asteroid {
    pub fn world_poly(&self) -> [(f64, f64); 8] {
        let r = self.size.radius();
        let (rx, ry) = (r * self.rx_scale, r * self.ry_scale);
        let (ca, sa) = (self.angle.cos(), self.angle.sin());
        let mut pts = [(0.0, 0.0); 8];
        for (i, pt) in pts.iter_mut().enumerate() {
            let t = (i as f64) * (TAU / 8.0);
            let k = self.profile[i];
            let (lx, ly) = (rx * k * t.cos(), ry * k * t.sin());
            *pt = (self.x + lx * ca - ly * sa, self.y + lx * sa + ly * ca);
        }
        pts
    }
}

fn gen_profile(rng: &mut Rng) -> [f64; 8] {
    let mut p = [1.0; 8];
    for v in &mut p {
        *v = rng.next_range(0.84, 1.12);
    }
    p
}

#[derive(Clone, Copy, Debug)]
pub struct Bullet {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub ttl: f64,
}

/// Exact flat-torus wrap guarding IEEE-754 `(-1e-17).rem_euclid(L) == L`.
pub fn wrap_axis(mut p: f64, len: f64) -> f64 {
    while p >= len {
        p -= len;
    }
    while p < 0.0 {
        p += len;
    }
    if p >= len {
        p = 0.0;
    }
    p
}

/// Shortest signed delta on a 1D circle of circumference `len`.
pub fn nearest_delta(a: f64, b: f64, len: f64) -> f64 {
    let mut d = b - a;
    if d > 0.5 * len {
        d -= len;
    } else if d < -0.5 * len {
        d += len;
    }
    d
}

fn project_poly(poly: &[(f64, f64)], ax: f64, ay: f64) -> (f64, f64) {
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &(px, py) in poly {
        let p = px * ax + py * ay;
        lo = lo.min(p);
        hi = hi.max(p);
    }
    (lo, hi)
}

fn sat_axes_separate(a: &[(f64, f64)], b: &[(f64, f64)], ox: f64, oy: f64) -> bool {
    for i in 0..a.len() {
        let (x0, y0) = a[i];
        let (x1, y1) = a[(i + 1) % a.len()];
        let (nx, ny) = (-(y1 - y0), x1 - x0);
        let (alo, ahi) = project_poly(a, nx, ny);
        let (blo, bhi) = project_poly(b, nx, ny);
        let shift = ox * nx + oy * ny;
        if ahi < blo + shift || bhi + shift < alo {
            return true;
        }
    }
    false
}

/// Nearest-image periodic SAT overlap across `dx in {-W, 0, +W}`, `dy in {-H, 0, +H}`.
pub fn periodic_sat_overlap(a: &[(f64, f64)], b: &[(f64, f64)]) -> bool {
    for ox in [-ARENA_W, 0.0, ARENA_W] {
        for oy in [-ARENA_H, 0.0, ARENA_H] {
            if !sat_axes_separate(a, b, ox, oy) && !sat_axes_separate(b, a, -ox, -oy) {
                return true;
            }
        }
    }
    false
}

#[derive(Clone, Debug)]
pub struct AsteroidsGame {
    pub ship_x: f64,
    pub ship_y: f64,
    pub ship_vx: f64,
    pub ship_vy: f64,
    pub ship_angle: f64,
    pub invuln: f64,
    pub thrusting: bool,
    pub asteroids: Vec<Asteroid>,
    pub bullets: Vec<Bullet>,
    pub initial_large: usize,
    pub destroyed_units: usize,
    pub fire_cd: f64,
    pub lives: u32,
    pub wave: u32,
    pub score: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub steps: u64,
    pub sparks: Vec<Spark>,
    pub trail: Trail<14>,
    rng: Rng,
}

impl AsteroidsGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            ship_x: ARENA_W * 0.5,
            ship_y: ARENA_H * 0.5,
            ship_vx: 0.0,
            ship_vy: 0.0,
            ship_angle: -TAU * 0.25,
            invuln: 1.5,
            thrusting: false,
            asteroids: Vec::new(),
            bullets: Vec::new(),
            initial_large: INITIAL_LARGE,
            destroyed_units: 0,
            fire_cd: 0.0,
            lives: 3,
            wave: 1,
            score: 0,
            high_score: 0,
            status: GameStatus::Playing,
            steps: 0,
            sparks: Vec::new(),
            trail: Trail::default(),
            rng: Rng::new(seed),
        };
        g.spawn_wave(INITIAL_LARGE);
        g
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::new(seed);
        self.high_score = hi;
    }

    fn spawn_wave(&mut self, count: usize) {
        self.asteroids.clear();
        self.initial_large = count;
        self.destroyed_units = 0;
        for i in 0..count {
            let ang = (i as f64) * (TAU / count as f64) + self.rng.next_range(-0.3, 0.3);
            let dist = self.rng.next_range(120.0, 175.0);
            let x = wrap_axis(ARENA_W * 0.5 + ang.cos() * dist, ARENA_W);
            let y = wrap_axis(ARENA_H * 0.5 + ang.sin() * dist, ARENA_H);
            let spd = self.rng.next_range(35.0, 65.0);
            let dir = self.rng.next_range(0.0, TAU);
            let profile = gen_profile(&mut self.rng);
            self.asteroids.push(Asteroid {
                x,
                y,
                vx: spd * dir.cos(),
                vy: spd * dir.sin(),
                angle: self.rng.next_range(0.0, TAU),
                spin: self.rng.next_range(-1.2, 1.2),
                size: AsteroidSize::Large,
                rx_scale: self.rng.next_range(0.84, 1.0),
                ry_scale: self.rng.next_range(0.76, 0.96),
                profile,
            });
        }
    }

    pub fn ship_poly(&self) -> [(f64, f64); 3] {
        let (ca, sa) = (self.ship_angle.cos(), self.ship_angle.sin());
        let pts = [
            (SHIP_R, 0.0),
            (-SHIP_R * 0.75, SHIP_R * 0.7),
            (-SHIP_R * 0.75, -SHIP_R * 0.7),
        ];
        pts.map(|(lx, ly)| {
            (
                self.ship_x + lx * ca - ly * sa,
                self.ship_y + lx * sa + ly * ca,
            )
        })
    }

    pub fn size_counts(&self) -> (usize, usize, usize) {
        let mut l = 0;
        let mut m = 0;
        let mut s = 0;
        for a in &self.asteroids {
            match a.size {
                AsteroidSize::Large => l += 1,
                AsteroidSize::Medium => m += 1,
                AsteroidSize::Small => s += 1,
            }
        }
        (l, m, s)
    }

    fn fire_bullet(&mut self) {
        if self.fire_cd > 0.0 || self.bullets.len() >= 6 {
            return;
        }
        self.fire_cd = FIRE_COOLDOWN;
        let (ca, sa) = (self.ship_angle.cos(), self.ship_angle.sin());
        self.bullets.push(Bullet {
            x: wrap_axis(self.ship_x + ca * SHIP_R, ARENA_W),
            y: wrap_axis(self.ship_y + sa * SHIP_R, ARENA_H),
            vx: self.ship_vx + ca * BULLET_SPEED,
            vy: self.ship_vy + sa * BULLET_SPEED,
            ttl: BULLET_TTL,
        });
    }

    pub fn destroy_asteroid(&mut self, idx: usize) {
        let a = self.asteroids.swap_remove(idx);
        self.score += a.size.score();
        self.high_score = self.high_score.max(self.score);
        spawn_sparks(&mut self.sparks, a.x, a.y, &mut self.rng, 8, 125.0);
        let child = match a.size {
            AsteroidSize::Large => Some(AsteroidSize::Medium),
            AsteroidSize::Medium => Some(AsteroidSize::Small),
            AsteroidSize::Small => None,
        };
        if let Some(sz) = child {
            for sign in [-1.0, 1.0] {
                let perp_ang = a.vy.atan2(a.vx) + sign * 0.65;
                let spd = (a.vx.hypot(a.vy) * 1.28).clamp(50.0, 130.0);
                let profile = gen_profile(&mut self.rng);
                self.asteroids.push(Asteroid {
                    x: a.x,
                    y: a.y,
                    vx: spd * perp_ang.cos(),
                    vy: spd * perp_ang.sin(),
                    angle: a.angle + sign * 0.5,
                    spin: self.rng.next_range(-1.8, 1.8),
                    size: sz,
                    rx_scale: self.rng.next_range(0.84, 1.0),
                    ry_scale: self.rng.next_range(0.76, 0.96),
                    profile,
                });
            }
        } else {
            self.destroyed_units += 1;
        }
    }

    fn ai_controls(&self) -> (f64, bool, bool) {
        let Some(target) = self.asteroids.iter().min_by(|a, b| {
            let da = nearest_delta(self.ship_x, a.x, ARENA_W).hypot(nearest_delta(
                self.ship_y,
                a.y,
                ARENA_H,
            ));
            let db = nearest_delta(self.ship_x, b.x, ARENA_W).hypot(nearest_delta(
                self.ship_y,
                b.y,
                ARENA_H,
            ));
            da.total_cmp(&db)
        }) else {
            return (0.0, false, false);
        };
        let dx = nearest_delta(self.ship_x, target.x, ARENA_W);
        let dy = nearest_delta(self.ship_y, target.y, ARENA_H);
        let dist = dx.hypot(dy);
        let aim = dy.atan2(dx);
        let mut diff = aim - self.ship_angle;
        while diff > core::f64::consts::PI {
            diff -= TAU;
        }
        while diff < -core::f64::consts::PI {
            diff += TAU;
        }
        let rot = diff.clamp(-1.0, 1.0);
        let fire = diff.abs() < 0.22;
        let thrust = dist > 180.0 || (dist < 60.0 && diff.abs() > 1.2);
        (rot, thrust, fire)
    }

    fn resolve_collisions(&mut self) {
        let mut bi = 0;
        while bi < self.bullets.len() {
            let b = self.bullets[bi];
            let b_poly = [
                (b.x - 2.0, b.y - 2.0),
                (b.x + 2.0, b.y - 2.0),
                (b.x + 2.0, b.y + 2.0),
                (b.x - 2.0, b.y + 2.0),
            ];
            if let Some(ai) = self
                .asteroids
                .iter()
                .position(|a| periodic_sat_overlap(&b_poly, &a.world_poly()))
            {
                self.bullets.swap_remove(bi);
                self.destroy_asteroid(ai);
            } else {
                bi += 1;
            }
        }
        if self.invuln <= 0.0 {
            let ship_p = self.ship_poly();
            if self
                .asteroids
                .iter()
                .any(|a| periodic_sat_overlap(&ship_p, &a.world_poly()))
            {
                self.lives -= 1;
                if self.lives == 0 {
                    self.status = GameStatus::GameOver;
                } else {
                    self.ship_x = ARENA_W * 0.5;
                    self.ship_y = ARENA_H * 0.5;
                    self.ship_vx = 0.0;
                    self.ship_vy = 0.0;
                    self.invuln = 2.0;
                }
            }
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.fire_cd = (self.fire_cd - dt).max(0.0);
        self.invuln = (self.invuln - dt).max(0.0);
        step_sparks(&mut self.sparks, dt);

        let (rot_dir, thrust, fire) = if ai_mode {
            self.ai_controls()
        } else {
            let r =
                f64::from(i8::from(input.is_held(Key::Right)) - i8::from(input.is_held(Key::Left)));
            (r, input.is_held(Key::Up), input.was_pressed(Key::Action))
        };
        self.thrusting = thrust;
        self.ship_angle += rot_dir * SHIP_ROT * dt;
        if thrust {
            self.ship_vx += self.ship_angle.cos() * SHIP_ACCEL * dt;
            self.ship_vy += self.ship_angle.sin() * SHIP_ACCEL * dt;
        }
        let drag = (-0.55 * dt).exp();
        self.ship_vx *= drag;
        self.ship_vy *= drag;
        self.ship_x = wrap_axis(self.ship_x + self.ship_vx * dt, ARENA_W);
        self.ship_y = wrap_axis(self.ship_y + self.ship_vy * dt, ARENA_H);
        self.trail.push(self.ship_x, self.ship_y);

        if fire {
            self.fire_bullet();
        }
        for b in &mut self.bullets {
            b.x = wrap_axis(b.x + b.vx * dt, ARENA_W);
            b.y = wrap_axis(b.y + b.vy * dt, ARENA_H);
            b.ttl -= dt;
        }
        self.bullets.retain(|b| b.ttl > 0.0);
        for a in &mut self.asteroids {
            a.x = wrap_axis(a.x + a.vx * dt, ARENA_W);
            a.y = wrap_axis(a.y + a.vy * dt, ARENA_H);
            a.angle += a.spin * dt;
        }

        self.resolve_collisions();
        if self.asteroids.is_empty() && self.status == GameStatus::Playing {
            self.wave += 1;
            self.spawn_wave(INITIAL_LARGE + (self.wave as usize - 1).min(3));
        }
    }

    pub fn mass_units(&self) -> usize {
        self.asteroids.iter().map(|a| a.size.units()).sum()
    }

    pub fn invariant_ok(&self) -> bool {
        let mass = self.mass_units() + self.destroyed_units;
        mass == 4 * self.initial_large
            && self.ship_x >= 0.0
            && self.ship_x < ARENA_W
            && self.ship_y >= 0.0
            && self.ship_y < ARENA_H
    }

    pub fn invariant_text(&self) -> String {
        let tag = if self.invariant_ok() { "OK" } else { "FAIL" };
        format!(
            "game-asteroids-v1 {tag} | 4L+2M+S+d={}/{}",
            self.mass_units() + self.destroyed_units,
            4 * self.initial_large
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | HIGH {} | LIVES {} | WAVE {} | {mode}",
            self.score, self.high_score, self.lives, self.wave
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn torus_wrap_guards_ieee754_edge_and_periodic_sat_detects_across_seam() {
        let p = wrap_axis(-1e-17, ARENA_W);
        assert!((0.0..ARENA_W).contains(&p), "got {p}");
        assert_eq!(wrap_axis(ARENA_W, ARENA_W), 0.0);
        assert_eq!(wrap_axis(2.0 * ARENA_W + 5.0, ARENA_W), 5.0);

        let a = [(1.0, 100.0), (12.0, 108.0), (1.0, 116.0)];
        let b = [
            (ARENA_W - 4.0, 100.0),
            (ARENA_W + 6.0, 108.0),
            (ARENA_W - 4.0, 116.0),
        ];
        assert!(periodic_sat_overlap(&a, &b));

        let c = [(300.0, 200.0), (310.0, 200.0), (305.0, 210.0)];
        assert!(!periodic_sat_overlap(&a, &c));
    }

    #[test]
    fn mass_conservation_and_ai_attract_play_hold() {
        let mut g = AsteroidsGame::new(8004);
        assert!(g.invariant_ok());
        // Split Large -> 2 Med -> 4 Small -> 4 destroyed
        g.destroy_asteroid(0);
        assert!(g.invariant_ok());
        let med_idx = g
            .asteroids
            .iter()
            .position(|a| a.size == AsteroidSize::Medium)
            .unwrap();
        g.destroy_asteroid(med_idx);
        assert!(g.invariant_ok());
        let sm_idx = g
            .asteroids
            .iter()
            .position(|a| a.size == AsteroidSize::Small)
            .unwrap();
        let (_, _, sm_count) = g.size_counts();
        assert!(sm_count >= 1);
        g.destroy_asteroid(sm_idx);
        assert!(g.invariant_ok());

        for _ in 0..3600 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.invariant_text().contains("game-asteroids-v1 OK"));
        assert!(g.metric_text(true).contains("AI"));

        g.reset(8004);
        let mut inp = InputState::default();
        inp.set_key(Key::Up, true);
        inp.set_key(Key::Left, true);
        inp.set_key(Key::Action, true);
        g.step(0.02, false, inp);
        assert!(g.metric_text(false).contains("HUMAN"));

        // Ship collision -> respawn when lives > 1 -> GameOver when lives == 1
        g.invuln = 0.0;
        g.lives = 2;
        g.asteroids[0].x = g.ship_x;
        g.asteroids[0].y = g.ship_y;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.lives, 1);
        assert!(g.invuln > 1.5);
        assert_eq!(g.status, GameStatus::Playing);

        g.invuln = 0.0;
        g.asteroids[0].x = g.ship_x;
        g.asteroids[0].y = g.ship_y;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);
        let s = g.steps;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.steps, s);
        let (l, m, sv) = g.size_counts();
        assert_eq!(4 * l + 2 * m + sv, g.mass_units());
        g.asteroids.clear();
        assert_eq!(g.ai_controls(), (0.0, false, false));
    }
}
