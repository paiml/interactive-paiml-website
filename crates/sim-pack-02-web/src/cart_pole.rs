//! Cart-Pole PID + `APR1` `PolicyMlp` (`sim-cart-pole-v1`): Lyapunov upright-basin stability & recovery.

use crate::apr::{PolicyMlp, B2_OFF, POLICY_WEIGHT_COUNT};
use crate::common::{
    check_param_range, clamp_f64_or, fmt_fixed2, fmt_fixed3, parse_f64_decimal, parse_kv_pairs,
};

pub const HISTORY_LEN: usize = 128;
pub const THETA_SAFE: f64 = 0.42;
pub const X_MAX: f64 = 2.40;
const F_MAX: f64 = 24.0;
const GRAVITY: f64 = 9.81;
const MASS_CART: f64 = 1.0;
const MASS_POLE: f64 = 0.1;
const TOTAL_MASS: f64 = MASS_CART + MASS_POLE;
const HALF_LEN: f64 = 0.5;
const POLE_MASS_LEN: f64 = MASS_POLE * HALF_LEN;

/// Editable parameters for Cart-Pole PID + `PolicyMlp` (`key=value`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CartPoleParams {
    pub kp: f64,
    pub ki: f64,
    pub kd: f64,
    pub policy_w0: f64,
    pub policy_bias: f64,
}

impl Default for CartPoleParams {
    fn default() -> Self {
        Self {
            kp: 42.00,
            ki: 2.50,
            kd: 10.50,
            policy_w0: 3.20,
            policy_bias: 0.00,
        }
    }
}

impl CartPoleParams {
    pub fn to_spec(&self) -> String {
        format!(
            "kp={}\nki={}\nkd={}\npolicy_w0={}\npolicy_bias={}",
            fmt_fixed2(self.kp),
            fmt_fixed2(self.ki),
            fmt_fixed2(self.kd),
            fmt_fixed2(self.policy_w0),
            fmt_fixed2(self.policy_bias),
        )
    }

    pub fn from_spec(raw: &str) -> Result<Self, String> {
        const KEYS: [&str; 5] = ["kp", "ki", "kd", "policy_w0", "policy_bias"];
        let mut slots = [None; 5];
        for (key, val) in parse_kv_pairs(raw)? {
            let idx = KEYS
                .iter()
                .position(|&k| k == key)
                .ok_or_else(|| format!("unknown key '{key}'"))?;
            slots[idx] = parse_f64_decimal(&val);
        }
        Ok(Self {
            kp: slots[0].ok_or("missing/invalid kp")?,
            ki: slots[1].ok_or("missing/invalid ki")?,
            kd: slots[2].ok_or("missing/invalid kd")?,
            policy_w0: slots[3].ok_or("missing/invalid policy_w0")?,
            policy_bias: slots[4].ok_or("missing/invalid policy_bias")?,
        })
    }

    pub fn bounds_valid(&self) -> bool {
        let checks = [
            (self.kp, 20.0, 90.0),
            (self.ki, 0.0, 12.0),
            (self.kd, 4.0, 28.0),
            (self.policy_w0, 0.5, 6.0),
            (self.policy_bias, -2.0, 2.0),
        ];
        checks
            .into_iter()
            .all(|(v, lo, hi)| v.is_finite() && (lo..=hi).contains(&v))
    }
}

