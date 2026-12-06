//! Unified controller for `sim-pack-01-web` managing simulation lifecycle and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::coupled_oscillators::{
    project_and_recover, CoupledOscillatorsSim, CoupledParams, CoupledScenario,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

pub struct SimPack01Controller {
    pub preset: SimPreset,
    pub sim: CoupledOscillatorsSim,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl SimPack01Controller {
    pub fn new(preset: SimPreset, reduced_motion: bool) -> Self {
        Self {
            preset,
            sim: CoupledOscillatorsSim::new(CoupledScenario::Beating),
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
        self.sim.scenario.label()
    }

    pub fn apply_spec_str(&mut self, raw: &str) {
        match CoupledParams::from_spec(raw) {
            Ok(params) => {
                self.spec_error = None;
                self.sim.apply_params(params);
            }
            Err(err) => {
                self.spec_error = Some(err);
            }
        }
        self.dirty = true;
    }

    /// Apply a URL-shared `#p=` spec: initialize the dynamical state on the `E == E0` manifold when bounds are valid.
    pub fn apply_shared_spec(&mut self, raw: &str) -> bool {
        self.apply_spec_str(raw);
        if self.spec_error.is_none() && self.sim.params.bounds_valid() && !self.sim.invariant_ok() {
            let mut params = self.sim.params;
            project_and_recover(&mut params, &mut self.sim);
            self.dirty = true;
            return true;
        }
        false
    }

    pub fn fix_and_recover(&mut self) -> String {
        let mut params = self.sim.params;
        project_and_recover(&mut params, &mut self.sim);
        self.spec_error = None;
        self.dirty = true;
        params.to_spec()
    }

    pub fn spec_text(&self) -> String {
        self.sim.params.to_spec()
    }

    pub fn encode_share_hash(spec: &str) -> String {
        format!("#p={}", base64url_encode(spec.as_bytes()))
    }

    pub fn decode_share_hash(hash: &str) -> Option<String> {
        let payload = hash
            .strip_prefix("#p=")
            .or_else(|| hash.strip_prefix("p="))?;
        let bytes = base64url_decode(payload)?;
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

    #[test]
    fn controller_drives_live_edit_share_hash_and_manifold_recovery() {
        let mut ctrl = SimPack01Controller::new(SimPreset::CoupledOscillators2d, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));

        let spec = ctrl.spec_text();
        let hash = SimPack01Controller::encode_share_hash(&spec);
        assert_eq!(
            SimPack01Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(SimPack01Controller::decode_share_hash("bad"), None);

        ctrl.apply_spec_str("k=4.000\nkc=0.350\nm=1.000\nc=0.400\ne0=2.175");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec("k=4.000\nkc=0.350\nm=1.000\nc=0.400\ne0=2.175"));
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(ctrl.apply_shared_spec("k=8.000\nkc=0.500\nm=1.000\nc=0.000\ne0=5.000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("c=0.000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..30 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert!(ctrl.sim.steps == 30);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "Scenario: In-Phase (E2=0)");
        ctrl.reset();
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
