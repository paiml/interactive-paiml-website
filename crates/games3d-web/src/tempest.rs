//! Tempest (Atari, 1981) — Cyclic lane graph `Z_16`, depth z in [0.0, 1.0],
//! swept-interval lane collision, and `superzapper_uses` <= 1 per level.

use crate::math3d::{Mat4, Palette, SceneBatch, Vec3, Xorshift64};

pub const N_LANES: u8 = 16;
const NEAR_PLANE: f32 = 0.35;
const SHOT_SPEED: f32 = 2.6;
const AUTO_RESET_SECS: f32 = 2.0;

#[derive(Clone, Copy, Debug, Default)]
pub struct TempestInput {
    pub step_dir: i8,
    pub hold_dir: i8,
    pub fire: bool,
    pub superzapper: bool,
    pub replay: bool,
}

#[derive(Clone, Copy, Debug)]
pub struct TempestEnemy {
    pub lane: u8,
    pub z: f32,
    pub prev_z: f32,
    pub speed: f32,
    pub kind: u8,
    pub flip_cd: f32,
    pub phase: f32,
}

#[derive(Clone, Copy, Debug)]
pub struct TempestShot {
    pub lane: u8,
    pub z: f32,
    pub prev_z: f32,
}

/// Cyclic modular step on $\mathbb{Z}_{16}$.
#[must_use]
pub fn cyclic_step(lane: u8, delta: i8) -> u8 {
    let base = i16::from(lane % N_LANES);
    let n = i16::from(N_LANES);
    ((base + i16::from(delta)).rem_euclid(n)) as u8
}

/// Shortest signed cyclic offset in `[-8, 7]` from `from_lane` to `to_lane` on $\mathbb{Z}_{16}$.
#[must_use]
pub fn cyclic_delta(from_lane: u8, to_lane: u8) -> i8 {
    let mut d = i16::from(to_lane % N_LANES) - i16::from(from_lane % N_LANES);
    if d > 8 {
        d -= 16;
    } else if d < -8 {
        d += 16;
    }
    d as i8
}

/// Exact swept-interval collision check on matching lane (`z_shot_prev <= z_enemy_prev && z_shot_curr >= z_enemy_curr`).
#[must_use]
pub fn swept_lane_hit(
    z_shot_prev: f32,
    z_shot_curr: f32,
    z_enemy_prev: f32,
    z_enemy_curr: f32,
) -> bool {
    let s_lo = z_shot_prev.min(z_shot_curr);
    let s_hi = z_shot_prev.max(z_shot_curr);
    let e_lo = z_enemy_curr.min(z_enemy_prev);
    let e_hi = z_enemy_curr.max(z_enemy_prev);
    s_lo <= e_hi && s_hi >= e_lo
}

/// Tube vertex position for vertex index `v in 0..16` and depth `z in [0.0, 1.0]`.
#[must_use]
pub fn tube_vertex(v: u8, z: f32, level: u32) -> Vec3 {
    let zc = z.clamp(0.0, 1.0);
    let ang = f32::from(v % N_LANES) * std::f32::consts::TAU / f32::from(N_LANES);
    let shape_kind = (level.saturating_sub(1)) % 4;
    let mod_r = match shape_kind {
        1 => 1.0 + 0.18 * (4.0 * ang).cos(),
        2 => 1.0 + 0.28 * (4.0 * ang).cos(),
        3 => 1.0 + 0.22 * (2.0 * ang).cos(),
        _ => 1.0,
    };
    let rim_r = 2.15 * mod_r;
    let pit_r = 0.48 * mod_r;
    let r = rim_r + (pit_r - rim_r) * zc;
    let world_z = -2.2 - zc * 13.5;
    Vec3::new(ang.cos() * r, ang.sin() * r, world_z)
}

/// Center point of `lane in 0..16` at depth `z in [0.0, 1.0]`.
#[must_use]
pub fn lane_center(lane: u8, z: f32, level: u32) -> Vec3 {
    let a = tube_vertex(lane, z, level);
    let b = tube_vertex(cyclic_step(lane, 1), z, level);
    a.vadd(b).scale(0.5)
}

/// Tempest 3D arcade game simulation.
pub struct TempestSim {
    pub player_lane: u8,
    pub lives: u8,
    pub score: u32,
    pub high_score: u32,
    pub level: u32,
    pub superzapper_uses: u8,
    pub max_superzapper_seen: u8,
    pub game_over: bool,
    pub end_timer: f32,
    pub human_mode: bool,
    pub steps: u64,
    pub swept_hits: u32,
    step_cd: f32,
    fire_cd: f32,
    spawn_cd: f32,
    zap_flash: f32,
    wave_remaining: u32,
    rng: Xorshift64,
    enemies: Vec<TempestEnemy>,
    shots: Vec<TempestShot>,
}