/// Deterministic `6 -> 8 tanh -> 4 sigmoid` `APR1` `PolicyMlp` stabilizing policy (`412 B`).
pub fn default_cartpole_policy() -> PolicyMlp {
    PolicyMlp::from_layers(
        [
            [3.20, 0.0, 0.55, 0.0, 0.0, 0.0],
            [-3.20, 0.0, -0.55, 0.0, 0.0, 0.0],
            [0.0, 2.60, 0.0, 0.85, 0.0, 0.0],
            [0.0, -2.60, 0.0, -0.85, 0.0, 0.0],
            [0.0, 0.0, 1.80, 1.35, 0.0, 0.0],
            [0.0, 0.0, -1.80, -1.35, 0.0, 0.0],
            [0.0, 0.0, 0.0, 0.0, 1.80, 0.0],
            [0.0, 0.0, 0.0, 0.0, -1.80, 0.0],
        ],
        [0.0; 8],
        [
            [2.40, -2.40, 1.80, -1.80, 0.80, -0.80, 0.45, -0.45],
            [-2.40, 2.40, -1.80, 1.80, -0.80, 0.80, -0.45, 0.45],
            [1.50, -1.50, 1.20, -1.20, 0.50, -0.50, 0.25, -0.25],
            [-1.50, 1.50, -1.20, 1.20, -0.50, 0.50, -0.25, 0.25],
        ],
        [0.0; 4],
    )
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CartPoleScenario {
    HybridPidApr,
    AprPolicyOnly,
    ImpulseGust,
}

impl CartPoleScenario {
    pub fn label(self) -> &'static str {
        match self {
            Self::HybridPidApr => "Scenario: Hybrid PID + APR1",
            Self::AprPolicyOnly => "Scenario: APR1 PolicyMlp",
            Self::ImpulseGust => "Scenario: Impulse Gust",
        }
    }

    pub fn next(self) -> Self {
        match self {
            Self::HybridPidApr => Self::AprPolicyOnly,
            Self::AprPolicyOnly => Self::ImpulseGust,
            Self::ImpulseGust => Self::HybridPidApr,
        }
    }

    fn initial_state(self) -> (f64, f64, f64, f64) {
        match self {
            Self::HybridPidApr => (0.32, 0.0, 0.16, 0.0),
            Self::AprPolicyOnly => (-0.28, 0.0, -0.14, 0.0),
            Self::ImpulseGust => (-0.20, 0.15, 0.21, 0.30),
        }
    }
}

/// Pure-Rust Cart-Pole PID + `APR1` `PolicyMlp` simulation and Lyapunov verifier.
#[derive(Clone, Debug)]
pub struct CartPoleSim {
    pub params: CartPoleParams,
    pub scenario: CartPoleScenario,
    pub brain: PolicyMlp,
    pub apr_verified: bool,
    pub apr_error: Option<String>,
    pub x: f64,
    pub x_dot: f64,
    pub theta: f64,
    pub theta_dot: f64,
    pub int_err: f64,
    pub last_force: f64,
    pub t: f64,
    pub steps: u64,
    pub hist_theta: [f32; HISTORY_LEN],
    pub hist_x: [f32; HISTORY_LEN],
    pub hist_v: [f32; HISTORY_LEN],
    pub hist_head: usize,
}

impl CartPoleSim {
    pub fn new(scenario: CartPoleScenario) -> Self {
        Self::with_state(
            scenario,
            CartPoleParams::default(),
            default_cartpole_policy(),
            false,
        )
    }

    fn with_state(
        scenario: CartPoleScenario,
        params: CartPoleParams,
        mut brain: PolicyMlp,
        apr_verified: bool,
    ) -> Self {
        brain.weights[0] = params.policy_w0 as f32;
        brain.weights[B2_OFF] = params.policy_bias as f32;
        let (x, x_dot, theta, theta_dot) = scenario.initial_state();
        let mut sim = Self {
            params,
            scenario,
            brain,
            apr_verified,
            apr_error: None,
            x,
            x_dot,
            theta,
            theta_dot,
            int_err: 0.0,
            last_force: 0.0,
            t: 0.0,
            steps: 0,
            hist_theta: [0.0; HISTORY_LEN],
            hist_x: [0.0; HISTORY_LEN],
            hist_v: [0.0; HISTORY_LEN],
            hist_head: 0,
        };
        sim.record_history();
        sim
    }

    pub fn reset(&mut self) {
        let sc = self.scenario;
        let verified = self.apr_verified && self.apr_error.is_none();
        let brain = if verified {
            self.brain.clone()
        } else {
            default_cartpole_policy()
        };
        *self = Self::with_state(sc, CartPoleParams::default(), brain, verified);
    }

