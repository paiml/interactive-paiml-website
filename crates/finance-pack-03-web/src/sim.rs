//! Unified controller for `finance-pack-03-web` managing F05 (US Treasury Yield Curve & 10Y-2Y Spreads), F06 (Compound Interest & Rule of 72), and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::compound_interest::{
    project_and_recover as fix_compound, CompoundInterestSim, CompoundParams, CompoundScenario,
};
use crate::yield_curve::{
    project_and_recover as fix_yield_curve, YieldCurveParams, YieldCurveRegime, YieldCurveSim,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    YieldCurve(Box<YieldCurveSim>),
    CompoundInterest(Box<CompoundInterestSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::YieldCurveTreasurySpreads => Self::YieldCurve(Box::new(YieldCurveSim::new(
                YieldCurveRegime::Inversion2023,
            ))),
            SimPreset::CompoundInterestRule72 => Self::CompoundInterest(Box::new(
                CompoundInterestSim::new(CompoundScenario::Rule72SweetSpot),
            )),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::YieldCurve(s) => s.reset(),
            Self::CompoundInterest(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::YieldCurve(s) => s.cycle_scenario(),
            Self::CompoundInterest(s) => s.cycle_scenario(),
        }
    }

    pub fn select_option(&mut self, idx: usize) {
        match self {
            Self::YieldCurve(s) => s.select_regime(YieldCurveRegime::from_index(idx)),
            Self::CompoundInterest(s) => s.select_scenario(CompoundScenario::from_index(idx)),
        }
    }

    pub fn option_index(&self) -> usize {
        match self {
            Self::YieldCurve(s) => s.regime.index(),
            Self::CompoundInterest(s) => s.scenario.index(),
        }
    }

    pub fn set_param(&mut self, key: &str, val: f64) {
        match self {
            Self::YieldCurve(s) => apply_ns_param(s, key, val),
            Self::CompoundInterest(s) => apply_ci_param(s, key, val),
        }
    }

    pub fn param_value(&self, key: &str) -> f64 {
        match self {
            Self::YieldCurve(s) => read_ns_param(&s.params, key),
            Self::CompoundInterest(s) => read_ci_param(&s.params, key),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::YieldCurve(s) => s.regime.label(),
            Self::CompoundInterest(s) => s.scenario.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::YieldCurve(s) => YieldCurveParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::CompoundInterest(s) => CompoundParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::YieldCurve(s) => s.params.bounds_valid(),
            Self::CompoundInterest(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::YieldCurve(s) => s.invariant_ok(),
            Self::CompoundInterest(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::YieldCurve(s) => {
                let mut p = s.params;
                fix_yield_curve(&mut p, s);
                p.to_spec()
            }
            Self::CompoundInterest(s) => {
                let mut p = s.params;
                fix_compound(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::YieldCurve(s) => s.params.to_spec(),
            Self::CompoundInterest(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::YieldCurve(s) => s.invariant_text(),
            Self::CompoundInterest(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::YieldCurve(s) => s.metric_text(),
            Self::CompoundInterest(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::YieldCurve(s) => s.steps,
            Self::CompoundInterest(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::YieldCurve(s) => s.step(dt_sec),
            Self::CompoundInterest(s) => s.step(dt_sec),
        }
    }
}

fn apply_ns_param(sim: &mut YieldCurveSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "beta0" => p.beta0 = val,
        "beta1" => p.beta1 = val,
        "beta2" => p.beta2 = val,
        "lambda" => p.lambda = val,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_ns_param(p: &YieldCurveParams, key: &str) -> f64 {
    match key {
        "beta0" => p.beta0,
        "beta1" => p.beta1,
        "beta2" => p.beta2,
        _ => p.lambda,
    }
}

fn apply_ci_param(sim: &mut CompoundInterestSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "principal" => p.principal = val,
        "rate_pct" => p.rate_pct = val,
        "freq_m" => p.freq_m = val.round() as i32,
        "years" => p.years = val,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_ci_param(p: &CompoundParams, key: &str) -> f64 {
    match key {
        "principal" => p.principal,
        "rate_pct" => p.rate_pct,
        "freq_m" => f64::from(p.freq_m),
        _ => p.years,
    }
}

pub struct FinancePack03Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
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

    pub fn select_option(&mut self, idx: usize) {
        self.sim.select_option(idx);
        self.spec_error = None;
        self.dirty = true;
    }

    pub fn option_index(&self) -> usize {
        self.sim.option_index()
    }

    pub fn set_param(&mut self, key: &str, val: f64) {
        self.sim.set_param(key, val);
        self.spec_error = None;
        self.dirty = true;
    }

    pub fn param_value(&self, key: &str) -> f64 {
        self.sim.param_value(key)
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
    fn f05_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl = FinancePack03Controller::new(SimPreset::YieldCurveTreasurySpreads, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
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

        ctrl.set_param("beta0", 4.50);
        ctrl.set_param("beta1", -1.00);
        ctrl.set_param("beta2", 0.50);
        ctrl.set_param("lambda", 2.00);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("beta0") - 4.50).abs() < 1e-9);
        assert!((ctrl.param_value("beta1") - (-1.00)).abs() < 1e-9);
        assert!((ctrl.param_value("beta2") - 0.50).abs() < 1e-9);
        assert!((ctrl.param_value("lambda") - 2.00).abs() < 1e-9);

        ctrl.select_option(2);
        assert_eq!(ctrl.option_index(), 2);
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

    #[test]
    fn f06_controller_live_edit_sliders_and_repair_work() {
        let mut ctrl = FinancePack03Controller::new(SimPreset::CompoundInterestRule72, false);
        assert!(ctrl.spec_text().contains("freq_m=12"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        ctrl.apply_spec_str("principal=1000.00\nrate_pct=0.0000\nfreq_m=0\nyears=20.00");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("rate_pct=0.5000"));
        assert!(fixed.contains("freq_m=1"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("principal", 2500.0);
        ctrl.set_param("rate_pct", 10.0);
        ctrl.set_param("freq_m", 4.0);
        ctrl.set_param("years", 15.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("principal") - 2500.0).abs() < 1e-9);
        assert!((ctrl.param_value("rate_pct") - 10.0).abs() < 1e-9);
        assert!((ctrl.param_value("freq_m") - 4.0).abs() < 1e-9);
        assert!((ctrl.param_value("years") - 15.0).abs() < 1e-9);

        ctrl.select_option(3);
        assert_eq!(ctrl.option_index(), 3);
        assert!(ctrl.scenario_label().contains("15%"));

        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.metric_text().contains("APY="));

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("25%"));
        ctrl.reset();
    }
}
