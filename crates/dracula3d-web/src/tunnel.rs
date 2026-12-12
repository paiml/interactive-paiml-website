//! Plumbline Survey (`tunnel-runner-3d`): a survey probe flies a service conduit and measures bulkhead
//! apertures. Contract: the lane stays navigable and the probe stays inside the corridor.

use crate::ai::InputState;
use crate::game::FIXED_DT;
use crate::math3d::{clamp_f32, fmt_u64, push_fixed2, push_u32, Xorshift64};

pub const HALF_W: f32 = 3.0;
pub const HALF_H: f32 = 2.2;
pub const BULKHEADS: usize = 24;
pub const SPACING: f32 = 14.0;
pub const SPEED: f32 = 7.0;
pub const HULL: u32 = 3;
pub const FLASH_SEC: f32 = 0.4;

const STEER_OPEN: f32 = 4.2;
const STEER_FOLDED: f32 = 2.6;
const R_OPEN: f32 = 0.6;
const R_FOLDED: f32 = 0.3;
const SLOT_HALF: f32 = 0.55;
/// Largest clearance every aperture keeps from the corridor wall.
const WALL_MARGIN: f32 = 0.1;
/// Farthest one aperture centre may sit from the last: 60 % of what the slow (folded) probe can fly.
pub const REACH: f32 = STEER_FOLDED * (SPACING / SPEED) * 0.6;
const RESTART_TICKS: u32 = 180;
const AI_DEADBAND: f32 = 0.06;

/// One bulkhead: a wall across the conduit with a rectangular aperture.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bulkhead {
    pub cx: f32,
    pub cy: f32,
    pub hx: f32,
    pub hy: f32,
    /// Narrow aperture that only the folded probe fits.
    pub slot: bool,
}

impl Bulkhead {
    /// Does a probe of half-size `r` at `(x, y)` pass without touching the rim?
    #[must_use]
    pub fn clears(&self, x: f32, y: f32, r: f32) -> bool {
        (x - self.cx).abs() + r <= self.hx && (y - self.cy).abs() + r <= self.hy
    }

    /// Points for a pass: 100 plus up to 100 more for flying through the centre.
    fn reading(&self, x: f32, y: f32, r: f32) -> u32 {
        let off_x = (x - self.cx).abs() / (self.hx - r);
        let off_y = (y - self.cy).abs() / (self.hy - r);
        100 + ((1.0 - clamp_f32(off_x.max(off_y), 0.0, 1.0)) * 100.0) as u32
    }

    /// The probe size that fits this aperture.
    const fn probe_radius(&self) -> f32 {
        if self.slot {
            R_FOLDED
        } else {
            R_OPEN
        }
    }

