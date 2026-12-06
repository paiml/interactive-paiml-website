//! Deterministic game engine supporting 2D Elastic Duel, 2D Torus Hunter, 3D Pillar Boss Arena,
//! custom primitive combinations, analytical ray-cylinder LOS, swept-AABB substepping,
//! all 6 Break-It mutants, and Evolution Strategies training.

use crate::apr_brain::{PolicyMlp, Xorshift64, INPUT_DIM, POLICY_WEIGHT_COUNT};
use crate::fmt_util::{push_f32_fixed, push_u32, push_u64};
use crate::spec::{
    GameSpec, Physics, Topology, ARENA_HALF, ARENA_LEN, BALL_RADIUS, BOSS_RADIUS, PADDLE_HALF_H,
    PADDLE_HALF_W, PLAYER_RADIUS,
};

/// Fixed physics simulation step (`60 Hz`).
pub const FIXED_DT: f32 = 1.0 / 60.0;
/// Maximum analytical beam range (exceeds `24 * sqrt(2) = 33.94` arena diagonal).
pub const MAX_BEAM_RANGE: f32 = 40.0;
/// Maximum swept-AABB sub-bounces per substep.
const MAX_SUB_BOUNCES: usize = 4;

/// Simulation lifecycle state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayState {
    Playing,
    Victory,
    GameOver,
}

/// Control mode (`AI` uses the active `.apr` `PolicyMlp`; `Human` uses keyboard input).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ControlMode {
    Ai,
    Human,
}

/// Six 1-to-1 Break-It mutants corresponding to the 6 contracts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MutantKind {
    Bounds,
    Pillar,
    Swept,
    Speed,
    Relic,
    Los,
}

impl MutantKind {
    /// Ordered list of all 6 mutants.
    pub const ALL: [Self; 6] = [
        Self::Bounds,
        Self::Pillar,
        Self::Swept,
        Self::Speed,
        Self::Relic,
        Self::Los,
    ];

    /// Array index `0..6`.
    pub fn index(self) -> usize {
        match self {
            Self::Bounds => 0,
            Self::Pillar => 1,
            Self::Swept => 2,
            Self::Speed => 3,
            Self::Relic => 4,
            Self::Los => 5,
        }
    }

    /// DOM attribute identifier (`data-studio-mutant="..."`).
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Bounds => "bounds",
            Self::Pillar => "pillar",
            Self::Swept => "swept",
            Self::Speed => "speed",
            Self::Relic => "relic",
            Self::Los => "los",
        }
    }

    /// Parse from DOM attribute string.
    pub fn from_attr(s: &str) -> Option<Self> {
        match s {
            "bounds" => Some(Self::Bounds),
            "pillar" => Some(Self::Pillar),
            "swept" => Some(Self::Swept),
            "speed" => Some(Self::Speed),
            "relic" => Some(Self::Relic),
            "los" => Some(Self::Los),
            _ => None,
        }
    }
}

/// Per-tick normalized keyboard or policy actions.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    pub forward: bool,
    pub backward: bool,
    pub left: bool,
    pub right: bool,
    pub fire: bool,
}

/// Directional flags produced by 2D canvas touch drag tracking.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct DragDirs {
    pub left: bool,
    pub right: bool,
    pub up: bool,
    pub down: bool,
}

/// Scoped keyboard, touch-pad, and canvas-drag input accumulator.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HeldKeys {
    pub w: bool,
    pub s: bool,
    pub a: bool,
    pub d: bool,
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub space: bool,
    pub drag: DragDirs,
}

impl HeldKeys {
    pub fn clear(&mut self) {
        *self = Self::default();
    }

    pub fn set_key(&mut self, key: &str, down: bool) -> bool {
        match key {
            "w" | "W" => self.w = down,
            "s" | "S" => self.s = down,
            "a" | "A" => self.a = down,
            "d" | "D" => self.d = down,
            "ArrowUp" => self.up = down,
            "ArrowDown" => self.down = down,
            "ArrowLeft" => self.left = down,
            "ArrowRight" => self.right = down,
            " " | "Spacebar" | "Space" => self.space = down,
            _ => return false,
        }
        true
    }

    pub fn apply_drag(&mut self, next: DragDirs) -> bool {
        let changed = self.drag != next;
        self.drag = next;
        changed
    }

    pub fn to_input(self) -> InputState {
        InputState {
            forward: self.w || self.up || self.drag.up,
            backward: self.s || self.down || self.drag.down,
            left: self.a || self.left || self.drag.left,
            right: self.d || self.right || self.drag.right,
            fire: self.space,
        }
    }
}

/// Trailing-anchor pointer drag tracker for 2D Ortho canvas touch steering.
#[derive(Clone, Copy, Debug, Default)]
pub struct DragTracker {
    pointer_id: Option<i32>,
    anchor_x: f32,
    anchor_y: f32,
    engaged: bool,
}

impl DragTracker {
    const DEADZONE: f32 = 10.0;
    const TRAIL_LAG: f32 = 18.0;

    pub fn begin(&mut self, pointer_id: i32, x: f32, y: f32) -> bool {
        if self.pointer_id.is_some() {
            return false;
        }
        self.pointer_id = Some(pointer_id);
        self.anchor_x = x;
        self.anchor_y = y;
        self.engaged = false;
        true
    }

    pub fn update(&mut self, pointer_id: i32, x: f32, y: f32) -> Option<DragDirs> {
        if self.pointer_id != Some(pointer_id) {
            return None;
        }
        let mut dx = x - self.anchor_x;
        let mut dy = y - self.anchor_y;
        if !self.engaged {
            if dx.abs() < Self::DEADZONE && dy.abs() < Self::DEADZONE {
                return None;
            }
            self.engaged = true;
        }
        if dx > Self::TRAIL_LAG {
            self.anchor_x = x - Self::TRAIL_LAG;
        } else if dx < -Self::TRAIL_LAG {
            self.anchor_x = x + Self::TRAIL_LAG;
        }
        if dy > Self::TRAIL_LAG {
            self.anchor_y = y - Self::TRAIL_LAG;
        } else if dy < -Self::TRAIL_LAG {
            self.anchor_y = y + Self::TRAIL_LAG;
        }
        dx = x - self.anchor_x;
        dy = y - self.anchor_y;
        Some(DragDirs {
            left: dx <= -Self::DEADZONE,
            right: dx >= Self::DEADZONE,
            up: dy <= -Self::DEADZONE,
            down: dy >= Self::DEADZONE,
        })
    }

    pub fn active_id(&self) -> Option<i32> {
        self.pointer_id
    }

    pub fn end(&mut self, pointer_id: i32) -> bool {
        if self.pointer_id == Some(pointer_id) {
            let was_engaged = self.engaged;
            *self = Self::default();
            was_engaged
        } else {
            false
        }
    }

    pub fn clear(&mut self) -> Option<i32> {
        let old = self.pointer_id;
        *self = Self::default();
        old
    }
}

impl InputState {
    /// Map the 4-channel binary MLP output according to the active physics primitive.
    pub fn from_policy(act: [bool; 4], physics: Physics) -> Self {
        match physics {
            Physics::SweptElastic => Self {
                forward: act[0],
                backward: act[1],
                left: false,
                right: false,
                fire: false,
            },
            Physics::GravityThrust | Physics::Se2RayCylinderLos => Self {
                forward: act[0],
                backward: false,
                left: act[1],
                right: act[2],
                fire: act[3],
            },
        }
    }

    /// Convert to 4 binary channels for the `Imitate Me` ring buffer.
    pub fn to_action_4(self, physics: Physics) -> [bool; 4] {
        match physics {
            Physics::SweptElastic => [self.forward, self.backward, false, false],
            Physics::GravityThrust | Physics::Se2RayCylinderLos => {
                [self.forward, self.left, self.right, self.fire]
            }
        }
    }
}

/// Collectible Sunlight Relic entity.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Relic {
    pub x: f32,
    pub z: f32,
    pub active: bool,
}

/// Moving hazard bat / bolt spawned during Boss Phases.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HazardBolt {
    pub x: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
}

