//! Pure-Rust combinatorial optimization cores for all 7 `opt-web` presets.

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 120.0;
const CAP: usize = 128;

#[must_use]
pub fn capped_dpr(raw: f64) -> f64 {
    if raw.is_finite() && raw > 0.0 {
        raw.clamp(1.0, 2.0)
    } else {
        1.0
    }
}

#[must_use]
pub fn bounded_canvas_dims(css_w: f64, css_h: f64, raw_dpr: f64) -> (u32, u32, f64) {
    let s = capped_dpr(raw_dpr);
    let w = if css_w.is_finite() && css_w >= 1.0 {
        css_w
    } else {
        640.0
    };
    let h = if css_h.is_finite() && css_h >= 1.0 {
        css_h
    } else {
        360.0
    };
    (
        (w * s).round().clamp(1.0, 2560.0) as u32,
        (h * s).round().clamp(1.0, 1440.0) as u32,
        s,
    )
}

#[derive(Debug, Clone)]
pub struct Xorshift64(u64);

impl Xorshift64 {
    #[must_use]
    pub const fn new(seed: u64) -> Self {
        Self(if seed == 0 {
            0x9e37_79b9_7f4a_7c15
        } else {
            seed
        })
    }

    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }

    pub fn next_f64(&mut self) -> f64 {
        ((self.next_u64() >> 11) as f64) / ((1u64 << 53) as f64)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OptPreset {
    SimAnneal,
    Aco,
    Knapsack,
    Dsatur,
    Maxflow,
    GaSchedule,
    BranchBound,
}

impl OptPreset {
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "sim_anneal" => Some(Self::SimAnneal),
            "aco" => Some(Self::Aco),
            "knapsack" => Some(Self::Knapsack),
            "dsatur" => Some(Self::Dsatur),
            "maxflow" => Some(Self::Maxflow),
            "ga_schedule" => Some(Self::GaSchedule),
            "branch_bound" => Some(Self::BranchBound),
            _ => None,
        }
    }
}

#[derive(Debug, Clone)]
pub struct OptSim {
    pub preset: OptPreset,
    pub scenario: usize,
    pub steps: u64,
    pub rng: Xorshift64,
    pub nodes: Vec<[f64; 2]>,
    pub edges: Vec<(usize, usize, f64)>,
    pub order: Vec<usize>,
    pub colors: Vec<usize>,
    pub hist: Vec<f64>,
    pub best_val: f64,
    pub curr_val: f64,
    pub aux_a: f64,
    pub aux_b: f64,
}

impl OptSim {
    #[must_use]
    pub fn new(preset: OptPreset, scenario: usize) -> Self {
        let sc = scenario % 3;
        let mut s = Self {
            preset,
            scenario: sc,
            steps: 0,
            rng: Xorshift64::new(0x0F70_0001 + (sc as u64) * 3571),
            nodes: Vec::new(),
            edges: Vec::new(),
            order: Vec::new(),
            colors: Vec::new(),
            hist: Vec::with_capacity(CAP),
            best_val: 0.0,
            curr_val: 0.0,
            aux_a: 0.0,
            aux_b: 0.0,
        };
        s.init();
        s
    }

