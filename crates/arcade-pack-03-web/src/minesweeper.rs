//! Minesweeper Logic (`game-minesweeper-2d-v1`): exact mine-count conservation, clue consistency, and zero-guess constraint solver.

use crate::common::{
    check_param_range, clamp_f64_or, f64_to_i32_exact, f64_to_u32_exact, fmt_fixed2,
    parse_f64_decimal, parse_kv_pairs, GameStatus, InputState, Key, Rng,
};

pub const MIN_COLS: u32 = 6;
pub const MAX_COLS: u32 = 14;
pub const DEFAULT_COLS: u32 = 12;
pub const MIN_ROWS: u32 = 6;
pub const MAX_ROWS: u32 = 10;
pub const DEFAULT_ROWS: u32 = 9;
pub const MAX_CELLS: usize = (MAX_COLS as usize) * (MAX_ROWS as usize);
pub const MIN_MINES: u32 = 4;
pub const MIN_AI_HZ: f64 = 1.0;
pub const MAX_AI_HZ: f64 = 12.0;

pub const BOARD_BOX_X: f64 = 24.0;
pub const BOARD_BOX_Y: f64 = 42.0;
pub const BOARD_BOX_W: f64 = 384.0;
pub const BOARD_BOX_H: f64 = 296.0;

const NEIGHBOR_DIRS: [(isize, isize); 8] = [
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (0, -1),
    (0, 1),
    (1, -1),
    (1, 0),
    (1, 1),
];

const NEAR_OFFSETS: [(isize, isize); 24] = [
    (-2, -2),
    (-2, -1),
    (-2, 0),
    (-2, 1),
    (-2, 2),
    (-1, -2),
    (-1, -1),
    (-1, 0),
    (-1, 1),
    (-1, 2),
    (0, -2),
    (0, -1),
    (0, 1),
    (0, 2),
    (1, -2),
    (1, -1),
    (1, 0),
    (1, 1),
    (1, 2),
    (2, -2),
    (2, -1),
    (2, 0),
    (2, 1),
    (2, 2),
];

/// Maximum mine count preserving a 3x3 safe opening and zero-guess solvability.
pub fn max_mines_for(cols: u32, rows: u32) -> u32 {
    cols.saturating_mul(rows) / 5
}

/// Editable parameters for Minesweeper Logic (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MinesweeperParams {
    pub cols: u32,
    pub rows: u32,
    pub mine_count: u32,
    pub clue_offset: i32,
    pub ai_hz: f64,
}

impl Default for MinesweeperParams {
    fn default() -> Self {
        Self {
            cols: DEFAULT_COLS,
            rows: DEFAULT_ROWS,
            mine_count: 16,
            clue_offset: 0,
            ai_hz: 5.00,
        }
    }
}

impl MinesweeperParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "cols={}\nrows={}\nmine_count={}\nclue_offset={}\nai_hz={}",
            self.cols,
            self.rows,
            self.mine_count,
            self.clue_offset,
            fmt_fixed2(self.ai_hz),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["cols", "rows", "mine_count", "clue_offset", "ai_hz"];
        let mut slots = [None; 5];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        Ok(Self {
            cols: slots[0]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid cols")?,
            rows: slots[1]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid rows")?,
            mine_count: slots[2]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid mine_count")?,
            clue_offset: slots[3]
                .and_then(f64_to_i32_exact)
                .ok_or("missing/invalid clue_offset")?,
            ai_hz: slots[4].ok_or("missing/invalid ai_hz")?,
        })
    }

    /// Return `true` when all parameters lie inside the verified manifold.
    pub fn bounds_valid(&self) -> bool {
        (MIN_COLS..=MAX_COLS).contains(&self.cols)
            && (MIN_ROWS..=MAX_ROWS).contains(&self.rows)
            && (MIN_MINES..=max_mines_for(self.cols, self.rows)).contains(&self.mine_count)
            && self.clue_offset == 0
            && self.ai_hz.is_finite()
            && (MIN_AI_HZ..=MAX_AI_HZ).contains(&self.ai_hz)
    }
}

/// Single cell on the Minesweeper grid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CellState {
    pub mine: bool,
    pub revealed: bool,
    pub flagged: bool,
    pub clue: i8,
}

/// A deterministic logical move deduced strictly from visible clues and flags.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Deduction {
    Reveal(usize),
    Flag(usize),
}

impl Deduction {
    fn index(self) -> usize {
        match self {
            Self::Reveal(i) | Self::Flag(i) => i,
        }
    }
}

fn neighbor_indices(idx: usize, cols: usize, rows: usize) -> ([usize; 8], usize) {
    let r = (idx / cols) as isize;
    let c = (idx % cols) as isize;
    let mut out = [0usize; 8];
    let mut len = 0usize;
    for &(dr, dc) in &NEIGHBOR_DIRS {
        let nr = r + dr;
        let nc = c + dc;
        if nr >= 0 && nr < rows as isize && nc >= 0 && nc < cols as isize {
            out[len] = (nr as usize) * cols + (nc as usize);
            len += 1;
        }
    }
    (out, len)
}

fn cell_frontier(
    cells: &[CellState],
    idx: usize,
    cols: usize,
    rows: usize,
) -> ([usize; 8], usize, usize) {
    let (nbrs, count) = neighbor_indices(idx, cols, rows);
    let mut unrev = [0usize; 8];
    let mut u_len = 0usize;
    let mut flags = 0usize;
    for &n in &nbrs[..count] {
        let cell = cells[n];
        if cell.flagged {
            flags += 1;
        } else if !cell.revealed {
            unrev[u_len] = n;
            u_len += 1;
        }
    }
    (unrev, u_len, flags)
}

fn diff_slice(a: &[usize], b: &[usize]) -> ([usize; 8], usize) {
    let mut out = [0usize; 8];
    let mut len = 0usize;
    for &x in a {
        if !b.contains(&x) {
            out[len] = x;
            len += 1;
        }
    }
    (out, len)
}

fn single_cell_deduction(
    cells: &[CellState],
    idx: usize,
    cols: usize,
    rows: usize,
) -> Option<Deduction> {
    if !cells[idx].revealed || cells[idx].mine {
        return None;
    }
    let (unrev, u_len, flags) = cell_frontier(cells, idx, cols, rows);
    if u_len == 0 {
        return None;
    }
    let rem = i32::from(cells[idx].clue) - (flags as i32);
    if rem == 0 {
        return Some(Deduction::Reveal(unrev[0]));
    }
    if rem == u_len as i32 {
        return Some(Deduction::Flag(unrev[0]));
    }
    None
}

