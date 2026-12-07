//! Tower Defense Pathing (`game-tower-defense-2d-v1`): BFS graph connectivity + DPS/gold budget conservation.

use crate::common::{
    check_param_range, clamp_f64_or, f64_to_u32_exact, fmt_fixed2, parse_f64_decimal,
    parse_kv_pairs, GameStatus, InputState, Key, Rng,
};

pub const GRID_COLS: usize = 10;
pub const GRID_ROWS: usize = 6;
pub const CELL_COUNT: usize = GRID_COLS * GRID_ROWS;
pub const SPAWN_IDX: usize = 2 * GRID_COLS;
pub const EXIT_IDX: usize = 3 * GRID_COLS + (GRID_COLS - 1);

pub const TD_BOARD_X: f64 = 24.0;
pub const TD_BOARD_Y: f64 = 42.0;
pub const TD_CELL_PX: f64 = 40.0;
pub const TD_BOARD_W: f64 = (GRID_COLS as f64) * TD_CELL_PX;
pub const TD_BOARD_H: f64 = (GRID_ROWS as f64) * TD_CELL_PX;

pub const MIN_TOWER_DPS: f64 = 4.00;
pub const MAX_TOWER_DPS: f64 = 30.00;
pub const MIN_DPS_BUDGET: f64 = 16.00;
pub const MAX_DPS_BUDGET: f64 = 120.00;
pub const MIN_TOWER_COST: u32 = 15;
pub const MAX_TOWER_COST: u32 = 60;
pub const MIN_AI_HZ: f64 = 1.00;
pub const MAX_AI_HZ: f64 = 10.00;
pub const INITIAL_GOLD: u32 = 140;
pub const MAX_TOWER_LVL: u8 = 3;
pub const TOWER_RANGE_CELLS: f64 = 2.35;

const ROCK_CELLS: [usize; 4] = [
    GRID_COLS + 3,
    4 * GRID_COLS + 3,
    GRID_COLS + 6,
    4 * GRID_COLS + 6,
];
const STARTER_TOWERS: [usize; 2] = [2 * GRID_COLS + 3, 3 * GRID_COLS + 6];
const BARRIER_CELLS: [usize; 3] = [2 * GRID_COLS + 9, 3 * GRID_COLS + 8, 4 * GRID_COLS + 9];
const AI_CANDIDATES: [usize; 6] = [
    2 * GRID_COLS + 5,
    3 * GRID_COLS + 4,
    2 * GRID_COLS + 7,
    GRID_COLS + 5,
    4 * GRID_COLS + 4,
    3 * GRID_COLS + 2,
];

/// Editable parameters for Tower Defense Pathing (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TowerDefenseParams {
    pub tower_dps: f64,
    pub max_dps_budget: f64,
    pub tower_cost: u32,
    pub block_exit: u32,
    pub ai_hz: f64,
}

impl Default for TowerDefenseParams {
    fn default() -> Self {
        Self {
            tower_dps: 12.00,
            max_dps_budget: 72.00,
            tower_cost: 25,
            block_exit: 0,
            ai_hz: 4.00,
        }
    }
}

impl TowerDefenseParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "tower_dps={}\nmax_dps_budget={}\ntower_cost={}\nblock_exit={}\nai_hz={}",
            fmt_fixed2(self.tower_dps),
            fmt_fixed2(self.max_dps_budget),
            self.tower_cost,
            self.block_exit,
            fmt_fixed2(self.ai_hz),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = [
            "tower_dps",
            "max_dps_budget",
            "tower_cost",
            "block_exit",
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
            tower_dps: slots[0].ok_or("missing/invalid tower_dps")?,
            max_dps_budget: slots[1].ok_or("missing/invalid max_dps_budget")?,
            tower_cost: slots[2]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid tower_cost")?,
            block_exit: slots[3]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid block_exit")?,
            ai_hz: slots[4].ok_or("missing/invalid ai_hz")?,
        })
    }
}

/// Grid tile occupancy.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Empty,
    Rock,
    Barrier,
    Tower(u8),
}

/// Creep traversing the verified BFS path.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Enemy {
    pub path_pos: f64,
    pub hp: f64,
    pub max_hp: f64,
}

