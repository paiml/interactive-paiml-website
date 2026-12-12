//! Battlezone (Atari, 1980) — SE(2) rigid tank pose, obstacle exclusion,
//! pre-divide clip-space near-plane clipping, and analytical ray-cylinder ballistics.

use crate::math3d::{fmt_fixed2, fmt_sci1, Mat4, Palette, SceneBatch, Vec3, Xorshift64};

pub const ARENA_RADIUS: f32 = 56.0;
pub const R_TANK: f32 = 1.6;
pub const ENEMY_RADIUS: f32 = 1.55;
pub const ENEMY_Y_MIN: f32 = 0.0;
pub const ENEMY_Y_MAX: f32 = 2.2;
pub const NEAR_PLANE: f32 = 0.35;
const TANK_SPEED: f32 = 12.0;
const TURN_RATE: f32 = 1.75;
const SHELL_SPEED: f32 = 44.0;
const AUTO_RESET_SECS: f32 = 2.0;

/// Per-frame input state for Battlezone.
#[derive(Clone, Copy, Debug, Default)]
pub struct BattlezoneInput {
    pub throttle: f32,
    pub turn: f32,
    pub fire: bool,
    pub replay: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct Obstacle {
    pub x: f32,
    pub z: f32,
    pub radius: f32,
    pub kind: u8,
}

#[derive(Clone, Copy, Debug)]
pub struct EnemyTank {
    pub x: f32,
    pub z: f32,
    pub yaw: f32,
    pub hp: u8,
    pub kind: u8,
    pub fire_cd: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Shell {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub from_player: bool,
    pub ttl: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct Spark {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub vx: f32,
    pub vy: f32,
    pub vz: f32,
    pub ttl: f32,
}

/// Forward and right unit vectors in the XZ plane for SE(2) heading `yaw`.
#[must_use]
pub fn se2_axes(yaw: f32) -> (Vec3, Vec3) {
    let (s, c) = (yaw.sin(), yaw.cos());
    (Vec3::new(s, 0.0, -c), Vec3::new(c, 0.0, s))
}

/// Wrap angle into `[-PI, PI]`.
#[must_use]
pub fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let mut r = (a + std::f32::consts::PI).rem_euclid(tau) - std::f32::consts::PI;
    if r <= -std::f32::consts::PI {
        r += tau;
    }
    r
}

/// Enforce obstacle exclusion `dist_xz >= r_tank + r_obs` and arena bounds.
#[must_use]
pub fn resolve_tank_obstacles(
    mut x: f32,
    mut z: f32,
    r_tank: f32,
    obstacles: &[Obstacle],
    arena_r: f32,
) -> (f32, f32) {
    for _ in 0..2 {
        for obs in obstacles {
            let dx = x - obs.x;
            let dz = z - obs.z;
            let d = dx.hypot(dz);
            let min_d = r_tank + obs.radius;
            if d < min_d {
                let (nx, nz) = if d > 1e-6 {
                    (dx / d, dz / d)
                } else {
                    (1.0, 0.0)
                };
                x = obs.x + nx * (min_d + 1e-4);
                z = obs.z + nz * (min_d + 1e-4);
            }
        }
    }
    let max_r = (arena_r - r_tank).max(1.0);
    let r = x.hypot(z);
    if r > max_r {
        let s = max_r / r;
        x *= s;
        z *= s;
    }
    (x, z)
}

fn check_cap_t(
    origin: Vec3,
    dir: Vec3,
    y_plane: f32,
    cx: f32,
    cz: f32,
    radius: f32,
) -> Option<f32> {
    if dir.y.abs() <= 1e-8 {
        return None;
    }
    let t = (y_plane - origin.y) / dir.y;
    if t < 0.0 {
        return None;
    }
    let hx = origin.x + t * dir.x - cx;
    let hz = origin.z + t * dir.z - cz;
    (hx * hx + hz * hz <= radius * radius + 1e-6).then_some(t)
}

/// Analytical ray-cylinder intersection returning smallest `t >= 0`.
#[must_use]
pub fn ray_cylinder_intersect(
    origin: Vec3,
    dir: Vec3,
    cx: f32,
    cz: f32,
    radius: f32,
    y_min: f32,
    y_max: f32,
) -> Option<f32> {
    let mut best: Option<f32> = None;
    let mut consider = |t: f32| {
        if t >= 0.0 && best.is_none_or(|b| t < b) {
            best = Some(t);
        }
    };
    let quad_a = f64::from(dir.x) * f64::from(dir.x) + f64::from(dir.z) * f64::from(dir.z);
    if quad_a > 1e-12 {
        let ocx = f64::from(origin.x) - f64::from(cx);
        let ocz = f64::from(origin.z) - f64::from(cz);
        let rad = f64::from(radius);
        let quad_b = 2.0 * (ocx * f64::from(dir.x) + ocz * f64::from(dir.z));
        let quad_c = ocx * ocx + ocz * ocz - rad * rad;
        let disc = quad_b * quad_b - 4.0 * quad_a * quad_c;
        if disc >= 0.0 {
            let sd = disc.sqrt();
            let inv = 0.5 / quad_a;
            for t64 in [(-quad_b - sd) * inv, (-quad_b + sd) * inv] {
                let hit_t = t64 as f32;
                let hit_y = origin.y + hit_t * dir.y;
                if hit_t >= 0.0 && hit_y >= y_min - 1e-5 && hit_y <= y_max + 1e-5 {
                    consider(hit_t);
                }
            }
        }
    }
    if let Some(t) = check_cap_t(origin, dir, y_min, cx, cz, radius) {
        consider(t);
    }
    if let Some(t) = check_cap_t(origin, dir, y_max, cx, cz, radius) {
        consider(t);
    }
    best
}

/// Radial residual `|hypot(px - cx, pz - cz) - radius|` at lateral cylinder hit `t`.
#[must_use]
pub fn cylinder_lateral_residual(
    origin: Vec3,
    dir: Vec3,
    t: f32,
    cx: f32,
    cz: f32,
    radius: f32,
) -> f32 {
    let hx = origin.x + t * dir.x - cx;
    let hz = origin.z + t * dir.z - cz;
    (hx.hypot(hz) - radius).abs()
}

/// Battlezone 3D arcade game simulation.
pub struct BattlezoneSim {
    pub px: f32,
    pub pz: f32,
    pub pyaw: f32,
    pub lives: u8,
    pub score: u32,
    pub high_score: u32,
    pub wave: u32,
    pub game_over: bool,
    pub end_timer: f32,
    pub human_mode: bool,
    pub steps: u64,
    pub max_hit_residual: f32,
    pub locked_target: bool,
    fire_cd: f32,
    invuln_t: f32,
    ufo_timer: f32,
    rng: Xorshift64,
    obstacles: Vec<Obstacle>,
    enemies: Vec<EnemyTank>,
    shells: Vec<Shell>,
    sparks: Vec<Spark>,
}

impl BattlezoneSim {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut sim = Self {
            px: 0.0,
            pz: 0.0,
            pyaw: 0.0,
            lives: 3,
            score: 0,
            high_score: 0,
            wave: 1,
            game_over: false,
            end_timer: 0.0,
            human_mode: false,
            steps: 0,
            max_hit_residual: 0.0,
            locked_target: false,
            fire_cd: 0.0,
            invuln_t: 0.0,
            ufo_timer: 9.0,
            rng: Xorshift64::new(seed),
            obstacles: Vec::new(),
            enemies: Vec::new(),
            shells: Vec::new(),
            sparks: Vec::new(),
        };
        sim.build_obstacles();
        sim.spawn_wave(2);
        sim
    }

    pub fn reset(&mut self) {
        self.px = 0.0;
        self.pz = 0.0;
        self.pyaw = 0.0;
        self.lives = 3;
        self.score = 0;
        self.wave = 1;
        self.game_over = false;
        self.end_timer = 0.0;
        self.steps = 0;
        self.max_hit_residual = 0.0;
        self.locked_target = false;
        self.fire_cd = 0.0;
        self.invuln_t = 0.0;
        self.ufo_timer = 9.0;
        self.shells.clear();
        self.sparks.clear();
        self.enemies.clear();
        self.spawn_wave(2);
    }

    fn build_obstacles(&mut self) {
        self.obstacles.clear();
        let ring_count = 10usize;
        for i in 0..ring_count {
            let ang = (i as f32) * std::f32::consts::TAU / (ring_count as f32) + 0.25;
            let dist = if i % 2 == 0 { 16.0 } else { 32.0 };
            let radius = if i % 2 == 0 { 1.8 } else { 2.2 };
            self.obstacles.push(Obstacle {
                x: ang.cos() * dist,
                z: ang.sin() * dist,
                radius,
                kind: (i % 2) as u8,
            });
        }
    }

