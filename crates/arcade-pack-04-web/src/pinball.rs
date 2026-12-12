//! Pinball Bumper Physics (`game-pinball-2d-v1`): passive restitution `e <= 1.0` & swept-circle collision invariant.

use core::f64::consts::PI;

use crate::common::{
    check_param_range, clamp_f64_or, fmt_fixed2, parse_f64_decimal, parse_kv_pairs, GameStatus,
    InputState, Key, Rng,
};

pub const TABLE_LEFT: f64 = 42.0;
pub const TABLE_RIGHT: f64 = 398.0;
pub const TABLE_TOP: f64 = 26.0;
pub const TABLE_BOTTOM: f64 = 342.0;
pub const LANE_X: f64 = 368.0;
pub const PLUNGER_X: f64 = 383.0;
pub const PLUNGER_Y: f64 = 304.0;
pub const DRAIN_Y: f64 = 330.0;
pub const BALL_R: f64 = 8.0;
pub const TARGET_R: f64 = 9.0;
pub const FLIPPER_LEN: f64 = 58.0;
pub const FLIPPER_R: f64 = 6.0;
pub const LEFT_PIVOT: (f64, f64) = (134.0, 294.0);
pub const RIGHT_PIVOT: (f64, f64) = (276.0, 294.0);
pub const SUBSTEPS: usize = 8;
pub const ENERGY_HIST_LEN: usize = 48;

pub const MIN_RESTITUTION: f64 = 0.30;
pub const MAX_RESTITUTION: f64 = 1.00;
pub const MIN_GRAVITY: f64 = 150.00;
pub const MAX_GRAVITY: f64 = 900.00;
pub const MIN_BUMPER_R: f64 = 10.00;
pub const MAX_BUMPER_R: f64 = 28.00;
pub const MIN_MAX_SPEED: f64 = 220.00;
pub const MAX_MAX_SPEED: f64 = 760.00;
pub const MIN_FLIPPER_OMEGA: f64 = 8.00;
pub const MAX_FLIPPER_OMEGA: f64 = 26.00;

pub const BUMPER_POS: [(f64, f64); 3] = [(168.0, 112.0), (254.0, 112.0), (211.0, 174.0)];
pub const TARGET_POS: [(f64, f64); 3] = [(102.0, 108.0), (102.0, 148.0), (316.0, 134.0)];

pub const WALL_SEGS: [((f64, f64), (f64, f64)); 10] = [
    ((42.0, 84.0), (96.0, 26.0)),
    ((96.0, 26.0), (344.0, 26.0)),
    ((344.0, 26.0), (398.0, 88.0)),
    ((398.0, 88.0), (398.0, 336.0)),
    ((42.0, 84.0), (42.0, 250.0)),
    ((368.0, 98.0), (368.0, 336.0)),
    ((42.0, 250.0), (134.0, 294.0)),
    ((368.0, 250.0), (276.0, 294.0)),
    ((84.0, 206.0), (126.0, 252.0)),
    ((326.0, 206.0), (284.0, 252.0)),
];

/// Editable parameters for Pinball Bumper Physics (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PinballParams {
    pub restitution: f64,
    pub gravity: f64,
    pub bumper_radius: f64,
    pub max_ball_speed: f64,
    pub flipper_omega: f64,
}

impl Default for PinballParams {
    fn default() -> Self {
        Self {
            restitution: 0.90,
            gravity: 420.00,
            bumper_radius: 18.00,
            max_ball_speed: 520.00,
            flipper_omega: 16.00,
        }
    }
}

impl PinballParams {
    /// Serialize parameters to flat `key=value` text.
    pub fn to_spec(&self) -> String {
        format!(
            "restitution={}\ngravity={}\nbumper_radius={}\nmax_ball_speed={}\nflipper_omega={}",
            fmt_fixed2(self.restitution),
            fmt_fixed2(self.gravity),
            fmt_fixed2(self.bumper_radius),
            fmt_fixed2(self.max_ball_speed),
            fmt_fixed2(self.flipper_omega),
        )
    }

    /// Parse flat `key=value` spec text without guessing missing fields.
    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = [
            "restitution",
            "gravity",
            "bumper_radius",
            "max_ball_speed",
            "flipper_omega",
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
            restitution: slots[0].ok_or("missing/invalid restitution")?,
            gravity: slots[1].ok_or("missing/invalid gravity")?,
            bumper_radius: slots[2].ok_or("missing/invalid bumper_radius")?,
            max_ball_speed: slots[3].ok_or("missing/invalid max_ball_speed")?,
            flipper_omega: slots[4].ok_or("missing/invalid flipper_omega")?,
        })
    }

    /// Validate all parameter bounds, returning `Ok(())` or an ASCII falsification reason.
    pub fn validate(&self) -> Result<(), String> {
        if !self.restitution.is_finite() || self.restitution > MAX_RESTITUTION {
            return Err(format!(
                "restitution e={} > 1.00 violates passive energy bound",
                fmt_fixed2(self.restitution)
            ));
        }
        check_param_range(
            "restitution",
            self.restitution,
            MIN_RESTITUTION,
            MAX_RESTITUTION,
        )?;
        check_param_range("gravity", self.gravity, MIN_GRAVITY, MAX_GRAVITY)?;
        check_param_range(
            "bumper_radius",
            self.bumper_radius,
            MIN_BUMPER_R,
            MAX_BUMPER_R,
        )?;
        check_param_range(
            "max_ball_speed",
            self.max_ball_speed,
            MIN_MAX_SPEED,
            MAX_MAX_SPEED,
        )?;
        check_param_range(
            "flipper_omega",
            self.flipper_omega,
            MIN_FLIPPER_OMEGA,
            MAX_FLIPPER_OMEGA,
        )
    }
}

