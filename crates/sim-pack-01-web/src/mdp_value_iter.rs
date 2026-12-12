//! MDP Value Iteration (`sim-mdp-value-iter-v1`): Bellman optimality operator & Banach contraction (`gamma < 1`).

use crate::common::{
    check_param_range_3, clamp_f64_or_3, fmt_fixed3, fmt_sci1, parse_f64_decimal,
    parse_i32_decimal, parse_kv_pairs,
};

pub const GRID_W: usize = 6;
pub const GRID_H: usize = 4;
pub const NUM_STATES: usize = GRID_W * GRID_H;
pub const HISTORY_LEN: usize = 64;
pub const START_CELL: (usize, usize) = (0, 3);

const DIRS: [(isize, isize); 4] = [(0, -1), (1, 0), (0, 1), (-1, 0)];

/// Editable parameters for MDP Value Iteration (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MdpParams {
    pub gamma: f64,
    pub slip_prob: f64,
    pub step_cost: f64,
    pub goal_reward: f64,
    pub sweeps_hz: i32,
}

impl Default for MdpParams {
    fn default() -> Self {
        Self {
            gamma: 0.900,
            slip_prob: 0.200,
            step_cost: -0.040,
            goal_reward: 1.000,
            sweeps_hz: 6,
        }
    }
}

impl MdpParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "gamma={}\nslip_prob={}\nstep_cost={}\ngoal_reward={}\nsweeps_hz={}",
            fmt_fixed3(self.gamma),
            fmt_fixed3(self.slip_prob),
            fmt_fixed3(self.step_cost),
            fmt_fixed3(self.goal_reward),
            self.sweeps_hz
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = [
            "gamma",
            "slip_prob",
            "step_cost",
            "goal_reward",
            "sweeps_hz",
        ];
        let mut fslots = [None; 4];
        let mut hz_slot = None;
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            if idx < 4 {
                fslots[idx] = parse_f64_decimal(&val);
            } else {
                hz_slot = parse_i32_decimal(&val);
            }
        }
        Ok(Self {
            gamma: fslots[0].ok_or("missing/invalid gamma")?,
            slip_prob: fslots[1].ok_or("missing/invalid slip_prob")?,
            step_cost: fslots[2].ok_or("missing/invalid step_cost")?,
            goal_reward: fslots[3].ok_or("missing/invalid goal_reward")?,
            sweeps_hz: hz_slot.ok_or("missing/invalid sweeps_hz")?,
        })
    }

    /// Return true iff parameters satisfy Banach contraction and boundedness ranges.
    pub fn bounds_valid(&self) -> bool {
        let checks = [
            (self.gamma, 0.05, 0.99),
            (self.slip_prob, 0.0, 0.40),
            (self.step_cost, -0.50, 0.0),
            (self.goal_reward, 0.20, 10.0),
        ];
        checks
            .into_iter()
            .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
            && (1..=30).contains(&self.sweeps_hz)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CellKind {
    Normal,
    Wall,
    Goal,
    Hazard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MdpScenario {
    ClassicGrid,
    CliffWalk,
    TwinCorridor,
}

impl MdpScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::ClassicGrid => "Scenario: 6x4 Classic Gridworld",
            Self::CliffWalk => "Scenario: Stochastic Cliff Walk",
            Self::TwinCorridor => "Scenario: Twin-Corridor Risk Maze",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::ClassicGrid => Self::CliffWalk,
            Self::CliffWalk => Self::TwinCorridor,
            Self::TwinCorridor => Self::ClassicGrid,
        }
    }
}

pub fn cell_idx(x: usize, y: usize) -> usize {
    y * GRID_W + x
}