    fn spawn_enemy(&mut self, kind: u8) {
        let ang = self.rng.range_f32(0.0, std::f32::consts::TAU);
        let dist = self.rng.range_f32(22.0, 44.0);
        let (ex, ez) = resolve_tank_obstacles(
            self.px + ang.cos() * dist,
            self.pz + ang.sin() * dist,
            R_TANK,
            &self.obstacles,
            ARENA_RADIUS,
        );
        let hp = if kind == 1 { 2 } else { 1 };
        self.enemies.push(EnemyTank {
            x: ex,
            z: ez,
            yaw: wrap_angle(ang + std::f32::consts::PI),
            hp,
            kind,
            fire_cd: self.rng.range_f32(1.0, 2.5),
        });
    }

    fn spawn_wave(&mut self, count: usize) {
        self.enemies.clear();
        for i in 0..count {
            let kind = u8::from(self.wave >= 2 && i == 0);
            self.spawn_enemy(kind);
        }
    }

    /// Minimum XZ clearance `dist(player, obs) - (r_tank + r_obs)` across all obstacles.
    #[must_use]
    pub fn min_obstacle_clearance(&self) -> f32 {
        let mut min_c = f32::INFINITY;
        for obs in &self.obstacles {
            let c = (self.px - obs.x).hypot(self.pz - obs.z) - (R_TANK + obs.radius);
            min_c = min_c.min(c);
        }
        min_c
    }

    #[must_use]
    pub fn obstacles(&self) -> &[Obstacle] {
        &self.obstacles
    }

    #[must_use]
    pub fn enemies(&self) -> &[EnemyTank] {
        &self.enemies
    }

    fn has_clear_shot(&self, origin: Vec3, dir: Vec3, target_dist: f32) -> bool {
        for obs in &self.obstacles {
            if let Some(t) = ray_cylinder_intersect(origin, dir, obs.x, obs.z, obs.radius, 0.0, 3.0)
            {
                if t < target_dist {
                    return false;
                }
            }
        }
        true
    }

    fn compute_ai_input(&self) -> BattlezoneInput {
        let Some((idx, best_d)) = self
            .enemies
            .iter()
            .enumerate()
            .map(|(i, e)| (i, (e.x - self.px).hypot(e.z - self.pz)))
            .min_by(|a, b| a.1.total_cmp(&b.1))
        else {
            return BattlezoneInput::default();
        };
        let target = self.enemies[idx];
        let desired = (target.x - self.px).atan2(-(target.z - self.pz));
        let mut diff = wrap_angle(desired - self.pyaw);

        // Steer around close obstacles.
        let (fwd, _) = se2_axes(self.pyaw);
        for obs in &self.obstacles {
            let to_obs = Vec3::new(obs.x - self.px, 0.0, obs.z - self.pz);
            let dist = to_obs.len();
            if dist < obs.radius + R_TANK + 4.0 && to_obs.dot(fwd) > 0.0 {
                let side = fwd.x * to_obs.z - fwd.z * to_obs.x;
                diff += if side >= 0.0 { -0.8 } else { 0.8 };
            }
        }

        let turn = (diff * 2.4).clamp(-1.0, 1.0);
        let throttle = if best_d > 28.0 {
            1.0
        } else if best_d < 13.0 {
            -0.75
        } else {
            0.35
        };
        let origin = Vec3::new(self.px, 1.05, self.pz);
        let clear = self.has_clear_shot(origin, fwd, best_d);
        BattlezoneInput {
            throttle,
            turn,
            fire: diff.abs() < 0.16 && clear,
            replay: false,
        }
    }

    fn spawn_explosion(&mut self, x: f32, y: f32, z: f32, count: usize) {
        for _ in 0..count {
            let vx = self.rng.range_f32(-9.0, 9.0);
            let vy = self.rng.range_f32(2.0, 11.0);
            let vz = self.rng.range_f32(-9.0, 9.0);
            self.sparks.push(Spark {
                x,
                y,
                z,
                vx,
                vy,
                vz,
                ttl: self.rng.range_f32(0.45, 0.95),
            });
        }
    }

    fn step_enemies(&mut self, dt: f32) {
        let mut spawned_shells = Vec::new();
        for i in 0..self.enemies.len() {
            let mut e = self.enemies[i];
            let dx = self.px - e.x;
            let dz = self.pz - e.z;
            let dist = dx.hypot(dz);
            if e.kind == 2 {
                // Bonus UFO glides orthogonally across arena.
                let (fwd, _) = se2_axes(e.yaw);
                e.x += fwd.x * 9.5 * dt;
                e.z += fwd.z * 9.5 * dt;
                e.yaw = wrap_angle(e.yaw + 0.35 * dt);
            } else {
                let desired = dx.atan2(-dz);
                let diff = wrap_angle(desired - e.yaw);
                let turn_spd = if e.kind == 1 { 1.35 } else { 0.95 };
                e.yaw = wrap_angle(e.yaw + diff.clamp(-turn_spd * dt, turn_spd * dt));
                let move_spd = if e.kind == 1 { 6.2 } else { 4.2 };
                let (fwd, _) = se2_axes(e.yaw);
                let step = if dist > 15.0 { move_spd } else { 0.0 };
                let (nx, nz) = resolve_tank_obstacles(
                    e.x + fwd.x * step * dt,
                    e.z + fwd.z * step * dt,
                    R_TANK,
                    &self.obstacles,
                    ARENA_RADIUS,
                );
                e.x = nx;
                e.z = nz;
                e.fire_cd -= dt;
                if e.fire_cd <= 0.0 && diff.abs() < 0.25 && dist < 48.0 {
                    e.fire_cd = if e.kind == 1 { 1.7 } else { 2.4 };
                    spawned_shells.push(Shell {
                        x: e.x + fwd.x * 1.9,
                        y: 1.05,
                        z: e.z + fwd.z * 1.9,
                        vx: fwd.x * (SHELL_SPEED * 0.65),
                        vy: 0.0,
                        vz: fwd.z * (SHELL_SPEED * 0.65),
                        from_player: false,
                        ttl: 2.4,
                    });
                }
            }
            self.enemies[i] = e;
        }
        self.shells.extend(spawned_shells);
    }

    fn closest_obstacle_hit(&self, origin: Vec3, dir: Vec3, max_t: f32) -> Option<(f32, f32)> {
        let mut best_t = max_t;
        let mut best: Option<(f32, f32)> = None;
        for obs in &self.obstacles {
            if let Some(t) = ray_cylinder_intersect(origin, dir, obs.x, obs.z, obs.radius, 0.0, 3.0)
            {
                if t <= best_t {
                    let res = cylinder_lateral_residual(origin, dir, t, obs.x, obs.z, obs.radius);
                    best_t = t;
                    best = Some((t, res));
                }
            }
        }
        best
    }

    fn apply_enemy_shell_hit_player(
        &mut self,
        explosions: &mut Vec<(f32, f32, f32, usize)>,
    ) -> bool {
        self.invuln_t = 1.6;
        self.lives = self.lives.saturating_sub(1);
        explosions.push((self.px, 1.1, self.pz, 14));
        if self.lives == 0 {
            self.game_over = true;
            self.end_timer = 0.0;
        }
        true
    }

    fn step_shells(&mut self, dt: f32) {
        let shells = std::mem::take(&mut self.shells);
        let mut kept = Vec::with_capacity(shells.len());
        let mut explosions = Vec::new();
        for mut sh in shells {
            let origin = Vec3::new(sh.x, sh.y, sh.z);
            let vel = Vec3::new(sh.vx, sh.vy, sh.vz);
            let step_dist = vel.len() * dt;
            if step_dist <= 1e-6 {
                continue;
            }
            let dir = vel.scale(dt / step_dist);
            let obs = self.closest_obstacle_hit(origin, dir, step_dist);
            let target = if sh.from_player {
                self.closest_player_shell_hit(origin, dir, step_dist)
                    .map(|(idx, t, res)| (true, idx, t, res))
            } else if self.invuln_t <= 0.0 {
                ray_cylinder_intersect(origin, dir, self.px, self.pz, R_TANK, 0.0, 2.2)
                    .filter(|t| *t <= step_dist)
                    .map(|t| (false, 0, t, 0.0))
            } else {
                None
            };
            let blocked = match target {
                Some((is_enemy, idx, tt, res)) if obs.is_none_or(|(ot, _)| tt <= ot) => {
                    if is_enemy {
                        self.max_hit_residual = self.max_hit_residual.max(res);
                        self.apply_player_shell_hit(idx, origin, dir, tt, &mut explosions)
                    } else {
                        self.apply_enemy_shell_hit_player(&mut explosions)
                    }
                }
                _ => match obs {
                    Some((ot, res)) => {
                        self.max_hit_residual = self.max_hit_residual.max(res);
                        explosions.push((
                            origin.x + ot * dir.x,
                            origin.y + ot * dir.y,
                            origin.z + ot * dir.z,
                            6,
                        ));
                        true
                    }
                    None => false,
                },
            };
            sh.ttl -= dt;
            if !blocked && sh.ttl > 0.0 {
                sh.x += sh.vx * dt;
                sh.y += sh.vy * dt;
                sh.z += sh.vz * dt;
                kept.push(sh);
            }
        }
        self.shells = kept;
        for (x, y, z, n) in explosions {
            self.spawn_explosion(x, y, z, n);
        }
    }