/// Exact `[0, L)` flat-torus wrap clamping IEEE-754 `-1e-17 + L == L` edge values to `0.0`.
pub fn wrap_torus(p: f32) -> f32 {
    if !p.is_finite() {
        return 0.0;
    }
    let wrapped = p.rem_euclid(ARENA_LEN);
    if wrapped >= ARENA_LEN || wrapped < 0.0 {
        0.0
    } else {
        wrapped
    }
}

/// Shortest signed delta in flat torus `[0, ARENA_LEN)` or Euclidean coordinates.
pub fn delta_1d(from: f32, to: f32, topology: Topology) -> f32 {
    let mut d = to - from;
    if topology == Topology::FlatTorus {
        if d > ARENA_HALF {
            d -= ARENA_LEN;
        } else if d < -ARENA_HALF {
            d += ARENA_LEN;
        }
    }
    d
}

/// Euclidean or flat-torus shortest distance in the XZ plane.
pub fn dist_xz(ax: f32, az: f32, bx: f32, bz: f32, topology: Topology) -> f32 {
    let dx = delta_1d(ax, bx, topology);
    let dz = delta_1d(az, bz, topology);
    (dx * dx + dz * dz).sqrt()
}

/// Analytical ray-circle intersection in XZ (`o + t * d`, `||d|| == 1`, returning entry `t >= 0`).
pub fn ray_circle_xz(ox: f32, oz: f32, dx: f32, dz: f32, cx: f32, cz: f32, r: f32) -> Option<f32> {
    let mx = ox - cx;
    let mz = oz - cz;
    let b = mx * dx + mz * dz;
    let c_q = mx * mx + mz * mz - r * r;
    let disc = b * b - c_q;
    if disc < 0.0 {
        return None;
    }
    let sd = disc.sqrt();
    let t1 = -b - sd;
    let t2 = -b + sd;
    if t2 < 0.0 {
        return None;
    }
    if t1 >= 0.0 {
        Some(t1)
    } else {
        Some(t2)
    }
}

fn pushout_pair(x: &mut f32, z: &mut f32, cx: f32, cz: f32, min_dist: f32, topology: Topology) {
    let dx = delta_1d(cx, *x, topology);
    let dz = delta_1d(cz, *z, topology);
    let d = (dx * dx + dz * dz).sqrt();
    if d >= min_dist {
        return;
    }
    let (nx, nz) = if d < 1e-9 {
        (1.0, 0.0)
    } else {
        (dx / d, dz / d)
    };
    let push = min_dist - d;
    *x += nx * push;
    *z += nz * push;
}

fn clamp_box(x: &mut f32, z: &mut f32, radius: f32) {
    let lim = ARENA_HALF - radius;
    *x = x.clamp(-lim, lim);
    *z = z.clamp(-lim, lim);
}

fn apply_topology(x: &mut f32, z: &mut f32, radius: f32, topology: Topology) {
    match topology {
        Topology::FlatTorus => {
            *x = wrap_torus(*x);
            *z = wrap_torus(*z);
        }
        Topology::BoundedBox | Topology::GothicNave4Pillars => clamp_box(x, z, radius),
    }
}

fn swept_aabb_toi(
    ball: [f64; 2],
    vel: [f64; 2],
    box_center: [f64; 2],
    half_ext: [f64; 2],
    dt: f64,
) -> Option<(f64, bool, bool)> {
    let inv_vx = if vel[0].abs() > 1e-12 {
        1.0 / (vel[0] * dt)
    } else {
        f64::INFINITY
    };
    let inv_vz = if vel[1].abs() > 1e-12 {
        1.0 / (vel[1] * dt)
    } else {
        f64::INFINITY
    };

    let (tx0, tx1) = interval_toi(
        ball[0],
        box_center[0] - half_ext[0],
        box_center[0] + half_ext[0],
        inv_vx,
        vel[0] * dt,
    )?;
    let (tz0, tz1) = interval_toi(
        ball[1],
        box_center[1] - half_ext[1],
        box_center[1] + half_ext[1],
        inv_vz,
        vel[1] * dt,
    )?;
    let t_enter = tx0.max(tz0);
    let t_exit = tx1.min(tz1);
    if t_enter <= t_exit && (0.0..=1.0).contains(&t_enter) {
        let eps = 1e-6;
        let hit_x = (t_enter - tx0).abs() <= eps || tx0 >= tz0 - eps;
        let hit_z = (t_enter - tz0).abs() <= eps || tz0 >= tx0 - eps;
        Some((t_enter, hit_x, hit_z))
    } else {
        None
    }
}

fn pick_wall_toi(
    ball_z: f64,
    ball_vz: f64,
    cz: f32,
    rem_dt: f64,
    mut best: Option<(f64, bool, bool)>,
) -> Option<(f64, bool, bool)> {
    let top = f64::from(cz + ARENA_HALF - BALL_RADIUS);
    let bot = f64::from(cz - ARENA_HALF + BALL_RADIUS);
    let t_opt = if ball_vz > 1e-12 {
        Some((top - ball_z) / (ball_vz * rem_dt))
    } else if ball_vz < -1e-12 {
        Some((bot - ball_z) / (ball_vz * rem_dt))
    } else {
        None
    };
    if let Some(t) = t_opt {
        if (0.0..=1.0).contains(&t) && best.is_none_or(|b| t < b.0) {
            best = Some((t, false, true));
        }
    }
    best
}

fn interval_toi(pos: f64, min_b: f64, max_b: f64, inv_d: f64, disp: f64) -> Option<(f64, f64)> {
    if disp.abs() <= 1e-12 {
        if pos >= min_b && pos <= max_b {
            Some((f64::NEG_INFINITY, f64::INFINITY))
        } else {
            None
        }
    } else {
        let a = (min_b - pos) * inv_d;
        let b = (max_b - pos) * inv_d;
        Some((a.min(b), a.max(b)))
    }
}

/// Complete deterministic Game Studio runtime engine.
#[derive(Clone, Debug)]
pub struct Engine {
    pub spec: GameSpec,
    pub state: PlayState,
    pub mode: ControlMode,
    pub playing: bool,
    pub steps: u64,
    pub score: u32,
    pub lives: u8,
    pub boss_hp: u8,
    pub charge: u8,
    pub relics_active: u8,
    pub relics_collected: u8,
    pub mutants: [bool; 6],

    pub px: f32,
    pub pz: f32,
    pub yaw: f32,
    pub vx: f32,
    pub vz: f32,
    pub invuln_sec: f32,
    pub cooldown_sec: f32,

    pub bx: f32,
    pub bz: f32,
    pub bvx: f32,
    pub bvz: f32,

    // Swept-AABB Elastic Duel state in f64 for sub-1e-6 speed invariant fidelity.
    pub ball_x: f64,
    pub ball_z: f64,
    pub ball_vx: f64,
    pub ball_vz: f64,
    pub ai_paddle_z: f32,
    pub last_substep_travel: f32,
    pub min_dim: f32,
    pub tunneled_last_tick: bool,

    pub relics: Vec<Relic>,
    pub hazards: Vec<HazardBolt>,
    pub beam_timer: f32,
    pub beam_end_x: f32,
    pub beam_end_z: f32,
    pub los_violated: bool,
    pub end_hold_sec: f32,
    rng: Xorshift64,
}

impl Engine {
    /// Initialize a deterministic simulation engine from `spec`.
    pub fn new(mut spec: GameSpec, start_paused: bool) -> Self {
        spec.sanitize();
        let mut eng = Self {
            spec: spec.clone(),
            state: PlayState::Playing,
            mode: ControlMode::Ai,
            playing: !start_paused,
            steps: 0,
            score: 0,
            lives: 3,
            boss_hp: spec.boss_phases,
            charge: 0,
            relics_active: 0,
            relics_collected: 0,
            mutants: [false; 6],
            px: 0.0,
            pz: 0.0,
            yaw: 0.0,
            vx: 0.0,
            vz: 0.0,
            invuln_sec: 0.0,
            cooldown_sec: 0.0,
            bx: 0.0,
            bz: 0.0,
            bvx: 0.0,
            bvz: 0.0,
            ball_x: 0.0,
            ball_z: 0.0,
            ball_vx: 0.0,
            ball_vz: 0.0,
            ai_paddle_z: 0.0,
            last_substep_travel: 0.0,
            min_dim: (PADDLE_HALF_W * 2.0).min(BALL_RADIUS * 2.0),
            tunneled_last_tick: false,
            relics: Vec::new(),
            hazards: Vec::new(),
            beam_timer: 0.0,
            beam_end_x: 0.0,
            beam_end_z: 0.0,
            los_violated: false,
            end_hold_sec: 0.0,
            rng: Xorshift64::new(spec.seed),
        };
        eng.reset_entities();
        eng
    }

