//! Centipede Arcade (`game-centipede-v1`): segment chain topology & mushroom grid bounds verification.

use crate::common::{
    check_param_range, clamp_f64_or, f64_to_i32_exact, f64_to_u32_exact, fmt_fixed2,
    parse_f64_decimal, parse_kv_pairs, GameStatus, InputState, Key, Rng,
};

pub const GRID_COLS: usize = 24;
pub const GRID_ROWS: usize = 16;
pub const PLAYER_MIN_ROW: usize = 12;
pub const CHAIN_LEN: usize = 12;
pub const MAX_WAVES: u32 = 3;
pub const MAX_BOLTS: usize = 2;
const PLAYER_SPEED: f64 = 12.0;
const FIRE_COOLDOWN: f64 = 0.16;
const MAX_CENTIPEDE_SPEED: f64 = 16.0;

/// Editable parameters for Centipede Arcade (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CentipedeParams {
    pub centipede_speed: f64,
    pub link_stride: i32,
    pub mushroom_count: u32,
    pub bolt_speed: f64,
    pub lives: u32,
}

impl Default for CentipedeParams {
    fn default() -> Self {
        Self {
            centipede_speed: 8.00,
            link_stride: 1,
            mushroom_count: 24,
            bolt_speed: 22.00,
            lives: 3,
        }
    }
}

impl CentipedeParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "centipede_speed={}\nlink_stride={}\nmushroom_count={}\nbolt_speed={}\nlives={}",
            fmt_fixed2(self.centipede_speed),
            self.link_stride,
            self.mushroom_count,
            fmt_fixed2(self.bolt_speed),
            self.lives
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = [
            "centipede_speed",
            "link_stride",
            "mushroom_count",
            "bolt_speed",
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
        Ok(Self {
            centipede_speed: slots[0].ok_or("missing/invalid centipede_speed")?,
            link_stride: slots[1]
                .and_then(f64_to_i32_exact)
                .ok_or("missing/invalid link_stride")?,
            mushroom_count: slots[2]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid mushroom_count")?,
            bolt_speed: slots[3].ok_or("missing/invalid bolt_speed")?,
            lives: slots[4]
                .and_then(f64_to_u32_exact)
                .ok_or("missing/invalid lives")?,
        })
    }
}

/// Doubly-linked centipede segment residing on discrete playfield grid coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Segment {
    pub x: i32,
    pub y: i32,
    pub dir: i32,
    pub descend: i32,
    pub prev: Option<usize>,
    pub next: Option<usize>,
}

/// Grid-bounded mushroom obstacle with 1..=4 hit points.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Mushroom {
    pub x: i32,
    pub y: i32,
    pub hp: u8,
}

/// Active player laser bolt in grid coordinates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bolt {
    pub x: f64,
    pub y: f64,
}

/// Bouncing spider hazard patrolling the lower canopy.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spider {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub active: bool,
    pub timer: f64,
}

impl Default for Spider {
    fn default() -> Self {
        Self {
            x: 2.0,
            y: 12.5,
            vx: 5.5,
            vy: 4.2,
            active: true,
            timer: 0.0,
        }
    }
}

fn in_grid(x: i32, y: i32) -> bool {
    (0..GRID_COLS as i32).contains(&x) && (0..GRID_ROWS as i32).contains(&y)
}

fn in_mushroom_grid(x: i32, y: i32) -> bool {
    (0..GRID_COLS as i32).contains(&x) && (1..GRID_ROWS as i32 - 1).contains(&y)
}

fn clamp_grid_pos(x: i32, y: i32) -> (i32, i32) {
    (
        x.clamp(0, GRID_COLS as i32 - 1),
        y.clamp(0, GRID_ROWS as i32 - 1),
    )
}

fn spawn_chain(len: usize, row: i32) -> Vec<Segment> {
    let count = len.min(GRID_COLS);
    let start_x = GRID_COLS as i32 - 1;
    let mut out = Vec::with_capacity(count);
    for i in 0..count {
        let prev = if i == 0 { None } else { Some(i - 1) };
        let next = if i + 1 >= count { None } else { Some(i + 1) };
        out.push(Segment {
            x: start_x - (count as i32 - 1) + i as i32,
            y: row,
            dir: -1,
            descend: 1,
            prev,
            next,
        });
    }
    out
}

fn generate_mushrooms(count: u32, rng: &mut Rng) -> Vec<Mushroom> {
    let target = (count as usize).min(GRID_COLS * (GRID_ROWS - 3));
    let mut out = Vec::with_capacity(target);
    let mut tries = 0usize;
    while out.len() < target && tries < 600 {
        tries += 1;
        let x = (rng.next_u64() as usize % GRID_COLS) as i32;
        let y = 1 + (rng.next_u64() as usize % (GRID_ROWS - 3)) as i32;
        if (x - 12).abs() <= 1 && y >= PLAYER_MIN_ROW as i32 {
            continue;
        }
        if !out.iter().any(|m: &Mushroom| m.x == x && m.y == y) {
            out.push(Mushroom { x, y, hp: 4 });
        }
    }
    out
}