    fn inside_corridor(&self) -> bool {
        self.cx.abs() + self.hx <= HALF_W && self.cy.abs() + self.hy <= HALF_H
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    Flying,
    Surveyed,
    Scuttled,
}

fn aperture_size(rng: &mut Xorshift64, slot: bool) -> (f32, f32) {
    let wide = rng.range_f32(1.1, 1.5);
    if !slot {
        return (wide, rng.range_f32(1.1, 1.5));
    }
    if rng.next_f32() < 0.5 {
        (SLOT_HALF, wide)
    } else {
        (wide, SLOT_HALF)
    }
}

/// A centre within `REACH` of `from` that keeps the aperture off the wall.
fn next_centre(rng: &mut Xorshift64, from: f32, half: f32, wall: f32) -> f32 {
    let limit = wall - half - WALL_MARGIN;
    clamp_f32(from + rng.range_f32(-REACH, REACH), -limit, limit)
}

/// Lay out the seeded survey course.
#[must_use]
pub fn build_course(seed: u64) -> Vec<Bulkhead> {
    let mut rng = Xorshift64::new(seed);
    let (mut cx, mut cy) = (0.0, 0.0);
    (0..BULKHEADS)
        .map(|i| {
            let slot = i % 3 == 2;
            let (hx, hy) = aperture_size(&mut rng, slot);
            cx = next_centre(&mut rng, cx, hx, HALF_W);
            cy = next_centre(&mut rng, cy, hy, HALF_H);
            Bulkhead {
                cx,
                cy,
                hx,
                hy,
                slot,
            }
        })
        .collect()
}

/// Every aperture admits its probe and lies within `REACH` of the one before it.
#[must_use]
pub fn course_navigable(course: &[Bulkhead]) -> bool {
    let (mut px, mut py) = (0.0, 0.0);
    course.iter().all(|b| {
        let near = (b.cx - px).abs() <= REACH + 1e-4 && (b.cy - py).abs() <= REACH + 1e-4;
        (px, py) = (b.cx, b.cy);
        near && b.inside_corridor() && b.clears(b.cx, b.cy, b.probe_radius())
    })
}

/// Full game state for one survey run.
#[derive(Clone, Debug)]
pub struct TunnelGame {
    pub course: Vec<Bulkhead>,
    pub x: f32,
    pub y: f32,
    pub dist: f32,
    pub folded: bool,
    pub hull: u32,
    pub score: u32,
    /// Index of the next bulkhead.
    pub next: usize,
    /// Seconds left of the pass or scrape flash.
    pub flash: f32,
    pub scraped: bool,
    pub ai_mode: bool,
    pub steps: u64,
    ended_ticks: u32,
    seed: u64,
}

impl TunnelGame {
    #[must_use]
    pub fn new(seed: u64, ai_mode: bool) -> Self {
        let course = build_course(seed);
        Self {
            course,
            x: 0.0,
            y: 0.0,
            dist: 0.0,
            folded: false,
            hull: HULL,
            score: 0,
            next: 0,
            flash: 0.0,
            scraped: false,
            ai_mode,
            steps: 0,
            ended_ticks: 0,
            seed,
        }
    }

    /// Fly the same course again, keeping the current pilot.
    pub fn reset(&mut self) {
        *self = Self::new(self.seed, self.ai_mode);
    }

    #[must_use]
    pub fn phase(&self) -> Phase {
        if self.hull == 0 {
            Phase::Scuttled
        } else if self.next >= self.course.len() {
            Phase::Surveyed
        } else {
            Phase::Flying
        }
    }

    #[must_use]
    pub const fn radius(&self) -> f32 {
        if self.folded {
            R_FOLDED
        } else {
            R_OPEN
        }
    }

    /// Distance along the conduit of bulkhead `index`.
    #[must_use]
    pub fn bulkhead_at(index: usize) -> f32 {
        (index + 1) as f32 * SPACING
    }

    fn autopilot(&self, goal: &Bulkhead) -> InputState {
        let toward = |gap: f32| i8::from(gap > AI_DEADBAND) - i8::from(gap < -AI_DEADBAND);
        InputState {
            thrust: toward(goal.cy - self.y),
            turn: toward(goal.cx - self.x),
            fire: goal.slot != self.folded,
        }
    }

    fn steer(&mut self, cmd: InputState) {
        if cmd.fire {
            self.folded = !self.folded;
        }
        let rate = if self.folded {
            STEER_FOLDED
        } else {
            STEER_OPEN
        } * FIXED_DT;
        let r = self.radius();
        let (lx, ly) = (HALF_W - r, HALF_H - r);
        self.x = clamp_f32(self.x + f32::from(cmd.turn) * rate, -lx, lx);
        self.y = clamp_f32(self.y + f32::from(cmd.thrust) * rate, -ly, ly);
    }

    /// Score or scrape the bulkhead the probe has just reached.
    fn resolve(&mut self, goal: &Bulkhead) {
        let r = self.radius();
        self.flash = FLASH_SEC;
        self.scraped = !goal.clears(self.x, self.y, r);
        self.next += 1;
        if self.scraped {
            self.hull -= 1;
            let (lx, ly) = (HALF_W - r, HALF_H - r);
            self.x = clamp_f32(goal.cx, -lx, lx);
            self.y = clamp_f32(goal.cy, -ly, ly);
        } else {
            self.score += goal.reading(self.x, self.y, r);
        }
    }

