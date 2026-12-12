//! Conway's Game of Life (`sim-game-of-life-v1`): deterministic Moore B/S rule & finite grid bounds.

use crate::common::{parse_i32_decimal, parse_kv_pairs};

pub const MAX_W: usize = 64;
pub const MAX_H: usize = 36;
pub const DEFAULT_W: i32 = 48;
pub const DEFAULT_H: i32 = 28;
pub const HISTORY_LEN: usize = 96;

const GOSPER_GLIDER_GUN: &[(usize, usize)] = &[
    (1, 5),
    (1, 6),
    (2, 5),
    (2, 6),
    (11, 5),
    (11, 6),
    (11, 7),
    (12, 4),
    (12, 8),
    (13, 3),
    (13, 9),
    (14, 3),
    (14, 9),
    (15, 6),
    (16, 4),
    (16, 8),
    (17, 5),
    (17, 6),
    (17, 7),
    (18, 6),
    (21, 3),
    (21, 4),
    (21, 5),
    (22, 3),
    (22, 4),
    (22, 5),
    (23, 2),
    (23, 6),
    (25, 1),
    (25, 2),
    (25, 6),
    (25, 7),
    (35, 3),
    (35, 4),
    (36, 3),
    (36, 4),
];

const R_PENTOMINO: &[(usize, usize)] = &[(1, 0), (2, 0), (0, 1), (1, 1), (1, 2)];

const PULSAR_OCTANT: &[(usize, usize)] = &[
    (2, 0),
    (3, 0),
    (4, 0),
    (0, 2),
    (5, 2),
    (0, 3),
    (5, 3),
    (0, 4),
    (5, 4),
    (2, 5),
    (3, 5),
    (4, 5),
];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LifeParams {
    pub born_mask: i32,
    pub survive_mask: i32,
    pub tick_hz: i32,
    pub grid_w: i32,
    pub grid_h: i32,
}

impl Default for LifeParams {
    fn default() -> Self {
        Self {
            born_mask: 8,
            survive_mask: 12,
            tick_hz: 12,
            grid_w: DEFAULT_W,
            grid_h: DEFAULT_H,
        }
    }
}

