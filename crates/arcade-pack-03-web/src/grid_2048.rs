//! 2048 Merge Grid (`game-grid-2048-v1`): exact tile mass conservation `sum(tiles) == sum(spawned_tiles)` & monotone merge invariant.

use crate::common::{
    check_param_range, clamp_f64_or, f64_to_u32_exact, fmt_fixed2, parse_f64_decimal,
    parse_kv_pairs, GameStatus, InputState, Key, Rng,
};

pub const GRID_SIDE: usize = 4;
pub const CELL_COUNT: usize = GRID_SIDE * GRID_SIDE;
pub const MIN_TARGET_TILE: u32 = 128;
pub const MAX_TARGET_TILE: u32 = 4096;
pub const MIN_AI_HZ: f64 = 1.0;
pub const MAX_AI_HZ: f64 = 12.0;
pub const MAX_TILE_VAL: u32 = 65_536;

/// Editable parameters for 2048 Merge Grid (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Grid2048Params {
    pub spawn_base: u32,
    pub merge_ratio: u32,
    pub four_prob: f64,
    pub target_tile: u32,
    pub ai_hz: f64,
}

impl Default for Grid2048Params {
    fn default() -> Self {
        Self {
            spawn_base: 2,
            merge_ratio: 2,
            four_prob: 0.10,
            target_tile: 2048,
            ai_hz: 6.00,
        }
    }
}

impl Grid2048Params {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "spawn_base={}\nmerge_ratio={}\nfour_prob={}\ntarget_tile={}\nai_hz={}",
            self.spawn_base,
            self.merge_ratio,
            fmt_fixed2(self.four_prob),
            self.target_tile,
            fmt_fixed2(self.ai_hz),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = [
            "spawn_base",
            "merge_ratio",
            "four_prob",
            "target_tile",
            "ai_hz",
        ];
        let mut slots = [None; 5];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            spawn_base: slots[0]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid spawn_base")?,
            merge_ratio: slots[1]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid merge_ratio")?,
            four_prob: slots[2].ok_or("missing/invalid four_prob")?,
            target_tile: slots[3]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid target_tile")?,
            ai_hz: slots[4].ok_or("missing/invalid ai_hz")?,
        })
    }
}

/// Cardinal slide direction on the 4x4 grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlideDir {
    Left,
    Right,
    Up,
    Down,
}

impl SlideDir {
    /// Short ASCII direction glyph for telemetry and HUD.
    pub fn symbol(self) -> &'static str {
        match self {
            Self::Left => "<-",
            Self::Right => "->",
            Self::Up => "^",
            Self::Down => "v",
        }
    }
}

fn cell_index(dir: SlideDir, line_idx: usize, pos: usize) -> usize {
    match dir {
        SlideDir::Left => line_idx * GRID_SIDE + pos,
        SlideDir::Right => line_idx * GRID_SIDE + (GRID_SIDE - 1 - pos),
        SlideDir::Up => pos * GRID_SIDE + line_idx,
        SlideDir::Down => (GRID_SIDE - 1 - pos) * GRID_SIDE + line_idx,
    }
}

fn compact_nonzeros(line: [u32; GRID_SIDE]) -> ([u32; GRID_SIDE], usize) {
    let mut out = [0u32; GRID_SIDE];
    let mut n = 0usize;
    for v in line {
        if v != 0 {
            out[n] = v;
            n += 1;
        }
    }
    (out, n)
}

/// Slide and merge a single 4-cell line toward index 0, returning `(next, score_gain, merges, changed)`.
pub fn slide_line_left(
    line: [u32; GRID_SIDE],
    merge_ratio: u32,
) -> ([u32; GRID_SIDE], u32, u32, bool) {
    let (comp, len) = compact_nonzeros(line);
    let mut out = [0u32; GRID_SIDE];
    let mut w = 0usize;
    let mut r = 0usize;
    let mut gain = 0u32;
    let mut merges = 0u32;
    while r < len {
        if r + 1 < len && comp[r] == comp[r + 1] {
            let merged = comp[r].saturating_mul(merge_ratio);
            out[w] = merged;
            gain = gain.saturating_add(merged);
            merges += 1;
            r += 2;
        } else {
            out[w] = comp[r];
            r += 1;
        }
        w += 1;
    }
    (out, gain, merges, out != line)
}

