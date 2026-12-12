//! A* vs Dijkstra Maze Lab (`sim-astar-dijkstra-v1`): heuristic admissibility `h(n) <= h*(n)` & optimality verifier.

use crate::common::{
    check_param_range, clamp_f64_scaled, f64_to_u32_exact, fmt_fixed3, parse_f64_decimal,
    parse_kv_pairs,
};

pub const GRID_COLS: usize = 12;
pub const GRID_ROWS: usize = 9;
pub const CELL_COUNT: usize = GRID_COLS * GRID_ROWS;
pub const START_IDX: usize = 4 * GRID_COLS + 1;
pub const GOAL_IDX: usize = 4 * GRID_COLS + 10;

pub const MIN_W: f64 = 0.000;
pub const MAX_W: f64 = 1.000;
pub const MIN_STEP_COST: f64 = 0.500;
pub const MAX_STEP_COST: f64 = 5.000;
pub const MAX_MUD_COST: f64 = 12.000;
pub const MIN_STEPS_HZ: f64 = 2.000;
pub const MAX_STEPS_HZ: f64 = 60.000;
pub const MIN_EXPANSIONS: u32 = CELL_COUNT as u32;
pub const MAX_EXPANSIONS: u32 = 512;
const HOLD_FRAMES: f64 = 16.0;

/// Editable parameters for A* vs Dijkstra Maze Lab (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct AstarParams {
    pub w: f64,
    pub step_cost: f64,
    pub mud_cost: f64,
    pub steps_hz: f64,
    pub max_expansions: u32,
}

impl Default for AstarParams {
    fn default() -> Self {
        Self {
            w: 1.000,
            step_cost: 1.000,
            mud_cost: 4.000,
            steps_hz: 18.000,
            max_expansions: 200,
        }
    }
}

impl AstarParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "w={}\nstep_cost={}\nmud_cost={}\nsteps_hz={}\nmax_expansions={}",
            fmt_fixed3(self.w),
            fmt_fixed3(self.step_cost),
            fmt_fixed3(self.mud_cost),
            fmt_fixed3(self.steps_hz),
            self.max_expansions,
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["w", "step_cost", "mud_cost", "steps_hz", "max_expansions"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_f64_decimal(&val);
        }
        Ok(Self {
            w: slots[0].ok_or("missing/invalid w")?,
            step_cost: slots[1].ok_or("missing/invalid step_cost")?,
            mud_cost: slots[2].ok_or("missing/invalid mud_cost")?,
            steps_hz: slots[3].ok_or("missing/invalid steps_hz")?,
            max_expansions: slots[4]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid max_expansions")?,
        })
    }

    /// Return `true` when all parameters lie inside the admissible shortest-path manifold.
    pub fn bounds_valid(&self) -> bool {
        let checks = [
            (self.w, MIN_W, MAX_W),
            (self.step_cost, MIN_STEP_COST, MAX_STEP_COST),
            (self.mud_cost, self.step_cost, MAX_MUD_COST),
            (self.steps_hz, MIN_STEPS_HZ, MAX_STEPS_HZ),
        ];
        checks
            .into_iter()
            .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
            && (MIN_EXPANSIONS..=MAX_EXPANSIONS).contains(&self.max_expansions)
    }
}

/// Interactive maze topologies comparing A* against Dijkstra.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AstarScenario {
    WeightedSwamp,
    ConcaveUTrap,
    DiagonalLabyrinth,
}

impl AstarScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::WeightedSwamp => "Scenario: Weighted Swamp",
            Self::ConcaveUTrap => "Scenario: Concave U-Trap",
            Self::DiagonalLabyrinth => "Scenario: Diagonal Labyrinth",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::WeightedSwamp => Self::ConcaveUTrap,
            Self::ConcaveUTrap => Self::DiagonalLabyrinth,
            Self::DiagonalLabyrinth => Self::WeightedSwamp,
        }
    }
}

/// Cell terrain type on the `12x9` maze grid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MazeCell {
    Open,
    Wall,
    Mud,
}

/// Result of one graph search pass (Dijkstra or weighted A*).
#[derive(Clone, Debug)]
pub struct SearchTrace {
    pub visited: Vec<usize>,
    pub path: Vec<usize>,
    pub total_cost: f64,
    pub expanded: usize,
}

