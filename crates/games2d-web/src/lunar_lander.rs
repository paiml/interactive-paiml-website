//! Lunar Lander (`game-lunar-lander-v1`): variable-mass RK2, Tsiolkovsky delta-v, coast energy, 4-axis soft landing.

use crate::common::{fmt_fixed1, fmt_sci1, GameStatus, InputState, Key, Rng, Trail};

pub const WORLD_W: f64 = 1000.0;
pub const WORLD_H: f64 = 562.5;
pub const GRAVITY: f64 = 12.0;
pub const DRY_MASS: f64 = 100.0;
pub const INIT_FUEL: f64 = 120.0;
pub const MAX_THRUST: f64 = 4200.0;
pub const V_EXHAUST: f64 = 420.0;
pub const LANDER_R: f64 = 12.0;
pub const ROT_SPEED: f64 = 2.4;
pub const VY_SAFE: f64 = 28.0;
pub const VX_SAFE: f64 = 18.0;
pub const THETA_SAFE: f64 = 0.25;

#[derive(Clone, Debug)]
pub struct LunarLanderGame {
    pub x: f64,
    pub y: f64,
    pub vx: f64,
    pub vy: f64,
    pub theta: f64,
    pub fuel: f64,
    pub throttle: f64,
    pub gravity: f64,
    pub pad_min: f64,
    pub pad_max: f64,
    pub pad_y: f64,
    pub terrain: [(f64, f64); 11],
    pub coast_e0: f64,
    pub coast_drift: f64,
    pub lives: u32,
    pub level: u32,
    pub score: u32,
    pub high_score: u32,
    pub status: GameStatus,
    pub steps: u64,
    pub trail: Trail<18>,
    rng: Rng,
}

impl LunarLanderGame {
    pub fn new(seed: u64) -> Self {
        let mut g = Self {
            x: 240.0,
            y: 440.0,
            vx: 28.0,
            vy: -10.0,
            theta: 0.0,
            fuel: INIT_FUEL,
            throttle: 0.0,
            gravity: GRAVITY,
            pad_min: 440.0,
            pad_max: 580.0,
            pad_y: 68.0,
            terrain: [(0.0, 0.0); 11],
            coast_e0: 0.0,
            coast_drift: 0.0,
            lives: 3,
            level: 1,
            score: 0,
            high_score: 0,
            status: GameStatus::Playing,
            steps: 0,
            trail: Trail::default(),
            rng: Rng::new(seed),
        };
        g.build_terrain();
        g.spawn_lander();
        g
    }

    pub fn reset(&mut self, seed: u64) {
        let hi = self.high_score;
        *self = Self::new(seed);
        self.high_score = hi;
    }

    fn build_terrain(&mut self) {
        let offset = self.rng.next_range(-110.0, 110.0);
        self.pad_min = (440.0 + offset).clamp(220.0, 620.0);
        self.pad_max = self.pad_min + 140.0;
        self.pad_y = 64.0 + self.rng.next_range(0.0, 26.0);
        let xs = [
            0.0,
            self.pad_min * 0.25,
            self.pad_min * 0.55,
            self.pad_min * 0.85,
            self.pad_min,
            self.pad_max,
            self.pad_max + (WORLD_W - self.pad_max) * 0.25,
            self.pad_max + (WORLD_W - self.pad_max) * 0.50,
            self.pad_max + (WORLD_W - self.pad_max) * 0.78,
            WORLD_W * 0.96,
            WORLD_W,
        ];
        for (i, &tx) in xs.iter().enumerate() {
            let ty = if i == 4 || i == 5 {
                self.pad_y
            } else {
                self.pad_y + self.rng.next_range(28.0, 155.0)
            };
            self.terrain[i] = (tx, ty);
        }
    }

    fn spawn_lander(&mut self) {
        let pad_mid = 0.5 * (self.pad_min + self.pad_max);
        let side = if pad_mid > WORLD_W * 0.5 { -1.0 } else { 1.0 };
        self.x = (pad_mid + side * 220.0).clamp(120.0, WORLD_W - 120.0);
        self.y = 445.0;
        self.vx = -side * 24.0;
        self.vy = -8.0;
        self.theta = 0.0;
        self.fuel = INIT_FUEL;
        self.throttle = 0.0;
        self.coast_e0 = self.specific_energy();
        self.coast_drift = 0.0;
        self.trail.clear();
    }