/// Apply one directional slide across all 4 rows or columns.
pub fn apply_slide(
    board: &[u32; CELL_COUNT],
    dir: SlideDir,
    merge_ratio: u32,
) -> ([u32; CELL_COUNT], u32, u32, bool) {
    let mut next = [0u32; CELL_COUNT];
    let mut total_gain = 0u32;
    let mut total_merges = 0u32;
    let mut changed = false;
    for line_idx in 0..GRID_SIDE {
        let mut line = [0u32; GRID_SIDE];
        for pos in 0..GRID_SIDE {
            line[pos] = board[cell_index(dir, line_idx, pos)];
        }
        let (slid, gain, merges, line_changed) = slide_line_left(line, merge_ratio);
        total_gain = total_gain.saturating_add(gain);
        total_merges += merges;
        changed |= line_changed;
        for pos in 0..GRID_SIDE {
            next[cell_index(dir, line_idx, pos)] = slid[pos];
        }
    }
    (next, total_gain, total_merges, changed)
}

fn heuristic_score(board: &[u32; CELL_COUNT], gain: u32) -> i64 {
    const WEIGHTS: [i64; CELL_COUNT] = [
        64, 32, 16, 8, //
        2, 4, 8, 12, //
        1, 1, 1, 1, //
        0, 0, 0, 1,
    ];
    let mut empty = 0i64;
    let mut corner = 0i64;
    for (&tile, &w) in board.iter().zip(&WEIGHTS) {
        if tile == 0 {
            empty += 1;
        } else {
            corner += i64::from(tile) * w;
        }
    }
    let mut mono = 0i64;
    for r in 0..GRID_SIDE {
        for c in 0..(GRID_SIDE - 1) {
            let a = i64::from(board[r * GRID_SIDE + c]);
            let b = i64::from(board[r * GRID_SIDE + c + 1]);
            if a >= b {
                mono += b;
            }
        }
    }
    empty * 240 + i64::from(gain) * 8 + corner + mono
}

/// Pure-Rust 2048 Merge Grid game state and conservation verifier.
#[derive(Clone, Debug)]
pub struct Grid2048Game {
    pub params: Grid2048Params,
    pub board: [u32; CELL_COUNT],
    pub flash: [f64; CELL_COUNT],
    pub spawned_sum: u64,
    pub prev_board_sum: u64,
    pub prev_max_tile: u32,
    pub score: u32,
    pub high_score: u32,
    pub merges: u32,
    pub moves: u32,
    pub last_dir: SlideDir,
    pub ai_accum: f64,
    pub pulse_phase: f64,
    pub status: GameStatus,
    pub steps: u64,
    rng: Rng,
}