fn build_cells(scenario: MdpScenario) -> [CellKind; NUM_STATES] {
    let mut cells = [CellKind::Normal; NUM_STATES];
    match scenario {
        MdpScenario::ClassicGrid => {
            cells[cell_idx(1, 1)] = CellKind::Wall;
            cells[cell_idx(3, 2)] = CellKind::Wall;
            cells[cell_idx(5, 0)] = CellKind::Goal;
            cells[cell_idx(5, 1)] = CellKind::Hazard;
        }
        MdpScenario::CliffWalk => {
            cells[cell_idx(2, 0)] = CellKind::Wall;
            for x in 1..=4 {
                cells[cell_idx(x, 3)] = CellKind::Hazard;
            }
            cells[cell_idx(5, 3)] = CellKind::Goal;
        }
        MdpScenario::TwinCorridor => {
            cells[cell_idx(2, 0)] = CellKind::Wall;
            cells[cell_idx(2, 2)] = CellKind::Wall;
            cells[cell_idx(4, 2)] = CellKind::Wall;
            cells[cell_idx(3, 1)] = CellKind::Hazard;
            cells[cell_idx(5, 0)] = CellKind::Goal;
        }
    }
    cells
}

fn step_or_bounce(x: usize, y: usize, dir_idx: usize, cells: &[CellKind; NUM_STATES]) -> usize {
    let (dx, dy) = DIRS[dir_idx];
    let nx = x as isize + dx;
    let ny = y as isize + dy;
    if !(0..GRID_W as isize).contains(&nx) || !(0..GRID_H as isize).contains(&ny) {
        return cell_idx(x, y);
    }
    let next = cell_idx(nx as usize, ny as usize);
    if cells[next] == CellKind::Wall {
        cell_idx(x, y)
    } else {
        next
    }
}

#[derive(Clone, Debug)]
pub struct MdpValueIterSim {
    pub params: MdpParams,
    pub scenario: MdpScenario,
    pub cells: [CellKind; NUM_STATES],
    pub values: [f64; NUM_STATES],
    pub policy: [usize; NUM_STATES],
    pub steps: u64,
    pub sweeps: u64,
    pub last_delta: f64,
    pub prev_delta: Option<f64>,
    pub hist_delta: [f32; HISTORY_LEN],
    pub hist_head: usize,
    pub rollout_cell: usize,
    pub rollout_phase: f64,
    accum_sec: f64,
}