/// Earliest swept-circle intersection parameter `t in [0.0, 1.0]` for motion `p0 + t * dp`.
pub fn swept_circle_toi(
    p0: (f64, f64),
    dp: (f64, f64),
    center: (f64, f64),
    r_sum: f64,
) -> Option<f64> {
    let fx = p0.0 - center.0;
    let fy = p0.1 - center.1;
    let c = fx * fx + fy * fy - r_sum * r_sum;
    if c <= 0.0 {
        return Some(0.0);
    }
    let a = dp.0 * dp.0 + dp.1 * dp.1;
    let b = 2.0 * (fx * dp.0 + fy * dp.1);
    if a <= 1e-12 || b >= 0.0 {
        return None;
    }
    let disc = b * b - 4.0 * a * c;
    if disc < 0.0 {
        return None;
    }
    let t = (-b - disc.sqrt()) / (2.0 * a);
    (0.0..=1.0).contains(&t).then_some(t)
}

/// Closest point on segment `a -> b` to point `p`, returning `(closest_xy, u in [0, 1])`.
pub fn closest_point_on_seg(p: (f64, f64), a: (f64, f64), b: (f64, f64)) -> ((f64, f64), f64) {
    let abx = b.0 - a.0;
    let aby = b.1 - a.1;
    let len2 = abx * abx + aby * aby;
    if len2 <= 1e-12 {
        return (a, 0.0);
    }
    let u = (((p.0 - a.0) * abx + (p.1 - a.1) * aby) / len2).clamp(0.0, 1.0);
    ((a.0 + u * abx, a.1 + u * aby), u)
}

/// Flipper tip coordinates `(x, y)` from lift `0.0..=1.0` for left (`is_left=true`) or right.
pub fn flipper_tip(is_left: bool, lift: f64) -> (f64, f64) {
    let l = lift.clamp(0.0, 1.0);
    let (pivot, angle) = if is_left {
        (LEFT_PIVOT, 0.42 - 0.88 * l)
    } else {
        (RIGHT_PIVOT, PI - 0.42 + 0.88 * l)
    };
    (
        pivot.0 + FLIPPER_LEN * angle.cos(),
        pivot.1 + FLIPPER_LEN * angle.sin(),
    )
}

/// Pure-Rust Pinball Bumper Physics state & passive energy verifier.
#[derive(Clone, Debug)]
pub struct PinballGame {
    pub params: PinballParams,
    pub bx: f64,
    pub by: f64,
    pub vx: f64,
    pub vy: f64,
    pub in_lane: bool,
    pub plunger_charge: f64,
    pub left_lift: f64,
    pub right_lift: f64,
    pub left_pulse: f64,
    pub right_pulse: f64,
    pub bumper_flash: [f64; 3],
    pub target_flash: [f64; 3],
    pub trail: Vec<(f64, f64)>,
    pub energy_hist: Vec<f64>,
    pub last_passive_gain: f64,
    pub bumper_hits: u32,
    pub combo: u32,
    pub score: u32,
    pub balls_left: u32,
    pub status: GameStatus,
    pub steps: u64,
    rng: Rng,
}

impl PinballGame {
    pub fn new(seed: u64) -> Self {
        Self::with_params(seed, PinballParams::default())
    }

    pub fn with_params(seed: u64, params: PinballParams) -> Self {
        Self {
            params,
            bx: PLUNGER_X,
            by: PLUNGER_Y,
            vx: 0.0,
            vy: 0.0,
            in_lane: true,
            plunger_charge: 0.0,
            left_lift: 0.0,
            right_lift: 0.0,
            left_pulse: 0.0,
            right_pulse: 0.0,
            bumper_flash: [0.0; 3],
            target_flash: [0.0; 3],
            trail: vec![(PLUNGER_X, PLUNGER_Y)],
            energy_hist: vec![0.0; ENERGY_HIST_LEN],
            last_passive_gain: 0.0,
            bumper_hits: 0,
            combo: 0,
            score: 0,
            balls_left: 3,
            status: GameStatus::Playing,
            steps: 0,
            rng: Rng::new(seed),
        }
    }