impl TempestSim {
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let mut sim = Self {
            player_lane: 4,
            lives: 3,
            score: 0,
            high_score: 0,
            level: 1,
            superzapper_uses: 0,
            max_superzapper_seen: 0,
            game_over: false,
            end_timer: 0.0,
            human_mode: false,
            steps: 0,
            swept_hits: 0,
            step_cd: 0.0,
            fire_cd: 0.0,
            spawn_cd: 0.25,
            zap_flash: 0.0,
            wave_remaining: 10,
            rng: Xorshift64::new(seed),
            enemies: Vec::new(),
            shots: Vec::new(),
        };
        sim.spawn_enemy();
        sim.spawn_enemy();
        sim
    }

    pub fn reset(&mut self) {
        self.player_lane = 4;
        self.lives = 3;
        self.score = 0;
        self.level = 1;
        self.superzapper_uses = 0;
        self.game_over = false;
        self.end_timer = 0.0;
        self.steps = 0;
        self.swept_hits = 0;
        self.step_cd = 0.0;
        self.fire_cd = 0.0;
        self.spawn_cd = 0.25;
        self.zap_flash = 0.0;
        self.wave_remaining = 10;
        self.enemies.clear();
        self.shots.clear();
        self.spawn_enemy();
        self.spawn_enemy();
    }

    #[must_use]
    pub fn enemies(&self) -> &[TempestEnemy] {
        &self.enemies
    }

    #[must_use]
    pub fn shots(&self) -> &[TempestShot] {
        &self.shots
    }

    fn spawn_enemy(&mut self) {
        let lane = (self.rng.next_u64() % u64::from(N_LANES)) as u8;
        let kind = u8::from(self.level >= 2 && self.rng.next_f32() < 0.35);
        let speed = 0.20 + (self.level as f32 - 1.0) * 0.03 + self.rng.range_f32(0.0, 0.08);
        self.enemies.push(TempestEnemy {
            lane,
            z: 1.0,
            prev_z: 1.0,
            speed: speed.min(0.45),
            kind,
            flip_cd: self.rng.range_f32(1.1, 2.2),
            phase: self.rng.range_f32(0.0, std::f32::consts::TAU),
        });
    }

    /// Activate Superzapper at most once per level (`superzapper_uses <= 1`).
    pub fn trigger_superzapper(&mut self) -> bool {
        if self.superzapper_uses >= 1 || self.game_over {
            return false;
        }
        self.superzapper_uses += 1;
        self.max_superzapper_seen = self.max_superzapper_seen.max(self.superzapper_uses);
        self.zap_flash = 0.45;
        let cleared = self.enemies.len() as u32;
        self.enemies.clear();
        self.score += cleared * 150;
        self.high_score = self.high_score.max(self.score);
        self.swept_hits += cleared;
        true
    }

    fn compute_ai_input(&self) -> TempestInput {
        let mut danger = false;
        let Some(target) = self.enemies.iter().min_by(|a, b| a.z.total_cmp(&b.z)) else {
            return TempestInput::default();
        };
        if target.z < 0.12 && self.superzapper_uses == 0 {
            danger = true;
        }
        let d = cyclic_delta(self.player_lane, target.lane);
        let hold_dir = d.signum();
        TempestInput {
            step_dir: 0,
            hold_dir,
            fire: d.abs() <= 1,
            superzapper: danger,
            replay: false,
        }
    }

    fn resolve_collisions(&mut self) {
        let mut dead_enemies = vec![false; self.enemies.len()];
        let mut kept_shots = Vec::with_capacity(self.shots.len());
        for sh in self.shots.drain(..) {
            let mut hit = false;
            for (ei, e) in self.enemies.iter().enumerate() {
                if !dead_enemies[ei]
                    && sh.lane == e.lane
                    && swept_lane_hit(sh.prev_z, sh.z, e.prev_z, e.z)
                {
                    dead_enemies[ei] = true;
                    hit = true;
                    self.swept_hits += 1;
                    self.score += if e.kind == 1 { 250 } else { 150 };
                    self.high_score = self.high_score.max(self.score);
                    break;
                }
            }
            if !hit && sh.z < 1.0 {
                kept_shots.push(sh);
            }
        }
        self.shots = kept_shots;
        let mut idx = 0usize;
        self.enemies.retain(|_| {
            let alive = !dead_enemies[idx];
            idx += 1;
            alive
        });
    }

    fn advance_enemies(&mut self, dt: f32) {
        let mut breached = false;
        for e in &mut self.enemies {
            e.prev_z = e.z;
            e.z = (e.z - e.speed * dt).clamp(0.0, 1.0);
            e.phase += dt * 5.0;
            e.flip_cd -= dt;
            if e.kind == 1 && e.flip_cd <= 0.0 && e.z > 0.12 {
                e.flip_cd = 1.3;
                let dir = if (self.rng.next_u64() & 1) == 0 {
                    1
                } else {
                    -1
                };
                e.lane = cyclic_step(e.lane, dir);
            }
            if e.z <= 0.0 && e.lane == self.player_lane {
                breached = true;
            }
        }
        self.enemies.retain(|e| e.z > 0.0);
        if breached {
            self.lives = self.lives.saturating_sub(1);
            self.enemies.clear();
            self.shots.clear();
            if self.lives == 0 {
                self.game_over = true;
                self.end_timer = 0.0;
            }
        }
    }

    fn step_game_over(&mut self, dt: f32, replay: bool) {
        if self.human_mode {
            if replay {
                self.reset();
            }
        } else {
            self.end_timer += dt;
            if self.end_timer >= AUTO_RESET_SECS {
                self.reset();
            }
        }
    }

    fn apply_controls(&mut self, dt: f32, ctrl: TempestInput) {
        self.step_cd = (self.step_cd - dt).max(0.0);
        if ctrl.step_dir != 0 {
            self.player_lane = cyclic_step(self.player_lane, ctrl.step_dir.signum());
            self.step_cd = 0.11;
        } else if ctrl.hold_dir != 0 && self.step_cd <= 0.0 {
            self.player_lane = cyclic_step(self.player_lane, ctrl.hold_dir.signum());
            self.step_cd = 0.095;
        }
        if ctrl.superzapper {
            self.trigger_superzapper();
        }
        self.fire_cd = (self.fire_cd - dt).max(0.0);
        if ctrl.fire && self.fire_cd <= 0.0 && self.shots.len() < 8 {
            self.fire_cd = 0.13;
            self.shots.push(TempestShot {
                lane: self.player_lane,
                z: 0.0,
                prev_z: 0.0,
            });
        }
    }

    /// Advance Tempest simulation by `dt` seconds.
    pub fn step(&mut self, dt: f32, input: TempestInput) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.zap_flash = (self.zap_flash - dt).max(0.0);

        if self.game_over {
            self.step_game_over(dt, input.replay);
            return;
        }

        let ctrl = if self.human_mode {
            input
        } else {
            self.compute_ai_input()
        };
        self.apply_controls(dt, ctrl);

        for sh in &mut self.shots {
            sh.prev_z = sh.z;
            sh.z = (sh.z + SHOT_SPEED * dt).clamp(0.0, 1.0);
        }
        self.advance_enemies(dt);
        self.resolve_collisions();

        self.spawn_cd -= dt;
        if self.spawn_cd <= 0.0 && self.wave_remaining > 0 && self.enemies.len() < 6 {
            self.spawn_cd = (1.1 - (self.level as f32 * 0.07)).max(0.45);
            self.wave_remaining -= 1;
            self.spawn_enemy();
        }

        if self.wave_remaining == 0 && self.enemies.is_empty() {
            self.level += 1;
            self.superzapper_uses = 0;
            self.wave_remaining = 8 + self.level * 2;
            self.spawn_enemy();
        }
    }

    fn draw_web(&self, vp: &Mat4, pal: &Palette, batch: &mut SceneBatch) {
        let rim_col = if self.zap_flash > 0.0 {
            pal.ink
        } else {
            pal.blue
        };
        for v in 0..N_LANES {
            let p_rim = tube_vertex(v, 0.0, self.level);
            let p_pit = tube_vertex(v, 1.0, self.level);
            let active = v == self.player_lane || v == cyclic_step(self.player_lane, 1);
            let rail_col = if active { pal.accent } else { rim_col };
            let alpha = if active { 1.0 } else { 0.65 };
            batch.push_world_line(vp, p_rim, p_pit, rail_col, alpha, active);
        }
        for ring_z in [0.0_f32, 0.25, 0.5, 0.75, 1.0] {
            let col = if self.zap_flash > 0.0 {
                pal.ink
            } else if ring_z == 0.0 {
                pal.accent
            } else {
                pal.grid
            };
            let alpha = if ring_z == 0.0 || self.zap_flash > 0.0 {
                0.95
            } else {
                0.65
            };
            for v in 0..N_LANES {
                let a = tube_vertex(v, ring_z, self.level);
                let b = tube_vertex(cyclic_step(v, 1), ring_z, self.level);
                batch.push_world_line(vp, a, b, col, alpha, ring_z == 0.0);
            }
        }
    }

    fn draw_player_claw(&self, vp: &Mat4, pal: &Palette, batch: &mut SceneBatch) {
        let a = tube_vertex(self.player_lane, 0.0, self.level);
        let b = tube_vertex(cyclic_step(self.player_lane, 1), 0.0, self.level);
        let mid = a.vadd(b).scale(0.5);
        let rim_in = mid.scale(0.76);
        let nose = Vec3::new(rim_in.x, rim_in.y, rim_in.z - 0.35);
        let tip_a = a.vadd(b.vsub(a).scale(0.15));
        let tip_b = a.vadd(b.vsub(a).scale(0.85));
        batch.push_world_line(vp, tip_a, nose, pal.accent, 1.0, true);
        batch.push_world_line(vp, tip_b, nose, pal.accent, 1.0, true);
        batch.push_world_line(vp, tip_a, rim_in, pal.ink, 0.95, true);
        batch.push_world_line(vp, tip_b, rim_in, pal.ink, 0.95, true);
    }

    fn draw_enemies_and_shots(&self, vp: &Mat4, pal: &Palette, batch: &mut SceneBatch) {
        for e in &self.enemies {
            let a = tube_vertex(e.lane, e.z, self.level);
            let b = tube_vertex(cyclic_step(e.lane, 1), e.z, self.level);
            let c = a.vadd(b).scale(0.5);
            let span = b.vsub(a).scale(0.32);
            let up = Vec3::new(0.0, 0.0, 0.28);
            let col = if e.kind == 1 { pal.green } else { pal.coral };
            let p0 = c.vsub(span).vadd(up);
            let p1 = c.vadd(span).vsub(up);
            let p2 = c.vadd(span).vadd(up);
            let p3 = c.vsub(span).vsub(up);
            batch.push_world_line(vp, p0, p1, col, 1.0, true);
            batch.push_world_line(vp, p2, p3, col, 1.0, true);
            batch.push_world_line(vp, p0, p3, col, 0.9, true);
            batch.push_world_line(vp, p1, p2, col, 0.9, true);
        }
        for sh in &self.shots {
            let p0 = lane_center(sh.lane, (sh.z - 0.06).max(0.0), self.level);
            let p1 = lane_center(sh.lane, sh.z, self.level);
            batch.push_world_line(vp, p0, p1, pal.ink, 1.0, true);
            batch.push_world_point(vp, p1, pal.accent, 1.0);
        }
    }

    /// Build the WebGL2 wireframe scene batch for Tempest.
    pub fn build_scene(&self, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
        batch.clear(aspect);
        let proj = Mat4::perspective(56.0_f32.to_radians(), aspect, NEAR_PLANE, 60.0);
        let view = Mat4::from_basis(
            Vec3::new(0.0, 0.0, 2.3),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
        );
        let vp = proj.mmul(view);

        self.draw_web(&vp, pal, batch);
        self.draw_player_claw(&vp, pal, batch);
        self.draw_enemies_and_shots(&vp, pal, batch);

        // HUD: score, level, lives, superzapper ready bar.
        batch.push_hud_number([-0.88, 0.78, 0.026, 0.055], self.score, pal.accent, 0.95);
        batch.push_hud_number([0.76, 0.78, 0.024, 0.05], self.level, pal.blue, 0.95);
        for l in 0..self.lives {
            let lx = -0.88 + f32::from(l) * 0.06;
            batch.push_hud_line(lx, -0.86, lx + 0.02, -0.81, pal.accent, 0.9);
            batch.push_hud_line(lx + 0.02, -0.81, lx + 0.04, -0.86, pal.accent, 0.9);
        }
        let zap_col = if self.superzapper_uses == 0 {
            pal.green
        } else {
            pal.grid
        };
        batch.push_hud_rect(0.72, -0.86, 0.16, 0.04, zap_col, 0.95);
        if self.game_over {
            batch.push_hud_rect(-0.32, -0.10, 0.64, 0.20, pal.coral, 0.95);
        }
    }

    #[must_use]
    pub fn invariant_readout(&self) -> String {
        format!(
            "Z_16 OK lane={} z_range=[0,1] zap={}/1 hits={}",
            self.player_lane, self.superzapper_uses, self.swept_hits
        )
    }

    #[must_use]
    pub fn metric_readout(&self) -> String {
        format!(
            "score={} hi={} lvl={} lives={}",
            self.score, self.high_score, self.level, self.lives
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cyclic_z16_and_swept_interval_invariants_hold() {
        assert_eq!(cyclic_step(0, -1), 15);
        assert_eq!(cyclic_step(15, 1), 0);
        assert_eq!(cyclic_delta(15, 1), 2);
        assert_eq!(cyclic_delta(1, 15), -2);
        assert!(swept_lane_hit(0.2, 0.6, 0.5, 0.4));
        assert!(swept_lane_hit(0.4, 0.5, 0.5, 0.5));
        assert!(!swept_lane_hit(0.1, 0.3, 0.6, 0.5));
    }

    #[test]
    fn superzapper_capped_at_one_per_level_and_gameplay_runs() {
        let mut sim = TempestSim::new(8102);
        assert!(sim.trigger_superzapper());
        assert_eq!(sim.superzapper_uses, 1);
        assert!(!sim.trigger_superzapper());
        assert_eq!(sim.superzapper_uses, 1);

        // Attract mode plays across levels while respecting invariants.
        let mut batch = SceneBatch::new();
        let pal = Palette::default();
        for _ in 0..900 {
            sim.step(1.0 / 60.0, TempestInput::default());
            assert!(sim.player_lane < N_LANES);
            assert!(sim.superzapper_uses <= 1);
            assert!(sim.max_superzapper_seen <= 1);
            for e in sim.enemies() {
                assert!(e.lane < N_LANES);
                assert!((0.0..=1.0).contains(&e.z));
            }
            for s in sim.shots() {
                assert!(s.lane < N_LANES);
                assert!((0.0..=1.0).contains(&s.z));
            }
        }
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        assert_ne!(batch.lines, [] as [f32; 0]);
        assert!(sim.invariant_readout().is_ascii());
        assert_ne!(sim.metric_readout(), "");

        // Human mode, breach, game over & replay.
        sim.human_mode = true;
        sim.reset();
        assert_eq!(sim.steps, 0);
        sim.step(
            0.05,
            TempestInput {
                step_dir: 1,
                hold_dir: 0,
                fire: true,
                superzapper: true,
                replay: false,
            },
        );
        assert_eq!(sim.superzapper_uses, 1);
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);

        sim.enemies.push(TempestEnemy {
            lane: sim.player_lane,
            z: 0.005,
            prev_z: 0.01,
            speed: 1.0,
            kind: 1,
            flip_cd: 0.0,
            phase: 0.0,
        });
        sim.lives = 2;
        sim.step(0.05, TempestInput::default());
        assert!(!sim.game_over);
        sim.enemies.push(TempestEnemy {
            lane: sim.player_lane,
            z: 0.005,
            prev_z: 0.01,
            speed: 1.0,
            kind: 1,
            flip_cd: 0.0,
            phase: 0.0,
        });
        sim.lives = 1;
        sim.step(0.05, TempestInput::default());
        assert!(sim.game_over);
        sim.step(0.05, TempestInput::default());
        assert!(sim.game_over);
        sim.step(
            0.05,
            TempestInput {
                replay: true,
                ..TempestInput::default()
            },
        );
        assert!(!sim.game_over);
    }

    #[test]
    fn tempest_flipper_ai_zapper_and_auto_reset() {
        let mut sim = TempestSim::new(8102);
        let mut batch = SceneBatch::new();
        let pal = Palette::default();
        sim.human_mode = false;
        // Exercise AI superzapper danger, flipper lane flips (both dirs), and HUD states.
        for lvl in 1..=4 {
            let _ = tube_vertex(0, 0.5, lvl);
        }
        sim.human_mode = true;
        sim.reset();
        sim.level = 4;
        sim.enemies.clear();
        sim.enemies.push(TempestEnemy {
            lane: cyclic_step(sim.player_lane, 4),
            z: 0.7,
            prev_z: 0.72,
            speed: 0.05,
            kind: 1,
            flip_cd: 0.0,
            phase: 0.0,
        });
        for _ in 0..16 {
            sim.enemies[0].flip_cd = 0.0;
            sim.step(0.02, TempestInput::default());
        }
        sim.human_mode = false;
        sim.enemies.push(TempestEnemy {
            lane: sim.player_lane,
            z: 0.08,
            prev_z: 0.10,
            speed: 0.05,
            kind: 0,
            flip_cd: 1.0,
            phase: 0.0,
        });
        sim.superzapper_uses = 0;
        sim.step(0.02, TempestInput::default());
        assert_eq!(sim.superzapper_uses, 1);
        sim.game_over = true;
        sim.build_scene(&pal, 16.0 / 9.0, &mut batch);
        sim.step(0.05, TempestInput::default());
        assert!(sim.game_over);
        sim.end_timer = 1.98;
        sim.step(0.05, TempestInput::default());
        assert!(!sim.game_over);
        sim.step(-1.0, TempestInput::default());
    }
}