/// Remove segment `idx`, splitting any chain at that point while preserving remaining indices.
pub fn remove_segment_and_split(segments: &mut Vec<Segment>, idx: usize) {
    let prev = segments[idx].prev;
    let next = segments[idx].next;
    if let Some(p) = prev {
        segments[p].next = None;
    }
    if let Some(n) = next {
        segments[n].prev = None;
    }
    let last = segments.len() - 1;
    segments.swap_remove(idx);
    if idx < last {
        if let Some(lp) = segments[idx].prev {
            segments[lp].next = Some(idx);
        }
        if let Some(ln) = segments[idx].next {
            segments[ln].prev = Some(idx);
        }
    }
}

/// Pure-Rust Centipede Arcade state and chain-topology verification engine.
#[derive(Clone, Debug)]
pub struct CentipedeGame {
    pub params: CentipedeParams,
    pub segments: Vec<Segment>,
    pub mushrooms: Vec<Mushroom>,
    pub bolts: Vec<Bolt>,
    pub spider: Spider,
    pub player_x: f64,
    pub player_y: f64,
    pub fire_cooldown: f64,
    pub step_accum: f64,
    pub wave: u32,
    pub lives_left: u32,
    pub score: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub steps: u64,
    rng: Rng,
}

impl CentipedeGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, CentipedeParams::default())
    }

    fn with_params(seed: u64, params: CentipedeParams) -> Self {
        let mut rng = Rng::new(seed);
        let mushrooms = generate_mushrooms(params.mushroom_count, &mut rng);
        Self {
            params,
            segments: spawn_chain(CHAIN_LEN, 0),
            mushrooms,
            bolts: Vec::new(),
            spider: Spider::default(),
            player_x: 12.0,
            player_y: 14.5,
            fire_cooldown: 0.0,
            step_accum: 0.0,
            wave: 1,
            lives_left: params.lives,
            score: 0,
            high_score: 0,
            status: GameStatus::Playing,
            steps: 0,
            rng,
        }
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::with_params(seed, self.params);
        self.high_score = hi;
    }

    pub fn apply_params(&mut self, next: CentipedeParams) {
        self.params = next;
        self.lives_left = self.lives_left.min(next.lives.max(1));
    }

    fn mushroom_at(&self, x: i32, y: i32) -> Option<usize> {
        self.mushrooms.iter().position(|m| m.x == x && m.y == y)
    }

    /// Number of distinct centipede chains (head nodes).
    pub fn chain_count(&self) -> usize {
        self.segments.iter().filter(|s| s.prev.is_none()).count()
    }

    fn collect_chain_indices(&self, head: usize) -> Vec<usize> {
        let mut chain = Vec::new();
        let mut cur = Some(head);
        let mut guard = 0usize;
        while let Some(idx) = cur {
            if idx >= self.segments.len() || guard >= self.segments.len() {
                break;
            }
            chain.push(idx);
            cur = self.segments[idx].next;
            guard += 1;
        }
        chain
    }

    fn step_one_head(&self, head: Segment) -> (i32, i32, i32, i32) {
        let nx = head.x + head.dir;
        if (0..GRID_COLS as i32).contains(&nx) && self.mushroom_at(nx, head.y).is_none() {
            return (nx, head.y, head.dir, head.descend);
        }
        let mut ndescend = head.descend;
        let mut ny = head.y + ndescend;
        if ny >= GRID_ROWS as i32 {
            ndescend = -1;
            ny = head.y - 1;
        } else if ndescend < 0 && ny < PLAYER_MIN_ROW as i32 {
            ndescend = 1;
            ny = head.y + 1;
        }
        (
            head.x,
            ny.clamp(0, GRID_ROWS as i32 - 1),
            -head.dir,
            ndescend,
        )
    }

    fn advance_centipede_tick(&mut self) {
        let heads: Vec<usize> = self
            .segments
            .iter()
            .enumerate()
            .filter_map(|(i, s)| s.prev.is_none().then_some(i))
            .collect();
        for head in heads {
            let chain = self.collect_chain_indices(head);
            let prev_state: Vec<(i32, i32, i32, i32)> = chain
                .iter()
                .map(|&idx| {
                    let s = self.segments[idx];
                    (s.x, s.y, s.dir, s.descend)
                })
                .collect();
            let (hx, hy, hdir, hdesc) = self.step_one_head(self.segments[head]);
            self.segments[head].x = hx;
            self.segments[head].y = hy;
            self.segments[head].dir = hdir;
            self.segments[head].descend = hdesc;
            for (k, &idx) in chain.iter().enumerate().skip(1) {
                let (px, py, pdir, pdesc) = prev_state[k - 1];
                self.segments[idx].x = px;
                self.segments[idx].y = py;
                self.segments[idx].dir = pdir;
                self.segments[idx].descend = pdesc;
            }
        }
    }

    fn try_spawn_mushroom(&mut self, x: i32, y: i32) {
        if in_mushroom_grid(x, y) && self.mushroom_at(x, y).is_none() {
            self.mushrooms.push(Mushroom { x, y, hp: 4 });
        }
    }

    fn damage_mushroom_at(&mut self, idx: usize) {
        if self.mushrooms[idx].hp <= 1 {
            self.mushrooms.swap_remove(idx);
        } else {
            self.mushrooms[idx].hp -= 1;
        }
        self.score += 5;
        self.high_score = self.high_score.max(self.score);
    }

    fn find_hit_segment(&self, bx: f64, by: f64) -> Option<usize> {
        self.segments.iter().position(|s| {
            (bx - (f64::from(s.x) + 0.5)).abs() <= 0.65
                && (by - (f64::from(s.y) + 0.5)).abs() <= 0.65
        })
    }

    fn hit_segment(&mut self, bx: f64, by: f64) -> bool {
        let Some(seg_idx) = self.find_hit_segment(bx, by) else {
            return false;
        };
        let hit = self.segments[seg_idx];
        let bonus = if hit.prev.is_none() { 100 } else { 10 };
        remove_segment_and_split(&mut self.segments, seg_idx);
        self.try_spawn_mushroom(hit.x, hit.y);
        self.score += bonus;
        self.high_score = self.high_score.max(self.score);
        true
    }

    fn hit_spider(&mut self, bx: f64, by: f64) -> bool {
        let hit = self.spider.active
            && (bx - self.spider.x).abs() <= 0.85
            && (by - self.spider.y).abs() <= 0.85;
        if !hit {
            return false;
        }
        self.spider.active = false;
        self.spider.timer = 2.5;
        self.score += 300;
        self.high_score = self.high_score.max(self.score);
        true
    }

    fn hit_mushroom(&mut self, bx: f64, by: f64) -> bool {
        let gx = (bx.floor() as i32).clamp(0, GRID_COLS as i32 - 1);
        let gy = by.floor() as i32;
        let Some(m_idx) = self.mushroom_at(gx, gy) else {
            return false;
        };
        self.damage_mushroom_at(m_idx);
        true
    }

    fn resolve_bolt(&mut self, bx: f64, by: f64) -> bool {
        by >= 0.0
            && !self.hit_segment(bx, by)
            && !self.hit_spider(bx, by)
            && !self.hit_mushroom(bx, by)
    }

    fn advance_bolts(&mut self, dt: f64) {
        let speed = if self.params.bolt_speed.is_finite() && self.params.bolt_speed > 0.0 {
            self.params.bolt_speed.clamp(6.0, 48.0)
        } else {
            22.0
        };
        let mut active = Vec::with_capacity(self.bolts.len());
        let old = std::mem::take(&mut self.bolts);
        for mut b in old {
            b.y -= speed * dt;
            if self.resolve_bolt(b.x, b.y) {
                active.push(b);
            }
        }
        self.bolts = active;
    }

    fn advance_spider(&mut self, dt: f64) {
        if !self.spider.active {
            self.spider.timer = (self.spider.timer - dt).max(0.0);
            if self.spider.timer <= 0.0 {
                let from_left = self.rng.next_u64().is_multiple_of(2);
                self.spider.x = if from_left {
                    0.8
                } else {
                    GRID_COLS as f64 - 0.8
                };
                self.spider.y = 11.5;
                self.spider.vx = if from_left { 5.5 } else { -5.5 };
                self.spider.vy = 4.2;
                self.spider.active = true;
            }
            return;
        }
        self.spider.x += self.spider.vx * dt;
        self.spider.y += self.spider.vy * dt;
        if self.spider.x < 0.6 || self.spider.x > GRID_COLS as f64 - 0.6 {
            self.spider.x = self.spider.x.clamp(0.6, GRID_COLS as f64 - 0.6);
            self.spider.vx = -self.spider.vx;
        }
        if self.spider.y < 9.5 || self.spider.y > GRID_ROWS as f64 - 0.6 {
            self.spider.y = self.spider.y.clamp(9.5, GRID_ROWS as f64 - 0.6);
            self.spider.vy = -self.spider.vy;
        }
    }

    fn ai_desired_move(&self) -> (f64, f64, bool) {
        let target_x = self
            .segments
            .iter()
            .max_by(|a, b| {
                a.y.cmp(&b.y)
                    .then_with(|| a.prev.is_none().cmp(&b.prev.is_none()))
            })
            .map_or(self.spider.x, |s| f64::from(s.x) + 0.5);
        let threat_y = self
            .segments
            .iter()
            .filter(|s| s.y >= PLAYER_MIN_ROW as i32 - 1)
            .min_by(|a, b| {
                let da = (f64::from(a.x) + 0.5 - self.player_x).abs();
                let db = (f64::from(b.x) + 0.5 - self.player_x).abs();
                da.total_cmp(&db)
            })
            .filter(|s| (f64::from(s.x) + 0.5 - self.player_x).abs() < 2.2)
            .map(|s| f64::from(s.y) + 0.5);

        let dx = if let Some(ty) = threat_y {
            if (ty - self.player_y).abs() < 2.0 {
                if self.player_x < GRID_COLS as f64 * 0.5 {
                    1.0
                } else {
                    -1.0
                }
            } else {
                (target_x - self.player_x).clamp(-1.0, 1.0)
            }
        } else {
            let err = target_x - self.player_x;
            if err.abs() < 0.25 {
                0.0
            } else {
                err.signum()
            }
        };
        let dy = (14.5 - self.player_y).clamp(-1.0, 1.0);
        let fire = (target_x - self.player_x).abs() < 2.6 || self.steps.is_multiple_of(12);
        (dx, dy, fire)
    }

    fn step_player(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        self.fire_cooldown = (self.fire_cooldown - dt).max(0.0);
        let (dx, dy, fire) = if ai_mode {
            self.ai_desired_move()
        } else {
            let hx =
                f64::from(i8::from(input.is_held(Key::Right)) - i8::from(input.is_held(Key::Left)));
            let hy =
                f64::from(i8::from(input.is_held(Key::Down)) - i8::from(input.is_held(Key::Up)));
            (
                hx,
                hy,
                input.is_held(Key::Action) || input.was_pressed(Key::Action),
            )
        };
        self.player_x = (self.player_x + dx * PLAYER_SPEED * dt).clamp(0.5, GRID_COLS as f64 - 0.5);
        self.player_y = (self.player_y + dy * PLAYER_SPEED * dt)
            .clamp(PLAYER_MIN_ROW as f64 + 0.5, GRID_ROWS as f64 - 0.5);
        if fire && self.fire_cooldown <= 0.0 && self.bolts.len() < MAX_BOLTS {
            self.bolts.push(Bolt {
                x: self.player_x,
                y: self.player_y - 0.5,
            });
            self.fire_cooldown = FIRE_COOLDOWN;
        }
    }

    fn player_collided(&self) -> bool {
        let hit_seg = self.segments.iter().any(|s| {
            (self.player_x - (f64::from(s.x) + 0.5)).abs() < 0.72
                && (self.player_y - (f64::from(s.y) + 0.5)).abs() < 0.72
        });
        let hit_spider = self.spider.active
            && (self.player_x - self.spider.x).abs() < 0.80
            && (self.player_y - self.spider.y).abs() < 0.80;
        hit_seg || hit_spider
    }

    fn handle_player_hit(&mut self) {
        self.lives_left = self.lives_left.saturating_sub(1);
        if self.lives_left == 0 {
            self.status = GameStatus::GameOver;
            return;
        }
        self.player_x = 12.0;
        self.player_y = 14.5;
        self.bolts.clear();
        self.segments = spawn_chain(CHAIN_LEN, 0);
        self.spider = Spider::default();
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.step_player(dt, ai_mode, input);
        self.advance_bolts(dt);
        self.advance_spider(dt);

        let speed = if self.params.centipede_speed.is_finite() && self.params.centipede_speed > 0.0
        {
            self.params.centipede_speed.clamp(1.0, 40.0)
        } else {
            8.0
        };
        self.step_accum += speed * dt;
        while self.step_accum >= 1.0 {
            self.step_accum -= 1.0;
            self.advance_centipede_tick();
        }
        if self.segments.is_empty() {
            self.score += 200;
            self.high_score = self.high_score.max(self.score);
            if self.wave >= MAX_WAVES {
                self.status = GameStatus::Victory;
            } else {
                self.wave += 1;
                self.segments = spawn_chain(CHAIN_LEN, 0);
            }
            return;
        }
        if self.player_collided() {
            self.handle_player_hit();
        }
    }

    fn params_contract_error(&self) -> Result<(), String> {
        let p = &self.params;
        check_param_range(
            "centipede_speed",
            p.centipede_speed,
            2.0,
            MAX_CENTIPEDE_SPEED,
        )?;
        if p.link_stride != 1 {
            return Err(format!(
                "link_stride={} breaks chain adjacency (expected 1)",
                p.link_stride
            ));
        }
        if !(6..=48).contains(&p.mushroom_count) {
            return Err(format!("mushroom_count={} out of 6..=48", p.mushroom_count));
        }
        check_param_range("bolt_speed", p.bolt_speed, 10.0, 36.0)?;
        if !(1..=5).contains(&p.lives) {
            return Err(format!("lives={} out of 1..=5", p.lives));
        }
        Ok(())
    }

    fn check_seg_prev(&self, i: usize, s: Segment) -> Result<(), String> {
        let Some(p) = s.prev else {
            return Ok(());
        };
        if p >= self.segments.len() || p == i || self.segments[p].next != Some(i) {
            return Err(format!("segment[{i}] prev link corrupt"));
        }
        Ok(())
    }

    fn check_seg_next(&self, i: usize, s: Segment) -> Result<(), String> {
        let Some(n) = s.next else {
            return Ok(());
        };
        if n >= self.segments.len() || n == i || self.segments[n].prev != Some(i) {
            return Err(format!("segment[{i}] next link corrupt"));
        }
        let dist = s.x.abs_diff(self.segments[n].x) + s.y.abs_diff(self.segments[n].y);
        if dist != 1 {
            return Err(format!("segment[{i}]->{n} gap {dist} != 1"));
        }
        Ok(())
    }

    fn check_one_segment(&self, i: usize, s: Segment) -> Result<(), String> {
        if !in_grid(s.x, s.y) {
            return Err(format!("segment[{i}] ({},{}) out of grid", s.x, s.y));
        }
        self.check_seg_prev(i, s)?;
        self.check_seg_next(i, s)
    }

    fn chain_contract_error(&self) -> Result<(), String> {
        for (i, &s) in self.segments.iter().enumerate() {
            self.check_one_segment(i, s)?;
        }
        let mut visited = vec![false; self.segments.len()];
        for (i, s) in self.segments.iter().enumerate() {
            if s.prev.is_none() {
                for idx in self.collect_chain_indices(i) {
                    visited[idx] = true;
                }
            }
        }
        if visited.iter().any(|&v| !v) {
            return Err("segment cycle detected".into());
        }
        Ok(())
    }

    fn mushroom_contract_error(&self) -> Result<(), String> {
        for (i, m) in self.mushrooms.iter().enumerate() {
            if !in_mushroom_grid(m.x, m.y) || !(1..=4).contains(&m.hp) {
                return Err(format!("mushroom[{i}] ({},{}) invalid", m.x, m.y));
            }
            if self.mushrooms[..i].iter().any(|o| o.x == m.x && o.y == m.y) {
                return Err(format!("duplicate mushroom at ({},{})", m.x, m.y));
            }
        }
        Ok(())
    }

    fn player_bounds_error(&self) -> Result<(), String> {
        if !self.player_x.is_finite()
            || !self.player_y.is_finite()
            || !(0.0..=GRID_COLS as f64).contains(&self.player_x)
            || !(PLAYER_MIN_ROW as f64..=GRID_ROWS as f64).contains(&self.player_y)
        {
            return Err("player out of lower canopy bounds".into());
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.params_contract_error()?;
        self.chain_contract_error()?;
        self.mushroom_contract_error()?;
        self.player_bounds_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => format!(
                "OK: chains={} len={} speed={} step<=1",
                self.chain_count(),
                self.segments.len(),
                fmt_fixed2(self.params.centipede_speed)
            ),
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | WAVE {} | LIVES {} | {mode}",
            self.score, self.wave, self.lives_left
        )
    }
}

