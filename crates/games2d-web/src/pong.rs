//! Pong (`game-pong-v1`): constant speed, |vx| >= vx_min, continuous swept-AABB bounce, first to 7.

use crate::common::{
    fmt_fixed1, fmt_sci1, spawn_sparks, step_sparks, GameStatus, InputState, Key, Rng, Spark,
    Trail, ARENA_H, ARENA_W,
};

pub const BALL_R: f64 = 7.0;
pub const PAD_W: f64 = 10.0;
pub const PAD_H: f64 = 68.0;
pub const PAD_MARGIN: f64 = 26.0;
pub const PAD_SPEED: f64 = 300.0;
pub const BALL_SPEED: f64 = 320.0;
pub const VX_MIN: f64 = 180.0;
pub const WIN_SCORE: u32 = 7;
const MAX_SUB_BOUNCES: usize = 4;
const MAX_BOUNCE_RAD: f64 = 0.88;

#[derive(Clone, Debug)]
pub struct PongGame {
    pub ball_x: f64,
    pub ball_y: f64,
    pub ball_vx: f64,
    pub ball_vy: f64,
    pub pad_l_y: f64,
    pub pad_r_y: f64,
    pub score_l: u32,
    pub score_r: u32,
    pub rally: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub speed_err: f64,
    pub steps: u64,
    pub pad_l_flash: f64,
    pub pad_r_flash: f64,
    pub sparks: Vec<Spark>,
    pub trail: Trail<14>,
    rng: Rng,
}

enum PongHit {
    TopWall,
    BottomWall,
    LeftPaddle,
    RightPaddle,
}

