//! Pac-Maze Ghost AI (`game-pac-maze-v1`): BFS/A* shortest path, pellet conservation, and `APR1` `PolicyMlp` steering.

use std::collections::VecDeque;

use crate::apr::{PolicyMlp, B2_OFF, POLICY_WEIGHT_COUNT};
use crate::common::{fmt_fixed2, parse_f64_decimal, parse_kv_pairs, GameStatus, InputState, Key};

pub const COLS: usize = 19;
pub const ROWS: usize = 11;
pub const TILE_COUNT: usize = COLS * ROWS;
pub const PAC_SPAWN: (usize, usize) = (9, 7);
pub const GHOST_SPAWNS: [(usize, usize); 3] = [(8, 5), (9, 5), (10, 5)];
pub const GHOST_EXIT: (usize, usize) = (9, 3);
pub const INITIAL_PELLETS: usize = 101;
const PAC_SPEED: f64 = 6.0;
const FRIGHT_DURATION: f64 = 6.0;

const MAZE_ROWS: [&str; ROWS] = [
    "###################",
    "#o.......#.......o#",
    "#.##.###.#.###.##.#",
    "#.................#",
    "#.##.#.## ##.#.##.#",
    "#....#..GGG..#....#",
    "#.##.#.#####.#.##.#",
    "#........P........#",
    "#.##.###.#.###.##.#",
    "#o.......#.......o#",
    "###################",
];

const DIRS: [(i32, i32); 4] = [(0, -1), (0, 1), (-1, 0), (1, 0)];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Tile {
    Wall,
    Empty,
    Pellet,
    Power,
    GhostHouse,
}

impl Tile {
    pub fn is_walkable(self) -> bool {
        self != Self::Wall
    }

    pub fn has_pellet(self) -> bool {
        matches!(self, Self::Pellet | Self::Power)
    }
}

/// Editable parameters for Pac-Maze Ghost AI (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PacMazeParams {
    pub policy_w0: f64,
    pub policy_bias: f64,
    pub astar_weight: f64,
    pub ghost_speed: f64,
    pub lives: u32,
}

impl Default for PacMazeParams {
    fn default() -> Self {
        Self {
            policy_w0: 3.20,
            policy_bias: 0.25,
            astar_weight: 1.00,
            ghost_speed: 4.20,
            lives: 3,
        }
    }
}

impl PacMazeParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "policy_w0={}\npolicy_bias={}\nastar_weight={}\nghost_speed={}\nlives={}",
            fmt_fixed2(self.policy_w0),
            fmt_fixed2(self.policy_bias),
            fmt_fixed2(self.astar_weight),
            fmt_fixed2(self.ghost_speed),
            self.lives
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = [
            "policy_w0",
            "policy_bias",
            "astar_weight",
            "ghost_speed",
            "lives",
        ];
        let mut slots = [None; 5];
        for (k, v) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&name| name == k)
                .ok_or_else(|| format!("unknown key '{k}'"))?;
            slots[idx] = parse_f64_decimal(&v);
        }
        let lives = slots[4].and_then(|n| {
            (n.is_finite() && n >= 0.0 && (n - n.round()).abs() < 1e-9).then_some(n.round() as u32)
        });
        Ok(Self {
            policy_w0: slots[0].ok_or("missing/invalid policy_w0")?,
            policy_bias: slots[1].ok_or("missing/invalid policy_bias")?,
            astar_weight: slots[2].ok_or("missing/invalid astar_weight")?,
            ghost_speed: slots[3].ok_or("missing/invalid ghost_speed")?,
            lives: lives.ok_or("missing/invalid lives")?,
        })
    }
}

/// Deterministic `6 -> 8 tanh -> 4 sigmoid` `APR1` `PolicyMlp` ghost brain (`412 B`).
pub fn default_ghost_policy() -> PolicyMlp {
    PolicyMlp::from_layers(
        [
            [3.20, 0.0, 1.0, 0.0, 0.0, 0.0],
            [0.0, 3.20, 0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, -3.5, 0.0, 0.0],
            [0.0, 0.0, 0.0, 3.5, 0.0, 0.0],
            [0.0, 0.0, -3.5, 0.0, 0.0, 0.0],
            [0.0, 0.0, 3.5, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0, 3.0, 0.0],
            [0.0, 0.0, 0.0, 0.0, 0.0, 2.5],
        ],
        [0.0; 8],
        [
            [0.0, -0.8, 3.2, -2.0, 0.0, 0.0, -0.8, 0.3],
            [0.0, 0.8, -2.0, 3.2, 0.0, 0.0, -0.8, -0.3],
            [-0.8, 0.0, 0.0, 0.0, 3.2, -2.0, -0.8, 0.2],
            [0.8, 0.0, 0.0, 0.0, -2.0, 3.2, -0.8, -0.2],
        ],
        [0.25, 0.15, 0.15, 0.15],
    )
}

