//! Deterministic latched tangent-detour Attract Mode navigator (`FIXED_DT = 1/60`).

use crate::math3d::{clamp_f32, wrap_pi};
use crate::physics::{
    ray_hits_boss, segment_occluding_pillar, PILLARS, PILLAR_RADIUS, PLAYER_RADIUS,
};

/// Input commands produced either by human keyboard or the Attract Mode AI.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct InputState {
    /// Forward (`+1`), backward (`-1`), or idle (`0`).
    pub thrust: i8,
    /// Turn right (`+1`), turn left (`-1`), or straight (`0`).
    pub turn: i8,
    /// Fire Sunlight Vanish Beam (or replay on `Vanished`/`GameOver` in Human mode).
    pub fire: bool,
}

/// Snapshot passed to the pure-Rust AI navigator.
#[derive(Clone, Copy, Debug)]
pub struct AiObs<'a> {
    pub px: f32,
    pub pz: f32,
    pub pyaw: f32,
    pub bx: f32,
    pub bz: f32,
    pub charge: u8,
    pub beam_cooldown: f32,
    pub relics: &'a [(f32, f32, bool); 3],
    pub bats: &'a [(f32, f32, f32, f32)],
}

/// Latched tangent-detour state preventing pillar saddle oscillation.
#[derive(Clone, Copy, Debug, Default)]
pub struct AiNavigator {
    pub latched_pillar: Option<(usize, f32)>,
    pub detour_timer: f32,
}

impl AiNavigator {
    pub fn reset(&mut self) {
        self.latched_pillar = None;
        self.detour_timer = 0.0;
    }

    /// Compute deterministic AI controls for the current tick (`dt = 1.0 / 60.0`).
    pub fn step(&mut self, obs: &AiObs<'_>, dt: f32) -> InputState {
        let fx = obs.pyaw.sin();
        let fz = -obs.pyaw.cos();
        let (aim_hit, _, _) = ray_hits_boss(obs.px, obs.pz, fx, fz, obs.bx, obs.bz);
        if obs.charge == 3 && aim_hit {
            self.reset();
            return InputState {
                thrust: 0,
                turn: 0,
                fire: obs.beam_cooldown <= 0.0,
            };
        }

        let target = select_target(obs);
        let steer_goal = self.resolve_detour(obs.px, obs.pz, target, dt);
        let (ev_x, ev_z) = bat_evasion_bias(obs.px, obs.pz, obs.bats);

        let mut dir_x = steer_goal.0 - obs.px + ev_x;
        let mut dir_z = steer_goal.1 - obs.pz + ev_z;
        if dir_x.hypot(dir_z) < 1e-4 {
            dir_x = obs.bx - obs.px;
            dir_z = obs.bz - obs.pz;
        }

        let desired_yaw = dir_x.atan2(-dir_z);
        let err = wrap_pi(desired_yaw - obs.pyaw);
        let turn = i8::from(err > 0.03) - i8::from(err < -0.03);

        let boss_los_clear = obs.charge == 3
            && segment_occluding_pillar(obs.px, obs.pz, obs.bx, obs.bz, 0.0).is_none();
        let boss_dist = (obs.bx - obs.px).hypot(obs.bz - obs.pz);
        let hold_to_aim = boss_los_clear && boss_dist < 10.0 && err.abs() < 0.45;
        let thrust = i8::from(!hold_to_aim && err.abs() < 1.05);

        InputState {
            thrust,
            turn,
            fire: false,
        }
    }

    fn resolve_detour(&mut self, px: f32, pz: f32, target: (f32, f32), dt: f32) -> (f32, f32) {
        if let Some((idx, sign)) = self.latched_pillar {
            self.detour_timer = (self.detour_timer - dt).max(0.0);
            let wp = tangent_waypoint(px, pz, idx, sign);
            let reached = (wp.0 - px).hypot(wp.1 - pz) < 0.7;
            let (cx, cz) = PILLARS[idx];
            let passed = (cx - px) * (target.0 - px) + (cz - pz) * (target.1 - pz) <= 0.0;
            let clear = segment_occluding_pillar(px, pz, target.0, target.1, PLAYER_RADIUS * 0.9);
            if (clear.is_none() && passed) || self.detour_timer <= 0.0 || reached {
                self.latched_pillar = None;
            } else {
                return wp;
            }
        }

        if let Some(idx) = segment_occluding_pillar(px, pz, target.0, target.1, PLAYER_RADIUS * 0.9)
        {
            let sign = choose_tangent_sign(px, pz, target, idx);
            self.latched_pillar = Some((idx, sign));
            self.detour_timer = 0.75;
            return tangent_waypoint(px, pz, idx, sign);
        }
        target
    }
}

fn select_target(obs: &AiObs<'_>) -> (f32, f32) {
    if obs.charge < 3 {
        let mut best = (obs.bx, obs.bz);
        let mut best_d2 = f32::INFINITY;
        for &(rx, rz, active) in obs.relics {
            if active {
                let d2 = (rx - obs.px) * (rx - obs.px) + (rz - obs.pz) * (rz - obs.pz);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best = (rx, rz);
                }
            }
        }
        return best;
    }
    (obs.bx, obs.bz)
}

