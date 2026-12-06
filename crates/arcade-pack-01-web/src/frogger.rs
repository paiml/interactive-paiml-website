//! Frogger Crossing (`game-frogger-v1`): lane-occupancy exclusion & solvable safe-gap corridor.

use crate::common::{
    fmt_fixed2, parse_f64_decimal, parse_kv_pairs, GameStatus, InputState, Key, Rng,
};

pub const COLS: usize = 13;
pub const COLS_F: f64 = 13.0;
pub const ROWS: usize = 11;
pub const START_X: f64 = 6.5;
pub const START_Y: i32 = 10;
pub const GOAL_COLS: [usize; 5] = [1, 4, 6, 8, 11];
const VEH_LEN: f64 = 1.6;
const LOG_LEN: f64 = 2.8;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FroggerParams {
    pub lane_speed: f64,
    pub min_safe_gap: f64,
    pub hop_cooldown: f64,
    pub lives: u32,
}

impl Default for FroggerParams {
    fn default() -> Self {
        Self {
            lane_speed: 2.20,
            min_safe_gap: 2.40,
            hop_cooldown: 0.12,
            lives: 3,
        }
    }
}

impl FroggerParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "lane_speed={}\nmin_safe_gap={}\nhop_cooldown={}\nlives={}",
            fmt_fixed2(self.lane_speed),
            fmt_fixed2(self.min_safe_gap),
            fmt_fixed2(self.hop_cooldown),
            self.lives
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        let pairs = parse_kv_pairs(raw)?;
        let (mut speed, mut gap, mut cd, mut lives) = (None, None, None, None);
        for (k, v) in pairs {
            match k.as_str() {
                "lane_speed" => speed = parse_f64_decimal(&v),
                "min_safe_gap" => gap = parse_f64_decimal(&v),
                "hop_cooldown" => cd = parse_f64_decimal(&v),
                "lives" => {
                    lives = parse_f64_decimal(&v).and_then(|n| {
                        (n.is_finite() && n >= 0.0 && (n - n.round()).abs() < 1e-9)
                            .then_some(n.round() as u32)
                    });
                }
                other => return Err(format!("unknown key '{other}'")),
            }
        }
        Ok(Self {
            lane_speed: speed.ok_or("missing/invalid lane_speed")?,
            min_safe_gap: gap.ok_or("missing/invalid min_safe_gap")?,
            hop_cooldown: cd.ok_or("missing/invalid hop_cooldown")?,
            lives: lives.ok_or("missing/invalid lives")?,
        })
    }

    pub fn safe_window(&self) -> f64 {
        self.min_safe_gap - self.lane_speed * self.hop_cooldown
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaneKind {
    Goal,
    River,
    Bank,
    Road,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Obstacle {
    pub x: f64,
    pub len: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Lane {
    pub row: i32,
    pub kind: LaneKind,
    pub velocity: f64,
    pub items: Vec<Obstacle>,
}

impl Lane {
    fn contains(&self, fx: f64, half_w: f64) -> bool {
        self.items.iter().any(|ob| {
            [-COLS_F, 0.0, COLS_F].into_iter().any(|shift| {
                let x0 = ob.x + shift;
                let x1 = x0 + ob.len;
                fx + half_w > x0 && fx - half_w < x1
            })
        })
    }

    fn min_gap(&self) -> f64 {
        if self.items.len() < 2 {
            let used: f64 = self.items.iter().map(|o| o.len).sum();
            return (COLS_F - used).max(0.0);
        }
        let mut xs: Vec<(f64, f64)> = self.items.iter().map(|o| (o.x, o.len)).collect();
        xs.sort_by(|a, b| a.0.total_cmp(&b.0));
        let mut min_g = f64::INFINITY;
        for i in 0..xs.len() {
            let (x0, l0) = xs[i];
            let next_x = if i + 1 < xs.len() {
                xs[i + 1].0
            } else {
                xs[0].0 + COLS_F
            };
            min_g = min_g.min(next_x - (x0 + l0));
        }
        min_g
    }
}

fn wrap_x(x: f64) -> f64 {
    let w = x.rem_euclid(COLS_F);
    if w >= COLS_F {
        0.0
    } else {
        w
    }
}

fn build_lanes(params: &FroggerParams, rng: &mut Rng) -> Vec<Lane> {
    let mut lanes = Vec::with_capacity(ROWS);
    let road_gap = params.min_safe_gap.clamp(1.5, 6.0);
    let road_k = ((COLS_F / (VEH_LEN + road_gap)).floor() as usize).clamp(1, 3);
    let river_k = 3usize;

    for row in 0..ROWS as i32 {
        let kind = match row {
            0 => LaneKind::Goal,
            1..=4 => LaneKind::River,
            5 | 10 => LaneKind::Bank,
            _ => LaneKind::Road,
        };
        let speed_mul = 0.78 + 0.14 * f64::from(row % 3);
        let dir = if row % 2 == 0 { 1.0 } else { -1.0 };
        let velocity = match kind {
            LaneKind::Road | LaneKind::River => dir * params.lane_speed * speed_mul,
            LaneKind::Goal | LaneKind::Bank => 0.0,
        };
        let mut items = Vec::new();
        let offset = rng.next_f64() * 2.0;
        if kind == LaneKind::Road {
            let step = COLS_F / (road_k as f64);
            for i in 0..road_k {
                items.push(Obstacle {
                    x: wrap_x(offset + (i as f64) * step),
                    len: VEH_LEN,
                });
            }
        } else if kind == LaneKind::River {
            let step = COLS_F / (river_k as f64);
            for i in 0..river_k {
                items.push(Obstacle {
                    x: wrap_x(offset + (i as f64) * step),
                    len: LOG_LEN,
                });
            }
        }
        lanes.push(Lane {
            row,
            kind,
            velocity,
            items,
        });
    }
    lanes
}

#[derive(Clone, Debug)]
pub struct FroggerGame {
    pub params: FroggerParams,
    pub lanes: Vec<Lane>,
    pub frog_x: f64,
    pub frog_y: i32,
    pub goals_filled: [bool; 5],
    pub lives_left: u32,
    pub score: u32,
    pub high_score: u32,
    pub crossings: u32,
    pub status: GameStatus,
    pub steps: u64,
    pub cooldown_timer: f64,
    rng: Rng,
}

impl FroggerGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, FroggerParams::default())
    }

    pub fn with_params(seed: u64, params: FroggerParams) -> Self {
        let mut rng = Rng::new(seed);
        let lanes = build_lanes(&params, &mut rng);
        Self {
            params,
            lanes,
            frog_x: START_X,
            frog_y: START_Y,
            goals_filled: [false; 5],
            lives_left: params.lives,
            score: 0,
            high_score: 0,
            crossings: 0,
            status: GameStatus::Playing,
            steps: 0,
            cooldown_timer: 0.0,
            rng,
        }
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        let params = self.params;
        *self = Self::with_params(seed, params);
        self.high_score = hi;
    }

    pub fn rebuild_lanes(&mut self) {
        self.lanes = build_lanes(&self.params, &mut self.rng);
    }

    pub fn apply_params(&mut self, next: FroggerParams) {
        self.params = next;
        if next.lane_speed.is_finite() && next.lane_speed > 0.0 {
            for lane in &mut self.lanes {
                let sign = if lane.row % 2 == 0 { 1.0 } else { -1.0 };
                let mul = 0.78 + 0.14 * f64::from(lane.row % 3);
                lane.velocity = match lane.kind {
                    LaneKind::Road | LaneKind::River => sign * next.lane_speed * mul,
                    LaneKind::Goal | LaneKind::Bank => 0.0,
                };
            }
        }
        self.lives_left = self.lives_left.min(next.lives.max(1));
    }

    fn respawn_frog(&mut self) {
        self.frog_x = START_X;
        self.frog_y = START_Y;
    }

    fn lose_life(&mut self) {
        self.lives_left = self.lives_left.saturating_sub(1);
        self.respawn_frog();
        if self.lives_left == 0 {
            self.status = GameStatus::GameOver;
        }
    }

    fn try_goal_landing(&mut self, col: usize) {
        let open_idx = GOAL_COLS
            .iter()
            .position(|&c| c == col)
            .filter(|&i| !self.goals_filled[i]);
        if let Some(idx) = open_idx {
            self.goals_filled[idx] = true;
            self.score += 100;
            self.crossings += 1;
            self.high_score = self.high_score.max(self.score);
            if self.goals_filled.iter().all(|&f| f) {
                self.status = GameStatus::Victory;
            } else {
                self.respawn_frog();
            }
        } else {
            self.frog_y = 1;
        }
    }

    fn apply_hop(&mut self, dx: f64, dy: i32) {
        let next_y = (self.frog_y + dy).clamp(0, START_Y);
        let mut next_x = (self.frog_x + dx).clamp(0.5, COLS_F - 0.5);
        if matches!(next_y, 0 | 5 | 10) {
            let col = (next_x - 0.5).round().clamp(0.0, (COLS - 1) as f64);
            next_x = col + 0.5;
        }
        if next_y > 0 && next_y < self.frog_y {
            self.score += 10;
            self.high_score = self.high_score.max(self.score);
        }
        self.frog_x = next_x;
        self.frog_y = next_y;
        self.cooldown_timer = self.params.hop_cooldown.max(0.04);
        if next_y == 0 {
            let col = (next_x - 0.5).round().clamp(0.0, (COLS - 1) as f64) as usize;
            self.try_goal_landing(col);
        }
    }

    fn lane_safe_at(&self, row: i32, fx: f64, dt_ahead: f64) -> bool {
        let Some(lane) = self.lanes.get(row as usize) else {
            return false;
        };
        let shifted_mid = wrap_x(fx - lane.velocity * dt_ahead);
        let shifted_far = wrap_x(fx - lane.velocity * (dt_ahead * 2.2));
        match lane.kind {
            LaneKind::Bank => true,
            LaneKind::Goal => {
                let col = (fx - 0.5).round().clamp(0.0, (COLS - 1) as f64) as usize;
                GOAL_COLS
                    .iter()
                    .position(|&c| c == col)
                    .is_some_and(|i| !self.goals_filled[i])
            }
            LaneKind::Road => {
                !lane.contains(fx, 0.44)
                    && !lane.contains(shifted_mid, 0.44)
                    && !lane.contains(shifted_far, 0.44)
            }
            LaneKind::River => {
                let future_x = fx + lane.velocity * 0.45;
                (0.9..=COLS_F - 0.9).contains(&future_x) && lane.contains(fx, -0.15)
            }
        }
    }

    fn ai_river_edge_hop(&self, velocity: f64, look: f64) -> Option<(f64, i32)> {
        let side_dx = if velocity < 0.0 && self.frog_x < 1.1 {
            1.0
        } else if velocity > 0.0 && self.frog_x > COLS_F - 1.1 {
            -1.0
        } else {
            return None;
        };
        if self.lane_safe_at(self.frog_y, self.frog_x + side_dx, look) {
            return Some((side_dx, 0));
        }
        if self.lane_safe_at(self.frog_y + 1, self.frog_x, look) {
            return Some((0.0, 1));
        }
        None
    }

    fn ai_lane_hop(&self, lane: &Lane, look: f64) -> Option<(f64, i32)> {
        match lane.kind {
            LaneKind::Road => {
                let unsafe_here = !self.lane_safe_at(self.frog_y, self.frog_x, look);
                let safe_back = self.lane_safe_at(self.frog_y + 1, self.frog_x, look);
                (unsafe_here && safe_back).then_some((0.0, 1))
            }
            LaneKind::Bank if self.frog_x < 2.5 || self.frog_x > COLS_F - 2.5 => {
                let step = if self.frog_x < START_X { 1.0 } else { -1.0 };
                Some((step, 0))
            }
            _ => None,
        }
    }

    fn ai_periodic_nudge(&self, look: f64) -> Option<(f64, i32)> {
        if self.steps % 120 <= 110 {
            return None;
        }
        let alt = if (self.steps / 120).is_multiple_of(2) {
            1.0
        } else {
            -1.0
        };
        let nx = self.frog_x + alt;
        let in_bounds = (0.6..=COLS_F - 0.6).contains(&nx);
        (in_bounds && self.lane_safe_at(self.frog_y, nx, look)).then_some((alt, 0))
    }

    fn ai_choose_hop(&self) -> Option<(f64, i32)> {
        let look = self.params.hop_cooldown.clamp(0.04, 0.35);
        if self.frog_y > 0 && self.lane_safe_at(self.frog_y - 1, self.frog_x, look) {
            return Some((0.0, -1));
        }
        if let Some(lane) = self.lanes.get(self.frog_y as usize) {
            if lane.kind == LaneKind::River {
                return self.ai_river_edge_hop(lane.velocity, look);
            }
            if let Some(hop) = self.ai_lane_hop(lane, look) {
                return Some(hop);
            }
        }
        self.ai_periodic_nudge(look)
    }

    fn advance_lanes(&mut self, dt: f64) {
        for lane in &mut self.lanes {
            for ob in &mut lane.items {
                ob.x = wrap_x(ob.x + lane.velocity * dt);
            }
        }
    }

    fn check_pre_hop_hazard(&mut self, dt: f64) -> bool {
        let Some(lane) = self.lanes.get(self.frog_y as usize) else {
            return false;
        };
        let died = match lane.kind {
            LaneKind::River => {
                self.frog_x += lane.velocity * dt;
                self.frog_x < 0.25
                    || self.frog_x > COLS_F - 0.25
                    || !lane.contains(self.frog_x, 0.28)
            }
            LaneKind::Road => lane.contains(self.frog_x, 0.36),
            LaneKind::Goal | LaneKind::Bank => false,
        };
        if died {
            self.lose_life();
        }
        died
    }

    fn check_post_hop_hazard(&mut self) {
        let Some(lane) = self.lanes.get(self.frog_y as usize) else {
            return;
        };
        let hit_road = lane.kind == LaneKind::Road && lane.contains(self.frog_x, 0.36);
        let fell_river = lane.kind == LaneKind::River && !lane.contains(self.frog_x, 0.28);
        if hit_road || fell_river {
            self.lose_life();
        }
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.advance_lanes(dt);
        if self.check_pre_hop_hazard(dt) {
            return;
        }
        self.cooldown_timer = (self.cooldown_timer - dt).max(0.0);
        if self.cooldown_timer <= 0.0 {
            let hop = if ai_mode {
                self.ai_choose_hop()
            } else {
                human_hop(input)
            };
            if let Some((dx, dy)) = hop {
                self.apply_hop(dx, dy);
            }
        }
        self.check_post_hop_hazard();
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_param_range("lane_speed", p.lane_speed, 0.5, 6.0)?;
        check_param_range("min_safe_gap", p.min_safe_gap, 1.5, 6.0)?;
        check_param_range("hop_cooldown", p.hop_cooldown, 0.04, 0.35)?;
        if !(1..=5).contains(&p.lives) {
            return Err(format!("lives={} out of 1..=5", p.lives));
        }
        let win = p.safe_window();
        if !win.is_finite() || win < 1.0 - 1e-9 {
            return Err(format!(
                "safe_window={} < 1.00 (gap={}, speed={})",
                fmt_fixed2(win),
                fmt_fixed2(p.min_safe_gap),
                fmt_fixed2(p.lane_speed)
            ));
        }
        Ok(())
    }

    fn lanes_contract_error(&self) -> Result<(), String> {
        let min_gap = self.params.min_safe_gap;
        for lane in &self.lanes {
            if lane.kind == LaneKind::Road && lane.min_gap() + 1e-6 < min_gap {
                return Err(format!("road lane {} gap < min_safe_gap", lane.row));
            }
            if lane.kind == LaneKind::River && (lane.items.is_empty() || lane.min_gap() <= 0.0) {
                return Err(format!("river lane {} log occupancy invalid", lane.row));
            }
        }
        Ok(())
    }

    fn frog_contract_error(&self) -> Result<(), String> {
        if !self.frog_x.is_finite()
            || !(0.0..=COLS_F).contains(&self.frog_x)
            || !(0..ROWS as i32).contains(&self.frog_y)
        {
            return Err("frog out of playfield bounds".into());
        }
        if self.status == GameStatus::Playing
            && self
                .lanes
                .get(self.frog_y as usize)
                .is_some_and(|l| l.kind == LaneKind::Road && l.contains(self.frog_x, 0.36))
        {
            return Err("frog overlaps road vehicle".into());
        }
        Ok(())
    }

    /// Evaluate the Frogger contract. Returns `Ok(())` or an ASCII falsification reason.
    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        self.lanes_contract_error()?;
        self.frog_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: gap={} >= 1.50 window={} >= 1.00",
                fmt_fixed2(self.params.min_safe_gap),
                fmt_fixed2(self.params.safe_window())
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | LIVES {} | PADS {}/5 | {mode}",
            self.score,
            self.lives_left,
            self.goals_filled.iter().filter(|&&f| f).count()
        )
    }
}