fn build_maze(scenario: AstarScenario) -> [MazeCell; CELL_COUNT] {
    type Coords = &'static [(usize, usize)];
    let mut grid = [MazeCell::Open; CELL_COUNT];
    let (walls, mud): (Coords, Coords) = match scenario {
        AstarScenario::WeightedSwamp => (
            &[
                (4, 2),
                (4, 3),
                (4, 5),
                (4, 6),
                (5, 3),
                (5, 5),
                (6, 3),
                (6, 5),
                (7, 3),
                (7, 5),
            ],
            &[(5, 4), (6, 4), (7, 4)],
        ),
        AstarScenario::ConcaveUTrap => (
            &[
                (4, 2),
                (4, 3),
                (4, 5),
                (4, 6),
                (5, 3),
                (5, 5),
                (6, 3),
                (6, 5),
                (7, 3),
                (7, 5),
                (8, 3),
                (8, 5),
            ],
            &[(6, 4), (7, 4), (8, 4)],
        ),
        AstarScenario::DiagonalLabyrinth => (
            &[
                (3, 2),
                (3, 3),
                (3, 5),
                (3, 6),
                (4, 2),
                (4, 6),
                (5, 3),
                (5, 5),
                (6, 3),
                (6, 5),
                (7, 2),
                (7, 3),
                (7, 5),
                (7, 6),
            ],
            &[(4, 4), (5, 4), (6, 4)],
        ),
    };
    for &(c, r) in walls {
        grid[r * GRID_COLS + c] = MazeCell::Wall;
    }
    for &(c, r) in mud {
        grid[r * GRID_COLS + c] = MazeCell::Mud;
    }
    grid[START_IDX] = MazeCell::Open;
    grid[GOAL_IDX] = MazeCell::Open;
    grid
}

fn manhattan(a: usize, b: usize) -> f64 {
    let dr = (a / GRID_COLS).abs_diff(b / GRID_COLS) as f64;
    let dc = (a % GRID_COLS).abs_diff(b % GRID_COLS) as f64;
    dr + dc
}

fn cell_step_cost(cell: MazeCell, step_cost: f64, mud_cost: f64) -> f64 {
    match cell {
        MazeCell::Open => step_cost,
        MazeCell::Mud => mud_cost,
        MazeCell::Wall => f64::INFINITY,
    }
}

fn reconstruct_path(parent: &[Option<usize>; CELL_COUNT], start: usize, goal: usize) -> Vec<usize> {
    if parent[goal].is_none() {
        return Vec::new();
    }
    let mut rev = Vec::new();
    let mut cur = goal;
    rev.push(cur);
    while cur != start {
        let Some(prev) = parent[cur] else {
            return Vec::new();
        };
        cur = prev;
        rev.push(cur);
    }
    rev.reverse();
    rev
}

fn clamp_finite(value: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if value.is_finite() {
        value.clamp(lo, hi)
    } else {
        fallback
    }
}

fn sanitize_costs(costs: (f64, f64)) -> (f64, f64) {
    (
        clamp_finite(costs.0, 0.05, 50.0, 1.0),
        clamp_finite(costs.1, 0.05, 50.0, 4.0),
    )
}

fn grid_neighbors(cur: usize) -> impl Iterator<Item = usize> {
    let cr = (cur / GRID_COLS) as isize;
    let cc = (cur % GRID_COLS) as isize;
    [(0, 1), (-1, 0), (1, 0), (0, -1)]
        .into_iter()
        .filter_map(move |(dr, dc)| {
            let nr = cr + dr;
            let nc = cc + dc;
            let in_bounds =
                (0..GRID_ROWS as isize).contains(&nr) && (0..GRID_COLS as isize).contains(&nc);
            in_bounds.then(|| (nr as usize) * GRID_COLS + (nc as usize))
        })
}

fn pop_best_open(
    closed: &[bool; CELL_COUNT],
    score: &[f64; CELL_COUNT],
    h_scale: f64,
    goal: usize,
) -> Option<(usize, f64)> {
    let mut best: Option<(usize, f64)> = None;
    for idx in 0..CELL_COUNT {
        if !closed[idx] && score[idx].is_finite() {
            let f = score[idx] + h_scale * manhattan(idx, goal);
            if best.is_none_or(|(_, bf)| f < bf - 1e-9) {
                best = Some((idx, f));
            }
        }
    }
    best
}