impl Grid2048Game {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, Grid2048Params::default())
    }

    pub fn with_params(seed: u64, params: Grid2048Params) -> Self {
        let mut game = Self {
            params,
            board: [0; CELL_COUNT],
            flash: [0.0; CELL_COUNT],
            spawned_sum: 0,
            prev_board_sum: 0,
            prev_max_tile: 0,
            score: 0,
            high_score: 0,
            merges: 0,
            moves: 0,
            last_dir: SlideDir::Left,
            ai_accum: 0.0,
            pulse_phase: 0.0,
            status: GameStatus::Playing,
            steps: 0,
            rng: Rng::new(seed),
        };
        game.spawn_tile();
        game.spawn_tile();
        game.prev_board_sum = game.board_sum();
        game.prev_max_tile = game.max_tile();
        game
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::with_params(seed, self.params);
        self.high_score = hi;
    }

    pub fn apply_params(&mut self, next: Grid2048Params) {
        self.params = next;
    }

    /// Exact sum of all tiles on the 4x4 grid.
    pub fn board_sum(&self) -> u64 {
        self.board.iter().map(|&v| u64::from(v)).sum()
    }

    /// Maximum tile value currently on the grid.
    pub fn max_tile(&self) -> u32 {
        self.board.iter().copied().max().unwrap_or(0)
    }

    /// Number of empty cells remaining on the grid.
    pub fn empty_count(&self) -> usize {
        self.board.iter().filter(|&&v| v == 0).count()
    }

    fn spawn_tile(&mut self) -> bool {
        let mut empties = [0usize; CELL_COUNT];
        let mut count = 0usize;
        for (idx, &v) in self.board.iter().enumerate() {
            if v == 0 {
                empties[count] = idx;
                count += 1;
            }
        }
        if count == 0 {
            return false;
        }
        let pick = (self.rng.next_u64() as usize) % count;
        let slot = empties[pick];
        let base = self.params.spawn_base.max(1);
        let p_four = if self.params.four_prob.is_finite() {
            self.params.four_prob.clamp(0.0, 1.0)
        } else {
            0.10
        };
        let val = if self.rng.next_f64() < p_four {
            base.saturating_mul(2)
        } else {
            base
        };
        self.board[slot] = val;
        self.flash[slot] = 1.0;
        self.spawned_sum = self.spawned_sum.saturating_add(u64::from(val));
        true
    }

    /// Return `true` if at least one cardinal slide alters the board.
    pub fn has_legal_move(&self) -> bool {
        if self.empty_count() > 0 {
            return true;
        }
        [SlideDir::Left, SlideDir::Up]
            .into_iter()
            .any(|d| apply_slide(&self.board, d, self.params.merge_ratio).3)
    }

    /// Select the highest-scoring legal move using corner-gradient heuristic.
    pub fn ai_best_dir(&self) -> Option<SlideDir> {
        let dirs = [
            SlideDir::Left,
            SlideDir::Up,
            SlideDir::Right,
            SlideDir::Down,
        ];
        let mut best: Option<(SlideDir, i64)> = None;
        for d in dirs {
            let (next, gain, _, changed) = apply_slide(&self.board, d, self.params.merge_ratio);
            if !changed {
                continue;
            }
            let sc = heuristic_score(&next, gain);
            if best.is_none_or(|(_, b)| sc > b) {
                best = Some((d, sc));
            }
        }
        best.map(|(d, _)| d)
    }

    /// Attempt one slide in `dir`, updating conservation metadata and spawning a new tile.
    pub fn try_move(&mut self, dir: SlideDir) -> bool {
        let (next, gain, merges, changed) = apply_slide(&self.board, dir, self.params.merge_ratio);
        if !changed {
            return false;
        }
        self.prev_board_sum = self.board_sum();
        self.prev_max_tile = self.max_tile();
        for (i, &val) in next.iter().enumerate() {
            if val != 0 && val != self.board[i] {
                self.flash[i] = 0.85;
            }
        }
        self.board = next;
        self.score = self.score.saturating_add(gain);
        self.high_score = self.high_score.max(self.score);
        self.merges = self.merges.saturating_add(merges);
        self.moves = self.moves.saturating_add(1);
        self.last_dir = dir;
        self.spawn_tile();
        if self.invariant_ok() && self.max_tile() >= self.params.target_tile {
            self.status = GameStatus::Victory;
        } else if !self.has_legal_move() {
            self.status = GameStatus::GameOver;
        }
        true
    }

    fn human_dir(input: InputState) -> Option<SlideDir> {
        const MAP: &[(Key, SlideDir)] = &[
            (Key::Left, SlideDir::Left),
            (Key::Right, SlideDir::Right),
            (Key::Up, SlideDir::Up),
            (Key::Down, SlideDir::Down),
        ];
        MAP.iter()
            .find_map(|&(k, d)| input.was_pressed(k).then_some(d))
    }

    fn step_ai(&mut self, dt: f64) {
        let rate = if self.params.ai_hz.is_finite() {
            self.params.ai_hz.clamp(MIN_AI_HZ, MAX_AI_HZ)
        } else {
            6.0
        };
        self.ai_accum += dt * rate;
        if self.ai_accum < 1.0 {
            return;
        }
        self.ai_accum -= 1.0;
        if let Some(dir) = self.ai_best_dir() {
            self.try_move(dir);
        } else {
            self.status = GameStatus::GameOver;
        }
    }

    fn step_human(&mut self, input: InputState) {
        if let Some(dir) = Self::human_dir(input) {
            self.try_move(dir);
        } else if input.was_pressed(Key::Action) {
            if let Some(dir) = self.ai_best_dir() {
                self.try_move(dir);
            } else {
                self.status = GameStatus::GameOver;
            }
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.pulse_phase = (self.pulse_phase + dt * 3.2) % core::f64::consts::TAU;
        for f in &mut self.flash {
            *f = (*f - dt * 3.5).max(0.0);
        }
        if ai_mode {
            self.step_ai(dt);
        } else {
            self.step_human(input);
        }
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !matches!(p.spawn_base, 2 | 4) {
            return Err(format!(
                "spawn_base={} not power-of-two in {{2, 4}}",
                p.spawn_base
            ));
        }
        if p.merge_ratio != 2 {
            return Err(format!(
                "merge_ratio={} != 2 breaks tile conservation",
                p.merge_ratio
            ));
        }
        check_param_range("four_prob", p.four_prob, 0.0, 0.25)?;
        if !p.target_tile.is_power_of_two()
            || !(MIN_TARGET_TILE..=MAX_TARGET_TILE).contains(&p.target_tile)
        {
            return Err(format!(
                "target_tile={} not power-of-two in [128, 4096]",
                p.target_tile
            ));
        }
        check_param_range("ai_hz", p.ai_hz, MIN_AI_HZ, MAX_AI_HZ)
    }

    fn board_contract_error(&self) -> Result<(), String> {
        for (idx, &t) in self.board.iter().enumerate() {
            if t != 0 && (t < 2 || !t.is_power_of_two() || t > MAX_TILE_VAL) {
                return Err(format!("tile[{idx}]={t} not power-of-two"));
            }
        }
        let sum = self.board_sum();
        if sum != self.spawned_sum {
            return Err(format!(
                "tile sum={sum} != spawned_sum={}",
                self.spawned_sum
            ));
        }
        if sum < self.prev_board_sum || self.max_tile() < self.prev_max_tile {
            return Err("monotone merge/sum invariant violated".into());
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        self.board_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: sum={}==spawned max={} ratio=2",
                self.board_sum(),
                self.max_tile()
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | MAX {} | MOVES {} | {mode}",
            self.score,
            self.max_tile(),
            self.moves
        )
    }
}