    pub fn cycle_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.reset();
    }

    pub fn apply_params(&mut self, next: CartPoleParams) {
        self.params = next;
        self.brain.weights[0] = next.policy_w0 as f32;
        self.brain.weights[B2_OFF] = next.policy_bias as f32;
    }

    /// Apply an async-loaded `APR1` `PolicyMlp` blob from `/games-apr/cartpole-policy.apr`.
    pub fn apply_apr_policy(&mut self, res: Result<PolicyMlp, &'static str>) {
        match res {
            Ok(mut policy) => {
                policy.weights[0] = self.params.policy_w0 as f32;
                policy.weights[B2_OFF] = self.params.policy_bias as f32;
                self.brain = policy;
                self.apr_verified = true;
                self.apr_error = None;
            }
            Err(err) => {
                self.apr_verified = false;
                self.apr_error = Some(err.to_string());
            }
        }
    }

    /// Quadratic Lyapunov energy inside the upright safe basin (`V <= 1.0`).
    pub fn lyapunov_v(&self) -> f64 {
        let t_n = self.theta / THETA_SAFE;
        let w_n = self.theta_dot / 3.0;
        let x_n = self.x / X_MAX;
        let v_n = self.x_dot / 3.0;
        0.5 * (t_n * t_n + w_n * w_n + 0.25 * x_n * x_n + 0.25 * v_n * v_n)
    }

    fn record_history(&mut self) {
        self.hist_theta[self.hist_head] = (self.theta / THETA_SAFE).clamp(-1.8, 1.8) as f32;
        self.hist_x[self.hist_head] = (self.x / X_MAX).clamp(-1.8, 1.8) as f32;
        self.hist_v[self.hist_head] = self.lyapunov_v().clamp(0.0, 2.0) as f32;
        self.hist_head = (self.hist_head + 1) % HISTORY_LEN;
    }

    fn policy_force(&self) -> f64 {
        let obs = [
            (self.theta / THETA_SAFE).clamp(-2.0, 2.0) as f32,
            (self.theta_dot / 2.5).clamp(-2.0, 2.0) as f32,
            (self.x / X_MAX).clamp(-2.0, 2.0) as f32,
            (self.x_dot / 2.5).clamp(-2.0, 2.0) as f32,
            self.int_err.clamp(-1.0, 1.0) as f32,
            1.0_f32,
        ];
        let p = self.brain.forward(&obs);
        let raw = f64::from((p[0] - p[1]) + 0.35 * (p[2] - p[3]));
        28.0 * raw
    }

    fn control_force(&self) -> f64 {
        let p = &self.params;
        let err = self.theta + 0.085 * self.x + 0.14 * self.x_dot;
        let f_pid = p.kp * err + p.kd * self.theta_dot + p.ki * self.int_err;
        let f_mlp = self.policy_force();
        let blended = match self.scenario {
            CartPoleScenario::HybridPidApr | CartPoleScenario::ImpulseGust => {
                0.65 * f_pid + 0.35 * f_mlp
            }
            CartPoleScenario::AprPolicyOnly => f_mlp,
        };
        if blended.is_finite() {
            blended.clamp(-F_MAX, F_MAX)
        } else {
            0.0
        }
    }

    fn eom_derivs(st: [f64; 4], force: f64) -> [f64; 4] {
        let [_, xd, th, thd] = st;
        let (sth, cth) = th.sin_cos();
        let temp = (force + POLE_MASS_LEN * thd * thd * sth) / TOTAL_MASS;
        let denom = HALF_LEN * (4.0 / 3.0 - (MASS_POLE * cth * cth) / TOTAL_MASS);
        let th_dd = (GRAVITY * sth - cth * temp) / denom;
        let x_dd = temp - (POLE_MASS_LEN * th_dd * cth) / TOTAL_MASS;
        [xd, x_dd, thd, th_dd]
    }

    fn integrate_rk4(&mut self, dt: f64, force: f64) {
        let sub = 4;
        let h = dt / f64::from(sub);
        let mut s = [self.x, self.x_dot, self.theta, self.theta_dot];
        for _ in 0..sub {
            let k1 = Self::eom_derivs(s, force);
            let k2 = Self::eom_derivs(add_scaled(s, k1, 0.5 * h), force);
            let k3 = Self::eom_derivs(add_scaled(s, k2, 0.5 * h), force);
            let k4 = Self::eom_derivs(add_scaled(s, k3, h), force);
            for i in 0..4 {
                s[i] = (s[i] + (h / 6.0) * (k1[i] + 2.0 * k2[i] + 2.0 * k3[i] + k4[i]))
                    .clamp(-12.0, 12.0);
            }
        }
        [self.x, self.x_dot, self.theta, self.theta_dot] = s;
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.steps += 1;
        self.t += dt;

        let err = self.theta + 0.085 * self.x + 0.14 * self.x_dot;
        self.int_err = (self.int_err + err * dt).clamp(-1.5, 1.5);
        let u = self.control_force();
        self.last_force = u;
        let gust = if self.scenario == CartPoleScenario::ImpulseGust
            && self.steps.is_multiple_of(180)
            && self.theta.abs() < 0.08
        {
            0.22
        } else {
            0.0
        };
        let breeze = 0.28 * (2.3 * self.t).sin();
        self.theta_dot = (self.theta_dot + gust).clamp(-8.0, 8.0);
        self.integrate_rk4(dt, u + breeze);
        self.record_history();
    }

    fn policy_contract_error(&self) -> Result<(), String> {
        if let Some(err) = &self.apr_error {
            return Err(err.clone());
        }
        for (idx, &w) in self.brain.weights.iter().enumerate() {
            if !w.is_finite() || !(-6.0..=6.0).contains(&w) {
                return Err(format!(
                    "PolicyMlp w[{idx}]={} out of [-6.00, 6.00]",
                    fmt_fixed2(f64::from(w))
                ));
            }
        }
        let p = &self.params;
        check_param_range("kp", p.kp, 20.0, 90.0)?;
        check_param_range("ki", p.ki, 0.0, 12.0)?;
        check_param_range("kd", p.kd, 4.0, 28.0)?;
        check_param_range("policy_w0", p.policy_w0, 0.5, 6.0)?;
        check_param_range("policy_bias", p.policy_bias, -2.0, 2.0)?;
        Ok(())
    }

    fn basin_contract_error(&self) -> Result<(), String> {
        let v = self.lyapunov_v();
        if !self.theta.is_finite()
            || !self.x.is_finite()
            || !v.is_finite()
            || self.theta.abs() > THETA_SAFE
            || self.x.abs() > X_MAX
            || v > 1.00
        {
            return Err(format!(
                "escaped safe basin (th={}, x={}, V={})",
                fmt_fixed3(self.theta),
                fmt_fixed2(self.x),
                fmt_fixed3(v)
            ));
        }
        Ok(())
    }

    pub fn contract_error(&self) -> Result<(), String> {
        self.policy_contract_error()?;
        self.basin_contract_error()
    }

    pub fn invariant_ok(&self) -> bool {
        self.contract_error().is_ok()
    }

    pub fn invariant_text(&self) -> String {
        match self.contract_error() {
            Ok(()) => {
                let apr_tag = if self.apr_verified { "ok" } else { "mem" };
                format!(
                    "OK: apr1={apr_tag} V={} th={} kp={}",
                    fmt_fixed3(self.lyapunov_v()),
                    fmt_fixed3(self.theta),
                    fmt_fixed2(self.params.kp)
                )
            }
            Err(reason) => format!("FALSIFIED: {reason}"),
        }
    }

    pub fn metric_text(&self) -> String {
        format!(
            "x={} | th={} | F={}N | V={}",
            fmt_fixed2(self.x),
            fmt_fixed3(self.theta),
            fmt_fixed2(self.last_force),
            fmt_fixed3(self.lyapunov_v())
        )
    }
}