fn tangent_waypoint(px: f32, pz: f32, idx: usize, sign: f32) -> (f32, f32) {
    let (cx, cz) = PILLARS[idx];
    let vx = cx - px;
    let vz = cz - pz;
    let len = vx.hypot(vz).max(1e-4);
    let tx = (-vz / len) * sign;
    let tz = (vx / len) * sign;
    let offset = PILLAR_RADIUS + PLAYER_RADIUS + 0.7;
    (
        clamp_f32(cx + tx * offset, -10.4, 10.4),
        clamp_f32(cz + tz * offset, -10.4, 10.4),
    )
}

fn choose_tangent_sign(px: f32, pz: f32, target: (f32, f32), idx: usize) -> f32 {
    let w_pos = tangent_waypoint(px, pz, idx, 1.0);
    let w_neg = tangent_waypoint(px, pz, idx, -1.0);
    let cost = |w: (f32, f32)| -> f32 {
        (w.0 - px).hypot(w.1 - pz) + (target.0 - w.0).hypot(target.1 - w.1)
    };
    if cost(w_pos) <= cost(w_neg) {
        1.0
    } else {
        -1.0
    }
}

fn bat_evasion_bias(px: f32, pz: f32, bats: &[(f32, f32, f32, f32)]) -> (f32, f32) {
    let mut evade_x = 0.0_f32;
    let mut evade_z = 0.0_f32;
    for &(bx, bz, vx, vz) in bats {
        let rx = px - bx;
        let rz = pz - bz;
        let dist = rx.hypot(rz);
        if dist < 4.2 && (rx * vx + rz * vz) > 0.0 {
            let vlen = vx.hypot(vz).max(1e-4);
            let lat_x = -vz / vlen;
            let lat_z = vx / vlen;
            let side = if rx * lat_x + rz * lat_z >= 0.0 {
                1.0
            } else {
                -1.0
            };
            let weight = (4.2 - dist) * 0.65;
            evade_x += lat_x * side * weight;
            evade_z += lat_z * side * weight;
        }
    }
    (evade_x, evade_z)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tangent_detour_latches_without_oscillation_and_evades_bats() {
        let mut nav = AiNavigator::default();
        let relics = [(4.5, -8.5, true), (0.0, 0.0, false), (0.0, 0.0, false)];
        let bats = [(4.5, 6.0, 0.0, 4.0)];
        let obs = AiObs {
            px: 4.5,
            pz: 8.5,
            pyaw: 0.0,
            bx: -4.5,
            bz: -8.0,
            charge: 0,
            beam_cooldown: 0.0,
            relics: &relics,
            bats: &bats,
        };
        let input = nav.step(&obs, 1.0 / 60.0);
        assert!(nav.latched_pillar.is_some());
        assert!(input.turn != 0 || input.thrust != 0);

        // Next step remains latched while pillar still occludes.
        let _ = nav.step(&obs, 1.0 / 60.0);
        assert!(nav.latched_pillar.is_some());

        // Clear LOS releases latch cleanly.
        let obs_clear = AiObs {
            px: 0.0,
            pz: 8.5,
            pyaw: 0.0,
            bx: 0.0,
            bz: -8.0,
            charge: 3,
            beam_cooldown: 0.0,
            relics: &relics,
            bats: &[],
        };
        let shot = nav.step(&obs_clear, 1.0 / 60.0);
        assert!(shot.fire);
        assert!(nav.latched_pillar.is_none());

        // Charge == 3 with off-axis boss turns toward boss cleanly.
        let obs_turn = AiObs {
            px: 0.0,
            pz: 8.5,
            pyaw: std::f32::consts::FRAC_PI_2,
            bx: 0.0,
            bz: -8.0,
            charge: 3,
            beam_cooldown: 0.0,
            relics: &relics,
            bats: &[],
        };
        let turn_in = nav.step(&obs_turn, 1.0 / 60.0);
        assert_eq!(turn_in.turn, -1);
        assert!(!turn_in.fire);

        // Degenerate overlap with target falls back to boss heading cleanly.
        let obs_zero = AiObs {
            px: 4.5,
            pz: -8.5,
            pyaw: 0.0,
            bx: 0.0,
            bz: -8.0,
            charge: 0,
            beam_cooldown: 0.0,
            relics: &relics,
            bats: &[],
        };
        let _ = nav.step(&obs_zero, 1.0 / 60.0);
        assert!((choose_tangent_sign(4.5, 8.5, (4.5, -8.5), 3) - 1.0).abs() < 1e-6);
        let bias = bat_evasion_bias(0.0, 2.0, &[(0.0, 0.0, 0.0, 4.0), (-0.5, 0.0, 0.0, 4.0)]);
        assert!(bias.0.abs() > 0.0);
    }
}