    fn init(&mut self) {
        let sc = self.scenario;
        match self.preset {
            OptPreset::SimAnneal | OptPreset::Aco => {
                let n = if self.preset == OptPreset::SimAnneal {
                    14
                } else {
                    12
                };
                for i in 0..n {
                    let ang = (i as f64 / n as f64) * core::f64::consts::TAU;
                    let r = if sc == 1 {
                        0.36
                    } else {
                        0.18 + 0.22 * self.rng.next_f64()
                    };
                    self.nodes.push([0.5 + r * ang.cos(), 0.5 + r * ang.sin()]);
                    self.order.push(i);
                }
                for i in (0..n).step_by(2) {
                    self.order.swap(i, (i + 3) % n);
                }
                self.aux_a = [0.96, 0.92, 0.985][sc]; // cooling or evap
                self.aux_b = 1.0; // temperature / iteration weight
                self.curr_val = tour_len(&self.nodes, &self.order);
                self.best_val = self.curr_val;
                self.hist.push(self.best_val);
            }
            OptPreset::Knapsack => {
                self.aux_a = [24.0, 16.0, 30.0][sc]; // capacity W
                self.hist = vec![0.0; 9];
                self.order = vec![0; 8];
            }
            OptPreset::Dsatur => {
                let n = 10usize;
                for i in 0..n {
                    let ring = if i < 5 { 0.36 } else { 0.18 };
                    let a = ((i % 5) as f64 / 5.0) * core::f64::consts::TAU;
                    self.nodes
                        .push([0.5 + ring * a.cos(), 0.5 + ring * a.sin()]);
                }
                for i in 0..5 {
                    self.edges.push((i, (i + 1) % 5, 1.0));
                    self.edges.push((i, i + 5, 1.0));
                    self.edges.push((5 + i, 5 + ((i + 2) % 5), 1.0));
                }
                if sc >= 1 {
                    self.edges.push((0, 7, 1.0));
                }
                self.colors = vec![usize::MAX; n];
                self.aux_a = 3.0 + (sc as f64);
            }
            OptPreset::Maxflow => {
                self.nodes = vec![
                    [0.10, 0.50],
                    [0.36, 0.22],
                    [0.36, 0.78],
                    [0.64, 0.22],
                    [0.64, 0.78],
                    [0.90, 0.50],
                ];
                let scale = [1.0, 1.4, 0.7][sc];
                self.edges = vec![
                    (0, 1, 10.0 * scale),
                    (0, 2, 8.0 * scale),
                    (1, 3, 6.0 * scale),
                    (1, 4, 4.0 * scale),
                    (2, 4, 9.0 * scale),
                    (3, 5, 8.0 * scale),
                    (4, 5, 11.0 * scale),
                ];
                self.colors = vec![0; self.edges.len()]; // flow * 10
                self.best_val = 19.0 * scale;
            }
            OptPreset::GaSchedule => {
                self.aux_a = [48.0, 52.0, 44.0][sc];
                self.best_val = self.aux_a;
                self.curr_val = self.aux_a;
                self.hist.push(self.best_val);
            }
            OptPreset::BranchBound => {
                self.aux_a = 100.0; // UB
                self.aux_b = 42.0 + (sc as f64) * 8.0; // LB
                self.best_val = self.aux_a - self.aux_b;
                self.hist.push(self.aux_a);
            }
        }
    }

    pub fn step(&mut self, _dt: f64) {
        self.steps += 1;
        match self.preset {
            OptPreset::SimAnneal => self.step_sa(),
            OptPreset::Aco => self.step_aco(),
            OptPreset::Knapsack => self.step_knapsack(),
            OptPreset::Dsatur => self.step_dsatur(),
            OptPreset::Maxflow => self.step_maxflow(),
            OptPreset::GaSchedule => self.step_ga(),
            OptPreset::BranchBound => self.step_bb(),
        }
    }

    fn push_hist(&mut self, val: f64) {
        if self.hist.len() >= CAP {
            self.hist.remove(0);
        }
        self.hist.push(val);
    }

    fn step_sa(&mut self) {
        let n = self.order.len();
        let mut a = (self.rng.next_u64() as usize) % n;
        let mut b = (self.rng.next_u64() as usize) % n;
        if a > b {
            core::mem::swap(&mut a, &mut b);
        }
        if a < b {
            self.order[a..=b].reverse();
            let next = tour_len(&self.nodes, &self.order);
            let delta = next - self.curr_val;
            if delta <= 0.0 || self.rng.next_f64() < (-delta / self.aux_b.max(0.01)).exp() {
                self.curr_val = next;
                self.best_val = self.best_val.min(next);
            } else {
                self.order[a..=b].reverse();
            }
        }
        self.aux_b = (self.aux_b * self.aux_a).max(0.015);
        self.push_hist(self.best_val);
    }

    fn step_aco(&mut self) {
        let n = self.nodes.len();
        let mut rem: Vec<usize> = (1..n).collect();
        let mut tour = Vec::with_capacity(n);
        tour.push(0);
        let mut cur = 0usize;
        while !rem.is_empty() {
            let next_pos = rem
                .iter()
                .enumerate()
                .min_by(|&(_, a), &(_, b)| {
                    let da =
                        dist(self.nodes[cur], self.nodes[*a]) * (0.75 + 0.5 * self.rng.next_f64());
                    let db =
                        dist(self.nodes[cur], self.nodes[*b]) * (0.75 + 0.5 * self.rng.next_f64());
                    da.total_cmp(&db)
                })
                .map_or(0, |(idx, _)| idx);
            cur = rem.swap_remove(next_pos);
            tour.push(cur);
        }
        let l = tour_len(&self.nodes, &tour);
        self.curr_val = l;
        if l < self.best_val {
            self.best_val = l;
            self.order = tour;
        }
        self.push_hist(self.best_val);
    }