fn human_hop(input: InputState) -> Option<(f64, i32)> {
    const BINDINGS: [(Key, (f64, i32)); 4] = [
        (Key::Up, (0.0, -1)),
        (Key::Down, (0.0, 1)),
        (Key::Left, (-1.0, 0)),
        (Key::Right, (1.0, 0)),
    ];
    BINDINGS
        .into_iter()
        .find_map(|(key, delta)| input.was_pressed(key).then_some(delta))
}

fn check_param_range(name: &str, val: f64, lo: f64, hi: f64) -> Result<(), String> {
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

/// Project both parameters and dynamical game state onto the verified Frogger safe-gap manifold.
pub fn project_and_recover(params: &mut FroggerParams, game: &mut FroggerGame) {
    params.hop_cooldown = quantize_2(if params.hop_cooldown.is_finite() {
        params.hop_cooldown.clamp(0.04, 0.35)
    } else {
        0.12
    });
    params.lane_speed = quantize_2(if params.lane_speed.is_finite() {
        params.lane_speed.clamp(0.5, 6.0)
    } else {
        2.20
    });
    params.min_safe_gap = quantize_2(if params.min_safe_gap.is_finite() {
        params.min_safe_gap.clamp(1.5, 6.0)
    } else {
        2.40
    });
    let min_req = params.lane_speed * params.hop_cooldown + 1.0;
    if params.safe_window() < 1.0 - 1e-9 {
        params.min_safe_gap = ((min_req * 100.0).ceil() / 100.0).clamp(1.5, 6.0);
    }
    params.lives = params.lives.clamp(1, 5);

    game.params = *params;
    game.rebuild_lanes();
    game.respawn_frog();
    game.lives_left = game.lives_left.clamp(1, params.lives);
    game.cooldown_timer = 0.0;
    game.status = GameStatus::Playing;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spec_roundtrip_validation_and_projection_recover_from_any_violation() {
        let def = FroggerParams::default();
        let spec = def.to_spec();
        assert_eq!(FroggerParams::from_spec(&spec).unwrap(), def);
        assert!(FroggerParams::from_spec("lane_speed=2.0").is_err());
        assert!(FroggerParams::from_spec(
            "bad=1\nlane_speed=2\nmin_safe_gap=2\nhop_cooldown=0.1\nlives=3"
        )
        .is_err());

        let mut g = FroggerGame::new(8008);
        assert!(g.invariant_ok());
        assert!(g.invariant_text().starts_with("OK:"));

        // Break safe gap -> FALSIFIED:
        g.apply_params(FroggerParams {
            lane_speed: 2.2,
            min_safe_gap: 0.5,
            hop_cooldown: 0.12,
            lives: 3,
        });
        assert!(!g.invariant_ok());
        assert!(g.invariant_text().starts_with("FALSIFIED:"));

        // Project and recover -> OK:
        let mut p = g.params;
        project_and_recover(&mut p, &mut g);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
        assert!(g.invariant_text().starts_with("OK:"));

        // Non-finite & extreme speed projection
        let mut extreme = FroggerParams {
            lane_speed: f64::NAN,
            min_safe_gap: f64::INFINITY,
            hop_cooldown: f64::NAN,
            lives: 99,
        };
        project_and_recover(&mut extreme, &mut g);
        assert!(g.invariant_ok());

        let mut fast = FroggerParams {
            lane_speed: 20.0,
            min_safe_gap: 0.2,
            hop_cooldown: 0.9,
            lives: 0,
        };
        project_and_recover(&mut fast, &mut g);
        assert!(g.invariant_ok());

        // Regression test: to_spec() quantization preserves OK: across from_spec roundtrips.
        let mut ceil_case = FroggerParams {
            lane_speed: 3.42,
            min_safe_gap: 1.00,
            hop_cooldown: 0.31,
            lives: 3,
        };
        project_and_recover(&mut ceil_case, &mut g);
        let serialized = ceil_case.to_spec();
        let reparsed = FroggerParams::from_spec(&serialized).expect("reparsed spec");
        g.apply_params(reparsed);
        assert!(g.invariant_ok(), "{}", g.invariant_text());
    }

    #[test]
    fn ai_crosses_lanes_and_human_controls_and_collisions_work() {
        let mut g = FroggerGame::new(8008);
        for _ in 0..6000 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok(), "{}", g.invariant_text());
        }
        assert!(g.score >= 100 && g.crossings >= 1);
        assert!(g.metric_text(true).contains("AI"));

        // Human inputs across all 4 directions + landing between goal lily pads
        g.reset(8008);
        assert!(g.metric_text(false).contains("HUMAN"));
        for k in [Key::Up, Key::Left, Key::Right, Key::Down] {
            let mut inp = InputState::default();
            inp.set_key(k, true);
            g.cooldown_timer = 0.0;
            g.step(0.016, false, inp);
        }
        g.lanes[1].items = vec![Obstacle { x: 0.0, len: 2.8 }];
        g.frog_y = 1;
        g.frog_x = 0.5;
        g.cooldown_timer = 0.0;
        let mut up = InputState::default();
        up.set_key(Key::Up, true);
        g.step(0.0, false, up);
        assert_eq!(g.frog_y, 1);

        // Force river miss, road collision, and post-hop road collision
        g.reset(8008);
        g.frog_y = 2;
        g.frog_x = 0.1;
        g.step(0.016, false, InputState::default());
        assert_eq!(g.lives_left, 2);

        g.frog_y = 7;
        g.frog_x = g.lanes[7].items[0].x + 0.5;
        g.step(0.0, false, InputState::default());
        assert_eq!(g.lives_left, 1);

        // Step directly into road car
        g.frog_y = 8;
        g.frog_x = g.lanes[7].items[0].x + 0.5;
        g.cooldown_timer = 0.0;
        g.step(0.0, false, up);
        assert_eq!(g.lives_left, 0);
        assert_eq!(g.status, GameStatus::GameOver);
        assert!(g.contract_error().is_ok());

        // Victory after filling 4 pads and landing on 5th
        g.reset(8008);
        g.goals_filled = [true, true, true, true, false];
        g.frog_y = 1;
        g.frog_x = GOAL_COLS[4] as f64 + 0.5;
        g.cooldown_timer = 0.0;
        g.step(0.016, false, up);
        assert_eq!(g.status, GameStatus::Victory);
        g.step(0.016, true, InputState::default());
    }

    #[test]
    fn edge_cases_ai_helpers_and_contract_errors_are_covered() {
        assert_eq!(wrap_x(-1e-18), 0.0);
        let single_car = Lane {
            row: 6,
            kind: LaneKind::Road,
            velocity: 1.0,
            items: vec![Obstacle {
                x: 1.0,
                len: VEH_LEN,
            }],
        };
        assert!(single_car.min_gap() > 10.0);

        let mut g = FroggerGame::new(8008);
        g.apply_params(FroggerParams {
            lane_speed: 0.0,
            min_safe_gap: 2.4,
            hop_cooldown: 0.12,
            lives: 3,
        });
        assert!(!g.lane_safe_at(99, 6.5, 0.1));

        g = FroggerGame::new(8008);
        // Exercise AI river edge recovery & bank recentering & periodic nudge
        g.lanes[3].items = vec![Obstacle { x: 0.2, len: 2.8 }];
        g.lanes[4].items = vec![Obstacle { x: 0.0, len: 2.8 }];
        g.lanes[2].items.clear();
        g.frog_y = 3;
        g.frog_x = 0.8;
        assert_eq!(g.ai_choose_hop(), Some((1.0, 0)));
        g.lanes[3].items = vec![Obstacle { x: 0.2, len: 0.9 }];
        assert_eq!(g.ai_choose_hop(), Some((0.0, 1)));
        g.lanes[4].items.clear();
        assert_eq!(g.ai_choose_hop(), None);

        g.lanes[2].items = vec![Obstacle { x: 9.5, len: 3.2 }];
        g.lanes[1].items.clear();
        g.frog_y = 2;
        g.frog_x = 12.0;
        assert_eq!(g.ai_choose_hop(), Some((-1.0, 0)));
        g.lanes[2].items = vec![Obstacle { x: 11.8, len: 0.9 }];
        g.lanes[3].items = vec![Obstacle { x: 10.0, len: 2.8 }];
        assert_eq!(g.ai_choose_hop(), Some((0.0, 1)));
        g.lanes[3].items.clear();
        assert_eq!(g.ai_choose_hop(), None);

        g.lanes[4].items.clear();
        g.frog_y = 5;
        g.frog_x = 1.5;
        assert_eq!(g.ai_choose_hop(), Some((1.0, 0)));
        g.frog_x = 11.5;
        assert_eq!(g.ai_choose_hop(), Some((-1.0, 0)));

        g.frog_y = 10;
        g.frog_x = 6.5;
        g.lanes[9].items = vec![Obstacle { x: 5.5, len: 2.5 }];
        g.steps = 115;
        assert_eq!(g.ai_choose_hop(), Some((1.0, 0)));
        g.steps = 235;
        assert_eq!(g.ai_choose_hop(), Some((-1.0, 0)));

        // Out-of-bounds frog_y in step & ai_choose_hop hits None lane cleanly
        g.frog_y = 99;
        assert_eq!(g.ai_choose_hop(), None);
        g.step(0.016, false, InputState::default());

        g = FroggerGame::new(8008);
        g.params.lane_speed = 9.0;
        assert!(g.contract_error().is_err());
        g.params = FroggerParams::default();
        g.params.hop_cooldown = 0.9;
        assert!(g.contract_error().is_err());
        g.params = FroggerParams::default();
        g.params.lives = 0;
        assert!(g.contract_error().is_err());
        g.params = FroggerParams::default();
        g.params.lane_speed = 5.5;
        g.params.hop_cooldown = 0.35;
        assert!(g.contract_error().is_err());
        g.params = FroggerParams::default();
        let x0 = g.lanes[6].items[0].x + 0.2;
        g.lanes[6].items.push(Obstacle {
            x: x0,
            len: VEH_LEN,
        });
        assert!(g.contract_error().is_err());
        g.rebuild_lanes();
        g.lanes[1].items.clear();
        assert!(g.contract_error().is_err());
        g.rebuild_lanes();
        g.frog_y = 6;
        g.frog_x = g.lanes[6].items[0].x + 0.5;
        assert!(g.contract_error().is_err());
        g.frog_x = -1.0;
        assert!(g.contract_error().is_err());
    }
}
