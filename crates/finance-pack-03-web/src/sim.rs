//! Unified controller for `finance-pack-03-web` managing F05 (US Treasury Yield Curve & 10Y-2Y Spreads) and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::yield_curve::{
    project_and_recover as fix_yield_curve, YieldCurveParams, YieldCurveRegime, YieldCurveSim,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

pub struct FinancePack03Controller {
    pub preset: SimPreset,
    pub sim: YieldCurveSim,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack03Controller {
    pub fn new(preset: SimPreset, reduced_motion: bool) -> Self {
        Self {
            preset,
            sim: YieldCurveSim::new(YieldCurveRegime::Inversion2023),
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

    pub fn select_regime(&mut self, idx: usize) {
        self.sim.select_regime(YieldCurveRegime::from_index(idx));
        self.spec_error = None;
        self.dirty = true;
    }

    pub fn set_ns_param(&mut self, key: &str, val: f64) {
        let mut p = self.sim.params;
        match key {
            "beta0" => p.beta0 = val,
            "beta1" => p.beta1 = val,
            "beta2" => p.beta2 = val,
            "lambda" => p.lambda = val,
            _ => return,
        }
        self.sim.apply_params(p);
        self.spec_error = None;
        self.dirty = true;
    }

    pub fn scenario_label(&self) -> &'static str {
        self.sim.regime.label()
    }

    pub fn apply_spec_str(&mut self, raw: &str) {
        match YieldCurveParams::from_spec(raw) {
            Ok(p) => {
                self.sim.apply_params(p);
                self.spec_error = None;
            }
            Err(err) => self.spec_error = Some(err),
        }
        self.dirty = true;
    }

    pub fn apply_shared_spec(&mut self, raw: &str) -> bool {
        self.apply_spec_str(raw);
        self.spec_error.is_none() && self.sim.params.bounds_valid() && self.sim.invariant_ok()
    }

    pub fn fix_and_recover(&mut self) -> String {
        let mut p = self.sim.params;
        fix_yield_curve(&mut p, &mut self.sim);
        self.spec_error = None;
        self.dirty = true;
        p.to_spec()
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
        match &self.spec_error {
            Some(err) => format!("FALSIFIED: spec parse error ({err})"),
            None => self.sim.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        self.sim.metric_text()
    }

    pub fn steps(&self) -> u64 {
        self.sim.steps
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
    fn f05_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl = FinancePack03Controller::new(SimPreset::YieldCurveTreasurySpreads, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.params.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        let spec = ctrl.spec_text();
        let hash = FinancePack03Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack03Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(FinancePack03Controller::decode_share_hash("bad"), None);

        ctrl.apply_spec_str("year=2023\nbeta0=3.8500\nbeta1=1.3500\nbeta2=-1.1000\nlambda=0.0000");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "year=2023\nbeta0=3.8500\nbeta1=1.3500\nbeta2=-1.1000\nlambda=0.0000"
        ));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("lambda=0.1000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_ns_param("beta0", 4.50);
        ctrl.set_ns_param("beta1", -1.00);
        ctrl.set_ns_param("beta2", 0.50);
        ctrl.set_ns_param("lambda", 2.00);
        ctrl.set_ns_param("unknown", 1.0);
        assert!((ctrl.sim.params.beta0 - 4.50).abs() < 1e-9);
        assert!((ctrl.sim.params.lambda - 2.00).abs() < 1e-9);

        ctrl.select_regime(2);
        assert!(ctrl.scenario_label().contains("1981"));

        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("2000"));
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