fn add_scaled(s: [f64; 4], k: [f64; 4], h: f64) -> [f64; 4] {
    [
        s[0] + h * k[0],
        s[1] + h * k[1],
        s[2] + h * k[2],
        s[3] + h * k[3],
    ]
}

fn recover_policy_weights(params: &CartPoleParams, sim: &mut CartPoleSim) {
    if sim.apr_error.is_some() {
        sim.brain = default_cartpole_policy();
        sim.apr_error = None;
    }
    for w in sim.brain.weights.iter_mut().take(POLICY_WEIGHT_COUNT) {
        *w = if w.is_finite() {
            w.clamp(-6.0, 6.0)
        } else {
            0.0
        };
    }
    sim.brain.weights[0] = params.policy_w0 as f32;
    sim.brain.weights[B2_OFF] = params.policy_bias as f32;
}

fn clamp_finite_or(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    if v.is_finite() {
        v.clamp(lo, hi)
    } else {
        fallback
    }
}

/// Project PID gains, `PolicyMlp` weights, and state back onto the upright Lyapunov safe basin.
pub fn project_and_recover(params: &mut CartPoleParams, sim: &mut CartPoleSim) {
    params.kp = clamp_f64_or(params.kp, 20.0, 90.0, 42.0);
    params.ki = clamp_f64_or(params.ki, 0.0, 12.0, 2.5);
    params.kd = clamp_f64_or(params.kd, 4.0, 28.0, 10.5);
    params.policy_w0 = clamp_f64_or(params.policy_w0, 0.5, 6.0, 3.2);
    params.policy_bias = clamp_f64_or(params.policy_bias, -2.0, 2.0, 0.0);
    sim.params = *params;
    recover_policy_weights(params, sim);

    sim.x = clamp_finite_or(sim.x, -0.8, 0.8, 0.0);
    sim.x_dot = clamp_finite_or(sim.x_dot, -0.6, 0.6, 0.0);
    sim.theta = clamp_finite_or(sim.theta, -0.16, 0.16, 0.05);
    sim.theta_dot = clamp_finite_or(sim.theta_dot, -0.4, 0.4, 0.0);
    sim.int_err = 0.0;
    sim.last_force = 0.0;
    sim.record_history();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn params_spec_and_scenarios_stabilize_in_lyapunov_basin() {
        let p = CartPoleParams::default();
        assert!(p.bounds_valid());
        let spec = p.to_spec();
        assert_eq!(CartPoleParams::from_spec(&spec).unwrap(), p);
        assert!(CartPoleParams::from_spec("unknown=1").is_err());
        assert!(CartPoleParams::from_spec("kp=42.0").is_err());

        for sc in [
            CartPoleScenario::HybridPidApr,
            CartPoleScenario::AprPolicyOnly,
            CartPoleScenario::ImpulseGust,
        ] {
            let mut sim = CartPoleSim::new(sc);
            assert!(!sc.label().is_empty());
            for _ in 0..420 {
                sim.step(1.0 / 60.0);
                assert!(sim.invariant_ok());
            }
            assert!(sim.lyapunov_v() < 0.25);
        }

        let mut sim = CartPoleSim::new(CartPoleScenario::HybridPidApr);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, CartPoleScenario::AprPolicyOnly);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, CartPoleScenario::ImpulseGust);
        sim.cycle_scenario();
        assert_eq!(sim.scenario, CartPoleScenario::HybridPidApr);
        assert!(sim.metric_text().contains("V="));
    }

    #[test]
    fn apr1_blob_verification_falsification_and_recovery_work() {
        let mut sim = CartPoleSim::new(CartPoleScenario::HybridPidApr);
        let policy = default_cartpole_policy();
        let blob = policy.encode_apr();
        assert_eq!(blob.len(), 412);
        let sha = policy.file_sha256_hex();

        sim.apply_apr_policy(PolicyMlp::decode_apr(&blob, Some(&sha)));
        assert!(sim.apr_verified);
        assert!(sim.invariant_text().starts_with("OK: apr1=ok"));
        sim.reset();
        assert!(sim.invariant_text().starts_with("OK: apr1=ok"));

        sim.apply_apr_policy(Err("APR1 error: tampered"));
        assert!(!sim.apr_verified);
        assert!(sim.invariant_text().starts_with("FALSIFIED:"));
        sim.reset();
        assert!(sim.invariant_text().starts_with("OK: apr1=mem"));

        // Corrupt gains, weights, and dynamical state -> FALSIFIED, then project_and_recover
        let mut bad_p = CartPoleParams {
            kp: -5.0,
            ki: 40.0,
            kd: 0.0,
            policy_w0: 99.0,
            policy_bias: 8.0,
        };
        sim.apply_params(bad_p);
        assert!(sim.invariant_text().contains("PolicyMlp w[0]="));

        sim.brain.weights[10] = f32::NAN;
        sim.apply_apr_policy(Err("APR1 error: bad"));
        sim.theta = 1.8;
        sim.x = f64::NAN;
        sim.theta_dot = f64::NAN;
        sim.x_dot = f64::NAN;
        assert!(sim.control_force() == 0.0);
        sim.step(f64::NAN);
        project_and_recover(&mut bad_p, &mut sim);
        assert!(sim.invariant_ok());
        assert_eq!(bad_p.kp, 20.0);
        assert_eq!(bad_p.kd, 4.0);
        assert_eq!(bad_p.policy_w0, 6.0);
        assert_eq!(bad_p.policy_bias, 2.0);

        // Also test basin-only and NaN-weight recovery without apr_error
        sim.theta = 1.2;
        sim.brain.weights[10] = f32::NAN;
        assert!(sim.invariant_text().contains("PolicyMlp w[10]"));
        project_and_recover(&mut bad_p, &mut sim);
        assert!(sim.invariant_ok());
        sim.theta = 1.2;
        assert!(sim.invariant_text().contains("escaped safe basin"));
        project_and_recover(&mut bad_p, &mut sim);
        assert!(sim.invariant_ok());
    }
}