/// Center coordinates `(x, y)` in `640x360` arena space for grid cell `idx`.
pub fn cell_center(idx: usize) -> (f64, f64) {
    let c = (idx % GRID_COLS) as f64;
    let r = (idx / GRID_COLS) as f64;
    (
        TD_BOARD_X + (c + 0.5) * TD_CELL_PX,
        TD_BOARD_Y + (r + 0.5) * TD_CELL_PX,
    )
}

fn push_neighbor(
    idx: usize,
    dr: isize,
    dc: isize,
    cells: &[CellKind; CELL_COUNT],
    parent: &mut [Option<usize>; CELL_COUNT],
    queue: &mut [usize; CELL_COUNT],
    tail: &mut usize,
) -> bool {
    let nr = (idx / GRID_COLS) as isize + dr;
    let nc = (idx % GRID_COLS) as isize + dc;
    if nr < 0 || nr >= GRID_ROWS as isize || nc < 0 || nc >= GRID_COLS as isize {
        return false;
    }
    let next = (nr as usize) * GRID_COLS + (nc as usize);
    if parent[next].is_some() || cells[next] != CellKind::Empty {
        return false;
    }
    parent[next] = Some(idx);
    queue[*tail] = next;
    *tail += 1;
    next == EXIT_IDX
}

/// Compute 4-neighbor BFS shortest path from `SPAWN_IDX` to `EXIT_IDX`.
pub fn bfs_shortest_path(cells: &[CellKind; CELL_COUNT]) -> Option<Vec<usize>> {
    if cells[SPAWN_IDX] != CellKind::Empty || cells[EXIT_IDX] != CellKind::Empty {
        return None;
    }
    let mut parent = [None; CELL_COUNT];
    let mut queue = [0usize; CELL_COUNT];
    let (mut head, mut tail) = (0usize, 1usize);
    parent[SPAWN_IDX] = Some(SPAWN_IDX);
    queue[0] = SPAWN_IDX;
    let mut reached = false;
    while head < tail && !reached {
        let cur = queue[head];
        head += 1;
        for (dr, dc) in [(0, 1), (1, 0), (-1, 0), (0, -1)] {
            if push_neighbor(cur, dr, dc, cells, &mut parent, &mut queue, &mut tail) {
                reached = true;
                break;
            }
        }
    }
    if !reached {
        return None;
    }
    let mut rev = Vec::new();
    let mut cur = EXIT_IDX;
    rev.push(cur);
    while cur != SPAWN_IDX {
        cur = parent[cur]?;
        rev.push(cur);
    }
    rev.reverse();
    Some(rev)
}

/// Pure-Rust Tower Defense Pathing state & budget verifier.
#[derive(Clone, Debug)]
pub struct TowerDefenseGame {
    pub params: TowerDefenseParams,
    pub cells: [CellKind; CELL_COUNT],
    pub paid: [u32; CELL_COUNT],
    pub flash: [f64; CELL_COUNT],
    pub build_order: Vec<usize>,
    pub path: Vec<usize>,
    pub enemies: Vec<Enemy>,
    pub beams: Vec<(f64, f64, f64, f64)>,
    pub initial_gold: u32,
    pub earned_gold: u32,
    pub spent_gold: u32,
    pub gold: u32,
    pub cursor_c: usize,
    pub cursor_r: usize,
    pub wave: u32,
    pub kills: u32,
    pub lives: u32,
    pub score: u32,
    pub blocked_rejects: u32,
    pub spawn_timer: f64,
    pub ai_accum: f64,
    pub pulse_phase: f64,
    pub status: GameStatus,
    pub steps: u64,
    rng: Rng,
}