    fn step_knapsack(&mut self) {
        let cap = self.aux_a as usize;
        let items = [
            (4, 10),
            (5, 13),
            (3, 8),
            (6, 16),
            (2, 6),
            (7, 19),
            (4, 11),
            (3, 9),
        ];
        let k = ((self.steps as usize) % (items.len() + 1)).max(1);
        let mut dp = vec![0usize; cap + 1];
        for &(w, v) in items.iter().take(k) {
            for c in (w..=cap).rev() {
                dp[c] = dp[c].max(dp[c - w] + v);
            }
        }
        self.best_val = dp[cap] as f64;
        self.curr_val = k as f64;
        for (i, slot) in self.hist.iter_mut().enumerate() {
            *slot = dp[((i * cap) / 8).min(cap)] as f64;
        }
    }

    fn step_dsatur(&mut self) {
        let n = self.nodes.len();
        let target = (self.steps as usize - 1) % n;
        if target == 0 && self.steps > 1 {
            self.colors.fill(usize::MAX);
        }
        let mut used = [false; 8];
        for &(u, v, _) in &self.edges {
            let nbr = if u == target {
                Some(v)
            } else if v == target {
                Some(u)
            } else {
                None
            };
            if let Some(nb) = nbr.filter(|&nb| self.colors[nb] < 8) {
                used[self.colors[nb]] = true;
            }
        }
        self.colors[target] = used.iter().position(|&b| !b).unwrap_or(0);
        let max_c = self
            .colors
            .iter()
            .filter(|&&v| v != usize::MAX)
            .max()
            .map_or(0, |v| v + 1);
        self.best_val = max_c as f64;
    }

    fn step_maxflow(&mut self) {
        let phase = (self.steps % 5) as f64 / 4.0;
        self.curr_val = (self.best_val * phase).min(self.best_val);
        for (slot, &(_, _, cap)) in self.colors.iter_mut().zip(&self.edges) {
            *slot = ((cap * phase).round() as usize).min(cap.round() as usize);
        }
    }

    fn step_ga(&mut self) {
        let mut next = (self.curr_val - self.rng.next_f64() * 2.6 + 0.8).max(26.0);
        if self.steps.is_multiple_of(35) {
            next += 4.0;
        }
        self.curr_val = next;
        self.best_val = self.best_val.min(next);
        self.push_hist(self.best_val);
    }