#[cfg(test)]
mod g4_resolve_collisions_tests {
    use super::*;

    fn setup_with(shot: TempestShot, enemy: TempestEnemy) -> TempestSim {
        let mut sim = TempestSim::new(1);
        sim.enemies.clear();
        sim.shots.clear();
        sim.shots.push(shot);
        sim.enemies.push(enemy);
        sim
    }

    fn shot_at(lane: u8, z: f32, prev_z: f32) -> TempestShot {
        TempestShot { lane, z, prev_z }
    }

    fn enemy_at(lane: u8, z: f32, prev_z: f32, kind: u8) -> TempestEnemy {
        TempestEnemy {
            lane,
            z,
            prev_z,
            speed: 0.2,
            kind,
            flip_cd: 1.5,
            phase: 0.0,
        }
    }

    #[test]
    fn g4_kind1_swept_hit_scores_250_and_removes_both() {
        let mut sim = setup_with(shot_at(4, 0.5, 0.4), enemy_at(4, 0.45, 0.6, 1));
        sim.resolve_collisions();
        assert_eq!(sim.score, 250, "kind 1 swept hit must score 250");
        assert_eq!(sim.high_score, 250, "high score must follow the 250 score");
        assert_eq!(sim.swept_hits, 1, "one swept hit must be counted");
        assert!(sim.shots.is_empty(), "a hit shot must be removed");
        assert!(sim.enemies.is_empty(), "a hit enemy must be removed");
    }