fn relax_neighbors(
    cur: usize,
    grid: &[MazeCell; CELL_COUNT],
    costs: (f64, f64),
    g: &mut [f64; CELL_COUNT],
    parent: &mut [Option<usize>; CELL_COUNT],
    closed: &[bool; CELL_COUNT],
) {
    let (step_cost, mud_cost) = costs;
    for next in grid_neighbors(cur) {
        if closed[next] || grid[next] == MazeCell::Wall {
            continue;
        }
        let edge = cell_step_cost(grid[next], step_cost, mud_cost);
        let cand = g[cur] + edge;
        if cand + 1e-9 < g[next] {
            g[next] = cand;
            parent[next] = Some(cur);
        }
    }
}

fn relax_backward_neighbors(
    cur: usize,
    d: f64,
    edge_to_cur: f64,
    grid: &[MazeCell; CELL_COUNT],
    closed: &[bool; CELL_COUNT],
    h_star: &mut [f64; CELL_COUNT],
) {
    for prev in grid_neighbors(cur) {
        if closed[prev] || grid[prev] == MazeCell::Wall {
            continue;
        }
        let cand = d + edge_to_cur;
        if cand < h_star[prev] {
            h_star[prev] = cand;
        }
    }
}

/// Run deterministic graph search from `start` to `goal`; `w == 0` reduces identically to Dijkstra.
pub fn run_search(
    grid: &[MazeCell; CELL_COUNT],
    start: usize,
    goal: usize,
    w: f64,
    costs: (f64, f64),
    max_expansions: usize,
) -> (SearchTrace, [f64; CELL_COUNT]) {
    if start >= CELL_COUNT || goal >= CELL_COUNT {
        return (
            SearchTrace {
                visited: Vec::new(),
                path: Vec::new(),
                total_cost: f64::INFINITY,
                expanded: 0,
            },
            [f64::INFINITY; CELL_COUNT],
        );
    }
    let (safe_step, safe_mud) = sanitize_costs(costs);
    let safe_w = if w.is_finite() { w.max(0.0) } else { 1.0 };

    let mut g = [f64::INFINITY; CELL_COUNT];
    let mut parent = [None; CELL_COUNT];
    let mut closed = [false; CELL_COUNT];
    let mut visited = Vec::new();
    g[start] = 0.0;
    parent[start] = Some(start);

    while visited.len() < max_expansions {
        let Some((cur, _)) = pop_best_open(&closed, &g, safe_w * safe_step, goal) else {
            break;
        };
        closed[cur] = true;
        visited.push(cur);
        if cur == goal && start != goal {
            break;
        }
        relax_neighbors(
            cur,
            grid,
            (safe_step, safe_mud),
            &mut g,
            &mut parent,
            &closed,
        );
    }

    let path = if goal < CELL_COUNT && closed[goal] {
        reconstruct_path(&parent, start, goal)
    } else {
        Vec::new()
    };
    let total_cost = if path.is_empty() {
        f64::INFINITY
    } else {
        g[goal]
    };
    (
        SearchTrace {
            expanded: visited.len(),
            visited,
            path,
            total_cost,
        },
        g,
    )
}

fn compute_backward_hstar(
    grid: &[MazeCell; CELL_COUNT],
    step_cost: f64,
    mud_cost: f64,
) -> [f64; CELL_COUNT] {
    let (safe_step, safe_mud) = sanitize_costs((step_cost, mud_cost));
    let mut h_star = [f64::INFINITY; CELL_COUNT];
    let mut closed = [false; CELL_COUNT];
    h_star[GOAL_IDX] = 0.0;

    for _ in 0..CELL_COUNT {
        let Some((cur, d)) = pop_best_open(&closed, &h_star, 0.0, GOAL_IDX) else {
            break;
        };
        closed[cur] = true;
        let edge_to_cur = cell_step_cost(grid[cur], safe_step, safe_mud);
        relax_backward_neighbors(cur, d, edge_to_cur, grid, &closed, &mut h_star);
    }
    h_star
}

/// Pure-Rust A* vs Dijkstra Maze Lab state & admissibility verifier.
#[derive(Clone, Debug)]
pub struct AstarDijkstraSim {
    pub params: AstarParams,
    pub scenario: AstarScenario,
    pub grid: [MazeCell; CELL_COUNT],
    pub astar: SearchTrace,
    pub dijkstra: SearchTrace,
    pub h_star: [f64; CELL_COUNT],
    pub inadmissible_cells: usize,
    pub anim_step: f64,
    pub hold_ticks: f64,
    pub steps: u64,
}