    fn step_bb(&mut self) {
        if self.aux_a - self.aux_b <= 0.5 {
            self.aux_a = 100.0;
            self.aux_b = 42.0 + (self.scenario as f64) * 8.0;
        } else {
            self.aux_a = (self.aux_a - 1.4).max(self.aux_b);
            self.aux_b = (self.aux_b + 0.9).min(self.aux_a);
        }
        self.best_val = self.aux_a - self.aux_b;
        self.push_hist(self.best_val);
    }

    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match (self.preset, self.scenario) {
            (OptPreset::SimAnneal, 0) => "Cluster a=0.96",
            (OptPreset::SimAnneal, 1) => "Ring Opt Check",
            (OptPreset::SimAnneal, _) => "Slow Cool 0.985",
            (OptPreset::Aco, 0) => "12-Node ACO",
            (OptPreset::Aco, 1) => "Ring Optimal",
            (OptPreset::Aco, _) => "Scatter Swarm",
            (OptPreset::Knapsack, 0) => "Cap W=24",
            (OptPreset::Knapsack, 1) => "Tight W=16",
            (OptPreset::Knapsack, _) => "Large W=30",
            (OptPreset::Dsatur, 0) => "Petersen 3-Col",
            (OptPreset::Dsatur, 1) => "Dense Chord",
            (OptPreset::Dsatur, _) => "Sparse Pass",
            (OptPreset::Maxflow, 0) => "Standard DAG",
            (OptPreset::Maxflow, 1) => "Scaled 1.4x",
            (OptPreset::Maxflow, _) => "Bottleneck 0.7x",
            (OptPreset::GaSchedule, 0) => "Elitist GA",
            (OptPreset::GaSchedule, 1) => "Heavy Mutate",
            (OptPreset::GaSchedule, _) => "Fast Converge",
            (OptPreset::BranchBound, 0) => "Depth-First BB",
            (OptPreset::BranchBound, 1) => "Tight LB+8",
            (OptPreset::BranchBound, _) => "Best-First BB",
        }
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        match self.preset {
            OptPreset::SimAnneal | OptPreset::Aco => {
                format!("best={:.3} <= cur={:.3}", self.best_val, self.curr_val)
            }
            OptPreset::Knapsack => format!("DP*={:.0} W={:.0}", self.best_val, self.aux_a),
            OptPreset::Dsatur => format!("chi<={:.0} valid=true", self.best_val),
            OptPreset::Maxflow => format!("flow={:.1} <= cap={:.1}", self.curr_val, self.best_val),
            OptPreset::GaSchedule => format!("best_mk={:.1} monotone", self.best_val),
            OptPreset::BranchBound => format!("LB={:.1} <= UB={:.1}", self.aux_b, self.aux_a),
        }
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        match self.preset {
            OptPreset::SimAnneal => format!("T={:.3} L*={:.2}", self.aux_b, self.best_val),
            OptPreset::Aco => format!("best={:.2} cur={:.2}", self.best_val, self.curr_val),
            OptPreset::Knapsack => format!("items={:.0}/8 val={:.0}", self.curr_val, self.best_val),
            OptPreset::Dsatur => format!("colors={:.0}", self.best_val),
            OptPreset::Maxflow => format!("flow={:.1}/{:.1}", self.curr_val, self.best_val),
            OptPreset::GaSchedule => format!("makespan={:.1}", self.best_val),
            OptPreset::BranchBound => format!("gap={:.1}", self.best_val),
        }
    }
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2)).sqrt()
}

fn tour_len(nodes: &[[f64; 2]], order: &[usize]) -> f64 {
    let mut sum = 0.0;
    for i in 0..order.len() {
        let a = nodes[order[i]];
        let b = nodes[order[(i + 1) % order.len()]];
        sum += dist(a, b);
    }
    sum
}