    #[test]
    fn g4_kind0_swept_hit_scores_150() {
        let mut sim = setup_with(shot_at(4, 0.5, 0.4), enemy_at(4, 0.45, 0.6, 0));
        sim.resolve_collisions();
        assert_eq!(sim.score, 150, "kind 0 swept hit must score 150");
        assert_eq!(sim.high_score, 150, "high score must follow the 150 score");
        assert_eq!(sim.swept_hits, 1, "one swept hit must be counted");
        assert!(sim.shots.is_empty(), "a hit shot must be removed");
        assert!(sim.enemies.is_empty(), "a hit enemy must be removed");
    }

    #[test]
    fn g4_lane_miss_scores_nothing_and_keeps_shot_and_enemy() {
        let mut sim = setup_with(shot_at(5, 0.5, 0.4), enemy_at(4, 0.45, 0.6, 1));
        sim.resolve_collisions();
        assert_eq!(sim.score, 0, "a lane miss must score nothing");
        assert_eq!(sim.swept_hits, 0, "a lane miss must not count a swept hit");
        assert_eq!(sim.shots.len(), 1, "a missed shot below z 1.0 must survive");
        assert_eq!(sim.enemies.len(), 1, "enemy on another lane must survive");
    }

    #[test]
    fn g4_score_and_swept_hits_accumulate_across_hits() {
        let mut sim = TempestSim::new(1);
        sim.enemies.clear();
        sim.shots.clear();
        sim.score = 100;
        sim.swept_hits = 3;
        sim.shots.push(shot_at(4, 0.5, 0.4));
        sim.shots.push(shot_at(9, 0.5, 0.4));
        sim.enemies.push(enemy_at(4, 0.45, 0.6, 1));
        sim.enemies.push(enemy_at(9, 0.45, 0.6, 0));
        sim.resolve_collisions();
        assert_eq!(sim.score, 500, "100 + 250 + 150 must accumulate to 500");
        assert_eq!(sim.swept_hits, 5, "3 prior hits plus 2 new must give 5");
        assert_eq!(sim.high_score, 500, "high score must track the new score");
    }

