//! Unified controller for `finance-pack-04-web` managing F07 (Taylor Rule vs Effective Fed Funds Rate),
//! F08 (US Real Home Prices & Price-to-Income FHFA HPI), and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::housing_hpi::{
    project_and_recover as fix_housing_hpi, HousingHpiSim, HousingParams, HousingRegime,
};
use crate::taylor_rule::{
    project_and_recover as fix_taylor_rule, MonetaryRegime, TaylorParams, TaylorRuleSim,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    TaylorRule(Box<TaylorRuleSim>),
    HousingHpi(Box<HousingHpiSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::TaylorRuleFedFunds => Self::TaylorRule(Box::new(TaylorRuleSim::new(
                MonetaryRegime::Taylor1993Baseline,
            ))),
            SimPreset::HousingPriceIndexFhfa => Self::HousingHpi(Box::new(HousingHpiSim::new(
                HousingRegime::LockInSqueeze2024,
            ))),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::TaylorRule(s) => s.reset(),
            Self::HousingHpi(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::TaylorRule(s) => s.cycle_scenario(),
            Self::HousingHpi(s) => s.cycle_scenario(),
        }
    }

    pub fn select_option(&mut self, idx: usize) {
        match self {
            Self::TaylorRule(s) => s.select_regime(MonetaryRegime::from_index(idx)),
            Self::HousingHpi(s) => s.select_regime(HousingRegime::from_index(idx)),
        }
    }

    pub fn option_index(&self) -> usize {
        match self {
            Self::TaylorRule(s) => s.regime.index(),
            Self::HousingHpi(s) => s.regime.index(),
        }
    }

    pub fn set_param(&mut self, key: &str, val: f64) {
        match self {
            Self::TaylorRule(s) => apply_taylor_param(s, key, val),
            Self::HousingHpi(s) => apply_housing_param(s, key, val),
        }
    }

    pub fn param_value(&self, key: &str) -> f64 {
        match self {
            Self::TaylorRule(s) => read_taylor_param(&s.params, key),
            Self::HousingHpi(s) => read_housing_param(&s.params, key),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::TaylorRule(s) => s.regime.label(),
            Self::HousingHpi(s) => s.regime.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::TaylorRule(s) => TaylorParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::HousingHpi(s) => HousingParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::TaylorRule(s) => s.params.bounds_valid(),
            Self::HousingHpi(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::TaylorRule(s) => s.invariant_ok(),
            Self::HousingHpi(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::TaylorRule(s) => {
                let mut p = s.params;
                fix_taylor_rule(&mut p, s);
                p.to_spec()
            }
            Self::HousingHpi(s) => {
                let mut p = s.params;
                fix_housing_hpi(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::TaylorRule(s) => s.params.to_spec(),
            Self::HousingHpi(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::TaylorRule(s) => s.invariant_text(),
            Self::HousingHpi(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::TaylorRule(s) => s.metric_text(),
            Self::HousingHpi(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::TaylorRule(s) => s.steps,
            Self::HousingHpi(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::TaylorRule(s) => s.step(dt_sec),
            Self::HousingHpi(s) => s.step(dt_sec),
        }
    }
}

fn apply_taylor_weight(p: &mut TaylorParams, key: &str, val: f64) -> bool {
    match key {
        "w_pi" => p.w_pi = val,
        "w_y" => p.w_y = val,
        "zlb_floor" => p.zlb_floor = i32::from(val.round() as i32 != 0),
        _ => return false,
    }
    true
}

fn apply_taylor_param(sim: &mut TaylorRuleSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "r_star" => p.r_star = val,
        "pi_star" => p.pi_star = val,
        _ if apply_taylor_weight(&mut p, key, val) => {}
        _ => return,
    }
    sim.apply_params(p);
}

fn read_taylor_param(p: &TaylorParams, key: &str) -> f64 {
    match key {
        "r_star" => p.r_star,
        "pi_star" => p.pi_star,
        "w_pi" => p.w_pi,
        "w_y" => p.w_y,
        _ => f64::from(p.zlb_floor),
    }
}

fn apply_housing_param(sim: &mut HousingHpiSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "down_pct" => p.down_pct = val,
        "rate_pct" => p.rate_pct = val,
        "term_years" => p.term_years = val.round() as i32,
        "base_year" => p.base_year = val.round() as i32,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_housing_param(p: &HousingParams, key: &str) -> f64 {
    match key {
        "down_pct" => p.down_pct,
        "rate_pct" => p.rate_pct,
        "term_years" => f64::from(p.term_years),
        _ => f64::from(p.base_year),
    }
}

pub struct FinancePack04Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack04Controller {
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
    fn f07_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl = FinancePack04Controller::new(SimPreset::TaylorRuleFedFunds, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        let spec = ctrl.spec_text();
        let hash = FinancePack04Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack04Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(FinancePack04Controller::decode_share_hash("bad"), None);

        ctrl.apply_spec_str(
            "year=1993\nr_star=12.0000\npi_star=2.0000\nw_pi=0.5000\nw_y=0.5000\nzlb_floor=2",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "year=1993\nr_star=12.0000\npi_star=2.0000\nw_pi=0.5000\nw_y=0.5000\nzlb_floor=2"
        ));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("r_star=8.0000"));
        assert!(fixed.contains("zlb_floor=1"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("r_star", 1.50);
        ctrl.set_param("pi_star", 2.50);
        ctrl.set_param("w_pi", 0.75);
        ctrl.set_param("w_y", 1.00);
        ctrl.set_param("zlb_floor", 0.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("r_star") - 1.50).abs() < 1e-9);
        assert!((ctrl.param_value("pi_star") - 2.50).abs() < 1e-9);
        assert!((ctrl.param_value("w_pi") - 0.75).abs() < 1e-9);
        assert!((ctrl.param_value("w_y") - 1.00).abs() < 1e-9);
        assert!((ctrl.param_value("zlb_floor") - 0.0).abs() < 1e-9);

        ctrl.select_option(3);
        assert_eq!(ctrl.option_index(), 3);
        assert!(ctrl.scenario_label().contains("Post-GFC"));

        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("2021-2023"));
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
    fn f08_controller_live_edit_sliders_and_repair_work() {
        let mut ctrl = FinancePack04Controller::new(SimPreset::HousingPriceIndexFhfa, false);
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());
        assert!(ctrl.scenario_label().contains("2024 Lock-In"));

        let spec = ctrl.spec_text();
        assert!(ctrl.apply_shared_spec(&spec));

        ctrl.apply_spec_str(
            "year=2024\nbase_year=1980\ndown_pct=95.0000\nrate_pct=25.0000\nterm_years=50",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.sim.bounds_valid());

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("down_pct=80.0000"));
        assert!(fixed.contains("rate_pct=20.0000"));
        assert!(fixed.contains("term_years=40"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.set_param("down_pct", 15.0);
        ctrl.set_param("rate_pct", 5.5);
        ctrl.set_param("term_years", 15.0);
        ctrl.set_param("base_year", 2000.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("down_pct") - 15.0).abs() < 1e-9);
        assert!((ctrl.param_value("rate_pct") - 5.5).abs() < 1e-9);
        assert!((ctrl.param_value("term_years") - 15.0).abs() < 1e-9);
        assert!((ctrl.param_value("base_year") - 2000.0).abs() < 1e-9);

        ctrl.select_option(1);
        assert_eq!(ctrl.option_index(), 1);
        assert!(ctrl.scenario_label().contains("Volcker"));

        for _ in 0..8 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 8);
        assert!(ctrl.metric_text().contains("FHFA"));

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("2006 Pre-GFC"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
    }
}
