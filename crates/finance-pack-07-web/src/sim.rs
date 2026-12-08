//! Unified controller for `finance-pack-07-web` managing F13 (Markowitz Mean-Variance
//! Efficient Frontier & Two-Fund Separation), F14 (Mortgage Amortization, Principal
//! Schedule & Refinance Break-Even), and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::markowitz::{
    project_and_recover as fix_markowitz, MarkowitzParams, MarkowitzRegime, MarkowitzSim,
};
use crate::mortgage::{
    project_and_recover as fix_mortgage, MortgageParams, MortgageRegime, MortgageSim,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    Markowitz(Box<MarkowitzSim>),
    Mortgage(Box<MortgageSim>),
}

const F13_FALSIFY_SPEC: &str =
    "rf_pct=9.0000\ncorr_sb=0.9500\neq_vol_pct=45.0000\ntarget_ret_pct=15.0000";
const F14_FALSIFY_SPEC: &str =
    "principal_k=1500.0000\nrate_pct=14.0000\nterm_years=45\nrefi_rate_pct=12.0000";

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::MarkowitzEfficientFrontier => Self::Markowitz(Box::new(MarkowitzSim::new(
                MarkowitzRegime::Classic6040NegCorr,
            ))),
            SimPreset::MortgageAmortizationRefinance => {
                Self::Mortgage(Box::new(MortgageSim::new(MortgageRegime::HighRate2024Refi)))
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::Markowitz(s) => s.reset(),
            Self::Mortgage(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::Markowitz(s) => s.cycle_scenario(),
            Self::Mortgage(s) => s.cycle_scenario(),
        }
    }

    pub fn select_option(&mut self, idx: usize) {
        match self {
            Self::Markowitz(s) => s.select_regime(MarkowitzRegime::from_index(idx)),
            Self::Mortgage(s) => s.select_regime(MortgageRegime::from_index(idx)),
        }
    }

    pub fn option_index(&self) -> usize {
        match self {
            Self::Markowitz(s) => s.regime.index(),
            Self::Mortgage(s) => s.regime.index(),
        }
    }

    pub fn set_param(&mut self, key: &str, val: f64) {
        match self {
            Self::Markowitz(s) => apply_markowitz_param(s, key, val),
            Self::Mortgage(s) => apply_mortgage_param(s, key, val),
        }
    }

    pub fn param_value(&self, key: &str) -> f64 {
        match self {
            Self::Markowitz(s) => read_markowitz_param(&s.params, key),
            Self::Mortgage(s) => read_mortgage_param(&s.params, key),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::Markowitz(s) => s.regime.label(),
            Self::Mortgage(s) => s.regime.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::Markowitz(s) => MarkowitzParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::Mortgage(s) => MortgageParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::Markowitz(s) => s.params.bounds_valid(),
            Self::Mortgage(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::Markowitz(s) => s.invariant_ok(),
            Self::Mortgage(s) => s.invariant_ok(),
        }
    }

    pub fn falsify(&mut self) -> String {
        let bad = match self {
            Self::Markowitz(_) => F13_FALSIFY_SPEC,
            Self::Mortgage(_) => F14_FALSIFY_SPEC,
        };
        let _ = self.apply_spec_str(bad);
        bad.to_string()
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::Markowitz(s) => {
                let mut p = s.params;
                fix_markowitz(&mut p, s);
                p.to_spec()
            }
            Self::Mortgage(s) => {
                let mut p = s.params;
                fix_mortgage(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::Markowitz(s) => s.params.to_spec(),
            Self::Mortgage(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::Markowitz(s) => s.invariant_text(),
            Self::Mortgage(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::Markowitz(s) => s.metric_text(),
            Self::Mortgage(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::Markowitz(s) => s.steps,
            Self::Mortgage(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::Markowitz(s) => s.step(dt_sec),
            Self::Mortgage(s) => s.step(dt_sec),
        }
    }
}

fn apply_markowitz_param(sim: &mut MarkowitzSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "rf_pct" => p.rf_pct = val,
        "corr_sb" => p.corr_sb = val,
        "eq_vol_pct" => p.eq_vol_pct = val,
        "target_ret_pct" => p.target_ret_pct = val,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_markowitz_param(p: &MarkowitzParams, key: &str) -> f64 {
    match key {
        "rf_pct" => p.rf_pct,
        "corr_sb" => p.corr_sb,
        "eq_vol_pct" => p.eq_vol_pct,
        _ => p.target_ret_pct,
    }
}

fn apply_mortgage_param(sim: &mut MortgageSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "principal_k" => p.principal_k = val,
        "rate_pct" => p.rate_pct = val,
        "term_years" => p.term_years = val.round() as i32,
        "refi_rate_pct" => p.refi_rate_pct = val,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_mortgage_param(p: &MortgageParams, key: &str) -> f64 {
    match key {
        "principal_k" => p.principal_k,
        "rate_pct" => p.rate_pct,
        "term_years" => f64::from(p.term_years),
        _ => p.refi_rate_pct,
    }
}

pub struct FinancePack07Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack07Controller {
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

    pub fn falsify(&mut self) -> String {
        let bad = self.sim.falsify();
        self.spec_error = None;
        self.dirty = true;
        bad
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
    fn f13_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl = FinancePack07Controller::new(SimPreset::MarkowitzEfficientFrontier, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());
        assert!(ctrl.scenario_label().contains("Classic 60/40"));

        let spec = ctrl.spec_text();
        let hash = FinancePack07Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack07Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(FinancePack07Controller::decode_share_hash("bad"), None);

        let bad = ctrl.falsify();
        assert!(bad.contains("corr_sb=0.9500"));
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        ctrl.apply_spec_str(
            "rf_pct=9.0000\ncorr_sb=0.9500\neq_vol_pct=45.0000\ntarget_ret_pct=15.0000",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "rf_pct=9.0000\ncorr_sb=0.9500\neq_vol_pct=45.0000\ntarget_ret_pct=15.0000"
        ));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("corr_sb=0.8500"));
        assert!(fixed.contains("eq_vol_pct=30.0000"));
        assert!(fixed.contains("target_ret_pct=12.0000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("rf_pct", 2.50);
        ctrl.set_param("corr_sb", -0.35);
        ctrl.set_param("eq_vol_pct", 18.0);
        ctrl.set_param("target_ret_pct", 9.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("rf_pct") - 2.50).abs() < 1e-9);
        assert!((ctrl.param_value("corr_sb") - (-0.35)).abs() < 1e-9);
        assert!((ctrl.param_value("eq_vol_pct") - 18.0).abs() < 1e-9);
        assert!((ctrl.param_value("target_ret_pct") - 9.0).abs() < 1e-9);

        ctrl.select_option(1);
        assert_eq!(ctrl.option_index(), 1);
        assert!(ctrl.scenario_label().contains("2022 Inflation"));

        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Crisis"));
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
    fn f14_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl =
            FinancePack07Controller::new(SimPreset::MortgageAmortizationRefinance, false);
        assert!(ctrl.is_playing());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());
        assert!(ctrl.scenario_label().contains("2024 30y"));

        let spec = ctrl.spec_text();
        let hash = FinancePack07Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack07Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );

        let bad = ctrl.falsify();
        assert!(bad.contains("rate_pct=14.0000"));
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        ctrl.apply_spec_str(
            "principal_k=1500.0000\nrate_pct=14.0000\nterm_years=45\nrefi_rate_pct=12.0000",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "principal_k=1500.0000\nrate_pct=14.0000\nterm_years=45\nrefi_rate_pct=12.0000"
        ));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("principal_k=1000.0000"));
        assert!(fixed.contains("rate_pct=9.5000"));
        assert!(fixed.contains("term_years=30"));
        assert!(fixed.contains("refi_rate_pct=8.5000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("principal_k", 600.0);
        ctrl.set_param("rate_pct", 6.50);
        ctrl.set_param("term_years", 15.0);
        ctrl.set_param("refi_rate_pct", 5.00);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("principal_k") - 600.0).abs() < 1e-9);
        assert!((ctrl.param_value("rate_pct") - 6.50).abs() < 1e-9);
        assert!((ctrl.param_value("term_years") - 15.0).abs() < 1e-9);
        assert!((ctrl.param_value("refi_rate_pct") - 5.00).abs() < 1e-9);

        ctrl.select_option(2);
        assert_eq!(ctrl.option_index(), 2);
        assert!(ctrl.scenario_label().contains("15y"));

        for _ in 0..8 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 8);
        assert!(ctrl.metric_text().contains("M=$"));

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Jumbo"));
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
    }
}