    #[test]
    fn g4_high_score_keeps_the_larger_earlier_best() {
        let mut sim = setup_with(shot_at(4, 0.5, 0.4), enemy_at(4, 0.45, 0.6, 0));
        sim.high_score = 900;
        sim.resolve_collisions();
        assert_eq!(sim.score, 150, "kind 0 hit must score 150");
        assert_eq!(sim.high_score, 900, "high score must keep the 900 best");
    }

    #[test]
    fn g4_shot_below_one_survives_and_at_or_past_one_is_removed() {
        let mut sim = TempestSim::new(1);
        sim.enemies.clear();
        sim.shots.clear();
        sim.shots.push(shot_at(2, 0.99, 0.98));
        sim.shots.push(shot_at(3, 1.0, 0.99));
        sim.shots.push(shot_at(5, 1.5, 1.2));
        sim.resolve_collisions();
        assert_eq!(sim.shots.len(), 1, "only the shot below z 1.0 must survive");
        assert_eq!(sim.shots[0].lane, 2, "the survivor must be the lane 2 shot");
    }

    #[test]
    fn g4_one_shot_hits_only_the_first_enemy_on_its_lane() {
        let mut sim = setup_with(shot_at(4, 0.5, 0.4), enemy_at(4, 0.45, 0.6, 1));
        sim.enemies.push(enemy_at(4, 0.45, 0.6, 0));
        sim.resolve_collisions();
        assert_eq!(sim.score, 250, "shot must hit only the first enemy (250)");
        assert_eq!(sim.swept_hits, 1, "one shot must count one swept hit");
        assert_eq!(
            sim.enemies.len(),
            1,
            "the second same-lane enemy must survive"
        );
        assert!(sim.shots.is_empty(), "the shot is consumed by its hit");
    }

    #[test]
    fn g4_swept_interval_touching_boundary_is_a_hit() {
        assert!(
            swept_lane_hit(0.4, 0.5, 0.4, 0.2),
            "touching at 0.4 must hit"
        );
        assert!(!swept_lane_hit(0.5, 0.6, 0.4, 0.2), "a gap above must miss");
    }

    #[test]
    fn g4_swept_lane_hit_normalises_reversed_arguments() {
        assert!(
            swept_lane_hit(0.5, 0.4, 0.45, 0.6),
            "reversed shot must hit"
        );
        assert!(
            swept_lane_hit(0.5, 0.4, 0.6, 0.45),
            "both reversed must hit"
        );
        assert!(
            !swept_lane_hit(0.6, 0.5, 0.2, 0.1),
            "reversed gap must miss"
        );
    }
}

#[cfg(test)]
mod tube_geometry_pin_tests {
    use super::*;

    const TOL: f32 = 1e-4;

    fn near(got: f32, want: f32) {
        assert!((got - want).abs() <= TOL, "got {got}, want {want}");
    }

