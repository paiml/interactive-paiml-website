//! Unified controller for `sim-pack-01-web` managing Coupled Oscillators, Conway's Game of Life, MDP Value Iteration, and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::coupled_oscillators::{
    project_and_recover as fix_coupled, CoupledOscillatorsSim, CoupledParams, CoupledScenario,
};
use crate::game_of_life::{
    project_and_recover as fix_life, GameOfLifeSim, LifeParams, LifeScenario,
};
use crate::mdp_value_iter::{
    project_and_recover as fix_mdp, MdpParams, MdpScenario, MdpValueIterSim,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    CoupledOscillators(Box<CoupledOscillatorsSim>),
    GameOfLife(Box<GameOfLifeSim>),
    MdpValueIter(Box<MdpValueIterSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::CoupledOscillators2d => Self::CoupledOscillators(Box::new(
                CoupledOscillatorsSim::new(CoupledScenario::Beating),
            )),
            SimPreset::GameOfLife2d => {
                Self::GameOfLife(Box::new(GameOfLifeSim::new(LifeScenario::GliderGun)))
            }
            SimPreset::MdpValueIteration => {
                Self::MdpValueIter(Box::new(MdpValueIterSim::new(MdpScenario::ClassicGrid)))
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::CoupledOscillators(s) => s.reset(),
            Self::GameOfLife(s) => s.reset(),
            Self::MdpValueIter(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::CoupledOscillators(s) => s.cycle_scenario(),
            Self::GameOfLife(s) => s.cycle_scenario(),
            Self::MdpValueIter(s) => s.cycle_scenario(),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::CoupledOscillators(s) => s.scenario.label(),
            Self::GameOfLife(s) => s.scenario.label(),
            Self::MdpValueIter(s) => s.scenario.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::CoupledOscillators(s) => CoupledParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::GameOfLife(s) => LifeParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::MdpValueIter(s) => MdpParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::CoupledOscillators(s) => s.params.bounds_valid(),
            Self::GameOfLife(s) => s.params.bounds_valid(),
            Self::MdpValueIter(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::CoupledOscillators(s) => s.invariant_ok(),
            Self::GameOfLife(s) => s.invariant_ok(),
            Self::MdpValueIter(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::CoupledOscillators(s) => {
                let mut p = s.params;
                fix_coupled(&mut p, s);
                p.to_spec()
            }
            Self::GameOfLife(s) => {
                let mut p = s.params;
                fix_life(&mut p, s);
                p.to_spec()
            }
            Self::MdpValueIter(s) => {
                let mut p = s.params;
                fix_mdp(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::CoupledOscillators(s) => s.params.to_spec(),
            Self::GameOfLife(s) => s.params.to_spec(),
            Self::MdpValueIter(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::CoupledOscillators(s) => s.invariant_text(),
            Self::GameOfLife(s) => s.invariant_text(),
            Self::MdpValueIter(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::CoupledOscillators(s) => s.metric_text(),
            Self::GameOfLife(s) => s.metric_text(),
            Self::MdpValueIter(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::CoupledOscillators(s) => s.steps,
            Self::GameOfLife(s) => s.steps,
            Self::MdpValueIter(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::CoupledOscillators(s) => s.step(dt_sec),
            Self::GameOfLife(s) => s.step(dt_sec),
            Self::MdpValueIter(s) => s.step(dt_sec),
        }
    }
}

pub struct SimPack01Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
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

    /// Apply a URL-shared `#p=` spec: initialize the dynamical state on the verified manifold when bounds are valid.
    pub fn apply_shared_spec(&mut self, raw: &str) -> bool {
        self.apply_spec_str(raw);
        if self.spec_error.is_none() && self.sim.bounds_valid() && !self.sim.invariant_ok() {
            let _ = self.sim.fix_and_recover();
            self.dirty = true;
            return true;
        }
        false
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
        if let Some(err) = &self.spec_error {
            format!("FALSIFIED: spec parse error ({err})")
        } else {
            self.sim.invariant_text()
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
        assert_eq!(ctrl.steps(), 30);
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

    #[test]
    fn game_of_life_controller_live_edit_and_recovery_work() {
        let mut ctrl = SimPack01Controller::new(SimPreset::GameOfLife2d, false);
        assert!(ctrl.spec_text().contains("born_mask=8"));
        assert!(ctrl.invariant_text().starts_with("OK: B3/S23"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        ctrl.apply_spec_str("born_mask=1024\nsurvive_mask=12\ntick_hz=12\ngrid_w=48\ngrid_h=28");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("born_mask=8"));
        assert!(ctrl.invariant_text().starts_with("OK: B3/S23"));

        for _ in 0..20 {
            ctrl.advance_frame(0.05);
        }
        assert!(ctrl.steps() > 0);
        assert!(ctrl.metric_text().contains("GEN"));
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "Scenario: R-Pentomino");
        ctrl.reset();
    }

    #[test]
    fn mdp_controller_live_edit_and_banach_recovery_work() {
        let mut ctrl = SimPack01Controller::new(SimPreset::MdpValueIteration, false);
        assert!(ctrl.spec_text().contains("gamma=0.900"));
        assert!(ctrl.invariant_text().starts_with("OK: gamma=0.900 < 1"));
        assert!(ctrl.sim.bounds_valid());
        assert!(ctrl.sim.invariant_ok());

        ctrl.apply_spec_str(
            "gamma=1.050\nslip_prob=0.200\nstep_cost=-0.040\ngoal_reward=1.000\nsweeps_hz=6",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("gamma=0.990"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        assert!(
            ctrl.apply_shared_spec(
                "gamma=0.950\nslip_prob=0.200\nstep_cost=-0.040\ngoal_reward=1.000\nsweeps_hz=6"
            ) || ctrl.invariant_text().starts_with("OK:")
        );

        for _ in 0..30 {
            ctrl.advance_frame(0.05);
        }
        assert_eq!(ctrl.steps(), 30);
        assert!(ctrl.metric_text().contains("SWEEP"));
        ctrl.cycle_scenario();
        assert_eq!(ctrl.scenario_label(), "Scenario: Stochastic Cliff Walk");
        ctrl.reset();
    }
}