    /// Update `GameSpec`, clearing inapplicable mutants and re-initializing entities cleanly.
    pub fn set_spec(&mut self, mut spec: GameSpec) {
        spec.sanitize();
        self.spec = spec;
        self.clear_inapplicable_mutants();
        self.reset();
    }

    /// Reset simulation progress while keeping `spec`, `mode`, and `playing`.
    pub fn reset(&mut self) {
        self.rng = Xorshift64::new(self.spec.seed);
        self.state = PlayState::Playing;
        self.steps = 0;
        self.score = 0;
        self.lives = 3;
        self.boss_hp = self.spec.boss_phases;
        self.charge = 0;
        self.relics_collected = 0;
        self.invuln_sec = 0.0;
        self.cooldown_sec = 0.0;
        self.beam_timer = 0.0;
        self.los_violated = false;
        self.tunneled_last_tick = false;
        self.last_substep_travel = 0.0;
        self.end_hold_sec = 0.0;
        self.reset_entities();
    }

    /// Toggle a Break-It mutant if applicable to current primitives.
    pub fn toggle_mutant(&mut self, kind: MutantKind) -> bool {
        if !self.is_mutant_applicable(kind) {
            return false;
        }
        let idx = kind.index();
        self.mutants[idx] = !self.mutants[idx];
        if !self.mutants[idx] {
            if kind == MutantKind::Los {
                self.los_violated = false;
            }
            if kind == MutantKind::Swept {
                self.tunneled_last_tick = false;
            }
            if kind == MutantKind::Relic && self.state == PlayState::Playing {
                self.relics_active = self.spec.relics_per_phase;
                self.relics_collected = 0;
                self.charge = 0;
                self.spawn_relics();
            }
        } else if kind == MutantKind::Relic && self.state == PlayState::Playing {
            for r in &mut self.relics {
                if r.active {
                    r.active = false;
                    self.relics_active = self.relics_active.saturating_sub(1);
                    break;
                }
            }
        }
        true
    }

    /// Whether `kind` corresponds to a contract active under the current `spec`.
    pub fn is_mutant_applicable(&self, kind: MutantKind) -> bool {
        let has_pillars = !self.spec.pillars().is_empty();
        match kind {
            MutantKind::Bounds | MutantKind::Speed => true,
            MutantKind::Pillar => has_pillars,
            MutantKind::Swept => self.spec.physics == Physics::SweptElastic,
            MutantKind::Relic => self.spec.relics_per_phase > 0 && self.state == PlayState::Playing,
            MutantKind::Los => has_pillars && self.spec.has_beam(),
        }
    }

    fn clear_inapplicable_mutants(&mut self) {
        for kind in MutantKind::ALL {
            if !self.is_mutant_applicable(kind) {
                self.mutants[kind.index()] = false;
            }
        }
    }

    fn arena_center(&self) -> (f32, f32) {
        if self.spec.topology == Topology::FlatTorus {
            (ARENA_HALF, ARENA_HALF)
        } else {
            (0.0, 0.0)
        }
    }

    fn reset_entities(&mut self) {
        let (cx, cz) = self.arena_center();
        if self.spec.physics == Physics::SweptElastic {
            self.px = cx - 9.5;
            self.pz = cz;
            self.vx = 0.0;
            self.vz = 0.0;
            self.yaw = 0.0;
            self.ai_paddle_z = cz;
            self.serve_ball(1.0);
        } else {
            self.px = cx;
            self.pz = cz + 7.5;
            self.yaw = -std::f32::consts::FRAC_PI_2;
            self.vx = 0.0;
            self.vz = 0.0;
            apply_topology(
                &mut self.px,
                &mut self.pz,
                PLAYER_RADIUS,
                self.spec.topology,
            );
        }
        self.bx = cx;
        self.bz = cz - 6.0;
        self.bvx = 2.6;
        self.bvz = 1.4;
        apply_topology(&mut self.bx, &mut self.bz, BOSS_RADIUS, self.spec.topology);
        self.separate_pillars_all();
        self.spawn_relics();
        self.spawn_hazards();
    }

    fn serve_ball(&mut self, dir_x: f64) {
        let (cx, cz) = self.arena_center();
        self.ball_x = f64::from(cx);
        self.ball_z = f64::from(cz);
        let angle = (self.rng.next_signed() as f64) * 0.45 + 0.25;
        let spd = f64::from(self.spec.speed);
        self.ball_vx = dir_x * spd * angle.cos();
        self.ball_vz = spd * angle.sin();
        self.renorm_ball_speed(spd);
    }

    fn renorm_ball_speed(&mut self, target: f64) {
        let mag = (self.ball_vx * self.ball_vx + self.ball_vz * self.ball_vz).sqrt();
        if mag > 1e-12 {
            self.ball_vx = (self.ball_vx / mag) * target;
            self.ball_vz = (self.ball_vz / mag) * target;
        } else {
            self.ball_vx = target;
            self.ball_vz = 0.0;
        }
    }

    fn spawn_relics(&mut self) {
        self.relics.clear();
        let count = self.spec.relics_per_phase as usize;
        if count == 0 || self.state != PlayState::Playing {
            self.relics_active = 0;
            return;
        }
        let pillars = self.spec.pillars();
        let (cx, cz) = self.arena_center();
        for i in 0..count {
            let mut rx = cx;
            let mut rz = cz;
            for attempt in 0..24 {
                let angle = ((i as f32) + (attempt as f32) * 0.37) * 2.094 + 0.4;
                let rad = 3.2 + ((i + attempt) % 4) as f32 * 1.9;
                rx = cx + rad * angle.cos();
                rz = cz + rad * angle.sin();
                if self.spec.topology == Topology::FlatTorus {
                    rx = wrap_torus(rx);
                    rz = wrap_torus(rz);
                } else {
                    clamp_box(&mut rx, &mut rz, 1.5);
                }
                let ok_p = pillars.iter().all(|p| {
                    dist_xz(rx, rz, p.x, p.z, self.spec.topology) >= p.r + PLAYER_RADIUS + 0.5
                });
                let ok_r = self
                    .relics
                    .iter()
                    .all(|r| dist_xz(rx, rz, r.x, r.z, self.spec.topology) >= 2.0);
                if ok_p && ok_r {
                    break;
                }
            }
            self.relics.push(Relic {
                x: rx,
                z: rz,
                active: true,
            });
        }
        self.relics_active = self.relics.len() as u8;
    }

    fn spawn_hazards(&mut self) {
        self.hazards.clear();
        if self.spec.boss_phases == 0 || self.spec.physics == Physics::SweptElastic {
            return;
        }
        let phase = (self.spec.boss_phases - self.boss_hp + 1).min(3);
        let n = match phase {
            1 => 1,
            2 => 3,
            _ => 5,
        };
        for i in 0..n {
            let a = (i as f32) * 1.25 + 0.3;
            self.hazards.push(HazardBolt {
                x: self.bx + 1.8 * a.cos(),
                z: self.bz + 1.8 * a.sin(),
                vx: 3.8 * a.cos(),
                vz: 3.8 * a.sin(),
            });
        }
    }

