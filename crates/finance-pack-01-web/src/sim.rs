//! Unified controller for `finance-pack-01-web` managing F01 (Income Inequality & Gini), F02 (Inflation & CPI-U), and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::income_inequality::{
    project_and_recover as fix_inequality, IncomeInequalitySim, InequalityParams,
    InequalityScenario,
};
use crate::inflation_cpi::{
    project_and_recover as fix_inflation, InflationCpiSim, InflationParams, InflationScenario,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    IncomeInequality(Box<IncomeInequalitySim>),
    InflationCpi(Box<InflationCpiSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::IncomeInequalityGini => Self::IncomeInequality(Box::new(
                IncomeInequalitySim::new(InequalityScenario::Census2023),
            )),
            SimPreset::InflationCpiU => Self::InflationCpi(Box::new(InflationCpiSim::new(
                InflationScenario::GreatInflation1970,
            ))),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::IncomeInequality(s) => s.reset(),
            Self::InflationCpi(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::IncomeInequality(s) => s.cycle_scenario(),
            Self::InflationCpi(s) => s.cycle_scenario(),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::IncomeInequality(s) => s.scenario.label(),
            Self::InflationCpi(s) => s.scenario.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::IncomeInequality(s) => {
                InequalityParams::from_spec(raw).map(|p| s.apply_params(p))
            }
            Self::InflationCpi(s) => InflationParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::IncomeInequality(s) => s.params.bounds_valid(),
            Self::InflationCpi(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::IncomeInequality(s) => s.invariant_ok(),
            Self::InflationCpi(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::IncomeInequality(s) => {
                let mut p = s.params;
                fix_inequality(&mut p, s);
                p.to_spec()
            }
            Self::InflationCpi(s) => {
                let mut p = s.params;
                fix_inflation(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::IncomeInequality(s) => s.params.to_spec(),
            Self::InflationCpi(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::IncomeInequality(s) => s.invariant_text(),
            Self::InflationCpi(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::IncomeInequality(s) => s.metric_text(),
            Self::InflationCpi(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::IncomeInequality(s) => s.steps,
            Self::InflationCpi(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::IncomeInequality(s) => s.step(dt_sec),
            Self::InflationCpi(s) => s.step(dt_sec),
        }
    }
}

pub struct FinancePack01Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack01Controller {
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
    fn f01_controller_live_edit_share_hash_and_repair_work() {
        let mut ctrl = FinancePack01Controller::new(SimPreset::IncomeInequalityGini, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        let spec = ctrl.spec_text();
        let hash = FinancePack01Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack01Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(FinancePack01Controller::decode_share_hash("bad"), None);

        ctrl.apply_spec_str(
            "series=0\nyear=2023\nq1=0.3000\nq2=0.1000\nq3=0.1500\nq4=0.2000\nq5=0.2500\npareto_alpha=0.900",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "series=0\nyear=2023\nq1=0.3000\nq2=0.1000\nq3=0.1500\nq4=0.2000\nq5=0.2500\npareto_alpha=0.900"
        ));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("pareto_alpha=1.050"));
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
        assert!(ctrl.scenario_label().contains("1967"));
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
    fn f02_controller_live_edit_and_fisher_repair_work() {
        let mut ctrl = FinancePack01Controller::new(SimPreset::InflationCpiU, false);
        assert!(ctrl.spec_text().contains("start_year=1970"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        ctrl.apply_spec_str(
            "start_year=1970\nend_year=2024\nnominal_amount=100.00\nr_nom=0.0650\ninfl_rate=-1.0000",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("infl_rate=-0.5000"));
        assert!(ctrl.spec_text().contains("start_year=1970"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        assert!(ctrl.apply_shared_spec(&fixed));
        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.metric_text().contains("BLS"));
        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("1945"));
        ctrl.reset();
    }
}