impl AstarDijkstraSim {
    pub fn new(scenario: AstarScenario) -> Self {
        let mut sim = Self {
            params: AstarParams::default(),
            scenario,
            grid: build_maze(scenario),
            astar: SearchTrace {
                visited: Vec::new(),
                path: Vec::new(),
                total_cost: 0.0,
                expanded: 0,
            },
            dijkstra: SearchTrace {
                visited: Vec::new(),
                path: Vec::new(),
                total_cost: 0.0,
                expanded: 0,
            },
            h_star: [f64::INFINITY; CELL_COUNT],
            inadmissible_cells: 0,
            anim_step: 1.0,
            hold_ticks: 0.0,
            steps: 0,
        };
        sim.re_solve();
        sim
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::new(sc);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.grid = build_maze(self.scenario);
        self.anim_step = 1.0;
        self.hold_ticks = 0.0;
        self.re_solve();
    }

    pub fn apply_params(&mut self, next: AstarParams) {
        self.params = next;
        self.re_solve();
    }

    pub fn re_solve(&mut self) {
        let max_exp = (self.params.max_expansions as usize).clamp(16, CELL_COUNT * 4);
        let costs = (self.params.step_cost, self.params.mud_cost);
        self.h_star = compute_backward_hstar(&self.grid, costs.0, costs.1);
        let (dij, _) = run_search(&self.grid, START_IDX, GOAL_IDX, 0.0, costs, max_exp);
        let (ast, _) = run_search(
            &self.grid,
            START_IDX,
            GOAL_IDX,
            self.params.w,
            costs,
            max_exp,
        );
        self.dijkstra = dij;
        self.astar = ast;

        let safe_step = if self.params.step_cost.is_finite() {
            self.params.step_cost.max(0.0)
        } else {
            1.0
        };
        let mut bad = 0usize;
        for idx in 0..CELL_COUNT {
            if !self.h_star[idx].is_finite() {
                continue;
            }
            let h_val = self.params.w * safe_step * manhattan(idx, GOAL_IDX);
            if !h_val.is_finite() || h_val > self.h_star[idx] + 1e-6 {
                bad += 1;
            }
        }
        self.inadmissible_cells = bad;
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.0, 0.05);
        self.steps += 1;
        let hz = if self.params.steps_hz.is_finite() {
            self.params.steps_hz.clamp(MIN_STEPS_HZ, MAX_STEPS_HZ)
        } else {
            18.0
        };
        let max_v = self.astar.expanded.max(self.dijkstra.expanded).max(1) as f64;
        if self.anim_step < max_v {
            self.anim_step = (self.anim_step + dt * hz).min(max_v);
            self.hold_ticks = 0.0;
        } else {
            self.hold_ticks += dt * hz;
            if self.hold_ticks >= HOLD_FRAMES {
                self.anim_step = 1.0;
                self.hold_ticks = 0.0;
            }
        }
    }

    fn weight_contract_error(&self) -> Result<(), String> {
        let w = self.params.w;
        if w.is_finite() && (MIN_W..=MAX_W).contains(&w) {
            return Ok(());
        }
        if self.astar.total_cost.is_finite()
            && self.dijkstra.total_cost.is_finite()
            && self.astar.total_cost > self.dijkstra.total_cost + 1e-6
        {
            return Err(format!(
                "w={} > 1.000 inadmissible (suboptimal cost {} > optimal {})",
                fmt_fixed3(w),
                fmt_fixed3(self.astar.total_cost),
                fmt_fixed3(self.dijkstra.total_cost)
            ));
        }
        Err(format!(
            "w={} out of [0.000, 1.000] breaks h(n)<=h*(n)",
            fmt_fixed3(w)
        ))
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.weight_contract_error()?;
        let p = &self.params;
        if self.inadmissible_cells > 0 {
            return Err(format!("h(n) > h*(n) on {} cells", self.inadmissible_cells));
        }
        if !self.astar.total_cost.is_finite() || !self.dijkstra.total_cost.is_finite() {
            return Err("search failed to reach goal within max_expansions".into());
        }
        if self.astar.total_cost > self.dijkstra.total_cost + 1e-6 {
            return Err(format!(
                "suboptimal path cost {} > optimal {}",
                fmt_fixed3(self.astar.total_cost),
                fmt_fixed3(self.dijkstra.total_cost)
            ));
        }
        check_param_range("step_cost", p.step_cost, MIN_STEP_COST, MAX_STEP_COST)?;
        check_param_range("mud_cost", p.mud_cost, p.step_cost, MAX_MUD_COST)?;
        check_param_range("steps_hz", p.steps_hz, MIN_STEPS_HZ, MAX_STEPS_HZ)?;
        if !(MIN_EXPANSIONS..=MAX_EXPANSIONS).contains(&p.max_expansions) {
            return Err(format!(
                "max_expansions={} out of [{MIN_EXPANSIONS}, {MAX_EXPANSIONS}]",
                p.max_expansions
            ));
        }
        Ok(())
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: w={} h<=h* cost={}=={} exp={}<={}",
                fmt_fixed3(self.params.w),
                fmt_fixed3(self.astar.total_cost),
                fmt_fixed3(self.dijkstra.total_cost),
                self.astar.expanded,
                self.dijkstra.expanded
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "A* cost={} exp={} | Dij cost={} exp={}",
            fmt_fixed3(self.astar.total_cost),
            self.astar.expanded,
            fmt_fixed3(self.dijkstra.total_cost),
            self.dijkstra.expanded
        )
    }
}