    /// Compute the 6-element normalized observation vector for the `PolicyMlp` brain.
    pub fn observe(&self) -> [f32; INPUT_DIM] {
        if self.spec.physics == Physics::SweptElastic {
            let dz = ((self.ball_z as f32) - self.pz) / 4.0;
            let bx_norm = delta_1d(self.px, self.ball_x as f32, self.spec.topology) / ARENA_LEN;
            let sp = self.spec.speed.max(1.0);
            return [
                dz.clamp(-1.0, 1.0),
                bx_norm.clamp(-1.0, 1.0),
                (self.ball_vz as f32 / sp).clamp(-1.0, 1.0),
                (self.ball_vx as f32 / sp).clamp(-1.0, 1.0),
                ((self.pz - self.arena_center().1) / ARENA_HALF).clamp(-1.0, 1.0),
                1.0,
            ];
        }
        let (tx, tz) = self.primary_target();
        let dx = delta_1d(self.px, tx, self.spec.topology);
        let dz = delta_1d(self.pz, tz, self.spec.topology);
        let dist = (dx * dx + dz * dz).sqrt();
        let (fwd_x, fwd_z) = (self.yaw.cos(), self.yaw.sin());
        let (cos_t, sin_t) = if dist > 1e-5 {
            (
                (dx * fwd_x + dz * fwd_z) / dist,
                (dx * (-fwd_z) + dz * fwd_x) / dist,
            )
        } else {
            (1.0, 0.0)
        };
        let (haz_sin, haz_close) = self.nearest_hazard_features(fwd_x, fwd_z);
        let ready = self.is_fire_ready() as i32;
        [
            cos_t.clamp(-1.0, 1.0),
            sin_t.clamp(-1.0, 1.0),
            (dist / ARENA_HALF).clamp(0.0, 1.0),
            haz_sin.clamp(-1.0, 1.0),
            haz_close.clamp(0.0, 1.0),
            if ready == 1 { 1.0 } else { -1.0 },
        ]
    }

    fn primary_target(&self) -> (f32, f32) {
        if self.relics_active > 0 {
            let mut best = (self.bx, self.bz);
            let mut best_d = f32::INFINITY;
            for r in &self.relics {
                if r.active {
                    let d = dist_xz(self.px, self.pz, r.x, r.z, self.spec.topology);
                    if d < best_d {
                        best_d = d;
                        best = (r.x, r.z);
                    }
                }
            }
            return best;
        }
        if self.spec.boss_phases > 0 && self.boss_hp > 0 {
            return (self.bx, self.bz);
        }
        self.arena_center()
    }

    fn nearest_hazard_features(&self, fwd_x: f32, fwd_z: f32) -> (f32, f32) {
        let mut best_d = f32::INFINITY;
        let mut best_dx = 0.0f32;
        let mut best_dz = 0.0f32;
        for p in self.spec.pillars() {
            let dx = delta_1d(self.px, p.x, self.spec.topology);
            let dz = delta_1d(self.pz, p.z, self.spec.topology);
            let d = (dx * dx + dz * dz).sqrt() - p.r;
            if d < best_d {
                best_d = d;
                best_dx = dx;
                best_dz = dz;
            }
        }
        for h in &self.hazards {
            let dx = delta_1d(self.px, h.x, self.spec.topology);
            let dz = delta_1d(self.pz, h.z, self.spec.topology);
            let d = (dx * dx + dz * dz).sqrt();
            if d < best_d {
                best_d = d;
                best_dx = dx;
                best_dz = dz;
            }
        }
        let mag = (best_dx * best_dx + best_dz * best_dz).sqrt();
        if mag < 1e-5 || !best_d.is_finite() {
            return (0.0, 0.0);
        }
        let sin_h = (best_dx * (-fwd_z) + best_dz * fwd_x) / mag;
        let close = (1.0 - (best_d / 4.0)).clamp(0.0, 1.0);
        (sin_h, close)
    }

    fn target_pos_active(&self) -> Option<(f32, f32)> {
        if self.spec.boss_phases > 0 && self.boss_hp > 0 {
            Some((self.bx, self.bz))
        } else if self.spec.boss_phases == 0 && self.spec.has_beam() {
            let (cx, cz) = self.arena_center();
            Some((cx, cz - 6.0))
        } else {
            None
        }
    }

    fn is_fire_ready(&self) -> bool {
        if self.cooldown_sec > 0.0 {
            return false;
        }
        if self.spec.relics_per_phase > 0 && self.charge < self.spec.relics_per_phase {
            return false;
        }
        let Some((tx, tz)) = self.target_pos_active() else {
            return false;
        };
        let (dx, dz) = (self.yaw.cos(), self.yaw.sin());
        let t_boss = ray_circle_xz(self.px, self.pz, dx, dz, tx, tz, BOSS_RADIUS);
        let Some(tb) = t_boss else {
            return false;
        };
        if tb > MAX_BEAM_RANGE {
            return false;
        }
        if self.mutants[MutantKind::Los.index()] {
            return true;
        }
        self.nearest_pillar_hit(dx, dz).is_none_or(|tp| tb < tp)
    }

    fn nearest_pillar_hit(&self, dx: f32, dz: f32) -> Option<f32> {
        let mut best: Option<f32> = None;
        for p in self.spec.pillars() {
            if let Some(tp) = ray_circle_xz(self.px, self.pz, dx, dz, p.x, p.z, p.r) {
                best = Some(best.map_or(tp, |cur| cur.min(tp)));
            }
        }
        best
    }

    /// Advance 1 deterministic tick using either `PolicyMlp` (AI mode) or `human_input` (Human mode).
    pub fn step_with_brain(&mut self, brain: &PolicyMlp, human_input: InputState) {
        let input = match self.mode {
            ControlMode::Ai => {
                let obs = self.observe();
                InputState::from_policy(brain.act_binary(&obs), self.spec.physics)
            }
            ControlMode::Human => human_input,
        };
        self.step(input);
    }

    /// Advance 1 fixed `1/60 s` physics tick with `input`.
    pub fn step(&mut self, input: InputState) {
        if !self.playing {
            return;
        }
        self.steps += 1;
        self.beam_timer = (self.beam_timer - FIXED_DT).max(0.0);
        self.invuln_sec = (self.invuln_sec - FIXED_DT).max(0.0);
        self.cooldown_sec = (self.cooldown_sec - FIXED_DT).max(0.0);

        if self.state != PlayState::Playing {
            self.end_hold_sec += FIXED_DT;
            if self.mode == ControlMode::Ai && self.end_hold_sec >= 2.0 {
                self.reset();
            }
            return;
        }

        if self.spec.physics == Physics::SweptElastic {
            self.step_swept_elastic(input);
        } else {
            self.step_kinematic(input);
        }
    }

    fn step_swept_elastic(&mut self, input: InputState) {
        let (cx, cz) = self.arena_center();
        let pad_spd = self.spec.speed * 1.15;
        let dz_in =
            (if input.forward { 1.0 } else { 0.0 }) - (if input.backward { 1.0 } else { 0.0 });
        self.pz += dz_in * pad_spd * FIXED_DT;
        let ai_dir = ((self.ball_z as f32) - self.ai_paddle_z).clamp(-1.0, 1.0);
        self.ai_paddle_z += ai_dir * pad_spd * 0.9 * FIXED_DT;

        if !self.mutants[MutantKind::Bounds.index()] {
            if self.spec.topology == Topology::FlatTorus {
                self.pz = wrap_torus(self.pz);
                self.ai_paddle_z = wrap_torus(self.ai_paddle_z);
            } else {
                let lim = ARENA_HALF - PADDLE_HALF_H;
                self.pz = self.pz.clamp(cz - lim, cz + lim);
                self.ai_paddle_z = self.ai_paddle_z.clamp(cz - lim, cz + lim);
            }
        }

        let target_speed = if self.mutants[MutantKind::Speed.index()] {
            f64::from(self.spec.speed) * 1.25
        } else {
            f64::from(self.spec.speed)
        };
        self.renorm_ball_speed(target_speed);

        if self.mutants[MutantKind::Swept.index()] {
            let coarse_dt = f64::from(FIXED_DT) * 5.0;
            let prev_x = self.ball_x;
            self.ball_x += self.ball_vx * coarse_dt;
            self.ball_z += self.ball_vz * coarse_dt;
            self.last_substep_travel =
                ((self.ball_vx * coarse_dt).hypot(self.ball_vz * coarse_dt)) as f32;
            let left_x = f64::from(cx - 9.5);
            let right_x = f64::from(cx + 9.5);
            let crossed = |px: f64| {
                (prev_x >= px && self.ball_x <= px) || (prev_x <= px && self.ball_x >= px)
            };
            if crossed(left_x) || crossed(right_x) {
                self.tunneled_last_tick = true;
            }
            self.finish_elastic_bounds(cx, cz);
            return;
        }

        let substeps = ((target_speed * f64::from(FIXED_DT)) / f64::from(self.min_dim * 0.25))
            .ceil()
            .max(1.0) as u32;
        let sub_dt = f64::from(FIXED_DT) / f64::from(substeps);
        self.last_substep_travel = (target_speed * sub_dt) as f32;
        self.tunneled_last_tick = false;

        for _ in 0..substeps {
            self.run_swept_substep(cx, cz, sub_dt, target_speed);
        }
        self.finish_elastic_bounds(cx, cz);
    }