#[derive(Clone, Copy, Debug)]
pub struct Ghost {
    pub x: f64,
    pub y: f64,
    pub dir: (i32, i32),
    pub personality: f32,
}

impl Ghost {
    fn at_spawn(idx: usize) -> Self {
        let (sx, sy) = GHOST_SPAWNS[idx];
        let personality = match idx {
            0 => -1.0,
            1 => 0.4,
            _ => 1.0,
        };
        Self {
            x: sx as f64 + 0.5,
            y: sy as f64 + 0.5,
            dir: (0, -1),
            personality,
        }
    }
}

fn tile_idx(x: usize, y: usize) -> usize {
    y * COLS + x
}

fn decode_tile(ch: u8) -> Tile {
    match ch {
        b'#' => Tile::Wall,
        b'.' => Tile::Pellet,
        b'o' => Tile::Power,
        b'G' => Tile::GhostHouse,
        _ => Tile::Empty,
    }
}

fn build_maze() -> (Vec<Tile>, usize) {
    let mut grid = Vec::with_capacity(TILE_COUNT);
    let mut pellets = 0usize;
    for ch in MAZE_ROWS.iter().flat_map(|r| r.bytes()) {
        let t = decode_tile(ch);
        if t.has_pellet() {
            pellets += 1;
        }
        grid.push(t);
    }
    (grid, pellets)
}

fn pos_to_tile(x: f64, y: f64) -> (usize, usize) {
    let tx = (x.floor() as isize).clamp(0, COLS as isize - 1) as usize;
    let ty = (y.floor() as isize).clamp(0, ROWS as isize - 1) as usize;
    (tx, ty)
}

fn neighbor_tile(x: usize, y: usize, dir: (i32, i32)) -> Option<(usize, usize)> {
    let nx = x as isize + dir.0 as isize;
    let ny = y as isize + dir.1 as isize;
    ((0..COLS as isize).contains(&nx) && (0..ROWS as isize).contains(&ny))
        .then_some((nx as usize, ny as usize))
}

fn can_walk(grid: &[Tile], x: usize, y: usize, dir: (i32, i32)) -> bool {
    neighbor_tile(x, y, dir).is_some_and(|(nx, ny)| grid[tile_idx(nx, ny)].is_walkable())
}

fn bfs_distances(grid: &[Tile], start: (usize, usize)) -> [u16; TILE_COUNT] {
    let mut dist = [u16::MAX; TILE_COUNT];
    if !grid[tile_idx(start.0, start.1)].is_walkable() {
        return dist;
    }
    let mut q = VecDeque::new();
    dist[tile_idx(start.0, start.1)] = 0;
    q.push_back(start);
    while let Some((cx, cy)) = q.pop_front() {
        let next_d = dist[tile_idx(cx, cy)].saturating_add(1);
        for d in DIRS {
            let Some((nx, ny)) = neighbor_tile(cx, cy, d) else {
                continue;
            };
            let idx = tile_idx(nx, ny);
            if grid[idx].is_walkable() && dist[idx] == u16::MAX {
                dist[idx] = next_d;
                q.push_back((nx, ny));
            }
        }
    }
    dist
}

fn turn_at_center(
    grid: &[Tile],
    cx: usize,
    cy: usize,
    dir: &mut (i32, i32),
    desired: (i32, i32),
) -> bool {
    if desired != (0, 0) && can_walk(grid, cx, cy, desired) {
        *dir = desired;
        return true;
    }
    if can_walk(grid, cx, cy, *dir) {
        return true;
    }
    *dir = (0, 0);
    false
}

fn step_from_center(
    pos: &mut (f64, f64),
    dir: &mut (i32, i32),
    desired: (i32, i32),
    rem: f64,
    grid: &[Tile],
    (cx, cy, tx, ty): (usize, usize, f64, f64),
) -> bool {
    if !turn_at_center(grid, cx, cy, dir, desired) {
        *pos = (tx, ty);
        return true;
    }
    *pos = (tx + f64::from(dir.0) * rem, ty + f64::from(dir.1) * rem);
    true
}

fn try_start_dir(
    pos: &mut (f64, f64),
    dir: &mut (i32, i32),
    desired: (i32, i32),
    grid: &[Tile],
    (cx, cy, tx, ty): (usize, usize, f64, f64),
) -> bool {
    *pos = (tx, ty);
    if desired == (0, 0) || !can_walk(grid, cx, cy, desired) {
        return false;
    }
    *dir = desired;
    true
}