/// Project heuristic weight and search costs onto the admissible `h(n) <= h*(n)` manifold and re-solve.
pub fn project_and_recover(params: &mut AstarParams, sim: &mut AstarDijkstraSim) {
    params.w = clamp_f64_scaled(params.w, MIN_W, MAX_W, 1.000, 1000.0);
    params.step_cost = clamp_f64_scaled(
        params.step_cost,
        MIN_STEP_COST,
        MAX_STEP_COST,
        1.000,
        1000.0,
    );
    params.mud_cost = clamp_f64_scaled(
        params.mud_cost,
        params.step_cost,
        MAX_MUD_COST,
        4.000_f64.max(params.step_cost),
        1000.0,
    );
    params.steps_hz = clamp_f64_scaled(params.steps_hz, MIN_STEPS_HZ, MAX_STEPS_HZ, 18.000, 1000.0);
    params.max_expansions = params.max_expansions.clamp(MIN_EXPANSIONS, MAX_EXPANSIONS);
    sim.anim_step = 1.0;
    sim.hold_ticks = 0.0;
    sim.apply_params(*params);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_admissibility_and_optimality_across_scenarios_work() {
        let p = AstarParams::default();
        assert!(p.bounds_valid());
        let spec = p.to_spec();
        assert_eq!(AstarParams::from_spec(&spec).unwrap(), p);
        assert!(AstarParams::from_spec("unknown=1").is_err());
        assert!(AstarParams::from_spec("w=1.0").is_err());

        for sc in [
            AstarScenario::WeightedSwamp,
            AstarScenario::ConcaveUTrap,
            AstarScenario::DiagonalLabyrinth,
        ] {
            let mut sim = AstarDijkstraSim::new(sc);
            assert!(!sc.label().is_empty());
            assert!(sim.invariant_ok());
            assert_eq!(sim.astar.total_cost, sim.dijkstra.total_cost);
            assert!(sim.astar.expanded <= sim.dijkstra.expanded);
            assert_eq!(sim.inadmissible_cells, 0);
            assert!(sim.invariant_text().starts_with("OK: w=1.000"));
            assert!(sim.metric_text().contains("A* cost="));

            for _ in 0..160 {
                sim.step(0.05);
            }
            assert!(sim.invariant_ok());
        }

        let mut sim = AstarDijkstraSim::new(AstarScenario::WeightedSwamp);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, AstarScenario::ConcaveUTrap);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, AstarScenario::DiagonalLabyrinth);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, AstarScenario::WeightedSwamp);
        sim.reset();
        sim.step(f64::NAN);
    }

    #[test]
    fn weighted_heuristic_suboptimality_falsification_and_recovery_work() {
        let mut sim = AstarDijkstraSim::new(AstarScenario::WeightedSwamp);
        assert_eq!(sim.dijkstra.total_cost, 15.0);

        let mut bad = AstarParams {
            w: 2.500,
            ..AstarParams::default()
        };
        assert!(!bad.bounds_valid());
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.inadmissible_cells > 0);
        assert!(sim.astar.total_cost > sim.dijkstra.total_cost);
        assert!(sim
            .invariant_text()
            .contains("suboptimal cost 18.000 > optimal 15.000"));

        project_and_recover(&mut bad, &mut sim);
        assert!(bad.w <= 1.0);
        assert_eq!(bad.w, 1.0);
        assert!(sim.invariant_ok());
        assert_eq!(sim.astar.total_cost, 15.0);
        assert_eq!(sim.inadmissible_cells, 0);

        // Cover remaining bounds and non-finite edge cases
        let mut slight = AstarParams {
            w: 1.050,
            ..AstarParams::default()
        };
        sim.apply_params(slight);
        assert!(sim.invariant_text().contains("breaks h(n)<=h*(n)"));

        slight.w = 1.0;
        sim.apply_params(slight);
        sim.inadmissible_cells = 3;
        assert!(sim.invariant_text().contains("h(n) > h*(n) on 3 cells"));

        sim.inadmissible_cells = 0;
        sim.astar.total_cost = 19.0;
        assert!(sim.invariant_text().contains("suboptimal path cost"));

        slight.max_expansions = 2;
        sim.apply_params(slight);
        assert!(sim.invariant_text().contains("within max_expansions"));

        slight.max_expansions = 200;
        slight.mud_cost = 15.0;
        slight.step_cost = 1.0;
        sim.apply_params(slight);
        assert!(sim.invariant_text().contains("mud_cost="));

        slight.mud_cost = 0.5;
        slight.step_cost = 2.0;
        sim.apply_params(slight);
        assert!(sim.invariant_text().contains("h(n) > h*(n)"));

        slight.mud_cost = 4.0;
        slight.step_cost = 1.0;
        sim.apply_params(slight);
        slight.max_expansions = 999;
        sim.params = slight;
        assert!(sim.invariant_text().contains("max_expansions=999"));

        let mut nan_p = AstarParams {
            w: f64::NAN,
            step_cost: f64::NAN,
            mud_cost: f64::NAN,
            steps_hz: f64::NAN,
            max_expansions: 200,
        };
        sim.apply_params(nan_p);
        sim.step(0.02);
        project_and_recover(&mut nan_p, &mut sim);
        assert!(sim.invariant_ok());

        // Regression: max_expansions=64 falsifies (< MIN_EXPANSIONS=108), and project_and_recover restores optimality across all scenarios
        for sc in [
            AstarScenario::WeightedSwamp,
            AstarScenario::ConcaveUTrap,
            AstarScenario::DiagonalLabyrinth,
        ] {
            let mut sc_sim = AstarDijkstraSim::new(sc);
            let mut p_low = AstarParams {
                max_expansions: 64,
                step_cost: 5.0,
                mud_cost: 0.5,
                w: 2.5,
                steps_hz: 18.0,
            };
            sc_sim.apply_params(p_low);
            assert!(!sc_sim.invariant_ok());
            project_and_recover(&mut p_low, &mut sc_sim);
            assert_eq!(p_low.max_expansions, MIN_EXPANSIONS);
            assert!(sc_sim.invariant_ok());
        }

        let blocked = [MazeCell::Wall; CELL_COUNT];
        let (bad_idx, _) = run_search(&blocked, CELL_COUNT, GOAL_IDX, 1.0, (1.0, 4.0), 100);
        assert!(bad_idx.path.is_empty());
        let (tr, _) = run_search(&blocked, START_IDX, GOAL_IDX, 1.0, (1.0, 4.0), 100);
        assert!(tr.path.is_empty());
        assert!(reconstruct_path(&[None; CELL_COUNT], START_IDX, GOAL_IDX).is_empty());
        let mut one_none = [None; CELL_COUNT];
        one_none[GOAL_IDX] = Some(0);
        assert!(reconstruct_path(&one_none, START_IDX, GOAL_IDX).is_empty());
        let (_, _) = run_search(&blocked, START_IDX, START_IDX, 1.0, (1.0, 4.0), 100);
        assert!(cell_step_cost(MazeCell::Wall, 1.0, 4.0).is_infinite());
    }
}

#[cfg(test)]
mod sanitize_costs_clamp_bounds_tests {
    use super::*;

    #[test]
    fn sanitize_costs_clamps_both_bounds_and_keeps_interior_values() {
        // 0.0475 is 5% below the 0.05 floor and 52.5 is 5% above the 50.0 ceiling.
        let (low_step, high_mud) = sanitize_costs((0.047_5, 52.5));
        assert!((low_step - 0.05).abs() < 1e-12);
        assert!((high_mud - 50.0).abs() < 1e-12);

        // 0.0525 and 47.5 lie 5% inside the same bounds and must pass unchanged.
        let (inner_step, inner_mud) = sanitize_costs((0.052_5, 47.5));
        assert!((inner_step - 0.052_5).abs() < 1e-12);
        assert!((inner_mud - 47.5).abs() < 1e-12);
    }
}