    fn find_earliest_toi(&self, cx: f32, cz: f32, rem_dt: f64) -> Option<(f64, bool, bool)> {
        let lp_x = f64::from(cx - 9.5);
        let rp_x = f64::from(cx + 9.5);
        let hx = f64::from(PADDLE_HALF_W + BALL_RADIUS);
        let hz = f64::from(PADDLE_HALF_H + BALL_RADIUS);
        let mut best: Option<(f64, bool, bool)> = None;
        for (px, pz) in [
            (lp_x, f64::from(self.pz)),
            (rp_x, f64::from(self.ai_paddle_z)),
        ] {
            if let Some(hit) = swept_aabb_toi(
                [self.ball_x, self.ball_z],
                [self.ball_vx, self.ball_vz],
                [px, pz],
                [hx, hz],
                rem_dt,
            ) {
                best = Some(hit);
                break;
            }
        }
        let no_bounds = self.mutants[MutantKind::Bounds.index()];
        if !no_bounds && self.spec.topology != Topology::FlatTorus {
            best = pick_wall_toi(self.ball_z, self.ball_vz, cz, rem_dt, best);
        }
        best
    }

    fn run_swept_substep(&mut self, cx: f32, cz: f32, mut rem_dt: f64, target_speed: f64) {
        let lp_x = f64::from(cx - 9.5);
        let rp_x = f64::from(cx + 9.5);
        let hx = f64::from(PADDLE_HALF_W + BALL_RADIUS);

        for _ in 0..MAX_SUB_BOUNCES {
            if rem_dt <= 1e-9 {
                break;
            }
            let Some((toi, flip_x, flip_z)) = self.find_earliest_toi(cx, cz, rem_dt) else {
                self.ball_x += self.ball_vx * rem_dt;
                self.ball_z += self.ball_vz * rem_dt;
                break;
            };
            self.ball_x += self.ball_vx * rem_dt * toi;
            self.ball_z += self.ball_vz * rem_dt * toi;
            let approach_paddle = |px: f64| {
                (self.ball_x - px) * self.ball_vx < 0.0 && (self.ball_x - px).abs() <= hx + 0.05
            };
            if flip_x && (approach_paddle(lp_x) || approach_paddle(rp_x)) {
                self.ball_vx = -self.ball_vx;
                self.score = self.score.saturating_add(1);
            }
            if flip_z {
                self.ball_vz = -self.ball_vz;
            }
            self.renorm_ball_speed(target_speed);
            self.ball_x += self.ball_vx.signum() * 1e-7;
            self.ball_z += self.ball_vz.signum() * 1e-7;
            rem_dt *= 1.0 - toi;
        }
    }

    fn finish_elastic_bounds(&mut self, cx: f32, _cz: f32) {
        if self.mutants[MutantKind::Bounds.index()] {
            return;
        }
        let pillars = self.spec.pillars();
        if !self.mutants[MutantKind::Pillar.index()] && !pillars.is_empty() {
            let (mut bx, mut bz) = (self.ball_x as f32, self.ball_z as f32);
            for p in &pillars {
                let d_before = dist_xz(bx, bz, p.x, p.z, self.spec.topology);
                if d_before < p.r + BALL_RADIUS {
                    pushout_pair(
                        &mut bx,
                        &mut bz,
                        p.x,
                        p.z,
                        p.r + BALL_RADIUS,
                        self.spec.topology,
                    );
                    let nx = delta_1d(p.x, bx, self.spec.topology) as f64;
                    let nz = delta_1d(p.z, bz, self.spec.topology) as f64;
                    let mag = (nx * nx + nz * nz).sqrt().max(1e-9);
                    let (ux, uz) = (nx / mag, nz / mag);
                    let dot = self.ball_vx * ux + self.ball_vz * uz;
                    if dot < 0.0 {
                        self.ball_vx -= 2.0 * dot * ux;
                        self.ball_vz -= 2.0 * dot * uz;
                        let target = if self.mutants[MutantKind::Speed.index()] {
                            f64::from(self.spec.speed) * 1.25
                        } else {
                            f64::from(self.spec.speed)
                        };
                        self.renorm_ball_speed(target);
                    }
                }
            }
            self.ball_x = f64::from(bx);
            self.ball_z = f64::from(bz);
        }

        if self.spec.topology == Topology::FlatTorus {
            self.ball_x = f64::from(wrap_torus(self.ball_x as f32));
            self.ball_z = f64::from(wrap_torus(self.ball_z as f32));
        } else {
            let lim = f64::from(ARENA_HALF - BALL_RADIUS);
            let cxf = f64::from(cx);
            if self.ball_x < cxf - lim {
                self.serve_ball(1.0);
            } else if self.ball_x > cxf + lim {
                self.score = self.score.saturating_add(5);
                self.serve_ball(-1.0);
            }
            let (mut x32, mut z32) = (self.ball_x as f32, self.ball_z as f32);
            clamp_box(&mut x32, &mut z32, BALL_RADIUS);
            self.ball_x = f64::from(x32);
            self.ball_z = f64::from(z32);
        }
    }

    fn update_player_kinematics(&mut self, input: InputState) {
        let turn = (if input.right { 1.0 } else { 0.0 }) - (if input.left { 1.0 } else { 0.0 });
        self.yaw += turn * 4.0 * FIXED_DT;
        let (dx, dz) = (self.yaw.cos(), self.yaw.sin());
        let thrust = if input.forward { 1.0 } else { 0.0 };
        let speed_mutant = self.mutants[MutantKind::Speed.index()];
        let v_limit = if speed_mutant {
            self.spec.speed * 1.25
        } else {
            self.spec.speed
        };

        if self.spec.physics == Physics::GravityThrust {
            let accel = 22.0 * thrust + if speed_mutant { 6.0 } else { 0.0 };
            self.vx = self.vx * 0.96 + dx * accel * FIXED_DT;
            self.vz = self.vz * 0.96 + dz * accel * FIXED_DT;
        } else {
            self.vx = dx * v_limit * thrust;
            self.vz = dz * v_limit * thrust;
        }

        let cur = (self.vx * self.vx + self.vz * self.vz).sqrt();
        if speed_mutant {
            if cur < 0.5 {
                self.vx = dx * v_limit;
                self.vz = dz * v_limit;
            } else {
                let boosted = (cur * 1.25).min(v_limit);
                self.vx = (self.vx / cur) * boosted;
                self.vz = (self.vz / cur) * boosted;
            }
        } else if cur > self.spec.speed {
            let s = self.spec.speed / cur;
            self.vx *= s;
            self.vz *= s;
        }

        if self.mutants[MutantKind::Bounds.index()]
            && (self.vx * self.vx + self.vz * self.vz) < 0.25
        {
            self.vx = dx * self.spec.speed;
            self.vz = dz * self.spec.speed;
        }
        if self.mutants[MutantKind::Pillar.index()] && !self.spec.pillars().is_empty() {
            let p = self.spec.pillars()[0];
            let d = dist_xz(self.px, self.pz, p.x, p.z, self.spec.topology).max(1e-4);
            self.vx = (delta_1d(self.px, p.x, self.spec.topology) / d) * self.spec.speed;
            self.vz = (delta_1d(self.pz, p.z, self.spec.topology) / d) * self.spec.speed;
        }
        self.px += self.vx * FIXED_DT;
        self.pz += self.vz * FIXED_DT;
    }

    fn update_boss_motion(&mut self) {
        if self.spec.boss_phases == 0 || self.boss_hp == 0 {
            return;
        }
        self.bx += self.bvx * FIXED_DT;
        self.bz += self.bvz * FIXED_DT;
        if self.mutants[MutantKind::Bounds.index()] {
            return;
        }
        if self.spec.topology == Topology::FlatTorus {
            self.bx = wrap_torus(self.bx);
            self.bz = wrap_torus(self.bz);
        } else {
            let lim = ARENA_HALF - BOSS_RADIUS;
            if self.bx.abs() > lim {
                self.bvx = -self.bvx;
            }
            if self.bz.abs() > lim {
                self.bvz = -self.bvz;
            }
            clamp_box(&mut self.bx, &mut self.bz, BOSS_RADIUS);
        }
    }