impl LifeParams {
    pub fn to_spec(&self) -> String {
        format!(
            "born_mask={}\nsurvive_mask={}\ntick_hz={}\ngrid_w={}\ngrid_h={}",
            self.born_mask, self.survive_mask, self.tick_hz, self.grid_w, self.grid_h
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["born_mask", "survive_mask", "tick_hz", "grid_w", "grid_h"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_i32_decimal(&val);
        }
        Ok(Self {
            born_mask: slots[0].ok_or("missing/invalid born_mask")?,
            survive_mask: slots[1].ok_or("missing/invalid survive_mask")?,
            tick_hz: slots[2].ok_or("missing/invalid tick_hz")?,
            grid_w: slots[3].ok_or("missing/invalid grid_w")?,
            grid_h: slots[4].ok_or("missing/invalid grid_h")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        (1..=511).contains(&self.born_mask)
            && (self.born_mask & 1) == 0
            && (1..=511).contains(&self.survive_mask)
            && (1..=60).contains(&self.tick_hz)
            && (16..=MAX_W as i32).contains(&self.grid_w)
            && (16..=MAX_H as i32).contains(&self.grid_h)
    }

    pub fn rule_string(&self) -> String {
        let mut out = String::from("B");
        append_mask_digits(&mut out, self.born_mask);
        out.push_str("/S");
        append_mask_digits(&mut out, self.survive_mask);
        out
    }
}

fn append_mask_digits(out: &mut String, mask: i32) {
    if !(1..=511).contains(&mask) {
        out.push('?');
        return;
    }
    for bit in 0..=8 {
        if (mask >> bit) & 1 != 0 {
            out.push((b'0' + bit as u8) as char);
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LifeScenario {
    GliderGun,
    RPentomino,
    Pulsar,
}

impl LifeScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::GliderGun => "Scenario: Gosper Glider Gun",
            Self::RPentomino => "Scenario: R-Pentomino",
            Self::Pulsar => "Scenario: Pulsar + Glider",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::GliderGun => Self::RPentomino,
            Self::RPentomino => Self::Pulsar,
            Self::Pulsar => Self::GliderGun,
        }
    }
}

#[derive(Clone, Debug)]
pub struct GameOfLifeSim {
    pub params: LifeParams,
    pub scenario: LifeScenario,
    pub cells: Vec<u8>,
    pub scratch: Vec<u8>,
    pub steps: u64,
    pub live_count: usize,
    pub births: usize,
    pub deaths: usize,
    pub hist_live: [f32; HISTORY_LEN],
    pub hist_head: usize,
    accum_sec: f64,
}

impl GameOfLifeSim {
    pub fn new(scenario: LifeScenario) -> Self {
        let params = LifeParams::default();
        let mut sim = Self {
            params,
            scenario,
            cells: vec![0u8; MAX_W * MAX_H],
            scratch: vec![0u8; MAX_W * MAX_H],
            steps: 0,
            live_count: 0,
            births: 0,
            deaths: 0,
            hist_live: [0.0; HISTORY_LEN],
            hist_head: 0,
            accum_sec: 0.0,
        };
        sim.seed_scenario();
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

    pub fn apply_params(&mut self, next: LifeParams) {
        self.params = next;
        self.recount_live();
    }

    fn set_cell(&mut self, x: usize, y: usize, val: u8) {
        let in_bounds = x < self.active_w() && y < self.active_h();
        let idx = (y * MAX_W + x).min(self.cells.len() - 1);
        self.cells[idx] = [self.cells[idx], val][usize::from(in_bounds)];
    }

    pub fn active_w(&self) -> usize {
        self.params.grid_w.clamp(1, MAX_W as i32) as usize
    }

    pub fn active_h(&self) -> usize {
        self.params.grid_h.clamp(1, MAX_H as i32) as usize
    }

    fn seed_pulsar_pattern(&mut self, cx: usize, cy: usize) {
        for &(dx, dy) in PULSAR_OCTANT {
            let sx = 6usize.saturating_sub(dx);
            let sy = 6usize.saturating_sub(dy);
            self.set_cell(cx.saturating_sub(sx), cy.saturating_sub(sy), 1);
            self.set_cell(cx + sx, cy.saturating_sub(sy), 1);
            self.set_cell(cx.saturating_sub(sx), cy + sy, 1);
            self.set_cell(cx + sx, cy + sy, 1);
        }
    }

    fn seed_pulsar(&mut self, cx: usize, cy: usize) {
        self.seed_pulsar_pattern(cx, cy);
        for &(gx, gy) in &[(4, 3), (5, 4), (3, 5), (4, 5), (5, 5)] {
            self.set_cell(gx, gy, 1);
        }
    }

    pub fn seed_scenario(&mut self) {
        self.cells.fill(0);
        let w = self.active_w();
        let h = self.active_h();
        match self.scenario {
            LifeScenario::GliderGun => {
                for &(x, y) in GOSPER_GLIDER_GUN {
                    self.set_cell(x + 3, y + 2, 1);
                }
            }
            LifeScenario::RPentomino => {
                let ox = (w / 2).saturating_sub(1);
                let oy = (h / 2).saturating_sub(1);
                for &(x, y) in R_PENTOMINO {
                    self.set_cell(ox + x, oy + y, 1);
                }
            }
            LifeScenario::Pulsar => {
                self.seed_pulsar(w / 2, h / 2);
            }
        }
        self.recount_live();
        let frac = self.live_frac();
        self.hist_live.fill(frac);
        self.hist_head = 0;
    }

    fn live_frac(&self) -> f32 {
        let area = (self.active_w() * self.active_h()).max(1) as f32;
        ((self.live_count as f32) / (area * 0.25)).clamp(0.0, 1.0)
    }

    fn recount_live(&mut self) {
        let (w, h) = (self.active_w(), self.active_h());
        let mut count = 0usize;
        for y in 0..h {
            for x in 0..w {
                if self.cells[y * MAX_W + x] > 0 {
                    count += 1;
                }
            }
        }
        self.live_count = count;
    }

    fn moore_neighbors(&self, x: usize, y: usize, w: usize, h: usize) -> u8 {
        let mut sum = 0u8;
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        let x0 = x.saturating_sub(1);
        let x1 = (x + 1).min(w - 1);
        for ny in y0..=y1 {
            for nx in x0..=x1 {
                if (nx != x || ny != y) && self.cells[ny * MAX_W + nx] > 0 {
                    sum += 1;
                }
            }
        }
        sum
    }

    /// Execute one deterministic cellular automaton generation step.
    pub fn tick_generation(&mut self) {
        let (w, h) = (self.active_w(), self.active_h());
        let born = (self.params.born_mask.max(0) as u32) & 0x1FF;
        let surv = (self.params.survive_mask.max(0) as u32) & 0x1FF;
        self.scratch.fill(0);
        let (mut births, mut deaths, mut live) = (0usize, 0usize, 0usize);

        for y in 0..h {
            for x in 0..w {
                let idx = y * MAX_W + x;
                let alive = self.cells[idx] > 0;
                let n = u32::from(self.moore_neighbors(x, y, w, h));
                let mask = if alive { surv } else { born };
                let next = u8::from(((mask >> n) & 1) != 0);
                self.scratch[idx] = next;
                if next > 0 {
                    live += 1;
                    if !alive {
                        births += 1;
                    }
                } else if alive {
                    deaths += 1;
                }
            }
        }
        core::mem::swap(&mut self.cells, &mut self.scratch);
        self.steps += 1;
        self.births = births;
        self.deaths = deaths;
        self.live_count = live;
        self.hist_live[self.hist_head] = self.live_frac();
        self.hist_head = (self.hist_head + 1) % HISTORY_LEN;
    }

    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let hz = f64::from(self.params.tick_hz.clamp(1, 60));
        let period = 1.0 / hz;
        self.accum_sec = (self.accum_sec + dt_sec.clamp(0.0, 0.05)).min(period * 2.0);
        while self.accum_sec >= period {
            self.accum_sec -= period;
            self.tick_generation();
        }
    }

    pub fn contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        if !(16..=MAX_W as i32).contains(&p.grid_w) || !(16..=MAX_H as i32).contains(&p.grid_h) {
            return Err(format!("grid {}x{} out of bounds", p.grid_w, p.grid_h));
        }
        if !(1..=60).contains(&p.tick_hz) {
            return Err(format!("tick_hz={} out of 1..=60", p.tick_hz));
        }
        if !(1..=511).contains(&p.born_mask) || (p.born_mask & 1) != 0 {
            return Err(format!(
                "born_mask={} invalid Moore rule (must be in 2..=510, no B0)",
                p.born_mask
            ));
        }
        if !(1..=511).contains(&p.survive_mask) {
            return Err(format!(
                "survive_mask={} out of Moore range 1..=511",
                p.survive_mask
            ));
        }
        if self.cells.iter().any(|&c| c > 1) {
            return Err("non-binary cell state > 1 in grid".into());
        }
        Ok(())
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: {} bounds={}x{} live={}",
                self.params.rule_string(),
                self.params.grid_w,
                self.params.grid_h,
                self.live_count
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "GEN {} | LIVE {} | B+{} D-{}",
            self.steps, self.live_count, self.births, self.deaths
        )
    }
}

fn snap_rule_mask(raw: i32, bit_mask: i32, fallback: i32) -> i32 {
    let clean = raw.max(0) & bit_mask;
    if clean == 0 {
        fallback
    } else {
        clean
    }
}

fn sanitize_life_grid(sim: &mut GameOfLifeSim) {
    let (w, h) = (sim.active_w(), sim.active_h());
    for (idx, cell) in sim.cells.iter_mut().enumerate() {
        let in_bounds = (idx % MAX_W) < w && (idx / MAX_W) < h;
        *cell = if in_bounds { (*cell).min(1) } else { 0 };
    }
    sim.recount_live();
    if sim.live_count == 0 || sim.live_count >= (w * h) / 2 {
        sim.seed_scenario();
    }
}

/// Project Moore B/S rule bitmasks and sanitize grid cells back onto the verified Life manifold.
pub fn project_and_recover(params: &mut LifeParams, sim: &mut GameOfLifeSim) {
    params.born_mask = snap_rule_mask(params.born_mask, 0x1FE, 8);
    params.survive_mask = snap_rule_mask(params.survive_mask, 0x1FF, 12);
    params.tick_hz = params.tick_hz.clamp(1, 60);
    params.grid_w = params.grid_w.clamp(16, MAX_W as i32);
    params.grid_h = params.grid_h.clamp(16, MAX_H as i32);
    sim.params = *params;
    sanitize_life_grid(sim);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn glider_gun_evolves_deterministically_and_bounds_hold() {
        let def = LifeParams::default();
        let spec = def.to_spec();
        assert_eq!(LifeParams::from_spec(&spec).unwrap(), def);
        assert_eq!(def.rule_string(), "B3/S23");
        assert!(def.bounds_valid());
        assert!(LifeParams::from_spec("born_mask=8").is_err());
        assert!(LifeParams::from_spec(
            "bad=1\nborn_mask=8\nsurvive_mask=12\ntick_hz=12\ngrid_w=48\ngrid_h=28"
        )
        .is_err());

        let mut sim = GameOfLifeSim::new(LifeScenario::GliderGun);
        assert_eq!(sim.live_count, 36);
        assert!(sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("OK: B3/S23"));

        for _ in 0..90 {
            sim.tick_generation();
            assert!(sim.invariant_ok(), "{}", sim.invariant_text());
        }
        assert!(sim.live_count > 36);
        assert!(sim.metric_text().contains("GEN 90"));

        sim.step(0.0);
        sim.step(f64::NAN);
        sim.step(0.05);
        sim.step(0.05);
        assert!(sim.steps > 90);
    }

    #[test]
    fn invalid_bs_rules_trigger_falsified_and_project_recovers_grid() {
        let mut sim = GameOfLifeSim::new(LifeScenario::GliderGun);

        // Illegal bit >= 9 (1024) triggers FALSIFIED: and snaps cleanly to B3 (8)
        let mut bad = sim.params;
        bad.born_mask = 1024;
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));
        assert_eq!(bad.rule_string(), "B?/S23");