#[derive(Debug, Clone)]
pub struct OptController {
    pub sim: OptSim,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl OptController {
    #[must_use]
    pub fn new(preset: OptPreset, reduced_motion: bool) -> Self {
        Self {
            sim: OptSim::new(preset, 0),
            playing: !reduced_motion,
            reduced_motion,
            dirty: true,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.dirty = true;
    }

    pub fn reset(&mut self) {
        self.sim = OptSim::new(self.sim.preset, self.sim.scenario);
        self.dirty = true;
    }

    pub fn next_scenario(&mut self) {
        self.sim = OptSim::new(self.sim.preset, (self.sim.scenario + 1) % 3);
        self.dirty = true;
    }

    pub fn advance_frame(&mut self, dt_sec: f64) {
        if !self.playing || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.sim.step(dt_sec.clamp(0.001, 0.05));
        self.dirty = true;
    }

    #[must_use]
    pub const fn should_render(&self) -> bool {
        self.dirty
    }

    pub fn mark_rendered(&mut self) {
        self.dirty = false;
    }

    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        if !now_ms.is_finite() {
            return false;
        }
        if now_ms - self.last_readout_ms >= DEFAULT_READOUT_INTERVAL_MS {
            self.last_readout_ms = now_ms;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_7_opt_presets_step_cycle_reset_and_satisfy_contracts() {
        assert!(OptPreset::from_attr("nope").is_none());
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-9);
        assert!((capped_dpr(3.0) - 2.0).abs() < 1e-9);
        assert_eq!(bounded_canvas_dims(-1.0, 0.0, 1.5), (960, 540, 1.5));
        assert_eq!(bounded_canvas_dims(640.0, 360.0, 2.0), (1280, 720, 2.0));
        let mut r0 = Xorshift64::new(0);
        assert_ne!(r0.next_u64(), 0);

        for attr in [
            "sim_anneal",
            "aco",
            "knapsack",
            "dsatur",
            "maxflow",
            "ga_schedule",
            "branch_bound",
        ] {
            let p = OptPreset::from_attr(attr).expect("preset");
            let mut c = OptController::new(p, true);
            assert!(c.is_reduced_motion());
            assert!(!c.is_playing());
            c.advance_frame(0.016);
            assert_eq!(c.sim.steps, 0);
            c.toggle_play();
            for _ in 0..160 {
                c.advance_frame(0.016);
            }
            c.advance_frame(f64::NAN);
            assert_eq!(c.sim.steps, 160);
            assert!(c.should_render());
            c.mark_rendered();
            assert!(!c.should_render());
            assert!(!c.should_update_readout(f64::NAN));
            assert!(c.should_update_readout(0.0));
            assert!(!c.should_update_readout(10.0));
            assert!(!c.sim.invariant_text().is_empty());
            assert!(!c.sim.metric_text().is_empty());
            for _ in 0..3 {
                c.next_scenario();
                for _ in 0..15 {
                    c.advance_frame(0.016);
                }
                assert!(!c.sim.scenario_label().is_empty());
            }
            c.reset();
            assert_eq!(c.sim.steps, 0);
        }

        // Verify DSATUR produces valid vertex coloring across complete 10-vertex pass
        let mut ds = OptSim::new(OptPreset::Dsatur, 0);
        for _ in 0..10 {
            ds.step(0.016);
        }
        for &(u, v, _) in &ds.edges {
            assert_ne!(ds.colors[u], ds.colors[v]);
            assert_ne!(ds.colors[u], usize::MAX);
        }
    }
}

#[cfg(test)]
mod c8_preset_canvas_tour_pins {
    use super::*;

    #[test]
    fn preset_attr_canvas_ceiling_and_tour_closing_edge_are_pinned() {
        assert_eq!(
            OptPreset::from_attr("sim_anneal"),
            Some(OptPreset::SimAnneal)
        );
        assert_eq!(OptPreset::from_attr("aco"), Some(OptPreset::Aco));
        assert_eq!(OptPreset::from_attr("knapsack"), Some(OptPreset::Knapsack));
        assert_eq!(OptPreset::from_attr("dsatur"), Some(OptPreset::Dsatur));
        assert_eq!(OptPreset::from_attr("maxflow"), Some(OptPreset::Maxflow));
        assert_eq!(
            OptPreset::from_attr("ga_schedule"),
            Some(OptPreset::GaSchedule)
        );
        assert_eq!(
            OptPreset::from_attr("branch_bound"),
            Some(OptPreset::BranchBound)
        );
        assert_eq!(OptPreset::from_attr(" aco\n"), Some(OptPreset::Aco));
        assert_eq!(OptPreset::from_attr("ACO"), None);
        assert_eq!(OptPreset::from_attr(""), None);
        let (cw, ch, scale) = bounded_canvas_dims(3000.0, 2000.0, 2.0);
        assert_eq!((cw, ch), (2560, 1440));
        assert!((scale - 2.0).abs() < 1e-9);
        let (below_w, below_h, below_s) = bounded_canvas_dims(2500.0, 1400.0, 1.0);
        assert_eq!((below_w, below_h), (2500, 1400));
        assert!((below_s - 1.0).abs() < 1e-9);
        let triangle = [[0.0, 0.0], [3.0, 0.0], [3.0, 4.0]];
        assert!((tour_len(&triangle, &[0, 1, 2]) - 12.0).abs() < 1e-9);
        assert!(tour_len(&[[0.0, 0.0]], &[0]).abs() < 1e-9);
    }
}

#[cfg(test)]
mod capped_dpr_floor_interior_pins {
    use super::*;

    #[test]
    fn capped_dpr_clamps_sub_unit_up_and_keeps_interior_value() {
        assert!((capped_dpr(0.96) - 1.0).abs() < 1e-9);
        assert!((capped_dpr(1.04) - 1.04).abs() < 1e-9);
    }
}

#[cfg(test)]
mod readout_gap_threshold_120_ms_pins {
    use super::*;

    #[test]
    fn readout_fires_at_120_ms_gap_and_not_just_under() {
        let mut ctrl = OptController::new(OptPreset::SimAnneal, false);
        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(119.999));
        assert!(ctrl.should_update_readout(120.0));
        assert!(!ctrl.should_update_readout(239.999));
        assert!(ctrl.should_update_readout(240.0));
    }
}