    fn near_vec(p: Vec3, x: f32, y: f32, z: f32) {
        near(p.x, x);
        near(p.y, y);
        near(p.z, z);
    }

    #[test]
    fn level1_vertex_at_rim_and_pit_depths() {
        // Level 1: mod_r = 1, rim_r = 2.15, pit_r = 0.48, world_z = -2.2 - 13.5 z.
        near_vec(tube_vertex(0, 0.0, 1), 2.15, 0.0, -2.2);
        near_vec(tube_vertex(0, 1.0, 1), 0.48, 0.0, -15.7);
        // Vertex 4 is at 90 degrees: x 0, y +2.15 (pins the sin sign).
        near_vec(tube_vertex(4, 0.0, 1), 0.0, 2.15, -2.2);
    }

    #[test]
    fn level1_depth_above_one_clamps_to_depth_one() {
        let pit = tube_vertex(0, 1.0, 1);
        let over = tube_vertex(0, 2.0, 1);
        near_vec(over, pit.x, pit.y, pit.z);
        near_vec(over, 0.48, 0.0, -15.7);
    }

    #[test]
    fn level2_radius_is_modulated_by_four_fold_cosine() {
        // Level 2: mod_r = 1 + 0.18 cos(4 ang). At v 0, cos = 1 so mod_r = 1.18.
        near_vec(tube_vertex(0, 0.0, 2), 2.537, 0.0, -2.2);
        near_vec(tube_vertex(0, 1.0, 2), 0.5664, 0.0, -15.7);
        // At v 2, 4 ang = pi so mod_r = 0.82, rim_r = 1.763 at 45 degrees.
        near_vec(tube_vertex(2, 0.0, 2), 1.246_629, 1.246_629, -2.2);
    }

    #[test]
    fn lane_center_is_midpoint_of_adjacent_vertices() {
        for (lane, z, lvl) in [(3u8, 0.5f32, 2u32), (15, 0.0, 1)] {
            let a = tube_vertex(lane, z, lvl);
            let b = tube_vertex(cyclic_step(lane, 1), z, lvl);
            let c = lane_center(lane, z, lvl);
            near_vec(c, a.x.midpoint(b.x), a.y.midpoint(b.y), a.z.midpoint(b.z));
        }
    }

    #[test]
    fn lane_center_hand_value_at_pit_depth() {
        // Lane 0 at z 1, level 1: vertices 0 and 1 are (0.48, 0, -15.7) and
        // (0.48 cos(pi/8), 0.48 sin(pi/8), -15.7); their midpoint is below.
        near_vec(lane_center(0, 1.0, 1), 0.461_731, 0.091_844, -15.7);
    }
}

#[cfg(test)]
mod compute_ai_input_pin_tests {
    use super::*;

    fn foe(lane: u8, z: f32) -> TempestEnemy {
        TempestEnemy {
            lane,
            z,
            prev_z: z,
            speed: 0.2,
            kind: 0,
            flip_cd: 1.5,
            phase: 0.0,
        }
    }

    fn ai_sim(player_lane: u8, foes: Vec<TempestEnemy>) -> TempestSim {
        let mut sim = TempestSim::new(1);
        sim.enemies.clear();
        sim.player_lane = player_lane;
        sim.superzapper_uses = 0;
        sim.enemies.extend(foes);
        sim
    }

    #[test]
    fn no_enemies_gives_idle_input() {
        let input = ai_sim(4, Vec::new()).compute_ai_input();
        assert_eq!(input.hold_dir, 0);
        assert!(!input.fire);
        assert!(!input.superzapper);
    }

    #[test]
    fn two_lanes_away_holds_toward_enemy_without_firing() {
        let input = ai_sim(4, vec![foe(6, 0.5)]).compute_ai_input();
        assert_eq!(input.hold_dir, 1, "lane 6 from lane 4 is +2, so hold +1");
        assert!(!input.fire, "two lanes away must not fire");
        assert!(!input.superzapper, "z 0.5 is far from the 0.12 line");
    }

    #[test]
    fn fire_gate_includes_one_lane_both_directions() {
        let right = ai_sim(4, vec![foe(5, 0.5)]).compute_ai_input();
        assert!(right.fire, "one lane right must fire");
        assert_eq!(right.hold_dir, 1);
        let left = ai_sim(4, vec![foe(3, 0.5)]).compute_ai_input();
        assert!(left.fire, "one lane left must fire");
        assert_eq!(left.hold_dir, -1, "lane 3 from lane 4 is -1, so hold -1");
    }

    #[test]
    fn aligned_enemy_just_inside_danger_line_fires_and_zaps() {
        // 0.115 is 4.2 percent below the 0.12 line.
        let input = ai_sim(4, vec![foe(4, 0.115)]).compute_ai_input();
        assert!(input.fire);
        assert!(input.superzapper);
        assert_eq!(input.hold_dir, 0);
    }

    #[test]
    fn danger_line_is_strict_and_just_above_does_not_zap() {
        // 0.125 is 4.2 percent above the line; exactly 0.12 must not zap either.
        let above = ai_sim(4, vec![foe(4, 0.125)]).compute_ai_input();
        assert!(!above.superzapper, "z 0.125 must not trigger the zapper");
        let at_line = ai_sim(4, vec![foe(4, 0.12)]).compute_ai_input();
        assert!(!at_line.superzapper, "z exactly 0.12 must not trigger");
    }

    #[test]
    fn spent_superzapper_blocks_the_zap_trigger() {
        let mut sim = ai_sim(4, vec![foe(4, 0.115)]);
        sim.superzapper_uses = 1;
        assert!(!sim.compute_ai_input().superzapper);
    }

    #[test]
    fn lowest_z_enemy_is_the_target() {
        // Lane 7 (+3) is the lowest-z foe; lane 2 (-2) is listed first and higher.
        let input = ai_sim(4, vec![foe(2, 0.8), foe(7, 0.3)]).compute_ai_input();
        assert_eq!(input.hold_dir, 1, "target must be the z 0.3 enemy");
        assert!(!input.fire);
    }