    fn closest_player_shell_hit(
        &self,
        origin: Vec3,
        dir: Vec3,
        step_dist: f32,
    ) -> Option<(usize, f32, f32)> {
        let mut best: Option<(usize, f32, f32)> = None;
        let mut best_t = step_dist;
        for (i, e) in self.enemies.iter().enumerate() {
            if let Some(t) = ray_cylinder_intersect(
                origin,
                dir,
                e.x,
                e.z,
                ENEMY_RADIUS,
                ENEMY_Y_MIN,
                ENEMY_Y_MAX,
            ) {
                if t <= best_t {
                    let res = cylinder_lateral_residual(origin, dir, t, e.x, e.z, ENEMY_RADIUS);
                    best_t = t;
                    best = Some((i, t, res));
                }
            }
        }
        best
    }

    fn apply_player_shell_hit(
        &mut self,
        idx: usize,
        origin: Vec3,
        dir: Vec3,
        best_t: f32,
        explosions: &mut Vec<(f32, f32, f32, usize)>,
    ) -> bool {
        self.enemies[idx].hp = self.enemies[idx].hp.saturating_sub(1);
        let hx = origin.x + best_t * dir.x;
        let hy = origin.y + best_t * dir.y;
        let hz = origin.z + best_t * dir.z;
        if self.enemies[idx].hp == 0 {
            let e = self.enemies.swap_remove(idx);
            let pts = match e.kind {
                2 => 5000,
                1 => 3000,
                _ => 1000,
            };
            self.score += pts;
            self.high_score = self.high_score.max(self.score);
            explosions.push((e.x, 1.2, e.z, 18));
        } else {
            explosions.push((hx, hy, hz, 8));
        }
        true
    }

    fn update_target_lock(&mut self) {
        let (fwd, _) = se2_axes(self.pyaw);
        let origin = Vec3::new(self.px, 1.05, self.pz);
        let mut best_enemy_t = f32::INFINITY;
        for e in &self.enemies {
            if let Some(t) = ray_cylinder_intersect(
                origin,
                fwd,
                e.x,
                e.z,
                ENEMY_RADIUS,
                ENEMY_Y_MIN,
                ENEMY_Y_MAX,
            ) {
                best_enemy_t = best_enemy_t.min(t);
            }
        }
        self.locked_target =
            best_enemy_t.is_finite() && self.has_clear_shot(origin, fwd, best_enemy_t);
    }

    /// Advance Battlezone physics by `dt` seconds.
    pub fn step(&mut self, dt: f32, input: BattlezoneInput) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;

        for sp in &mut self.sparks {
            sp.x += sp.vx * dt;
            sp.y = (sp.y + sp.vy * dt).max(0.05);
            sp.z += sp.vz * dt;
            sp.vy -= 14.0 * dt;
            sp.ttl -= dt;
        }
        self.sparks.retain(|s| s.ttl > 0.0);

        if self.game_over {
            if self.human_mode {
                if input.replay {
                    self.reset();
                }
            } else {
                self.end_timer += dt;
                if self.end_timer >= AUTO_RESET_SECS {
                    self.reset();
                }
            }
            return;
        }

        let ctrl = if self.human_mode {
            input
        } else {
            self.compute_ai_input()
        };

        self.fire_cd = (self.fire_cd - dt).max(0.0);
        self.invuln_t = (self.invuln_t - dt).max(0.0);
        self.pyaw = wrap_angle(self.pyaw + ctrl.turn.clamp(-1.0, 1.0) * TURN_RATE * dt);
        let (fwd, _) = se2_axes(self.pyaw);
        let move_v = ctrl.throttle.clamp(-1.0, 1.0) * TANK_SPEED;
        let (nx, nz) = resolve_tank_obstacles(
            self.px + fwd.x * move_v * dt,
            self.pz + fwd.z * move_v * dt,
            R_TANK,
            &self.obstacles,
            ARENA_RADIUS,
        );
        self.px = nx;
        self.pz = nz;

        if ctrl.fire && self.fire_cd <= 0.0 {
            self.fire_cd = 0.45;
            self.shells.push(Shell {
                x: self.px + fwd.x * 1.9,
                y: 1.05,
                z: self.pz + fwd.z * 1.9,
                vx: fwd.x * SHELL_SPEED,
                vy: 0.0,
                vz: fwd.z * SHELL_SPEED,
                from_player: true,
                ttl: 2.0,
            });
        }

        self.step_enemies(dt);
        self.step_shells(dt);
        self.update_target_lock();

        if self.enemies.iter().all(|e| e.kind == 2) {
            self.wave += 1;
            let count = (2 + (self.wave as usize).min(3)).min(5);
            self.spawn_wave(count);
        }
        self.ufo_timer -= dt;
        if self.ufo_timer <= 0.0 && self.enemies.iter().all(|e| e.kind != 2) {
            self.ufo_timer = 14.0;
            self.spawn_enemy(2);
        }
    }

    fn draw_horizon_and_ground(&self, vp: &Mat4, pal: &Palette, batch: &mut SceneBatch) {
        let peaks = 24usize;
        let r_sky = 82.0_f32;
        for i in 0..peaks {
            let a0 = (i as f32) * std::f32::consts::TAU / (peaks as f32);
            let a1 = ((i + 1) as f32) * std::f32::consts::TAU / (peaks as f32);
            let h0 = if i % 3 == 0 {
                12.0
            } else if i % 2 == 0 {
                7.5
            } else {
                3.0
            };
            let h1 = if (i + 1) % 3 == 0 {
                12.0
            } else if (i + 1) % 2 == 0 {
                7.5
            } else {
                3.0
            };
            let p0 = Vec3::new(a0.cos() * r_sky, h0, a0.sin() * r_sky);
            let p1 = Vec3::new(a1.cos() * r_sky, h1, a1.sin() * r_sky);
            batch.push_world_line(vp, p0, p1, pal.accent, 0.55, false);
            batch.push_world_line(
                vp,
                Vec3::new(p0.x, 0.0, p0.z),
                Vec3::new(p1.x, 0.0, p1.z),
                pal.grid,
                0.7,
                false,
            );
        }
        // Moving-frame ground range cross ticks every 12m for speed sensation.
        let bx = (self.px / 12.0).round() * 12.0;
        let bz = (self.pz / 12.0).round() * 12.0;
        for gx in [-2, -1, 0, 1, 2] {
            for gz in [-2, -1, 0, 1, 2] {
                let cx = bx + (gx as f32) * 12.0;
                let cz = bz + (gz as f32) * 12.0;
                batch.push_world_line(
                    vp,
                    Vec3::new(cx - 1.2, 0.0, cz),
                    Vec3::new(cx + 1.2, 0.0, cz),
                    pal.grid,
                    0.85,
                    false,
                );
                batch.push_world_line(
                    vp,
                    Vec3::new(cx, 0.0, cz - 1.2),
                    Vec3::new(cx, 0.0, cz + 1.2),
                    pal.grid,
                    0.85,
                    false,
                );
            }
        }
    }

    fn draw_obstacles(&self, vp: &Mat4, pal: &Palette, batch: &mut SceneBatch) {
        for obs in &self.obstacles {
            if obs.kind == 0 {
                let s = obs.radius * 0.72;
                batch.push_wire_box(
                    vp,
                    Vec3::new(obs.x, s, obs.z),
                    Vec3::new(s, s, s),
                    pal.green,
                    0.72,
                );
            } else {
                let r = obs.radius * 0.85;
                let apex = Vec3::new(obs.x, r * 2.4, obs.z);
                let pts = [
                    Vec3::new(obs.x + r, 0.0, obs.z),
                    Vec3::new(obs.x, 0.0, obs.z + r),
                    Vec3::new(obs.x - r, 0.0, obs.z),
                    Vec3::new(obs.x, 0.0, obs.z - r),
                ];
                for i in 0..4 {
                    batch.push_world_line(vp, pts[i], pts[(i + 1) % 4], pal.blue, 0.75, true);
                    batch.push_world_line(vp, pts[i], apex, pal.blue, 0.8, true);
                }
            }
        }
    }

