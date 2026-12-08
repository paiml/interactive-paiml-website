//! Unified controller for `finance-pack-05-web` managing F09 (Bond Pricing, Macaulay/Modified
//! Duration & Convexity), F10 (US Real Wages vs Nonfarm Business Productivity, 1947-2024),
//! and apr-editor recovery.

use crate::bond_duration::{
    project_and_recover as fix_bond_duration, BondDurationSim, BondParams, BondPreset,
};
use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::wage_productivity::{
    project_and_recover as fix_wage_prod, WageProdParams, WageProductivitySim, WageRegime,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    BondDuration(Box<BondDurationSim>),
    WageProductivity(Box<WageProductivitySim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::BondDurationConvexity => {
                Self::BondDuration(Box::new(BondDurationSim::new(BondPreset::Treasury2024)))
            }
            SimPreset::RealWageProductivityGap => Self::WageProductivity(Box::new(
                WageProductivitySim::new(WageRegime::GreatDivergence1973),
            )),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::BondDuration(s) => s.reset(),
            Self::WageProductivity(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::BondDuration(s) => s.cycle_scenario(),
            Self::WageProductivity(s) => s.cycle_scenario(),
        }
    }

    pub fn select_option(&mut self, idx: usize) {
        match self {
            Self::BondDuration(s) => s.select_preset(BondPreset::from_index(idx)),
            Self::WageProductivity(s) => s.select_regime(WageRegime::from_index(idx)),
        }
    }

    pub fn option_index(&self) -> usize {
        match self {
            Self::BondDuration(s) => s.preset.index(),
            Self::WageProductivity(s) => s.regime.index(),
        }
    }

    pub fn set_param(&mut self, key: &str, val: f64) {
        match self {
            Self::BondDuration(s) => apply_bond_param(s, key, val),
            Self::WageProductivity(s) => apply_wage_param(s, key, val),
        }
    }

    pub fn param_value(&self, key: &str) -> f64 {
        match self {
            Self::BondDuration(s) => read_bond_param(&s.params, key),
            Self::WageProductivity(s) => read_wage_param(&s.params, key),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::BondDuration(s) => s.preset.label(),
            Self::WageProductivity(s) => s.regime.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::BondDuration(s) => BondParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::WageProductivity(s) => WageProdParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::BondDuration(s) => s.params.bounds_valid(),
            Self::WageProductivity(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::BondDuration(s) => s.invariant_ok(),
            Self::WageProductivity(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::BondDuration(s) => {
                let mut p = s.params;
                fix_bond_duration(&mut p, s);
                p.to_spec()
            }
            Self::WageProductivity(s) => {
                let mut p = s.params;
                fix_wage_prod(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::BondDuration(s) => s.params.to_spec(),
            Self::WageProductivity(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::BondDuration(s) => s.invariant_text(),
            Self::WageProductivity(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::BondDuration(s) => s.metric_text(),
            Self::WageProductivity(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::BondDuration(s) => s.steps,
            Self::WageProductivity(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::BondDuration(s) => s.step(dt_sec),
            Self::WageProductivity(s) => s.step(dt_sec),
        }
    }
}

fn apply_bond_param(sim: &mut BondDurationSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "coupon_pct" => p.coupon_pct = val,
        "ytm_pct" => p.ytm_pct = val,
        "maturity_yr" => p.maturity_yr = val.round() as i32,
        "shock_bps" => p.shock_bps = val,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_bond_param(p: &BondParams, key: &str) -> f64 {
    match key {
        "coupon_pct" => p.coupon_pct,
        "ytm_pct" => p.ytm_pct,
        "maturity_yr" => f64::from(p.maturity_yr),
        _ => p.shock_bps,
    }
}

fn apply_wage_param(sim: &mut WageProductivitySim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "base_year" => p.base_year = val.round() as i32,
        "focus_year" => p.focus_year = val.round() as i32,
        "pce_weight_pct" => p.pce_weight_pct = val,
        "benefit_share_pct" => p.benefit_share_pct = val,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_wage_param(p: &WageProdParams, key: &str) -> f64 {
    match key {
        "base_year" => f64::from(p.base_year),
        "focus_year" => f64::from(p.focus_year),
        "pce_weight_pct" => p.pce_weight_pct,
        _ => p.benefit_share_pct,
    }
}

pub struct FinancePack05Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack05Controller {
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
    fn f09_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl = FinancePack05Controller::new(SimPreset::BondDurationConvexity, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());
        assert!(ctrl.scenario_label().contains("2024 10Y Treasury"));

        let spec = ctrl.spec_text();
        let hash = FinancePack05Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack05Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(FinancePack05Controller::decode_share_hash("bad"), None);

        ctrl.apply_spec_str(
            "coupon_pct=20.0000\nytm_pct=0.0500\nmaturity_yr=40\nshock_bps=600.0000",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "coupon_pct=20.0000\nytm_pct=0.0500\nmaturity_yr=40\nshock_bps=600.0000"
        ));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("coupon_pct=15.0000"));
        assert!(fixed.contains("ytm_pct=0.2500"));
        assert!(fixed.contains("maturity_yr=30"));
        assert!(fixed.contains("shock_bps=400.0000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("coupon_pct", 5.00);
        ctrl.set_param("ytm_pct", 4.50);
        ctrl.set_param("maturity_yr", 15.0);
        ctrl.set_param("shock_bps", -125.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("coupon_pct") - 5.00).abs() < 1e-9);
        assert!((ctrl.param_value("ytm_pct") - 4.50).abs() < 1e-9);
        assert!((ctrl.param_value("maturity_yr") - 15.0).abs() < 1e-9);
        assert!((ctrl.param_value("shock_bps") - (-125.0)).abs() < 1e-9);

        ctrl.select_option(3);
        assert_eq!(ctrl.option_index(), 3);
        assert!(ctrl.scenario_label().contains("Volcker"));

        for _ in 0..10 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("STRIP"));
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
    fn f10_controller_live_edit_sliders_and_repair_work() {
        let mut ctrl = FinancePack05Controller::new(SimPreset::RealWageProductivityGap, false);
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());
        assert!(ctrl.scenario_label().contains("1973 Great Divergence"));
        assert!(ctrl.spec_text().contains("base_year=1973"));

        ctrl.apply_spec_str(
            "base_year=1940\nfocus_year=2030\npce_weight_pct=150.0000\nbenefit_share_pct=60.0000",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "base_year=1940\nfocus_year=2030\npce_weight_pct=150.0000\nbenefit_share_pct=60.0000"
        ));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("base_year=1947"));
        assert!(fixed.contains("focus_year=2024"));
        assert!(fixed.contains("pce_weight_pct=100.0000"));
        assert!(fixed.contains("benefit_share_pct=40.0000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("base_year", 1973.0);
        ctrl.set_param("focus_year", 2007.0);
        ctrl.set_param("pce_weight_pct", 75.0);
        ctrl.set_param("benefit_share_pct", 18.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("base_year") - 1973.0).abs() < 1e-9);
        assert!((ctrl.param_value("focus_year") - 2007.0).abs() < 1e-9);
        assert!((ctrl.param_value("pce_weight_pct") - 75.0).abs() < 1e-9);
        assert!((ctrl.param_value("benefit_share_pct") - 18.0).abs() < 1e-9);

        ctrl.select_option(4);
        assert_eq!(ctrl.option_index(), 4);
        assert!(ctrl.scenario_label().contains("Pandemic"));

        for _ in 0..6 {
            ctrl.advance_frame(0.1);
        }
        assert_eq!(ctrl.steps(), 6);
        assert!(!ctrl.metric_text().is_empty());

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("1973"));
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
    }
}