fn ordered_pair_deduction(diff: i32, only_pos: &[usize], only_neg: &[usize]) -> Option<Deduction> {
    if diff != only_pos.len() as i32 {
        return None;
    }
    only_pos
        .first()
        .copied()
        .map(Deduction::Flag)
        .or_else(|| only_neg.first().copied().map(Deduction::Reveal))
}

fn pair_deduction_step(
    cells: &[CellState],
    u: usize,
    v: usize,
    cols: usize,
    rows: usize,
) -> Option<Deduction> {
    if !cells[v].revealed || cells[v].mine {
        return None;
    }
    let (ua, la, fa) = cell_frontier(cells, u, cols, rows);
    let (ub, lb, fb) = cell_frontier(cells, v, cols, rows);
    if la == 0 || lb == 0 {
        return None;
    }
    let rem_a = i32::from(cells[u].clue) - (fa as i32);
    let rem_b = i32::from(cells[v].clue) - (fb as i32);
    let (only_a, na) = diff_slice(&ua[..la], &ub[..lb]);
    let (only_b, nb) = diff_slice(&ub[..lb], &ua[..la]);
    let diff = rem_b - rem_a;
    ordered_pair_deduction(diff, &only_b[..nb], &only_a[..na])
        .or_else(|| ordered_pair_deduction(-diff, &only_a[..na], &only_b[..nb]))
}

fn offset_index(idx: usize, dr: isize, dc: isize, cols: usize, rows: usize) -> Option<usize> {
    let nr = (idx / cols) as isize + dr;
    let nc = (idx % cols) as isize + dc;
    (nr >= 0 && nr < rows as isize && nc >= 0 && nc < cols as isize)
        .then(|| (nr as usize) * cols + (nc as usize))
}

fn pair_against_nearby(
    cells: &[CellState],
    u: usize,
    cols: usize,
    rows: usize,
) -> Option<Deduction> {
    if !cells[u].revealed || cells[u].mine || cells[u].clue <= 0 {
        return None;
    }
    NEAR_OFFSETS
        .iter()
        .filter_map(|&(dr, dc)| offset_index(u, dr, dc, cols, rows))
        .find_map(|v| pair_deduction_step(cells, u, v, cols, rows))
}

fn global_deduction(cells: &[CellState], total: usize, target_mines: u32) -> Option<Deduction> {
    let mut flags = 0usize;
    let mut unrev_count = 0usize;
    let mut first_unrev = None;
    for (idx, c) in cells[..total].iter().enumerate() {
        if c.flagged {
            flags += 1;
        } else if !c.revealed {
            unrev_count += 1;
            first_unrev.get_or_insert(idx);
        }
    }
    let first = first_unrev?;
    let mines_left = (target_mines as i32) - (flags as i32);
    if mines_left == 0 {
        return Some(Deduction::Reveal(first));
    }
    if mines_left == unrev_count as i32 {
        return Some(Deduction::Flag(first));
    }
    None
}

/// Find the next deterministic zero-guess move using single-cell, pairwise subset, and global mine count rules.
pub fn find_next_deduction(
    cells: &[CellState],
    cols: usize,
    rows: usize,
    target_mines: u32,
) -> Option<Deduction> {
    let total = cols * rows;
    for idx in 0..total {
        if let Some(d) = single_cell_deduction(cells, idx, cols, rows) {
            return Some(d);
        }
    }
    for idx in 0..total {
        if let Some(d) = pair_against_nearby(cells, idx, cols, rows) {
            return Some(d);
        }
    }
    global_deduction(cells, total, target_mines)
}

fn enqueue_unrevealed_neighbors(
    cells: &mut [CellState],
    cur: usize,
    cols: usize,
    rows: usize,
    queue: &mut [usize; MAX_CELLS],
    tail: &mut usize,
) {
    let (nbrs, len) = neighbor_indices(cur, cols, rows);
    for &n in &nbrs[..len] {
        if !cells[n].revealed && !cells[n].flagged && !cells[n].mine {
            cells[n].revealed = true;
            if cells[n].clue == 0 {
                queue[*tail] = n;
                *tail += 1;
            }
        }
    }
}

fn flood_reveal_slice(cells: &mut [CellState], start: usize, cols: usize, rows: usize) {
    if cells[start].revealed || cells[start].flagged {
        return;
    }
    cells[start].revealed = true;
    if cells[start].mine || cells[start].clue != 0 {
        return;
    }
    let mut queue = [0usize; MAX_CELLS];
    let mut head = 0usize;
    let mut tail = 1usize;
    queue[0] = start;
    while head < tail {
        let cur = queue[head];
        head += 1;
        enqueue_unrevealed_neighbors(cells, cur, cols, rows, &mut queue, &mut tail);
    }
}

fn apply_sim_deduction(
    sim: &mut [CellState; MAX_CELLS],
    step: Deduction,
    cols: usize,
    rows: usize,
) -> bool {
    match step {
        Deduction::Reveal(idx) => {
            if sim[idx].mine {
                return false;
            }
            flood_reveal_slice(sim, idx, cols, rows);
        }
        Deduction::Flag(idx) => {
            sim[idx].flagged = true;
        }
    }
    true
}

fn is_zero_guess_solvable_raw(
    cells: &[CellState],
    cols: usize,
    rows: usize,
    target_mines: u32,
) -> bool {
    let total = cols * rows;
    let mut sim = [CellState::default(); MAX_CELLS];
    sim[..total].copy_from_slice(&cells[..total]);
    let safe_target = total.saturating_sub(target_mines as usize);
    loop {
        if sim[..total]
            .iter()
            .filter(|c| c.revealed && !c.mine)
            .count()
            == safe_target
        {
            return true;
        }
        let Some(step) = find_next_deduction(&sim, cols, rows, target_mines) else {
            return false;
        };
        if !apply_sim_deduction(&mut sim, step, cols, rows) {
            return false;
        }
    }
}

fn is_in_safe_zone(idx: usize, start_idx: usize, cols: usize) -> bool {
    let dr = (idx / cols).abs_diff(start_idx / cols);
    let dc = (idx % cols).abs_diff(start_idx % cols);
    dr <= 1 && dc <= 1
}