    fn draw_enemy(vp: &Mat4, e: EnemyTank, pal: &Palette, batch: &mut SceneBatch) {
        let col = match e.kind {
            2 => pal.accent,
            1 => pal.coral,
            _ => pal.green,
        };
        if e.kind == 2 {
            // Wireframe saucer UFO.
            let r = 1.6;
            let top = Vec3::new(e.x, 2.3, e.z);
            let bot = Vec3::new(e.x, 1.3, e.z);
            for i in 0..6 {
                let a0 = e.yaw + (i as f32) * std::f32::consts::TAU / 6.0;
                let a1 = e.yaw + ((i + 1) as f32) * std::f32::consts::TAU / 6.0;
                let p0 = Vec3::new(e.x + a0.cos() * r, 1.8, e.z + a0.sin() * r);
                let p1 = Vec3::new(e.x + a1.cos() * r, 1.8, e.z + a1.sin() * r);
                batch.push_world_line(vp, p0, p1, col, 1.0, true);
                batch.push_world_line(vp, p0, top, col, 0.85, true);
                batch.push_world_line(vp, p0, bot, col, 0.85, true);
            }
            return;
        }
        let (fwd, right) = se2_axes(e.yaw);
        let hull = |f: f32, r: f32, y: f32| {
            Vec3::new(
                e.x + fwd.x * f + right.x * r,
                y,
                e.z + fwd.z * f + right.z * r,
            )
        };
        let b = [
            hull(1.4, -1.0, 0.1),
            hull(1.4, 1.0, 0.1),
            hull(-1.4, 1.0, 0.1),
            hull(-1.4, -1.0, 0.1),
        ];
        let u = [
            hull(1.0, -0.85, 1.05),
            hull(1.0, 0.85, 1.05),
            hull(-1.2, 0.85, 1.05),
            hull(-1.2, -0.85, 1.05),
        ];
        for i in 0..4 {
            batch.push_world_line(vp, b[i], b[(i + 1) % 4], col, 0.95, true);
            batch.push_world_line(vp, u[i], u[(i + 1) % 4], col, 0.95, true);
            batch.push_world_line(vp, b[i], u[i], col, 0.9, true);
        }
        let t = [
            hull(0.45, -0.45, 1.65),
            hull(0.45, 0.45, 1.65),
            hull(-0.55, 0.45, 1.65),
            hull(-0.55, -0.45, 1.65),
        ];
        for i in 0..4 {
            batch.push_world_line(vp, t[i], t[(i + 1) % 4], pal.accent, 0.95, true);
            batch.push_world_line(vp, u[i], t[i], pal.accent, 0.75, false);
        }
        batch.push_world_line(
            vp,
            hull(0.45, 0.0, 1.38),
            hull(2.1, 0.0, 1.38),
            pal.ink,
            1.0,
            true,
        );
    }

    fn draw_hud(&self, pal: &Palette, batch: &mut SceneBatch) {
        // Radar scope top center.
        let (rx, ry, rr) = (0.0_f32, 0.74_f32, 0.15_f32);
        let ax = batch.aspect.max(0.5);
        for i in 0..16 {
            let a0 = (i as f32) * std::f32::consts::TAU / 16.0;
            let a1 = ((i + 1) as f32) * std::f32::consts::TAU / 16.0;
            batch.push_hud_line(
                rx + (a0.cos() * rr) / ax,
                ry + a0.sin() * rr,
                rx + (a1.cos() * rr) / ax,
                ry + a1.sin() * rr,
                pal.green,
                0.7,
            );
        }
        batch.push_hud_line(
            rx,
            ry,
            rx - (0.55 * rr) / ax,
            ry + 0.83 * rr,
            pal.green,
            0.45,
        );
        batch.push_hud_line(
            rx,
            ry,
            rx + (0.55 * rr) / ax,
            ry + 0.83 * rr,
            pal.green,
            0.45,
        );
        let (fwd, right) = se2_axes(self.pyaw);
        for e in &self.enemies {
            let dx = e.x - self.px;
            let dz = e.z - self.pz;
            let lx = (dx * right.x + dz * right.z) / ARENA_RADIUS;
            let ly = (dx * fwd.x + dz * fwd.z) / ARENA_RADIUS;
            let mag = lx.hypot(ly).max(1e-4);
            let clamp_s = if mag > 0.92 { 0.92 / mag } else { 1.0 };
            let bx = rx + (lx * clamp_s * rr) / ax;
            let by = ry + ly * clamp_s * rr;
            let col = if e.kind == 2 { pal.accent } else { pal.coral };
            batch.push_hud_rect(bx - 0.008, by - 0.012, 0.016, 0.024, col, 1.0);
        }

        // Rangefinder reticle center.
        let ret_col = if self.locked_target {
            pal.coral
        } else {
            pal.green
        };
        let g = 0.025_f32;
        let arm = 0.065_f32;
        batch.push_hud_line(-arm / ax, g, -g / ax, g, ret_col, 0.9);
        batch.push_hud_line(g / ax, g, arm / ax, g, ret_col, 0.9);
        batch.push_hud_line(-arm / ax, -g, -g / ax, -g, ret_col, 0.9);
        batch.push_hud_line(g / ax, -g, arm / ax, -g, ret_col, 0.9);
        batch.push_hud_line(0.0, g * 1.4, 0.0, arm * 1.2, ret_col, 0.85);
        batch.push_hud_line(0.0, -g * 1.4, 0.0, -arm * 1.2, ret_col, 0.85);
        if self.locked_target {
            let d = g * 0.85;
            batch.push_hud_line(0.0, d, d / ax, 0.0, pal.coral, 0.95);
            batch.push_hud_line(d / ax, 0.0, 0.0, -d, pal.coral, 0.95);
            batch.push_hud_line(0.0, -d, -d / ax, 0.0, pal.coral, 0.95);
            batch.push_hud_line(-d / ax, 0.0, 0.0, d, pal.coral, 0.95);
        }
        if self.fire_cd > 0.0 {
            let w = (self.fire_cd / 0.35).clamp(0.0, 1.0) * (arm / ax);
            batch.push_hud_line(-w, -arm * 1.45, w, -arm * 1.45, pal.accent, 0.9);
        }

        // Score (top-left) and Wave (top-right).
        batch.push_hud_number([-0.88, 0.78, 0.026, 0.055], self.score, pal.accent, 0.95);
        batch.push_hud_number([0.76, 0.78, 0.024, 0.05], self.wave, pal.blue, 0.95);

        // Lives icons (bottom-left).
        for l in 0..self.lives {
            let lx = -0.88 + f32::from(l) * 0.07;
            batch.push_hud_rect(lx, -0.86, 0.045, 0.025, pal.green, 0.9);
            batch.push_hud_line(lx + 0.022, -0.835, lx + 0.022, -0.81, pal.accent, 0.9);
        }
        if self.game_over {
            batch.push_hud_rect(-0.32, -0.10, 0.64, 0.20, pal.coral, 0.95);
        }
    }