    fn rest(&mut self, relaunch: bool) {
        self.ended_ticks += 1;
        if relaunch || (self.ai_mode && self.ended_ticks >= RESTART_TICKS) {
            let steps = self.steps;
            self.reset();
            self.steps = steps;
        }
    }

    /// Advance one fixed step.
    pub fn step_fixed(&mut self, input: InputState) {
        self.steps += 1;
        self.flash = (self.flash - FIXED_DT).max(0.0);
        if self.phase() != Phase::Flying {
            self.rest(input.fire);
            return;
        }
        let goal = self.course[self.next];
        let cmd = if self.ai_mode {
            self.autopilot(&goal)
        } else {
            input
        };
        self.steer(cmd);
        self.dist += SPEED * FIXED_DT;
        if self.dist >= Self::bulkhead_at(self.next) {
            self.resolve(&goal);
        }
    }

    #[must_use]
    pub fn in_corridor(&self) -> bool {
        let r = self.radius();
        self.x.abs() <= HALF_W - r + 1e-4 && self.y.abs() <= HALF_H - r + 1e-4
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        if !course_navigable(&self.course) {
            return "FALSIFIED: lane blocked".to_string();
        }
        if !self.in_corridor() {
            return "FALSIFIED: probe outside corridor".to_string();
        }
        let r = self.radius();
        let mut out = String::from("OK: |x| ");
        push_fixed2(&mut out, self.x.abs());
        out.push_str(" <= ");
        push_fixed2(&mut out, HALF_W - r);
        out.push_str(", |y| ");
        push_fixed2(&mut out, self.y.abs());
        out.push_str(" <= ");
        push_fixed2(&mut out, HALF_H - r);
        out.push_str(", lane clear");
        out
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        let mut out = String::from(match self.phase() {
            Phase::Flying => "FLYING",
            Phase::Surveyed => "SURVEYED",
            Phase::Scuttled => "SCUTTLED",
        });
        out.push_str(" bulkhead=");
        out.push_str(&fmt_u64(self.next as u64));
        out.push_str("/24 hull=");
        push_u32(&mut out, self.hull);
        out.push_str(" reading=");
        push_u32(&mut out, self.score);
        out.push_str(" x=");
        push_signed2(&mut out, self.x);
        out.push_str(" y=");
        push_signed2(&mut out, self.y);
        out
    }
}

fn push_signed2(out: &mut String, v: f32) {
    if v < -0.005 {
        out.push('-');
    }
    push_fixed2(out, v.abs());
}

#[cfg(test)]
mod tests {
    use super::*;

    const IDLE: InputState = InputState {
        thrust: 0,
        turn: 0,
        fire: false,
    };

    fn run(game: &mut TunnelGame, input: InputState, ticks: usize) {
        for _ in 0..ticks {
            game.step_fixed(input);
            assert!(game.in_corridor(), "{}", game.invariant_readout());
        }
    }

    #[test]
    fn five_hundred_seeded_courses_are_navigable() {
        let (mut tall, mut flat) = (0, 0);
        for seed in 1..=500 {
            let course = build_course(seed);
            assert_eq!(course.len(), BULKHEADS);
            assert!(course_navigable(&course), "seed {seed}");
            tall += course.iter().filter(|b| b.slot && b.hx < b.hy).count();
            flat += course.iter().filter(|b| b.slot && b.hy < b.hx).count();
        }
        assert!(tall > 500 && flat > 500, "{tall} {flat}");
    }

    #[test]
    fn navigability_check_rejects_blocked_lanes() {
        let good = build_course(7);
        let mut far = good.clone();
        far[0].cx = REACH + 1.0;
        let mut low = good.clone();
        low[0].cy = -REACH - 1.0;
        let mut tight = good.clone();
        tight[3].hy = 0.2;
        let mut through_wall = good;
        through_wall[5].hx = HALF_W + 1.0;
        for bad in [far, low, tight, through_wall] {
            assert!(!course_navigable(&bad));
        }
    }