fn advance_grid_actor(
    pos: &mut (f64, f64),
    dir: &mut (i32, i32),
    desired: (i32, i32),
    speed: f64,
    dt: f64,
    grid: &[Tile],
) -> bool {
    let step = speed * dt;
    if !pos.0.is_finite() || !pos.1.is_finite() || !step.is_finite() {
        return false;
    }
    let (cx, cy) = pos_to_tile(pos.0, pos.1);
    let tile = (cx, cy, cx as f64 + 0.5, cy as f64 + 0.5);
    if *dir == (0, 0) && !try_start_dir(pos, dir, desired, grid, tile) {
        return false;
    }
    let to_center = (tile.2 - pos.0) * f64::from(dir.0) + (tile.3 - pos.1) * f64::from(dir.1);
    if to_center < 0.0 && !can_walk(grid, cx, cy, *dir) {
        return step_from_center(pos, dir, desired, 0.0, grid, tile);
    }
    if to_center >= -1e-6 && to_center <= step {
        let rem = (step - to_center.max(0.0)).max(0.0);
        return step_from_center(pos, dir, desired, rem, grid, tile);
    }
    if desired == (-dir.0, -dir.1) && can_walk(grid, cx, cy, desired) {
        *dir = desired;
    }
    *pos = (
        pos.0 + f64::from(dir.0) * step,
        pos.1 + f64::from(dir.1) * step,
    );
    false
}

/// Pure-Rust Pac-Maze Ghost AI state and verification engine.
#[derive(Clone, Debug)]
pub struct PacMazeGame {
    pub params: PacMazeParams,
    pub brain: PolicyMlp,
    pub apr_verified: bool,
    pub apr_error: Option<String>,
    pub grid: Vec<Tile>,
    pub initial_pellets: usize,
    pub pellets_remaining: usize,
    pub pellets_eaten: usize,
    pub pac_x: f64,
    pub pac_y: f64,
    pub pac_dir: (i32, i32),
    pub queued_dir: (i32, i32),
    pub ghosts: [Ghost; 3],
    pub fright_timer: f64,
    pub lives_left: u32,
    pub score: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub steps: u64,
}

impl PacMazeGame {
    pub fn new(_seed: u64) -> Self {
        Self::with_params(PacMazeParams::default(), default_ghost_policy(), false)
    }

    fn with_params(params: PacMazeParams, mut brain: PolicyMlp, apr_verified: bool) -> Self {
        let (grid, initial_pellets) = build_maze();
        brain.weights[0] = params.policy_w0 as f32;
        brain.weights[B2_OFF] = params.policy_bias as f32;
        Self {
            params,
            brain,
            apr_verified,
            apr_error: None,
            grid,
            initial_pellets,
            pellets_remaining: initial_pellets,
            pellets_eaten: 0,
            pac_x: PAC_SPAWN.0 as f64 + 0.5,
            pac_y: PAC_SPAWN.1 as f64 + 0.5,
            pac_dir: (1, 0),
            queued_dir: (1, 0),
            ghosts: [Ghost::at_spawn(0), Ghost::at_spawn(1), Ghost::at_spawn(2)],
            fright_timer: 0.0,
            lives_left: params.lives,
            score: 0,
            high_score: 0,
            status: GameStatus::Playing,
            steps: 0,
        }
    }

    pub fn reset(&mut self, _seed: u64) {
        let hi = self.high_score;
        let params = self.params;
        let brain = self.brain.clone();
        let verified = self.apr_verified;
        *self = Self::with_params(params, brain, verified);
        self.high_score = hi;
    }

    pub fn apply_params(&mut self, next: PacMazeParams) {
        self.params = next;
        self.brain.weights[0] = next.policy_w0 as f32;
        self.brain.weights[B2_OFF] = next.policy_bias as f32;
        self.lives_left = self.lives_left.min(next.lives.max(1));
    }

    /// Apply an async-loaded `APR1` `PolicyMlp` blob from `/games-apr/pac-maze-ghost.apr`.
    pub fn apply_apr_policy(&mut self, res: Result<PolicyMlp, &'static str>) {
        match res {
            Ok(mut policy) => {
                policy.weights[0] = self.params.policy_w0 as f32;
                policy.weights[B2_OFF] = self.params.policy_bias as f32;
                self.brain = policy;
                self.apr_verified = true;
                self.apr_error = None;
            }
            Err(err) => {
                self.apr_verified = false;
                self.apr_error = Some(err.to_string());
            }
        }
    }

    fn walkable_count(&self) -> usize {
        self.grid.iter().filter(|t| t.is_walkable()).count()
    }

    fn count_grid_pellets(&self) -> usize {
        self.grid.iter().filter(|t| t.has_pellet()).count()
    }

    fn reachable_walkable_count(&self) -> usize {
        let dist = bfs_distances(&self.grid, PAC_SPAWN);
        dist.iter().filter(|&&d| d != u16::MAX).count()
    }

    fn ambush_tile(&self, pac: (usize, usize)) -> (usize, usize) {
        let tx =
            (pac.0 as isize + self.pac_dir.0 as isize * 3).clamp(1, COLS as isize - 2) as usize;
        let ty =
            (pac.1 as isize + self.pac_dir.1 as isize * 3).clamp(1, ROWS as isize - 2) as usize;
        if self.grid[tile_idx(tx, ty)].is_walkable() {
            (tx, ty)
        } else {
            pac
        }
    }