    fn step_kinematic(&mut self, input: InputState) {
        if input.fire && self.cooldown_sec <= 0.0 {
            self.fire_beam();
            if self.state != PlayState::Playing {
                return;
            }
        }
        self.update_player_kinematics(input);
        self.update_boss_motion();

        if !self.mutants[MutantKind::Bounds.index()] {
            apply_topology(
                &mut self.px,
                &mut self.pz,
                PLAYER_RADIUS,
                self.spec.topology,
            );
        }
        if !self.mutants[MutantKind::Pillar.index()] {
            self.separate_pillars_all();
        }
        if !self.mutants[MutantKind::Bounds.index()] {
            apply_topology(
                &mut self.px,
                &mut self.pz,
                PLAYER_RADIUS,
                self.spec.topology,
            );
            if self.spec.boss_phases > 0 {
                apply_topology(&mut self.bx, &mut self.bz, BOSS_RADIUS, self.spec.topology);
            }
        }
        self.collect_relics();
        self.step_hazards();
    }

    fn separate_pillars_all(&mut self) {
        let pillars = self.spec.pillars();
        if pillars.is_empty() {
            return;
        }
        for _ in 0..3 {
            for p in &pillars {
                pushout_pair(
                    &mut self.px,
                    &mut self.pz,
                    p.x,
                    p.z,
                    PLAYER_RADIUS + p.r,
                    self.spec.topology,
                );
                if self.spec.boss_phases > 0 {
                    pushout_pair(
                        &mut self.bx,
                        &mut self.bz,
                        p.x,
                        p.z,
                        BOSS_RADIUS + p.r,
                        self.spec.topology,
                    );
                }
            }
        }
        if self.spec.boss_phases > 0 {
            // Mutual separation: boss yields inward when player is near wall/pillar
            let d = dist_xz(self.px, self.pz, self.bx, self.bz, self.spec.topology);
            if d < PLAYER_RADIUS + BOSS_RADIUS {
                pushout_pair(
                    &mut self.bx,
                    &mut self.bz,
                    self.px,
                    self.pz,
                    PLAYER_RADIUS + BOSS_RADIUS,
                    self.spec.topology,
                );
            }
        }
    }

    fn collect_relics(&mut self) {
        if self.spec.relics_per_phase == 0 || self.state != PlayState::Playing {
            return;
        }
        let pickup_r = PLAYER_RADIUS + 0.65;
        for r in &mut self.relics {
            if r.active && dist_xz(self.px, self.pz, r.x, r.z, self.spec.topology) <= pickup_r {
                r.active = false;
                self.relics_active = self.relics_active.saturating_sub(1);
                if !self.mutants[MutantKind::Relic.index()] {
                    self.relics_collected = self.relics_collected.saturating_add(1);
                    self.charge = self.relics_collected;
                    self.score = self.score.saturating_add(10);
                }
            }
        }
        if self.relics_active == 0
            && self.spec.boss_phases == 0
            && !self.mutants[MutantKind::Relic.index()]
        {
            self.relics_collected = 0;
            self.charge = 0;
            self.spawn_relics();
        }
    }

    fn step_hazards(&mut self) {
        if self.spec.boss_phases == 0 || self.boss_hp == 0 {
            return;
        }
        let no_bounds = self.mutants[MutantKind::Bounds.index()];
        for h in &mut self.hazards {
            h.x += h.vx * FIXED_DT;
            h.z += h.vz * FIXED_DT;
            if !no_bounds {
                if self.spec.topology == Topology::FlatTorus {
                    h.x = wrap_torus(h.x);
                    h.z = wrap_torus(h.z);
                } else {
                    let lim = ARENA_HALF - 0.5;
                    if h.x.abs() > lim {
                        h.vx = -h.vx;
                    }
                    if h.z.abs() > lim {
                        h.vz = -h.vz;
                    }
                    clamp_box(&mut h.x, &mut h.z, 0.5);
                }
            }
            if self.invuln_sec <= 0.0
                && dist_xz(self.px, self.pz, h.x, h.z, self.spec.topology) <= PLAYER_RADIUS + 0.45
            {
                self.invuln_sec = 1.5;
                self.lives = self.lives.saturating_sub(1);
                if self.lives == 0 {
                    self.state = PlayState::GameOver;
                }
            }
        }
    }

    /// Fire a Sunlight / Energy beam along `(cos yaw, sin yaw)` and evaluate analytical LOS occlusion.
    pub fn fire_beam(&mut self) {
        self.cooldown_sec = 0.35;
        self.beam_timer = 0.14;
        let (dx, dz) = (self.yaw.cos(), self.yaw.sin());
        let t_boss = self
            .target_pos_active()
            .and_then(|(tx, tz)| ray_circle_xz(self.px, self.pz, dx, dz, tx, tz, BOSS_RADIUS));
        let t_pillar = self.nearest_pillar_hit(dx, dz);
        let expected_hit =
            t_boss.is_some_and(|tb| tb <= MAX_BEAM_RANGE && t_pillar.is_none_or(|tp| tb < tp));
        let ignore_pillars = self.mutants[MutantKind::Los.index()];
        let actual_hit = if ignore_pillars {
            t_boss.is_some_and(|tb| tb <= MAX_BEAM_RANGE)
        } else {
            expected_hit
        };
        if actual_hit != expected_hit {
            self.los_violated = true;
        }
        let end_t = if actual_hit {
            t_boss.unwrap_or(MAX_BEAM_RANGE)
        } else {
            t_pillar.unwrap_or(18.0).min(18.0)
        };
        self.beam_end_x = self.px + dx * end_t;
        self.beam_end_z = self.pz + dz * end_t;

        if actual_hit
            && self.spec.boss_phases > 0
            && self.boss_hp > 0
            && (self.spec.relics_per_phase == 0 || self.charge >= self.spec.relics_per_phase)
        {
            self.boss_hp = self.boss_hp.saturating_sub(1);
            self.score = self.score.saturating_add(50);
            if self.boss_hp == 0 {
                self.state = PlayState::Victory;
                self.relics_active = 0;
                self.relics_collected = 0;
                self.charge = 0;
                self.relics.clear();
            } else {
                self.charge = 0;
                self.relics_collected = 0;
                self.spawn_relics();
                self.spawn_hazards();
            }
        }
    }

    /// Format strictly-ASCII telemetry metric readout (`[data-sim-metric]`).
    pub fn metric_text(&self) -> String {
        let mut out = String::with_capacity(64);
        out.push_str("score=");
        push_u32(&mut out, self.score);
        out.push_str(" hp=");
        push_u32(&mut out, u32::from(self.boss_hp));
        out.push_str(" charge=");
        push_u32(&mut out, u32::from(self.charge));
        out.push('/');
        push_u32(&mut out, u32::from(self.spec.relics_per_phase));
        out.push_str(" v=");
        let spd = if self.spec.physics == Physics::SweptElastic {
            self.ball_vx.hypot(self.ball_vz) as f32
        } else {
            self.vx.hypot(self.vz)
        };
        push_f32_fixed(&mut out, spd, 2);
        out
    }

    /// Format strictly-ASCII state badge (`Playing`, `Victory`, `GameOver`, `Seed`).
    pub fn state_label(&self) -> &'static str {
        match self.state {
            PlayState::Playing => "Playing",
            PlayState::Victory => "Victory",
            PlayState::GameOver => "GameOver",
        }
    }

    /// Format seed string manually.
    pub fn steps_text(&self) -> String {
        let mut s = String::new();
        push_u64(&mut s, self.steps);
        s
    }
}

/// Evaluate episode reward for Evolution Strategies (`K = 10 x 5 x 200 = 10,000` ticks).
fn eval_candidate(brain: &PolicyMlp, spec: &GameSpec, base_seed: u64, episodes: usize) -> f32 {
    let mut total = 0.0f32;
    for ep in 0..episodes {
        let mut ep_spec = spec.clone();
        ep_spec.seed = base_seed.wrapping_add((ep as u64 + 1) * 7919);
        let mut eng = Engine::new(ep_spec, false);
        for _ in 0..200 {
            let obs = eng.observe();
            total += obs[0] * 0.02 - obs[4] * 0.02;
            eng.step_with_brain(brain, InputState::default());
        }
        total += (eng.score as f32) + f32::from(eng.lives) * 5.0;
        if eng.state == PlayState::Victory {
            total += 100.0;
        }
    }
    total / (episodes as f32)
}