        let mut proj = sim.params;
        project_and_recover(&mut proj, &mut sim);
        assert_eq!(proj.born_mask, 8);
        assert!(sim.invariant_ok(), "{}", sim.invariant_text());

        // B0 rule (9 = B0+B3) floods vacuum, falsifies, and projects back to B3 + re-seeds cleanly
        bad.born_mask = 9;
        sim.apply_params(bad);
        assert!(!sim.invariant_ok());
        sim.tick_generation();
        assert!(sim.live_count > (sim.active_w() * sim.active_h()) / 2);
        let mut proj2 = sim.params;
        project_and_recover(&mut proj2, &mut sim);
        assert_eq!(proj2.born_mask, 8);
        assert!(sim.invariant_ok());

        // Negative masks, invalid grid/tick, non-binary cell -> all falsify and recover
        sim.cells[0] = 7;
        assert!(sim.contract_error().is_err());
        sim.params.survive_mask = 0;
        assert!(sim.contract_error().is_err());
        sim.params.tick_hz = 0;
        assert!(sim.contract_error().is_err());
        sim.params.grid_w = 999;
        assert!(sim.contract_error().is_err());

        let mut extreme = LifeParams {
            born_mask: -5,
            survive_mask: -1,
            tick_hz: 0,
            grid_w: 999,
            grid_h: 5,
        };
        project_and_recover(&mut extreme, &mut sim);
        assert_eq!(
            extreme,
            LifeParams {
                born_mask: 8,
                survive_mask: 12,
                tick_hz: 1,
                grid_w: 64,
                grid_h: 16,
            }
        );
        assert!(sim.invariant_ok());