    #[test]
    fn attract_pilot_surveys_every_bulkhead_unscraped_then_flies_again() {
        for seed in 1..=60 {
            let mut g = TunnelGame::new(seed, true);
            run(&mut g, IDLE, 24 * 120 + 24);
            assert_eq!(g.phase(), Phase::Surveyed, "seed {seed}");
            assert_eq!(g.hull, HULL, "seed {seed}");
            assert!(g.score > 24 * 150, "seed {seed} score {}", g.score);
            assert!(g.metric_readout().starts_with("SURVEYED bulkhead=24/24"));
            let before = g.steps;
            run(&mut g, IDLE, 200);
            assert_eq!(g.phase(), Phase::Flying);
            assert_eq!(g.steps, before + 200);
        }
    }

    #[test]
    fn careless_pilot_is_scuttled_and_space_relaunches() {
        let mut g = TunnelGame::new(202_812, false);
        let hard_left = InputState { turn: -1, ..IDLE };
        run(&mut g, hard_left, 24 * 120 + 24);
        assert_eq!(g.phase(), Phase::Scuttled);
        assert!(g.scraped);
        assert!(g.metric_readout().starts_with("SCUTTLED"));
        run(&mut g, IDLE, 400);
        assert_eq!(g.phase(), Phase::Scuttled);
        run(&mut g, InputState { fire: true, ..IDLE }, 1);
        assert_eq!(g.phase(), Phase::Flying);
        assert_eq!(g.hull, HULL);
    }

    #[test]
    fn steering_is_bounded_and_folding_trades_speed_for_size() {
        let mut g = TunnelGame::new(3, false);
        let up_right = InputState {
            thrust: 1,
            turn: 1,
            fire: false,
        };
        run(&mut g, up_right, 100);
        assert!((g.x - (HALF_W - R_OPEN)).abs() < 1e-4);
        assert!((g.y - (HALF_H - R_OPEN)).abs() < 1e-4);
        let open = g.radius();
        run(&mut g, InputState { fire: true, ..IDLE }, 1);
        assert!(g.radius() < open);
        run(&mut g, up_right, 10);
        assert!(g.x > HALF_W - R_OPEN);
        run(&mut g, InputState { fire: true, ..IDLE }, 1);
        assert!((g.x - (HALF_W - R_OPEN)).abs() < 1e-4);
    }

    #[test]
    fn a_centred_pass_reads_higher_than_a_grazing_one() {
        let b = Bulkhead {
            cx: 0.0,
            cy: 0.0,
            hx: 1.2,
            hy: 1.2,
            slot: false,
        };
        assert_eq!(b.reading(0.0, 0.0, 0.6), 200);
        assert!(b.reading(0.55, 0.0, 0.6) < 120);
        assert!(!b.clears(0.7, 0.0, 0.6));
        assert!(!b.clears(0.0, 0.7, 0.6));
    }

    #[test]
    fn readouts_report_ok_and_each_fault() {
        let mut g = TunnelGame::new(5, true);
        assert!(g
            .metric_readout()
            .starts_with("FLYING bulkhead=0/24 hull=3"));
        assert_eq!(
            g.invariant_readout(),
            "OK: |x| 0.00 <= 2.40, |y| 0.00 <= 1.60, lane clear"
        );
        (g.x, g.y) = (-1.5, 0.25);
        assert!(g.metric_readout().ends_with(" reading=0 x=-1.50 y=0.25"));
        g.x = 9.0;
        assert!(g.invariant_readout().contains("outside corridor"));
        g.course[0].hx = 0.1;
        assert!(g.invariant_readout().contains("lane blocked"));
        g.reset();
        assert!(g.invariant_readout().starts_with("OK:"));
    }
}

#[cfg(test)]
mod push_signed2_threshold_tests {
    use super::*;

    fn signed(value: f32) -> String {
        let mut out = String::new();
        push_signed2(&mut out, value);
        out
    }

    #[test]
    fn minus_sign_flips_across_minus_half_hundredth() {
        assert_eq!(signed(-0.0048), "0.00");
        assert_eq!(signed(-0.0052), "-0.01");
        assert_eq!(signed(0.0052), "0.01");
        assert_eq!(signed(0.0048), "0.00");
    }
}