    fn ghost_target(&self, idx: usize, gt: (usize, usize)) -> (usize, usize) {
        if self.grid[tile_idx(gt.0, gt.1)] == Tile::GhostHouse {
            return GHOST_EXIT;
        }
        let pac = pos_to_tile(self.pac_x, self.pac_y);
        if self.fright_timer > 0.0 || idx == 0 {
            return pac;
        }
        if idx == 1 {
            return self.ambush_tile(pac);
        }
        if pac.0.abs_diff(gt.0) + pac.1.abs_diff(gt.1) <= 5 {
            (1, ROWS - 2)
        } else {
            pac
        }
    }

    fn ghost_obs(
        &self,
        gt: (usize, usize),
        target: (usize, usize),
        bfs_dir: (i32, i32),
        personality: f32,
    ) -> [f32; 6] {
        [
            ((target.0 as f32 - gt.0 as f32) / COLS as f32).clamp(-1.0, 1.0),
            ((target.1 as f32 - gt.1 as f32) / ROWS as f32).clamp(-1.0, 1.0),
            bfs_dir.0 as f32,
            bfs_dir.1 as f32,
            if self.fright_timer > 0.0 { 1.0 } else { -1.0 },
            personality,
        ]
    }

    fn best_bfs_dir(&self, gt: (usize, usize), dist: &[u16; TILE_COUNT]) -> (i32, i32) {
        DIRS.into_iter()
            .filter_map(|d| {
                neighbor_tile(gt.0, gt.1, d).map(|(nx, ny)| (d, dist[tile_idx(nx, ny)]))
            })
            .min_by_key(|&(_, nd)| nd)
            .map_or(DIRS[0], |(d, _)| d)
    }

    fn best_ghost_move(
        &self,
        gt: (usize, usize),
        target: (usize, usize),
        dist: &[u16; TILE_COUNT],
        probs: [f32; 4],
        rev: (i32, i32),
        allow_rev: bool,
    ) -> Option<(i32, i32)> {
        let aw = self.params.astar_weight.clamp(0.0, 2.0);
        let fright = self.fright_timer > 0.0;
        let mut best: Option<((i32, i32), f64)> = None;
        for (d_idx, &d) in DIRS.iter().enumerate() {
            if !allow_rev && d == rev {
                continue;
            }
            let Some((nx, ny)) = neighbor_tile(gt.0, gt.1, d) else {
                continue;
            };
            if !self.grid[tile_idx(nx, ny)].is_walkable() {
                continue;
            }
            let bd = dist[tile_idx(nx, ny)] as f64;
            let h = (nx.abs_diff(target.0) + ny.abs_diff(target.1)) as f64;
            let p = f64::from(probs[d_idx]);
            let score = if fright {
                bd + p * 0.5
            } else {
                -(bd + aw * h) + p * 1.5
            };
            if best.is_none_or(|(_, prev)| score > prev) {
                best = Some((d, score));
            }
        }
        best.map(|(d, _)| d)
    }

    fn choose_ghost_dir(&self, idx: usize) -> (i32, i32) {
        let g = self.ghosts[idx];
        let gt = pos_to_tile(g.x, g.y);
        let target = self.ghost_target(idx, gt);
        let dist = bfs_distances(&self.grid, target);
        let best_bfs = self.best_bfs_dir(gt, &dist);
        let obs = self.ghost_obs(gt, target, best_bfs, g.personality);
        let probs = self.brain.forward(&obs);
        let rev = (-g.dir.0, -g.dir.1);
        self.best_ghost_move(gt, target, &dist, probs, rev, false)
            .or_else(|| self.best_ghost_move(gt, target, &dist, probs, rev, true))
            .unwrap_or((0, 0))
    }

    fn nearest_ghost_dist(&self, pt: (usize, usize)) -> usize {
        self.ghosts
            .iter()
            .map(|g| {
                let gt = pos_to_tile(g.x, g.y);
                gt.0.abs_diff(pt.0) + gt.1.abs_diff(pt.1)
            })
            .min()
            .unwrap_or(99)
    }

    fn nearest_pellet_tile(&self, dist: &[u16; TILE_COUNT]) -> Option<(usize, usize)> {
        (0..TILE_COUNT)
            .filter(|&i| self.grid[i].has_pellet())
            .min_by_key(|&i| dist[i])
            .map(|i| (i % COLS, i / COLS))
    }

    fn score_pac_move(&self, nx: usize, ny: usize, goal_dist: Option<&[u16; TILE_COUNT]>) -> f64 {
        let gd = goal_dist.map_or(0.0, |t| f64::from(t[tile_idx(nx, ny)]));
        let danger = self.nearest_ghost_dist((nx, ny));
        let penalty = if self.fright_timer <= 0.0 && danger <= 2 {
            20.0 * (3 - danger) as f64
        } else {
            0.0
        };
        let bonus = if self.grid[tile_idx(nx, ny)].has_pellet() {
            1.5
        } else {
            0.0
        };
        -gd + bonus - penalty
    }