    pub fn reset(&mut self, seed: u64) {
        let params = self.params;
        *self = Self::with_params(seed, params);
    }

    pub fn apply_params(&mut self, params: PinballParams) {
        self.params = params;
    }

    pub fn ball_speed(&self) -> f64 {
        if self.vx.is_finite() && self.vy.is_finite() {
            self.vx.hypot(self.vy)
        } else {
            f64::INFINITY
        }
    }

    pub fn ball_num(&self) -> u32 {
        (4 - self.balls_left.clamp(1, 3)).clamp(1, 3)
    }

    fn kinematic_violation(&self) -> Option<String> {
        let finite = [self.bx, self.by, self.vx, self.vy]
            .into_iter()
            .all(f64::is_finite);
        if !finite {
            return Some("non-finite ball state".into());
        }
        let in_box = self.bx >= TABLE_LEFT + BALL_R - 0.5
            && self.bx <= TABLE_RIGHT - BALL_R + 0.5
            && self.by >= TABLE_TOP + BALL_R - 0.5
            && self.by <= TABLE_BOTTOM;
        if !in_box {
            return Some("ball escaped table enclosure".into());
        }
        None
    }

    fn speed_energy_violation(&self) -> Option<String> {
        let spd = self.ball_speed();
        if spd > self.params.max_ball_speed + 0.5 {
            return Some(format!(
                "|v|={} > max_ball_speed={}",
                fmt_fixed2(spd),
                fmt_fixed2(self.params.max_ball_speed)
            ));
        }
        if self.last_passive_gain > 1e-4 {
            return Some("passive collision gained energy".into());
        }
        None
    }

    fn state_violation(&self) -> Option<String> {
        self.kinematic_violation()
            .or_else(|| self.speed_energy_violation())
            .or_else(|| self.bumper_overlap_violation())
    }

    fn bumper_overlap_violation(&self) -> Option<String> {
        let min_d = self.params.bumper_radius + BALL_R - 0.5;
        for (i, &(cx, cy)) in BUMPER_POS.iter().enumerate() {
            if (self.bx - cx).hypot(self.by - cy) < min_d {
                return Some(format!("ball penetrates bumper #{i}"));
            }
        }
        None
    }

    pub fn invariant_ok(&self) -> bool {
        self.params.validate().is_ok() && self.state_violation().is_none()
    }