fn step_snake_coord(x: i32, y: i32, dir: i32) -> (i32, i32, i32) {
    let nx = x + dir;
    if (0..GRID_COLS as i32).contains(&nx) {
        (nx, y, dir)
    } else {
        let ny = if y + 1 < GRID_ROWS as i32 {
            y + 1
        } else {
            y - 1
        };
        (x, ny.clamp(0, GRID_ROWS as i32 - 1), -dir)
    }
}

fn trace_chain_from(start: usize, segments: &[Segment], used: &mut [bool]) -> Vec<usize> {
    let mut chain = Vec::new();
    let mut cur = Some(start);
    while let Some(idx) = cur {
        if idx >= segments.len() || used[idx] {
            break;
        }
        used[idx] = true;
        chain.push(idx);
        cur = segments[idx].next;
    }
    chain
}

fn collect_clean_chains(segments: &[Segment]) -> Vec<Vec<usize>> {
    let n = segments.len();
    let mut used = vec![false; n];
    let mut chains = Vec::new();
    for start in 0..n {
        if segments[start].prev.is_none() && !used[start] {
            chains.push(trace_chain_from(start, segments, &mut used));
        }
    }
    for (i, is_used) in used.iter().enumerate() {
        if !is_used {
            chains.push(vec![i]);
        }
    }
    chains
}