fn nearest_pow2_clamped(val: u32, lo: u32, hi: u32) -> u32 {
    let clamped = val.clamp(lo, hi);
    let mut best = lo;
    let mut cur = lo;
    while cur <= hi {
        if cur.abs_diff(clamped) < best.abs_diff(clamped) {
            best = cur;
        }
        cur = cur.saturating_mul(2);
    }
    best
}

fn project_params(params: &mut Grid2048Params) {
    params.spawn_base = if params.spawn_base >= 3 { 4 } else { 2 };
    params.merge_ratio = 2;
    params.four_prob = clamp_f64_or(params.four_prob, 0.0, 0.25, 0.10);
    params.target_tile = nearest_pow2_clamped(params.target_tile, MIN_TARGET_TILE, MAX_TARGET_TILE);
    params.ai_hz = clamp_f64_or(params.ai_hz, MIN_AI_HZ, MAX_AI_HZ, 6.00);
}

/// Project 2048 parameters and grid tiles onto the power-of-two mass-conserving manifold.
pub fn project_and_recover(params: &mut Grid2048Params, game: &mut Grid2048Game) {
    project_params(params);
    game.params = *params;
    for cell in &mut game.board {
        if *cell != 0 {
            *cell = nearest_pow2_clamped(*cell, 2, MAX_TILE_VAL);
        }
    }
    if game.board_sum() == 0 {
        game.spawn_tile();
        game.spawn_tile();
    }
    let sum = game.board_sum();
    game.spawned_sum = sum;
    game.prev_board_sum = sum;
    game.prev_max_tile = game.max_tile();
    if game.max_tile() >= params.target_tile {
        game.status = GameStatus::Victory;
    } else if game.has_legal_move() {
        game.status = GameStatus::Playing;
    } else {
        game.reset(8014);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_slide_and_conservation_work() {
        let p = Grid2048Params::default();
        let spec = p.to_spec();
        assert_eq!(Grid2048Params::from_spec(&spec).unwrap(), p);
        assert!(Grid2048Params::from_spec("unknown=1").is_err());
        assert!(Grid2048Params::from_spec("spawn_base=2").is_err());
        assert!(Grid2048Params::from_spec(
            "spawn_base=2.5\nmerge_ratio=2\nfour_prob=0.1\ntarget_tile=2048\nai_hz=6"
        )
        .is_err());

        assert_eq!(slide_line_left([2, 2, 2, 2], 2), ([4, 4, 0, 0], 8, 2, true));
        assert_eq!(slide_line_left([4, 2, 2, 0], 2), ([4, 4, 0, 0], 4, 1, true));
        assert_eq!(
            slide_line_left([2, 4, 8, 16], 2),
            ([2, 4, 8, 16], 0, 0, false)
        );
        assert_eq!(SlideDir::Left.symbol(), "<-");
        assert_eq!(SlideDir::Right.symbol(), "->");
        assert_eq!(SlideDir::Up.symbol(), "^");
        assert_eq!(SlideDir::Down.symbol(), "v");

        let mut game = Grid2048Game::new(8014);
        assert!(game.invariant_ok(), "{}", game.invariant_text());
        assert_eq!(game.board_sum(), game.spawned_sum);
        assert_eq!(game.empty_count(), 14);

        for _ in 0..240 {
            game.step(1.0 / 60.0, true, InputState::default());
            assert!(game.invariant_ok(), "{}", game.invariant_text());
            assert_eq!(game.board_sum(), game.spawned_sum);
        }
        assert!(game.moves > 5);
        assert!(game.max_tile() >= 8);
        assert!(game.metric_text(true).contains("AI"));
        assert!(game.metric_text(false).contains("HUMAN"));

        game.reset(8014);
        assert_eq!(game.moves, 0);
        assert!(game.invariant_ok());
    }

    #[test]
    fn falsification_human_input_deadlock_and_recovery_work() {
        let mut game = Grid2048Game::new(8014);
        let mut inp = InputState::default();
        for k in [Key::Right, Key::Down, Key::Left, Key::Up, Key::Action] {
            inp.set_key(k, true);
            game.step(0.016, false, inp);
            inp.consume_edges();
            inp.set_key(k, false);
        }
        game.step(0.016, false, InputState::default());
        assert!(game.invariant_ok());
        game.step(f64::NAN, true, InputState::default());
        game.params.ai_hz = f64::NAN;
        game.step(0.016, true, InputState::default());
        game.params.ai_hz = 6.0;

        // Test try_move reaching Victory and GameOver
        let mut g_win = Grid2048Game::new(8014);
        g_win.board = [1024, 1024, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        g_win.spawned_sum = g_win.board_sum();
        g_win.prev_board_sum = g_win.spawned_sum;
        g_win.prev_max_tile = 1024;
        assert!(g_win.try_move(SlideDir::Left));
        assert_eq!(g_win.status, GameStatus::Victory);

        let mut g_over = Grid2048Game::new(8014);
        g_over.params.four_prob = 0.0;
        g_over.board = [
            2, 2, 8, 16, //
            32, 64, 128, 256, //
            16, 32, 64, 128, //
            8, 16, 32, 64,
        ];
        g_over.spawned_sum = g_over.board_sum();
        g_over.prev_board_sum = g_over.spawned_sum;
        g_over.prev_max_tile = 256;
        assert!(g_over.try_move(SlideDir::Left));
        assert_eq!(g_over.status, GameStatus::GameOver);

        // Invalid spawn_base and merge_ratio trigger FALSIFIED:
        let mut bad = Grid2048Params {
            spawn_base: 3,
            merge_ratio: 3,
            four_prob: f64::NAN,
            target_tile: 300,
            ai_hz: 20.0,
        };
        game.apply_params(bad);
        assert!(game.invariant_text().contains("spawn_base=3"));

        bad.spawn_base = 2;
        game.apply_params(bad);
        assert!(game.invariant_text().contains("merge_ratio=3"));

        bad.merge_ratio = 2;
        bad.four_prob = 0.10;
        game.apply_params(bad);
        assert!(game.invariant_text().contains("target_tile=300"));

        bad.target_tile = 2048;
        game.apply_params(bad);
        assert!(game.invariant_text().contains("ai_hz=20.00"));

        // Corrupt board tiles and sums directly, then recover
        bad.spawn_base = 3;
        bad.merge_ratio = 3;
        game.apply_params(bad);
        game.board = [
            3, 5, 0, 0, //
            0, 0, 0, 0, //
            0, 0, 0, 0, //
            0, 0, 0, 0,
        ];
        assert!(game.invariant_text().contains("spawn_base=3"));
        bad.spawn_base = 2;
        bad.merge_ratio = 2;
        bad.ai_hz = 6.0;
        game.apply_params(bad);
        assert!(game.invariant_text().contains("tile[0]=3"));

        game.board = [2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        game.spawned_sum = 999;
        assert!(game.invariant_text().contains("!= spawned_sum=999"));
        game.spawned_sum = 2;
        game.prev_board_sum = 10;
        assert!(game.invariant_text().contains("monotone"));

        // Recover corrupted state and empty board
        bad.spawn_base = 3;
        bad.merge_ratio = 3;
        bad.four_prob = f64::NAN;
        bad.target_tile = 300;
        bad.ai_hz = f64::NAN;
        game.board = [0; CELL_COUNT];
        project_and_recover(&mut bad, &mut game);
        assert!(game.invariant_ok(), "{}", game.invariant_text());
        assert_eq!(bad.spawn_base, 4);
        assert_eq!(bad.merge_ratio, 2);
        assert_eq!(bad.target_tile, 256);

        // Non-zero corrupted board + deadlocked board + victory threshold recovery
        game.board = [
            3, 4, 8, 16, //
            32, 64, 128, 256, //
            512, 1024, 2, 4, //
            8, 16, 32, 64,
        ];
        let mut p2 = Grid2048Params::default();
        project_and_recover(&mut p2, &mut game);
        assert!(game.invariant_ok());

        // Deadlock on AI and human step
        game.board = [
            2, 4, 2, 4, //
            4, 2, 4, 2, //
            2, 4, 2, 4, //
            4, 2, 4, 2,
        ];
        game.spawned_sum = game.board_sum();
        game.prev_board_sum = game.spawned_sum;
        game.prev_max_tile = game.max_tile();
        assert!(!game.try_move(SlideDir::Left));
        assert!(!game.has_legal_move());
        assert_eq!(game.ai_best_dir(), None);
        game.ai_accum = 1.0;
        game.step(0.05, true, InputState::default());
        assert_eq!(game.status, GameStatus::GameOver);
        game.status = GameStatus::Playing;
        let mut act = InputState::default();
        act.set_key(Key::Action, true);
        game.step(0.02, false, act);
        assert_eq!(game.status, GameStatus::GameOver);

        // Recovery on deadlocked board resets cleanly, and Victory board stays Victory
        project_and_recover(&mut p2, &mut game);
        assert!(game.invariant_ok());
        assert_eq!(game.status, GameStatus::Playing);

        game.board = [2048, 2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0];
        project_and_recover(&mut p2, &mut game);
        assert_eq!(game.status, GameStatus::Victory);

        // Spawn onto completely full board returns false
        let mut full = Grid2048Game::new(8014);
        full.board = [2; CELL_COUNT];
        assert!(!full.spawn_tile());
        full.params.four_prob = f64::NAN;
        full.board[0] = 0;
        assert!(full.spawn_tile());
    }
}

#[cfg(test)]
mod merge_ratio_three_and_slide_direction_pins {
    use super::*;

    #[test]
    fn merge_ratio_three_and_cardinal_slides_are_exact() {
        // Ratio 3 multiplies the merged pair: 4 * 3 = 12.
        assert_eq!(
            slide_line_left([4, 0, 4, 8], 3),
            ([12, 8, 0, 0], 12, 1, true)
        );

        // Tiles of 2 at cells 0 and 3 (row 0).
        let mut board = [0u32; CELL_COUNT];
        board[0] = 2;
        board[3] = 2;

        // Right: the pair merges into cell 3 as 2 * 2 = 4.
        let mut merged_right = [0u32; CELL_COUNT];
        merged_right[3] = 4;
        assert_eq!(
            apply_slide(&board, SlideDir::Right, 2),
            (merged_right, 4, 1, true)
        );

        // Up: both tiles already sit on the top edge, so nothing moves.
        assert_eq!(apply_slide(&board, SlideDir::Up, 2), (board, 0, 0, false));

        // Down: the tiles fall to cells 12 and 15 without merging.
        let mut fallen = [0u32; CELL_COUNT];
        fallen[12] = 2;
        fallen[15] = 2;
        assert_eq!(apply_slide(&board, SlideDir::Down, 2), (fallen, 0, 0, true));
    }
}

#[cfg(test)]
mod nearest_pow2_clamped_pins {
    use super::nearest_pow2_clamped;

    #[test]
    fn tie_keeps_lower_power_and_low_inputs_clamp_to_lo() {
        assert_eq!(nearest_pow2_clamped(6, 2, 2048), 4);
        assert_eq!(nearest_pow2_clamped(3, 2, 2048), 2);
        assert_eq!(nearest_pow2_clamped(0, 2, 2048), 2);
    }

    #[test]
    fn high_inputs_round_to_nearest_and_cap_at_hi() {
        assert_eq!(nearest_pow2_clamped(2000, 2, 2048), 2048);
        assert_eq!(nearest_pow2_clamped(1500, 2, 2048), 1024);
        assert_eq!(nearest_pow2_clamped(5000, 2, 2048), 2048);
    }
}