    pub fn mass(&self) -> f64 {
        DRY_MASS + self.fuel
    }

    pub fn specific_energy(&self) -> f64 {
        0.5 * (self.vx * self.vx + self.vy * self.vy) + self.gravity * self.y
    }

    pub fn terrain_y(&self, x: f64) -> f64 {
        let xc = x.clamp(0.0, WORLD_W);
        let seg = self
            .terrain
            .windows(2)
            .find(|w| xc <= w[1].0)
            .unwrap_or(&self.terrain[9..11]);
        let (x0, y0) = seg[0];
        let (x1, y1) = seg[1];
        let t = ((xc - x0) / (x1 - x0).max(1e-9)).clamp(0.0, 1.0);
        y0 + t * (y1 - y0)
    }

    pub fn is_safe_touchdown(&self) -> bool {
        self.x >= self.pad_min
            && self.x <= self.pad_max
            && self.vy.abs() <= VY_SAFE
            && self.vx.abs() <= VX_SAFE
            && self.theta.abs() <= THETA_SAFE
    }

    /// Integrate variable-mass RK2 midpoint step with split thrust/coast segments.
    pub fn integrate_step(&mut self, dt: f64, throttle_cmd: f64) {
        let u = if self.fuel > 0.0 {
            throttle_cmd.clamp(0.0, 1.0)
        } else {
            0.0
        };
        if u <= 0.0 {
            if self.throttle > 0.0 {
                self.coast_e0 = self.specific_energy();
            }
            self.throttle = 0.0;
            self.integrate_coast(dt);
            return;
        }
        self.throttle = u;
        let mass_rate = (u * MAX_THRUST) / V_EXHAUST;
        let burn_dt = (self.fuel / mass_rate).min(dt);
        self.integrate_thrust(burn_dt, u * MAX_THRUST, mass_rate);
        if burn_dt < dt - 1e-12 {
            self.throttle = 0.0;
            self.coast_e0 = self.specific_energy();
            self.integrate_coast(dt - burn_dt);
        }
    }

    fn integrate_thrust(&mut self, h: f64, thrust: f64, mass_rate: f64) {
        let (sx, cy) = (self.theta.sin(), self.theta.cos());
        let m0 = self.mass();
        let m_mid = (m0 - 0.5 * mass_rate * h).max(DRY_MASS);
        let ax1 = (thrust / m0) * sx;
        let ay1 = (thrust / m0) * cy - self.gravity;
        let ax2 = (thrust / m_mid) * sx;
        let ay2 = (thrust / m_mid) * cy - self.gravity;

        let vx_mid = self.vx + 0.5 * ax1 * h;
        let vy_mid = self.vy + 0.5 * ay1 * h;
        self.x += vx_mid * h;
        self.y += vy_mid * h;
        self.vx += ax2 * h;
        self.vy += ay2 * h;
        self.fuel = (self.fuel - mass_rate * h).max(0.0);
        self.coast_e0 = self.specific_energy();
        self.coast_drift = 0.0;
    }

    fn integrate_coast(&mut self, h: f64) {
        let vy_mid = self.vy - 0.5 * self.gravity * h;
        self.x += self.vx * h;
        self.y += vy_mid * h;
        self.vy -= self.gravity * h;
        self.coast_drift = (self.specific_energy() - self.coast_e0).abs();
    }

    fn ai_controls(&self) -> (f64, f64) {
        let pad_mid = 0.5 * (self.pad_min + self.pad_max);
        let alt = (self.y - LANDER_R - self.pad_y).max(0.0);
        let err_x = pad_mid - self.x;
        let desired_vx = if alt > 90.0 {
            (err_x * 0.45).clamp(-40.0, 40.0)
        } else {
            (err_x * 0.35).clamp(-14.0, 14.0)
        };
        let mut desired_theta = ((desired_vx - self.vx) * 0.032).clamp(-0.38, 0.38);
        if alt < 35.0 && err_x.abs() <= 35.0 {
            desired_theta = desired_theta.clamp(-0.14, 0.14);
        }
        let rot_dir = (desired_theta - self.theta).clamp(-1.0, 1.0);
        let env_vy = -((2.0 * 4.5 * alt).sqrt().clamp(11.0, 38.0));
        let desired_vy = if alt < 48.0 && (err_x.abs() > 35.0 || self.vx.abs() > 14.0) {
            1.0
        } else {
            env_vy
        };
        let throttle = if self.vy < desired_vy { 1.0 } else { 0.0 };
        (rot_dir, throttle)
    }