fn compute_clues_into(cells: &mut [CellState], cols: usize, rows: usize, offset: i32) {
    let total = cols * rows;
    for idx in 0..total {
        let (nbrs, len) = neighbor_indices(idx, cols, rows);
        let mines = nbrs[..len].iter().filter(|&&n| cells[n].mine).count() as i32;
        cells[idx].clue = mines.saturating_add(offset).clamp(-9, 99) as i8;
    }
}

fn init_candidate_pool(
    cols: usize,
    rows: usize,
    out: &mut [CellState; MAX_CELLS],
) -> (usize, [usize; MAX_CELLS], usize) {
    let total = cols * rows;
    let start_idx = (rows / 2) * cols + (cols / 2);
    let mut pool = [0usize; MAX_CELLS];
    let mut pool_len = 0usize;
    for (idx, cell) in out.iter_mut().enumerate().take(total) {
        *cell = CellState::default();
        if !is_in_safe_zone(idx, start_idx, cols) {
            pool[pool_len] = idx;
            pool_len += 1;
        }
    }
    (start_idx, pool, pool_len)
}

fn try_build_board(
    cols: usize,
    rows: usize,
    mine_count: u32,
    seed: u64,
    out: &mut [CellState; MAX_CELLS],
) -> bool {
    let (start_idx, mut pool, pool_len) = init_candidate_pool(cols, rows, out);
    let mut rng = Rng::new(seed);
    for i in (1..pool_len).rev() {
        let j = (rng.next_u64() as usize) % (i + 1);
        pool.swap(i, j);
    }
    let to_place = (mine_count as usize).min(pool_len);
    for &idx in &pool[..to_place] {
        out[idx].mine = true;
    }
    compute_clues_into(out, cols, rows, 0);
    flood_reveal_slice(out, start_idx, cols, rows);
    is_zero_guess_solvable_raw(out, cols, rows, mine_count)
}

fn build_layered_fallback(
    cols: usize,
    rows: usize,
    mine_count: u32,
    out: &mut [CellState; MAX_CELLS],
) {
    let (start_idx, mut order, len) = init_candidate_pool(cols, rows, out);
    let (sr, sc) = ((rows / 2) as isize, (cols / 2) as isize);
    order[..len].sort_by(|&a, &b| {
        let pa = (a / cols) % 2 * 2 + (a % cols) % 2;
        let pb = (b / cols) % 2 * 2 + (b % cols) % 2;
        let da = ((a / cols) as isize - sr).abs() + ((a % cols) as isize - sc).abs();
        let db = ((b / cols) as isize - sr).abs() + ((b % cols) as isize - sc).abs();
        pa.cmp(&pb).then(da.cmp(&db)).then(a.cmp(&b))
    });
    for &idx in &order[..(mine_count as usize).min(len)] {
        out[idx].mine = true;
    }
    compute_clues_into(out, cols, rows, 0);
    flood_reveal_slice(out, start_idx, cols, rows);
}

/// Pure-Rust Minesweeper Logic game state and conservation/solvability verifier.
#[derive(Clone, Debug)]
pub struct MinesweeperGame {
    pub params: MinesweeperParams,
    pub grid_cols: usize,
    pub grid_rows: usize,
    pub cells: [CellState; MAX_CELLS],
    pub flash: [f64; MAX_CELLS],
    pub cursor_r: usize,
    pub cursor_c: usize,
    pub wins: u32,
    pub moves: u32,
    pub solvable_from_start: bool,
    pub ai_accum: f64,
    pub pulse_phase: f64,
    pub status: GameStatus,
    pub steps: u64,
    pub seed: u64,
}