fn append_clean_chain(head: Segment, chain_len: usize, rebuilt: &mut Vec<Segment>) {
    let base = rebuilt.len();
    let (mut cx, mut cy) = clamp_grid_pos(head.x, head.y);
    let mut dir = if head.dir >= 0 { 1 } else { -1 };
    let descend = if head.descend >= 0 { 1 } else { -1 };
    for pos in 0..chain_len {
        let prev = if pos == 0 { None } else { Some(base + pos - 1) };
        let next = (pos + 1 < chain_len).then_some(base + pos + 1);
        rebuilt.push(Segment {
            x: cx,
            y: cy,
            dir,
            descend,
            prev,
            next,
        });
        let (nx, ny, ndir) = step_snake_coord(cx, cy, -dir);
        cx = nx;
        cy = ny;
        dir = -ndir;
    }
}

fn repair_segment_topology(game: &mut CentipedeGame) {
    if game.segments.is_empty() && game.status == GameStatus::Playing {
        game.segments = spawn_chain(CHAIN_LEN, 0);
        return;
    }
    let chains = collect_clean_chains(&game.segments);
    let mut rebuilt = Vec::with_capacity(game.segments.len());
    for chain in chains {
        append_clean_chain(game.segments[chain[0]], chain.len(), &mut rebuilt);
    }
    game.segments = rebuilt;
}

