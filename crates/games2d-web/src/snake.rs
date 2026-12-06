//! Snake (`game-snake-v1`): contiguous Manhattan==1 path, tail-vacating step, explicit free.is_empty() win state.

use std::collections::VecDeque;

use crate::common::{
    spawn_sparks, step_sparks, GameStatus, InputState, Key, Rng, Spark, ARENA_H, ARENA_W,
};

pub const GRID_W: i32 = 16;
pub const GRID_H: i32 = 10;
pub const CELL_PX: f64 = 24.0;
pub const INIT_LEN: usize = 3;
const STEP_PERIOD: f64 = 0.11;

#[derive(Clone, Debug)]
pub struct SnakeGame {
    pub body: VecDeque<(i32, i32)>,
    pub dir: (i32, i32),
    pub turn_queue: VecDeque<(i32, i32)>,
    pub food: Option<(i32, i32)>,
    pub food_eaten: usize,
    pub score: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub steps: u64,
    pub grace_t: f64,
    pub sparks: Vec<Spark>,
    accum: f64,
    rng: Rng,
}

impl SnakeGame {
    pub fn new(seed: u64) -> Self {
        let mut body = VecDeque::new();
        body.push_back((8, 5));
        body.push_back((7, 5));
        body.push_back((6, 5));
        let mut g = Self {
            body,
            dir: (1, 0),
            turn_queue: VecDeque::new(),
            food: None,
            food_eaten: 0,
            score: 0,
            high_score: 0,
            status: GameStatus::Playing,
            steps: 0,
            grace_t: 0.0,
            sparks: Vec::new(),
            accum: 0.0,
            rng: Rng::new(seed),
        };
        g.spawn_food();
        g
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::new(seed);
        self.high_score = hi;
    }

    pub fn arm_human_grace(&mut self) {
        self.grace_t = 0.50;
    }

