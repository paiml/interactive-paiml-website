//! Pure-Rust 3-phase Dracula Vanish FSM (`Contract 3`), bat swarm & movement loop.

use crate::ai::{AiNavigator, AiObs, InputState};
use crate::math3d::{push_fixed2, push_u32, wrap_pi, Xorshift64};
use crate::physics::{
    check_exclusion_invariants, push_out_of_circle, ray_hits_boss, resolve_player_and_boss,
    sample_relic_positions, ARENA_HALF, BAT_RADIUS, BOSS_RADIUS, MAX_RANGE, PILLARS, PILLAR_RADIUS,
    PLAYER_RADIUS, RELIC_PICKUP_RADIUS,
};

/// Fixed physics timestep (`1 / 60 s`).
pub const FIXED_DT: f32 = 1.0 / 60.0;

/// Player forward/backward movement speed (`9.0 u/s`).
pub const MOVE_SPEED: f32 = 9.0;

/// Player yaw turn speed (`4.0 rad/s`).
pub const TURN_SPEED: f32 = 4.0;

/// Sunlight Vanish Beam cooldown (`0.35 s`).
pub const BEAM_COOLDOWN: f32 = 0.35;

/// Post-hit player invulnerability (`1.5 s`).
pub const INVULN_DURATION: f32 = 1.5;

/// Attract Mode hold duration before auto-reset (`2.0 s`).
pub const AI_RESET_HOLD: f32 = 2.0;

/// Visual duration of fired beam flash (`0.22 s`).
pub const BEAM_FLASH_DURATION: f32 = 0.22;

/// Explicit 3-variant game FSM (`Contract 3`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameState {
    Playing,
    Vanished,
    GameOver,
}

/// Active shadow bat bolt flying through the gothic nave.
#[derive(Clone, Copy, Debug)]
pub struct ShadowBat {
    pub x: f32,
    pub z: f32,
    pub vx: f32,
    pub vz: f32,
}

/// Complete deterministic game simulation state.
pub struct DraculaGame {
    pub seed: u64,
    pub rng: Xorshift64,
    pub state: GameState,
    pub player_x: f32,
    pub player_z: f32,
    pub player_yaw: f32,
    pub boss_x: f32,
    pub boss_z: f32,
    pub boss_yaw: f32,
    pub boss_hp: u8,
    pub lives: u8,
    pub invuln_sec: f32,
    pub charge: u8,
    pub relics_collected: u8,
    pub relics_active: u8,
    pub relic_pos: [(f32, f32); 3],
    pub relic_alive: [bool; 3],
    pub beam_cooldown: f32,
    pub beam_flash_timer: f32,
    pub beam_hit_dist: f32,
    pub beam_hit_boss: bool,
    pub bats: Vec<ShadowBat>,
    pub bat_spawn_timer: f32,
    pub end_timer: f32,
    pub elapsed: f32,
    pub steps: u64,
    pub wins: u32,
    pub ai_mode: bool,
    pub ai_nav: AiNavigator,
    pub last_ray_residual: f32,
    pub invariants_ok: bool,
}

impl DraculaGame {
    /// Construct a fresh deterministic Dracula Vanish match with `seed` and `ai_mode`.
    #[must_use]
    pub fn new(seed: u64, ai_mode: bool) -> Self {
        let mut game = Self {
            seed,
            rng: Xorshift64::new(seed),
            state: GameState::Playing,
            player_x: 0.0,
            player_z: 9.0,
            player_yaw: 0.0,
            boss_x: 0.0,
            boss_z: -7.5,
            boss_yaw: std::f32::consts::PI,
            boss_hp: 3,
            lives: 3,
            invuln_sec: 0.0,
            charge: 0,
            relics_collected: 0,
            relics_active: 3,
            relic_pos: [(0.0, 0.0); 3],
            relic_alive: [true; 3],
            beam_cooldown: 0.0,
            beam_flash_timer: 0.0,
            beam_hit_dist: 0.0,
            beam_hit_boss: false,
            bats: Vec::with_capacity(6),
            bat_spawn_timer: 1.0,
            end_timer: 0.0,
            elapsed: 0.0,
            steps: 0,
            wins: 0,
            ai_mode,
            ai_nav: AiNavigator::default(),
            last_ray_residual: 0.0,
            invariants_ok: true,
        };
        game.spawn_relics();
        game
    }

