//! Unified controller for `finance-pack-06-web` managing F11 (US Phillips Curve & NAIRU
//! Expectations, 1960-2024), F12 (Sovereign Debt-to-GDP Dynamics, 1966-2024), and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::federal_debt::{
    project_and_recover as fix_debt, DebtParams, DebtRegime, FederalDebtSim,
};
use crate::phillips_curve::{
    project_and_recover as fix_phillips, PhillipsCurveSim, PhillipsParams, PhillipsRegime,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    PhillipsCurve(Box<PhillipsCurveSim>),
    FederalDebt(Box<FederalDebtSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::PhillipsCurveUnemployment => Self::PhillipsCurve(Box::new(
                PhillipsCurveSim::new(PhillipsRegime::ClassicTradeOff1960),
            )),
            SimPreset::FederalDebtToGdpDynamics => {
                Self::FederalDebt(Box::new(FederalDebtSim::new(DebtRegime::CboBaseline2024)))
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::PhillipsCurve(s) => s.reset(),
            Self::FederalDebt(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::PhillipsCurve(s) => s.cycle_scenario(),
            Self::FederalDebt(s) => s.cycle_scenario(),
        }
    }

    pub fn select_option(&mut self, idx: usize) {
        match self {
            Self::PhillipsCurve(s) => s.select_regime(PhillipsRegime::from_index(idx)),
            Self::FederalDebt(s) => s.select_regime(DebtRegime::from_index(idx)),
        }
    }

    pub fn option_index(&self) -> usize {
        match self {
            Self::PhillipsCurve(s) => s.regime.index(),
            Self::FederalDebt(s) => s.regime.index(),
        }
    }

    pub fn set_param(&mut self, key: &str, val: f64) {
        match self {
            Self::PhillipsCurve(s) => apply_phillips_param(s, key, val),
            Self::FederalDebt(s) => apply_debt_param(s, key, val),
        }
    }

    pub fn param_value(&self, key: &str) -> f64 {
        match self {
            Self::PhillipsCurve(s) => read_phillips_param(&s.params, key),
            Self::FederalDebt(s) => read_debt_param(&s.params, key),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::PhillipsCurve(s) => s.regime.label(),
            Self::FederalDebt(s) => s.regime.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::PhillipsCurve(s) => PhillipsParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::FederalDebt(s) => DebtParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::PhillipsCurve(s) => s.params.bounds_valid(),
            Self::FederalDebt(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::PhillipsCurve(s) => s.invariant_ok(),
            Self::FederalDebt(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::PhillipsCurve(s) => {
                let mut p = s.params;
                fix_phillips(&mut p, s);
                p.to_spec()
            }
            Self::FederalDebt(s) => {
                let mut p = s.params;
                fix_debt(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::PhillipsCurve(s) => s.params.to_spec(),
            Self::FederalDebt(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::PhillipsCurve(s) => s.invariant_text(),
            Self::FederalDebt(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::PhillipsCurve(s) => s.metric_text(),
            Self::FederalDebt(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::PhillipsCurve(s) => s.steps,
            Self::FederalDebt(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::PhillipsCurve(s) => s.step(dt_sec),
            Self::FederalDebt(s) => s.step(dt_sec),
        }
    }
}

fn apply_phillips_param(sim: &mut PhillipsCurveSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "pi_e_pct" => p.pi_e_pct = val,
        "beta_slope" => p.beta_slope = val,
        "nairu_shift_pct" => p.nairu_shift_pct = val,
        "split_year" => p.split_year = val.round() as i32,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_phillips_param(p: &PhillipsParams, key: &str) -> f64 {
    match key {
        "pi_e_pct" => p.pi_e_pct,
        "beta_slope" => p.beta_slope,
        "nairu_shift_pct" => p.nairu_shift_pct,
        _ => f64::from(p.split_year),
    }
}

fn apply_debt_param(sim: &mut FederalDebtSim, key: &str, val: f64) {
    let mut p = sim.params;
    match key {
        "r_pct" => p.r_pct = val,
        "g_pct" => p.g_pct = val,
        "pb_pct" => p.pb_pct = val,
        "horizon_yr" => p.horizon_yr = val.round() as i32,
        _ => return,
    }
    sim.apply_params(p);
}

fn read_debt_param(p: &DebtParams, key: &str) -> f64 {
    match key {
        "r_pct" => p.r_pct,
        "g_pct" => p.g_pct,
        "pb_pct" => p.pb_pct,
        _ => f64::from(p.horizon_yr),
    }
}

pub struct FinancePack06Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl FinancePack06Controller {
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
    fn f11_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl = FinancePack06Controller::new(SimPreset::PhillipsCurveUnemployment, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        let spec = ctrl.spec_text();
        let hash = FinancePack06Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack06Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(FinancePack06Controller::decode_share_hash("bad"), None);

        ctrl.apply_spec_str(
            "start_year=1960\nend_year=1969\npi_e_pct=15.0000\nbeta_slope=3.0000\nnairu_shift_pct=4.0000\nsplit_year=1983",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "start_year=1960\nend_year=1969\npi_e_pct=15.0000\nbeta_slope=3.0000\nnairu_shift_pct=4.0000\nsplit_year=1983"
        ));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("pi_e_pct=10.0000"));
        assert!(fixed.contains("beta_slope=2.0000"));
        assert!(fixed.contains("nairu_shift_pct=2.0000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("pi_e_pct", 3.25);
        ctrl.set_param("beta_slope", 0.65);
        ctrl.set_param("nairu_shift_pct", -0.50);
        ctrl.set_param("split_year", 1995.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("pi_e_pct") - 3.25).abs() < 1e-9);
        assert!((ctrl.param_value("beta_slope") - 0.65).abs() < 1e-9);
        assert!((ctrl.param_value("nairu_shift_pct") - (-0.50)).abs() < 1e-9);
        assert!((ctrl.param_value("split_year") - 1995.0).abs() < 1e-9);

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
        assert!(ctrl.metric_text().contains("FRED"));

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Post-Pandemic"));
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
    fn f12_controller_live_edit_sliders_share_hash_and_repair_work() {
        let mut ctrl = FinancePack06Controller::new(SimPreset::FederalDebtToGdpDynamics, false);
        assert!(ctrl.is_playing());
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        let spec = ctrl.spec_text();
        let hash = FinancePack06Controller::encode_share_hash(&spec);
        assert_eq!(
            FinancePack06Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );

        ctrl.apply_spec_str(
            "r_pct=15.0000\ng_pct=-95.0000\npb_pct=9.0000\nhorizon_yr=40\nb0_pct=300.0000",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "r_pct=15.0000\ng_pct=-95.0000\npb_pct=9.0000\nhorizon_yr=40\nb0_pct=300.0000"
        ));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("r_pct=12.0000"));
        assert!(fixed.contains("g_pct=-2.0000"));
        assert!(fixed.contains("pb_pct=6.0000"));
        assert!(fixed.contains("horizon_yr=30"));
        assert!(fixed.contains("b0_pct=250.0000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.apply_shared_spec(&fixed));

        ctrl.set_param("r_pct", 5.25);
        ctrl.set_param("g_pct", 3.75);
        ctrl.set_param("pb_pct", -1.50);
        ctrl.set_param("horizon_yr", 20.0);
        ctrl.set_param("unknown", 1.0);
        assert!((ctrl.param_value("r_pct") - 5.25).abs() < 1e-9);
        assert!((ctrl.param_value("g_pct") - 3.75).abs() < 1e-9);
        assert!((ctrl.param_value("pb_pct") - (-1.50)).abs() < 1e-9);
        assert!((ctrl.param_value("horizon_yr") - 20.0).abs() < 1e-9);

        ctrl.select_option(2);
        assert_eq!(ctrl.option_index(), 2);
        assert!(ctrl.scenario_label().contains("Volcker"));

        for _ in 0..8 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 8);
        assert!(ctrl.metric_text().contains("FRED"));

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("2010s"));
        ctrl.reset();
        assert_eq!(ctrl.steps(), 0);
    }
}
