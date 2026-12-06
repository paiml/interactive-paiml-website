//! Tetris (`game-tetris-v1`): D4 dihedral rotation R^4 == I + W=10 locked-cell conservation.

use crate::common::{GameStatus, InputState, Key, Rng};

pub const WELL_W: usize = 10;
pub const WELL_H: usize = 20;
const FALL_BASE: f64 = 0.55;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PieceKind {
    I,
    O,
    T,
    S,
    Z,
    J,
    L,
}

impl PieceKind {
    pub const ALL: [Self; 7] = [
        Self::I,
        Self::O,
        Self::T,
        Self::S,
        Self::Z,
        Self::J,
        Self::L,
    ];

    pub fn color_idx(self) -> u8 {
        match self {
            Self::I => 0,
            Self::O => 1,
            Self::T => 2,
            Self::S => 3,
            Self::Z => 4,
            Self::J => 5,
            Self::L => 6,
        }
    }

    fn box_dim(self) -> i32 {
        match self {
            Self::I => 4,
            Self::O => 2,
            _ => 3,
        }
    }

    fn base_cells(self) -> [(i32, i32); 4] {
        match self {
            Self::I => [(0, 1), (1, 1), (2, 1), (3, 1)],
            Self::O => [(0, 0), (1, 0), (0, 1), (1, 1)],
            Self::T => [(1, 0), (0, 1), (1, 1), (2, 1)],
            Self::S => [(1, 0), (2, 0), (0, 1), (1, 1)],
            Self::Z => [(0, 0), (1, 0), (1, 1), (2, 1)],
            Self::J => [(0, 0), (0, 1), (1, 1), (2, 1)],
            Self::L => [(2, 0), (0, 1), (1, 1), (2, 1)],
        }
    }