        // Cover scenario cycling (R-Pentomino and Pulsar) + non-zero cell clamp preservation
        assert_eq!(sim.scenario.label(), "Scenario: Gosper Glider Gun");
        sim.cycle_scenario();
        assert_eq!(sim.scenario.label(), "Scenario: R-Pentomino");
        assert_eq!(sim.live_count, 5);
        sim.cycle_scenario();
        assert_eq!(sim.scenario.label(), "Scenario: Pulsar + Glider");
        assert_eq!(sim.live_count, 53);
        let init_pulsar = sim.cells[MAX_W * 8..MAX_W * 21].to_vec();
        for _ in 0..3 {
            sim.tick_generation();
        }
        assert_eq!(sim.cells[MAX_W * 8..MAX_W * 21], init_pulsar);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, LifeScenario::GliderGun);
    }
}

#[cfg(test)]
mod bounds_valid_pins {
    use super::LifeParams;

    fn base_valid() -> LifeParams {
        let base = LifeParams::default();
        assert!(base.bounds_valid());
        base
    }

    #[test]
    fn born_mask_range_and_parity() {
        let base = base_valid();
        assert!(!LifeParams {
            born_mask: 0,
            ..base
        }
        .bounds_valid());
        assert!(!LifeParams {
            born_mask: 1,
            ..base
        }
        .bounds_valid());
        assert!(LifeParams {
            born_mask: 2,
            ..base
        }
        .bounds_valid());
        assert!(LifeParams {
            born_mask: 508,
            ..base
        }
        .bounds_valid());
        assert!(LifeParams {
            born_mask: 510,
            ..base
        }
        .bounds_valid());
        assert!(!LifeParams {
            born_mask: 511,
            ..base
        }
        .bounds_valid());
        assert!(!LifeParams {
            born_mask: 512,
            ..base
        }
        .bounds_valid());
    }