impl MinesweeperGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, MinesweeperParams::default())
    }

    pub fn with_params(seed: u64, params: MinesweeperParams) -> Self {
        let mut game = Self {
            params,
            grid_cols: (params.cols as usize).clamp(MIN_COLS as usize, MAX_COLS as usize),
            grid_rows: (params.rows as usize).clamp(MIN_ROWS as usize, MAX_ROWS as usize),
            cells: [CellState::default(); MAX_CELLS],
            flash: [0.0; MAX_CELLS],
            cursor_r: 0,
            cursor_c: 0,
            wins: 0,
            moves: 0,
            solvable_from_start: false,
            ai_accum: 0.0,
            pulse_phase: 0.0,
            status: GameStatus::Playing,
            steps: 0,
            seed,
        };
        game.rebuild_board(seed);
        game
    }

    pub fn reset(&mut self, seed: u64) {
        let wins = self.wins;
        let params = self.params;
        *self = Self::with_params(seed, params);
        self.wins = wins;
    }

    fn rebuild_board(&mut self, seed: u64) {
        self.rebuild_board_with_budget(seed, 192);
    }

    fn rebuild_board_with_budget(&mut self, seed: u64, budget: u64) {
        let cols = (self.params.cols as usize).clamp(MIN_COLS as usize, MAX_COLS as usize);
        let rows = (self.params.rows as usize).clamp(MIN_ROWS as usize, MAX_ROWS as usize);
        let mines = self
            .params
            .mine_count
            .clamp(MIN_MINES, max_mines_for(cols as u32, rows as u32));
        self.grid_cols = cols;
        self.grid_rows = rows;
        self.seed = seed;
        self.flash = [0.0; MAX_CELLS];
        self.cursor_r = rows / 2;
        self.cursor_c = cols / 2;
        self.moves = 0;
        self.ai_accum = 0.0;
        self.status = GameStatus::Playing;
        let mut solved = false;
        for attempt in 0..budget {
            let s = seed
                .wrapping_add(attempt.wrapping_mul(0x9e37_79b9))
                .wrapping_add(u64::from(mines) * 131);
            if try_build_board(cols, rows, mines, s, &mut self.cells) {
                solved = true;
                break;
            }
        }
        if !solved {
            build_layered_fallback(cols, rows, mines, &mut self.cells);
            solved = is_zero_guess_solvable_raw(&self.cells, cols, rows, mines);
        }
        self.solvable_from_start = solved;
        compute_clues_into(&mut self.cells, cols, rows, self.params.clue_offset);
        self.check_victory();
    }

    pub fn apply_params(&mut self, next: MinesweeperParams) {
        let old = self.params;
        self.params = next;
        if next.bounds_valid() {
            if next.cols != old.cols
                || next.rows != old.rows
                || next.mine_count != self.actual_mines()
            {
                self.rebuild_board(self.seed);
            } else {
                compute_clues_into(&mut self.cells, self.grid_cols, self.grid_rows, 0);
            }
        } else if next.cols as usize == self.grid_cols
            && next.rows as usize == self.grid_rows
            && next.clue_offset != 0
        {
            compute_clues_into(
                &mut self.cells,
                self.grid_cols,
                self.grid_rows,
                next.clue_offset,
            );
        }
    }

    pub fn cell_count(&self) -> usize {
        self.grid_cols * self.grid_rows
    }

    /// Number of mines actually present on the board.
    pub fn actual_mines(&self) -> u32 {
        self.cells[..self.cell_count()]
            .iter()
            .filter(|c| c.mine)
            .count() as u32
    }

    /// Number of flagged cells currently placed on the board.
    pub fn flag_count(&self) -> u32 {
        self.cells[..self.cell_count()]
            .iter()
            .filter(|c| c.flagged)
            .count() as u32
    }

    /// Number of safe cells revealed so far.
    pub fn revealed_safe_count(&self) -> usize {
        self.cells[..self.cell_count()]
            .iter()
            .filter(|c| c.revealed && !c.mine)
            .count()
    }

    /// Total safe cells on the board.
    pub fn total_safe_count(&self) -> usize {
        self.cell_count()
            .saturating_sub(self.actual_mines() as usize)
    }

    /// Count cells whose stored clue differs from exact neighbor mine count.
    pub fn clue_mismatch_count(&self) -> usize {
        let total = self.cell_count();
        let mut mismatches = 0usize;
        for idx in 0..total {
            let (nbrs, len) = neighbor_indices(idx, self.grid_cols, self.grid_rows);
            let expected = nbrs[..len].iter().filter(|&&n| self.cells[n].mine).count() as i8;
            if self.cells[idx].clue != expected {
                mismatches += 1;
            }
        }
        mismatches
    }

    /// Board rendering origin `(ox, oy, cell_px)` inside `640x360` arena coordinates.
    pub fn board_layout(&self) -> (f64, f64, f64) {
        let cw = (BOARD_BOX_W - 16.0) / (self.grid_cols as f64);
        let ch = (BOARD_BOX_H - 16.0) / (self.grid_rows as f64);
        let cell = cw.min(ch).floor().max(12.0);
        let bw = cell * (self.grid_cols as f64);
        let bh = cell * (self.grid_rows as f64);
        let ox = BOARD_BOX_X + (BOARD_BOX_W - bw) * 0.5;
        let oy = BOARD_BOX_Y + (BOARD_BOX_H - bh) * 0.5;
        (ox, oy, cell)
    }

    fn cursor_idx(&self) -> usize {
        self.cursor_r * self.grid_cols + self.cursor_c
    }

    fn check_victory(&mut self) {
        if self.status == GameStatus::Playing
            && self.revealed_safe_count() >= self.total_safe_count()
        {
            self.status = GameStatus::Victory;
            self.wins = self.wins.saturating_add(1);
        }
    }

    /// Reveal cell `idx` (flood-filling zeros) or detonate if mine.
    pub fn reveal_cell(&mut self, idx: usize) -> bool {
        if self.status != GameStatus::Playing || idx >= self.cell_count() {
            return false;
        }
        if self.cells[idx].revealed || self.cells[idx].flagged {
            return false;
        }
        self.moves = self.moves.saturating_add(1);
        let total = self.cell_count();
        if self.cells[idx].mine {
            for c in &mut self.cells[..total] {
                if c.mine {
                    c.revealed = true;
                }
            }
            self.flash[idx] = 1.0;
            self.status = GameStatus::GameOver;
            return true;
        }
        flood_reveal_slice(&mut self.cells, idx, self.grid_cols, self.grid_rows);
        self.flash[idx] = 0.9;
        self.check_victory();
        true
    }

    /// Toggle flag on unrevealed cell `idx`.
    pub fn toggle_flag(&mut self, idx: usize) -> bool {
        if self.status != GameStatus::Playing || idx >= self.cell_count() {
            return false;
        }
        if self.cells[idx].revealed {
            return false;
        }
        if !self.cells[idx].flagged && self.flag_count() >= self.actual_mines() {
            return false;
        }
        self.cells[idx].flagged = !self.cells[idx].flagged;
        self.flash[idx] = 0.75;
        self.moves = self.moves.saturating_add(1);
        true
    }

    fn try_chord(&mut self, idx: usize) -> bool {
        let (nbrs, len) = neighbor_indices(idx, self.grid_cols, self.grid_rows);
        let flags = nbrs[..len]
            .iter()
            .filter(|&&n| self.cells[n].flagged)
            .count() as i8;
        if flags != self.cells[idx].clue || self.cells[idx].clue <= 0 {
            return false;
        }
        let mut changed = false;
        for &n in &nbrs[..len] {
            if !self.cells[n].revealed && !self.cells[n].flagged {
                changed |= self.reveal_cell(n);
            }
        }
        changed
    }

    fn chord_or_step_solver(&mut self, idx: usize) {
        if !self.try_chord(idx) {
            self.execute_solver_step();
        }
    }

    fn execute_solver_step(&mut self) {
        let Some(d) = find_next_deduction(
            &self.cells,
            self.grid_cols,
            self.grid_rows,
            self.actual_mines(),
        ) else {
            return;
        };
        let target = d.index();
        self.cursor_r = target / self.grid_cols;
        self.cursor_c = target % self.grid_cols;
        match d {
            Deduction::Reveal(i) => {
                self.reveal_cell(i);
            }
            Deduction::Flag(i) => {
                self.toggle_flag(i);
            }
        }
    }

    /// Handle direct canvas tap inside `(640x360)` arena coordinates.
    pub fn handle_canvas_tap(&mut self, arena_x: f64, arena_y: f64) -> bool {
        if !arena_x.is_finite() || !arena_y.is_finite() {
            return false;
        }
        let (ox, oy, cell) = self.board_layout();
        let gx = ((arena_x - ox) / cell).floor() as isize;
        let gy = ((arena_y - oy) / cell).floor() as isize;
        if gx < 0 || gy < 0 || gx >= self.grid_cols as isize || gy >= self.grid_rows as isize {
            return false;
        }
        self.cursor_r = gy as usize;
        self.cursor_c = gx as usize;
        let idx = self.cursor_idx();
        if self.cells[idx].revealed {
            self.chord_or_step_solver(idx);
        } else {
            self.reveal_cell(idx);
        }
        true
    }

    fn move_cursor(&mut self, input: InputState) {
        if input.was_pressed(Key::Up) && self.cursor_r > 0 {
            self.cursor_r -= 1;
        }
        if input.was_pressed(Key::Down) && self.cursor_r + 1 < self.grid_rows {
            self.cursor_r += 1;
        }
        if input.was_pressed(Key::Left) && self.cursor_c > 0 {
            self.cursor_c -= 1;
        }
        if input.was_pressed(Key::Right) && self.cursor_c + 1 < self.grid_cols {
            self.cursor_c += 1;
        }
    }

    fn step_human(&mut self, input: InputState) {
        self.move_cursor(input);
        let idx = self.cursor_idx();
        if input.was_pressed(Key::Flag) {
            self.toggle_flag(idx);
        } else if input.was_pressed(Key::Action) {
            if self.cells[idx].revealed {
                self.chord_or_step_solver(idx);
            } else {
                self.reveal_cell(idx);
            }
        }
    }

    fn step_ai(&mut self, dt: f64) {
        if !self.invariant_ok() {
            return;
        }
        let rate = clamp_f64_or(self.params.ai_hz, MIN_AI_HZ, MAX_AI_HZ, 5.0);
        self.ai_accum += dt * rate;
        if self.ai_accum < 1.0 {
            return;
        }
        self.ai_accum -= 1.0;
        self.execute_solver_step();
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.pulse_phase = (self.pulse_phase + dt * 3.2) % core::f64::consts::TAU;
        let total = self.cell_count();
        for f in &mut self.flash[..total] {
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
        if !(MIN_COLS..=MAX_COLS).contains(&p.cols) {
            return Err(format!("cols={} out of [{MIN_COLS}, {MAX_COLS}]", p.cols));
        }
        if !(MIN_ROWS..=MAX_ROWS).contains(&p.rows) {
            return Err(format!("rows={} out of [{MIN_ROWS}, {MAX_ROWS}]", p.rows));
        }
        let max_m = max_mines_for(p.cols, p.rows);
        if !(MIN_MINES..=max_m).contains(&p.mine_count) {
            return Err(format!(
                "mine_count={} out of [{MIN_MINES}, {max_m}]",
                p.mine_count
            ));
        }
        if p.clue_offset != 0 {
            return Err(format!(
                "clue_offset={} != 0 breaks clue consistency",
                p.clue_offset
            ));
        }
        check_param_range("ai_hz", p.ai_hz, MIN_AI_HZ, MAX_AI_HZ)
    }

    fn board_contract_error(&self) -> Result<(), String> {
        let actual = self.actual_mines();
        if actual != self.params.mine_count {
            return Err(format!(
                "mine count={actual} != target mine_count={}",
                self.params.mine_count
            ));
        }
        let mismatches = self.clue_mismatch_count();
        if mismatches > 0 {
            return Err(format!("{mismatches} adjacency clue mismatch(es)"));
        }
        if !self.solvable_from_start {
            return Err("board requires guessing (zero-guess solver stalled)".into());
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
                "OK: mines={}=={} clues=exact zero_guess=1",
                self.actual_mines(),
                self.params.mine_count
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "MINES {}/{} | SAFE {}/{} | WINS {} | {mode}",
            self.flag_count(),
            self.actual_mines(),
            self.revealed_safe_count(),
            self.total_safe_count(),
            self.wins
        )
    }
}