    pub fn invariant_text(&self) -> String {
        if let Err(err) = self.params.validate() {
            return format!("FALSIFIED: {err}");
        }
        if let Some(reason) = self.state_violation() {
            return format!("FALSIFIED: {reason}");
        }
        format!(
            "OK: e={}<=1.00 | |v|={}/{} | swept=ok",
            fmt_fixed2(self.params.restitution),
            fmt_fixed2(self.ball_speed()),
            fmt_fixed2(self.params.max_ball_speed),
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        format!(
            "SCORE {} | BALL {}/3 | COMBO x{} | MODE {mode}",
            self.score,
            self.ball_num(),
            self.combo,
        )
    }

    fn launch_ball(&mut self, charge: f64) {
        let c = charge.clamp(0.45, 1.0);
        let jitter = (self.rng.next_f64() - 0.5) * 18.0;
        let max_v = self
            .params
            .max_ball_speed
            .clamp(MIN_MAX_SPEED, MAX_MAX_SPEED);
        self.vx = -16.0 + jitter;
        self.vy = -(max_v * (0.68 + 0.24 * c)).min(max_v);
        self.by = PLUNGER_Y - 4.0;
        self.plunger_charge = 0.0;
    }

    fn update_plunger(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if ai_mode {
            self.plunger_charge += dt * 1.9;
            self.by = PLUNGER_Y + self.plunger_charge.min(1.0) * 14.0;
            if self.plunger_charge >= 0.82 {
                self.launch_ball(0.92);
            }
            return;
        }
        let hold = input.is_held(Key::Action) || input.is_held(Key::Down);
        if hold {
            self.plunger_charge = (self.plunger_charge + dt * 1.8).min(1.0);
            self.by = PLUNGER_Y + self.plunger_charge * 14.0;
        } else if self.plunger_charge > 0.02 {
            self.launch_ball(self.plunger_charge);
        } else if input.was_pressed(Key::Action) || input.was_pressed(Key::Down) {
            self.launch_ball(0.88);
        }
    }

    fn ai_flipper_wants(&self) -> (bool, bool) {
        let near_y = (250.0..=312.0).contains(&self.by) && self.vy > -40.0;
        (
            near_y && (118.0..=212.0).contains(&self.bx),
            near_y && (208.0..=292.0).contains(&self.bx),
        )
    }

    fn desired_flippers(&mut self, dt: f64, ai_mode: bool, input: InputState) -> (bool, bool) {
        if input.was_pressed(Key::Left) {
            self.left_pulse = 0.14;
        }
        if input.was_pressed(Key::Right) {
            self.right_pulse = 0.14;
        }
        self.left_pulse = (self.left_pulse - dt).max(0.0);
        self.right_pulse = (self.right_pulse - dt).max(0.0);
        if ai_mode {
            return self.ai_flipper_wants();
        }
        (
            input.is_held(Key::Left) || self.left_pulse > 0.0,
            input.is_held(Key::Right) || self.right_pulse > 0.0,
        )
    }

    fn advance_flippers(&mut self, sub_dt: f64, want_l: bool, want_r: bool) -> (f64, f64) {
        let rate = self.params.flipper_omega.clamp(4.0, 40.0) * sub_dt * 0.14;
        let prev_l = self.left_lift;
        let prev_r = self.right_lift;
        self.left_lift = if want_l {
            (self.left_lift + rate).min(1.0)
        } else {
            (self.left_lift - rate * 0.75).max(0.0)
        };
        self.right_lift = if want_r {
            (self.right_lift + rate).min(1.0)
        } else {
            (self.right_lift - rate * 0.75).max(0.0)
        };
        (
            (self.left_lift - prev_l) / sub_dt.max(1e-6),
            (self.right_lift - prev_r) / sub_dt.max(1e-6),
        )
    }

    fn clamp_substep_speed(&mut self) {
        if self.params.validate().is_ok() {
            self.clamp_valid_speed();
        } else {
            self.clamp_invalid_speed();
        }
    }

    fn apply_passive_bounce(&mut self, nx: f64, ny: f64) {
        let vn = self.vx * nx + self.vy * ny;
        if vn >= 0.0 {
            return;
        }
        let ke_before = 0.5 * (self.vx * self.vx + self.vy * self.vy);
        let e = if self.params.restitution.is_finite() {
            self.params.restitution.max(0.0)
        } else {
            0.9
        };
        self.vx -= (1.0 + e) * vn * nx;
        self.vy -= (1.0 + e) * vn * ny;
        let ke_after = 0.5 * (self.vx * self.vx + self.vy * self.vy);
        if self.params.validate().is_ok() {
            self.last_passive_gain = (ke_after - ke_before).max(0.0);
        }
        self.clamp_substep_speed();
    }

    fn clamp_valid_speed(&mut self) {
        let spd = self.ball_speed();
        let max_v = self.params.max_ball_speed;
        if spd > max_v && spd > 1e-9 {
            let s = max_v / spd;
            self.vx *= s;
            self.vy *= s;
        }
    }

    fn clamp_invalid_speed(&mut self) {
        let spd = self.ball_speed();
        if spd > 1e5 && spd.is_finite() {
            let s = 1e5 / spd;
            self.vx *= s;
            self.vy *= s;
        }
    }

    fn collide_circles(&mut self, dp: (f64, f64)) {
        let r_bump = self.params.bumper_radius + BALL_R;
        for (i, &(cx, cy)) in BUMPER_POS.iter().enumerate() {
            if self.hit_swept_circle(dp, (cx, cy), r_bump) {
                self.bumper_flash[i] = 1.0;
                self.bumper_hits += 1;
                self.combo = self.combo.saturating_add(1).min(9);
                self.score = self.score.saturating_add(100 * self.combo.max(1));
            }
        }
        let r_targ = TARGET_R + BALL_R;
        for (i, &(cx, cy)) in TARGET_POS.iter().enumerate() {
            if self.hit_swept_circle(dp, (cx, cy), r_targ) {
                self.target_flash[i] = 1.0;
                self.score = self.score.saturating_add(50);
            }
        }
    }

    fn hit_swept_circle(&mut self, dp: (f64, f64), center: (f64, f64), r_sum: f64) -> bool {
        let p0 = (self.bx - dp.0, self.by - dp.1);
        let Some(t) = swept_circle_toi(p0, dp, center, r_sum) else {
            return false;
        };
        let hx = p0.0 + t * dp.0;
        let hy = p0.1 + t * dp.1;
        let dx = hx - center.0;
        let dy = hy - center.1;
        let dist = dx.hypot(dy);
        let (nx, ny) = if dist > 1e-9 {
            (dx / dist, dy / dist)
        } else {
            (0.0, -1.0)
        };
        self.bx = center.0 + nx * (r_sum + 0.08);
        self.by = center.1 + ny * (r_sum + 0.08);
        self.apply_passive_bounce(nx, ny);
        true
    }

    fn collide_walls(&mut self) {
        for &(a, b) in &WALL_SEGS {
            self.collide_capsule(a, b, BALL_R + 2.0, 0.0);
        }
        if !self.in_lane && self.by < 98.0 && self.bx > LANE_X - BALL_R && self.vx > 0.0 {
            self.bx = LANE_X - BALL_R;
            self.apply_passive_bounce(-1.0, 0.0);
        }
        if self.by < TABLE_TOP + BALL_R {
            self.by = TABLE_TOP + BALL_R;
            self.apply_passive_bounce(0.0, 1.0);
        }
        if self.bx < TABLE_LEFT + BALL_R {
            self.bx = TABLE_LEFT + BALL_R;
            self.apply_passive_bounce(1.0, 0.0);
        }
        if self.bx > TABLE_RIGHT - BALL_R {
            self.bx = TABLE_RIGHT - BALL_R;
            self.apply_passive_bounce(-1.0, 0.0);
        }
        if self.in_lane && self.by > PLUNGER_Y + 14.0 {
            self.by = PLUNGER_Y + 14.0;
            self.vy = self.vy.min(0.0);
        }
    }

    fn collide_capsule(&mut self, a: (f64, f64), b: (f64, f64), r_sum: f64, boost_vy: f64) {
        let (q, u) = closest_point_on_seg((self.bx, self.by), a, b);
        let dx = self.bx - q.0;
        let dy = self.by - q.1;
        let dist = dx.hypot(dy);
        if dist >= r_sum {
            return;
        }
        let (nx, ny) = if dist > 1e-9 {
            (dx / dist, dy / dist)
        } else {
            (0.0, -1.0)
        };
        self.bx = q.0 + nx * (r_sum + 0.05);
        self.by = q.1 + ny * (r_sum + 0.05);
        self.apply_passive_bounce(nx, ny);
        if boost_vy > 0.0 {
            self.vy -= boost_vy * (0.45 + 0.55 * u);
            self.vx += nx * boost_vy * 0.25;
            if self.params.validate().is_ok() {
                self.clamp_valid_speed();
            }
        }
    }

    fn collide_flippers(&mut self, dl: f64, dr: f64) {
        let l_tip = flipper_tip(true, self.left_lift);
        let r_tip = flipper_tip(false, self.right_lift);
        let boost_l = if dl > 0.0 { 260.0 } else { 0.0 };
        let boost_r = if dr > 0.0 { 260.0 } else { 0.0 };
        self.collide_capsule(LEFT_PIVOT, l_tip, BALL_R + FLIPPER_R, boost_l);
        self.collide_capsule(RIGHT_PIVOT, r_tip, BALL_R + FLIPPER_R, boost_r);
    }

    fn handle_drain(&mut self) {
        if self.in_lane || self.by <= DRAIN_Y {
            return;
        }
        self.combo = 0;
        if self.balls_left > 1 {
            self.balls_left -= 1;
            self.bx = PLUNGER_X;
            self.by = PLUNGER_Y;
            self.vx = 0.0;
            self.vy = 0.0;
            self.in_lane = true;
            self.plunger_charge = 0.0;
            self.trail.clear();
        } else {
            self.balls_left = 0;
            self.status = GameStatus::GameOver;
            self.by = DRAIN_Y;
            self.vx = 0.0;
            self.vy = 0.0;
        }
    }

    fn decay_fx_and_record(&mut self, dt: f64) {
        for f in &mut self.bumper_flash {
            *f = (*f - dt * 3.5).max(0.0);
        }
        for f in &mut self.target_flash {
            *f = (*f - dt * 3.5).max(0.0);
        }
        self.trail.push((self.bx, self.by));
        if self.trail.len() > 14 {
            self.trail.remove(0);
        }
        let spd = self.ball_speed();
        let max_v = self.params.max_ball_speed.max(1.0);
        let ratio = if spd.is_finite() {
            (spd / max_v).clamp(0.0, 1.5)
        } else {
            1.5
        };
        self.energy_hist.remove(0);
        self.energy_hist.push(ratio);
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing || !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        let (want_l, want_r) = self.desired_flippers(dt, ai_mode, input);
        if self.in_lane && self.vy >= 0.0 && self.by >= PLUNGER_Y - 2.0 {
            self.advance_flippers(dt, want_l, want_r);
            self.update_plunger(dt, ai_mode, input);
            self.decay_fx_and_record(dt);
            return;
        }
        let sub_dt = dt / (SUBSTEPS as f64);
        let grav = if self.params.gravity.is_finite() {
            self.params.gravity
        } else {
            420.0
        };
        for _ in 0..SUBSTEPS {
            let (dl, dr) = self.advance_flippers(sub_dt, want_l, want_r);
            self.vy += grav * sub_dt;
            self.clamp_substep_speed();
            let dp = (self.vx * sub_dt, self.vy * sub_dt);
            self.bx += dp.0;
            self.by += dp.1;
            self.collide_circles(dp);
            self.collide_walls();
            self.collide_flippers(dl, dr);
            self.clamp_substep_speed();
            if self.in_lane && self.bx < LANE_X - BALL_R - 1.0 {
                self.in_lane = false;
            }
            self.handle_drain();
        }
        self.decay_fx_and_record(dt);
    }
}

fn push_out_of_circles(game: &mut PinballGame) {
    let min_d = game.params.bumper_radius + BALL_R + 1.0;
    for &(cx, cy) in &BUMPER_POS {
        let dx = game.bx - cx;
        let dy = game.by - cy;
        let dist = dx.hypot(dy);
        if dist < min_d {
            let (nx, ny) = if dist > 1e-9 {
                (dx / dist, dy / dist)
            } else {
                (0.0, -1.0)
            };
            game.bx = cx + nx * min_d;
            game.by = cy + ny * min_d;
        }
    }
}

/// Project edited parameters onto the verified passive restitution manifold and recover valid ball state.
pub fn project_and_recover(params: &mut PinballParams, game: &mut PinballGame) {
    params.restitution = clamp_f64_or(params.restitution, MIN_RESTITUTION, MAX_RESTITUTION, 0.90);
    params.gravity = clamp_f64_or(params.gravity, MIN_GRAVITY, MAX_GRAVITY, 420.00);
    params.bumper_radius = clamp_f64_or(params.bumper_radius, MIN_BUMPER_R, MAX_BUMPER_R, 18.00);
    params.max_ball_speed =
        clamp_f64_or(params.max_ball_speed, MIN_MAX_SPEED, MAX_MAX_SPEED, 520.00);
    params.flipper_omega = clamp_f64_or(
        params.flipper_omega,
        MIN_FLIPPER_OMEGA,
        MAX_FLIPPER_OMEGA,
        16.00,
    );
    game.params = *params;
    game.last_passive_gain = 0.0;

    let pos_bad = !game.bx.is_finite()
        || !game.by.is_finite()
        || game.bx < TABLE_LEFT + BALL_R
        || game.bx > TABLE_RIGHT - BALL_R
        || game.by < TABLE_TOP + BALL_R
        || game.by > TABLE_BOTTOM;
    if pos_bad {
        game.bx = 211.0;
        game.by = 72.0;
        game.in_lane = false;
    }
    if !game.vx.is_finite() || !game.vy.is_finite() {
        game.vx = 40.0;
        game.vy = 0.0;
    }
    push_out_of_circles(game);
    game.clamp_valid_speed();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_parse_validate_and_reject_invalid_specs() {
        let p = PinballParams::default();
        assert!(p.validate().is_ok());
        let spec = p.to_spec();
        assert_eq!(PinballParams::from_spec(&spec).unwrap(), p);
        assert!(PinballParams::from_spec("unknown=1").is_err());
        assert!(PinballParams::from_spec("restitution=0.90").is_err());

        let bad_e = PinballParams {
            restitution: 1.25,
            ..p
        };
        assert!(bad_e.validate().is_err());
        let low_e = PinballParams {
            restitution: 0.10,
            ..p
        };
        assert!(low_e.validate().is_err());
        let bad_g = PinballParams {
            gravity: -10.0,
            ..p
        };
        assert!(bad_g.validate().is_err());
        let bad_r = PinballParams {
            bumper_radius: 2.0,
            ..p
        };
        assert!(bad_r.validate().is_err());
        let bad_v = PinballParams {
            max_ball_speed: 50.0,
            ..p
        };
        assert!(bad_v.validate().is_err());
    }

    #[test]
    fn swept_circle_and_segment_math_work() {
        let t = swept_circle_toi((100.0, 112.0), (50.0, 0.0), (168.0, 112.0), 26.0);
        assert!(t.is_some());
        assert_eq!(
            swept_circle_toi((168.0, 112.0), (10.0, 0.0), (168.0, 112.0), 26.0),
            Some(0.0)
        );
        assert_eq!(
            swept_circle_toi((100.0, 112.0), (-20.0, 0.0), (168.0, 112.0), 26.0),
            None
        );
        assert_eq!(
            swept_circle_toi((100.0, 50.0), (50.0, 0.0), (168.0, 112.0), 26.0),
            None
        );
        let (q, u) = closest_point_on_seg((150.0, 290.0), (134.0, 290.0), (190.0, 290.0));
        assert!(u > 0.0 && u < 1.0 && (q.1 - 290.0).abs() < 1e-9);
        assert_eq!(
            closest_point_on_seg((0.0, 0.0), (5.0, 5.0), (5.0, 5.0)),
            ((5.0, 5.0), 0.0)
        );
        let l_rest = flipper_tip(true, 0.0);
        let l_up = flipper_tip(true, 1.0);
        assert!(l_up.1 < l_rest.1);
        let r_rest = flipper_tip(false, 0.0);
        let r_up = flipper_tip(false, 1.0);
        assert!(r_up.1 < r_rest.1);
    }

    #[test]
    fn ai_launch_bounces_and_passive_restitution_invariants_hold() {
        let mut game = PinballGame::new(8017);
        assert!(game.invariant_ok());
        assert!(game.invariant_text().starts_with("OK: e=0.90<=1.00"));
        assert!(game.metric_text(true).contains("MODE AI"));

        for _ in 0..320 {
            game.step(1.0 / 60.0, true, InputState::default());
            assert!(game.invariant_ok(), "{}", game.invariant_text());
        }
        assert!(!game.in_lane);
        assert!(game.steps == 320);

        // Long-run invariant tests across e=1.00 post-recovery manifold and extreme valid bounds.
        let extreme_configs = [
            (
                PinballParams {
                    restitution: 1.00,
                    ..PinballParams::default()
                },
                1.0 / 60.0,
                1500,
            ),
            (
                PinballParams {
                    restitution: 0.95,
                    gravity: 900.00,
                    bumper_radius: 28.00,
                    max_ball_speed: 300.00,
                    flipper_omega: 26.00,
                },
                0.05,
                500,
            ),
            (
                PinballParams {
                    restitution: 0.30,
                    gravity: 900.00,
                    bumper_radius: 10.00,
                    max_ball_speed: 220.00,
                    flipper_omega: 8.00,
                },
                0.05,
                300,
            ),
        ];
        for (cfg, step_dt, n_steps) in extreme_configs {
            let mut gx = PinballGame::with_params(8017, cfg);
            for _ in 0..n_steps {
                gx.step(step_dt, true, InputState::default());
                assert!(gx.invariant_ok());
            }
        }

        // Passive bounce with e=0.80 reduces kinetic energy.
        let mut g2 = PinballGame::new(8017);
        g2.params.restitution = 0.80;
        g2.in_lane = false;
        g2.bx = 168.0;
        g2.by = 140.0;
        g2.vx = 0.0;
        g2.vy = -200.0;
        g2.apply_passive_bounce(0.0, 1.0);
        assert!(g2.vy > 0.0 && g2.vy < 200.0);
        assert_eq!(g2.last_passive_gain, 0.0);
    }

    #[test]
    fn falsification_and_project_and_recover_work() {
        let mut game = PinballGame::new(8017);
        let mut bad = PinballParams {
            restitution: 1.35,
            gravity: 420.0,
            bumper_radius: 18.0,
            max_ball_speed: 520.0,
            flipper_omega: 16.0,
        };
        game.apply_params(bad);
        assert!(!game.invariant_ok());
        assert!(game
            .invariant_text()
            .starts_with("FALSIFIED: restitution e=1.35"));

        // Corrupt dynamical state as well (escape + overlap + excessive speed + passive energy gain).
        game.bx = 168.0;
        game.by = 112.0;
        game.vx = 999.0;
        game.vy = 999.0;
        game.last_passive_gain = 10.0;
        project_and_recover(&mut bad, &mut game);
        assert_eq!(bad.restitution, 1.00);
        assert!(game.invariant_ok(), "{}", game.invariant_text());

        // Check out-of-box & non-finite recovery + partial bumper overlap pushout.
        game.bx = BUMPER_POS[0].0 + 5.0;
        game.by = BUMPER_POS[0].1;
        assert!(!game.invariant_ok());
        project_and_recover(&mut bad, &mut game);
        assert!(game.invariant_ok());

        game.bx = f64::NAN;
        game.by = -100.0;
        game.vx = f64::INFINITY;
        assert!(!game.invariant_ok());
        assert_eq!(game.ball_speed(), f64::INFINITY);
        game.decay_fx_and_record(0.01);
        project_and_recover(&mut bad, &mut game);
        assert!(game.invariant_ok());
    }

    #[test]
    fn human_plunger_flippers_wall_and_drain_paths_work() {
        let mut game = PinballGame::new(8017);
        // Idle human input in plunger lane leaves ball resting cleanly.
        game.step(0.02, false, InputState::default());
        assert_eq!(game.plunger_charge, 0.0);

        let mut inp = InputState::default();
        inp.set_key(Key::Action, true);
        game.step(0.05, false, inp);
        assert!(game.plunger_charge > 0.0);
        inp.set_key(Key::Action, false);
        game.step(0.05, false, inp);
        assert!(game.vy < -100.0);

        // Quick tap plunger from resting state.
        let mut g_tap = PinballGame::new(8017);
        let mut tap = InputState::default();
        tap.set_key(Key::Action, true);
        tap.set_key(Key::Action, false);
        g_tap.step(0.02, false, tap);
        assert!(g_tap.vy < -100.0);

        // Flipper pulses and active strike.
        let mut fl = InputState::default();
        fl.set_key(Key::Left, true);
        fl.set_key(Key::Right, true);
        fl.set_key(Key::Left, false);
        fl.set_key(Key::Right, false);
        game.in_lane = false;
        game.bx = 160.0;
        game.by = 300.0;
        game.vx = 0.0;
        game.vy = 100.0;
        game.step(0.02, false, fl);
        assert!(game.left_lift > 0.0 && game.right_lift > 0.0);

        // Drain transitions balls_left -> GameOver.
        for b in [3, 2, 1] {
            game.balls_left = b;
            game.in_lane = false;
            game.by = DRAIN_Y + 5.0;
            game.handle_drain();
        }
        assert_eq!(game.status, GameStatus::GameOver);
        game.step(0.016, false, InputState::default());
    }

    #[test]
    fn edge_branches_for_coverage_work() {
        let mut game = PinballGame::new(8017);
        game.in_lane = false;
        // Boundary clamps & one-way arch gate.
        game.bx = TABLE_LEFT - 10.0;
        game.by = TABLE_TOP - 10.0;
        game.vx = -50.0;
        game.vy = -50.0;
        game.collide_walls();
        game.bx = TABLE_RIGHT + 20.0;
        game.by = 339.0;
        game.vx = 50.0;
        game.in_lane = false;
        game.collide_walls();
        game.bx = LANE_X + 2.0;
        game.by = 60.0;
        game.vx = 50.0;
        game.collide_walls();
        game.in_lane = true;
        game.by = PLUNGER_Y + 20.0;
        game.vy = 50.0;
        game.collide_walls();
        assert_eq!(game.by, PLUNGER_Y + 14.0);
        game.in_lane = false;

        // Hit drop target & bounce moving away / NaN restitution.
        game.bx = TARGET_POS[0].0;
        game.by = TARGET_POS[0].1;
        game.vx = -20.0;
        game.vy = 0.0;
        game.collide_circles((-10.0, 0.0));
        assert!(game.target_flash[0] > 0.0);
        game.vx = 20.0;
        game.apply_passive_bounce(1.0, 0.0);
        game.params.restitution = f64::NAN;
        game.vx = -20.0;
        game.apply_passive_bounce(1.0, 0.0);

        // Zero-length normal pushout on capsule.
        game.bx = 100.0;
        game.by = 100.0;
        game.vx = 0.0;
        game.vy = 10.0;
        game.collide_capsule((100.0, 100.0), (100.0, 100.0), 20.0, 10.0);
        assert!(game.hit_swept_circle((0.0, 0.0), (game.bx, game.by), 20.0));
        game.params = PinballParams::default();
        game.last_passive_gain = 0.0;

        // Violation message branches.
        game.bx = -50.0;
        assert!(game.invariant_text().contains("escaped"));
        game.bx = 211.0;
        game.by = 72.0;
        game.vx = 900.0;
        game.vy = 0.0;
        assert!(game.invariant_text().contains("> max_ball_speed"));
        game.vx = 10.0;
        game.last_passive_gain = 1.0;
        assert!(game.invariant_text().contains("passive collision"));
        game.last_passive_gain = 0.0;
        game.bx = BUMPER_POS[0].0;
        game.by = BUMPER_POS[0].1;
        assert!(game.invariant_text().contains("penetrates bumper"));

        // Invalid physics step clamps invalid speed safely.
        game.params.restitution = 1.5;
        game.params.gravity = f64::NAN;
        game.vx = 2e5;
        game.vy = 0.0;
        game.apply_passive_bounce(-1.0, 0.0);
        assert!(game.ball_speed() <= 1e5 + 1.0);
        game.step(0.02, true, InputState::default());

        // Reset back to valid manifold after invalid step test.
        game.params = PinballParams::default();
        game.reset(8017);
        assert!(game.invariant_ok());
    }
}

#[cfg(test)]
mod clamp_speed_ceiling_edges {
    use super::PinballGame;