impl TowerDefenseGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, TowerDefenseParams::default())
    }

    pub fn with_params(seed: u64, params: TowerDefenseParams) -> Self {
        let mut game = Self {
            params,
            cells: [CellKind::Empty; CELL_COUNT],
            paid: [0; CELL_COUNT],
            flash: [0.0; CELL_COUNT],
            build_order: Vec::new(),
            path: Vec::new(),
            enemies: Vec::new(),
            beams: Vec::new(),
            initial_gold: INITIAL_GOLD,
            earned_gold: 0,
            spent_gold: 0,
            gold: INITIAL_GOLD,
            cursor_c: 4,
            cursor_r: 2,
            wave: 1,
            kills: 0,
            lives: 10,
            score: 0,
            blocked_rejects: 0,
            spawn_timer: 0.25,
            ai_accum: 0.0,
            pulse_phase: 0.0,
            status: GameStatus::Playing,
            steps: 0,
            rng: Rng::new(seed),
        };
        game.setup_arena();
        game
    }

    fn setup_arena(&mut self) {
        self.cells = [CellKind::Empty; CELL_COUNT];
        self.paid = [0; CELL_COUNT];
        self.build_order.clear();
        for &r in &ROCK_CELLS {
            self.cells[r] = CellKind::Rock;
        }
        let starter_cost = self.params.tower_cost.clamp(MIN_TOWER_COST, MAX_TOWER_COST);
        for &idx in &STARTER_TOWERS {
            self.cells[idx] = CellKind::Tower(1);
            self.paid[idx] = starter_cost;
            self.build_order.push(idx);
            self.spent_gold += starter_cost;
        }
        self.gold = self.initial_gold.saturating_sub(self.spent_gold);
        self.apply_barrier_flag();
        self.refresh_path();
        self.spawn_enemy();
    }

    pub fn reset(&mut self, seed: u64) {
        let params = self.params;
        *self = Self::with_params(seed, params);
    }

    fn apply_barrier_flag(&mut self) {
        for &idx in &BARRIER_CELLS {
            if self.params.block_exit != 0 {
                if self.cells[idx] == CellKind::Empty {
                    self.cells[idx] = CellKind::Barrier;
                }
            } else if self.cells[idx] == CellKind::Barrier {
                self.cells[idx] = CellKind::Empty;
            }
        }
    }

    pub fn refresh_path(&mut self) {
        self.path = bfs_shortest_path(&self.cells).unwrap_or_default();
        if let Some(max_pos) = self.path.len().checked_sub(1) {
            let max_f = max_pos as f64;
            for e in &mut self.enemies {
                if !e.path_pos.is_finite() {
                    e.path_pos = 0.0;
                }
                e.path_pos = e.path_pos.max(0.0).min(max_f);
            }
        }
    }

    pub fn apply_params(&mut self, next: TowerDefenseParams) {
        self.params = next;
        self.apply_barrier_flag();
        self.refresh_path();
    }

    pub fn tower_levels(&self) -> u32 {
        self.cells
            .iter()
            .map(|c| match c {
                CellKind::Tower(lvl) => u32::from(*lvl),
                _ => 0,
            })
            .sum()
    }

    pub fn total_dps(&self) -> f64 {
        f64::from(self.tower_levels()) * self.params.tower_dps
    }

    pub fn gold_conserved(&self) -> bool {
        total_paid_sat(&self.paid) == self.spent_gold
            && self.gold.saturating_add(self.spent_gold)
                == self.initial_gold.saturating_add(self.earned_gold)
    }

    pub fn enemy_pos(&self, path_pos: f64) -> (f64, f64) {
        if self.path.is_empty() {
            return cell_center(SPAWN_IDX);
        }
        let max_i = self.path.len() - 1;
        let clamped = path_pos.max(0.0).min(max_i as f64);
        let i0 = (clamped.floor() as usize).min(max_i);
        let i1 = (i0 + 1).min(max_i);
        let t = clamped - (i0 as f64);
        let (x0, y0) = cell_center(self.path[i0]);
        let (x1, y1) = cell_center(self.path[i1]);
        (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t)
    }

    fn spawn_enemy(&mut self) {
        if self.path.len() < 2 || self.enemies.len() >= 8 {
            return;
        }
        let base_hp = 26.0 + f64::from(self.wave) * 8.0 + (self.rng.next_f64() * 4.0);
        self.enemies.push(Enemy {
            path_pos: 0.0,
            hp: base_hp,
            max_hp: base_hp,
        });
    }

    pub fn cursor_idx(&self) -> usize {
        self.cursor_r * GRID_COLS + self.cursor_c
    }

    pub fn place_tower_at(&mut self, idx: usize) -> bool {
        if self.status != GameStatus::Playing || idx >= CELL_COUNT {
            return false;
        }
        if idx == SPAWN_IDX || idx == EXIT_IDX || self.cells[idx] != CellKind::Empty {
            return false;
        }
        let cost = self.params.tower_cost;
        if self.gold < cost
            || self.total_dps() + self.params.tower_dps > self.params.max_dps_budget + 1e-6
        {
            return false;
        }
        let mut trial = self.cells;
        trial[idx] = CellKind::Tower(1);
        if bfs_shortest_path(&trial).is_none() {
            self.blocked_rejects = self.blocked_rejects.saturating_add(1);
            self.flash[idx] = 1.0;
            return false;
        }
        self.cells[idx] = CellKind::Tower(1);
        self.paid[idx] = cost;
        self.build_order.push(idx);
        self.gold -= cost;
        self.spent_gold += cost;
        self.flash[idx] = 1.0;
        self.refresh_path();
        true
    }

    pub fn upgrade_tower_at(&mut self, idx: usize) -> bool {
        if self.status != GameStatus::Playing || idx >= CELL_COUNT {
            return false;
        }
        let CellKind::Tower(lvl) = self.cells[idx] else {
            return false;
        };
        let cost = self.params.tower_cost;
        if lvl >= MAX_TOWER_LVL
            || self.gold < cost
            || self.total_dps() + self.params.tower_dps > self.params.max_dps_budget + 1e-6
        {
            return false;
        }
        self.cells[idx] = CellKind::Tower(lvl + 1);
        self.paid[idx] += cost;
        self.gold -= cost;
        self.spent_gold += cost;
        self.flash[idx] = 1.0;
        true
    }

    pub fn handle_canvas_tap(&mut self, ax: f64, ay: f64) -> bool {
        let c = ((ax - TD_BOARD_X) / TD_CELL_PX).floor() as isize;
        let r = ((ay - TD_BOARD_Y) / TD_CELL_PX).floor() as isize;
        if c < 0 || c >= GRID_COLS as isize || r < 0 || r >= GRID_ROWS as isize {
            return false;
        }
        self.cursor_c = c as usize;
        self.cursor_r = r as usize;
        let idx = self.cursor_idx();
        if matches!(self.cells[idx], CellKind::Tower(_)) {
            self.upgrade_tower_at(idx);
        } else {
            self.place_tower_at(idx);
        }
        true
    }

    fn apply_human_input(&mut self, input: InputState) {
        if input.was_pressed(Key::Up) && self.cursor_r > 0 {
            self.cursor_r -= 1;
        }
        if input.was_pressed(Key::Down) && self.cursor_r + 1 < GRID_ROWS {
            self.cursor_r += 1;
        }
        if input.was_pressed(Key::Left) && self.cursor_c > 0 {
            self.cursor_c -= 1;
        }
        if input.was_pressed(Key::Right) && self.cursor_c + 1 < GRID_COLS {
            self.cursor_c += 1;
        }
        let idx = self.cursor_idx();
        if input.was_pressed(Key::Action) {
            self.place_tower_at(idx);
        }
        if input.was_pressed(Key::Upgrade) || input.was_pressed(Key::Flag) {
            self.upgrade_tower_at(idx);
        }
    }

    fn step_ai(&mut self, dt: f64) {
        let hz = clamp_f64_or(self.params.ai_hz, MIN_AI_HZ, MAX_AI_HZ, 4.0);
        self.ai_accum += dt * hz;
        if self.ai_accum < 1.0 {
            return;
        }
        self.ai_accum -= 1.0;
        for &idx in &AI_CANDIDATES {
            if self.place_tower_at(idx) {
                self.cursor_r = idx / GRID_COLS;
                self.cursor_c = idx % GRID_COLS;
                return;
            }
        }
        for &idx in &STARTER_TOWERS {
            if self.upgrade_tower_at(idx) {
                self.cursor_r = idx / GRID_COLS;
                self.cursor_c = idx % GRID_COLS;
                return;
            }
        }
    }

    fn fire_towers(&mut self, dt: f64) {
        self.beams.clear();
        if self.enemies.is_empty() || !self.params.tower_dps.is_finite() {
            return;
        }
        let dps_unit = self.params.tower_dps.max(0.0);
        let range_sq = TOWER_RANGE_CELLS * TOWER_RANGE_CELLS;
        for idx in 0..CELL_COUNT {
            let CellKind::Tower(lvl) = self.cells[idx] else {
                continue;
            };
            let (tx, ty) = cell_center(idx);
            if let Some(target_idx) = self.nearest_enemy_in_range(tx, ty, range_sq) {
                let dmg = f64::from(lvl) * dps_unit * dt;
                self.enemies[target_idx].hp -= dmg;
                let (ex, ey) = self.enemy_pos(self.enemies[target_idx].path_pos);
                self.beams.push((tx, ty, ex, ey));
            }
        }
    }

    fn nearest_enemy_in_range(&self, tx: f64, ty: f64, range_sq_cells: f64) -> Option<usize> {
        let mut best: Option<(usize, f64)> = None;
        for (i, e) in self.enemies.iter().enumerate() {
            let (ex, ey) = self.enemy_pos(e.path_pos);
            let dx = (ex - tx) / TD_CELL_PX;
            let dy = (ey - ty) / TD_CELL_PX;
            let d2 = dx * dx + dy * dy;
            if d2 <= range_sq_cells && best.is_none_or(|(_, bd)| d2 < bd) {
                best = Some((i, d2));
            }
        }
        best.map(|(i, _)| i)
    }

    fn advance_enemies(&mut self, dt: f64) {
        let speed = 1.65 + f64::from(self.wave) * 0.12;
        let goal_pos = self.path.len().saturating_sub(1) as f64;
        let mut i = 0usize;
        while i < self.enemies.len() {
            if self.enemies[i].hp <= 0.0 {
                self.enemies.swap_remove(i);
                self.kills += 1;
                self.score += 10;
                self.gold += 10;
                self.earned_gold += 10;
                self.wave = 1 + (self.kills / 5);
                continue;
            }
            self.enemies[i].path_pos += speed * dt;
            if self.enemies[i].path_pos >= goal_pos && goal_pos > 0.0 {
                self.enemies.swap_remove(i);
                self.lives = self.lives.saturating_sub(1);
                if self.lives == 0 {
                    self.status = GameStatus::GameOver;
                }
                continue;
            }
            i += 1;
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        self.steps += 1;
        self.pulse_phase = (self.pulse_phase + dt * 3.0) % core::f64::consts::TAU;
        for f in &mut self.flash {
            *f = (*f - dt * 2.5).max(0.0);
        }
        if self.status != GameStatus::Playing || !self.invariant_ok() {
            return;
        }
        if ai_mode {
            self.step_ai(dt);
        } else {
            self.apply_human_input(input);
        }
        self.spawn_timer -= dt;
        if self.spawn_timer <= 0.0 {
            self.spawn_enemy();
            self.spawn_timer = (1.55 - f64::from(self.wave) * 0.08).max(0.65);
        }
        self.fire_towers(dt);
        self.advance_enemies(dt);
    }

    pub fn contract_error(&self) -> Result<(), String> {
        if self.path.len() < 2 || self.params.block_exit != 0 {
            return Err("path disconnected (spawn->exit blocked)".into());
        }
        let dps = self.total_dps();
        let max_b = self.params.max_dps_budget;
        if !dps.is_finite() || !max_b.is_finite() || dps > max_b + 1e-6 {
            return Err(format!(
                "total_dps={} > max_dps_budget={}",
                fmt_fixed2(dps),
                fmt_fixed2(max_b)
            ));
        }
        if !self.gold_conserved() {
            return Err("gold budget conservation violated".into());
        }
        check_param_range(
            "tower_dps",
            self.params.tower_dps,
            MIN_TOWER_DPS,
            MAX_TOWER_DPS,
        )?;
        check_param_range(
            "max_dps_budget",
            self.params.max_dps_budget,
            MIN_DPS_BUDGET,
            MAX_DPS_BUDGET,
        )?;
        if !(MIN_TOWER_COST..=MAX_TOWER_COST).contains(&self.params.tower_cost) {
            return Err(format!(
                "tower_cost={} out of [{MIN_TOWER_COST}, {MAX_TOWER_COST}]",
                self.params.tower_cost
            ));
        }
        check_param_range("ai_hz", self.params.ai_hz, MIN_AI_HZ, MAX_AI_HZ)
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: path={} dps={}/{} gold={}+{}={}",
                self.path.len(),
                fmt_fixed2(self.total_dps()),
                fmt_fixed2(self.params.max_dps_budget),
                self.gold,
                self.spent_gold,
                self.initial_gold + self.earned_gold
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | WAVE {} | KILLS {} | GOLD {} | {mode}",
            self.score, self.wave, self.kills, self.gold
        )
    }

    fn remove_newest_tower(&mut self) -> bool {
        while let Some(idx) = self.build_order.pop() {
            if matches!(self.cells[idx], CellKind::Tower(_)) {
                self.cells[idx] = CellKind::Empty;
                self.paid[idx] = 0;
                return true;
            }
        }
        for idx in (0..CELL_COUNT).rev() {
            if matches!(self.cells[idx], CellKind::Tower(_)) {
                self.cells[idx] = CellKind::Empty;
                self.paid[idx] = 0;
                return true;
            }
        }
        false
    }
}