    fn pac_ai_dir(&self) -> (i32, i32) {
        let pt = pos_to_tile(self.pac_x, self.pac_y);
        let dist = bfs_distances(&self.grid, pt);
        let goal_dist = self
            .nearest_pellet_tile(&dist)
            .map(|g| bfs_distances(&self.grid, g));
        DIRS.into_iter()
            .filter_map(|d| {
                let (nx, ny) = neighbor_tile(pt.0, pt.1, d)?;
                self.grid[tile_idx(nx, ny)]
                    .is_walkable()
                    .then(|| (d, self.score_pac_move(nx, ny, goal_dist.as_ref())))
            })
            .max_by(|(_, a), (_, b)| a.total_cmp(b))
            .map_or(self.pac_dir, |(d, _)| d)
    }

    fn eat_tile_pellet(&mut self) {
        let (px, py) = pos_to_tile(self.pac_x, self.pac_y);
        let idx = tile_idx(px, py);
        match self.grid[idx] {
            Tile::Pellet => {
                self.grid[idx] = Tile::Empty;
                self.pellets_remaining = self.pellets_remaining.saturating_sub(1);
                self.pellets_eaten += 1;
                self.score += 10;
            }
            Tile::Power => {
                self.grid[idx] = Tile::Empty;
                self.pellets_remaining = self.pellets_remaining.saturating_sub(1);
                self.pellets_eaten += 1;
                self.score += 50;
                self.fright_timer = FRIGHT_DURATION;
            }
            _ => return,
        }
        self.high_score = self.high_score.max(self.score);
        if self.pellets_remaining == 0 {
            self.status = GameStatus::Victory;
        }
    }

    fn check_ghost_collisions(&mut self) {
        for idx in 0..self.ghosts.len() {
            let g = self.ghosts[idx];
            let dx = self.pac_x - g.x;
            let dy = self.pac_y - g.y;
            if dx * dx + dy * dy < 0.32 {
                if self.fright_timer > 0.0 {
                    self.score += 100;
                    self.high_score = self.high_score.max(self.score);
                    self.ghosts[idx] = Ghost::at_spawn(idx);
                } else {
                    self.lives_left = self.lives_left.saturating_sub(1);
                    self.pac_x = PAC_SPAWN.0 as f64 + 0.5;
                    self.pac_y = PAC_SPAWN.1 as f64 + 0.5;
                    self.pac_dir = (1, 0);
                    self.queued_dir = (1, 0);
                    self.ghosts = [Ghost::at_spawn(0), Ghost::at_spawn(1), Ghost::at_spawn(2)];
                    if self.lives_left == 0 {
                        self.status = GameStatus::GameOver;
                    }
                    return;
                }
            }
        }
    }

    fn ghost_speed_now(&self) -> f64 {
        if !self.params.ghost_speed.is_finite() {
            return 3.5;
        }
        let base = self.params.ghost_speed.clamp(1.0, 6.0);
        if self.fright_timer > 0.0 {
            base * 0.72
        } else {
            base
        }
    }

