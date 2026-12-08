//! Space Invaders (`game-invaders-v1`): wave conservation, [margin, W-margin] lattice, step-down iff wall contact.
//!
//! Ground rule (differs from the arcade original): an invader that reaches [`GROUND_Y`] is removed.
//! It costs no life and never ends the game; only a bomb hit costs a life.

use crate::common::{
    spawn_sparks, step_sparks, GameStatus, InputState, Key, Rng, Spark, Trail, ARENA_H, ARENA_W,
};

pub const MARGIN: f64 = 24.0;
pub const COLS: usize = 11;
pub const ROWS: usize = 5;
pub const WAVE_FORMATION: usize = COLS * ROWS;
pub const ALIEN_W: f64 = 24.0;
pub const ALIEN_H: f64 = 16.0;
const STEP_DOWN: f64 = 12.0;
const PLAYER_Y: f64 = ARENA_H - 30.0;
/// The ground line, just under the cannon base. No invader is ever positioned below it.
pub const GROUND_Y: f64 = PLAYER_Y + 8.0;
const PLAYER_HALF_W: f64 = 14.0;
const PLAYER_SPEED: f64 = 260.0;

#[derive(Clone, Copy, Debug)]
pub struct Alien {
    pub x: f64,
    pub y: f64,
    pub row: usize,
    pub alive: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Shot {
    pub x: f64,
    pub y: f64,
    pub vy: f64,
    pub from_player: bool,
}

#[derive(Clone, Debug)]
pub struct SpaceInvadersGame {
    pub aliens: Vec<Alien>,
    pub dir: f64,
    pub destroyed: usize,
    pub landed: usize,
    pub wall_contacts: u64,
    pub step_downs: u64,
    pub player_x: f64,
    pub shots: Vec<Shot>,
    pub fire_cd: f64,
    pub alien_fire_cd: f64,
    pub lives: u32,
    pub wave: u32,
    pub score: u32,
    pub high_score: u32,
    pub streak: u32,
    pub hit_flash: f64,
    pub muzzle_flash: f64,
    pub sparks: Vec<Spark>,
    pub last_hit_inc: bool,
    pub status: GameStatus,
    pub steps: u64,
    pub trail: Trail<12>,
    rng: Rng,
}

impl SpaceInvadersGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            aliens: Vec::with_capacity(WAVE_FORMATION),
            dir: 1.0,
            destroyed: 0,
            landed: 0,
            wall_contacts: 0,
            step_downs: 0,
            player_x: ARENA_W * 0.5,
            shots: Vec::new(),
            fire_cd: 0.0,
            alien_fire_cd: 0.9,
            lives: 3,
            wave: 1,
            score: 0,
            high_score: 0,
            streak: 0,
            hit_flash: 0.0,
            muzzle_flash: 0.0,
            sparks: Vec::new(),
            last_hit_inc: true,
            status: GameStatus::Playing,
            steps: 0,
            trail: Trail::default(),
            rng: Rng::new(seed),
        };
        g.spawn_wave();
        g
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::new(seed);
        self.high_score = hi;
    }

    fn spawn_wave(&mut self) {
        self.aliens.clear();
        self.destroyed = 0;
        self.landed = 0;
        self.dir = 1.0;
        self.shots.clear();
        let start_x = 120.0;
        let start_y = 62.0;
        for row in 0..ROWS {
            for col in 0..COLS {
                self.aliens.push(Alien {
                    x: start_x + (col as f64) * 36.0,
                    y: start_y + (row as f64) * 24.0,
                    row,
                    alive: true,
                });
            }
        }
    }

    pub fn alive_count(&self) -> usize {
        self.aliens.iter().filter(|a| a.alive).count()
    }

    fn alive_bounds(&self) -> Option<(f64, f64)> {
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for a in &self.aliens {
            if a.alive {
                min_x = min_x.min(a.x - ALIEN_W * 0.5);
                max_x = max_x.max(a.x + ALIEN_W * 0.5);
            }
        }
        (min_x.is_finite()).then_some((min_x, max_x))
    }

    fn march_aliens(&mut self, dt: f64) {
        let Some((min_x, max_x)) = self.alive_bounds() else {
            return;
        };
        let alive = self.alive_count();
        let speed = 38.0 + ((WAVE_FORMATION - alive) as f64) * 2.4 + f64::from(self.wave - 1) * 8.0;
        let mut dx = self.dir * speed * dt;
        let mut dy = 0.0;
        if self.dir > 0.0 && max_x + dx > ARENA_W - MARGIN {
            dx = (ARENA_W - MARGIN) - max_x;
            self.dir = -1.0;
            dy = STEP_DOWN;
            self.wall_contacts += 1;
            self.step_downs += 1;
        } else if self.dir < 0.0 && min_x + dx < MARGIN {
            dx = MARGIN - min_x;
            self.dir = 1.0;
            dy = STEP_DOWN;
            self.wall_contacts += 1;
            self.step_downs += 1;
        }
        let lowest_center = GROUND_Y - ALIEN_H * 0.5;
        for a in &mut self.aliens {
            if a.alive {
                a.x += dx;
                a.y += dy;
                if a.y >= lowest_center {
                    a.y = lowest_center;
                    a.alive = false;
                    self.landed += 1;
                }
            }
        }
    }

    fn ai_controls(&self) -> (f64, bool) {
        // Dodge nearest low incoming alien bomb; otherwise align under lowest alive alien
        if let Some(bomb) = self
            .shots
            .iter()
            .filter(|s| {
                !s.from_player && s.y > PLAYER_Y - 110.0 && (s.x - self.player_x).abs() < 26.0
            })
            .min_by(|a, b| (PLAYER_Y - a.y).total_cmp(&(PLAYER_Y - b.y)))
        {
            let away = if bomb.x <= self.player_x { 1.0 } else { -1.0 };
            let target_x = if (self.player_x + away * 32.0) > ARENA_W - MARGIN - 16.0 {
                -1.0
            } else if (self.player_x + away * 32.0) < MARGIN + 16.0 {
                1.0
            } else {
                away
            };
            return (target_x, true);
        }
        let Some(target) = self.aliens.iter().filter(|a| a.alive).min_by(|a, b| {
            (a.x - self.player_x)
                .abs()
                .total_cmp(&(b.x - self.player_x).abs())
        }) else {
            return (0.0, false);
        };
        let dx = target.x - self.player_x;
        let move_dir = if dx.abs() > 3.0 { dx.signum() } else { 0.0 };
        (move_dir, dx.abs() < 12.0)
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.fire_cd = (self.fire_cd - dt).max(0.0);
        self.hit_flash = (self.hit_flash - dt).max(0.0);
        self.muzzle_flash = (self.muzzle_flash - dt).max(0.0);
        step_sparks(&mut self.sparks, dt);
        self.alien_fire_cd -= dt;

        let (move_dir, fire) = if ai_mode {
            self.ai_controls()
        } else {
            let m =
                f64::from(i8::from(input.is_held(Key::Right)) - i8::from(input.is_held(Key::Left)));
            (m, input.is_held(Key::Action))
        };
        self.player_x = (self.player_x + move_dir * PLAYER_SPEED * dt)
            .clamp(MARGIN + PLAYER_HALF_W, ARENA_W - MARGIN - PLAYER_HALF_W);

        let active_player_shots = self.shots.iter().filter(|s| s.from_player).count();
        if fire && self.fire_cd <= 0.0 && active_player_shots < 2 {
            self.fire_cd = 0.28;
            self.muzzle_flash = 0.08;
            self.shots.push(Shot {
                x: self.player_x,
                y: PLAYER_Y - 12.0,
                vy: -360.0,
                from_player: true,
            });
        }

        if self.alien_fire_cd <= 0.0 {
            self.alien_fire_cd = self.rng.next_range(0.55, 1.05);
            let alive_indices: Vec<usize> = self
                .aliens
                .iter()
                .enumerate()
                .filter_map(|(i, a)| a.alive.then_some(i))
                .collect();
            let idx = alive_indices[self.rng.next_usize(alive_indices.len())];
            let shooter = self.aliens[idx];
            self.shots.push(Shot {
                x: shooter.x,
                y: shooter.y + ALIEN_H * 0.5,
                vy: 185.0,
                from_player: false,
            });
        }

        for s in &mut self.shots {
            s.y += s.vy * dt;
        }
        self.trail.push(self.player_x, PLAYER_Y);
        self.resolve_shots();
        self.march_aliens(dt);

        if self.alive_count() == 0 {
            self.wave += 1;
            self.spawn_wave();
        }
    }

    fn hit_shot(&mut self, s: Shot) -> bool {
        if s.y < 0.0 || s.y > ARENA_H {
            return true;
        }
        if s.from_player {
            let Some(ai) = self.aliens.iter().position(|a| {
                a.alive
                    && (s.x - a.x).abs() <= ALIEN_W * 0.5 + 2.0
                    && (s.y - a.y).abs() <= ALIEN_H * 0.5 + 4.0
            }) else {
                return false;
            };
            let prev_score = self.score;
            let row = self.aliens[ai].row;
            let (ax, ay) = (self.aliens[ai].x, self.aliens[ai].y);
            self.aliens[ai].alive = false;
            self.destroyed += 1;
            self.streak = self.streak.saturating_add(1);
            self.score += ((ROWS - row) as u32) * 10 + self.streak.min(4) * 5;
            self.last_hit_inc &= self.score > prev_score;
            self.high_score = self.high_score.max(self.score);
            spawn_sparks(&mut self.sparks, ax, ay, &mut self.rng, 7, 115.0);
            return true;
        }
        if (s.x - self.player_x).abs() <= PLAYER_HALF_W && (s.y - PLAYER_Y).abs() <= 9.0 {
            if self.status != GameStatus::Playing {
                return true;
            }
            self.streak = 0;
            self.hit_flash = 0.25;
            spawn_sparks(
                &mut self.sparks,
                self.player_x,
                PLAYER_Y,
                &mut self.rng,
                10,
                130.0,
            );
            self.lives = self.lives.saturating_sub(1);
            if self.lives == 0 {
                self.status = GameStatus::GameOver;
            }
            return true;
        }
        false
    }

    fn resolve_shots(&mut self) {
        let mut i = 0;
        while i < self.shots.len() {
            if self.hit_shot(self.shots[i]) {
                self.shots.swap_remove(i);
            } else {
                i += 1;
            }
        }
    }

    pub fn invariant_ok(&self) -> bool {
        let bounds_ok = self.alive_bounds().is_none_or(|(min_x, max_x)| {
            min_x >= MARGIN - 1e-6 && max_x <= ARENA_W - MARGIN + 1e-6
        });
        let above_ground = self
            .aliens
            .iter()
            .all(|a| a.y + ALIEN_H * 0.5 <= GROUND_Y + 1e-6);
        self.alive_count() + self.destroyed + self.landed == WAVE_FORMATION
            && above_ground
            && self.step_downs == self.wall_contacts
            && bounds_ok
            && self.last_hit_inc
    }

    pub fn invariant_text(&self) -> String {
        let tag = if self.invariant_ok() { "OK" } else { "FAIL" };
        format!(
            "game-invaders-v1 {tag} | alive+dst+gnd={}/{} | step=wall({})",
            self.alive_count() + self.destroyed + self.landed,
            WAVE_FORMATION,
            self.step_downs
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

    const TICK: f64 = 1.0 / 60.0;

    fn assert_none_below_ground(g: &SpaceInvadersGame) {
        for a in &g.aliens {
            let bottom = a.y + ALIEN_H * 0.5;
            assert!(
                bottom <= GROUND_Y + 1e-9,
                "step {}: invader bottom {bottom} is below ground {GROUND_Y}",
                g.steps
            );
        }
    }

    #[test]
    fn no_invader_is_ever_below_the_ground_on_any_tick() {
        // One step-down from just above the ground would overshoot it.
        let mut g = SpaceInvadersGame::new(8005);
        g.alien_fire_cd = 1e9;
        g.aliens[0].x = ARENA_W - MARGIN - ALIEN_W * 0.5;
        g.aliens[0].y = GROUND_Y - ALIEN_H * 0.5 - 4.0;
        g.step(TICK, false, InputState::default());
        assert_none_below_ground(&g);

        // A whole unopposed descent, through several waves.
        let mut g = SpaceInvadersGame::new(8005);
        g.lives = u32::MAX;
        for _ in 0..30_000 {
            g.step(TICK, false, InputState::default());
            assert_none_below_ground(&g);
        }
    }

    #[test]
    fn invader_reaching_the_ground_is_removed_with_no_penalty() {
        let mut g = SpaceInvadersGame::new(8005);
        g.alien_fire_cd = 1e9;
        g.streak = 2;
        g.aliens[0].x = ARENA_W - MARGIN - ALIEN_W * 0.5;
        g.aliens[0].y = GROUND_Y - ALIEN_H * 0.5 - 4.0;
        g.step(TICK, false, InputState::default());
        assert!(!g.aliens[0].alive, "landed invader must disappear");
        assert_eq!(g.alive_count(), WAVE_FORMATION - 1);
        assert_eq!(g.status, GameStatus::Playing);
        assert_eq!((g.lives, g.score, g.streak, g.wave), (3, 0, 2, 1));
        assert!(g.invariant_ok(), "{}", g.invariant_text());
    }

    #[test]
    fn wave_that_lands_entirely_moves_to_the_next_wave_not_game_over() {
        let mut g = SpaceInvadersGame::new(8005);
        for _ in 0..30_000 {
            g.alien_fire_cd = 1e9;
            g.step(TICK, false, InputState::default());
            assert_eq!(g.status, GameStatus::Playing, "step {}", g.steps);
            assert_eq!(g.lives, 3);
            assert!(g.invariant_ok(), "{}", g.invariant_text());
            if g.wave > 1 {
                break;
            }
        }
        assert_eq!(g.wave, 2);
        assert_eq!(g.alive_count(), WAVE_FORMATION);
    }

    #[test]
    fn wave_conservation_wall_step_down_and_score_monotone_hold() {
        let mut g = SpaceInvadersGame::new(8005);
        assert!(g.invariant_ok());
        for _ in 0..3500 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.step_downs > 0);
        assert!(g.destroyed > 0 || g.wave > 1);
        assert!(g.invariant_text().contains("game-invaders-v1 OK"));
        assert!(g.metric_text(true).contains("AI"));

        g.reset(8005);
        let mut inp = InputState::default();
        inp.set_key(Key::Left, true);
        inp.set_key(Key::Action, true);
        g.step(0.02, false, inp);
        assert!(g.metric_text(false).contains("HUMAN"));

        // Player bomb hits reduce lives safely (3 -> 2, and double hit at 1 -> 0 never underflows)
        g.reset(8005);
        g.lives = 2;
        g.shots.push(Shot {
            x: g.player_x,
            y: PLAYER_Y,
            vy: 10.0,
            from_player: false,
        });
        g.resolve_shots();
        assert_eq!(g.lives, 1);
        assert_eq!(g.status, GameStatus::Playing);

        g.shots.push(Shot {
            x: g.player_x,
            y: PLAYER_Y,
            vy: 10.0,
            from_player: false,
        });
        g.shots.push(Shot {
            x: g.player_x,
            y: PLAYER_Y,
            vy: 10.0,
            from_player: false,
        });
        g.resolve_shots();
        assert_eq!(g.lives, 0);
        assert_eq!(g.status, GameStatus::GameOver);
        // After GameOver an extra step is a no-op
        let s = g.steps;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.steps, s);

        g.reset(8005);
        for a in &mut g.aliens {
            a.alive = false;
        }
        g.destroyed = WAVE_FORMATION;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.wave, 2);

        // Edge-clamped AI bomb dodge (with 2 bombs to test min_by) and empty-formation fallback
        g.player_x = ARENA_W - MARGIN - 15.0;
        g.shots.push(Shot {
            x: g.player_x - 2.0,
            y: PLAYER_Y - 40.0,
            vy: 50.0,
            from_player: false,
        });
        g.shots.push(Shot {
            x: g.player_x - 2.0,
            y: PLAYER_Y - 20.0,
            vy: 50.0,
            from_player: false,
        });
        assert_eq!(g.ai_controls().0, -1.0);
        g.shots.clear();
        g.player_x = MARGIN + 15.0;
        g.shots.push(Shot {
            x: g.player_x + 2.0,
            y: PLAYER_Y - 20.0,
            vy: 50.0,
            from_player: false,
        });
        assert_eq!(g.ai_controls().0, 1.0);
        g.shots.clear();
        g.aliens.clear();
        assert_eq!(g.ai_controls(), (0.0, false));
    }
}