    #[test]
    fn wrap_around_offset_holds_negative() {
        // From lane 1 to lane 15 the shortest cyclic offset is -2, so hold -1.
        let input = ai_sim(1, vec![foe(15, 0.5)]).compute_ai_input();
        assert_eq!(input.hold_dir, -1);
        assert!(!input.fire);
    }
}

#[cfg(test)]
mod apply_controls_pin_tests {
    use super::*;

    fn near(got: f32, want: f32) {
        assert!((got - want).abs() <= 1e-4, "got {got}, want {want}");
    }

    fn sim_at(lane: u8) -> TempestSim {
        let mut sim = TempestSim::new(1);
        sim.player_lane = lane;
        sim
    }

    fn ctrl(step_dir: i8, hold_dir: i8, fire: bool, zap: bool) -> TempestInput {
        TempestInput {
            step_dir,
            hold_dir,
            fire,
            superzapper: zap,
            replay: false,
        }
    }

    #[test]
    fn no_input_leaves_state_unchanged() {
        let mut sim = sim_at(4);
        sim.apply_controls(0.0, TempestInput::default());
        assert_eq!(sim.player_lane, 4);
        assert_eq!((sim.score, sim.superzapper_uses), (0, 0));
        assert!(sim.shots.is_empty());
        assert_eq!((sim.step_cd, sim.fire_cd), (0.0, 0.0));
    }

    #[test]
    fn step_moves_one_lane_each_way_and_wraps() {
        let mut sim = sim_at(4);
        sim.apply_controls(0.0, ctrl(1, 0, false, false));
        near(sim.step_cd, 0.11);
        assert_eq!(sim.player_lane, 5);
        sim.player_lane = 15;
        sim.apply_controls(0.0, ctrl(1, 0, false, false));
        assert_eq!(sim.player_lane, 0, "15 steps right to 0");
        sim.apply_controls(0.0, ctrl(-1, 0, false, false));
        assert_eq!(sim.player_lane, 15, "0 steps left to 15");
    }

    #[test]
    fn step_ignores_cooldown_beats_hold_and_fires_from_new_lane() {
        let mut sim = sim_at(4);
        sim.step_cd = 0.05;
        sim.apply_controls(0.0, ctrl(5, -1, true, false));
        assert_eq!(
            sim.player_lane, 5,
            "step_dir 5 moves one lane, hold ignored"
        );
        near(sim.step_cd, 0.11);
        assert_eq!(sim.shots[0].lane, 5, "shot spawns on the new lane");
    }

    #[test]
    fn hold_positive_direction_moves_right() {
        let mut sim = sim_at(4);
        sim.apply_controls(0.0, ctrl(0, 1, false, false));
        assert_eq!(sim.player_lane, 5, "hold +1 moves right");
        near(sim.step_cd, 0.095);
    }

    #[test]
    fn hold_moves_only_when_cooldown_is_zero_or_below() {
        let mut sim = sim_at(4);
        sim.apply_controls(0.0, ctrl(0, -1, false, false));
        assert_eq!(sim.player_lane, 3);
        near(sim.step_cd, 0.095);
        sim.step_cd = 0.001;
        sim.apply_controls(0.0, ctrl(0, -1, false, false));
        assert_eq!(sim.player_lane, 3, "0.001 blocks the hold");
        sim.step_cd = 0.05;
        sim.apply_controls(0.05, ctrl(0, -1, false, false));
        assert_eq!(sim.player_lane, 2, "0.05 minus 0.05 is exactly 0, moves");
    }

    #[test]
    fn superzapper_clears_field_once_and_not_in_game_over() {
        let mut sim = sim_at(4);
        sim.apply_controls(0.0, ctrl(0, 0, false, true));
        assert_eq!((sim.superzapper_uses, sim.score), (1, 300));
        assert!(sim.enemies.is_empty());
        sim.spawn_enemy();
        sim.apply_controls(0.0, ctrl(0, 0, false, true));
        assert_eq!(sim.enemies.len(), 1, "spent zapper refused");
        sim.superzapper_uses = 0;
        sim.game_over = true;
        sim.apply_controls(0.0, ctrl(0, 0, false, true));
        assert_eq!(sim.superzapper_uses, 0, "no zap in game over");
    }

    #[test]
    fn fire_spawns_shot_and_waits_out_cooldown() {
        let mut sim = sim_at(4);
        sim.apply_controls(0.0, ctrl(0, 0, true, false));
        assert_eq!(sim.shots.len(), 1);
        assert_eq!((sim.shots[0].lane, sim.shots[0].z), (4, 0.0));
        near(sim.fire_cd, 0.13);
        sim.apply_controls(0.12, ctrl(0, 0, true, false));
        assert_eq!(sim.shots.len(), 1, "0.13 minus 0.12 is 0.01, blocked");
        sim.apply_controls(0.13, ctrl(0, 0, true, false));
        assert_eq!(sim.shots.len(), 2, "cooldown ran out");
    }

    #[test]
    fn fire_is_refused_at_eight_shots() {
        let mut sim = sim_at(4);
        sim.shots = vec![
            TempestShot {
                lane: 0,
                z: 0.5,
                prev_z: 0.5
            };
            7
        ];
        sim.apply_controls(0.0, ctrl(0, 0, true, false));
        assert_eq!(sim.shots.len(), 8, "seven existing, the eighth fires");
        sim.apply_controls(0.2, ctrl(0, 0, true, false));
        assert_eq!(sim.shots.len(), 8, "ninth refused");
    }
}

#[cfg(test)]
mod ticket_485_lane_miss_identity_tests {
    use super::*;

    fn near(got: f32, want: f32) {
        assert!((got - want).abs() <= 1e-6, "got {got}, want {want}");
    }