/// Deterministic Evolution Strategies (`Train +50 Episodes`: `K = 10` x `5` episodes x `200` ticks).
pub fn train_evolution_strategies(brain: &mut PolicyMlp, spec: &GameSpec, seed: u64) -> f32 {
    const K: usize = 10;
    const EPISODES: usize = 5;
    const SIGMA: f32 = 0.25;
    const LR: f32 = 0.15;

    let mut rng = Xorshift64::new(seed ^ 0x5452_4149_4e5f_4553);
    let mut noise = [[0.0f32; POLICY_WEIGHT_COUNT]; K];
    let mut rewards = [0.0f32; K];

    for k in 0..K {
        let mut cand = brain.clone();
        for (i, slot) in noise[k].iter_mut().enumerate() {
            let n = rng.next_approx_normal();
            *slot = n;
            cand.weights[i] = (cand.weights[i] + SIGMA * n).clamp(-6.0, 6.0);
        }
        rewards[k] = eval_candidate(&cand, spec, seed.wrapping_add(k as u64 * 31), EPISODES);
    }

    let mean: f32 = rewards.iter().sum::<f32>() / (K as f32);
    let var: f32 = rewards.iter().map(|r| (r - mean) * (r - mean)).sum::<f32>() / (K as f32);
    let std = var.sqrt().max(1e-5);

    for (i, bw) in brain.weights.iter_mut().enumerate() {
        let mut grad = 0.0f32;
        for k in 0..K {
            let adv = (rewards[k] - mean) / std;
            grad += adv * noise[k][i];
        }
        *bw = (*bw + (LR / (K as f32)) * grad).clamp(-6.0, 6.0);
    }
    mean
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::apr_brain::preset_brain;
    use crate::spec::TemplateId;

    #[test]
    fn torus_wrap_clamps_ieee754_negative_epsilon() {
        assert_eq!(wrap_torus(-1e-17_f32), 0.0);
        assert_eq!(wrap_torus(ARENA_LEN), 0.0);
        assert_eq!(wrap_torus(-1.0), ARENA_LEN - 1.0);
        assert_eq!(wrap_torus(ARENA_LEN + 2.5), 2.5);
        assert_eq!(wrap_torus(f32::NAN), 0.0);
    }

    #[test]
    fn mutant_metadata_and_input_mapping_roundtrip() {
        for m in MutantKind::ALL {
            assert_eq!(MutantKind::from_attr(m.as_str()), Some(m));
        }
        assert_eq!(MutantKind::from_attr("nope"), None);
        let inp = InputState::from_policy([true, false, true, true], Physics::SweptElastic);
        assert_eq!(
            inp.to_action_4(Physics::SweptElastic),
            [true, false, false, false]
        );
        let inp2 = InputState::from_policy([true, true, false, true], Physics::Se2RayCylinderLos);
        assert_eq!(
            inp2.to_action_4(Physics::Se2RayCylinderLos),
            [true, true, false, true]
        );
    }

    #[test]
    fn all_templates_step_cleanly_with_ai_and_es_training() {
        let brain = preset_brain("game-hunter");
        for tpl in [
            TemplateId::ElasticDuel,
            TemplateId::TorusHunter,
            TemplateId::PillarBoss3d,
            TemplateId::BlankSandbox,
        ] {
            let mut eng = Engine::new(GameSpec::from_template(tpl), false);
            for _ in 0..300 {
                eng.step_with_brain(&brain, InputState::default());
            }
            assert!(!eng.metric_text().is_empty());
            assert!(!eng.steps_text().is_empty());
            assert_eq!(eng.state_label(), "Playing");
        }

        let mut base = preset_brain("game-baseline");
        let before = base.clone();
        let mean_r = train_evolution_strategies(
            &mut base,
            &GameSpec::from_template(TemplateId::PillarBoss3d),
            42,
        );
        assert!(mean_r.is_finite());
        assert_ne!(base, before);
    }

    #[test]
    fn covers_swept_geometry_pillars_torus_and_phase_progression() {
        assert_eq!(ray_circle_xz(0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 2.0), Some(2.0));
        let (mut ox, mut oz) = (1.5, -2.0);
        pushout_pair(&mut ox, &mut oz, 1.5, -2.0, 1.0, Topology::BoundedBox);
        assert!((ox - 2.5).abs() < 1e-5);

        assert!(swept_aabb_toi([0.0, -2.0], [0.0, 20.0], [0.0, 0.0], [1.0, 1.0], 0.2).is_some());
        assert!(swept_aabb_toi([5.0, -2.0], [0.0, 20.0], [0.0, 0.0], [1.0, 1.0], 0.2).is_none());
        assert!(swept_aabb_toi([0.0, 5.0], [20.0, 0.0], [0.0, 0.0], [1.0, 1.0], 0.2).is_none());
        assert_eq!(pick_wall_toi(0.0, 0.0, 0.0, 0.016, None), None);
        assert!(pick_wall_toi(
            f64::from(ARENA_HALF - BALL_RADIUS - 0.1),
            10.0,
            0.0,
            0.05,
            Some((0.9, true, false)),
        )
        .is_some());

        let mut el = Engine::new(GameSpec::from_template(TemplateId::ElasticDuel), true);
        el.playing = false;
        el.step(InputState::default());
        assert_eq!(el.steps, 0);

        el.playing = true;
        el.mode = ControlMode::Human;
        let brain = preset_brain("game-hunter");
        el.step_with_brain(
            &brain,
            InputState {
                forward: true,
                ..InputState::default()
            },
        );
        assert_eq!(el.steps, 1);

        el.ball_x = 0.0;
        el.ball_z = f64::from(ARENA_HALF - BALL_RADIUS) - 0.5;
        el.ball_vx = 0.0;
        el.ball_vz = 0.5 / f64::from(FIXED_DT);
        el.run_swept_substep(0.0, 0.0, f64::from(FIXED_DT), 12.0);
        assert!(el.ball_vz < 0.0);

        el.ball_x = -9.5;
        el.ball_z = f64::from(el.pz - PADDLE_HALF_H - BALL_RADIUS - 0.1);
        el.ball_vx = 10.0;
        el.ball_vz = 15.0;
        el.run_swept_substep(0.0, 0.0, f64::from(FIXED_DT), 18.0);

        el.ball_vx = 0.0;
        el.ball_vz = 0.0;
        el.renorm_ball_speed(10.0);
        assert_eq!(el.ball_vx, 10.0);
        el.ball_x = f64::from(ARENA_HALF - BALL_RADIUS) + 0.5;
        el.finish_elastic_bounds(0.0, 0.0);
        assert!(el.score >= 5);

        assert!(el.toggle_mutant(MutantKind::Swept));
        el.spec.speed = 4.0;
        el.ball_x = -9.4;
        el.ball_vx = -4.0;
        el.ball_vz = 0.0;
        el.step(InputState::default());
        assert!(el.tunneled_last_tick);
        assert!(el.last_substep_travel >= el.min_dim * 0.5);
        el.tunneled_last_tick = false;
        el.ball_x = 9.4;
        el.ball_vx = 4.0;
        el.step(InputState::default());
        assert!(el.tunneled_last_tick);
        el.set_spec(GameSpec::from_template(TemplateId::BlankSandbox));
        assert!(!el.mutants[MutantKind::Swept.index()]);

        let mut torus_el = GameSpec::from_template(TemplateId::ElasticDuel);
        torus_el.topology = Topology::FlatTorus;
        let mut te = Engine::new(torus_el, false);
        te.step(InputState {
            forward: true,
            ..InputState::default()
        });
        assert!(te.toggle_mutant(MutantKind::Bounds));
        te.step(InputState::default());

        let mut pil_el = GameSpec::from_template(TemplateId::ElasticDuel);
        pil_el.topology = Topology::GothicNave4Pillars;
        let mut pe = Engine::new(pil_el, false);
        let p0 = pe.spec.pillars()[0];
        pe.ball_x = f64::from(p0.x - 0.1);
        pe.ball_z = f64::from(p0.z - 0.1);
        pe.ball_vx = 8.0;
        pe.ball_vz = 8.0;
        pe.finish_elastic_bounds(0.0, 0.0);
        assert!(pe.toggle_mutant(MutantKind::Speed));
        pe.ball_x = f64::from(p0.x - 0.1);
        pe.ball_z = f64::from(p0.z - 0.1);
        pe.ball_vx = -8.0;
        pe.ball_vz = -8.0;
        pe.finish_elastic_bounds(0.0, 0.0);
        pe.ball_x = f64::from(p0.x - 0.1);
        pe.ball_z = f64::from(p0.z - 0.1);
        pe.ball_vx = 8.0;
        pe.ball_vz = 8.0;
        pe.finish_elastic_bounds(0.0, 0.0);
    }

    #[test]
    fn covers_kinematic_boss_phases_hazards_los_and_victory_es() {
        let mut th_spec = GameSpec::from_template(TemplateId::TorusHunter);
        th_spec.boss_phases = 0;
        let mut th = Engine::new(th_spec, false);
        // Collect 1 relic with Relic mutant ON, then toggle Relic mutant OFF (covers !active loop skip)
        th.relics[0].active = false;
        assert!(th.toggle_mutant(MutantKind::Relic));
        assert!(th.relics[2].active);
        th.relics[2].x = th.px;
        th.relics[2].z = th.pz;
        let before_coll = th.relics_collected;
        th.step(InputState::default());
        assert_eq!(th.relics_collected, before_coll);
        assert!(th.toggle_mutant(MutantKind::Relic));
        for r in &mut th.relics {
            r.x = th.px;
            r.z = th.pz;
        }
        assert_eq!(th.observe()[0], 1.0);
        th.step(InputState::default());
        assert_eq!(th.relics_active, th.spec.relics_per_phase);

        // Right paddle swept bounce covers approach_paddle(lp_x)==false && approach_paddle(rp_x)==true
        let mut rp = Engine::new(GameSpec::from_template(TemplateId::ElasticDuel), false);
        rp.ball_x = f64::from(9.5 - PADDLE_HALF_W - BALL_RADIUS - 0.01);
        rp.ball_z = f64::from(rp.ai_paddle_z);
        rp.ball_vx = 12.0;
        rp.ball_vz = 0.0;
        rp.step(InputState::default());
        assert!(rp.ball_vx < 0.0);

        let mut sb_spec = GameSpec::from_template(TemplateId::BlankSandbox);
        sb_spec.topology = Topology::GothicNave4Pillars;
        sb_spec.physics = Physics::Se2RayCylinderLos;
        let mut sb = Engine::new(sb_spec, false);
        let (cx, cz) = sb.arena_center();
        sb.px = cx;
        sb.pz = cz;
        sb.yaw = -std::f32::consts::FRAC_PI_2;
        assert!(sb.observe()[5] > 0.0);
        assert!(sb.toggle_mutant(MutantKind::Los));
        assert!(sb.observe()[5] > 0.0);
        assert!(sb.toggle_mutant(MutantKind::Los));
        sb.yaw = std::f32::consts::FRAC_PI_2;
        assert!(sb.observe()[5] < 0.0);
        // Ray blocked by pillar (-4.5, -4.5) in front of virtual target (0, -6)
        sb.px = -6.0;
        sb.pz = -4.0;
        sb.yaw = (-(2.0f32)).atan2(6.0);
        let _ = sb.observe();
        // Aim directly toward pillar (-4.5, -4.5) while targeting boss in PillarBoss3d
        let mut pil_los = Engine::new(GameSpec::from_template(TemplateId::PillarBoss3d), false);
        pil_los.charge = pil_los.spec.relics_per_phase;
        pil_los.px = -7.5;
        pil_los.pz = -7.5;
        pil_los.bx = -1.0;
        pil_los.bz = -1.0;
        pil_los.yaw = std::f32::consts::FRAC_PI_4;
        assert!(pil_los.observe()[5] < 0.0);

        sb.px = cx;
        sb.pz = 50.0;
        sb.yaw = -std::f32::consts::FRAC_PI_2;
        assert!(sb.observe()[5] < 0.0);

        let mut boss_spec = GameSpec::from_template(TemplateId::PillarBoss3d);
        boss_spec.relics_per_phase = 0;
        boss_spec.boss_phases = 3;
        let mut boss = Engine::new(boss_spec, false);
        assert!(boss.toggle_mutant(MutantKind::Speed));
        boss.step(InputState::default());
        boss.step(InputState {
            forward: true,
            ..InputState::default()
        });
        assert!(boss.toggle_mutant(MutantKind::Speed));

        assert!(boss.toggle_mutant(MutantKind::Bounds));
        boss.vx = 0.0;
        boss.vz = 0.0;
        boss.step(InputState::default());
        assert!(boss.toggle_mutant(MutantKind::Bounds));

        boss.bx = 0.0;
        boss.bz = ARENA_HALF - BOSS_RADIUS + 0.5;
        boss.bvz = 5.0;
        boss.px = boss.bx;
        boss.pz = boss.bz;
        boss.step(InputState::default());
        assert!(boss.bvz < 0.0 || boss.bz <= ARENA_HALF);

        assert!(boss.toggle_mutant(MutantKind::Los));
        assert!(boss.toggle_mutant(MutantKind::Los));

        for _ in 0..3 {
            boss.cooldown_sec = 0.0;
            boss.px = boss.bx - 3.0;
            boss.pz = boss.bz;
            boss.yaw = 0.0;
            boss.step(InputState {
                fire: true,
                ..InputState::default()
            });
        }
        assert_eq!(boss.state_label(), "Victory");
        for _ in 0..125 {
            boss.step(InputState::default());
        }
        assert_eq!(boss.state_label(), "Playing");

        boss.hazards.push(HazardBolt {
            x: 0.0,
            z: ARENA_HALF,
            vx: 0.0,
            vz: 4.0,
        });
        boss.step(InputState::default());
        for _ in 0..3 {
            boss.invuln_sec = 0.0;
            boss.hazards[0].x = boss.px;
            boss.hazards[0].z = boss.pz;
            boss.step(InputState::default());
        }
        assert_eq!(boss.state_label(), "GameOver");

        let mut quick_win = GameSpec::from_template(TemplateId::PillarBoss3d);
        quick_win.topology = Topology::BoundedBox;
        quick_win.relics_per_phase = 0;
        quick_win.boss_phases = 1;
        let mut es_brain = preset_brain("game-hunter");
        let win_mean = train_evolution_strategies(&mut es_brain, &quick_win, 7);
        assert!(win_mean.is_finite());

        let mut hk = HeldKeys::default();
        for k in [
            "w",
            "s",
            "a",
            "d",
            "ArrowUp",
            "ArrowDown",
            "ArrowLeft",
            "ArrowRight",
            "Space",
        ] {
            assert!(hk.set_key(k, true));
        }
        assert!(!hk.set_key("F1", true));
        assert!(hk.to_input().fire);
        assert!(hk.apply_drag(DragDirs {
            left: true,
            right: false,
            up: true,
            down: false,
        }));
        assert!(hk.to_input().left);
        hk.clear();
        assert_eq!(hk.to_input(), InputState::default());

        let mut dt = DragTracker::default();
        assert_eq!(dt.active_id(), None);
        assert_eq!(dt.update(1, 0.0, 0.0), None);
        assert!(dt.begin(1, 40.0, 40.0));
        assert_eq!(dt.active_id(), Some(1));
        // Secondary pointer must not overwrite active drag
        assert!(!dt.begin(99, 10.0, 10.0));
        assert!(!dt.end(99));
        assert_eq!(dt.update(2, 60.0, 40.0), None);
        assert_eq!(dt.update(1, 44.0, 44.0), None);
        let d1 = dt.update(1, 80.0, 80.0).unwrap();
        assert!(d1.right && d1.down);
        let d2 = dt.update(1, 40.0, 40.0).unwrap();
        assert!(d2.left && d2.up);
        assert!(!dt.end(2));
        assert!(dt.end(1));
        assert_eq!(dt.clear(), None);
        assert!(dt.begin(4, 20.0, 20.0));
        assert_eq!(dt.clear(), Some(4));
        assert!(!dt.end(1));
    }
}
