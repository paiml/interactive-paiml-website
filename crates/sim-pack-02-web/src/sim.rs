//! Unified controller for `sim-pack-02-web` managing Cart-Pole PID + APR1 PolicyMlp and apr-editor recovery.

use crate::apr::PolicyMlp;
use crate::cart_pole::{
    project_and_recover as fix_cartpole, CartPoleParams, CartPoleScenario, CartPoleSim,
};
use crate::common::{base64url_decode, base64url_encode, SimPreset};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    CartPole(Box<CartPoleSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::PidInvertedPendulum => {
                Self::CartPole(Box::new(CartPoleSim::new(CartPoleScenario::HybridPidApr)))
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::CartPole(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::CartPole(s) => s.cycle_scenario(),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::CartPole(s) => s.scenario.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::CartPole(s) => CartPoleParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::CartPole(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::CartPole(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::CartPole(s) => {
                let mut p = s.params;
                fix_cartpole(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::CartPole(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::CartPole(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::CartPole(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::CartPole(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::CartPole(s) => s.step(dt_sec),
        }
    }

    pub fn apply_apr_result(&mut self, res: Result<PolicyMlp, &'static str>) {
        match self {
            Self::CartPole(s) => s.apply_apr_policy(res),
        }
    }
}

pub struct SimPack02Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl SimPack02Controller {
    pub fn new(preset: SimPreset, reduced_motion: bool) -> Self {
        Self {
            preset,
            sim: SimKind::new(preset),
            spec_error: None,
            playing: !reduced_motion,
            reduced_motion,
            dirty: true,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    pub const fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn set_reduced_motion(&mut self, reduced: bool) {
        self.reduced_motion = reduced;
        if reduced {
            self.playing = false;
        }
        self.dirty = true;
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.dirty = true;
    }

    pub fn reset(&mut self) {
        self.sim.reset();
        self.spec_error = None;
        self.dirty = true;
    }

    pub fn cycle_scenario(&mut self) {
        self.sim.cycle_scenario();
        self.spec_error = None;
        self.dirty = true;
    }

    pub fn scenario_label(&self) -> &'static str {
        self.sim.scenario_label()
    }

    pub fn apply_spec_str(&mut self, raw: &str) {
        match self.sim.apply_spec_str(raw) {
            Ok(()) => self.spec_error = None,
            Err(err) => self.spec_error = Some(err),
        }
        self.dirty = true;
    }

    /// Apply a URL-shared `#p=` spec: initialize the dynamical state on the verified manifold when bounds are valid.
    pub fn apply_shared_spec(&mut self, raw: &str) -> bool {
        self.apply_spec_str(raw);
        if self.spec_error.is_none() && self.sim.bounds_valid() && !self.sim.invariant_ok() {
            let _ = self.sim.fix_and_recover();
            self.dirty = true;
            return true;
        }
        false
    }

    pub fn fix_and_recover(&mut self) -> String {
        let fixed = self.sim.fix_and_recover();
        self.spec_error = None;
        self.dirty = true;
        fixed
    }

    pub fn apply_apr_bytes(&mut self, bytes: &[u8], expected_sha: &str) {
        let res = PolicyMlp::decode_apr(bytes, Some(expected_sha));
        self.sim.apply_apr_result(res);
        self.dirty = true;
    }

    pub fn apply_apr_error(&mut self, msg: &'static str) {
        self.sim.apply_apr_result(Err(msg));
        self.dirty = true;
    }

    pub fn spec_text(&self) -> String {
        self.sim.spec_text()
    }

    pub fn encode_share_hash(spec: &str) -> String {
        format!("#p={}", base64url_encode(spec.as_bytes()))
    }

    pub fn decode_share_hash(hash: &str) -> Option<String> {
        let payload = hash
            .strip_prefix("#p=")
            .or_else(|| hash.strip_prefix("p="))?;
        let bytes = base64url_decode(payload)?;
        if bytes.len() > crate::common::MAX_SPEC_BYTES {
            return None;
        }
        String::from_utf8(bytes).ok()
    }

    pub fn invariant_text(&self) -> String {
        if let Some(err) = &self.spec_error {
            format!("FALSIFIED: spec parse error ({err})")
        } else {
            self.sim.invariant_text()
        }
    }

    pub fn metric_text(&self) -> String {
        self.sim.metric_text()
    }

    pub fn steps(&self) -> u64 {
        self.sim.steps()
    }

    pub fn advance_frame(&mut self, dt_sec: f64) {
        if !self.playing || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.sim.step(dt_sec);
        self.dirty = true;
    }

    pub const fn should_render(&self) -> bool {
        self.dirty
    }

    pub fn mark_rendered(&mut self) {
        self.dirty = false;
    }

    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        if !now_ms.is_finite() {
            return false;
        }
        if now_ms - self.last_readout_ms >= DEFAULT_READOUT_INTERVAL_MS {
            self.last_readout_ms = now_ms;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cart_pole::default_cartpole_policy;

    #[test]
    fn controller_drives_cartpole_apr1_live_edit_and_recovery() {
        let mut ctrl = SimPack02Controller::new(SimPreset::PidInvertedPendulum, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));

        let policy = default_cartpole_policy();
        let blob = policy.encode_apr();
        let sha = policy.file_sha256_hex();
        ctrl.apply_apr_bytes(&blob, &sha);
        assert!(ctrl.invariant_text().starts_with("OK: apr1=ok"));

        let spec = ctrl.spec_text();
        let hash = SimPack02Controller::encode_share_hash(&spec);
        assert_eq!(
            SimPack02Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(SimPack02Controller::decode_share_hash("bad"), None);
        let huge_payload = "x".repeat(crate::common::MAX_SPEC_BYTES + 1);
        let huge_hash = SimPack02Controller::encode_share_hash(&huge_payload);
        assert_eq!(SimPack02Controller::decode_share_hash(&huge_hash), None);

        ctrl.apply_spec_str("kp=-5.00\nki=2.50\nkd=0.00\npolicy_w0=99.00\npolicy_bias=0.00");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl
            .apply_shared_spec("kp=-5.00\nki=2.50\nkd=0.00\npolicy_w0=99.00\npolicy_bias=0.00"));

        let SimKind::CartPole(ref mut s) = ctrl.sim;
        s.theta = 1.4;
        assert!(ctrl.apply_shared_spec(&spec));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_apr_error("APR1 error: fetch failed");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("kp="));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..30 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 30);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "Scenario: APR1 PolicyMlp");
        ctrl.toggle_play();
        assert!(!ctrl.is_playing());
        ctrl.advance_frame(0.016);
        ctrl.set_reduced_motion(true);
        assert!(ctrl.is_reduced_motion());
        ctrl.set_reduced_motion(false);
        assert!(!ctrl.is_reduced_motion());

        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(10.0));
        assert!(!ctrl.should_update_readout(f64::NAN));
    }
}