fn clamp_tower_defense_params(params: &mut TowerDefenseParams) {
    params.block_exit = 0;
    params.tower_cost = params.tower_cost.clamp(MIN_TOWER_COST, MAX_TOWER_COST);
    params.max_dps_budget =
        clamp_f64_or(params.max_dps_budget, MIN_DPS_BUDGET, MAX_DPS_BUDGET, 72.00);
    params.tower_dps = clamp_f64_or(params.tower_dps, MIN_TOWER_DPS, MAX_TOWER_DPS, 12.00);
    params.ai_hz = clamp_f64_or(params.ai_hz, MIN_AI_HZ, MAX_AI_HZ, 4.00);
}

fn total_paid_sat(paid: &[u32; CELL_COUNT]) -> u32 {
    paid.iter().copied().fold(0u32, u32::saturating_add)
}

fn restore_connectivity(game: &mut TowerDefenseGame) {
    for (idx, c) in game.cells.iter_mut().enumerate() {
        if *c == CellKind::Barrier || (*c == CellKind::Rock && !ROCK_CELLS.contains(&idx)) {
            *c = CellKind::Empty;
        }
    }
    game.cells[SPAWN_IDX] = CellKind::Empty;
    game.cells[EXIT_IDX] = CellKind::Empty;
    for &r in &ROCK_CELLS {
        game.cells[r] = CellKind::Rock;
    }
    while bfs_shortest_path(&game.cells).is_none() && game.remove_newest_tower() {}
}