    fn step_ghost(&mut self, idx: usize, gspeed: f64, dt: f64) {
        let desired = self.choose_ghost_dir(idx);
        let mut gpos = (self.ghosts[idx].x, self.ghosts[idx].y);
        let mut gdir = self.ghosts[idx].dir;
        let hit_center = advance_grid_actor(&mut gpos, &mut gdir, desired, gspeed, dt, &self.grid);
        self.ghosts[idx].x = gpos.0;
        self.ghosts[idx].y = gpos.1;
        self.ghosts[idx].dir = gdir;
        if hit_center {
            self.ghosts[idx].dir = self.choose_ghost_dir(idx);
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.fright_timer = (self.fright_timer - dt).max(0.0);

        if ai_mode {
            self.queued_dir = self.pac_ai_dir();
        } else if let Some(d) = human_dir(input) {
            self.queued_dir = d;
        }

        let mut pac_pos = (self.pac_x, self.pac_y);
        let mut pac_dir = self.pac_dir;
        advance_grid_actor(
            &mut pac_pos,
            &mut pac_dir,
            self.queued_dir,
            PAC_SPEED,
            dt,
            &self.grid,
        );
        self.pac_x = pac_pos.0;
        self.pac_y = pac_pos.1;
        self.pac_dir = pac_dir;
        self.eat_tile_pellet();
        if self.status != GameStatus::Playing {
            return;
        }

        let gspeed = self.ghost_speed_now();
        for idx in 0..self.ghosts.len() {
            self.step_ghost(idx, gspeed, dt);
        }
        self.check_ghost_collisions();
    }

    fn policy_contract_error(&self) -> Result<(), String> {
        if let Some(err) = &self.apr_error {
            return Err(err.clone());
        }
        for (idx, &w) in self.brain.weights.iter().enumerate() {
            if !w.is_finite() || !(-6.0..=6.0).contains(&w) {
                return Err(format!(
                    "PolicyMlp w[{idx}]={} out of [-6.00, 6.00]",
                    fmt_fixed2(f64::from(w))
                ));
            }
        }
        check_range("policy_w0", self.params.policy_w0, -6.0, 6.0)?;
        check_range("policy_bias", self.params.policy_bias, -6.0, 6.0)?;
        check_range("astar_weight", self.params.astar_weight, 0.25, 1.0)?;
        check_range("ghost_speed", self.params.ghost_speed, 1.5, 5.5)?;
        if !(1..=5).contains(&self.params.lives) {
            return Err(format!("lives={} out of 1..=5", self.params.lives));
        }
        Ok(())
    }

    fn maze_contract_error(&self) -> Result<(), String> {
        if self.grid.len() != TILE_COUNT {
            return Err("maze grid size mismatch".into());
        }
        if self.reachable_walkable_count() != self.walkable_count() {
            return Err("maze BFS graph disconnected".into());
        }
        if self.pellets_remaining + self.pellets_eaten != self.initial_pellets
            || self.count_grid_pellets() != self.pellets_remaining
        {
            return Err("pellet conservation violated".into());
        }
        if !in_walkable_bounds(&self.grid, self.pac_x, self.pac_y)
            || self
                .ghosts
                .iter()
                .any(|g| !in_walkable_bounds(&self.grid, g.x, g.y))
        {
            return Err("entity out of walkable maze bounds".into());
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.policy_contract_error()?;
        self.maze_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => {
                let apr_tag = if self.apr_verified { "ok" } else { "mem" };
                format!(
                    "OK: apr1={apr_tag} w0={} pellets={}/{} w={}",
                    fmt_fixed2(self.params.policy_w0),
                    self.pellets_remaining,
                    self.initial_pellets,
                    fmt_fixed2(self.params.astar_weight)
                )
            }
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | LIVES {} | PELLETS {} | {mode}",
            self.score, self.lives_left, self.pellets_remaining
        )
    }
}

fn in_walkable_bounds(grid: &[Tile], x: f64, y: f64) -> bool {
    if !x.is_finite() || !y.is_finite() {
        return false;
    }
    let tx = x.floor() as isize;
    let ty = y.floor() as isize;
    (0..COLS as isize).contains(&tx)
        && (0..ROWS as isize).contains(&ty)
        && grid[tile_idx(tx as usize, ty as usize)].is_walkable()
}

fn human_dir(input: InputState) -> Option<(i32, i32)> {
    const BINDINGS: [(Key, (i32, i32)); 4] = [
        (Key::Up, (0, -1)),
        (Key::Down, (0, 1)),
        (Key::Left, (-1, 0)),
        (Key::Right, (1, 0)),
    ];
    BINDINGS
        .into_iter()
        .find_map(|(k, d)| input.was_pressed(k).then_some(d))
}

fn check_range(name: &str, val: f64, lo: f64, hi: f64) -> Result<(), String> {
    if !val.is_finite() || !(lo..=hi).contains(&val) {
        return Err(format!(
            "{name}={} out of [{}, {}]",
            fmt_fixed2(val),
            fmt_fixed2(lo),
            fmt_fixed2(hi)
        ));
    }
    Ok(())
}

fn quantize_2(v: f64) -> f64 {
    (v * 100.0).round() / 100.0
}

fn clamp_f64_or(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    quantize_2(if v.is_finite() {
        v.max(lo).min(hi)
    } else {
        fallback
    })
}

fn recover_brain_weights(params: &PacMazeParams, game: &mut PacMazeGame) {
    if game.apr_error.is_some() {
        game.brain = default_ghost_policy();
        game.apr_error = None;
    }
    for w in game.brain.weights.iter_mut().take(POLICY_WEIGHT_COUNT) {
        *w = if w.is_finite() {
            w.clamp(-6.0, 6.0)
        } else {
            0.0
        };
    }
    game.brain.weights[0] = params.policy_w0 as f32;
    game.brain.weights[B2_OFF] = params.policy_bias as f32;
}

fn recover_maze_entities(game: &mut PacMazeGame, lives: u32) {
    if game.reachable_walkable_count() != game.walkable_count() {
        let (clean_grid, total) = build_maze();
        game.grid = clean_grid;
        game.initial_pellets = total;
        game.pellets_remaining = total;
        game.pellets_eaten = 0;
    } else {
        let on_grid = game.count_grid_pellets();
        game.pellets_remaining = on_grid;
        game.pellets_eaten = game.initial_pellets.saturating_sub(on_grid);
    }
    if !in_walkable_bounds(&game.grid, game.pac_x, game.pac_y) {
        game.pac_x = PAC_SPAWN.0 as f64 + 0.5;
        game.pac_y = PAC_SPAWN.1 as f64 + 0.5;
        game.pac_dir = (1, 0);
    }
    for (idx, g) in game.ghosts.iter_mut().enumerate() {
        if !in_walkable_bounds(&game.grid, g.x, g.y) {
            *g = Ghost::at_spawn(idx);
        }
    }
    game.lives_left = game.lives_left.clamp(1, lives);
    if game.pellets_remaining > 0 && game.status == GameStatus::GameOver {
        game.status = GameStatus::Playing;
    }
}

/// Project both `PolicyMlp` weights/params and Pac-Maze state onto the verified manifold.
pub fn project_and_recover(params: &mut PacMazeParams, game: &mut PacMazeGame) {
    params.policy_w0 = clamp_f64_or(params.policy_w0, -6.0, 6.0, 3.20);
    params.policy_bias = clamp_f64_or(params.policy_bias, -6.0, 6.0, 0.25);
    params.astar_weight = clamp_f64_or(params.astar_weight, 0.25, 1.0, 1.00);
    params.ghost_speed = clamp_f64_or(params.ghost_speed, 1.5, 5.5, 4.20);
    params.lives = params.lives.clamp(1, 5);
    recover_brain_weights(params, game);
    game.params = *params;
    recover_maze_entities(game, params.lives);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maze_bfs_pellet_conservation_and_apr1_policy_work() {
        let mut g = PacMazeGame::new(8009);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
        assert_eq!(g.initial_pellets, INITIAL_PELLETS);
        assert_eq!(g.walkable_count(), 106);
        assert_eq!(g.reachable_walkable_count(), 106);

        let def_blob = default_ghost_policy().encode_apr();
        assert_eq!(def_blob.len(), 412);
        let sha = default_ghost_policy().file_sha256_hex();
        let decoded = PolicyMlp::decode_apr(&def_blob, Some(&sha)).unwrap();
        g.apply_apr_policy(Ok(decoded));
        assert!(g.invariant_text().contains("apr1=ok"));

        // Run AI attract for 3,000 steps and verify invariants & pellet conservation
        for _ in 0..3000 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.score > 0 && g.pellets_eaten > 0);
        assert!(g.metric_text(true).contains("AI"));
        assert!(g.metric_text(false).contains("HUMAN"));
    }