    #[test]
    fn lane_miss_keeps_survivor_values_and_high_score() {
        // Shot on lane 5 (z 0.5, prev 0.4), enemy on lane 4 (z 0.45, prev 0.6).
        // Lanes differ, so no hit: high score stays 0, both values are untouched.
        let mut sim = TempestSim::new(1);
        sim.enemies.clear();
        sim.shots.clear();
        sim.shots.push(TempestShot {
            lane: 5,
            z: 0.5,
            prev_z: 0.4,
        });
        sim.enemies.push(TempestEnemy {
            lane: 4,
            z: 0.45,
            prev_z: 0.6,
            speed: 0.2,
            kind: 1,
            flip_cd: 1.5,
            phase: 0.0,
        });
        sim.resolve_collisions();
        assert_eq!(
            sim.high_score, 0,
            "a lane miss must not raise the high score"
        );
        assert_eq!(sim.shots[0].lane, 5, "surviving shot keeps lane 5");
        near(sim.shots[0].z, 0.5);
        near(sim.shots[0].prev_z, 0.4);
        assert_eq!(sim.enemies[0].lane, 4, "surviving enemy keeps lane 4");
        near(sim.enemies[0].z, 0.45);
        near(sim.enemies[0].prev_z, 0.6);
    }
}

#[cfg(test)]
mod ticket_497_ai_target_tests {
    use super::*;

    fn foe(lane: u8, z: f32) -> TempestEnemy {
        TempestEnemy {
            lane,
            z,
            prev_z: z,
            speed: 0.2,
            kind: 0,
            flip_cd: 1.5,
            phase: 0.0,
        }
    }

    fn ai_at_lane_4(foes: Vec<TempestEnemy>) -> TempestInput {
        let mut sim = TempestSim::new(1);
        sim.enemies.clear();
        sim.player_lane = 4;
        sim.superzapper_uses = 0;
        sim.enemies.extend(foes);
        sim.compute_ai_input()
    }

    #[test]
    fn lowest_z_foe_one_lane_left_holds_left_and_fires() {
        // Target is lane 3 at z 0.3 (lowest z); the lane 6 foe at z 0.5 is ignored.
        // Lane 3 minus lane 4 is -1: hold -1 and fire. z 0.3 is far above 0.12.
        let input = ai_at_lane_4(vec![foe(6, 0.5), foe(3, 0.3)]);
        assert_eq!(input.hold_dir, -1, "target lane 3 is -1 from lane 4");
        assert!(input.fire, "one lane left must fire");
        assert!(!input.superzapper, "z 0.3 must not trigger the zapper");
    }

    #[test]
    fn danger_comes_from_lowest_z_foe_across_the_wrap() {
        // Lane 13 is 9 steps right of lane 4, so cyclic_delta wraps it to -7.
        // It is also the lowest-z foe (z 0.10 < 0.12), so the zapper fires.
        let input = ai_at_lane_4(vec![foe(4, 0.9), foe(13, 0.10)]);
        assert_eq!(input.hold_dir, -1, "lane 13 wraps to -7 from lane 4");
        assert!(!input.fire, "seven lanes away must not fire");
        assert!(input.superzapper, "lowest-z foe at z 0.10 must zap");
    }
}

#[cfg(test)]
mod ticket_515_tube_lane_wrap_tests {
    use super::*;

    const TOL: f32 = 1e-4;

    fn near(got: f32, want: f32) {
        assert!((got - want).abs() <= TOL, "got {got}, want {want}");
    }

    fn near_vec(p: Vec3, x: f32, y: f32, z: f32) {
        near(p.x, x);
        near(p.y, y);
        near(p.z, z);
    }

    #[test]
    fn last_vertex_15_wraps_into_lane_center_with_vertex_0() {
        // Level 1, z 0: vertex 15 sits at 337.5 degrees, radius 2.15.
        near_vec(tube_vertex(15, 0.0, 1), 1.986_341, -0.822_769, -2.2);
        // lane_center(15) is the midpoint of vertex 15 and vertex 0 at (2.15, 0).
        near_vec(lane_center(15, 0.0, 1), 2.068_171, -0.411_385, -2.2);
    }

    #[test]
    fn mid_depth_radius_is_halfway_to_pit() {
        // Level 1, z 0.5: r = 2.15 + (0.48 - 2.15) * 0.5 = 1.315; world z = -2.2 - 6.75.
        near_vec(tube_vertex(0, 0.5, 1), 1.315, 0.0, -8.95);
    }

    #[test]
    fn depth_below_zero_clamps_to_rim() {
        near_vec(tube_vertex(0, -0.5, 1), 2.15, 0.0, -2.2);
    }

    #[test]
    fn shape_kinds_cycle_with_level_modulo_four() {
        // Level 3 (4-fold, amplitude 0.28): vertex 4 is at 90 degrees; 4 ang = 360 gives mod_r 1.28, y 2.752.
        near_vec(tube_vertex(4, 0.0, 3), 0.0, 2.752, -2.2);
        // Level 4 (2-fold, amplitude 0.22): vertex 4 is at 90 degrees; 2 ang = 180 gives mod_r 0.78, y 1.677.
        near_vec(tube_vertex(4, 0.0, 4), 0.0, 1.677, -2.2);
        // Level 5 wraps to shape kind 0 (plain circle), same as level 1.
        near_vec(tube_vertex(0, 0.0, 5), 2.15, 0.0, -2.2);
    }
}

#[cfg(test)]
mod ticket_529_readout_pin_tests {
    use super::*;

    #[test]
    fn fresh_sim_readouts_pin_exact_strings() {
        // new() sets lane 4, lives 3, level 1, zero score, zero zaps and hits;
        // spawning enemies only consumes RNG and does not touch these fields.
        let sim = TempestSim::new(529);
        assert_eq!(
            sim.invariant_readout(),
            "Z_16 OK lane=4 z_range=[0,1] zap=0/1 hits=0"
        );
        assert_eq!(sim.metric_readout(), "score=0 hi=0 lvl=1 lives=3");
    }
}