    #[test]
    fn survive_mask_range() {
        let base = base_valid();
        assert!(!LifeParams {
            survive_mask: 0,
            ..base
        }
        .bounds_valid());
        assert!(LifeParams {
            survive_mask: 1,
            ..base
        }
        .bounds_valid());
        assert!(LifeParams {
            survive_mask: 511,
            ..base
        }
        .bounds_valid());
        assert!(LifeParams {
            survive_mask: 510,
            ..base
        }
        .bounds_valid());
        assert!(!LifeParams {
            survive_mask: 512,
            ..base
        }
        .bounds_valid());
    }

    #[test]
    fn tick_hz_range() {
        let base = base_valid();
        assert!(!LifeParams { tick_hz: 0, ..base }.bounds_valid());
        assert!(LifeParams { tick_hz: 1, ..base }.bounds_valid());
        assert!(LifeParams {
            tick_hz: 60,
            ..base
        }
        .bounds_valid());
        assert!(LifeParams {
            tick_hz: 59,
            ..base
        }
        .bounds_valid());
        assert!(!LifeParams {
            tick_hz: 61,
            ..base
        }
        .bounds_valid());
    }

    #[test]
    fn grid_w_range() {
        let base = base_valid();
        assert!(!LifeParams { grid_w: 15, ..base }.bounds_valid());
        assert!(LifeParams { grid_w: 16, ..base }.bounds_valid());
        assert!(LifeParams { grid_w: 64, ..base }.bounds_valid());
        assert!(LifeParams { grid_w: 63, ..base }.bounds_valid());
        assert!(!LifeParams { grid_w: 65, ..base }.bounds_valid());
    }

    #[test]
    fn grid_h_range() {
        let base = base_valid();
        assert!(!LifeParams { grid_h: 15, ..base }.bounds_valid());
        assert!(LifeParams { grid_h: 16, ..base }.bounds_valid());
        assert!(LifeParams { grid_h: 36, ..base }.bounds_valid());
        assert!(LifeParams { grid_h: 35, ..base }.bounds_valid());
        assert!(!LifeParams { grid_h: 37, ..base }.bounds_valid());
    }
}