fn project_params(params: &mut MinesweeperParams) {
    params.cols = params.cols.clamp(MIN_COLS, MAX_COLS);
    params.rows = params.rows.clamp(MIN_ROWS, MAX_ROWS);
    let max_m = max_mines_for(params.cols, params.rows);
    params.mine_count = params.mine_count.clamp(MIN_MINES, max_m);
    params.clue_offset = 0;
    params.ai_hz = clamp_f64_or(params.ai_hz, MIN_AI_HZ, MAX_AI_HZ, 5.00);
}

/// Project Minesweeper parameters and board state onto the conservative zero-guess manifold.
pub fn project_and_recover(params: &mut MinesweeperParams, game: &mut MinesweeperGame) {
    project_params(params);
    game.params = *params;
    let dims_match =
        game.grid_cols == params.cols as usize && game.grid_rows == params.rows as usize;
    let mines_match = game.actual_mines() == params.mine_count;
    let needs_rebuild = !dims_match
        || !mines_match
        || !game.solvable_from_start
        || game.status == GameStatus::GameOver;
    if needs_rebuild {
        game.rebuild_board(game.seed);
    } else {
        compute_clues_into(&mut game.cells, game.grid_cols, game.grid_rows, 0);
        let total = game.cell_count();
        for c in &mut game.cells[..total] {
            c.flagged &= c.mine;
        }
        game.cursor_r = game.cursor_r.min(game.grid_rows - 1);
        game.cursor_c = game.cursor_c.min(game.grid_cols - 1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_board_generation_and_solver_sweep_work() {
        let p = MinesweeperParams::default();
        assert!(p.bounds_valid());
        let spec = p.to_spec();
        assert_eq!(MinesweeperParams::from_spec(&spec).unwrap(), p);
        assert!(MinesweeperParams::from_spec("unknown=1").is_err());
        assert!(MinesweeperParams::from_spec("cols=12").is_err());
        assert!(MinesweeperParams::from_spec(
            "cols=12.5\nrows=9\nmine_count=16\nclue_offset=0\nai_hz=5"
        )
        .is_err());

        // Verify zero-guess solvability across representative grid sizes & densities
        for (cols, rows) in [(6, 6), (8, 7), (10, 8), (12, 9), (14, 10)] {
            for mines in [MIN_MINES, max_mines_for(cols, rows)] {
                let g = MinesweeperGame::with_params(
                    8015,
                    MinesweeperParams {
                        cols,
                        rows,
                        mine_count: mines,
                        clue_offset: 0,
                        ai_hz: 5.0,
                    },
                );
                assert!(g.invariant_ok());
            }
        }

        // Verify AI mode solves the default 12x9 board completely with 0 guesses
        let mut game = MinesweeperGame::new(8015);
        assert!(game.invariant_text().starts_with("OK: mines=16==16"));
        for _ in 0..1600 {
            game.step(1.0 / 60.0, true, InputState::default());
            assert!(game.invariant_ok());
            if game.status == GameStatus::Victory {
                break;
            }
        }
        assert_eq!(game.status, GameStatus::Victory);
        assert_eq!(game.wins, 1);
        assert!(game.metric_text(true).contains("AI"));
        assert!(game.metric_text(false).contains("HUMAN"));
        game.reset(8015);
        assert_eq!(game.status, GameStatus::Playing);
        assert_eq!(game.wins, 1);
    }

    #[test]
    fn pairwise_and_global_deduction_rules_work() {
        // Construct a 1-2-1 horizontal wall where single-cell deduction stalls
        // Row 0: [safe(1), safe(2), safe(1)] (all revealed)
        // Row 1: [mine, safe, mine] (all hidden)
        let mut cells = [CellState::default(); MAX_CELLS];
        cells[0] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 1,
        };
        cells[1] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 2,
        };
        cells[2] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 1,
        };
        cells[3] = CellState {
            mine: true,
            revealed: false,
            flagged: false,
            clue: 0,
        };
        cells[4] = CellState {
            mine: false,
            revealed: false,
            flagged: false,
            clue: 0,
        };
        cells[5] = CellState {
            mine: true,
            revealed: false,
            flagged: false,
            clue: 0,
        };
        // Pair (0, 1): rem_1 - rem_0 = 1 == |U(1)\U(0)| = |{5}| -> cell 5 is Mine!
        let d1 = find_next_deduction(&cells, 3, 2, 2);
        assert_eq!(d1, Some(Deduction::Flag(5)));

        // Symmetric direction: clue order [2, 1] -> negative diff reveals/flags right cell
        cells[0].clue = 2;
        cells[1].clue = 1;
        cells[2].clue = 0;
        cells[2].revealed = false;
        cells[3].mine = true;
        cells[4].mine = true;
        cells[5].mine = false;
        // Wait: U(0) = {3, 4}, U(1) = {3, 4, 5}, rem_0 = 2, rem_1 = 1 -> U(1)\U(0) = {5} safe!
        // Here -diff = rem_0 - rem_1 = 1 != |only_a|=0, diff = -1 == |only_b|=1? No, check subset safe!
        // Pair (1, 0): u=1, v=0 -> diff = rem_0 - rem_1 = 1, only_a={5}, only_b={} -> -diff = -1;
        // Wait: for u=0 (rem=2, U={3,4}) vs v=1 (rem=1, U={3,4,5}): rem_0 - rem_1 = 1 > 0, only_b={5}.
        // When U(u) \ U(v) has 1 extra mine (rem_u - rem_v == |only_u|):
        cells[0].clue = 1;
        cells[1].clue = 2;
        cells[2] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 1,
        };
        let d2 = pair_deduction_step(&cells, 1, 0, 3, 2);
        assert_eq!(d2, Some(Deduction::Flag(5)));

        // Subset safe rule: rem_a == rem_b and U(a) subset U(b) -> U(b)\U(a) all safe
        let mut sub = [CellState::default(); MAX_CELLS];
        sub[0] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 1,
        };
        sub[1] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 1,
        };
        // U(0)={3,4}, U(1)={3,4,5}, rem=1==1 -> only_b={5} SAFE!
        sub[2].revealed = true;
        sub[2].clue = 0;
        sub[2].flagged = false;
        assert_eq!(
            pair_deduction_step(&sub, 0, 1, 3, 2),
            Some(Deduction::Reveal(5))
        );
        assert_eq!(
            pair_deduction_step(&sub, 1, 0, 3, 2),
            Some(Deduction::Reveal(5))
        );

        // Global deduction when 0 mines left or all unrevealed are mines
        let mut glob = [CellState::default(); MAX_CELLS];
        glob[0] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 1,
        };
        glob[1] = CellState {
            mine: true,
            revealed: false,
            flagged: true,
            clue: 0,
        };
        glob[2] = CellState {
            mine: false,
            revealed: false,
            flagged: false,
            clue: 0,
        };
        assert_eq!(
            find_next_deduction(&glob, 3, 1, 1),
            Some(Deduction::Reveal(2))
        );
        let mut all_mines = [CellState::default(); MAX_CELLS];
        assert_eq!(
            find_next_deduction(&all_mines, 3, 1, 3),
            Some(Deduction::Flag(0))
        );
        all_mines[0].mine = true;
        assert!(!apply_sim_deduction(
            &mut all_mines,
            Deduction::Reveal(0),
            3,
            1
        ));
        all_mines[0].revealed = true;
        flood_reveal_slice(&mut all_mines, 0, 3, 1);
        let mut unsolvable = [CellState::default(); MAX_CELLS];
        unsolvable[0] = CellState {
            mine: true,
            revealed: false,
            flagged: false,
            clue: 0,
        };
        unsolvable[1] = CellState {
            mine: false,
            revealed: false,
            flagged: false,
            clue: 1,
        };
        unsolvable[2] = CellState {
            mine: false,
            revealed: false,
            flagged: false,
            clue: 0,
        };
        assert!(!is_zero_guess_solvable_raw(&unsolvable, 3, 1, 1));
        let mut false_clue = [CellState::default(); MAX_CELLS];
        false_clue[0] = CellState {
            mine: false,
            revealed: true,
            flagged: false,
            clue: 0,
        };
        false_clue[1] = CellState {
            mine: true,
            revealed: false,
            flagged: false,
            clue: 0,
        };
        assert!(!is_zero_guess_solvable_raw(&false_clue, 3, 1, 1));

        // Fallback layered board still produces exact mines & clues
        let mut fb = [CellState::default(); MAX_CELLS];
        build_layered_fallback(6, 6, 6, &mut fb);
        assert_eq!(fb[..36].iter().filter(|c| c.mine).count(), 6);
        let mut fb_g = MinesweeperGame::new(8015);
        fb_g.rebuild_board_with_budget(8015, 0);
        assert_eq!(fb_g.actual_mines(), 16);
    }

    #[test]
    fn human_keys_flag_cap_and_canvas_tap_work() {
        let mut game = MinesweeperGame::new(8015);
        let mut inp = InputState::default();
        for k in [
            Key::Up,
            Key::Left,
            Key::Down,
            Key::Right,
            Key::Flag,
            Key::Action,
        ] {
            inp.set_key(k, true);
            game.step(0.016, false, inp);
            inp.consume_edges();
            inp.set_key(k, false);
        }
        game.step(f64::NAN, true, InputState::default());

        let unrev = (0..game.cell_count())
            .find(|&i| !game.cells[i].revealed && !game.cells[i].mine)
            .unwrap();
        assert!(game.toggle_flag(unrev));
        assert!(game.cells[unrev].flagged);
        assert!(game.toggle_flag(unrev));
        assert!(!game.cells[unrev].flagged);
        assert!(game.reveal_cell(unrev));
        assert!(!game.reveal_cell(unrev));
        assert!(!game.toggle_flag(unrev));

        let mut flag_g = MinesweeperGame::new(8015);
        let mut flagged_list = Vec::new();
        for i in 0..flag_g.cell_count() {
            if flag_g.toggle_flag(i) {
                flagged_list.push(i);
            }
        }
        assert_eq!(flagged_list.len() as u32, flag_g.actual_mines());
        let extra = (0..flag_g.cell_count())
            .find(|&i| !flag_g.cells[i].revealed && !flag_g.cells[i].flagged)
            .unwrap();
        assert!(!flag_g.toggle_flag(extra));

        let (ox, oy, cell) = flag_g.board_layout();
        let unrev2 = (0..flag_g.cell_count())
            .find(|&i| {
                !flag_g.cells[i].revealed && !flag_g.cells[i].mine && !flag_g.cells[i].flagged
            })
            .unwrap();
        let ur = unrev2 / flag_g.grid_cols;
        let uc = unrev2 % flag_g.grid_cols;
        assert!(!flag_g.handle_canvas_tap(f64::NAN, 100.0));
        assert!(!flag_g.handle_canvas_tap(2.0, 2.0));
        assert!(
            flag_g.handle_canvas_tap(ox + (uc as f64 + 0.5) * cell, oy + (ur as f64 + 0.5) * cell)
        );
        assert!(
            flag_g.handle_canvas_tap(ox + (uc as f64 + 0.5) * cell, oy + (ur as f64 + 0.5) * cell)
        );
    }

    #[test]
    fn human_chord_and_mine_gameover_work() {
        let mut h_g = MinesweeperGame::new(8015);
        let unrev3 = (0..h_g.cell_count())
            .find(|&i| !h_g.cells[i].revealed && !h_g.cells[i].mine)
            .unwrap();
        h_g.cursor_r = unrev3 / h_g.grid_cols;
        h_g.cursor_c = unrev3 % h_g.grid_cols;
        let mut act = InputState::default();
        act.set_key(Key::Action, true);
        h_g.step(0.016, false, act);
        assert!(h_g.cells[unrev3].revealed);
        h_g.params.ai_hz = f64::NAN;
        h_g.step(0.016, true, InputState::default());

        let mut stall_g = MinesweeperGame::new(8015);
        for c in &mut stall_g.cells {
            c.revealed = false;
            c.flagged = false;
        }
        stall_g.execute_solver_step();

        let mut chord_g = MinesweeperGame::new(8015);
        let clue_idx = (0..chord_g.cell_count())
            .find(|&i| {
                if !chord_g.cells[i].revealed || chord_g.cells[i].clue != 1 {
                    return false;
                }
                let (ns, l) = neighbor_indices(i, chord_g.grid_cols, chord_g.grid_rows);
                ns[..l]
                    .iter()
                    .filter(|&&n| !chord_g.cells[n].revealed)
                    .count()
                    >= 2
            })
            .unwrap();
        let (nbrs, len) = neighbor_indices(clue_idx, chord_g.grid_cols, chord_g.grid_rows);
        let mine_nbr = nbrs[..len]
            .iter()
            .copied()
            .find(|&n| chord_g.cells[n].mine)
            .unwrap();
        assert!(chord_g.toggle_flag(mine_nbr));
        chord_g.cursor_r = clue_idx / chord_g.grid_cols;
        chord_g.cursor_c = clue_idx % chord_g.grid_cols;
        chord_g.step(0.016, false, act);

        let mut game = MinesweeperGame::new(8015);
        let mine_idx = (0..game.cell_count())
            .find(|&i| game.cells[i].mine && !game.cells[i].flagged)
            .unwrap();
        assert!(game.reveal_cell(mine_idx));
        assert_eq!(game.status, GameStatus::GameOver);
        assert!(!game.reveal_cell(0));
        assert!(!game.toggle_flag(0));
    }

    #[test]
    fn params_falsification_and_manifold_recovery_work() {
        let mut g2 = MinesweeperGame::new(8015);
        g2.apply_params(MinesweeperParams {
            cols: 2,
            ..MinesweeperParams::default()
        });
        assert!(g2.invariant_text().contains("cols=2"));

        g2.apply_params(MinesweeperParams {
            rows: 2,
            ..MinesweeperParams::default()
        });
        assert!(g2.invariant_text().contains("rows=2"));

        g2.apply_params(MinesweeperParams {
            mine_count: 99,
            ..MinesweeperParams::default()
        });
        assert!(g2.invariant_text().contains("mine_count=99"));

        g2.apply_params(MinesweeperParams {
            clue_offset: 1,
            ..MinesweeperParams::default()
        });
        assert!(g2.invariant_text().contains("clue_offset=1"));

        g2.apply_params(MinesweeperParams {
            ai_hz: 30.0,
            ..MinesweeperParams::default()
        });
        assert!(g2.invariant_text().contains("ai_hz=30.00"));

        let p_ok = MinesweeperParams::default();
        g2.apply_params(p_ok);
        g2.cells[0].mine = !g2.cells[0].mine;
        assert!(g2.invariant_text().contains("mine count="));
        g2.cells[0].mine = !g2.cells[0].mine;
        g2.cells[0].clue = 9;
        assert!(g2.invariant_text().contains("clue mismatch"));
        g2.apply_params(p_ok);
        assert!(g2.invariant_ok());

        g2.solvable_from_start = false;
        assert!(g2.invariant_text().contains("guessing"));

        let mut bad = MinesweeperParams {
            cols: 20,
            rows: 2,
            mine_count: 200,
            clue_offset: -2,
            ai_hz: f64::NAN,
        };
        project_and_recover(&mut bad, &mut g2);
        assert!(g2.invariant_ok());
        assert_eq!(bad.clue_offset, 0);

        let mut g3 = MinesweeperGame::new(8015);
        let mut p_fix = MinesweeperParams {
            clue_offset: 1,
            ..MinesweeperParams::default()
        };
        g3.apply_params(p_fix);
        assert!(!g3.invariant_ok());
        project_and_recover(&mut p_fix, &mut g3);
        assert!(g3.invariant_ok());

        g2.apply_params(MinesweeperParams {
            cols: 10,
            rows: 8,
            mine_count: 14,
            clue_offset: 0,
            ai_hz: 5.0,
        });
        assert!(g2.invariant_ok());
    }

    #[test]
    fn neon_adversarial_edge_cases_and_sparse_init_work() {
        // Finding #2: sparse valid boards that flood-reveal all safe cells on init reach Victory
        for (cols, rows, mine_count) in [(9, 9, 4), (9, 10, 4), (14, 6, 4), (14, 9, 4)] {
            let g = MinesweeperGame::with_params(
                8015,
                MinesweeperParams {
                    cols,
                    rows,
                    mine_count,
                    clue_offset: 0,
                    ai_hz: 5.0,
                },
            );
            assert!(g.invariant_ok());
            assert_eq!(g.revealed_safe_count(), g.total_safe_count());
            assert_eq!(g.status, GameStatus::Victory);
        }

        // Finding #4: extreme clue_offset avoids overflow and clamps cleanly
        let mut g_ext = MinesweeperGame::new(8015);
        g_ext.apply_params(MinesweeperParams {
            clue_offset: i32::MAX,
            ..MinesweeperParams::default()
        });
        assert!(g_ext.cells[..g_ext.cell_count()]
            .iter()
            .all(|c| c.clue == 99));
        g_ext.apply_params(MinesweeperParams {
            clue_offset: i32::MIN,
            ..MinesweeperParams::default()
        });
        assert!(g_ext.cells[..g_ext.cell_count()]
            .iter()
            .all(|c| c.clue == -9));

        // Finding #3: AI freezes when falsified, and project_and_recover strips misplaced flags
        let mut g_rec = MinesweeperGame::new(8015);
        let mut p_bad = MinesweeperParams {
            clue_offset: 1,
            ..MinesweeperParams::default()
        };
        g_rec.apply_params(p_bad);
        assert!(!g_rec.invariant_ok());
        for _ in 0..40 {
            g_rec.step(0.05, true, InputState::default());
        }
        assert_eq!(g_rec.flag_count(), 0);
        let safe_idx = (0..g_rec.cell_count())
            .find(|&i| !g_rec.cells[i].revealed && !g_rec.cells[i].mine)
            .unwrap();
        assert!(g_rec.toggle_flag(safe_idx));
        project_and_recover(&mut p_bad, &mut g_rec);
        assert!(!g_rec.cells[safe_idx].flagged);
        assert!(g_rec.invariant_ok());
        for _ in 0..1600 {
            g_rec.step(1.0 / 60.0, true, InputState::default());
            if g_rec.status != GameStatus::Playing {
                break;
            }
        }
        assert_eq!(g_rec.status, GameStatus::Victory);
    }
}