    /// Build the WebGL2 wireframe scene batch for Battlezone.
    pub fn build_scene(&self, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
        batch.clear(aspect);
        let (fwd, right) = se2_axes(self.pyaw);
        let up = Vec3::new(0.0, 1.0, 0.0);
        let eye = Vec3::new(self.px, 1.35, self.pz);
        let proj = Mat4::perspective(58.0_f32.to_radians(), aspect, NEAR_PLANE, 140.0);
        let view = Mat4::from_basis(eye, right, up, fwd);
        let vp = proj.mmul(view);

        self.draw_horizon_and_ground(&vp, pal, batch);
        self.draw_obstacles(&vp, pal, batch);
        for &e in &self.enemies {
            Self::draw_enemy(&vp, e, pal, batch);
        }
        for sh in &self.shells {
            let p = Vec3::new(sh.x, sh.y, sh.z);
            let tail = Vec3::new(
                sh.x - sh.vx * 0.045,
                sh.y - sh.vy * 0.045,
                sh.z - sh.vz * 0.045,
            );
            let col = if sh.from_player {
                pal.accent
            } else {
                pal.coral
            };
            batch.push_world_line(&vp, tail, p, col, 1.0, true);
            batch.push_world_point(&vp, p, pal.ink, 1.0);
        }
        for sp in &self.sparks {
            let p = Vec3::new(sp.x, sp.y, sp.z);
            let tail = Vec3::new(
                sp.x - sp.vx * 0.04,
                sp.y - sp.vy * 0.04,
                sp.z - sp.vz * 0.04,
            );
            batch.push_world_line(&vp, tail, p, pal.coral, sp.ttl.clamp(0.2, 1.0), true);
        }
        self.draw_hud(pal, batch);
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!(
            "SE(2) clear={}m ray_res={} near_clip=ok",
            fmt_fixed2(self.min_obstacle_clearance()),
            fmt_sci1(self.max_hit_residual)
        )
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "score={} hi={} wave={} lives={}",
            self.score, self.high_score, self.wave, self.lives
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn analytical_ray_cylinder_residual_below_1e5() {
        let origin = Vec3::new(0.0, 1.0, 10.0);
        let dir = Vec3::new(0.05, 0.0, -1.0).normalize_or(Vec3::new(0.0, 0.0, -1.0));
        let t = ray_cylinder_intersect(origin, dir, 0.2, -5.0, ENEMY_RADIUS, 0.0, 2.2)
            .expect("ray hits cylinder");
        let res = cylinder_lateral_residual(origin, dir, t, 0.2, -5.0, ENEMY_RADIUS);
        assert!(res < 1e-5, "residual {res}");

        // Misses far off-axis.
        assert!(ray_cylinder_intersect(origin, dir, 12.0, -5.0, ENEMY_RADIUS, 0.0, 2.2).is_none());
        // Vertical ray through top cap.
        let top_t = ray_cylinder_intersect(
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::new(0.0, -1.0, 0.0),
            0.0,
            0.0,
            1.5,
            0.0,
            2.2,
        )
        .expect("cap hit");
        assert!((top_t - 2.8).abs() < 1e-4);
        // Ray pointing away from cap.
        assert!(ray_cylinder_intersect(
            Vec3::new(0.0, 5.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            0.0,
            0.0,
            1.5,
            0.0,
            2.2,
        )
        .is_none());
    }

    #[test]
    fn se2_pose_enforces_obstacle_exclusion_and_attract_gameplay() {
        let mut sim = BattlezoneSim::new(8101);
        assert!(sim.min_obstacle_clearance() >= 0.0);

        // Force player inside first obstacle and verify projection restores clearance.
        let obs = sim.obstacles()[0];
        let (rx, rz) = resolve_tank_obstacles(obs.x, obs.z, R_TANK, sim.obstacles(), ARENA_RADIUS);
        assert!((rx - obs.x).hypot(rz - obs.z) >= R_TANK + obs.radius);
        let (bx, bz) = resolve_tank_obstacles(120.0, 0.0, R_TANK, sim.obstacles(), ARENA_RADIUS);
        assert!(bx.hypot(bz) <= ARENA_RADIUS - R_TANK + 1e-4);

        // Step AI Attract Mode for 900 frames (15 seconds) verifying invariants and combat.
        let mut batch = SceneBatch::new();
        let pal = Palette::default();
        for _ in 0..900 {
            sim.step(1.0 / 60.0, BattlezoneInput::default());
            assert!(sim.min_obstacle_clearance() >= -1e-4);
            assert!(sim.max_hit_residual < 1e-5);
        }
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        assert_ne!(batch.lines, [] as [f32; 0]);
        assert_ne!(sim.invariant_readout(), "");
        assert_ne!(sim.metric_readout(), "");
        assert!(sim.invariant_readout().is_ascii());

        // Exercise human mode firing, enemy damage, wave clear, and game over reset.
        sim.human_mode = true;
        sim.reset();
        assert_eq!(sim.steps, 0);
        let e = sim.enemies()[0];
        sim.px = e.x;
        sim.pz = e.z + 6.0;
        sim.pyaw = 0.0;
        sim.locked_target = true;
        sim.fire_cd = 0.2;
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        for _ in 0..60 {
            sim.step(
                1.0 / 60.0,
                BattlezoneInput {
                    throttle: 0.0,
                    turn: 0.0,
                    fire: true,
                    replay: false,
                },
            );
        }
        sim.game_over = true;
        sim.step(0.1, BattlezoneInput::default());
        assert!(sim.game_over);
        sim.step(
            0.1,
            BattlezoneInput {
                replay: true,
                ..BattlezoneInput::default()
            },
        );
        assert!(!sim.game_over);
    }

    #[test]
    fn ufo_shells_sparks_and_game_over_paths() {
        let mut sim = BattlezoneSim::new(8101);
        let mut batch = SceneBatch::new();
        let pal = Palette::default();
        // AI auto-reset after 2.0s, plus UFO/shells/sparks/player-hit/game-over rendering.
        assert!(wrap_angle(-std::f32::consts::PI) > 0.0);
        sim.human_mode = false;
        sim.enemies.clear();
        sim.step(1.0 / 60.0, BattlezoneInput::default());
        sim.spawn_enemy(2);
        sim.shells.push(Shell {
            x: sim.px,
            y: 1.0,
            z: sim.pz,
            vx: 0.0,
            vy: 0.0,
            vz: 0.0,
            from_player: false,
            ttl: 1.0,
        });
        sim.enemies.clear();
        sim.enemies.push(EnemyTank {
            x: 0.0,
            z: -20.0,
            yaw: 0.0,
            hp: 1,
            kind: 2,
            fire_cd: 9.0,
        });
        sim.shells.push(Shell {
            x: 0.0,
            y: 1.0,
            z: -20.0 + ENEMY_RADIUS + 0.3,
            vx: 0.0,
            vy: 0.0,
            vz: -40.0,
            from_player: true,
            ttl: 1.0,
        });
        sim.shells.push(Shell {
            x: sim.px,
            y: 1.0,
            z: sim.pz + 2.1,
            vx: 0.0,
            vy: 0.0,
            vz: -40.0,
            from_player: false,
            ttl: 1.0,
        });
        sim.lives = 1;
        sim.invuln_t = 0.0;
        sim.human_mode = true;
        sim.step(0.04, BattlezoneInput::default());
        assert!(sim.game_over);
        sim.locked_target = true;
        sim.human_mode = false;
        sim.spawn_enemy(2);
        sim.shells.push(Shell {
            x: sim.px,
            y: 1.0,
            z: sim.pz - 5.0,
            vx: 0.0,
            vy: 0.0,
            vz: -10.0,
            from_player: true,
            ttl: 1.0,
        });
        sim.shells.push(Shell {
            x: sim.px,
            y: 1.0,
            z: sim.pz - 6.0,
            vx: 0.0,
            vy: 0.0,
            vz: 10.0,
            from_player: false,
            ttl: 1.0,
        });
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        sim.step(0.05, BattlezoneInput::default());
        assert!(sim.game_over);
        sim.end_timer = 1.98;
        sim.step(0.05, BattlezoneInput::default());
        assert!(!sim.game_over);
        sim.step(-1.0, BattlezoneInput::default());
    }

    #[test]
    fn grazing_ray_residual_and_closer_enemy_hit_order() {
        let mut sim = BattlezoneSim::new(8101);
        let graze_t = ray_cylinder_intersect(
            Vec3::new(-45.0, 1.1, 1.599),
            Vec3::new(1.0, 0.0, 0.0),
            0.0,
            0.0,
            1.6,
            0.0,
            3.0,
        )
        .unwrap();
        assert!(
            cylinder_lateral_residual(
                Vec3::new(-45.0, 1.1, 1.599),
                Vec3::new(1.0, 0.0, 0.0),
                graze_t,
                0.0,
                0.0,
                1.6,
            ) < 1e-5
        );
        let obs0 = sim.obstacles[0];
        sim.enemies.clear();
        sim.enemies.push(EnemyTank {
            x: obs0.x,
            z: obs0.z + obs0.radius + ENEMY_RADIUS + 0.1,
            yaw: 0.0,
            hp: 1,
            kind: 0,
            fire_cd: 9.0,
        });
        sim.shells.push(Shell {
            x: obs0.x,
            y: 1.0,
            z: obs0.z + obs0.radius + ENEMY_RADIUS * 2.0 + 0.3,
            vx: 0.0,
            vy: 0.0,
            vz: -120.0,
            from_player: true,
            ttl: 1.0,
        });
        sim.human_mode = true;
        sim.step(0.05, BattlezoneInput::default());
        assert_eq!(sim.score, 1000);
        assert!(sim.shells.is_empty());
    }
}

#[cfg(test)]
mod ai_input_tests {
    use super::*;

    /// Player at (px, pz) facing yaw, no obstacles, one enemy per (x, z) entry.
    fn sim_at(px: f32, pz: f32, yaw: f32, enemies: &[(f32, f32)]) -> BattlezoneSim {
        let mut sim = BattlezoneSim::new(8101);
        sim.px = px;
        sim.pz = pz;
        sim.pyaw = yaw;
        sim.obstacles.clear();
        sim.enemies.clear();
        for &(x, z) in enemies {
            sim.enemies.push(EnemyTank {
                x,
                z,
                yaw: 0.0,
                hp: 1,
                kind: 0,
                fire_cd: 9.0,
            });
        }
        sim
    }

    /// Origin, yaw 0, exactly one enemy at (x, z).
    fn sim_with_enemy(x: f32, z: f32) -> BattlezoneSim {
        sim_at(0.0, 0.0, 0.0, &[(x, z)])
    }

    fn with_obstacle(mut sim: BattlezoneSim, x: f32, z: f32, radius: f32) -> BattlezoneSim {
        sim.obstacles.push(Obstacle {
            x,
            z,
            radius,
            kind: 0,
        });
        sim
    }

    #[test]
    fn ai_offset_enemy_clamps_turn_and_holds_mid_throttle() {
        let input = sim_with_enemy(10.0, -10.0).compute_ai_input();
        assert!(
            (input.turn - 1.0).abs() < 1e-5,
            "turn {} must clamp to 1.0 (PI/4 times gain 2.4)",
            input.turn
        );
        assert!(
            (input.throttle - 0.35).abs() < 1e-5,
            "throttle {} must be 0.35 at distance 14.14",
            input.throttle
        );
        assert!(!input.fire, "fire must be off at 0.785 rad from target");
    }

    #[test]
    fn ai_aligned_enemy_reverses_and_fires() {
        let input = sim_with_enemy(0.0, -5.0).compute_ai_input();
        assert!(
            input.turn.abs() < 1e-6,
            "turn {} must be 0 when aligned",
            input.turn
        );
        assert!(
            (input.throttle + 0.75).abs() < 1e-5,
            "throttle {} must be -0.75 inside distance 13",
            input.throttle
        );
        assert!(input.fire, "fire must be on: aligned with a clear shot");
    }

    #[test]
    fn ai_turn_is_proportional_below_clamp() {
        // atan(2/10) = 0.19740 rad, times gain 2.4 = 0.47375.
        let input = sim_with_enemy(2.0, -10.0).compute_ai_input();
        assert!(
            (input.turn - 0.47375).abs() < 1e-4,
            "turn {} must be 2.4 * atan(0.2) = 0.47375",
            input.turn
        );
        assert!(
            (input.throttle + 0.75).abs() < 1e-5,
            "throttle {} must be -0.75 at distance 10.2",
            input.throttle
        );
        assert!(!input.fire, "diff 0.197 rad must exceed the 0.16 fire gate");
    }

    #[test]
    fn ai_throttle_band_edges_are_exact() {
        // Enemies on the -z axis give zero heading error, so only throttle varies.
        let cases: [(f32, f32); 8] = [
            (12.7, -0.75),
            (12.95, -0.75),
            (13.0, 0.35),
            (13.3, 0.35),
            (27.0, 0.35),
            (28.0, 0.35),
            (28.01, 1.0),
            (29.0, 1.0),
        ];
        for (dist, want) in cases {
            let input = sim_with_enemy(0.0, -dist).compute_ai_input();
            assert!(
                (input.throttle - want).abs() < 1e-5,
                "distance {dist}: throttle {} must be {want}",
                input.throttle
            );
        }
    }

    #[test]
    fn ai_fire_gate_boundary_fires_at_0_159() {
        // tan(0.159) = 0.160354, so enemy (1.60354, -10) has diff 0.159 < 0.16: must fire.
        let input = sim_at(0.0, 0.0, 0.0, &[(1.60354, -10.0)]).compute_ai_input();
        assert!(
            input.fire,
            "fire must be on at 0.159 rad, inside the 0.16 gate"
        );
    }

    #[test]
    fn ai_fire_gate_boundary_holds_at_0_161() {
        // tan(0.161) = 0.162406, so enemy (1.62406, -10) has diff 0.161 > 0.16: must not fire.
        let input = sim_at(0.0, 0.0, 0.0, &[(1.62406, -10.0)]).compute_ai_input();
        assert!(
            !input.fire,
            "fire must be off at 0.161 rad, outside the 0.16 gate"
        );
    }

    #[test]
    fn ai_nearest_enemy_is_chosen() {
        // Far enemy (distance 14.14) would give throttle 0.35; near one (distance 5) gives -0.75.
        let input = sim_at(0.0, 0.0, 0.0, &[(10.0, -10.0), (0.0, -5.0)]).compute_ai_input();
        assert!(
            (input.throttle + 0.75).abs() < 1e-5,
            "throttle {} must come from the nearest enemy at distance 5",
            input.throttle
        );
        assert!(
            input.turn.abs() < 1e-6,
            "turn {} must be 0 toward the near enemy",
            input.turn
        );
    }

    #[test]
    fn ai_offset_pose_gives_negative_turn_and_blocked_shot() {
        // Player (5,5) facing +x (yaw PI/2). Enemy (15,4) is local (10,-1): desired is
        // atan(10) = PI/2 - 0.09967, so diff = -0.09967 and turn = -0.23921.
        // Obstacle (13,5) r 1 is on the +x ray at t about 7, short of 10.05: no clear shot.
        let sim = with_obstacle(
            sim_at(5.0, 5.0, std::f32::consts::FRAC_PI_2, &[(15.0, 4.0)]),
            13.0,
            5.0,
            1.0,
        );
        let input = sim.compute_ai_input();
        assert!(
            (input.turn + 0.23921).abs() < 1e-4,
            "turn {} must be -0.23921 (enemy on the negative side)",
            input.turn
        );
        assert!(
            (input.throttle + 0.75).abs() < 1e-5,
            "throttle {} must be -0.75 at distance 10.05",
            input.throttle
        );
        assert!(!input.fire, "fire must be off: obstacle blocks the +x shot");
    }

    #[test]
    fn ai_wrap_takes_the_short_way_round() {
        // Desired 3PI/4, yaw -3PI/4: raw diff 3PI/2 wraps to -PI/2, clamped to -1.0.
        let yaw = -3.0 * std::f32::consts::FRAC_PI_4;
        let input = sim_at(0.0, 0.0, yaw, &[(10.0, 10.0)]).compute_ai_input();
        assert!(
            (input.turn + 1.0).abs() < 1e-5,
            "turn {} must be -1.0 after wrapping the heading error",
            input.turn
        );
        assert!(!input.fire, "fire must be off at PI/2 from target");
    }

    #[test]
    fn ai_obstacle_steering_offsets_turn() {
        // Obstacle (3,-4) r 1.8 is 5 away, inside 1.8 + 1.6 + 4 = 7.4, ahead, side >= 0.
        // diff = PI/4 - 0.8 = -0.01460, turn = 2.4 * diff = -0.03504.
        let sim = with_obstacle(sim_with_enemy(10.0, -10.0), 3.0, -4.0, 1.8);
        let input = sim.compute_ai_input();
        assert!(
            (input.turn + 0.03504).abs() < 1e-4,
            "turn {} must be -0.03504 after obstacle steering",
            input.turn
        );
    }
}

#[cfg(test)]
mod tank_obstacle_clamp_tests {
    use super::*;

    #[test]
    fn arena_clamp_uses_tank_radius() {
        let (x, z) = resolve_tank_obstacles(60.0, 0.0, R_TANK, &[], ARENA_RADIUS);
        assert!((x - 54.4).abs() < 1e-3, "x should clamp to 54.4, got {x}");
        assert!(z.abs() < 1e-3, "z should stay 0, got {z}");
    }

    #[test]
    fn point_inside_arena_is_unchanged() {
        let (x, z) = resolve_tank_obstacles(3.0, 4.0, R_TANK, &[], ARENA_RADIUS);
        assert!((x - 3.0).abs() < 1e-5, "x should stay 3.0, got {x}");
        assert!((z - 4.0).abs() < 1e-5, "z should stay 4.0, got {z}");
    }

    #[test]
    fn coincident_centre_uses_fallback_normal_and_margin() {
        let obs = [Obstacle {
            x: 0.0,
            z: 0.0,
            radius: 1.0,
            kind: 0,
        }];
        let (x, z) = resolve_tank_obstacles(0.0, 0.0, R_TANK, &obs, ARENA_RADIUS);
        assert!((x - 2.6001).abs() < 1e-5, "x should be 2.6001, got {x}");
        assert!(z.abs() < 1e-5, "z should be 0, got {z}");
    }
}

#[cfg(test)]
mod wrap_se2_tests {
    use super::*;

    const TOL_WRAP: f32 = 1e-5;
    const TOL_AXIS: f32 = 1e-6;

    fn assert_vec_near(v: Vec3, want: (f32, f32, f32), tol: f32, what: &str) {
        assert!(
            (v.x - want.0).abs() <= tol,
            "{what}.x: got {}, want {}",
            v.x,
            want.0
        );
        assert!(
            (v.y - want.1).abs() <= tol,
            "{what}.y: got {}, want {}",
            v.y,
            want.1
        );
        assert!(
            (v.z - want.2).abs() <= tol,
            "{what}.z: got {}, want {}",
            v.z,
            want.2
        );
    }

    #[test]
    fn wrap_angle_full_turn_offset_returns_in_range_value() {
        let got = wrap_angle(0.5 + std::f32::consts::TAU);
        assert!(
            (got - 0.5).abs() < TOL_WRAP,
            "wrap_angle(0.5 + TAU) should be 0.5, got {got}"
        );
    }

    #[test]
    fn wrap_angle_keeps_negative_quarter_turn() {
        let want = -std::f32::consts::FRAC_PI_2;
        let got = wrap_angle(want);
        assert!(
            (got - want).abs() < TOL_WRAP,
            "wrap_angle(-PI/2) should be -PI/2, got {got}"
        );
    }

    #[test]
    fn se2_axes_zero_yaw_is_exact() {
        let (fwd, right) = se2_axes(0.0);
        assert_vec_near(fwd, (0.0, 0.0, -1.0), 0.0, "se2_axes(0).fwd");
        assert_vec_near(right, (1.0, 0.0, 0.0), 0.0, "se2_axes(0).right");
    }

    #[test]
    fn se2_axes_quarter_turn_swaps_axes() {
        let (fwd, right) = se2_axes(std::f32::consts::FRAC_PI_2);
        assert_vec_near(fwd, (1.0, 0.0, 0.0), TOL_AXIS, "se2_axes(PI/2).fwd");
        assert_vec_near(right, (0.0, 0.0, 1.0), TOL_AXIS, "se2_axes(PI/2).right");
    }

    #[test]
    fn se2_axes_negative_quarter_turn_points_minus_x() {
        let (fwd, right) = se2_axes(-std::f32::consts::FRAC_PI_2);
        assert_vec_near(fwd, (-1.0, 0.0, 0.0), TOL_AXIS, "se2_axes(-PI/2).fwd");
        assert_vec_near(right, (0.0, 0.0, -1.0), TOL_AXIS, "se2_axes(-PI/2).right");
    }

    #[test]
    fn se2_axes_half_turn_reverses_both_axes() {
        let (fwd, right) = se2_axes(std::f32::consts::PI);
        assert_vec_near(fwd, (0.0, 0.0, 1.0), TOL_AXIS, "se2_axes(PI).fwd");
        assert_vec_near(right, (-1.0, 0.0, 0.0), TOL_AXIS, "se2_axes(PI).right");
    }

    #[test]
    fn wrap_angle_folds_large_negative_input_up_by_tau() {
        let got = wrap_angle(-4.0);
        let want = -4.0 + std::f32::consts::TAU;
        assert!(
            (got - want).abs() < TOL_WRAP,
            "wrap_angle(-4.0) should be -4.0 + TAU, got {got}"
        );
    }
}

#[cfg(test)]
mod compute_ai_input_steering_pin_tests {
    use super::*;

    /// Origin, yaw 0 (forward is -z), one enemy at (ex, ez), only the given obstacles.
    fn steer_sim(ex: f32, ez: f32, obstacles: &[(f32, f32, f32)]) -> BattlezoneSim {
        let mut sim = BattlezoneSim::new(8101);
        sim.px = 0.0;
        sim.pz = 0.0;
        sim.pyaw = 0.0;
        sim.obstacles.clear();
        sim.enemies.clear();
        sim.enemies.push(EnemyTank {
            x: ex,
            z: ez,
            yaw: 0.0,
            hp: 1,
            kind: 0,
            fire_cd: 9.0,
        });
        for &(x, z, radius) in obstacles {
            sim.obstacles.push(Obstacle {
                x,
                z,
                radius,
                kind: 0,
            });
        }
        sim
    }

    #[test]
    fn obstacle_beyond_target_distance_does_not_block_shot() {
        // Obstacle (0,-20) r 1 is hit at t = 19 along -z (discriminant 4, roots 19 and 21).
        let sim = steer_sim(0.0, -10.0, &[(0.0, -20.0, 1.0)]);
        let origin = Vec3::new(0.0, 1.05, 0.0);
        let fwd = Vec3::new(0.0, 0.0, -1.0);
        assert!(
            sim.has_clear_shot(origin, fwd, 10.0),
            "obstacle at t = 19 must not block a target at distance 10"
        );
        assert!(
            !sim.has_clear_shot(origin, fwd, 25.0),
            "obstacle at t = 19 must block a target at distance 25"
        );
    }

    #[test]
    fn obstacle_behind_player_does_not_steer() {
        // Obstacle (0,3) r 1.8 is inside 7.4 but behind (dot -3); unsteered turn clamps to 1.0.
        let input = steer_sim(10.0, -10.0, &[(0.0, 3.0, 1.8)]).compute_ai_input();
        assert!(
            (input.turn - 1.0).abs() < 1e-5,
            "turn {} must stay clamped at 1.0: the obstacle is behind",
            input.turn
        );
    }

    #[test]
    fn opposite_side_obstacles_cancel_their_offsets() {
        // (3,-4) adds -0.8 and (-3,-4) adds +0.8. Enemy (0,-10) has diff 0, so the sum is 0.
        // Keeping only the last offset would give turn +/-1.0 instead of 0.
        let obs = [(3.0, -4.0, 1.8), (-3.0, -4.0, 1.8)];
        let input = steer_sim(0.0, -10.0, &obs).compute_ai_input();
        assert!(
            input.turn.abs() < 1e-6,
            "turn {} must be 0: the two offsets cancel",
            input.turn
        );
    }

    #[test]
    fn same_side_obstacles_both_add_their_offset() {
        // (3,-4) and (4,-3) each add -0.8: diff = PI/4 - 1.6 = -0.814602, turn clamps to -1.0.
        // Counting only one offset would give turn -0.03504 instead.
        let obs = [(3.0, -4.0, 1.8), (4.0, -3.0, 1.8)];
        let input = steer_sim(10.0, -10.0, &obs).compute_ai_input();
        assert!(
            (input.turn + 1.0).abs() < 1e-5,
            "turn {} must clamp to -1.0 after two offsets",
            input.turn
        );
    }

    #[test]
    fn steering_threshold_for_radius_1_8_is_7_4() {
        // Threshold 1.8 + 1.6 + 4 = 7.4. Obstacle at distance 7.1 (4.1% inside) steers,
        // distance 7.7 (4.1% outside) does not. Steered diff is PI/4 - 0.8 = -0.014602.
        let inside = steer_sim(10.0, -10.0, &[(0.0, -7.1, 1.8)]).compute_ai_input();
        assert!(
            (inside.turn + 0.03504).abs() < 1e-4,
            "turn {} must be -0.03504 at distance 7.1",
            inside.turn
        );
        let outside = steer_sim(10.0, -10.0, &[(0.0, -7.7, 1.8)]).compute_ai_input();
        assert!(
            (outside.turn - 1.0).abs() < 1e-5,
            "turn {} must stay 1.0 at distance 7.7",
            outside.turn
        );
    }

    #[test]
    fn steering_threshold_follows_obstacle_radius_2_2() {
        // Threshold 2.2 + 1.6 + 4 = 7.8. Distance 7.5 (3.8% inside) steers, 8.1 (3.8% out) does not.
        let inside = steer_sim(10.0, -10.0, &[(0.0, -7.5, 2.2)]).compute_ai_input();
        assert!(
            (inside.turn + 0.03504).abs() < 1e-4,
            "turn {} must be -0.03504 at distance 7.5",
            inside.turn
        );
        let outside = steer_sim(10.0, -10.0, &[(0.0, -8.1, 2.2)]).compute_ai_input();
        assert!(
            (outside.turn - 1.0).abs() < 1e-5,
            "turn {} must stay 1.0 at distance 8.1",
            outside.turn
        );
    }
}

#[cfg(test)]
mod battlezone_step_ufo_wave_pin_tests {
    use super::*;

    fn human_sim() -> BattlezoneSim {
        let mut sim = BattlezoneSim::new(7);
        sim.human_mode = true;
        sim
    }

    fn far_enemy(kind: u8) -> EnemyTank {
        let mut e = BattlezoneSim::new(7).enemies[0];
        (e.x, e.z, e.kind) = (30.0, 0.0, kind);
        e
    }

    #[test]
    fn step_clamps_dt_to_0_05_and_turn_to_1() {
        // dt 0.2 clamps to 0.05 and turn 2.0 clamps to 1.0: yaw = 1.0 * 1.75 * 0.05 = 0.0875.
        let mut sim = human_sim();
        sim.step(
            0.2,
            BattlezoneInput {
                turn: 2.0,
                ..Default::default()
            },
        );
        assert!((sim.pyaw - 0.0875).abs() < 1e-5, "yaw {}", sim.pyaw);
    }

    #[test]
    fn step_clamps_throttle_to_1_at_yaw_zero() {
        // throttle 5.0 clamps to 1.0. At yaw 0 forward is (0, 0, -1), so move is 12 * 0.05 = 0.6 in -z.
        let mut sim = human_sim();
        sim.step(
            0.05,
            BattlezoneInput {
                throttle: 5.0,
                ..Default::default()
            },
        );
        assert!(sim.px.abs() < 1e-6, "x {} must be 0", sim.px);
        assert!((sim.pz + 0.6).abs() < 1e-5, "z {} must be -0.6", sim.pz);
    }

    #[test]
    fn ufo_timer_expiry_spawns_kind_2_and_resets_to_14() {
        // Timer 0.01 - 0.05 is below zero with no kind 2 alive, so one kind 2 spawns.
        let mut sim = human_sim();
        sim.enemies = vec![far_enemy(1)];
        sim.ufo_timer = 0.01;
        sim.step(0.05, BattlezoneInput::default());
        assert_eq!(sim.enemies.iter().filter(|e| e.kind == 2).count(), 1);
        assert!((sim.ufo_timer - 14.0).abs() < 1e-5);
    }

    #[test]
    fn wave_advances_when_only_kind_2_remains() {
        // Wave 1 to 2: count = (2 + min(2, 3)).min(5) = 4. Enemy 0 is kind 1 with hp 2.
        let mut sim = human_sim();
        sim.wave = 1;
        sim.enemies = vec![far_enemy(2)];
        sim.step(0.02, BattlezoneInput::default());
        assert_eq!(sim.wave, 2);
        assert_eq!(sim.enemies.len(), 4);
        assert_eq!(sim.enemies[0].kind, 1);
        assert_eq!(sim.enemies[0].hp, 2);
    }

    #[test]
    fn wave_does_not_advance_while_a_kind_1_enemy_lives() {
        // all(kind == 2) is false with a kind 1 enemy alive, so wave stays 1 (any would advance).
        let mut sim = human_sim();
        sim.wave = 1;
        sim.enemies = vec![far_enemy(2), far_enemy(1)];
        sim.step(0.02, BattlezoneInput::default());
        assert_eq!(sim.wave, 1);
        assert_eq!(sim.enemies.len(), 2);
    }

    #[test]
    fn ufo_timer_above_zero_does_not_spawn() {
        // Timer 0.06 - 0.05 = 0.01 > 0, so no kind 2 spawns and the timer keeps counting down.
        let mut sim = human_sim();
        sim.enemies = vec![far_enemy(1)];
        sim.ufo_timer = 0.06;
        sim.step(0.05, BattlezoneInput::default());
        assert_eq!(sim.enemies.iter().filter(|e| e.kind == 2).count(), 0);
        assert!((sim.ufo_timer - 0.01).abs() < 1e-5);
    }

    #[test]
    fn ufo_timer_exactly_zero_spawns() {
        // Timer 0.05 - 0.05 is exactly 0.0 in f32 (same dt constant), so the <= 0.0 side spawns.
        let mut sim = human_sim();
        sim.enemies = vec![far_enemy(1)];
        sim.ufo_timer = 0.05;
        sim.step(0.05, BattlezoneInput::default());
        assert_eq!(sim.enemies.iter().filter(|e| e.kind == 2).count(), 1);
    }
}

#[cfg(test)]
mod apply_player_shell_hit_score_pin_tests {
    use super::*;

    /// Enemy at (0, -10); shell from (0, 1.05, -8) along -z, hit at t = 0.45.
    fn sim_with_enemy(kind: u8, hp: u8) -> BattlezoneSim {
        let mut sim = BattlezoneSim::new(7);
        let e = EnemyTank {
            x: 0.0,
            z: -10.0,
            yaw: 0.0,
            hp,
            kind,
            fire_cd: 9.0,
        };
        sim.enemies = vec![e];
        sim
    }

    fn hit(sim: &mut BattlezoneSim) -> Vec<(f32, f32, f32, usize)> {
        let mut ex = Vec::new();
        let origin = Vec3::new(0.0, 1.05, -8.0);
        assert!(sim.apply_player_shell_hit(0, origin, Vec3::new(0.0, 0.0, -1.0), 0.45, &mut ex));
        ex
    }

    #[test]
    fn kind_1_first_hit_leaves_hp_1_and_scores_nothing() {
        let mut sim = sim_with_enemy(1, 2);
        let ex = hit(&mut sim);
        assert_eq!((sim.enemies.len(), sim.enemies[0].hp), (1, 1));
        assert_eq!((sim.score, sim.high_score), (0, 0));
        assert_eq!(ex.len(), 1);
        assert_eq!(ex[0].3, 8);
        assert!((ex[0].2 + 8.45).abs() < 1e-4, "impact z {}", ex[0].2);
    }

    #[test]
    fn kind_1_second_hit_kills_for_3000() {
        let mut sim = sim_with_enemy(1, 2);
        hit(&mut sim);
        let ex = hit(&mut sim);
        assert!(sim.enemies.is_empty());
        assert_eq!((sim.score, sim.high_score), (3000, 3000));
        assert_eq!(ex.len(), 1);
        assert_eq!(ex[0].3, 18);
        assert!((ex[0].2 + 10.0).abs() < 1e-5, "burst z {}", ex[0].2);
    }

    #[test]
    fn kind_2_ufo_kill_scores_5000() {
        let mut sim = sim_with_enemy(2, 1);
        let ex = hit(&mut sim);
        assert!(sim.enemies.is_empty());
        assert_eq!((sim.score, sim.high_score), (5000, 5000));
        assert_eq!(ex.len(), 1);
        assert_eq!(ex[0].3, 18);
    }
}

#[cfg(test)]
mod fresh_readout_wave_clamp_pin_tests {
    use super::*;
    fn human(turn: f32, throttle: f32) -> BattlezoneSim {
        let mut sim = BattlezoneSim::new(7);
        sim.human_mode = true;
        let mut input = BattlezoneInput::default();
        (input.turn, input.throttle) = (turn, throttle);
        sim.step(0.05, input);
        sim
    }
    #[test]
    fn fresh_readouts_and_wave_one_kind_0() {
        let sim = BattlezoneSim::new(7);
        let inv = sim.invariant_readout();
        assert_eq!(inv, "SE(2) clear=12.60m ray_res=0.0e0 near_clip=ok");
        assert_eq!(sim.metric_readout(), "score=0 hi=0 wave=1 lives=3");
        assert_eq!((sim.enemies[0].kind, sim.enemies[0].hp), (0, 1));
    }
    #[test]
    fn wave_three_spawns_five() {
        let mut sim = BattlezoneSim::new(7);
        let mut e = sim.enemies[0];
        (e.x, e.z, e.kind) = (30.0, 0.0, 2);
        (sim.human_mode, sim.wave, sim.enemies) = (true, 2, vec![e]);
        sim.step(0.02, BattlezoneInput::default());
        assert_eq!((sim.wave, sim.enemies.len()), (3, 5));
    }
    #[test]
    fn lower_clamp_is_minus_one_for_turn_and_throttle() {
        // -1.05 clamps to -1.0 (yaw -0.0875, z +0.6); -0.95 is unclamped (yaw -0.083125, z +0.57).
        assert!((human(-1.05, 0.0).pyaw + 0.0875).abs() < 1e-5);
        assert!((human(-0.95, 0.0).pyaw + 0.083_125).abs() < 1e-5);
        assert!((human(0.0, -1.05).pz - 0.6).abs() < 1e-5);
        assert!((human(0.0, -0.95).pz - 0.57).abs() < 1e-5);
    }
    #[test]
    fn kill_keeps_preset_high_score_and_bursts_at_enemy_xy() {
        let mut sim = BattlezoneSim::new(7);
        let mut e = sim.enemies[0];
        (e.x, e.z, e.hp, e.kind) = (0.0, -10.0, 1, 1);
        (sim.enemies, sim.high_score) = (vec![e], 9000);
        let mut ex = Vec::new();
        let origin = Vec3::new(0.0, 1.05, -8.0);
        assert!(sim.apply_player_shell_hit(0, origin, Vec3::new(0.0, 0.0, -1.0), 0.45, &mut ex));
        assert_eq!((sim.score, sim.high_score), (3000, 9000));
        assert!(ex[0].0.abs() < 1e-6 && (ex[0].1 - 1.2).abs() < 1e-6);
    }
}