    /// Reset match while preserving current `ai_mode` and `wins` counter.
    pub fn reset(&mut self) {
        self.rng = Xorshift64::new(self.seed);
        self.state = GameState::Playing;
        self.player_x = 0.0;
        self.player_z = 9.0;
        self.player_yaw = 0.0;
        self.boss_x = 0.0;
        self.boss_z = -7.5;
        self.boss_yaw = std::f32::consts::PI;
        self.boss_hp = 3;
        self.lives = 3;
        self.invuln_sec = 0.0;
        self.charge = 0;
        self.relics_collected = 0;
        self.relics_active = 3;
        self.beam_cooldown = 0.0;
        self.beam_flash_timer = 0.0;
        self.beam_hit_dist = 0.0;
        self.beam_hit_boss = false;
        self.bats.clear();
        self.bat_spawn_timer = 1.0;
        self.end_timer = 0.0;
        self.elapsed = 0.0;
        self.ai_nav.reset();
        self.last_ray_residual = 0.0;
        self.spawn_relics();
        self.invariants_ok = self.verify_contracts();
    }

    fn spawn_relics(&mut self) {
        self.relic_pos = sample_relic_positions(&mut self.rng);
        self.relic_alive = [true, true, true];
        self.relics_active = 3;
        self.relics_collected = 0;
    }

    /// Display boss phase clamped into `1..=3` (`(4 - boss_hp).min(3)`).
    #[must_use]
    pub fn display_phase(&self) -> u8 {
        (4_u8.saturating_sub(self.boss_hp)).clamp(1, 3)
    }

    /// Maximum active shadow bats allowed in the current boss phase (`1 -> 3 -> 5`).
    #[must_use]
    pub fn max_bats_for_phase(&self) -> usize {
        match self.display_phase() {
            1 => 1,
            2 => 3,
            _ => 5,
        }
    }

    /// Forward XZ unit vector of player camera.
    #[must_use]
    pub fn player_forward(&self) -> (f32, f32) {
        (self.player_yaw.sin(), -self.player_yaw.cos())
    }

    /// Current live Contract 2 reticle lock status.
    #[must_use]
    pub fn reticle_locked_on_boss(&self) -> bool {
        let (dx, dz) = self.player_forward();
        let (hit, _, _) = ray_hits_boss(
            self.player_x,
            self.player_z,
            dx,
            dz,
            self.boss_x,
            self.boss_z,
        );
        hit
    }

    /// Advance simulation by one fixed `FIXED_DT` step.
    pub fn step_fixed(&mut self, human: InputState) {
        self.steps += 1;
        self.elapsed += FIXED_DT;

        if self.state != GameState::Playing {
            self.end_timer += FIXED_DT;
            self.beam_flash_timer = (self.beam_flash_timer - FIXED_DT).max(0.0);
            if (self.ai_mode && self.end_timer >= AI_RESET_HOLD) || (!self.ai_mode && human.fire) {
                self.reset();
            }
            self.invariants_ok = self.verify_contracts();
            return;
        }

        let input = if self.ai_mode {
            let relics = [
                (
                    self.relic_pos[0].0,
                    self.relic_pos[0].1,
                    self.relic_alive[0],
                ),
                (
                    self.relic_pos[1].0,
                    self.relic_pos[1].1,
                    self.relic_alive[1],
                ),
                (
                    self.relic_pos[2].0,
                    self.relic_pos[2].1,
                    self.relic_alive[2],
                ),
            ];
            let bat_obs: Vec<(f32, f32, f32, f32)> =
                self.bats.iter().map(|b| (b.x, b.z, b.vx, b.vz)).collect();
            let obs = AiObs {
                px: self.player_x,
                pz: self.player_z,
                pyaw: self.player_yaw,
                bx: self.boss_x,
                bz: self.boss_z,
                charge: self.charge,
                beam_cooldown: self.beam_cooldown,
                relics: &relics,
                bats: &bat_obs,
            };
            self.ai_nav.step(&obs, FIXED_DT)
        } else {
            human
        };

        self.beam_cooldown = (self.beam_cooldown - FIXED_DT).max(0.0);
        self.beam_flash_timer = (self.beam_flash_timer - FIXED_DT).max(0.0);
        self.invuln_sec = (self.invuln_sec - FIXED_DT).max(0.0);

        self.apply_player_motion(input);
        self.apply_boss_motion();
        let (p_pos, b_pos) =
            resolve_player_and_boss((self.player_x, self.player_z), (self.boss_x, self.boss_z));
        self.player_x = p_pos.0;
        self.player_z = p_pos.1;
        self.boss_x = b_pos.0;
        self.boss_z = b_pos.1;

        self.collect_nearby_relics();

        // Contract 3: Resolve player beam input FIRST before bat damage on this tick.
        if self.resolve_beam_input(input.fire) {
            self.invariants_ok = self.verify_contracts();
            return;
        }

        self.update_bats();
        self.invariants_ok = self.verify_contracts();
    }