/// Project parameters and tower/gold state onto the verified connectivity & budget manifold.
pub fn project_and_recover(params: &mut TowerDefenseParams, game: &mut TowerDefenseGame) {
    clamp_tower_defense_params(params);
    restore_connectivity(game);

    let lvls = game.tower_levels();
    if lvls > 0 && f64::from(lvls) * params.tower_dps > params.max_dps_budget + 1e-6 {
        let cap = ((params.max_dps_budget / f64::from(lvls)) * 100.0).floor() / 100.0;
        params.tower_dps = cap.clamp(MIN_TOWER_DPS, MAX_TOWER_DPS);
    }
    while f64::from(game.tower_levels()) * params.tower_dps > params.max_dps_budget + 1e-6
        && game.remove_newest_tower()
    {}

    for idx in 0..CELL_COUNT {
        if !matches!(game.cells[idx], CellKind::Tower(_)) {
            game.paid[idx] = 0;
        }
    }
    let total_budget = game.initial_gold.saturating_add(game.earned_gold);
    while total_paid_sat(&game.paid) > total_budget && game.remove_newest_tower() {}
    game.spent_gold = total_paid_sat(&game.paid);
    game.gold = total_budget - game.spent_gold;
    game.params = *params;
    game.refresh_path();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_connectivity_and_budgets_work() {
        let p = TowerDefenseParams::default();
        let spec = p.to_spec();
        assert_eq!(TowerDefenseParams::from_spec(&spec).unwrap(), p);
        assert!(TowerDefenseParams::from_spec("unknown=1").is_err());
        assert!(TowerDefenseParams::from_spec("tower_dps=12.0").is_err());

        let mut g = TowerDefenseGame::new(8016);
        assert!(g.invariant_ok());
        assert!(g.invariant_text().starts_with("OK: path="));
        assert!(g.metric_text(true).ends_with("| AI"));
        assert!(g.metric_text(false).ends_with("| HUMAN"));
        assert!(g.path.len() >= 10);
        assert_eq!(g.enemy_pos(0.0), cell_center(SPAWN_IDX));

        for _ in 0..700 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok());
        }
        assert!(g.kills > 0);
        assert!(g.gold_conserved());

        g.gold += 900;
        g.initial_gold += 900;
        g.params.max_dps_budget = 120.0;
        for &c in &AI_CANDIDATES {
            let _ = g.place_tower_at(c);
        }
        for _ in 0..45 {
            g.step(0.05, true, InputState::default());
        }
        for _ in 0..10 {
            g.spawn_enemy();
        }
        g.build_order.push(0);
        assert!(g.remove_newest_tower());
        g.reset(8016);
        g.enemies.clear();
        g.fire_towers(0.016);
        assert_eq!(g.kills, 0);
        assert!(g.invariant_ok());
    }

    #[test]
    fn human_place_upgrade_blocking_tap_and_gameover_work() {
        let mut g = TowerDefenseGame::new(8016);
        let mut inp = InputState::default();
        inp.set_key(Key::Right, true);
        inp.set_key(Key::Down, true);
        inp.set_key(Key::Left, true);
        inp.set_key(Key::Up, true);
        inp.set_key(Key::Right, true);
        g.step(0.016, false, inp);
        let mut place = InputState::default();
        place.set_key(Key::Action, true);
        g.step(0.016, false, place);
        assert!(g.spent_gold >= 75);

        let mut upg = InputState::default();
        upg.set_key(Key::Upgrade, true);
        g.step(0.016, false, upg);
        assert_eq!(g.spent_gold, 100);
        assert_eq!(g.gold, 40);
        assert!(!g.place_tower_at(SPAWN_IDX));
        assert!(g.place_tower_at(2 * GRID_COLS + 6));
        assert!(!g.place_tower_at(2 * GRID_COLS + 7));
        assert!(!g.upgrade_tower_at(0));
        assert!(!g.upgrade_tower_at(STARTER_TOWERS[0]));

        // Max valid tower_cost=60 must preserve gold conservation across arena reset
        let mut g_max_cost = TowerDefenseGame::with_params(
            8016,
            TowerDefenseParams {
                tower_cost: MAX_TOWER_COST,
                ..TowerDefenseParams::default()
            },
        );
        g_max_cost.reset(8016);
        assert!(g_max_cost.invariant_ok());
        assert!(g_max_cost.gold_conserved());

        // Give gold + DPS headroom and test disconnecting path rejection across column 8
        g.gold = 300;
        g.initial_gold = 300 + g.spent_gold;
        g.params.tower_dps = 8.00;
        g.params.max_dps_budget = 120.0;
        assert!(g.place_tower_at(4 * GRID_COLS + 8));
        assert!(g.place_tower_at(5 * GRID_COLS + 8));
        let mut blocked = false;
        for r in 0..GRID_ROWS {
            if !g.place_tower_at(r * GRID_COLS + 8) && g.blocked_rejects > 0 {
                blocked = true;
            }
        }
        assert!(blocked);

        // Canvas tap tests
        assert!(!g.handle_canvas_tap(5.0, 5.0));
        let (tx, ty) = cell_center(STARTER_TOWERS[0]);
        assert!(g.handle_canvas_tap(tx, ty));
        let (ex, ey) = cell_center(2 * GRID_COLS + 1);
        assert!(g.handle_canvas_tap(ex, ey));

        // Enemy reaches exit -> lives reach 0 -> GameOver
        g.lives = 1;
        g.enemies = vec![Enemy {
            path_pos: (g.path.len() as f64) - 0.1,
            hp: 100.0,
            max_hp: 100.0,
        }];
        g.step(0.2, false, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);
        assert!(!g.place_tower_at(0));
        assert!(!g.upgrade_tower_at(STARTER_TOWERS[0]));
        g.step(0.016, false, InputState::default());
    }

    #[test]
    fn falsification_and_manifold_recovery_work() {
        let mut g = TowerDefenseGame::new(8016);
        let bad_block = TowerDefenseParams {
            block_exit: 1,
            ..TowerDefenseParams::default()
        };
        g.apply_params(bad_block);
        assert!(g.invariant_text().contains("path disconnected"));
        assert!(g.enemy_pos(0.0) == cell_center(SPAWN_IDX));
        g.step(0.016, false, InputState::default());

        let mut p_dps = TowerDefenseParams {
            tower_dps: 50.00,
            ..TowerDefenseParams::default()
        };
        g.apply_params(p_dps);
        assert!(g.invariant_text().contains("total_dps="));
        project_and_recover(&mut p_dps, &mut g);
        assert!(g.invariant_ok());
        assert!(p_dps.tower_dps <= MAX_TOWER_DPS);

        // Test gold tampering + manual walling + budget collapse (exceeds 16.00 even at MIN_TOWER_DPS=4.00)
        g.cells[SPAWN_IDX] = CellKind::Rock;
        assert!(bfs_shortest_path(&g.cells).is_none());
        g.cells[SPAWN_IDX] = CellKind::Empty;
        for &idx in &[
            2 * GRID_COLS + 1,
            3 * GRID_COLS,
            GRID_COLS + 1,
            4 * GRID_COLS + 1,
            5 * GRID_COLS + 1,
        ] {
            g.cells[idx] = CellKind::Tower(2);
            g.paid[idx] = 50;
            g.build_order.push(idx);
        }
        g.gold = 999;
        let mut p_tight = TowerDefenseParams {
            tower_dps: 30.00,
            max_dps_budget: 16.00,
            tower_cost: 5,
            block_exit: 1,
            ai_hz: 99.0,
        };
        g.apply_params(p_tight);
        project_and_recover(&mut p_tight, &mut g);
        assert!(g.invariant_ok());
        assert_eq!(p_tight.block_exit, 0);
        assert!(g.gold_conserved());

        // Exercise remaining error branches
        let mut p_rng = g.params;
        p_rng.tower_dps = 1.00;
        g.apply_params(p_rng);
        assert!(g.invariant_text().contains("tower_dps=1.00"));
        p_rng.tower_dps = 12.00;
        p_rng.max_dps_budget = 200.00;
        g.apply_params(p_rng);
        assert!(g.invariant_text().contains("max_dps_budget=200.00"));
        p_rng.max_dps_budget = 72.00;
        p_rng.tower_cost = 2;
        g.apply_params(p_rng);
        assert!(g.invariant_text().contains("tower_cost=2"));
        p_rng.tower_cost = 25;
        g.gold = 1;
        assert!(g.invariant_text().contains("gold budget"));
        project_and_recover(&mut p_rng, &mut g);

        g.enemies.push(Enemy {
            path_pos: f64::NAN,
            hp: 10.0,
            max_hp: 10.0,
        });
        g.refresh_path();
        assert!(g.enemies.last().unwrap().path_pos.is_finite());

        let mut g_empty = TowerDefenseGame::new(8016);
        g_empty.cells = [CellKind::Rock; CELL_COUNT];
        g_empty.build_order.clear();
        assert!(!g_empty.remove_newest_tower());
        restore_connectivity(&mut g_empty);
        assert!(bfs_shortest_path(&g_empty.cells).is_some());

        // Player tower on barrier cell must survive block_exit=1 -> 0 toggle without gold orphan
        let mut g_bar = TowerDefenseGame::new(8016);
        assert!(g_bar.place_tower_at(BARRIER_CELLS[0]));
        let mut p_bar = g_bar.params;
        p_bar.block_exit = 1;
        g_bar.apply_params(p_bar);
        assert!(!g_bar.invariant_ok());
        p_bar.block_exit = 0;
        g_bar.apply_params(p_bar);
        assert!(g_bar.invariant_ok());
        assert!(g_bar.gold_conserved());

        let mut g_scan = TowerDefenseGame::new(8016);
        g_scan.build_order.clear();
        assert!(g_scan.remove_newest_tower());

        let mut g_zero = TowerDefenseGame::new(8016);
        g_zero.cells[STARTER_TOWERS[0]] = CellKind::Empty;
        g_zero.cells[STARTER_TOWERS[1]] = CellKind::Empty;
        g_zero.build_order.clear();
        g_zero.paid = [0; CELL_COUNT];
        g_zero.paid[0] = 500;
        let mut p_empty = TowerDefenseParams::default();
        project_and_recover(&mut p_empty, &mut g_zero);
    }
}