    #[test]
    fn clamp_valid_speed_pins_max_ball_speed_edge() {
        let mut g = PinballGame::new(8017);
        g.params.max_ball_speed = 300.0;
        g.vx = 180.0;
        g.vy = 240.0; // AT: speed 300, unchanged
        g.clamp_valid_speed();
        assert!((g.vx - 180.0).abs() < 1e-9 && (g.vy - 240.0).abs() < 1e-9);
        g.vx = 180.6;
        g.vy = 240.8; // one step over: speed 301, both operands scaled to 180 and 240
        g.clamp_valid_speed();
        assert!((g.vx - 180.0).abs() < 1e-9 && (g.vy - 240.0).abs() < 1e-9);
        g.vx = 0.0;
        g.vy = 299.0; // one step under: unchanged
        g.clamp_valid_speed();
        assert!((g.vy - 299.0).abs() < 1e-9 && g.vx.abs() < 1e-9);
    }

    #[test]
    fn clamp_invalid_speed_pins_1e5_edge() {
        let mut g = PinballGame::new(8017);
        g.vx = 100_000.0;
        g.vy = 0.0; // AT: unchanged
        g.clamp_invalid_speed();
        assert!((g.vx - 100_000.0).abs() < 1e-6);
        g.vx = 100_001.0; // one step over: scaled to 100_000
        g.clamp_invalid_speed();
        assert!((g.vx - 100_000.0).abs() < 1e-6);
        g.vx = 60_000.6;
        g.vy = 80_000.8; // speed 100_001, both operands scaled to 60_000 and 80_000
        g.clamp_invalid_speed();
        assert!((g.vx - 60_000.0).abs() < 1e-6 && (g.vy - 80_000.0).abs() < 1e-6);
        g.vx = 0.0;
        g.vy = 99_999.5; // one step under 1e5: unchanged
        g.clamp_invalid_speed();
        assert!((g.vy - 99_999.5).abs() < 1e-6);
    }
}