    fn apply_player_motion(&mut self, input: InputState) {
        self.player_yaw = wrap_pi(self.player_yaw + f32::from(input.turn) * TURN_SPEED * FIXED_DT);

        if input.thrust != 0 {
            let (fx, fz) = self.player_forward();
            let dist = f32::from(input.thrust) * MOVE_SPEED * FIXED_DT;
            self.player_x += fx * dist;
            self.player_z += fz * dist;
        }
    }

    fn apply_boss_motion(&mut self) {
        let phase = f32::from(self.display_phase());
        let speed = 2.6 + 0.55 * phase;
        let omega = 0.52 + 0.14 * phase;
        let goal_x = 7.8 * (self.elapsed * omega).sin();
        let goal_z = 7.8 * (self.elapsed * omega * 0.7 + 1.1).cos();
        let dx = goal_x - self.boss_x;
        let dz = goal_z - self.boss_z;
        let d = dx.hypot(dz);
        let scale = (speed * FIXED_DT).min(d) / d.max(1e-6);
        self.boss_x += dx * scale;
        self.boss_z += dz * scale;
        self.boss_yaw = (self.player_x - self.boss_x).atan2(-(self.player_z - self.boss_z));
    }

    fn collect_nearby_relics(&mut self) {
        let pickup = PLAYER_RADIUS + RELIC_PICKUP_RADIUS;
        for i in 0..3 {
            if self.relic_alive[i] && self.charge < 3 {
                let d = (self.player_x - self.relic_pos[i].0)
                    .hypot(self.player_z - self.relic_pos[i].1);
                if d <= pickup {
                    self.relic_alive[i] = false;
                    self.relics_active -= 1;
                    self.relics_collected += 1;
                    self.charge = self.relics_collected;
                }
            }
        }
    }

    /// Returns `true` iff Dracula just vanished on this tick (skipping bat damage).
    fn resolve_beam_input(&mut self, beam_fired: bool) -> bool {
        if !beam_fired || self.beam_cooldown > 0.0 {
            return false;
        }
        let (dx, dz) = self.player_forward();
        let (hits_boss, dist, t_boss) = ray_hits_boss(
            self.player_x,
            self.player_z,
            dx,
            dz,
            self.boss_x,
            self.boss_z,
        );
        if let Some(tb) = t_boss {
            let hx = self.player_x + dx * tb;
            let hz = self.player_z + dz * tb;
            self.last_ray_residual =
                ((hx - self.boss_x).hypot(hz - self.boss_z) - BOSS_RADIUS).abs();
        }
        self.beam_flash_timer = BEAM_FLASH_DURATION;
        self.beam_hit_dist = dist.min(MAX_RANGE);
        self.beam_hit_boss = hits_boss && self.charge == 3;
        self.beam_cooldown = BEAM_COOLDOWN;

        if self.state == GameState::Playing && self.charge == 3 && hits_boss {
            self.boss_hp -= 1;
            if self.boss_hp == 0 {
                self.state = GameState::Vanished;
                self.relic_alive = [false; 3];
                self.relics_active = 0;
                self.relics_collected = 0;
                self.charge = 0;
                self.bats.clear();
                self.end_timer = 0.0;
                self.wins += 1;
                return true;
            }
            self.charge = 0;
            self.spawn_relics();
            self.bats.clear();
            self.bat_spawn_timer = 0.9;
        }
        false
    }

    fn maybe_spawn_bat(&mut self) {
        self.bat_spawn_timer -= FIXED_DT;
        if self.bat_spawn_timer <= 0.0 && self.bats.len() < self.max_bats_for_phase() {
            self.spawn_bat();
            self.bat_spawn_timer = match self.display_phase() {
                1 => 2.2,
                2 => 1.5,
                _ => 1.1,
            };
        }
    }

    fn update_bats(&mut self) {
        self.maybe_spawn_bat();
        let mut i = 0;
        while i < self.bats.len() && self.state == GameState::Playing {
            i += usize::from(self.step_bat_at(i));
        }
    }