#[cfg(test)]
mod lyapunov_v_pin_tests {
    use super::*;

    #[test]
    fn lyapunov_v_matches_hand_derived_quadratic_values() {
        let mut sim = CartPoleSim::new(CartPoleScenario::HybridPidApr);
        sim.theta = THETA_SAFE;
        sim.theta_dot = 3.0;
        sim.x = X_MAX;
        sim.x_dot = 0.0;
        // 0.5 * (1 + 1 + 0.25 * 1 + 0) = 1.125
        assert!((sim.lyapunov_v() - 1.125).abs() < 1e-12);

        sim.theta = 0.21;
        sim.theta_dot = 0.0;
        sim.x = 0.0;
        sim.x_dot = 1.5;
        // 0.5 * (0.25 + 0 + 0 + 0.25 * 0.25) = 0.15625
        assert!((sim.lyapunov_v() - 0.156_25).abs() < 1e-12);

        sim.theta = 0.0;
        sim.theta_dot = 1.5;
        sim.x = 0.6;
        sim.x_dot = 0.0;
        // w_n = 0.5, x_n = 0.25: 0.5 * (0 + 0.25 + 0.25 * 0.0625 + 0) = 0.5 * (0.25 + 0.015_625)
        assert!((sim.lyapunov_v() - 0.5 * (0.25 + 0.015_625)).abs() < 1e-12);
    }
}