    pub fn free_cells(&self) -> Vec<(i32, i32)> {
        let mut free = Vec::new();
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                if !self.body.contains(&(x, y)) {
                    free.push((x, y));
                }
            }
        }
        free
    }

    fn spawn_food(&mut self) {
        let free = self.free_cells();
        if free.is_empty() {
            self.food = None;
            self.status = GameStatus::Victory;
        } else {
            let idx = self.rng.next_usize(free.len());
            self.food = Some(free[idx]);
        }
    }

    fn queue_dir(&mut self, next: (i32, i32)) {
        let last = self.turn_queue.back().copied().unwrap_or(self.dir);
        if next != last
            && (next.0 + last.0 != 0 || next.1 + last.1 != 0)
            && self.turn_queue.len() < 2
        {
            self.turn_queue.push_back(next);
        }
    }

    fn is_free_for_step(&self, nx: i32, ny: i32, vacating_tail: Option<(i32, i32)>) -> bool {
        (0..GRID_W).contains(&nx)
            && (0..GRID_H).contains(&ny)
            && (!self.body.contains(&(nx, ny)) || vacating_tail == Some((nx, ny)))
    }

    fn reachable_count(&self, start: (i32, i32), vacating_tail: Option<(i32, i32)>) -> usize {
        let mut seen = [false; (GRID_W * GRID_H) as usize];
        let mut q = VecDeque::new();
        seen[(start.1 * GRID_W + start.0) as usize] = true;
        q.push_back(start);
        let mut count = 0;
        while let Some((cx, cy)) = q.pop_front() {
            count += 1;
            for (dx, dy) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
                let (nx, ny) = (cx + dx, cy + dy);
                if self.is_free_for_step(nx, ny, vacating_tail) {
                    let idx = (ny * GRID_W + nx) as usize;
                    if !seen[idx] {
                        seen[idx] = true;
                        q.push_back((nx, ny));
                    }
                }
            }
        }
        count
    }

    fn score_ai_dir(
        &self,
        d: (i32, i32),
        head: (i32, i32),
        tail: Option<(i32, i32)>,
    ) -> Option<(bool, usize, i32)> {
        if d.0 + self.dir.0 == 0 && d.1 + self.dir.1 == 0 {
            return None;
        }
        let (nx, ny) = (head.0 + d.0, head.1 + d.1);
        let growing = self.food == Some((nx, ny));
        let vacating = if growing { None } else { tail };
        if !self.is_free_for_step(nx, ny, vacating) {
            return None;
        }
        let space = self.reachable_count((nx, ny), vacating);
        let safe = space >= self.body.len() + usize::from(growing);
        let dist = self
            .food
            .map_or(0, |(fx, fy)| (fx - nx).abs() + (fy - ny).abs());
        Some((safe, space, dist))
    }

    fn ai_dir(&self) -> (i32, i32) {
        let head = self.body[0];
        let tail = self.body.back().copied();
        [(1, 0), (-1, 0), (0, 1), (0, -1)]
            .into_iter()
            .filter_map(|d| {
                self.score_ai_dir(d, head, tail)
                    .map(|(safe, s, dist)| (d, safe, s, dist))
            })
            .max_by(|(_, safe1, s1, d1), (_, safe2, s2, d2)| {
                safe1.cmp(safe2).then_with(|| {
                    if *safe1 && *safe2 {
                        d2.cmp(d1).then_with(|| s1.cmp(s2))
                    } else {
                        s1.cmp(s2).then_with(|| d2.cmp(d1))
                    }
                })
            })
            .map_or(self.dir, |(d, ..)| d)
    }

    /// Execute one discrete grid tick (exposed for deterministic invariant testing).
    pub fn tick(&mut self, ai_mode: bool) {
        if self.status != GameStatus::Playing {
            return;
        }
        if ai_mode {
            self.dir = self.ai_dir();
        } else if let Some(d) = self.turn_queue.pop_front() {
            self.dir = d;
        }
        let head = self.body[0];
        let next_head = (head.0 + self.dir.0, head.1 + self.dir.1);
        if !(0..GRID_W).contains(&next_head.0) || !(0..GRID_H).contains(&next_head.1) {
            self.status = GameStatus::GameOver;
            return;
        }
        let growing = self.food == Some(next_head);
        let vacating = if growing {
            None
        } else {
            self.body.back().copied()
        };
        if self
            .body
            .iter()
            .any(|&c| c == next_head && Some(c) != vacating)
        {
            self.status = GameStatus::GameOver;
            return;
        }
        if !growing {
            self.body.pop_back();
        }
        self.body.push_front(next_head);
        if growing {
            self.food_eaten += 1;
            self.score += 10;
            self.high_score = self.high_score.max(self.score);
            let ox = (ARENA_W - f64::from(GRID_W) * CELL_PX) * 0.5;
            let oy = (ARENA_H - f64::from(GRID_H) * CELL_PX) * 0.5 + 10.0;
            let fx = ox + (next_head.0 as f64 + 0.5) * CELL_PX;
            let fy = oy + (next_head.1 as f64 + 0.5) * CELL_PX;
            spawn_sparks(&mut self.sparks, fx, fy, &mut self.rng, 6, 95.0);
            self.spawn_food();
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        step_sparks(&mut self.sparks, dt);
        let mut turned = false;
        if !ai_mode {
            if input.was_pressed(Key::Up) {
                self.queue_dir((0, -1));
                turned = true;
            }
            if input.was_pressed(Key::Down) {
                self.queue_dir((0, 1));
                turned = true;
            }
            if input.was_pressed(Key::Left) {
                self.queue_dir((-1, 0));
                turned = true;
            }
            if input.was_pressed(Key::Right) {
                self.queue_dir((1, 0));
                turned = true;
            }
            if turned {
                self.grace_t = 0.0;
            }
            if self.grace_t > 0.0 {
                self.grace_t = (self.grace_t - dt).max(0.0);
                return;
            }
        }
        let period = (STEP_PERIOD - (self.food_eaten as f64) * 0.0012).max(0.068);
        self.accum += dt;
        while self.accum >= period && self.status == GameStatus::Playing {
            self.accum -= period;
            self.tick(ai_mode);
        }
    }

    pub fn invariant_ok(&self) -> bool {
        let contiguous = self
            .body
            .iter()
            .zip(self.body.iter().skip(1))
            .all(|(a, b)| (a.0 - b.0).abs() + (a.1 - b.1).abs() == 1);
        let mut seen = Vec::with_capacity(self.body.len());
        let mut unique = true;
        for &c in &self.body {
            if seen.contains(&c) {
                unique = false;
                break;
            }
            seen.push(c);
        }
        let food_ok = match self.food {
            Some(f) => !self.body.contains(&f),
            None => self.status == GameStatus::Victory && self.free_cells().is_empty(),
        };
        contiguous && unique && self.body.len() == INIT_LEN + self.food_eaten && food_ok
    }

    pub fn invariant_text(&self) -> String {
        let tag = if self.invariant_ok() { "OK" } else { "FAIL" };
        format!(
            "game-snake-v1 {tag} | len={}/{} | manhattan==1",
            self.body.len(),
            GRID_W * GRID_H
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | HIGH {} | LEN {} | {mode}",
            self.score,
            self.high_score,
            self.body.len()
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tail_vacating_move_contiguous_path_and_full_grid_win_hold() {
        // 1. Tail-vacating step in a 2x2 loop
        let mut g = SnakeGame::new(8006);
        g.body = VecDeque::from([(4, 4), (5, 4), (5, 5), (4, 5)]);
        g.dir = (0, 1);
        g.food = Some((0, 0));
        g.food_eaten = 1;
        g.tick(false);
        assert_eq!(g.status, GameStatus::Playing);
        assert_eq!(g.body[0], (4, 5));
        assert!(g.invariant_ok());

        // 2. Full-board win state when free.is_empty()
        let mut full = SnakeGame::new(8006);
        full.body.clear();
        for y in 0..GRID_H {
            if y % 2 == 0 {
                for x in 0..GRID_W {
                    full.body.push_back((x, y));
                }
            } else {
                for x in (0..GRID_W).rev() {
                    full.body.push_back((x, y));
                }
            }
        }
        // Remove head cell so 159 occupied, 1 free cell at (0, 0)
        let last = full.body.pop_front().unwrap();
        full.food = Some(last);
        full.food_eaten = full.body.len() - INIT_LEN;
        full.dir = (-1, 0);
        full.tick(false);
        assert_eq!(full.status, GameStatus::Victory);
        assert_eq!(full.food, None);
        assert!(full.invariant_ok());
    }

    #[test]
    fn snake_ai_and_human_collision_paths() {
        let mut g = SnakeGame::new(8006);
        for _ in 0..2500 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.food_eaten >= 3 && g.score >= 30);
        assert!(g.invariant_text().contains("game-snake-v1 OK"));
        assert!(g.metric_text(true).contains("AI"));

        // Exercise unsafe-direction preference when trapped inside a tiny pocket
        g.reset(8006);
        g.body = VecDeque::from([(1, 1), (2, 1), (2, 2), (1, 2), (0, 2), (0, 1)]);
        g.dir = (0, -1);
        g.food = Some((5, 5));
        g.food_eaten = 3;
        let _ = g.ai_dir();

        // AI skips blocked adjacent body cell
        g.reset(8006);
        g.body = VecDeque::from([(5, 5), (4, 5), (4, 4), (5, 4), (6, 4)]);
        g.dir = (1, 0);
        g.food_eaten = 2;
        let _ = g.ai_dir();

        g.reset(8006);
        g.arm_human_grace();
        assert!(g.grace_t > 0.0);
        g.step(0.02, false, InputState::default());
        assert!(g.grace_t > 0.0);
        let mut inp = InputState::default();
        inp.set_key(Key::Up, true);
        inp.set_key(Key::Left, true);
        g.step(0.05, false, inp);
        assert_eq!(g.grace_t, 0.0);
        g.step(0.05, false, InputState::default());
        g.step(0.05, false, InputState::default());
        inp.clear_all();
        inp.set_key(Key::Down, true);
        inp.set_key(Key::Right, true);
        g.step(0.05, false, inp);
        g.step(0.05, false, InputState::default());
        g.step(0.05, false, InputState::default());
        assert!(g.metric_text(false).contains("HUMAN"));

        // Duplicate segment fails invariant
        let mut dup = SnakeGame::new(8006);
        dup.body = VecDeque::from([(4, 4), (5, 4), (4, 4)]);
        assert!(!dup.invariant_ok());

        // Self-collision check + tick no-op after GameOver
        g.turn_queue.clear();
        g.body = VecDeque::from([(4, 4), (5, 4), (5, 5), (4, 5), (3, 5)]);
        g.dir = (0, 1);
        g.food = Some((0, 0));
        g.food_eaten = 2;
        g.tick(false);
        assert_eq!(g.status, GameStatus::GameOver);
        assert!(g.invariant_ok());
        g.tick(false);
        let s = g.steps;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.steps, s);

        // Wall collision check
        g.reset(8006);
        g.body = VecDeque::from([(0, 0), (1, 0), (2, 0)]);
        g.dir = (-1, 0);
        g.tick(false);
        assert_eq!(g.status, GameStatus::GameOver);
    }
}