    fn step_bat_at(&mut self, idx: usize) -> bool {
        let mut b = self.bats[idx];
        b.x += b.vx * FIXED_DT;
        b.z += b.vz * FIXED_DT;

        let hit_wall = b.x.abs() >= ARENA_HALF - BAT_RADIUS || b.z.abs() >= ARENA_HALF - BAT_RADIUS;
        let hit_pillar = PILLARS
            .iter()
            .any(|&(cx, cz)| (b.x - cx).hypot(b.z - cz) <= PILLAR_RADIUS + BAT_RADIUS);
        if hit_wall || hit_pillar {
            self.bats.swap_remove(idx);
            return false;
        }
        let hit_player =
            (b.x - self.player_x).hypot(b.z - self.player_z) <= PLAYER_RADIUS + BAT_RADIUS;
        if hit_player {
            self.bats.swap_remove(idx);
            self.damage_player();
            return false;
        }
        self.bats[idx] = b;
        true
    }

    fn spawn_bat(&mut self) {
        let speed = 4.6 + 0.55 * f32::from(self.display_phase());
        let spread = self.rng.range_f32(-0.22, 0.22);
        let base_ang = (self.player_x - self.boss_x).atan2(-(self.player_z - self.boss_z)) + spread;
        let (dx, dz) = (base_ang.sin(), -base_ang.cos());
        let (sx, sz) = push_out_of_circle(
            self.boss_x + dx * (BOSS_RADIUS + BAT_RADIUS + 0.15),
            self.boss_z + dz * (BOSS_RADIUS + BAT_RADIUS + 0.15),
            self.boss_x,
            self.boss_z,
            BOSS_RADIUS + BAT_RADIUS + 0.15,
        );
        self.bats.push(ShadowBat {
            x: sx,
            z: sz,
            vx: dx * speed,
            vz: dz * speed,
        });
    }

    fn damage_player(&mut self) {
        if self.invuln_sec > 0.0 || self.state != GameState::Playing {
            return;
        }
        self.lives = self.lives.saturating_sub(1);
        self.invuln_sec = INVULN_DURATION;
        if self.lives == 0 {
            self.state = GameState::GameOver;
            self.bats.clear();
            self.end_timer = 0.0;
        }
    }

    fn playing_invariants_ok(&self) -> bool {
        self.relics_active + self.relics_collected == 3
            && self.charge == self.relics_collected
            && (1..=3).contains(&self.boss_hp)
    }

    fn state_invariants_ok(&self) -> bool {
        match self.state {
            GameState::Playing => self.playing_invariants_ok(),
            GameState::Vanished => self.boss_hp == 0 && self.relics_active == 0 && self.charge == 0,
            GameState::GameOver => self.lives == 0,
        }
    }

    /// Verify all Contracts 1 & 3 state invariants.
    #[must_use]
    pub fn verify_contracts(&self) -> bool {
        let geom_ok = check_exclusion_invariants(
            self.player_x,
            self.player_z,
            self.boss_x,
            self.boss_z,
            &self.relic_pos,
            &self.relic_alive,
        );
        geom_ok && self.state_invariants_ok() && self.last_ray_residual < 1e-5
    }

    /// Strictly ASCII invariant telemetry string (`[data-sim-invariant]`).
    #[must_use]
    pub fn invariant_readout(&self) -> String {
        let mut s = String::with_capacity(64);
        s.push_str(if self.invariants_ok { "OK" } else { "FAIL" });
        s.push_str(" relics=");
        push_u32(&mut s, u32::from(self.relics_active));
        s.push('+');
        push_u32(&mut s, u32::from(self.relics_collected));
        s.push_str("==3 res=");
        push_fixed2(&mut s, self.last_ray_residual * 1e5);
        s.push_str("e-5");
        s
    }