    /// Exact D4 dihedral rotation `R^4 == I` inside the piece bounding square.
    pub fn cells(self, rot: u8) -> [(i32, i32); 4] {
        let dim = self.box_dim();
        let r = rot & 3;
        self.base_cells().map(|(mut x, mut y)| {
            for _ in 0..r {
                (x, y) = (dim - 1 - y, x);
            }
            (x, y)
        })
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ActivePiece {
    pub kind: PieceKind,
    pub x: i32,
    pub y: i32,
    pub rot: u8,
}

impl ActivePiece {
    pub fn world_cells(self) -> [(i32, i32); 4] {
        self.kind
            .cells(self.rot)
            .map(|(dx, dy)| (self.x + dx, self.y + dy))
    }
}

#[derive(Clone, Debug)]
pub struct TetrisGame {
    pub board: [[Option<u8>; WELL_W]; WELL_H],
    pub active: Option<ActivePiece>,
    pub next_kind: PieceKind,
    pub pieces_locked: usize,
    pub lines_cleared: usize,
    pub score: u32,
    pub high_score: u32,
    pub level: u32,
    pub combo: u32,
    pub clear_flash: f64,
    pub status: GameStatus,
    pub steps: u64,
    bag: Vec<PieceKind>,
    fall_accum: f64,
    ai_cd: f64,
    rng: Rng,
}

impl TetrisGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            board: [[None; WELL_W]; WELL_H],
            active: None,
            next_kind: PieceKind::T,
            pieces_locked: 0,
            lines_cleared: 0,
            score: 0,
            high_score: 0,
            level: 1,
            combo: 0,
            clear_flash: 0.0,
            status: GameStatus::Playing,
            steps: 0,
            bag: Vec::new(),
            fall_accum: 0.0,
            ai_cd: 0.0,
            rng: Rng::new(seed),
        };
        g.next_kind = g.draw_piece();
        g.spawn_piece();
        g
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::new(seed);
        self.high_score = hi;
    }

    fn draw_piece(&mut self) -> PieceKind {
        if self.bag.is_empty() {
            let mut items = PieceKind::ALL.to_vec();
            for i in (1..items.len()).rev() {
                let j = self.rng.next_usize(i + 1);
                items.swap(i, j);
            }
            self.bag = items;
        }
        self.bag.pop().unwrap_or(PieceKind::T)
    }

    fn fits(&self, piece: ActivePiece) -> bool {
        piece.world_cells().into_iter().all(|(cx, cy)| {
            cx >= 0
                && cx < WELL_W as i32
                && cy >= 0
                && cy < WELL_H as i32
                && self.board[cy as usize][cx as usize].is_none()
        })
    }

    fn spawn_piece(&mut self) {
        let kind = self.next_kind;
        self.next_kind = self.draw_piece();
        let candidate = ActivePiece {
            kind,
            x: 3,
            y: 0,
            rot: 0,
        };
        if self.fits(candidate) {
            self.active = Some(candidate);
        } else {
            self.active = None;
            self.status = GameStatus::GameOver;
        }
    }

    pub fn try_move(&mut self, dx: i32, dy: i32) -> bool {
        let Some(mut p) = self.active else {
            return false;
        };
        p.x += dx;
        p.y += dy;
        if self.fits(p) {
            self.active = Some(p);
            true
        } else {
            false
        }
    }

    pub fn try_rotate(&mut self, cw: bool) -> bool {
        let Some(p) = self.active else {
            return false;
        };
        let nrot = if cw { (p.rot + 1) & 3 } else { (p.rot + 3) & 3 };
        for kick in [0, -1, 1, -2, 2] {
            let cand = ActivePiece {
                kind: p.kind,
                x: p.x + kick,
                y: p.y,
                rot: nrot,
            };
            if self.fits(cand) {
                self.active = Some(cand);
                return true;
            }
        }
        false
    }

    pub fn ghost_y(&self) -> Option<i32> {
        let mut p = self.active?;
        while self.fits(ActivePiece { y: p.y + 1, ..p }) {
            p.y += 1;
        }
        Some(p.y)
    }

    pub fn lock_active(&mut self) {
        let Some(p) = self.active.take() else {
            return;
        };
        let col = p.kind.color_idx();
        for (cx, cy) in p.world_cells() {
            self.board[cy as usize][cx as usize] = Some(col);
        }
        self.pieces_locked += 1;

        let mut cleared = 0usize;
        let mut write_y = WELL_H;
        for read_y in (0..WELL_H).rev() {
            if self.board[read_y].iter().all(Option::is_some) {
                cleared += 1;
            } else {
                write_y -= 1;
                self.board[write_y] = self.board[read_y];
            }
        }
        self.board[..write_y].fill([None; WELL_W]);
        if cleared > 0 {
            self.lines_cleared += cleared;
            self.combo += 1;
            self.clear_flash = 0.24;
            let base_pts = [0, 100, 300, 500, 800][cleared.min(4)] * self.level;
            let combo_bonus = self.combo.saturating_sub(1) * 50 * self.level;
            self.score += base_pts + combo_bonus;
            self.high_score = self.high_score.max(self.score);
            self.level = 1 + (self.lines_cleared as u32 / 10);
        } else {
            self.combo = 0;
        }
        self.spawn_piece();
    }

    pub fn hard_drop(&mut self) {
        let mut dropped = 0u32;
        while self.try_move(0, 1) {
            dropped += 1;
        }
        if dropped > 0 {
            self.score += dropped * 2;
            self.high_score = self.high_score.max(self.score);
        }
        self.lock_active();
        self.fall_accum = 0.0;
    }

    fn eval_board(board: &[[Option<u8>; WELL_W]; WELL_H]) -> i32 {
        let mut complete = 0i32;
        for row in board {
            if row.iter().all(Option::is_some) {
                complete += 1;
            }
        }
        let mut heights = [0i32; WELL_W];
        let mut holes = 0i32;
        for (x, h) in heights.iter_mut().enumerate() {
            let mut seen_block = false;
            for (y, row) in board.iter().enumerate() {
                if row[x].is_some() {
                    if !seen_block {
                        *h = (WELL_H - y) as i32;
                        seen_block = true;
                    }
                } else if seen_block {
                    holes += 1;
                }
            }
        }
        let agg_h: i32 = heights.iter().sum();
        let bump: i32 = heights.windows(2).map(|w| (w[0] - w[1]).abs()).sum();
        complete * 90 - agg_h * 4 - holes * 36 - bump * 3
    }

    fn ai_best_placement(&self, kind: PieceKind) -> (u8, i32) {
        let mut best = (0u8, 3i32, i32::MIN);
        for rot in 0..4u8 {
            for x in -2..=(WELL_W as i32) {
                let mut cand = ActivePiece { kind, x, y: 0, rot };
                if !self.fits(cand) {
                    continue;
                }
                while self.fits(ActivePiece {
                    y: cand.y + 1,
                    ..cand
                }) {
                    cand.y += 1;
                }
                let mut sim_b = self.board;
                for (cx, cy) in cand.world_cells() {
                    sim_b[cy as usize][cx as usize] = Some(0);
                }
                let score = Self::eval_board(&sim_b);
                if score > best.2 {
                    best = (rot, x, score);
                }
            }
        }
        (best.0, best.1)
    }

    fn step_ai(&mut self, dt: f64) {
        self.ai_cd -= dt;
        if self.ai_cd > 0.0 {
            return;
        }
        self.ai_cd = 0.065;
        let Some(p) = self.active else {
            return;
        };
        let (target_rot, target_x) = self.ai_best_placement(p.kind);
        let moved = if p.rot != target_rot {
            self.try_rotate(true)
        } else if p.x != target_x {
            self.try_move((target_x - p.x).signum(), 0)
        } else {
            false
        };
        if !moved {
            self.hard_drop();
        }
    }

    fn step_human(&mut self, dt: f64, input: InputState) {
        if input.was_pressed(Key::Left) {
            self.try_move(-1, 0);
        }
        if input.was_pressed(Key::Right) {
            self.try_move(1, 0);
        }
        if input.was_pressed(Key::Up) {
            self.try_rotate(true);
        }
        if input.was_pressed(Key::AltAction) {
            self.try_rotate(false);
        }
        if input.was_pressed(Key::Action) {
            self.hard_drop();
            return;
        }
        let soft_drop = input.is_held(Key::Down);
        let fall_period = if soft_drop {
            0.06
        } else {
            (FALL_BASE - f64::from(self.level - 1) * 0.04).max(0.14)
        };
        self.fall_accum += dt;
        while self.fall_accum >= fall_period && self.status == GameStatus::Playing {
            self.fall_accum -= fall_period;
            if self.try_move(0, 1) {
                if soft_drop {
                    self.score += 1;
                    self.high_score = self.high_score.max(self.score);
                }
            } else {
                self.lock_active();
            }
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.clear_flash = (self.clear_flash - dt).max(0.0);
        if ai_mode {
            self.step_ai(dt);
        } else {
            self.step_human(dt, input);
        }
    }

    pub fn total_locked(&self) -> usize {
        self.board
            .iter()
            .flat_map(|row| row.iter())
            .filter(|c| c.is_some())
            .count()
    }

    pub fn active_cells(&self) -> usize {
        usize::from(self.active.is_some()) * 4
    }

    pub fn invariant_ok(&self) -> bool {
        let cell_sum_ok =
            self.total_locked() + WELL_W * self.lines_cleared == 4 * self.pieces_locked;
        let active_ok = match self.status {
            GameStatus::Playing => self.active_cells() == 4,
            GameStatus::GameOver | GameStatus::Victory => self.active.is_none(),
        };
        cell_sum_ok && active_ok
    }

    pub fn invariant_text(&self) -> String {
        let tag = if self.invariant_ok() { "OK" } else { "FAIL" };
        format!(
            "game-tetris-v1 {tag} | locked+10*lines={}==4*p({}) | act={}",
            self.total_locked() + WELL_W * self.lines_cleared,
            4 * self.pieces_locked,
            self.active_cells()
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | HIGH {} | LINES {} | LV {} | {mode}",
            self.score, self.high_score, self.lines_cleared, self.level
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn d4_rotation_r4_equals_identity_and_locked_cell_conservation_holds() {
        for kind in PieceKind::ALL {
            assert_eq!(kind.cells(0), kind.cells(4));
            assert_eq!(kind.cells(1), kind.cells(5));
            let _ = kind.color_idx();
        }

        let mut g = TetrisGame::new(8007);
        assert!(g.invariant_ok());
        assert_eq!(g.active_cells(), 4);
        assert!(g.ghost_y().is_some());

        // Test 4 CW and 4 CCW rotations return identical cells
        let base = g.active.unwrap().world_cells();
        for _ in 0..4 {
            assert!(g.try_rotate(true));
        }
        assert_eq!(g.active.unwrap().world_cells(), base);
        for _ in 0..4 {
            assert!(g.try_rotate(false));
        }
        assert_eq!(g.active.unwrap().world_cells(), base);

        // Run AI attract play for 3000 steps and verify line clear + conservation
        for _ in 0..3000 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.pieces_locked > 10);
        assert!(g.invariant_text().contains("game-tetris-v1 OK"));
        assert!(g.metric_text(true).contains("AI"));
    }

    #[test]
    fn tetris_line_clear_human_controls_and_game_over_paths() {
        let mut g = TetrisGame::new(8007);
        for row in &mut g.board[(WELL_H - 2)..WELL_H] {
            row[4..WELL_W].fill(Some(0));
        }
        // Adjust pieces_locked to match the 12 manual cells
        g.pieces_locked = 3;
        g.active = Some(ActivePiece {
            kind: PieceKind::I,
            x: 0,
            y: 0,
            rot: 0,
        });
        g.hard_drop();
        assert!(g.invariant_ok());
        assert_eq!(g.lines_cleared, 1);

        // Boxed-in piece fails all rotation kicks
        let mut boxed = TetrisGame::new(8007);
        boxed.active = Some(ActivePiece {
            kind: PieceKind::I,
            x: 3,
            y: 5,
            rot: 0,
        });
        boxed.board[4].fill(Some(1));
        boxed.board[5].fill(Some(1));
        boxed.board[7].fill(Some(1));
        boxed.board[6][0] = Some(1);
        boxed.board[6][1] = Some(1);
        boxed.board[6][2] = Some(1);
        boxed.board[6][7] = Some(1);
        boxed.board[6][8] = Some(1);
        boxed.board[6][9] = Some(1);
        assert!(!boxed.try_rotate(true));

        // Human input branches + normal gravity fall to lock
        let mut inp = InputState::default();
        inp.set_key(Key::Left, true);
        inp.set_key(Key::Right, true);
        inp.set_key(Key::Up, true);
        inp.set_key(Key::AltAction, true);
        inp.set_key(Key::Down, true);
        g.step(0.05, false, inp);
        g.step(0.05, false, inp);
        for _ in 0..250 {
            g.step(0.05, false, InputState::default());
        }
        inp.clear_all();
        inp.set_key(Key::Action, true);
        g.step(0.02, false, inp);
        assert!(g.metric_text(false).contains("HUMAN"));

        // Force GameOver on spawn while preserving locked-cell conservation
        g.board[1][3..7].fill(Some(1));
        g.pieces_locked += 1;
        g.spawn_piece();
        assert_eq!(g.status, GameStatus::GameOver);
        assert!(g.invariant_ok());
        assert!(!g.try_move(1, 0));
        assert!(!g.try_rotate(true));
        assert_eq!(g.ghost_y(), None);
        g.lock_active();
        g.ai_cd = 0.0;
        g.step_ai(0.02);
        let s = g.steps;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.steps, s);
    }
}