#[cfg(test)]
mod bounds_and_projection_limit_pins_833 {
    use super::*;

    fn valid(cols: u32, rows: u32, mine_count: u32, clue_offset: i32, ai_hz: f64) -> bool {
        MinesweeperParams {
            cols,
            rows,
            mine_count,
            clue_offset,
            ai_hz,
        }
        .bounds_valid()
    }

    #[test]
    fn bounds_valid_pins_grid_mine_clue_and_ai_hz_edges() {
        assert!(valid(12, 9, 16, 0, 5.0));
        // cols 6..=14; max_mines_for(14, 9) = 126 / 5 = 25
        assert!(valid(14, 9, 16, 0, 5.0));
        assert!(!valid(15, 9, 16, 0, 5.0));
        assert!(valid(14, 9, 25, 0, 5.0));
        assert!(!valid(14, 9, 26, 0, 5.0));
        // min mines 4 at cols 6 (the mine max at cols 6 is pinned below)
        assert!(valid(6, 9, 4, 0, 5.0));
        assert!(!valid(5, 9, 4, 0, 5.0));
        // max_mines_for(6, 9) = 54 / 5 = 10
        assert!(valid(6, 9, 10, 0, 5.0));
        assert!(!valid(6, 9, 11, 0, 5.0));
        // rows 6..=10; max_mines_for(12, 10) = 120 / 5 = 24
        assert!(valid(12, 10, 16, 0, 5.0));
        assert!(!valid(12, 11, 16, 0, 5.0));
        assert!(valid(12, 10, 24, 0, 5.0));
        assert!(!valid(12, 10, 25, 0, 5.0));
        // rows 6: max_mines_for(12, 6) = 72 / 5 = 14
        assert!(valid(12, 6, 4, 0, 5.0));
        assert!(!valid(12, 5, 4, 0, 5.0));
        assert!(valid(12, 6, 14, 0, 5.0));
        assert!(!valid(12, 6, 15, 0, 5.0));
        // mines 4..=max_mines_for(12, 9) = 108 / 5 = 21
        assert!(valid(12, 9, 21, 0, 5.0));
        assert!(!valid(12, 9, 22, 0, 5.0));
        assert!(valid(12, 9, 4, 0, 5.0));
        assert!(!valid(12, 9, 3, 0, 5.0));
        // clue_offset must be exactly 0
        assert!(!valid(12, 9, 16, 1, 5.0));
        assert!(!valid(12, 9, 16, -1, 5.0));
        // ai_hz 1.0..=12.0, inclusive at both ends
        assert!(valid(12, 9, 16, 0, 1.0));
        assert!(!valid(12, 9, 16, 0, 0.99));
        assert!(!valid(12, 9, 16, 0, 0.95));
        assert!(valid(12, 9, 16, 0, 12.0));
        assert!(!valid(12, 9, 16, 0, 12.01));
        assert!(!valid(12, 9, 16, 0, 12.6));
    }

    #[test]
    fn project_params_clamps_grid_mines_and_ai_hz_and_resets_clue_offset() {
        let mut high = MinesweeperParams {
            cols: 20,
            rows: 2,
            mine_count: 200,
            clue_offset: 3,
            ai_hz: 12.6,
        };
        project_params(&mut high);
        assert_eq!(high.cols, 14);
        assert_eq!(high.rows, 6);
        // max_mines_for(14, 6) = 84 / 5 = 16
        assert_eq!(high.mine_count, 16);
        assert_eq!(high.clue_offset, 0);
        assert!((high.ai_hz - 12.0).abs() < 1e-9);

        let mut low = MinesweeperParams {
            cols: 5,
            rows: 11,
            mine_count: 3,
            clue_offset: 0,
            ai_hz: 0.5,
        };
        project_params(&mut low);
        assert_eq!(low.cols, 6);
        assert_eq!(low.rows, 10);
        // max_mines_for(6, 10) = 60 / 5 = 12; 3 mines raised to MIN_MINES 4
        assert_eq!(low.mine_count, 4);
        assert!((low.ai_hz - 1.0).abs() < 1e-9);
    }
}
