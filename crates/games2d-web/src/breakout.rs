//! Breakout (`game-breakout-v1`): bounded iterative swept-AABB with corner tie flip + brick conservation.

use crate::common::{
    fmt_fixed2, spawn_sparks, step_sparks, GameStatus, InputState, Key, Rng, Spark, Trail, ARENA_H,
    ARENA_W,
};

pub const BALL_R: f64 = 6.0;
pub const BALL_SPEED: f64 = 290.0;
pub const PAD_W: f64 = 84.0;
pub const PAD_H: f64 = 12.0;
pub const PAD_Y: f64 = 326.0;
pub const PAD_SPEED: f64 = 370.0;
pub const BRICK_COLS: usize = 10;
pub const BRICK_ROWS: usize = 5;
pub const BRICK_W: f64 = 54.0;
pub const BRICK_H: f64 = 16.0;
pub const BRICK_GAP: f64 = 4.0;
pub const ORIGIN_X: f64 = 32.0;
pub const ORIGIN_Y: f64 = 52.0;
pub const MAX_SUB_BOUNCES: usize = 4;
const CORNER_TIE_EPS: f64 = 1e-6;

#[derive(Clone, Copy, Debug)]
pub struct Brick {
    pub x: f64,
    pub y: f64,
    pub row: usize,
    pub alive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum AxisHit {
    X,
    Y,
    Corner,
}

#[derive(Clone, Debug)]
pub struct BreakoutGame {
    pub ball_x: f64,
    pub ball_y: f64,
    pub ball_vx: f64,
    pub ball_vy: f64,
    pub attached: bool,
    pub pad_x: f64,
    pub bricks: Vec<Brick>,
    pub bricks_cleared: usize,
    pub wave_bricks: usize,
    pub lives: u32,
    pub wave: u32,
    pub score: u32,
    pub high_score: u32,
    pub combo: u32,
    pub hit_flash: f64,
    pub sparks: Vec<Spark>,
    pub status: GameStatus,
    pub max_substep_travel: f64,
    pub steps: u64,
    pub trail: Trail<14>,
    attach_timer: f64,
    rng: Rng,
}

fn swept_aabb(
    (bx, by): (f64, f64),
    (dx, dy): (f64, f64),
    (min_x, max_x): (f64, f64),
    (min_y, max_y): (f64, f64),
) -> Option<(f64, AxisHit)> {
    let (tx_en, tx_ex) = if dx.abs() < 1e-12 {
        if bx > min_x && bx < max_x {
            (-f64::INFINITY, f64::INFINITY)
        } else {
            return None;
        }
    } else {
        let a = (min_x - bx) / dx;
        let b = (max_x - bx) / dx;
        (a.min(b), a.max(b))
    };

    let (ty_en, ty_ex) = if dy.abs() < 1e-12 {
        if by > min_y && by < max_y {
            (-f64::INFINITY, f64::INFINITY)
        } else {
            return None;
        }
    } else {
        let a = (min_y - by) / dy;
        let b = (max_y - by) / dy;
        (a.min(b), a.max(b))
    };

    let t_enter = tx_en.max(ty_en);
    let t_exit = tx_ex.min(ty_ex);
    if t_enter >= t_exit || !(0.0..=1.0).contains(&t_enter) || t_exit <= 0.0 {
        return None;
    }
    let axis = if (tx_en - ty_en).abs() < CORNER_TIE_EPS {
        AxisHit::Corner
    } else if tx_en > ty_en {
        AxisHit::X
    } else {
        AxisHit::Y
    };
    Some((t_enter, axis))
}

impl BreakoutGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            ball_x: ARENA_W * 0.5,
            ball_y: PAD_Y - BALL_R - 1.0,
            ball_vx: 0.0,
            ball_vy: 0.0,
            attached: true,
            pad_x: ARENA_W * 0.5,
            bricks: Vec::with_capacity(BRICK_COLS * BRICK_ROWS),
            bricks_cleared: 0,
            wave_bricks: BRICK_COLS * BRICK_ROWS,
            lives: 3,
            wave: 1,
            score: 0,
            high_score: 0,
            combo: 0,
            hit_flash: 0.0,
            sparks: Vec::new(),
            status: GameStatus::Playing,
            max_substep_travel: 0.0,
            steps: 0,
            trail: Trail::default(),
            attach_timer: 0.25,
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
        self.bricks.clear();
        self.bricks_cleared = 0;
        for row in 0..BRICK_ROWS {
            for col in 0..BRICK_COLS {
                self.bricks.push(Brick {
                    x: ORIGIN_X + (col as f64) * (BRICK_W + BRICK_GAP),
                    y: ORIGIN_Y + (row as f64) * (BRICK_H + BRICK_GAP),
                    row,
                    alive: true,
                });
            }
        }
        self.wave_bricks = self.bricks.len();
        self.attach_ball();
    }

    fn attach_ball(&mut self) {
        self.attached = true;
        self.attach_timer = 0.25;
        self.combo = 0;
        self.ball_x = self.pad_x;
        self.ball_y = PAD_Y - BALL_R - 1.0;
        self.ball_vx = 0.0;
        self.ball_vy = 0.0;
        self.trail.clear();
    }

    fn launch(&mut self) {
        self.attached = false;
        let ang = self.rng.next_range(-0.45, 0.45);
        self.ball_vx = BALL_SPEED * ang.sin();
        self.ball_vy = -BALL_SPEED * ang.cos();
    }

    pub fn bricks_left(&self) -> usize {
        self.bricks.iter().filter(|b| b.alive).count()
    }

    fn earliest_hit(&self, dx: f64, dy: f64) -> Option<(f64, AxisHit, Option<usize>, bool)> {
        let mut best: Option<(f64, AxisHit, Option<usize>, bool)> = None;
        let mut update = |toi: f64, axis: AxisHit, brick: Option<usize>, paddle: bool| {
            if best.as_ref().is_none_or(|(bt, ..)| toi < *bt) {
                best = Some((toi, axis, brick, paddle));
            }
        };

        // Walls (left, right, top)
        let tx_wall = if dx < 0.0 {
            Some((BALL_R - self.ball_x) / dx)
        } else if dx > 0.0 {
            Some((ARENA_W - BALL_R - self.ball_x) / dx)
        } else {
            None
        }
        .filter(|t| (0.0..=1.0).contains(t));
        let ty_wall = if dy < 0.0 {
            Some((BALL_R - self.ball_y) / dy)
        } else {
            None
        }
        .filter(|t| (0.0..=1.0).contains(t));

        match (tx_wall, ty_wall) {
            (Some(tx), Some(ty)) if (tx - ty).abs() < CORNER_TIE_EPS => {
                update(tx, AxisHit::Corner, None, false);
            }
            (Some(tx), Some(ty)) if tx < ty => update(tx, AxisHit::X, None, false),
            (_, Some(ty)) => update(ty, AxisHit::Y, None, false),
            (Some(tx), None) => update(tx, AxisHit::X, None, false),
            (None, None) => {}
        }

        // Paddle AABB
        if let Some((toi, axis)) = swept_aabb(
            (self.ball_x, self.ball_y),
            (dx, dy),
            (
                self.pad_x - PAD_W * 0.5 - BALL_R,
                self.pad_x + PAD_W * 0.5 + BALL_R,
            ),
            (PAD_Y - BALL_R, PAD_Y + PAD_H + BALL_R),
        ) {
            update(toi, axis, None, true);
        }

        // Brick AABBs
        for (idx, b) in self.bricks.iter().enumerate() {
            if !b.alive {
                continue;
            }
            if let Some((toi, axis)) = swept_aabb(
                (self.ball_x, self.ball_y),
                (dx, dy),
                (b.x - BALL_R, b.x + BRICK_W + BALL_R),
                (b.y - BALL_R, b.y + BRICK_H + BALL_R),
            ) {
                update(toi, axis, Some(idx), false);
            }
        }
        best
    }

    fn resolve_substep(&mut self, sub_dt: f64) {
        let mut rem = sub_dt;
        for _ in 0..MAX_SUB_BOUNCES {
            if rem <= 1e-9 {
                break;
            }
            let (dx, dy) = (self.ball_vx * rem, self.ball_vy * rem);
            let Some((toi, axis, brick_idx, hit_paddle)) = self.earliest_hit(dx, dy) else {
                self.ball_x += dx;
                self.ball_y += dy;
                break;
            };
            self.ball_x += dx * toi;
            self.ball_y += dy * toi;

            if hit_paddle {
                let rel = ((self.ball_x - self.pad_x) / (PAD_W * 0.5)).clamp(-1.0, 1.0);
                let ang = rel * 0.95;
                self.ball_vx = BALL_SPEED * ang.sin();
                self.ball_vy = -BALL_SPEED * ang.cos();
                self.ball_y = PAD_Y - BALL_R - 1e-3;
                self.combo = 0;
                self.hit_flash = 0.1;
            } else {
                match axis {
                    AxisHit::X => {
                        self.ball_vx = -self.ball_vx;
                        self.ball_x += self.ball_vx.signum() * 1e-3;
                    }
                    AxisHit::Y => {
                        self.ball_vy = -self.ball_vy;
                        self.ball_y += self.ball_vy.signum() * 1e-3;
                    }
                    AxisHit::Corner => {
                        self.ball_vx = -self.ball_vx;
                        self.ball_vy = -self.ball_vy;
                        self.ball_x += self.ball_vx.signum() * 1e-3;
                        self.ball_y += self.ball_vy.signum() * 1e-3;
                    }
                }
                if let Some(idx) = brick_idx {
                    self.bricks[idx].alive = false;
                    self.bricks_cleared += 1;
                    self.combo = self.combo.saturating_add(1);
                    let mult = self.combo.min(4);
                    let pts = (BRICK_ROWS - self.bricks[idx].row) as u32 * 10 * mult;
                    self.score += pts;
                    self.high_score = self.high_score.max(self.score);
                    self.hit_flash = 0.14;
                    let bx = self.bricks[idx].x + BRICK_W * 0.5;
                    let by = self.bricks[idx].y + BRICK_H * 0.5;
                    spawn_sparks(&mut self.sparks, bx, by, &mut self.rng, 6, 110.0);
                }
            }
            rem *= 1.0 - toi;
        }
        self.ball_x = self.ball_x.clamp(BALL_R, ARENA_W - BALL_R);
        self.ball_y = self.ball_y.max(BALL_R);
    }

    fn update_paddle(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        let dir = if ai_mode {
            let jitter = ((self.steps as f64) * 0.09).sin() * 14.0;
            let diff = self.ball_x + jitter - self.pad_x;
            if diff.abs() > 3.0 {
                diff.signum()
            } else {
                0.0
            }
        } else {
            f64::from(i8::from(input.is_held(Key::Right)) - i8::from(input.is_held(Key::Left)))
        };
        let min_px = PAD_W * 0.5 + 8.0;
        self.pad_x = (self.pad_x + dir * PAD_SPEED * dt).clamp(min_px, ARENA_W - min_px);
    }

    fn advance_substeps(&mut self, dt: f64) {
        let speed = self.ball_vx.hypot(self.ball_vy).max(1.0);
        let substeps = ((speed * dt) / (BRICK_H * 0.45)).ceil().max(1.0) as usize;
        let sub_dt = dt / (substeps as f64);
        self.max_substep_travel = self.max_substep_travel.max(speed * sub_dt);

        for _ in 0..substeps {
            self.resolve_substep(sub_dt);
            if self.bricks_left() == 0 {
                self.wave += 1;
                self.spawn_wave();
                return;
            }
            if self.ball_y > ARENA_H + BALL_R {
                self.lives -= 1;
                if self.lives == 0 {
                    self.status = GameStatus::GameOver;
                } else {
                    self.attach_ball();
                }
                return;
            }
        }
        self.trail.push(self.ball_x, self.ball_y);
    }

    fn step_attached(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        self.ball_x = self.pad_x;
        self.ball_y = PAD_Y - BALL_R - 1.0;
        self.attach_timer -= dt;
        if (ai_mode && self.attach_timer <= 0.0) || (!ai_mode && input.was_pressed(Key::Action)) {
            self.launch();
        }
    }

    fn bounce_paddle_if_hit(&mut self) {
        if (self.ball_x - self.pad_x).abs() <= PAD_W * 0.5 + BALL_R
            && self.ball_y >= PAD_Y - BALL_R
            && self.ball_y <= PAD_Y + PAD_H
            && self.ball_vy > 0.0
        {
            let rel = ((self.ball_x - self.pad_x) / (PAD_W * 0.5)).clamp(-1.0, 1.0);
            let ang = rel * 0.95;
            self.ball_vx = BALL_SPEED * ang.sin();
            self.ball_vy = -BALL_SPEED * ang.cos();
            self.ball_y = PAD_Y - BALL_R - 1e-3;
            self.combo = 0;
            self.hit_flash = 0.1;
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.hit_flash = (self.hit_flash - dt).max(0.0);
        step_sparks(&mut self.sparks, dt);
        self.update_paddle(dt, ai_mode, input);
        if self.attached {
            self.step_attached(dt, ai_mode, input);
            return;
        }
        self.bounce_paddle_if_hit();
        self.advance_substeps(dt);
    }

    pub fn invariant_ok(&self) -> bool {
        self.bricks_left() + self.bricks_cleared == self.wave_bricks
            && self.max_substep_travel < BRICK_H * 0.5
    }

    pub fn invariant_text(&self) -> String {
        let tag = if self.invariant_ok() { "OK" } else { "FAIL" };
        format!(
            "game-breakout-v1 {tag} | left+clr={}/{} | travel={}<8",
            self.bricks_left() + self.bricks_cleared,
            self.wave_bricks,
            fmt_fixed2(self.max_substep_travel)
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        let mult = self.combo.clamp(1, 4);
        format!(
            "SCORE {} | X{mult} | HIGH {} | LIVES {} | WAVE {} | {mode}",
            self.score, self.high_score, self.lives, self.wave
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_tie_flip_zero_tunneling_and_conservation() {
        let mut g = BreakoutGame::new(8002);
        // Isolate a single brick and fire ball straight at its bottom-left corner at 45 deg
        for b in &mut g.bricks {
            b.alive = false;
        }
        g.bricks[0].alive = true;
        g.wave_bricks = 1;
        g.bricks_cleared = 0;
        let b = g.bricks[0];
        let corner_x = b.x - BALL_R;
        let corner_y = b.y + BRICK_H + BALL_R;
        g.attached = false;
        g.ball_x = corner_x - 20.0;
        g.ball_y = corner_y + 20.0;
        g.ball_vx = 200.0;
        g.ball_vy = -200.0;

        g.resolve_substep(0.15);
        assert!(
            g.ball_vx < 0.0 && g.ball_vy > 0.0,
            "corner tie flips both axes"
        );
        assert!(!g.bricks[0].alive);
        assert_eq!(g.bricks_cleared, 1);
        assert!(g.invariant_ok());
    }

    #[test]
    fn breakout_substepping_and_life_wave_transitions() {
        let mut g = BreakoutGame::new(8002);
        for _ in 0..3500 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.invariant_text().contains("game-breakout-v1 OK"));
        assert!(g.metric_text(true).contains("AI"));

        // Human launch and miss bottom -> game over -> no-op step
        g.reset(8002);
        let mut inp = InputState::default();
        inp.set_key(Key::Left, true);
        inp.set_key(Key::Action, true);
        g.step(0.02, false, inp);
        assert!(!g.attached);
        assert!(g.metric_text(false).contains("HUMAN"));

        g.lives = 2;
        g.ball_x = 100.0;
        g.ball_y = ARENA_H + BALL_R + 5.0;
        g.ball_vx = 0.0;
        g.ball_vy = 50.0;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.lives, 1);
        assert!(g.attached);

        g.attached = false;
        g.ball_x = 100.0;
        g.ball_y = ARENA_H + BALL_R + 5.0;
        g.ball_vx = 0.0;
        g.ball_vy = 50.0;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);
        let s = g.steps;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.steps, s);

        // Corner wall hit, side-before-top wall hit (tx < ty), exact toi==1.0 break, & wave clear
        g.reset(8002);
        g.attached = false;
        g.ball_x = BALL_R + 5.0;
        g.ball_y = BALL_R + 5.0;
        g.ball_vx = -200.0;
        g.ball_vy = -200.0;
        g.resolve_substep(0.05);
        assert!(g.ball_vx > 0.0 && g.ball_vy > 0.0);

        g.ball_x = BALL_R + 2.0;
        g.ball_y = BALL_R + 12.0;
        g.ball_vx = -200.0;
        g.ball_vy = -200.0;
        g.resolve_substep(0.10);
        assert!(g.ball_vx > 0.0);

        g.ball_x = BALL_R + 4.0;
        g.ball_y = 200.0;
        g.ball_vx = -40.0;
        g.ball_vy = 0.0;
        g.resolve_substep(0.10);
        assert!(g.ball_vx > 0.0);

        for b in &mut g.bricks[1..] {
            b.alive = false;
        }
        g.bricks_cleared = g.wave_bricks - 1;
        let b0 = g.bricks[0];
        g.ball_x = b0.x - BALL_R - 4.0;
        g.ball_y = b0.y + BRICK_H * 0.5;
        g.ball_vx = 250.0;
        g.ball_vy = 0.0;
        g.step(0.05, false, InputState::default());
        assert_eq!(g.wave, 2);
        assert!(g.attached);

        // Lateral paddle sweep catches an overlapping low downward ball cleanly
        g.attached = false;
        g.ball_x = g.pad_x;
        g.ball_y = PAD_Y;
        g.ball_vx = 0.0;
        g.ball_vy = 200.0;
        g.step(0.01, false, InputState::default());
        assert!(g.ball_vy < 0.0);
    }
}