fn sanitize_mushrooms_and_player(game: &mut CentipedeGame) {
    let mut clean = Vec::with_capacity(game.mushrooms.len());
    for m in game.mushrooms.drain(..) {
        let x = m.x.clamp(0, GRID_COLS as i32 - 1);
        let y = m.y.clamp(1, GRID_ROWS as i32 - 2);
        let hp = m.hp.clamp(1, 4);
        let keep = !clean.iter().any(|o: &Mushroom| o.x == x && o.y == y);
        clean.extend(keep.then_some(Mushroom { x, y, hp }));
    }
    game.mushrooms = clean;
    game.player_x = if game.player_x.is_finite() {
        game.player_x.clamp(0.5, GRID_COLS as f64 - 0.5)
    } else {
        12.0
    };
    game.player_y = if game.player_y.is_finite() {
        game.player_y
            .clamp(PLAYER_MIN_ROW as f64 + 0.5, GRID_ROWS as f64 - 0.5)
    } else {
        14.5
    };
    game.bolts
        .retain(|b| b.x.is_finite() && b.y.is_finite() && (0.0..=GRID_ROWS as f64).contains(&b.y));
    game.step_accum = 0.0;
}

/// Project client-edited parameters onto the verified envelope and repair chain & grid state.
pub fn project_and_recover(params: &mut CentipedeParams, game: &mut CentipedeGame) {
    params.centipede_speed = clamp_f64_or(params.centipede_speed, 2.0, MAX_CENTIPEDE_SPEED, 8.0);
    params.link_stride = 1;
    params.mushroom_count = params.mushroom_count.clamp(6, 48);
    params.bolt_speed = clamp_f64_or(params.bolt_speed, 10.0, 36.0, 22.0);
    params.lives = params.lives.clamp(1, 5);
    game.params = *params;
    game.lives_left = game.lives_left.clamp(1, params.lives);
    repair_segment_topology(game);
    sanitize_mushrooms_and_player(game);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_roundtrip_and_rejection_work() {
        let p = CentipedeParams::default();
        let spec = p.to_spec();
        assert_eq!(CentipedeParams::from_spec(&spec).unwrap(), p);
        assert!(CentipedeParams::from_spec("unknown=1").is_err());
        assert!(CentipedeParams::from_spec("centipede_speed=8.0").is_err());
        assert!(CentipedeParams::from_spec(
            "centipede_speed=8.0\nlink_stride=1.5\nmushroom_count=24\nbolt_speed=22.0\nlives=3"
        )
        .is_err());
    }

    #[test]
    fn segment_split_chain_step_spider_and_waves_work() {
        let mut g = CentipedeGame::new(8011);
        assert!(g.invariant_ok());
        assert_eq!(g.chain_count(), 1);
        assert_eq!(g.segments.len(), CHAIN_LEN);

        // Split middle segment -> creates 2 independent chains
        remove_segment_and_split(&mut g.segments, 5);
        assert_eq!(g.chain_count(), 2);
        assert!(g.invariant_ok());

        // Remove head and tail cleanly, including swap_remove with last element
        remove_segment_and_split(&mut g.segments, 0);
        let tail = g.segments.len() - 1;
        remove_segment_and_split(&mut g.segments, tail);
        assert!(g.invariant_ok());

        // Sustain AI play across wave progression and mushroom hits
        for _ in 0..400 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok());
        }
        assert!(g.steps > 0);
        assert!(g.metric_text(true).contains("AI"));
        assert!(g.metric_text(false).contains("HUMAN"));

        // Exercise AI dodge branches when >= 2 centipede segments approach player zone
        g.segments.push(Segment {
            x: 5,
            y: PLAYER_MIN_ROW as i32 + 1,
            dir: 1,
            descend: 1,
            prev: None,
            next: None,
        });
        g.segments.push(Segment {
            x: 6,
            y: PLAYER_MIN_ROW as i32 + 1,
            dir: 1,
            descend: 1,
            prev: None,
            next: None,
        });
        g.player_x = 5.0;
        let _ = g.ai_desired_move();
        g.player_x = 20.0;
        g.segments.last_mut().unwrap().x = 20;
        let _ = g.ai_desired_move();
        g.segments.last_mut().unwrap().y = PLAYER_MIN_ROW as i32 - 1;
        g.player_y = 15.0;
        let _ = g.ai_desired_move();

        // Exercise wave 1 -> wave 2 clear
        g.wave = 1;
        g.segments.clear();
        g.step(0.02, true, InputState::default());
        assert_eq!(g.wave, 2);
        assert_eq!(g.segments.len(), CHAIN_LEN);

        // Exercise spider horizontal bounce
        g.spider = Spider {
            x: 0.4,
            y: 12.0,
            vx: -5.0,
            vy: 4.0,
            active: true,
            timer: 0.0,
        };
        g.advance_spider(0.05);
        assert!(g.spider.vx > 0.0);

        // Exercise direct bolt collisions on head, spider, and mushroom
        let head = g.segments[0];
        g.bolts.push(Bolt {
            x: f64::from(head.x) + 0.5,
            y: f64::from(head.y) + 0.5,
        });
        g.advance_bolts(0.0);
        let m0 = g.mushrooms[0];
        for _ in 0..4 {
            g.bolts.push(Bolt {
                x: f64::from(m0.x) + 0.5,
                y: f64::from(m0.y) + 0.5,
            });
            g.advance_bolts(0.0);
        }
        g.spider = Spider {
            x: 6.0,
            y: 12.0,
            vx: 5.0,
            vy: 4.0,
            active: true,
            timer: 0.0,
        };
        g.bolts.push(Bolt { x: 6.0, y: 12.0 });
        g.advance_bolts(0.0);
        assert!(!g.spider.active);
        for _ in 0..200 {
            g.advance_spider(0.02);
        }
        assert!(g.spider.active);
    }

    #[test]
    fn human_input_bounce_wave_clear_and_game_over_work() {
        let mut g = CentipedeGame::new(8011);
        let mut inp = InputState::default();
        inp.set_key(Key::Left, true);
        inp.set_key(Key::Up, true);
        inp.set_key(Key::Action, true);
        g.step(0.02, false, inp);
        assert!(!g.bolts.is_empty());

        // Exercise bottom bounce row flip on head step
        let (x, y, dir, desc) = g.step_one_head(Segment {
            x: 0,
            y: GRID_ROWS as i32 - 1,
            dir: -1,
            descend: 1,
            prev: None,
            next: None,
        });
        assert_eq!((x, y, dir, desc), (0, GRID_ROWS as i32 - 2, 1, -1));
        let (_, y2, _, desc2) = g.step_one_head(Segment {
            x: 0,
            y: PLAYER_MIN_ROW as i32,
            dir: -1,
            descend: -1,
            prev: None,
            next: None,
        });
        assert_eq!((y2, desc2), (PLAYER_MIN_ROW as i32 + 1, 1));

        // Clear wave to Victory
        g.wave = MAX_WAVES;
        g.segments.clear();
        g.step(0.02, true, InputState::default());
        assert_eq!(g.status, GameStatus::Victory);
        g.step(0.02, true, InputState::default());

        // Player collision -> GameOver when 1 life left
        g.reset(8011);
        g.lives_left = 1;
        g.segments[0].x = g.player_x as i32;
        g.segments[0].y = g.player_y as i32;
        g.step(0.001, false, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);

        // Multi-life hit respawns cleanly
        g.reset(8011);
        g.lives_left = 2;
        g.spider.x = g.player_x;
        g.spider.y = g.player_y;
        g.step(0.001, false, InputState::default());
        assert_eq!(g.lives_left, 1);
    }

    #[test]
    fn falsification_and_project_and_recover_repair_all_faults() {
        let mut g = CentipedeGame::new(8011);
        g.apply_params(CentipedeParams {
            centipede_speed: 32.0,
            link_stride: 1,
            mushroom_count: 24,
            bolt_speed: 22.0,
            lives: 3,
        });
        assert!(g.invariant_text().starts_with("FALSIFIED: centipede_speed"));

        let mut bad_p = CentipedeParams {
            centipede_speed: 8.0,
            link_stride: 3,
            mushroom_count: 99,
            bolt_speed: 90.0,
            lives: 9,
        };
        g.apply_params(bad_p);
        assert!(g.invariant_text().contains("link_stride"));
        bad_p.link_stride = 1;
        g.apply_params(bad_p);
        assert!(g.invariant_text().contains("mushroom_count"));
        bad_p.mushroom_count = 24;
        g.apply_params(bad_p);
        assert!(g.invariant_text().contains("bolt_speed"));
        bad_p.bolt_speed = 22.0;
        g.apply_params(bad_p);
        assert!(g.invariant_text().contains("lives"));

        // Corrupt topology, bounds, mushrooms, and player
        g.apply_params(CentipedeParams::default());
        g.segments[0].x = -4;
        assert!(g.invariant_text().starts_with("FALSIFIED:"));
        g.segments[0].x = 5;
        g.segments[1].x = 20;
        assert!(g.invariant_text().contains("gap"));
        g.segments[0].prev = Some(99);
        assert!(g.invariant_text().contains("prev link"));
        g.segments[0].prev = None;
        g.segments[0].next = Some(99);
        assert!(g.invariant_text().contains("next link"));

        // Create cycle
        g.segments = vec![
            Segment {
                x: 5,
                y: 5,
                dir: 1,
                descend: 1,
                prev: Some(1),
                next: Some(1),
            },
            Segment {
                x: 6,
                y: 5,
                dir: 1,
                descend: 1,
                prev: Some(0),
                next: Some(0),
            },
        ];
        assert!(g.invariant_text().contains("cycle"));

        // Mushroom and player errors
        g.segments = spawn_chain(4, 0);
        let mut p = CentipedeParams::default();
        g.apply_params(p);
        g.mushrooms.push(Mushroom { x: 99, y: 5, hp: 4 });
        assert!(g.invariant_text().contains("mushroom"));
        g.mushrooms.pop();
        g.mushrooms.push(Mushroom { x: 5, y: 5, hp: 4 });
        g.mushrooms.push(Mushroom { x: 5, y: 5, hp: 4 });
        assert!(g.invariant_text().contains("duplicate"));
        g.mushrooms.clear();
        g.player_x = f64::NAN;
        assert!(g.invariant_text().contains("player out of"));

        // Full recovery
        p.centipede_speed = 32.0;
        p.link_stride = 3;
        g.segments = vec![
            Segment {
                x: -5,
                y: -2,
                dir: 1,
                descend: 1,
                prev: Some(1),
                next: Some(1),
            },
            Segment {
                x: 20,
                y: 20,
                dir: -1,
                descend: -1,
                prev: Some(0),
                next: Some(0),
            },
        ];
        project_and_recover(&mut p, &mut g);
        assert!(g.invariant_ok(), "recovered failed: {}", g.invariant_text());
        assert_eq!(p.link_stride, 1);
        assert_eq!(p.centipede_speed, 16.0);

        // Edge cases: empty segments on Playing + edge step_snake_coord at corner + invalid params
        g.segments[0].next = Some(0);
        g.segments[0].prev = None;
        let _ = collect_clean_chains(&g.segments);
        g.segments.clear();
        g.status = GameStatus::Playing;
        g.player_y = f64::NAN;
        g.bolts.push(Bolt { x: 5.0, y: 5.0 });
        g.bolts.push(Bolt { x: 5.0, y: -2.0 });
        project_and_recover(&mut p, &mut g);
        assert_eq!(g.bolts.len(), 1);
        assert_eq!(g.segments.len(), CHAIN_LEN);
        assert_eq!(
            step_snake_coord(0, GRID_ROWS as i32 - 1, -1),
            (0, GRID_ROWS as i32 - 2, 1)
        );
        g.params.centipede_speed = -1.0;
        g.params.bolt_speed = -1.0;
        g.step(0.016, true, InputState::default());
        g.bolts.clear();
        assert!(!g.resolve_bolt(1.0, -0.5));
        let _ = g.collect_chain_indices(999);
    }
}

#[cfg(test)]
mod clamp_grid_pos_edges_818 {
    use super::*;

    #[test]
    fn clamp_grid_pos_keeps_inside_and_clamps_past_max_and_min() {
        assert_eq!(clamp_grid_pos(23, 15), (23, 15));
        assert_eq!(clamp_grid_pos(24, 16), (23, 15));
        assert_eq!(clamp_grid_pos(-1, -1), (0, 0));
        assert_eq!(clamp_grid_pos(22, 14), (22, 14));
    }
}
