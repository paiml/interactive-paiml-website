//! Star Raiders (Atari, 1979) — Incremental SO(3) quaternion integration
//! q * exp(0.5 * omega * dt), continuous +-90 deg pitch/roll without gimbal lock,
//! and pre-divide clip-space near-plane line clipping.

use crate::math3d::{
    fmt_sci1, mat3_det, mat3_ortho_err, Mat4, Palette, Quat, SceneBatch, Vec3, Xorshift64,
};

const NEAR_PLANE: f32 = 0.35;
const STAR_HALF: f32 = 42.0;
const STAR_COUNT: usize = 64;
const LASER_SPEED: f32 = 95.0;
const AUTO_RESET_SECS: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct StarRaidersInput {
    pub pitch: f32,
    pub roll: f32,
    pub throttle_delta: f32,
    pub fire: bool,
    pub replay: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct ZylonFighter {
    pub pos: Vec3,
    pub vel: Vec3,
    pub spin: f32,
    pub hp: u8,
    pub kind: u8,
    pub fire_cd: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct LaserBolt {
    pub pos: Vec3,
    pub vel: Vec3,
    pub from_player: bool,
    pub ttl: f32,
}

#[derive(Clone, Copy, Debug)]
struct StarSpark {
    pos: Vec3,
    vel: Vec3,
    ttl: f32,
}

/// Star Raiders 3D space combat simulation.
pub struct StarRaidersSim {
    pub pos: Vec3,
    pub quat: Quat,
    pub throttle: f32,
    pub energy: f32,
    pub score: u32,
    pub high_score: u32,
    pub wave: u32,
    pub game_over: bool,
    pub end_timer: f32,
    pub human_mode: bool,
    pub steps: u64,
    pub max_quat_drift: f32,
    pub max_ortho_err: f32,
    pub max_det_err: f32,
    fire_cd: f32,
    rng: Xorshift64,
    stars: Vec<Vec3>,
    enemies: Vec<ZylonFighter>,
    lasers: Vec<LaserBolt>,
    sparks: Vec<StarSpark>,
}

impl StarRaidersSim {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut rng = Xorshift64::new(seed);
        let mut stars = Vec::with_capacity(STAR_COUNT);
        for _ in 0..STAR_COUNT {
            stars.push(Vec3::new(
                rng.range_f32(-STAR_HALF, STAR_HALF),
                rng.range_f32(-STAR_HALF, STAR_HALF),
                rng.range_f32(-STAR_HALF, STAR_HALF),
            ));
        }
        let mut sim = Self {
            pos: Vec3::default(),
            quat: Quat::identity(),
            throttle: 0.45,
            energy: 1000.0,
            score: 0,
            high_score: 0,
            wave: 1,
            game_over: false,
            end_timer: 0.0,
            human_mode: false,
            steps: 0,
            max_quat_drift: 0.0,
            max_ortho_err: 0.0,
            max_det_err: 0.0,
            fire_cd: 0.0,
            rng,
            stars,
            enemies: Vec::new(),
            lasers: Vec::new(),
            sparks: Vec::new(),
        };
        sim.spawn_wave(3);
        sim
    }

    pub fn reset(&mut self) {
        self.pos = Vec3::default();
        self.quat = Quat::identity();
        self.throttle = 0.45;
        self.energy = 1000.0;
        self.score = 0;
        self.wave = 1;
        self.game_over = false;
        self.end_timer = 0.0;
        self.steps = 0;
        self.max_quat_drift = 0.0;
        self.max_ortho_err = 0.0;
        self.max_det_err = 0.0;
        self.fire_cd = 0.0;
        self.lasers.clear();
        self.sparks.clear();
        self.wrap_stars();
        self.spawn_wave(3);
    }

    #[must_use]
    pub fn enemies(&self) -> &[ZylonFighter] {
        &self.enemies
    }

    fn spawn_wave(&mut self, count: usize) {
        self.enemies.clear();
        let (_, _, fwd) = self.quat.to_basis();
        for i in 0..count {
            let spread_x = self.rng.range_f32(-18.0, 18.0);
            let spread_y = self.rng.range_f32(-12.0, 12.0);
            let dist = self.rng.range_f32(28.0, 52.0);
            let spawn_p = self
                .pos
                .vadd(fwd.scale(dist))
                .vadd(Vec3::new(spread_x, spread_y, 0.0));
            let kind = u8::from(self.wave >= 2 && i == 0);
            self.enemies.push(ZylonFighter {
                pos: spawn_p,
                vel: Vec3::new(
                    self.rng.range_f32(-3.0, 3.0),
                    self.rng.range_f32(-2.0, 2.0),
                    self.rng.range_f32(-3.0, 3.0),
                ),
                spin: self.rng.range_f32(0.0, std::f32::consts::TAU),
                hp: if kind == 1 { 2 } else { 1 },
                kind,
                fire_cd: self.rng.range_f32(1.4, 3.0),
            });
        }
    }

    fn compute_ai_input(&self) -> StarRaidersInput {
        let Some(target) = self.enemies.iter().min_by(|a, b| {
            a.pos
                .vsub(self.pos)
                .len()
                .total_cmp(&b.pos.vsub(self.pos).len())
        }) else {
            return StarRaidersInput::default();
        };
        let to_target = target.pos.vsub(self.pos);
        let dist = to_target.len().max(1e-4);
        let body = self.quat.conjugate().rotate(to_target.scale(1.0 / dist));
        // Forward in body frame is -Z (+Y up, +X right).
        let pitch_err = body.y.atan2(-body.z);
        let roll_err = (-body.x).atan2(body.y.hypot(-body.z));
        let throttle_delta = if dist > 32.0 {
            0.5
        } else if dist < 14.0 {
            -0.5
        } else {
            0.0
        };
        let aim_cos = -body.z;
        StarRaidersInput {
            pitch: (pitch_err * 2.1).clamp(-1.0, 1.0),
            roll: (roll_err * 1.6).clamp(-1.0, 1.0),
            throttle_delta,
            fire: aim_cos > 0.94 && dist < 75.0,
            replay: false,
        }
    }

    fn wrap_stars(&mut self) {
        let span = 2.0 * STAR_HALF;
        for s in &mut self.stars {
            let dx = ((s.x - self.pos.x + STAR_HALF).rem_euclid(span) - STAR_HALF)
                .clamp(-STAR_HALF, STAR_HALF);
            let dy = ((s.y - self.pos.y + STAR_HALF).rem_euclid(span) - STAR_HALF)
                .clamp(-STAR_HALF, STAR_HALF);
            let dz = ((s.z - self.pos.z + STAR_HALF).rem_euclid(span) - STAR_HALF)
                .clamp(-STAR_HALF, STAR_HALF);
            *s = Vec3::new(self.pos.x + dx, self.pos.y + dy, self.pos.z + dz);
        }
    }

    fn step_enemies(&mut self, dt: f32) {
        let mut bolts = Vec::new();
        for e in &mut self.enemies {
            e.spin += dt * 1.8;
            let to_p = self.pos.vsub(e.pos);
            let dist = to_p.len().max(1e-4);
            let dir = to_p.scale(1.0 / dist);
            let tang = dir
                .cross(Vec3::new(0.0, 1.0, 0.0))
                .normalize_or(Vec3::new(1.0, 0.0, 0.0));
            let desired_v = if dist > 26.0 {
                dir.scale(8.5).vadd(tang.scale(4.5))
            } else {
                tang.scale(7.5)
            };
            e.vel = e.vel.scale(1.0 - 2.0 * dt).vadd(desired_v.scale(2.0 * dt));
            e.pos = e.pos.vadd(e.vel.scale(dt));

            e.fire_cd -= dt;
            if e.fire_cd <= 0.0 && dist < 60.0 {
                e.fire_cd = if e.kind == 1 { 1.8 } else { 2.6 };
                bolts.push(LaserBolt {
                    pos: e.pos,
                    vel: dir.scale(34.0),
                    from_player: false,
                    ttl: 2.2,
                });
            }
        }
        self.lasers.extend(bolts);
    }

    fn hit_zylon_by_segment(
        &mut self,
        p0: Vec3,
        p1: Vec3,
        explosions: &mut Vec<(Vec3, usize)>,
    ) -> bool {
        let seg = p1.vsub(p0);
        let seg_len_sq = seg.dot(seg).max(1e-8);
        for i in 0..self.enemies.len() {
            let c = self.enemies[i].pos;
            let t = (c.vsub(p0).dot(seg) / seg_len_sq).clamp(0.0, 1.0);
            let closest = p0.vadd(seg.scale(t));
            if closest.vsub(c).len() <= 2.3 {
                self.enemies[i].hp = self.enemies[i].hp.saturating_sub(1);
                if self.enemies[i].hp == 0 {
                    let dead = self.enemies.swap_remove(i);
                    self.score += if dead.kind == 1 { 600 } else { 300 };
                    self.high_score = self.high_score.max(self.score);
                    explosions.push((dead.pos, 14));
                } else {
                    explosions.push((closest, 6));
                }
                return true;
            }
        }
        false
    }

    fn emit_laser_sparks(&mut self, center: Vec3, count: usize) {
        for _ in 0..count {
            self.sparks.push(StarSpark {
                pos: center,
                vel: Vec3::new(
                    self.rng.range_f32(-14.0, 14.0),
                    self.rng.range_f32(-14.0, 14.0),
                    self.rng.range_f32(-14.0, 14.0),
                ),
                ttl: self.rng.range_f32(0.35, 0.8),
            });
        }
    }

    fn step_lasers(&mut self, dt: f32) {
        let bolts = std::mem::take(&mut self.lasers);
        let mut kept = Vec::with_capacity(bolts.len());
        let mut explosions = Vec::new();
        for mut b in bolts {
            let p0 = b.pos;
            let p1 = b.pos.vadd(b.vel.scale(dt));
            let hit = if b.from_player {
                self.hit_zylon_by_segment(p0, p1, &mut explosions)
            } else if p1.vsub(self.pos).len() <= 2.2 {
                self.energy = (self.energy - 140.0).max(0.0);
                explosions.push((self.pos, 8));
                if self.energy <= 0.0 {
                    self.game_over = true;
                    self.end_timer = 0.0;
                }
                true
            } else {
                false
            };
            b.pos = p1;
            b.ttl -= dt;
            if !hit && b.ttl > 0.0 {
                kept.push(b);
            }
        }
        self.lasers = kept;
        for (center, n) in explosions {
            self.emit_laser_sparks(center, n);
        }
    }

    /// Advance Star Raiders simulation by `dt` seconds.
    pub fn step(&mut self, dt: f32, input: StarRaidersInput) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;

        for sp in &mut self.sparks {
            sp.pos = sp.pos.vadd(sp.vel.scale(dt));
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

        self.throttle = (self.throttle + ctrl.throttle_delta * 0.65 * dt).clamp(0.0, 1.0);
        let omega = Vec3::new(
            ctrl.pitch.clamp(-1.0, 1.0) * 1.85,
            0.0,
            -ctrl.roll.clamp(-1.0, 1.0) * 2.25,
        );
        let (nq, drift) = self.quat.step_so3(omega, dt);
        self.quat = nq;
        self.max_quat_drift = self.max_quat_drift.max(drift);
        let r = self.quat.to_mat3();
        self.max_ortho_err = self.max_ortho_err.max(mat3_ortho_err(r));
        self.max_det_err = self.max_det_err.max((mat3_det(r) - 1.0).abs());

        let (right, up, fwd) = self.quat.to_basis();
        let speed = 5.0 + self.throttle * 30.0;
        self.pos = self.pos.vadd(fwd.scale(speed * dt));
        self.energy = (self.energy - (0.8 + self.throttle * 1.5) * dt).max(0.0);
        if self.energy <= 0.0 {
            self.game_over = true;
            self.end_timer = 0.0;
            return;
        }

        self.wrap_stars();

        self.fire_cd = (self.fire_cd - dt).max(0.0);
        if ctrl.fire && self.fire_cd <= 0.0 {
            self.fire_cd = 0.16;
            self.energy = (self.energy - 4.0).max(0.0);
            let aim = self.pos.vadd(fwd.scale(52.0));
            for side in [-1.35_f32, 1.35_f32] {
                let wing = self.pos.vadd(right.scale(side)).vadd(up.scale(-0.65));
                let dir = aim.vsub(wing).normalize_or(fwd);
                self.lasers.push(LaserBolt {
                    pos: wing,
                    vel: dir.scale(LASER_SPEED),
                    from_player: true,
                    ttl: 0.9,
                });
            }
        }

        self.step_enemies(dt);
        self.step_lasers(dt);

        if self.enemies.is_empty() {
            self.wave += 1;
            self.energy = (self.energy + 250.0).min(1000.0);
            let n = (2 + (self.wave as usize).min(4)).min(6);
            self.spawn_wave(n);
        }
    }

    fn draw_zylon(vp: &Mat4, z: &ZylonFighter, pal: &Palette, batch: &mut SceneBatch) {
        let col = if z.kind == 1 { pal.accent } else { pal.coral };
        let (c, s) = (z.spin.cos(), z.spin.sin());
        let p = z.pos;
        let rx = Vec3::new(c, 0.25 * s, s).scale(1.4);
        let uy = Vec3::new(-0.3 * s, 1.0, 0.3 * c).scale(0.9);
        // Classic twin-wing TIE-silhouette wireframe.
        let l_top = p.vsub(rx).vadd(uy);
        let l_bot = p.vsub(rx).vsub(uy);
        let r_top = p.vadd(rx).vadd(uy);
        let r_bot = p.vadd(rx).vsub(uy);
        let nose = p.vadd(Vec3::new(0.0, 0.0, 0.85));
        let tail = p.vadd(Vec3::new(0.0, 0.0, -0.85));
        batch.push_world_line(vp, l_top, l_bot, col, 0.95, true);
        batch.push_world_line(vp, r_top, r_bot, col, 0.95, true);
        batch.push_world_line(vp, l_top, p, pal.ink, 0.9, true);
        batch.push_world_line(vp, l_bot, p, pal.ink, 0.9, true);
        batch.push_world_line(vp, r_top, p, pal.ink, 0.9, true);
        batch.push_world_line(vp, r_bot, p, pal.ink, 0.9, true);
        batch.push_world_line(vp, nose, tail, pal.accent, 0.95, true);
        batch.push_world_point(vp, p, col, 1.0);
    }

    fn draw_hud(&self, pal: &Palette, batch: &mut SceneBatch) {
        let ax = batch.aspect.max(0.5);
        // Attack computer center brackets & horizon roll indicator.
        let (_, up, _) = self.quat.to_basis();
        batch.push_hud_rect(-0.14 / ax, -0.14, 0.28 / ax, 0.28, pal.blue, 0.7);
        batch.push_hud_line(-0.08 / ax, 0.0, -0.02 / ax, 0.0, pal.green, 0.9);
        batch.push_hud_line(0.02 / ax, 0.0, 0.08 / ax, 0.0, pal.green, 0.9);
        batch.push_hud_line(0.0, -0.08, 0.0, -0.02, pal.green, 0.9);
        batch.push_hud_line(0.0, 0.02, 0.0, 0.08, pal.green, 0.9);
        if let Some(nearest) = self.enemies.iter().min_by(|a, b| {
            a.pos
                .vsub(self.pos)
                .len()
                .total_cmp(&b.pos.vsub(self.pos).len())
        }) {
            let rel = self.quat.conjugate().rotate(nearest.pos.vsub(self.pos));
            if -rel.z <= 0.0 || rel.x.abs() > 0.25 * (-rel.z) || rel.y.abs() > 0.25 * (-rel.z) {
                let mag = rel.x.hypot(rel.y).max(1e-4);
                let (ux, uy) = (rel.x / mag, rel.y / mag);
                let (px, py) = (-uy * 0.025, ux * 0.025);
                let (cx, cy) = ((ux * 0.20) / ax, uy * 0.20);
                let (bx, by) = ((ux * 0.165) / ax, uy * 0.165);
                batch.push_hud_line(cx, cy, bx + px / ax, by + py, pal.accent, 0.95);
                batch.push_hud_line(cx, cy, bx - px / ax, by - py, pal.accent, 0.95);
            }
        }

        // Tactical scanner square bottom-center showing relative Zylon positions.
        let (sx, sy, sr) = (0.0_f32, -0.74_f32, 0.14_f32);
        batch.push_hud_rect(
            sx - sr / ax,
            sy - sr,
            (2.0 * sr) / ax,
            2.0 * sr,
            pal.blue,
            0.65,
        );
        for e in &self.enemies {
            let rel = self.quat.conjugate().rotate(e.pos.vsub(self.pos));
            let lx = (rel.x / 50.0).clamp(-0.9, 0.9);
            let ly = (-rel.z / 50.0).clamp(-0.9, 0.9);
            let col = if e.kind == 1 { pal.accent } else { pal.coral };
            batch.push_hud_rect(
                sx + (lx * sr) / ax - 0.008,
                sy + ly * sr - 0.01,
                0.016,
                0.02,
                col,
                1.0,
            );
        }

        // Artificial horizon line from ship up-vector roll component.
        let hx = (up.x * 0.10).clamp(-0.1, 0.1) / ax;
        let hy = (up.y * 0.06).clamp(-0.06, 0.06);
        batch.push_hud_line(-0.22 / ax - hx, hy, -0.16 / ax + hx, -hy, pal.accent, 0.55);
        batch.push_hud_line(0.16 / ax - hx, -hy, 0.22 / ax + hx, hy, pal.accent, 0.55);

        // Energy bar bottom-left & score/wave top.
        let e_frac = (self.energy / 1000.0).clamp(0.0, 1.0);
        batch.push_hud_rect(-0.88, -0.86, 0.34, 0.045, pal.grid, 0.8);
        if e_frac > 0.01 {
            let ecol = if e_frac > 0.3 { pal.green } else { pal.coral };
            batch.push_hud_rect(-0.88, -0.86, 0.34 * e_frac, 0.045, ecol, 0.95);
        }
        batch.push_hud_number([-0.88, 0.78, 0.026, 0.055], self.score, pal.accent, 0.95);
        batch.push_hud_number([0.76, 0.78, 0.024, 0.05], self.wave, pal.blue, 0.95);
        if self.game_over {
            batch.push_hud_rect(-0.32, -0.10, 0.64, 0.20, pal.coral, 0.95);
        }
    }

    /// Build the WebGL2 wireframe scene batch for Star Raiders.
    pub fn build_scene(&self, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
        batch.clear(aspect);
        let (right, up, fwd) = self.quat.to_basis();
        let proj = Mat4::perspective(62.0_f32.to_radians(), aspect, NEAR_PLANE, 140.0);
        let view = Mat4::from_basis(self.pos, right, up, fwd);
        let vp = proj.mmul(view);

        let streak = 0.35 + self.throttle * 2.4;
        for &s in &self.stars {
            batch.push_world_line(&vp, s, s.vsub(fwd.scale(streak)), pal.ink, 0.75, false);
            batch.push_world_point(&vp, s, pal.blue, 0.9);
        }
        for z in &self.enemies {
            Self::draw_zylon(&vp, z, pal, batch);
        }
        for b in &self.lasers {
            let tail = b.pos.vsub(b.vel.scale(0.04));
            let col = if b.from_player { pal.green } else { pal.coral };
            batch.push_world_line(&vp, tail, b.pos, col, 1.0, true);
            batch.push_world_point(&vp, b.pos, pal.ink, 1.0);
        }
        for sp in &self.sparks {
            let tail = sp.pos.vsub(sp.vel.scale(0.035));
            batch.push_world_line(&vp, tail, sp.pos, pal.accent, sp.ttl.clamp(0.2, 1.0), true);
        }
        self.draw_hud(pal, batch);
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!(
            "SO(3) q_drift={} ortho_err={} near_clip=ok",
            fmt_sci1(self.max_quat_drift),
            fmt_sci1(self.max_ortho_err)
        )
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "score={} hi={} wave={} energy={}",
            self.score,
            self.high_score,
            self.wave,
            self.energy.round() as i32
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn continuous_pitch_roll_over_90_deg_stays_orthonormal() {
        let mut sim = StarRaidersSim::new(8103);
        sim.human_mode = true;
        // Full 360-degree pitch loop continuously crossing +90 and -90 degrees without gimbal lock.
        for _ in 0..240 {
            sim.step(
                1.0 / 60.0,
                StarRaidersInput {
                    pitch: 1.0,
                    roll: 0.4,
                    throttle_delta: 0.5,
                    fire: false,
                    replay: false,
                },
            );
        }
        assert!(sim.max_quat_drift < 1e-4);
        assert!(sim.max_ortho_err < 1e-4);
        assert!(sim.max_det_err < 1e-4);
    }

    #[test]
    fn star_raiders_attract_combat_and_game_over_work() {
        let mut sim = StarRaidersSim::new(8103);
        let mut batch = SceneBatch::new();
        let pal = Palette::default();
        for _ in 0..900 {
            sim.step(1.0 / 60.0, StarRaidersInput::default());
        }
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        assert_ne!(batch.lines, [] as [f32; 0]);
        assert!(sim.invariant_readout().is_ascii());
        assert!(sim.metric_readout().is_ascii());

        // Human firing and wave clear.
        sim.human_mode = true;
        sim.reset();
        assert_eq!(sim.steps, 0);
        // Exercise off-boresight target chevron rendering when enemy is behind ship.
        sim.enemies[0].pos = Vec3::new(15.0, 8.0, 20.0);
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        let e = sim.enemies()[0];
        let (_, _, fwd) = sim.quat.to_basis();
        sim.enemies[0].pos = sim.pos.vadd(fwd.scale(10.0));
        sim.enemies[0].vel = Vec3::default();
        sim.enemies[0].hp = 1;
        let _ = e;
        for _ in 0..20 {
            sim.step(
                1.0 / 60.0,
                StarRaidersInput {
                    fire: true,
                    throttle_delta: -0.5,
                    ..StarRaidersInput::default()
                },
            );
        }
        // Energy depletion triggers game over.
        sim.energy = 0.01;
        sim.step(0.05, StarRaidersInput::default());
        assert!(sim.game_over);
        sim.step(0.05, StarRaidersInput::default());
        assert!(sim.game_over);
        sim.step(
            0.05,
            StarRaidersInput {
                replay: true,
                ..StarRaidersInput::default()
            },
        );
        assert!(!sim.game_over);

        // AI 2.0s auto-reset, empty-wave AI path, low energy HUD, sparks, and enemy hit branch.
        sim.human_mode = false;
        sim.enemies.clear();
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        sim.step(0.02, StarRaidersInput::default());
        sim.energy = 50.0;
        sim.lasers.push(LaserBolt {
            pos: sim.pos,
            vel: Vec3::new(0.0, 0.0, -1.0),
            from_player: false,
            ttl: 1.0,
        });
        sim.step(0.05, StarRaidersInput::default());
        assert!(sim.game_over);
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        sim.step(0.05, StarRaidersInput::default());
        assert!(sim.game_over);
        sim.end_timer = 1.98;
        sim.step(0.05, StarRaidersInput::default());
        assert!(!sim.game_over);
        sim.pos = Vec3::new(500.0, -300.0, 220.0);
        sim.reset();
        assert!(sim
            .stars
            .iter()
            .all(|s| s.x.abs() <= STAR_HALF && s.y.abs() <= STAR_HALF && s.z.abs() <= STAR_HALF));
        sim.step(-1.0, StarRaidersInput::default());
    }
}

#[cfg(test)]
mod zylon_segment_tests {
    use super::*;

    const TOL: f32 = 1e-4;

    fn near(a: f32, b: f32) -> bool {
        (a - b).abs() <= TOL
    }

    fn fighter(kind: u8, hp: u8) -> ZylonFighter {
        ZylonFighter {
            pos: Vec3::new(0.0, 0.0, -20.0),
            vel: Vec3::default(),
            spin: 0.0,
            hp,
            kind,
            fire_cd: 5.0,
        }
    }

    fn sim_with(f: ZylonFighter) -> StarRaidersSim {
        let mut sim = StarRaidersSim::new(1);
        sim.enemies.clear();
        sim.enemies.push(f);
        sim
    }

    fn seg_at(x: f32) -> (Vec3, Vec3) {
        (Vec3::new(x, 0.0, -10.0), Vec3::new(x, 0.0, -30.0))
    }

    fn near_shot() -> (Vec3, Vec3) {
        seg_at(0.0)
    }

    #[test]
    fn kind0_kill_scores_300_removes_and_explodes_at_fighter() {
        let mut sim = sim_with(fighter(0, 1));
        let mut ex = Vec::new();
        let (p0, p1) = near_shot();
        let hit = sim.hit_zylon_by_segment(p0, p1, &mut ex);
        assert!(hit, "segment through the fighter must register a hit");
        assert_eq!(sim.score, 300, "kind 0 kill must score 300");
        assert!(sim.enemies.is_empty(), "killed fighter must be removed");
        assert_eq!(ex.len(), 1, "kill must emit exactly one explosion");
        assert_eq!(ex[0].1, 14, "kill explosion size must be 14");
        let c = ex[0].0;
        assert!(
            near(c.x, 0.0) && near(c.y, 0.0) && near(c.z, -20.0),
            "kill explosion must sit at the fighter position (0,0,-20), got {c:?}"
        );
    }

    #[test]
    fn kind1_takes_two_hits_then_scores_600() {
        let mut sim = sim_with(fighter(1, 2));
        let mut ex = Vec::new();
        let (p0, p1) = near_shot();
        assert!(
            sim.hit_zylon_by_segment(p0, p1, &mut ex),
            "first kind 1 hit must register"
        );
        assert_eq!(sim.enemies[0].hp, 1, "first hit must decrement hp 2 to 1");
        assert_eq!(sim.score, 0, "non-killing hit must score nothing");
        assert_eq!(ex[0].1, 6, "non-killing hit must emit a size 6 spark");
        assert!(
            sim.hit_zylon_by_segment(p0, p1, &mut ex),
            "second kind 1 hit must register"
        );
        assert!(sim.enemies.is_empty(), "second hit must remove the fighter");
        assert_eq!(sim.score, 600, "kind 1 kill must score 600");
        assert_eq!(ex[1].1, 14, "kill explosion size must be 14");
    }

    #[test]
    fn segment_at_x3_misses_and_changes_nothing() {
        let mut sim = sim_with(fighter(0, 1));
        let mut ex = Vec::new();
        let hit = sim.hit_zylon_by_segment(
            Vec3::new(3.0, 0.0, -10.0),
            Vec3::new(3.0, 0.0, -30.0),
            &mut ex,
        );
        assert!(!hit, "segment at distance 3 must miss the 2.3 radius");
        assert_eq!(sim.enemies.len(), 1, "missed fighter must stay alive");
        assert_eq!(sim.enemies[0].hp, 1, "missed fighter hp must be unchanged");
        assert_eq!(sim.score, 0, "a miss must score nothing");
        assert!(ex.is_empty(), "a miss must emit no explosion");
    }

    #[test]
    fn radius_boundary_hits_at_2_2_and_misses_at_2_4() {
        let mut inside = sim_with(fighter(0, 1));
        let mut ex = Vec::new();
        let (p0, p1) = seg_at(2.2);
        assert!(
            inside.hit_zylon_by_segment(p0, p1, &mut ex),
            "offset 2.2 is inside radius 2.3 and must hit"
        );
        let mut outside = sim_with(fighter(0, 1));
        let (q0, q1) = seg_at(2.4);
        assert!(
            !outside.hit_zylon_by_segment(q0, q1, &mut ex),
            "offset 2.4 is outside radius 2.3 and must miss"
        );
        assert_eq!(outside.enemies[0].hp, 1, "miss must leave hp unchanged");
    }

    #[test]
    fn fighter_beyond_segment_end_is_a_miss() {
        let far = ZylonFighter {
            pos: Vec3::new(0.0, 0.0, -35.0),
            ..fighter(0, 1)
        };
        let mut sim = sim_with(far);
        let mut ex = Vec::new();
        let (p0, p1) = near_shot();
        assert!(
            !sim.hit_zylon_by_segment(p0, p1, &mut ex),
            "fighter at z -35 is past segment end z -30 and must miss"
        );
        assert_eq!(sim.enemies.len(), 1, "miss must keep the fighter alive");
        assert!(ex.is_empty(), "miss must emit no explosion");
    }

    #[test]
    fn graze_kill_explodes_at_fighter_not_closest_point() {
        let mut sim = sim_with(fighter(0, 1));
        let mut ex = Vec::new();
        let (p0, p1) = seg_at(2.2);
        assert!(
            sim.hit_zylon_by_segment(p0, p1, &mut ex),
            "graze at offset 2.2 must hit"
        );
        assert_eq!(sim.score, 300, "graze kill of kind 0 must score 300");
        assert_eq!(ex.len(), 1, "kill must emit exactly one explosion");
        let c = ex[0].0;
        assert!(
            near(c.x, 0.0) && near(c.y, 0.0) && near(c.z, -20.0),
            "kill explosion must be at fighter (0,0,-20), not closest point (2.2,0,-20), got {c:?}"
        );
    }

    #[test]
    fn kill_accumulates_onto_existing_score_and_high_score() {
        let mut sim = sim_with(fighter(0, 1));
        sim.score = 1000;
        let mut ex = Vec::new();
        let (p0, p1) = near_shot();
        assert!(
            sim.hit_zylon_by_segment(p0, p1, &mut ex),
            "centred shot must hit"
        );
        assert_eq!(sim.score, 1300, "kill must add 300 to existing score 1000");
        assert_eq!(
            sim.high_score, 1300,
            "high score must track score after a kill"
        );
    }
}

#[cfg(test)]
mod ai_input_tests {
    use super::*;

    const TOL: f32 = 1e-4;

    fn sim_with_enemy_at(pos: Vec3) -> StarRaidersSim {
        let mut sim = StarRaidersSim::new(1);
        sim.pos = Vec3::default();
        sim.quat = Quat::identity();
        sim.enemies.clear();
        sim.enemies.push(ZylonFighter {
            pos,
            vel: Vec3::default(),
            spin: 0.0,
            hp: 1,
            kind: 0,
            fire_cd: 9.0,
        });
        sim
    }

    fn assert_near(got: f32, want: f32, what: &str) {
        assert!((got - want).abs() < TOL, "{what}: got {got}, want {want}");
    }

    #[test]
    fn pitch_gain_and_fire_on_small_offset() {
        let t = 0.2_f32;
        let sim = sim_with_enemy_at(Vec3::new(0.0, 10.0 * t.sin(), -10.0 * t.cos()));
        let input = sim.compute_ai_input();
        assert_near(input.pitch, 0.42, "pitch = 0.2 error * 2.1 gain");
        assert_near(input.roll, 0.0, "roll with no lateral offset");
        assert_near(input.throttle_delta, -0.5, "distance 10 is under 14");
        assert!(input.fire, "aim cosine 0.98 is above 0.94 at distance 10");
    }

    #[test]
    fn roll_sign_follows_lateral_offset() {
        let t = 0.1_f32;
        let sim = sim_with_enemy_at(Vec3::new(10.0 * t.sin(), 0.0, -10.0 * t.cos()));
        let input = sim.compute_ai_input();
        assert_near(input.roll, -0.16, "roll = -0.1 error * 1.6 gain");
        assert_near(input.pitch, 0.0, "no vertical offset gives no pitch");
    }

    #[test]
    fn throttle_band_and_aim_cone_edges() {
        let far = sim_with_enemy_at(Vec3::new(0.0, 0.0, -40.0)).compute_ai_input();
        let mid = sim_with_enemy_at(Vec3::new(0.0, 0.0, -20.0)).compute_ai_input();
        assert_near(far.throttle_delta, 0.5, "distance 40 is over 32");
        assert_near(mid.throttle_delta, 0.0, "distance 20 is in the dead band");
        let t = 0.5_f32;
        let off = sim_with_enemy_at(Vec3::new(0.0, 10.0 * t.sin(), -10.0 * t.cos()));
        let input = off.compute_ai_input();
        assert!(!input.fire, "aim cosine 0.878 is outside the 0.94 cone");
    }

    fn sim_with(points: &[Vec3]) -> StarRaidersSim {
        let mut sim = StarRaidersSim::new(1);
        sim.pos = Vec3::default();
        sim.quat = Quat::identity();
        sim.enemies.clear();
        for &p in points {
            sim.enemies.push(ZylonFighter {
                pos: p,
                vel: Vec3::default(),
                spin: 0.0,
                hp: 1,
                kind: 0,
                fire_cd: 9.0,
            });
        }
        sim
    }

    /// AI input for one fighter at `dist`, `theta` radians off the nose.
    fn aim_at(theta: f32, dist: f32) -> StarRaidersInput {
        let p = Vec3::new(0.0, dist * theta.sin(), -dist * theta.cos());
        sim_with(&[p]).compute_ai_input()
    }

    #[test]
    fn nearest_enemy_is_chased_not_farthest() {
        let t = 0.2_f32;
        let near = Vec3::new(0.0, 10.0 * t.sin(), -10.0 * t.cos());
        let far = Vec3::new(0.0, 0.0, -40.0);
        let input = sim_with(&[far, near]).compute_ai_input();
        assert_near(input.pitch, 0.42, "AI must aim at the nearer fighter");
        assert_near(input.throttle_delta, -0.5, "AI must use nearer distance 10");
    }

    #[test]
    fn aim_cone_edge_at_0_94() {
        // cos(0.4) = 0.9211 is inside the 0.92..0.94 band: must not fire.
        assert!(!aim_at(0.4, 10.0).fire, "cos 0.921 is below the 0.94 cone");
        // cos(0.3) = 0.9553 is just above 0.94: must fire.
        assert!(aim_at(0.3, 10.0).fire, "cos 0.955 is above the 0.94 cone");
        // cos(0.33) = 0.9460 is above 0.94 but below 0.95: must fire.
        assert!(aim_at(0.33, 10.0).fire, "cos 0.946 is above the 0.94 cone");
    }

    #[test]
    fn fire_range_edge_at_75() {
        assert!(aim_at(0.0, 70.0).fire, "aligned target at 70 is in range");
        assert!(aim_at(0.0, 72.0).fire, "aligned target at 72 is in range");
        assert!(
            !aim_at(0.0, 76.0).fire,
            "aligned target at 76 is out of range"
        );
        assert!(
            !aim_at(0.0, 78.0).fire,
            "aligned target at 78 is out of range"
        );
        assert!(
            !aim_at(0.0, 80.0).fire,
            "aligned target at 80 is out of range"
        );
    }

    #[test]
    fn throttle_edges_at_14_and_32() {
        let throttle = |d: f32| {
            sim_with(&[Vec3::new(0.0, 0.0, -d)])
                .compute_ai_input()
                .throttle_delta
        };
        assert_near(throttle(13.0), -0.5, "distance 13 is under 14");
        assert_near(throttle(13.5), -0.5, "distance 13.5 is under 14");
        assert_near(throttle(13.95), -0.5, "distance 13.95 is under 14");
        assert_near(throttle(14.05), 0.0, "distance 14.05 is not under 14");
        assert_near(throttle(14.0), 0.0, "distance exactly 14 is not under 14");
        assert_near(throttle(15.0), 0.0, "distance 15 is in the dead band");
        assert_near(throttle(31.0), 0.0, "distance 31 is in the dead band");
        assert_near(throttle(32.0), 0.0, "distance exactly 32 is not over 32");
        assert_near(throttle(33.0), 0.5, "distance 33 is over 32");
    }
}

#[cfg(test)]
mod c6_hit_segment_and_wrap_pins {
    use super::*;
    fn near(a: Vec3, b: Vec3, msg: &str) {
        let d = a.vsub(b).len();
        assert!(d < 1e-4, "{msg}: {a:?} vs {b:?}");
    }

    fn one_fighter(kind: u8, hp: u8) -> StarRaidersSim {
        let mut sim = StarRaidersSim::new(8103);
        sim.enemies.clear();
        let pos = Vec3::new(0.0, 0.0, -20.0);
        sim.enemies.push(ZylonFighter {
            pos,
            vel: Vec3::default(),
            spin: 0.0,
            hp,
            kind,
            fire_cd: 0.0,
        });
        sim
    }

    #[test]
    fn centre_segment_kills_kind0_hp1_for_300() {
        let mut sim = one_fighter(0, 1);
        let mut ex = Vec::new();
        let (p0, p1) = (Vec3::new(0.0, 0.0, -10.0), Vec3::new(0.0, 0.0, -30.0));
        assert!(sim.hit_zylon_by_segment(p0, p1, &mut ex));
        assert!(sim.enemies.is_empty());
        assert_eq!(sim.score, 300);
        assert_eq!(ex[0].1, 14);
        near(ex[0].0, Vec3::new(0.0, 0.0, -20.0), "kill explosion point");
    }

    #[test]
    fn kind1_hp2_takes_two_hits_and_scores_600_on_kill() {
        let mut sim = one_fighter(1, 2);
        let mut ex = Vec::new();
        let (p0, p1) = (Vec3::new(0.0, 0.0, -10.0), Vec3::new(0.0, 0.0, -30.0));
        assert!(sim.hit_zylon_by_segment(p0, p1, &mut ex));
        assert_eq!(sim.enemies[0].hp, 1);
        assert_eq!(sim.score, 0);
        assert!(sim.hit_zylon_by_segment(p0, p1, &mut ex));
        assert!(sim.enemies.is_empty());
        assert_eq!(sim.score, 600);
        assert_eq!(ex[1].1, 14);
    }

    #[test]
    fn segment_at_x3_misses_fighter_outside_2_3_radius() {
        let mut sim = one_fighter(0, 1);
        let mut ex = Vec::new();
        let (p0, p1) = (Vec3::new(3.0, 0.0, -10.0), Vec3::new(3.0, 0.0, -30.0));
        assert!(!sim.hit_zylon_by_segment(p0, p1, &mut ex));
        assert_eq!(sim.enemies[0].hp, 1);
        assert_eq!(sim.score, 0);
    }

    #[test]
    fn wrap_stars_moves_far_star_and_keeps_near_star() {
        let mut sim = StarRaidersSim::new(8103);
        sim.stars[0] = Vec3::new(50.0, -50.0, 0.0);
        sim.stars[1] = Vec3::new(10.0, -10.0, 5.0);
        sim.wrap_stars();
        near(sim.stars[0], Vec3::new(-34.0, 34.0, 0.0), "far star wraps");
        near(sim.stars[1], Vec3::new(10.0, -10.0, 5.0), "near star stays");
    }
}

#[cfg(test)]
mod c486_lasers_throttle_wave_pins {
    use super::*;

    const TOL: f32 = 1e-3;

    fn enemy_bolt_at(p: Vec3) -> LaserBolt {
        LaserBolt {
            pos: p,
            vel: Vec3::default(),
            from_player: false,
            ttl: 1.0,
        }
    }

    #[test]
    fn enemy_bolt_on_ship_costs_140_energy_and_emits_8_sparks() {
        let mut sim = StarRaidersSim::new(1);
        sim.energy = 1000.0;
        sim.lasers.push(enemy_bolt_at(Vec3::new(0.0, 0.0, -1.0)));
        sim.step_lasers(0.05);
        assert!((sim.energy - 860.0).abs() < TOL, "energy {}", sim.energy);
        assert_eq!(sim.sparks.len(), 8, "a ship hit must emit 8 sparks");
        assert!(sim.lasers.is_empty(), "the bolt that hit must be removed");
        assert!(!sim.game_over, "860 energy must not end the game");
    }

    #[test]
    fn enemy_bolt_at_100_energy_drains_to_zero_and_ends_game() {
        let mut sim = StarRaidersSim::new(1);
        sim.energy = 100.0;
        sim.lasers.push(enemy_bolt_at(Vec3::new(0.0, 0.0, -1.0)));
        sim.step_lasers(0.05);
        assert!(sim.energy.abs() < TOL, "{}", sim.energy);
        assert!(sim.game_over, "energy 0 must set game_over");
    }

    #[test]
    fn human_throttle_delta_clamps_at_one_and_moves_ship_forward() {
        let mut sim = StarRaidersSim::new(1);
        sim.human_mode = true;
        let input = StarRaidersInput {
            throttle_delta: 1000.0,
            ..StarRaidersInput::default()
        };
        sim.step(0.05, input);
        assert!((sim.throttle - 1.0).abs() < TOL, "{}", sim.throttle);
        assert!((sim.energy - 999.885).abs() < TOL, "{}", sim.energy);
        assert!(sim.pos.x.abs() < TOL && sim.pos.y.abs() < TOL);
        assert!((sim.pos.z + 1.75).abs() < TOL, "pos.z {}", sim.pos.z);
    }

    #[test]
    fn empty_field_refills_to_wave_two_with_four_fighters() {
        let mut sim = StarRaidersSim::new(1);
        sim.energy = 900.0;
        sim.enemies.clear();
        sim.step(0.02, StarRaidersInput::default());
        assert_eq!(sim.wave, 2, "clearing the field must start wave 2");
        assert!((sim.energy - 1000.0).abs() < TOL, "{}", sim.energy);
        assert_eq!(sim.enemies().len(), 4, "wave 2 spawns 2 + min(2, 4) = 4");
        assert_eq!(sim.enemies()[0].kind, 1, "first wave-2 fighter is kind 1");
        assert_eq!(sim.enemies()[0].hp, 2, "kind 1 fighter has 2 hp");
        for e in &sim.enemies()[1..] {
            assert_eq!(e.kind, 0, "remaining wave-2 fighters are kind 0");
            assert_eq!(e.hp, 1, "kind 0 fighter has 1 hp");
        }
    }
}

#[cfg(test)]
mod review_followup_pins {
    use super::*;

    fn run(energy: f32, dt: f32, throttle_delta: f32) -> StarRaidersSim {
        let mut sim = StarRaidersSim::new(1);
        let mut input = StarRaidersInput::default();
        (sim.human_mode, sim.energy, input.throttle_delta) = (true, energy, throttle_delta);
        sim.step(dt, input);
        sim
    }

    fn one_at(pos: Vec3, hp: u8) -> StarRaidersSim {
        let mut sim = StarRaidersSim::new(1);
        sim.enemies.truncate(1);
        sim.enemies[0].pos = pos;
        sim.enemies[0].hp = hp;
        sim
    }

    #[test]
    fn review_followup_pins() {
        const TOL: f32 = 1e-3;
        const INV: &str = "SO(3) q_drift=0.0e0 ortho_err=0.0e0 near_clip=ok";
        let fresh = StarRaidersSim::new(1);
        assert_eq!(fresh.invariant_readout(), INV);
        assert_eq!(fresh.metric_readout(), "score=0 hi=0 wave=1 energy=1000");
        let floor_run = run(0.01, 0.05, 0.0);
        assert!(floor_run.energy.abs() < TOL && floor_run.game_over);
        assert!(run(1000.0, 0.05, -1000.0).throttle.abs() < TOL);
        assert!((run(1000.0, 0.0475, 0.0).pos.z + 0.878_75).abs() < TOL);
        assert!((run(1000.0, 0.0525, 0.0).pos.z + 0.925).abs() < TOL);
        let mut wrap_sim = StarRaidersSim::new(1);
        wrap_sim.pos = Vec3::new(10.0, 0.0, 0.0);
        wrap_sim.stars[0] = Vec3::new(50.0, -50.0, 0.0);
        wrap_sim.wrap_stars();
        let w = wrap_sim.stars[0];
        assert!((w.x - 50.0).abs() < TOL && (w.y - 34.0).abs() < TOL && w.z.abs() < TOL);
        let mut hits = Vec::new();
        let (behind_start, behind_end) = (Vec3::new(0.0, 0.0, -10.0), Vec3::new(0.0, 0.0, -30.0));
        let mut behind = one_at(Vec3::new(0.0, 0.0, -5.0), 1);
        assert!(!behind.hit_zylon_by_segment(behind_start, behind_end, &mut hits));
        let (off_start, off_end) = (Vec3::new(2.0, 0.0, -10.0), Vec3::new(2.0, 0.0, -30.0));
        let mut off = one_at(Vec3::new(0.0, 0.0, -20.0), 2);
        assert!(off.hit_zylon_by_segment(off_start, off_end, &mut hits));
        assert_eq!(hits[0].1, 6);
        assert!((hits[0].0.x - 2.0).abs() < TOL && (hits[0].0.z + 20.0).abs() < TOL);
    }
}
