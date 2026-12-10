//! Unified controller for `finance-pack-02-web` managing F03 (Shiller Stock Market History), F04 (CAPE-10 & Total-Payout Valuations), and apr-editor recovery.

use crate::cape_valuations::{
    project_and_recover as fix_cape, CapeParams, CapeScenario, CapeValuationsSim,
};
use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::shiller_history::{
    project_and_recover as fix_shiller, ShillerHistorySim, ShillerParams, ShillerScenario,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    ShillerHistory(Box<ShillerHistorySim>),
    CapeValuations(Box<CapeValuationsSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::StockMarketHistoryShiller => Self::ShillerHistory(Box::new(
                ShillerHistorySim::new(ShillerScenario::ModernReal1926),
            )),
            SimPreset::StockMarketValuationsCape => {
                Self::CapeValuations(Box::new(CapeValuationsSim::new(CapeScenario::Current2024)))
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::ShillerHistory(s) => s.reset(),
            Self::CapeValuations(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::ShillerHistory(s) => s.cycle_scenario(),
            Self::CapeValuations(s) => s.cycle_scenario(),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::ShillerHistory(s) => s.scenario.label(),
            Self::CapeValuations(s) => s.scenario.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::ShillerHistory(s) => ShillerParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::CapeValuations(s) => CapeParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::ShillerHistory(s) => s.params.bounds_valid(),
            Self::CapeValuations(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::ShillerHistory(s) => s.invariant_ok(),
            Self::CapeValuations(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::ShillerHistory(s) => {
                let mut p = s.params;
                fix_shiller(&mut p, s);
                p.to_spec()
            }
            Self::CapeValuations(s) => {
                let mut p = s.params;
                fix_cape(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::ShillerHistory(s) => s.params.to_spec(),
            Self::CapeValuations(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::ShillerHistory(s) => s.invariant_text(),
            Self::CapeValuations(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::ShillerHistory(s) => s.metric_text(),
            Self::CapeValuations(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::ShillerHistory(s) => s.steps,
            Self::CapeValuations(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::ShillerHistory(s) => s.step(dt_sec),
            Self::CapeValuations(s) => s.step(dt_sec),
        }
    }
}

pub struct FinancePack02Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack02Controller {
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

    pub fn apply_shared_spec(&mut self, raw: &str) -> bool {
        self.apply_spec_str(raw);
        self.spec_error.is_none() && self.sim.bounds_valid() && self.sim.invariant_ok()
    }

    pub fn fix_and_recover(&mut self) -> String {
        let fixed = self.sim.fix_and_recover();
        self.spec_error = None;
        self.dirty = true;
        fixed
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

    #[test]
    fn f03_controller_live_edit_share_hash_and_repair_work() {
        let mut ctrl = FinancePack02Controller::new(SimPreset::StockMarketHistoryShiller, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        let spec = ctrl.spec_text();
        let hash = FinancePack02Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack02Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(FinancePack02Controller::decode_share_hash("bad"), None);

        ctrl.apply_spec_str(
            "start_year=1926\nend_year=2024\nfee=1.0000\nreal_mode=1\ninitial_capital=100.00",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "start_year=1926\nend_year=2024\nfee=1.0000\nreal_mode=1\ninitial_capital=100.00"
        ));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("fee=0.0500"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("1871"));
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

    #[test]
    fn f04_controller_live_edit_and_gordon_repair_work() {
        let mut ctrl = FinancePack02Controller::new(SimPreset::StockMarketValuationsCape, false);
        assert!(ctrl.spec_text().contains("year=2024"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        ctrl.apply_spec_str("year=2024\nd1=72.00\nbuybacks1=96.00\nr=0.0850\ng=0.0900");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("g=0.0800"));
        assert!(ctrl.spec_text().contains("year=2024"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        assert!(ctrl.apply_shared_spec(&fixed));
        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.metric_text().contains("approximate figures"));
        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("2000"));
        ctrl.reset();
    }
}