    /// Strictly ASCII metric telemetry string (`[data-sim-metric]`).
    #[must_use]
    pub fn metric_readout(&self) -> String {
        let mut s = String::with_capacity(64);
        match self.state {
            GameState::Playing => s.push_str("PLAY"),
            GameState::Vanished => s.push_str("VANISHED"),
            GameState::GameOver => s.push_str("GAMEOVER"),
        }
        s.push_str(" phase=");
        push_u32(&mut s, u32::from(self.display_phase()));
        s.push_str(" hp=");
        push_u32(&mut s, u32::from(self.boss_hp));
        s.push_str(" charge=");
        push_u32(&mut s, u32::from(self.charge));
        s.push_str("/3 lives=");
        push_u32(&mut s, u32::from(self.lives));
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attract_mode_seed_202691_vanishes_dracula_within_1500_frames() {
        let mut game = DraculaGame::new(202_691, true);
        assert!(game.metric_readout().contains("PLAY"));
        let mut vanished_frame = None;
        for frame in 1..=1500 {
            game.step_fixed(InputState::default());
            assert!(
                game.invariants_ok,
                "contract violated at frame {frame}: state={:?} hp={} charge={}",
                game.state, game.boss_hp, game.charge
            );
            if game.state == GameState::Vanished {
                vanished_frame = Some(frame);
                break;
            }
        }
        let frame = vanished_frame.expect("seed 202691 must reach Vanished within 1500 frames");
        assert!(frame <= 1500, "took {frame} frames (> 25.0 s)");
        assert_eq!(game.boss_hp, 0);
        assert!(game.lives >= 1, "lives dropped to {}", game.lives);
        assert_eq!(game.display_phase(), 3);
        assert!(game.metric_readout().contains("VANISHED"));
        assert!(game.invariant_readout().starts_with("OK"));

        // Continuous sunburst hold for 2.0s then auto-reset back to Playing.
        for _ in 0..125 {
            game.step_fixed(InputState::default());
        }
        assert_eq!(game.state, GameState::Playing);
        assert_eq!(game.boss_hp, 3);
    }

    #[test]
    fn miss_keeps_charge_at_3_and_human_hit_and_gameover_work() {
        let mut game = DraculaGame::new(202_691, false);
        game.charge = 3;
        game.relics_collected = 3;
        game.relics_active = 0;
        game.relic_alive = [false; 3];
        // Face completely away from Dracula (+Z vs -Z) and fire -> miss keeps charge == 3.
        game.player_yaw = std::f32::consts::PI;
        game.step_fixed(InputState {
            fire: true,
            ..InputState::default()
        });
        assert_eq!(game.charge, 3);
        assert_eq!(game.boss_hp, 3);
        assert!(game.beam_cooldown > 0.0);

        // Cooldown expires and player turns toward boss -> hits cleanly.
        game.beam_cooldown = 0.0;
        game.boss_x = 0.0;
        game.boss_z = -5.0;
        game.player_x = 0.0;
        game.player_z = 8.0;
        game.player_yaw = 0.0;
        assert!(game.reticle_locked_on_boss());
        game.step_fixed(InputState {
            fire: true,
            ..InputState::default()
        });
        assert_eq!(game.boss_hp, 2);
        assert_eq!(game.charge, 0);
        assert_eq!(game.relics_active, 3);

        // Phase 3 lethal hit vanishes boss immediately without taking bat damage on that tick.
        game.boss_hp = 1;
        game.charge = 3;
        game.relics_collected = 3;
        game.relics_active = 0;
        game.relic_alive = [false; 3];
        game.beam_cooldown = 0.0;
        game.boss_x = 0.0;
        game.boss_z = -5.0;
        game.player_x = 0.0;
        game.player_z = 8.0;
        game.player_yaw = 0.0;
        game.step_fixed(InputState {
            fire: true,
            ..InputState::default()
        });
        assert_eq!(game.state, GameState::Vanished);
        assert_eq!(game.boss_hp, 0);

        // Human replay via Space on Vanished resets cleanly.
        game.step_fixed(InputState {
            fire: true,
            ..InputState::default()
        });
        assert_eq!(game.state, GameState::Playing);

        // Walking backward & turning + bat impact leading to GameOver.
        game.step_fixed(InputState {
            thrust: -1,
            turn: -1,
            fire: false,
        });
        game.lives = 1;
        game.invuln_sec = 0.0;
        game.bats.push(ShadowBat {
            x: game.player_x,
            z: game.player_z,
            vx: 0.0,
            vz: 0.0,
        });
        game.step_fixed(InputState::default());
        assert_eq!(game.state, GameState::GameOver);
        assert_eq!(game.lives, 0);
        assert!(game.metric_readout().contains("GAMEOVER"));
        // Invulnerability and already-GameOver branch guard.
        game.damage_player();
        assert_eq!(game.lives, 0);
        game.invariants_ok = false;
        assert!(game.invariant_readout().starts_with("FAIL"));
    }
}