    pub fn step(&mut self, dt: f64, ai_mode: bool, input: InputState) {
        if self.status != GameStatus::Playing {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;

        let (rot_dir, throttle_cmd) = if ai_mode {
            self.ai_controls()
        } else {
            let r =
                f64::from(i8::from(input.is_held(Key::Right)) - i8::from(input.is_held(Key::Left)));
            let t = if input.is_held(Key::Up) { 1.0 } else { 0.0 };
            (r, t)
        };

        self.theta = (self.theta + rot_dir * ROT_SPEED * dt).clamp(-1.4, 1.4);
        self.integrate_step(dt, throttle_cmd);

        if self.x < LANDER_R {
            self.x = LANDER_R;
            self.vx = self.vx.abs() * 0.5;
            self.coast_e0 = self.specific_energy();
            self.coast_drift = 0.0;
        } else if self.x > WORLD_W - LANDER_R {
            self.x = WORLD_W - LANDER_R;
            self.vx = -self.vx.abs() * 0.5;
            self.coast_e0 = self.specific_energy();
            self.coast_drift = 0.0;
        }
        if self.y > WORLD_H - LANDER_R {
            self.y = WORLD_H - LANDER_R;
            self.vy = -self.vy.abs() * 0.3;
            self.coast_e0 = self.specific_energy();
            self.coast_drift = 0.0;
        }
        self.trail.push(self.x, self.y);

        let ground = self.terrain_y(self.x);
        if self.y - LANDER_R <= ground {
            self.y = ground + LANDER_R;
            if self.is_safe_touchdown() {
                self.score += 500 + (self.fuel * 5.0) as u32;
                self.high_score = self.high_score.max(self.score);
                if self.level >= 3 {
                    self.status = GameStatus::Victory;
                } else {
                    self.level += 1;
                    self.build_terrain();
                    self.spawn_lander();
                }
            } else {
                self.lives -= 1;
                if self.lives == 0 {
                    self.status = GameStatus::GameOver;
                } else {
                    self.spawn_lander();
                }
            }
        }
    }

    pub fn invariant_ok(&self) -> bool {
        self.fuel >= 0.0
            && (self.mass() - (DRY_MASS + self.fuel)).abs() < 1e-9
            && (self.throttle > 0.0 || self.coast_drift < 1e-7)
    }

    pub fn invariant_text(&self) -> String {
        let tag = if self.invariant_ok() { "OK" } else { "FAIL" };
        format!(
            "game-lander-v1 {tag} | m={} | dE={}",
            fmt_fixed1(self.mass()),
            fmt_sci1(self.coast_drift)
        )
    }

    pub fn metric_text(&self, ai_mode: bool) -> String {
        let mode = if ai_mode { "AI" } else { "HUMAN" };
        let fuel_int = self.fuel.round() as u32;
        format!(
            "SCORE {} | HIGH {} | FUEL {} | PAD {}/3 | {mode}",
            self.score, self.high_score, fuel_int, self.level
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tsiolkovsky_zero_g_and_ballistic_coast_energy_hold() {
        // 1. Zero-g Tsiolkovsky delta-v check
        let mut g = LunarLanderGame::new(8003);
        g.gravity = 0.0;
        g.vx = 0.0;
        g.vy = 0.0;
        g.theta = 0.0;
        let m0 = g.mass();
        for _ in 0..120 {
            g.integrate_step(1.0 / 60.0, 1.0);
        }
        let mf = g.mass();
        let dv_expected = V_EXHAUST * (m0 / mf).ln();
        let dv_actual = g.vx.hypot(g.vy);
        assert!(
            (dv_actual - dv_expected).abs() < 1e-3,
            "dv mismatch: actual={dv_actual} expected={dv_expected}"
        );

        // 2. Ballistic coast (throttle == 0) preserves specific energy
        let mut c = LunarLanderGame::new(8003);
        c.vx = 25.0;
        c.vy = 15.0;
        c.y = 350.0;
        c.coast_e0 = c.specific_energy();
        for _ in 0..600 {
            c.integrate_step(1.0 / 60.0, 0.0);
            assert!(c.coast_drift < 1e-8, "coast energy drift={}", c.coast_drift);
        }
    }

    #[test]
    fn four_axis_touchdown_rules_and_ai_attract_flight() {
        let mut g = LunarLanderGame::new(8003);
        let mid = 0.5 * (g.pad_min + g.pad_max);
        g.x = mid;
        g.vx = 0.0;
        g.vy = -10.0;
        g.theta = 0.0;
        assert!(g.is_safe_touchdown());

        // Reject each axis individually
        g.x = g.pad_min - 5.0;
        assert!(!g.is_safe_touchdown());
        g.x = mid;
        g.vy = -(VY_SAFE + 1.0);
        assert!(!g.is_safe_touchdown());
        g.vy = -10.0;
        g.vx = VX_SAFE + 1.0;
        assert!(!g.is_safe_touchdown());
        g.vx = 0.0;
        g.theta = THETA_SAFE + 0.05;
        assert!(!g.is_safe_touchdown());

        // Run AI attract mode to victory across 3 pads
        g.reset(8003);
        let mut ended = false;
        for _ in 0..8000 {
            g.step(1.0 / 60.0, true, InputState::default());
            assert!(g.invariant_ok());
            if g.status != GameStatus::Playing {
                ended = true;
                break;
            }
        }
        assert!(ended);
        assert!(g.invariant_text().contains("game-lander-v1 OK"));
        assert!(g.metric_text(true).contains("AI"));
        let s = g.steps;
        g.step(1.0 / 60.0, true, InputState::default());
        assert_eq!(g.steps, s);

        // Human inputs, wall bounds, fuel depletion & crash game over
        g.reset(8003);
        let mut inp = InputState::default();
        inp.set_key(Key::Up, true);
        inp.set_key(Key::Right, true);
        g.x = 1.0;
        g.vx = -50.0;
        g.step(0.02, false, inp);
        g.x = WORLD_W - 1.0;
        g.vx = 50.0;
        g.y = WORLD_H - 1.0;
        g.vy = 50.0;
        g.step(0.02, false, InputState::default());

        g.fuel = 0.01;
        g.integrate_step(0.05, 1.0);
        assert_eq!(g.fuel, 0.0);

        g.lives = 2;
        g.x = 10.0;
        g.y = g.terrain_y(10.0) + LANDER_R - 1.0;
        g.vy = -80.0;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.lives, 1);

        g.x = 10.0;
        g.y = g.terrain_y(10.0) + LANDER_R - 1.0;
        g.vy = -80.0;
        g.step(0.02, false, InputState::default());
        assert_eq!(g.status, GameStatus::GameOver);
        assert!(g.metric_text(false).contains("HUMAN"));
        let _ = g.terrain_y(WORLD_W + 50.0);
    }
}

#[cfg(test)]
mod touchdown_axis_boundary_tests {
    use super::*;

    #[test]
    fn safe_touchdown_pins_vy_vx_theta_at_and_around_thresholds() {
        let mut g = LunarLanderGame::new(8003);
        g.x = 0.5 * (g.pad_min + g.pad_max);
        g.vx = 0.0;
        g.vy = -10.0;
        g.theta = 0.0;
        assert!(g.is_safe_touchdown());

        g.vy = -28.0;
        assert!(g.is_safe_touchdown());
        g.vy = -27.5;
        assert!(g.is_safe_touchdown());
        g.vy = -28.5;
        assert!(!g.is_safe_touchdown());
        g.vy = -10.0;

        g.vx = 18.0;
        assert!(g.is_safe_touchdown());
        g.vx = 17.5;
        assert!(g.is_safe_touchdown());
        g.vx = 18.5;
        assert!(!g.is_safe_touchdown());
        g.vx = 0.0;

        g.theta = 0.25;
        assert!(g.is_safe_touchdown());
        g.theta = 0.245;
        assert!(g.is_safe_touchdown());
        g.theta = 0.255;
        assert!(!g.is_safe_touchdown());
    }
}