impl MdpValueIterSim {
    pub fn new(scenario: MdpScenario) -> Self {
        let mut sim = Self {
            params: MdpParams::default(),
            scenario,
            cells: build_cells(scenario),
            values: [0.0; NUM_STATES],
            policy: [0; NUM_STATES],
            steps: 0,
            sweeps: 0,
            last_delta: 0.0,
            prev_delta: None,
            hist_delta: [0.0; HISTORY_LEN],
            hist_head: 0,
            rollout_cell: cell_idx(START_CELL.0, START_CELL.1),
            rollout_phase: 0.0,
            accum_sec: 0.0,
        };
        sim.bellman_sweep();
        sim
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        *self = Self::new(sc);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    fn reset_values(&mut self) {
        self.values = [0.0; NUM_STATES];
        self.policy = [0; NUM_STATES];
        self.sweeps = 0;
        self.last_delta = 0.0;
        self.prev_delta = None;
        self.hist_delta = [0.0; HISTORY_LEN];
        self.hist_head = 0;
        self.rollout_cell = cell_idx(START_CELL.0, START_CELL.1);
        self.rollout_phase = 0.0;
        self.accum_sec = 0.0;
    }

    pub fn apply_params(&mut self, next: MdpParams) {
        let changed = [
            next.gamma - self.params.gamma,
            next.slip_prob - self.params.slip_prob,
            next.step_cost - self.params.step_cost,
            next.goal_reward - self.params.goal_reward,
        ]
        .into_iter()
        .any(|d| d.abs() > 1e-12);
        self.params = next;
        if changed && next.bounds_valid() {
            self.reset_values();
            self.bellman_sweep();
            self.bellman_sweep();
        }
    }

    fn q_value(&self, x: usize, y: usize, action: usize) -> f64 {
        let p = &self.params;
        let slip = p.slip_prob.clamp(0.0, 0.45);
        let outcomes = [
            (action, 1.0 - slip),
            ((action + 3) % 4, 0.5 * slip),
            ((action + 1) % 4, 0.5 * slip),
        ];
        outcomes
            .into_iter()
            .map(|(dir, prob)| {
                let ns = step_or_bounce(x, y, dir, &self.cells);
                prob * (p.step_cost + p.gamma * self.values[ns])
            })
            .sum()
    }

    fn backup_cell(&self, x: usize, y: usize) -> (f64, usize) {
        let idx = cell_idx(x, y);
        let start_v = self.values[cell_idx(START_CELL.0, START_CELL.1)];
        match self.cells[idx] {
            CellKind::Wall => (0.0, 0),
            CellKind::Goal => (self.params.goal_reward + self.params.gamma * start_v, 0),
            CellKind::Hazard => (-self.params.goal_reward + self.params.gamma * start_v, 0),
            CellKind::Normal => (0..4)
                .map(|a| (a, self.q_value(x, y, a)))
                .max_by(|(_, qa), (_, qb)| qa.total_cmp(qb))
                .map_or((0.0, 0), |(a, q)| (q, a)),
        }
    }

    /// Execute one synchronous Bellman optimality backup across all 24 grid states.
    pub fn bellman_sweep(&mut self) {
        let mut next_vals = [0.0; NUM_STATES];
        let mut next_pol = [0usize; NUM_STATES];
        let mut delta = 0.0_f64;
        for y in 0..GRID_H {
            for x in 0..GRID_W {
                let idx = cell_idx(x, y);
                let (v_new, best_a) = self.backup_cell(x, y);
                next_vals[idx] = v_new;
                next_pol[idx] = best_a;
                delta = delta.max((v_new - self.values[idx]).abs());
            }
        }
        self.prev_delta = if self.sweeps >= 1 {
            Some(self.last_delta)
        } else {
            None
        };
        self.last_delta = delta;
        self.sweeps += 1;
        self.values = next_vals;
        self.policy = next_pol;

        let norm = (delta / self.params.goal_reward.abs().max(1.0)).clamp(0.0, 2.0) as f32;
        self.hist_delta[self.hist_head] = norm;
        self.hist_head = (self.hist_head + 1) % HISTORY_LEN;
    }

    fn advance_rollout(&mut self) {
        let kind = self.cells[self.rollout_cell];
        if matches!(kind, CellKind::Goal | CellKind::Hazard | CellKind::Wall) {
            self.rollout_cell = cell_idx(START_CELL.0, START_CELL.1);
            return;
        }
        let rx = self.rollout_cell % GRID_W;
        let ry = self.rollout_cell / GRID_W;
        let act = self.policy[self.rollout_cell];
        self.rollout_cell = step_or_bounce(rx, ry, act, &self.cells);
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let dt = dt_sec.clamp(0.0, 0.05);
        self.steps += 1;
        self.rollout_phase += dt * 2.2;
        while self.rollout_phase >= 1.0 {
            self.rollout_phase -= 1.0;
            self.advance_rollout();
        }
        let hz = f64::from(self.params.sweeps_hz.clamp(1, 30));
        let period = 1.0 / hz;
        self.accum_sec = (self.accum_sec + dt).min(period * 2.0);
        while self.accum_sec >= period {
            self.accum_sec -= period;
            if self.params.gamma >= 1.0 || self.sweeps < 2 || self.last_delta > 1e-8 {
                self.bellman_sweep();
            }
        }
    }

    pub fn contraction_ratio(&self) -> f64 {
        match self.prev_delta {
            Some(prev) if prev > 1e-12 => self.last_delta / prev,
            _ => 0.0,
        }
    }

    pub fn max_abs_value(&self) -> f64 {
        self.values.iter().fold(0.0_f64, |acc, &v| {
            if v.is_finite() {
                acc.max(v.abs())
            } else {
                f64::INFINITY
            }
        })
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !p.gamma.is_finite() || !(0.05..=0.99).contains(&p.gamma) {
            return Err(format!(
                "discount gamma={} >= 1.000 breaks Banach contraction",
                fmt_fixed3(p.gamma)
            ));
        }
        check_param_range_3("slip_prob", p.slip_prob, 0.0, 0.40)?;
        check_param_range_3("step_cost", p.step_cost, -0.50, 0.0)?;
        check_param_range_3("goal_reward", p.goal_reward, 0.20, 10.0)?;
        if !(1..=30).contains(&p.sweeps_hz) {
            return Err(format!("sweeps_hz={} out of 1..=30", p.sweeps_hz));
        }
        let vmax = self.max_abs_value();
        if !vmax.is_finite() || vmax > 1e4 {
            return Err("value function diverged above finite bound".into());
        }
        if let Some(prev) = self.prev_delta {
            if !self.last_delta.is_finite() || self.last_delta > p.gamma * prev + 1e-8 {
                return Err(format!(
                    "Banach contraction violated: ||dV||={} > gamma*prev",
                    fmt_sci1(self.last_delta)
                ));
            }
        }
        Ok(())
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: gamma={} < 1 ||dV||_inf={} ratio={}",
                fmt_fixed3(self.params.gamma),
                fmt_sci1(self.last_delta),
                fmt_fixed3(self.contraction_ratio())
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        let v_start = self.values[cell_idx(START_CELL.0, START_CELL.1)];
        format!(
            "SWEEP {} | V(s0)={} | dV={}",
            self.sweeps,
            fmt_fixed3(v_start),
            fmt_sci1(self.last_delta)
        )
    }
}

/// Project discount factor `gamma < 1` onto `[0.05, 0.99]` and re-converge fixed point `V*`.
pub fn project_and_recover(params: &mut MdpParams, sim: &mut MdpValueIterSim) {
    params.gamma = clamp_f64_or_3(params.gamma, 0.05, 0.99, 0.900);
    params.slip_prob = clamp_f64_or_3(params.slip_prob, 0.0, 0.40, 0.200);
    params.step_cost = clamp_f64_or_3(params.step_cost, -0.50, 0.0, -0.040);
    params.goal_reward = clamp_f64_or_3(params.goal_reward, 0.20, 10.0, 1.000);
    params.sweeps_hz = params.sweeps_hz.clamp(1, 30);

    sim.params = *params;
    sim.reset_values();
    for _ in 0..1600 {
        sim.bellman_sweep();
        if sim.sweeps >= 3 && sim.last_delta <= 1e-4 {
            break;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn banach_contraction_convergence_and_gamma_falsification_recovery_work() {
        let def = MdpParams::default();
        let spec = def.to_spec();
        assert_eq!(MdpParams::from_spec(&spec).unwrap(), def);
        assert!(def.bounds_valid());
        assert!(MdpParams::from_spec("gamma=0.9").is_err());
        assert!(MdpParams::from_spec(
            "bad=1\ngamma=0.9\nslip_prob=0.2\nstep_cost=-0.04\ngoal_reward=1.0\nsweeps_hz=6"
        )
        .is_err());

        let mut sim = MdpValueIterSim::new(MdpScenario::ClassicGrid);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        assert!(sim.invariant_text().starts_with("OK: gamma=0.900 < 1"));

        for _ in 0..80 {
            sim.bellman_sweep();
            assert!(sim.invariant_ok(), "{}", sim.invariant_text());
            assert!(sim
                .prev_delta
                .is_none_or(|prev| sim.last_delta <= sim.params.gamma * prev + 1e-9));
        }
        assert!(sim.last_delta < 1e-3);
        assert!(sim.metric_text().contains("SWEEP"));

        // Edit gamma >= 1.0 -> immediate FALSIFIED: + divergence on sweeps
        let mut non_contract = sim.params;
        non_contract.gamma = 1.050;
        sim.apply_params(non_contract);
        assert!(!sim.invariant_ok());
        assert!(sim
            .invariant_text()
            .starts_with("FALSIFIED: discount gamma=1.050"));
        let v_before = sim.max_abs_value();
        for _ in 0..24 {
            sim.bellman_sweep();
        }
        assert!(sim.max_abs_value() > v_before);

        // Project to verified manifold -> gamma < 1.0 & V* re-converges restoring OK:
        let mut p = sim.params;
        project_and_recover(&mut p, &mut sim);
        assert!(p.gamma < 1.0);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        assert!(sim.invariant_text().starts_with("OK:"));
    }

    #[test]
    fn scenarios_stepping_rollout_and_error_branches_are_covered() {
        let mut sim = MdpValueIterSim::new(MdpScenario::ClassicGrid);
        assert_eq!(sim.scenario.label(), "Scenario: 6x4 Classic Gridworld");
        sim.cycle_scenario();
        assert_eq!(sim.scenario.label(), "Scenario: Stochastic Cliff Walk");
        sim.cycle_scenario();
        assert_eq!(sim.scenario.label(), "Scenario: Twin-Corridor Risk Maze");
        sim.cycle_scenario();
        assert_eq!(sim.scenario, MdpScenario::ClassicGrid);

        // Valid parameter change resets and contracts cleanly
        let mut faster = sim.params;
        faster.gamma = 0.800;
        sim.apply_params(faster);
        assert!(sim.invariant_ok());

        sim.step(0.0);
        sim.step(f64::NAN);
        for _ in 0..240 {
            sim.step(0.05);
        }
        assert!(sim.steps == 240);
        assert!(sim.sweeps > 2);

        // Exercise rollout on Wall cell directly
        sim.rollout_cell = cell_idx(1, 1);
        sim.advance_rollout();
        assert_eq!(sim.rollout_cell, cell_idx(START_CELL.0, START_CELL.1));

        // Cover remaining contract_error branches
        sim.params.sweeps_hz = 0;
        assert!(sim.contract_error().is_err());
        sim.reset();
        sim.values[0] = 2e4;
        assert!(sim.contract_error().is_err());
        sim.reset();
        sim.values[0] = f64::NAN;
        assert!(sim.contract_error().is_err());
        sim.reset();
        sim.prev_delta = Some(0.01);
        sim.last_delta = 0.50;
        assert!(sim.contract_error().is_err());

        // Extreme non-finite parameter recovery
        let mut bad = MdpParams {
            gamma: f64::NAN,
            slip_prob: f64::INFINITY,
            step_cost: 1.0,
            goal_reward: f64::NAN,
            sweeps_hz: 99,
        };
        project_and_recover(&mut bad, &mut sim);
        assert!(sim.invariant_ok());
    }
}

#[cfg(test)]
mod bounds_edges {
    use super::*;

    fn valid_with(gamma: f64, sweeps_hz: i32) -> bool {
        MdpParams {
            gamma,
            sweeps_hz,
            ..MdpParams::default()
        }
        .bounds_valid()
    }

    #[test]
    fn gamma_upper_edge_is_inclusive() {
        assert!(valid_with(0.99, 6));
        assert!(!valid_with(0.991, 6));
    }

    #[test]
    fn gamma_lower_edge_is_inclusive() {
        assert!(valid_with(0.05, 6));
        assert!(!valid_with(0.049, 6));
    }

    #[test]
    fn sweeps_upper_edge_is_inclusive() {
        assert!(valid_with(0.900, 30));
        assert!(!valid_with(0.900, 31));
    }

    #[test]
    fn sweeps_lower_edge_is_inclusive() {
        assert!(valid_with(0.900, 1));
        assert!(!valid_with(0.900, 0));
    }
}