    #[test]
    fn spec_roundtrip_falsification_and_project_and_recover_work() {
        let def = PacMazeParams::default();
        let spec = def.to_spec();
        assert_eq!(PacMazeParams::from_spec(&spec).unwrap(), def);
        assert!(PacMazeParams::from_spec("policy_w0=3.20").is_err());
        assert!(PacMazeParams::from_spec(
            "bad=1\npolicy_w0=3.2\npolicy_bias=0.25\nastar_weight=1\nghost_speed=4\nlives=3"
        )
        .is_err());

        let mut g = PacMazeGame::new(8009);
        // Break policy_w0 outside [-6, 6] -> FALSIFIED:
        g.apply_params(PacMazeParams {
            policy_w0: 99.0,
            policy_bias: 0.25,
            astar_weight: 2.5,
            ghost_speed: 9.0,
            lives: 0,
        });
        assert!(!g.invariant_ok());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        let mut p = g.params;
        project_and_recover(&mut p, &mut g);
        assert_eq!(p.policy_w0, 6.0);
        assert_eq!(p.astar_weight, 1.0);
        assert_eq!(p.ghost_speed, 5.5);
        assert_eq!(p.lives, 1);
        assert!(g.invariant_ok(), "{}", g.invariant_text());

        // Non-finite weight & disconnected grid & out-of-bounds actors recover cleanly
        g.brain.weights[5] = f32::NAN;
        assert!(g.contract_error().is_err());
        g.grid[0] = Tile::Empty;
        assert!(g.contract_error().is_err());
        g.grid[1] = Tile::Wall;
        g.pac_x = f64::NAN;
        g.ghosts[0].x = -5.0;
        g.status = GameStatus::GameOver;
        let mut nan_p = PacMazeParams {
            policy_w0: f64::NAN,
            policy_bias: f64::INFINITY,
            astar_weight: f64::NAN,
            ghost_speed: f64::NAN,
            lives: 99,
        };
        project_and_recover(&mut nan_p, &mut g);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
        assert_eq!(g.status, GameStatus::Playing);

        // apr_error recovery restores default ghost policy cleanly
        g.apply_apr_policy(Err("APR1 error: tampered"));
        assert!(!g.invariant_ok());
        project_and_recover(&mut nan_p, &mut g);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
    }