#[cfg(test)]
mod bounds_valid_pin_tests {
    use super::*;

    fn valid_with(edit: impl FnOnce(&mut CartPoleParams)) -> bool {
        let mut params = CartPoleParams::default();
        edit(&mut params);
        params.bounds_valid()
    }

    #[test]
    fn default_params_pass_bounds_valid() {
        assert!(CartPoleParams::default().bounds_valid());
    }

    #[test]
    fn kp_upper_bound_90_pinned_at_and_5_percent_either_side() {
        assert!(valid_with(|p| p.kp = 90.0));
        assert!(valid_with(|p| p.kp = 85.5));
        assert!(!valid_with(|p| p.kp = 94.5));
    }

    #[test]
    fn kp_lower_bound_20_pinned_at_and_5_percent_below() {
        assert!(valid_with(|p| p.kp = 20.0));
        assert!(!valid_with(|p| p.kp = 19.0));
    }

    #[test]
    fn ki_upper_bound_12_pinned_at_and_5_percent_either_side() {
        assert!(valid_with(|p| p.ki = 12.0));
        assert!(valid_with(|p| p.ki = 11.4));
        assert!(!valid_with(|p| p.ki = 12.6));
    }

    #[test]
    fn ki_lower_bound_0_pinned_at_and_one_step_below() {
        assert!(valid_with(|p| p.ki = 0.0));
        assert!(!valid_with(|p| p.ki = -0.1));
    }

    #[test]
    fn kd_upper_bound_28_pinned_at_and_5_percent_either_side() {
        assert!(valid_with(|p| p.kd = 28.0));
        assert!(valid_with(|p| p.kd = 26.6));
        assert!(!valid_with(|p| p.kd = 29.4));
    }

    #[test]
    fn kd_lower_bound_4_pinned_at_and_5_percent_below() {
        assert!(valid_with(|p| p.kd = 4.0));
        assert!(!valid_with(|p| p.kd = 3.8));
    }

    #[test]
    fn policy_w0_upper_bound_6_pinned_at_and_5_percent_either_side() {
        assert!(valid_with(|p| p.policy_w0 = 6.0));
        assert!(valid_with(|p| p.policy_w0 = 5.7));
        assert!(!valid_with(|p| p.policy_w0 = 6.3));
    }

    #[test]
    fn policy_w0_lower_bound_0_5_pinned_at_and_5_percent_below() {
        assert!(valid_with(|p| p.policy_w0 = 0.5));
        assert!(!valid_with(|p| p.policy_w0 = 0.475));
    }

    #[test]
    fn policy_bias_upper_bound_2_pinned_at_and_5_percent_either_side() {
        assert!(valid_with(|p| p.policy_bias = 2.0));
        assert!(valid_with(|p| p.policy_bias = 1.9));
        assert!(!valid_with(|p| p.policy_bias = 2.1));
    }

    #[test]
    fn policy_bias_lower_bound_minus_2_pinned_at_and_5_percent_below() {
        assert!(valid_with(|p| p.policy_bias = -2.0));
        assert!(!valid_with(|p| p.policy_bias = -2.1));
    }
}