impl PongGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            ball_x: ARENA_W * 0.5,
            ball_y: ARENA_H * 0.5,
            ball_vx: BALL_SPEED,
            ball_vy: 0.0,
            pad_l_y: ARENA_H * 0.5,
            pad_r_y: ARENA_H * 0.5,
            score_l: 0,
            score_r: 0,
            rally: 0,
            high_score: 0,
            status: GameStatus::Playing,
            speed_err: 0.0,
            steps: 0,
            pad_l_flash: 0.0,
            pad_r_flash: 0.0,
            sparks: Vec::new(),
            trail: Trail::default(),
            rng: Rng::new(seed),
        };
        g.serve(1.0);
        g
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::new(seed);
        self.high_score = hi;
    }

    fn serve(&mut self, dir_x: f64) {
        self.ball_x = ARENA_W * 0.5;
        self.ball_y = ARENA_H * 0.5;
        let angle = self.rng.next_range(-0.55, 0.55);
        self.ball_vx = dir_x.signum() * BALL_SPEED * angle.cos();
        self.ball_vy = BALL_SPEED * angle.sin();
        self.renormalize_velocity();
        self.rally = 0;
        self.trail.clear();
    }

    fn renormalize_velocity(&mut self) {
        if self.ball_vx.abs() < VX_MIN {
            let sx = if self.ball_vx >= 0.0 { 1.0 } else { -1.0 };
            let sy = if self.ball_vy >= 0.0 { 1.0 } else { -1.0 };
            self.ball_vx = sx * VX_MIN;
            self.ball_vy = sy * (BALL_SPEED * BALL_SPEED - VX_MIN * VX_MIN).sqrt();
        }
        let mag = self.ball_vx.hypot(self.ball_vy).max(1e-9);
        let scale = BALL_SPEED / mag;
        self.ball_vx *= scale;
        self.ball_vy *= scale;
        self.speed_err = (self.ball_vx.hypot(self.ball_vy) - BALL_SPEED).abs();
    }

    fn move_paddles(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        let mut dl = 0.0;
        if ai_mode {
            let jitter = ((self.steps as f64) * 0.061).sin() * 34.0;
            let target = if self.ball_vx < 0.0 {
                self.ball_y + jitter
            } else {
                ARENA_H * 0.5
            };
            let diff = target - self.pad_l_y;
            if diff.abs() > 5.0 {
                dl = diff.signum() * 0.78;
            }
        } else {
            if input.is_held(Key::Up) {
                dl -= 1.0;
            }
            if input.is_held(Key::Down) {
                dl += 1.0;
            }
        }
        let r_bias = ((self.steps as f64) * 0.053).cos() * 44.0;
        let r_target = if self.ball_vx > 0.0 {
            self.ball_y + r_bias
        } else {
            ARENA_H * 0.5
        };
        let dr = if (r_target - self.pad_r_y).abs() > 6.0 {
            (r_target - self.pad_r_y).signum() * 0.68
        } else {
            0.0
        };
        let min_y = PAD_H * 0.5 + 8.0;
        let max_y = ARENA_H - PAD_H * 0.5 - 8.0;
        self.pad_l_y = (self.pad_l_y + dl * PAD_SPEED * dt).clamp(min_y, max_y);
        self.pad_r_y = (self.pad_r_y + dr * PAD_SPEED * dt).clamp(min_y, max_y);
    }

    fn paddle_hit_time(&self, rem_dt: f64, face_x: f64, pad_y: f64, left: bool) -> Option<f64> {
        let vx = self.ball_vx;
        let moving_toward = if left {
            vx < 0.0 && self.ball_x >= face_x - 1e-4
        } else {
            vx > 0.0 && self.ball_x <= face_x + 1e-4
        };
        if !moving_toward {
            return None;
        }
        let t = (face_x - self.ball_x) / (vx * rem_dt);
        if !(0.0..=1.0).contains(&t) {
            return None;
        }
        let hit_y = self.ball_y + self.ball_vy * rem_dt * t;
        let half = PAD_H * 0.5 + BALL_R;
        (hit_y >= pad_y - half && hit_y <= pad_y + half).then_some(t)
    }

    fn earliest_hit(&self, rem_dt: f64) -> Option<(f64, PongHit)> {
        let mut best: Option<(f64, PongHit)> = None;
        let mut consider = |cand: Option<(f64, PongHit)>| {
            if let Some((t, kind)) = cand {
                if best.as_ref().is_none_or(|(bt, _)| t < *bt) {
                    best = Some((t, kind));
                }
            }
        };
        if self.ball_vy < 0.0 {
            let t = (BALL_R - self.ball_y) / (self.ball_vy * rem_dt);
            if (0.0..=1.0).contains(&t) {
                consider(Some((t, PongHit::TopWall)));
            }
        } else if self.ball_vy > 0.0 {
            let t = (ARENA_H - BALL_R - self.ball_y) / (self.ball_vy * rem_dt);
            if (0.0..=1.0).contains(&t) {
                consider(Some((t, PongHit::BottomWall)));
            }
        }
        let l_face = PAD_MARGIN + PAD_W + BALL_R;
        consider(
            self.paddle_hit_time(rem_dt, l_face, self.pad_l_y, true)
                .map(|t| (t, PongHit::LeftPaddle)),
        );
        let r_face = ARENA_W - PAD_MARGIN - PAD_W - BALL_R;
        consider(
            self.paddle_hit_time(rem_dt, r_face, self.pad_r_y, false)
                .map(|t| (t, PongHit::RightPaddle)),
        );
        best
    }

    fn apply_hit(&mut self, kind: PongHit) {
        match kind {
            PongHit::TopWall => {
                self.ball_y = BALL_R;
                self.ball_vy = self.ball_vy.abs();
                spawn_sparks(
                    &mut self.sparks,
                    self.ball_x,
                    BALL_R,
                    &mut self.rng,
                    4,
                    80.0,
                );
            }
            PongHit::BottomWall => {
                self.ball_y = ARENA_H - BALL_R;
                self.ball_vy = -self.ball_vy.abs();
                spawn_sparks(
                    &mut self.sparks,
                    self.ball_x,
                    ARENA_H - BALL_R,
                    &mut self.rng,
                    4,
                    80.0,
                );
            }
            PongHit::LeftPaddle => {
                let rel = ((self.ball_y - self.pad_l_y) / (PAD_H * 0.5)).clamp(-1.0, 1.0);
                let ang = rel * MAX_BOUNCE_RAD;
                self.ball_vx = BALL_SPEED * ang.cos();
                self.ball_vy = BALL_SPEED * ang.sin();
                self.ball_x = PAD_MARGIN + PAD_W + BALL_R + 1e-3;
                self.pad_l_flash = 0.14;
                spawn_sparks(
                    &mut self.sparks,
                    self.ball_x,
                    self.ball_y,
                    &mut self.rng,
                    6,
                    110.0,
                );
                self.rally += 1;
            }
            PongHit::RightPaddle => {
                let rel = ((self.ball_y - self.pad_r_y) / (PAD_H * 0.5)).clamp(-1.0, 1.0);
                let ang = rel * MAX_BOUNCE_RAD;
                self.ball_vx = -BALL_SPEED * ang.cos();
                self.ball_vy = BALL_SPEED * ang.sin();
                self.ball_x = ARENA_W - PAD_MARGIN - PAD_W - BALL_R - 1e-3;
                self.pad_r_flash = 0.14;
                spawn_sparks(
                    &mut self.sparks,
                    self.ball_x,
                    self.ball_y,
                    &mut self.rng,
                    6,
                    110.0,
                );
                self.rally += 1;
            }
        }
        self.renormalize_velocity();
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.pad_l_flash = (self.pad_l_flash - dt).max(0.0);
        self.pad_r_flash = (self.pad_r_flash - dt).max(0.0);
        step_sparks(&mut self.sparks, dt);
        self.move_paddles(dt, ai_mode, input);

        let mut rem = dt;
        for _ in 0..MAX_SUB_BOUNCES {
            if rem <= 1e-9 {
                break;
            }
            let Some((toi, kind)) = self.earliest_hit(rem) else {
                self.ball_x += self.ball_vx * rem;
                self.ball_y += self.ball_vy * rem;
                break;
            };
            self.ball_x += self.ball_vx * rem * toi;
            self.ball_y += self.ball_vy * rem * toi;
            self.apply_hit(kind);
            rem *= 1.0 - toi;
        }
        self.ball_y = self.ball_y.clamp(BALL_R, ARENA_H - BALL_R);
        self.trail.push(self.ball_x, self.ball_y);

        if self.ball_x < 0.0 {
            self.score_r += 1;
            if self.score_r >= WIN_SCORE {
                self.status = GameStatus::GameOver;
            } else {
                self.serve(1.0);
            }
        } else if self.ball_x > ARENA_W {
            self.score_l += 1;
            self.high_score = self.high_score.max(self.score_l);
            if self.score_l >= WIN_SCORE {
                self.status = GameStatus::Victory;
            } else {
                self.serve(-1.0);
            }
        }
    }

    pub fn invariant_ok(&self) -> bool {
        self.speed_err < 1e-6
            && self.ball_vx.abs() >= VX_MIN - 1e-6
            && self.ball_y >= BALL_R - 1e-6
            && self.ball_y <= ARENA_H - BALL_R + 1e-6
    }

    pub fn invariant_text(&self) -> String {
        let tag = if self.invariant_ok() { "OK" } else { "FAIL" };
        format!(
            "game-pong-v1 {tag} | abs(||v||-v0)={} | |vx|={}",
            fmt_sci1(self.speed_err),
            fmt_fixed1(self.ball_vx.abs())
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {}-{} | HIGH {} | RALLY {} | {mode}",
            self.score_l, self.score_r, self.high_score, self.rally
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pong_preserves_speed_vx_min_and_reaches_match_end() {
        let mut g = PongGame::new(8001);
        assert!(g.invariant_ok());
        // Force steep angle to test VX_MIN renormalization clamp
        g.ball_vx = 10.0;
        g.ball_vy = 320.0;
        g.renormalize_velocity();
        assert!(g.ball_vx.abs() >= VX_MIN - 1e-6);
        assert!(g.speed_err < 1e-6);

        let mut saw_end = false;
        for _ in 0..8000 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "invariant failed: {}", g.invariant_text());
            if g.status != GameStatus::Playing {
                saw_end = true;
                break;
            }
        }
        assert!(saw_end, "AI attract match should reach 7 points");
        assert!(g.invariant_text().contains("game-pong-v1 OK"));
        assert!(g.metric_text(true).contains("AI"));
        // Step when already over is no-op
        let s_before = g.steps;
        g.step(1.0 / 60.0, true, InputState::default());
        assert_eq!(g.steps, s_before);

        g.reset(8001);
        assert_eq!(g.score_l, 0);
        assert_eq!(g.score_r, 0);

        // Exercise human controls & direct right-side/left-side score paths
        let mut inp = InputState::default();
        inp.set_key(Key::Up, true);
        g.step(0.02, false, inp);
        inp.set_key(Key::Up, false);
        inp.set_key(Key::Down, true);
        g.step(0.02, false, inp);

        g.ball_x = ARENA_W - 1.0;
        g.ball_vx = BALL_SPEED;
        g.ball_vy = 0.0;
        g.pad_r_y = 20.0;
        g.score_l = WIN_SCORE - 1;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.status, GameStatus::Victory);

        g.reset(8001);
        g.ball_x = 1.0;
        g.ball_vx = -BALL_SPEED;
        g.ball_vy = 0.0;
        g.pad_l_y = 20.0;
        g.score_r = WIN_SCORE - 1;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);
        assert!(g.metric_text(false).contains("HUMAN"));
    }

    #[test]
    fn pong_swept_wall_and_paddle_branches() {
        let mut g = PongGame::new(42);
        g.ball_x = 100.0;
        g.ball_y = BALL_R + 0.5;
        g.ball_vx = 250.0;
        g.ball_vy = -200.0;
        g.renormalize_velocity();
        g.step(0.02, false, InputState::default());
        assert!(g.ball_vy > 0.0);

        g.ball_y = ARENA_H - BALL_R - 0.5;
        g.ball_vy = 200.0;
        g.renormalize_velocity();
        g.step(0.02, false, InputState::default());
        assert!(g.ball_vy < 0.0);

        // Left paddle hit
        let l_face = PAD_MARGIN + PAD_W + BALL_R;
        g.ball_x = l_face + 2.0;
        g.ball_y = g.pad_l_y;
        g.ball_vx = -BALL_SPEED;
        g.ball_vy = 0.0;
        g.step(0.02, false, InputState::default());
        assert!(g.ball_vx > 0.0);

        // Right paddle hit
        let r_face = ARENA_W - PAD_MARGIN - PAD_W - BALL_R;
        g.ball_x = r_face - 2.0;
        g.ball_y = g.pad_r_y;
        g.ball_vx = BALL_SPEED;
        g.ball_vy = 0.0;
        g.step(0.02, false, InputState::default());
        assert!(g.ball_vx < 0.0);

        // Exact boundary toi == 1.0 hits rem <= 1e-9 early break
        g.ball_x = 300.0;
        g.ball_y = BALL_R + 2.0;
        g.ball_vx = VX_MIN;
        g.ball_vy = -100.0;
        g.step(0.02, false, InputState::default());
        assert!(g.ball_vy > 0.0);

        // Simultaneous wall + paddle hit in one frame covers best.is_none_or comparator
        g.ball_x = l_face + 4.0;
        g.ball_y = BALL_R + 1.5;
        g.pad_l_y = BALL_R + 20.0;
        g.ball_vx = -250.0;
        g.ball_vy = -180.0;
        g.renormalize_velocity();
        g.step(0.03, false, InputState::default());
        assert!(g.invariant_ok());
    }
}
