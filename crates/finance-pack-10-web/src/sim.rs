//! Controller shared by F20, F25 and F26: presets, sliders, spec editor, sharing and animation.

use crate::common::{base64url_decode, base64url_encode};
use crate::model::{ModelDef, Panel, Params};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

pub struct FinancePack10Controller {
    pub model: &'static ModelDef,
    pub params: Params,
    regime: usize,
    spec_error: Option<String>,
    phase_sec: f64,
    steps: u64,
    playing: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack10Controller {
    pub fn new(model: &'static ModelDef, reduced_motion: bool) -> Self {
        Self {
            model,
            params: model.regimes[0].1,
            regime: 0,
            spec_error: None,
            phase_sec: 0.0,
            steps: 0,
            playing: !reduced_motion,
            dirty: true,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.dirty = true;
    }

    fn load(&mut self, params: Params) {
        self.params = params;
        self.spec_error = None;
        self.dirty = true;
    }

    /// Reload the current preset and rewind the animation.
    pub fn reset(&mut self) {
        self.load(self.model.regimes[self.regime].1);
        self.phase_sec = 0.0;
        self.steps = 0;
    }

    pub fn select_option(&mut self, idx: usize) {
        self.regime = idx % self.model.regimes.len();
        self.reset();
    }

    pub fn cycle_scenario(&mut self) {
        self.select_option(self.regime + 1);
    }

    pub const fn option_index(&self) -> usize {
        self.regime
    }

    pub fn scenario_label(&self) -> &'static str {
        self.model.regimes[self.regime].0
    }

    pub fn set_param(&mut self, idx: usize, val: f64) {
        let mut p = self.params;
        p[idx] = val;
        self.load(p);
    }

    pub fn apply_spec_str(&mut self, raw: &str) {
        match self.model.from_spec(raw) {
            Ok(p) => self.load(p),
            Err(err) => self.spec_error = Some(err),
        }
        self.dirty = true;
    }

    /// Apply a shared spec; true when it parses and satisfies the contract.
    pub fn apply_shared_spec(&mut self, raw: &str) -> bool {
        self.apply_spec_str(raw);
        self.spec_error.is_none() && self.model.check(&self.params).is_ok()
    }

    /// Load the planted out-of-contract parameters.
    pub fn falsify(&mut self) -> String {
        self.load(self.model.falsify);
        self.spec_text()
    }

    pub fn fix_and_recover(&mut self) -> String {
        self.load(self.model.repair(&self.params));
        self.spec_text()
    }

    pub fn spec_text(&self) -> String {
        self.model.to_spec(&self.params)
    }

    pub fn encode_share_hash(spec: &str) -> String {
        format!("#p={}", base64url_encode(spec.as_bytes()))
    }

    pub fn decode_share_hash(hash: &str) -> Option<String> {
        let payload = hash.strip_prefix("#p=")?;
        String::from_utf8(base64url_decode(payload)?).ok()
    }

    pub fn invariant_text(&self) -> String {
        if let Some(err) = &self.spec_error {
            return format!("FALSIFIED: spec parse error ({err})");
        }
        match self.model.check(&self.params) {
            Ok((inv, _)) => inv,
            Err(err) => format!("FALSIFIED: {err}"),
        }
    }

    pub fn metric_text(&self) -> String {
        match self.model.check(&self.params) {
            Ok((_, metric)) => metric,
            Err(_) => "Out-of-domain parameters (use Repair)".into(),
        }
    }

    /// Charts for the current parameters, projected onto the valid domain first.
    pub fn panels(&self) -> [Panel; 2] {
        let cursor = (self.phase_sec * 0.12).fract();
        (self.model.panels)(&self.model.repair(&self.params), cursor)
    }

    pub const fn steps(&self) -> u64 {
        self.steps
    }

    pub fn advance_frame(&mut self, dt_sec: f64) {
        if !self.playing || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        self.steps = self.steps.saturating_add(1);
        self.phase_sec += dt_sec.min(0.1);
        self.dirty = true;
    }

    pub const fn should_render(&self) -> bool {
        self.dirty
    }

    pub fn mark_rendered(&mut self) {
        self.dirty = false;
    }

    pub fn should_update_readout(&mut self, now_ms: f64) -> bool {
        let due = now_ms - self.last_readout_ms >= DEFAULT_READOUT_INTERVAL_MS;
        if due {
            self.last_readout_ms = now_ms;
        }
        due
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::MODELS;

    #[test]
    fn every_model_edits_falsifies_repairs_and_shares() {
        for model in &MODELS {
            let mut ctrl = FinancePack10Controller::new(model, false);
            assert!(ctrl.invariant_text().starts_with("OK:"));
            assert!(!ctrl.metric_text().contains("use Repair"));
            let spec = ctrl.spec_text();
            let hash = FinancePack10Controller::encode_share_hash(&spec);
            let back = FinancePack10Controller::decode_share_hash(&hash);
            assert_eq!(back.as_deref(), Some(spec.as_str()));
            assert!(ctrl.apply_shared_spec(&spec));

            let bad = ctrl.falsify();
            assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
            assert!(ctrl.metric_text().contains("use Repair"));
            assert!(!ctrl.apply_shared_spec(&bad));
            assert_eq!(ctrl.panels().len(), 2, "a bad spec still draws");
            let fixed = ctrl.fix_and_recover();
            assert!(ctrl.invariant_text().starts_with("OK:"));
            assert!(ctrl.apply_shared_spec(&fixed));

            for (idx, def) in model.params.iter().enumerate() {
                ctrl.set_param(idx, def.lo);
                assert_eq!(ctrl.params[idx], def.lo);
            }
        }
        assert!(FinancePack10Controller::decode_share_hash("bad").is_none());
        assert!(FinancePack10Controller::decode_share_hash("#p=a").is_none());
    }

    #[test]
    fn a_bad_spec_is_reported_and_keeps_the_last_parameters() {
        let mut ctrl = FinancePack10Controller::new(&MODELS[0], true);
        let before = ctrl.params;
        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        assert_eq!(ctrl.params, before);
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
    }

    #[test]
    fn presets_playback_and_readout_timing() {
        let mut ctrl = FinancePack10Controller::new(&MODELS[1], false);
        assert!(ctrl.is_playing());
        ctrl.select_option(4);
        assert_eq!(ctrl.option_index(), 4);
        assert_eq!(ctrl.scenario_label(), "Narrow bank, run-proof");
        ctrl.cycle_scenario();
        assert_eq!(ctrl.option_index(), 0);

        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        ctrl.advance_frame(f64::NAN);
        ctrl.advance_frame(0.0);
        assert_eq!(ctrl.steps(), 0);
        ctrl.advance_frame(0.05);
        assert_eq!(ctrl.steps(), 1);
        assert!(ctrl.should_render());
        ctrl.toggle_play();
        ctrl.advance_frame(0.05);
        assert_eq!(ctrl.steps(), 1);

        assert!(ctrl.should_update_readout(0.0));
        assert!(!ctrl.should_update_readout(10.0));
        assert!(!ctrl.should_update_readout(f64::NAN));
        assert!(!FinancePack10Controller::new(&MODELS[2], true).is_playing());
    }
}