    #[test]
    fn human_controls_collisions_power_pellets_and_edge_branches_covered() {
        let mut g = PacMazeGame::new(8009);
        for k in [Key::Left, Key::Right, Key::Up, Key::Down] {
            let mut inp = InputState::default();
            inp.set_key(k, true);
            g.step(0.016, false, inp);
        }
        // Stationary wall bounce & NaN step guard
        let mut pos = (1.5, 1.5);
        let mut dir = (0, 0);
        assert!(!advance_grid_actor(
            &mut pos,
            &mut dir,
            (0, -1),
            6.0,
            0.016,
            &g.grid
        ));
        assert!(!advance_grid_actor(
            &mut pos,
            &mut dir,
            (1, 0),
            f64::NAN,
            0.016,
            &g.grid
        ));
        // Turn and stop against wall at center
        // Stationary start + turn & stop against wall at center
        let mut pos_start = (1.5, 1.5);
        let mut dir_start = (0, 0);
        assert!(advance_grid_actor(
            &mut pos_start,
            &mut dir_start,
            (1, 0),
            6.0,
            0.016,
            &g.grid
        ));
        assert_eq!(dir_start, (1, 0));

        let mut pos2 = (1.51, 1.5);
        let mut dir2 = (-1, 0);
        assert!(advance_grid_actor(
            &mut pos2,
            &mut dir2,
            (-1, 0),
            6.0,
            0.016,
            &g.grid
        ));
        assert_eq!(dir2, (0, 0));
        assert_eq!(pos2, (1.5, 1.5));

        // Blocked ahead clamping at wall edge
        let mut pos3 = (1.49, 1.5);
        let mut dir3 = (-1, 0);
        assert!(advance_grid_actor(
            &mut pos3,
            &mut dir3,
            (-1, 0),
            6.0,
            0.016,
            &g.grid
        ));
        assert_eq!(pos3, (1.5, 1.5));
    }

    #[test]
    fn collisions_pellet_victory_and_edge_branches_covered() {
        let mut g = PacMazeGame::new(8009);
        // Frightened ghost flees away from Pac-Man along BFS distance gradient
        g.pac_x = 7.5;
        g.pac_y = 7.5;
        g.fright_timer = 4.0;
        g.ghosts[0].x = 5.5;
        g.ghosts[0].y = 7.5;
        g.ghosts[0].dir = (0, 0);
        let flee_dir = g.choose_ghost_dir(0);
        assert_eq!(flee_dir, (-1, 0));

        // Power pellet + eating frightened ghost
        g.reset(8009);
        g.pac_x = 1.5;
        g.pac_y = 1.5;
        g.eat_tile_pellet();
        assert!(g.fright_timer > 0.0);
        g.ghosts[0].x = g.pac_x;
        g.ghosts[0].y = g.pac_y;
        g.check_ghost_collisions();
        assert!(g.score >= 150);

        // Non-frightened ghost collision until GameOver
        g.fright_timer = 0.0;
        g.lives_left = 1;
        g.ghosts[0].x = g.pac_x;
        g.ghosts[0].y = g.pac_y;
        g.check_ghost_collisions();
        assert_eq!(g.status, GameStatus::GameOver);
        g.step(0.016, true, InputState::default());

        // Clear all pellets -> Victory
        g.reset(8009);
        for t in &mut g.grid {
            if t.has_pellet() {
                *t = Tile::Empty;
            }
        }
        g.grid[tile_idx(9, 7)] = Tile::Pellet;
        g.pellets_remaining = 1;
        g.pellets_eaten = INITIAL_PELLETS - 1;
        g.eat_tile_pellet();
        assert_eq!(g.status, GameStatus::Victory);

        // Contract failure branches: pellet mismatch, OOB pac, speed, lives, grid size, OOB BFS
        g.reset(8009);
        g.pellets_eaten = 5;
        assert!(g.contract_error().is_err());
        g.reset(8009);
        g.pac_x = 0.2;
        assert!(g.contract_error().is_err());
        g.reset(8009);
        g.params.ghost_speed = 9.0;
        assert!(g.contract_error().is_err());
        g.params = PacMazeParams::default();
        g.params.lives = 9;
        assert!(g.contract_error().is_err());
        g.params = PacMazeParams::default();
        g.grid[0] = Tile::Empty;
        assert!(g.contract_error().is_err());
        let _ = bfs_distances(&g.grid, (0, 0));
        g.ghosts[0].x = 0.5;
        g.ghosts[0].y = 0.5;
        let _ = g.choose_ghost_dir(0);
        g.grid.pop();
        assert!(g.contract_error().is_err());
        assert_eq!(bfs_distances(&build_maze().0, (0, 0))[0], u16::MAX);

        // Cover ghost speed NaN fallback (while pellets > 1 so ghost loop runs) and victory path
        g.reset(8009);
        g.params.ghost_speed = f64::NAN;
        g.step(0.016, false, InputState::default());
        g.params.ghost_speed = 4.20;
        g.pellets_remaining = 1;
        for (i, t) in g.grid.iter_mut().enumerate() {
            if i != tile_idx(9, 7) && t.has_pellet() {
                *t = Tile::Empty;
            }
        }
        g.grid[tile_idx(9, 7)] = Tile::Pellet;
        g.step(0.016, false, InputState::default());
        assert_eq!(g.status, GameStatus::Victory);

        // Cover Ambusher target fallback when facing wall & dead-end ghost reverse
        g.reset(8009);
        g.pac_x = 1.5;
        g.pac_y = 1.5;
        g.pac_dir = (-1, 0);
        let _ = g.ghost_target(1, (8, 5));
        g.ghosts[2].x = 8.5;
        g.ghosts[2].y = 5.5;
        g.ghosts[2].dir = (-1, 0);
        let _ = g.choose_ghost_dir(2);
    }
}
