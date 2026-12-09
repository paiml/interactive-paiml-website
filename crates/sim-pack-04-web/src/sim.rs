//! Unified controller for `sim-pack-04-web` managing Spatial SEIR Grid, 2D Heat Plate, SDF Raymarcher, and apr-editor recovery.

use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::heat_equation::{
    project_and_recover as fix_heat, HeatEquationSim, HeatParams, HeatScenario,
};
use crate::raymarch_sdf::{project_and_recover as fix_sdf, RaymarchSdfSim, SdfParams, SdfScenario};
use crate::spatial_seir::{
    project_and_recover as fix_spatial_seir, SeirParams, SeirScenario, SpatialSeirSim,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    SpatialSeir(Box<SpatialSeirSim>),
    HeatPlate(Box<HeatEquationSim>),
    RaymarchSdf(Box<RaymarchSdfSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::EpidemicSeirSpatial => {
                Self::SpatialSeir(Box::new(SpatialSeirSim::new(SeirScenario::CentralOutbreak)))
            }
            SimPreset::HeatEquation2d => Self::HeatPlate(Box::new(HeatEquationSim::new(
                HeatScenario::HotCenterColdRim,
            ))),
            SimPreset::RaymarchSdf3d => {
                Self::RaymarchSdf(Box::new(RaymarchSdfSim::new(SdfScenario::BlendedOrbs)))
            }
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::SpatialSeir(s) => s.reset(),
            Self::HeatPlate(s) => s.reset(),
            Self::RaymarchSdf(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::SpatialSeir(s) => s.cycle_scenario(),
            Self::HeatPlate(s) => s.cycle_scenario(),
            Self::RaymarchSdf(s) => s.cycle_scenario(),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::SpatialSeir(s) => s.scenario.label(),
            Self::HeatPlate(s) => s.scenario.label(),
            Self::RaymarchSdf(s) => s.scenario.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::SpatialSeir(s) => SeirParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::HeatPlate(s) => HeatParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::RaymarchSdf(s) => SdfParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::SpatialSeir(s) => s.params.bounds_valid(),
            Self::HeatPlate(s) => s.params.bounds_valid(),
            Self::RaymarchSdf(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::SpatialSeir(s) => s.invariant_ok(),
            Self::HeatPlate(s) => s.invariant_ok(),
            Self::RaymarchSdf(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::SpatialSeir(s) => {
                let mut p = s.params;
                fix_spatial_seir(&mut p, s);
                p.to_spec()
            }
            Self::HeatPlate(s) => {
                let mut p = s.params;
                fix_heat(&mut p, s);
                p.to_spec()
            }
            Self::RaymarchSdf(s) => {
                let mut p = s.params;
                fix_sdf(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::SpatialSeir(s) => s.params.to_spec(),
            Self::HeatPlate(s) => s.params.to_spec(),
            Self::RaymarchSdf(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::SpatialSeir(s) => s.invariant_text(),
            Self::HeatPlate(s) => s.invariant_text(),
            Self::RaymarchSdf(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::SpatialSeir(s) => s.metric_text(),
            Self::HeatPlate(s) => s.metric_text(),
            Self::RaymarchSdf(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::SpatialSeir(s) => s.steps,
            Self::HeatPlate(s) => s.steps,
            Self::RaymarchSdf(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::SpatialSeir(s) => s.step(dt_sec),
            Self::HeatPlate(s) => s.step(dt_sec),
            Self::RaymarchSdf(s) => s.step(dt_sec),
        }
    }
}

pub struct SimPack04Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl SimPack04Controller {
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

    /// Apply a URL-shared `#p=` spec and return whether the resulting state lies on the verified manifold.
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
        if bytes.len() > crate::common::MAX_SPEC_BYTES {
            return None;
        }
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
    fn controller_drives_spatial_seir_live_edit_and_recovery() {
        let mut ctrl = SimPack04Controller::new(SimPreset::EpidemicSeirSpatial, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK: S+E+I+R=1.000"));

        let spec = ctrl.spec_text();
        let hash = SimPack04Controller::encode_share_hash(&spec);
        assert_eq!(
            SimPack04Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(SimPack04Controller::decode_share_hash("bad"), None);
        let huge_payload = "x".repeat(crate::common::MAX_SPEC_BYTES + 1);
        let huge_hash = SimPack04Controller::encode_share_hash(&huge_payload);
        assert_eq!(SimPack04Controller::decode_share_hash(&huge_hash), None);

        ctrl.apply_spec_str("beta=-0.200\nsigma=0.320\ngamma=0.140\ndiff=0.800\ndt=0.450");
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(
            !ctrl.apply_shared_spec("beta=-0.200\nsigma=0.320\ngamma=0.140\ndiff=0.800\ndt=0.450")
        );

        let shifted = "beta=0.600\nsigma=0.300\ngamma=0.150\ndiff=0.160\ndt=0.250";
        assert!(ctrl.apply_shared_spec(shifted));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.spec_text().contains("beta=0.600"));

        ctrl.apply_spec_str("beta=-0.200\nsigma=0.320\ngamma=0.140\ndiff=0.800\ndt=0.450");
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("beta=0.000"));
        assert!(ctrl.invariant_text().starts_with("OK: S+E+I+R=1.000"));

        ctrl.apply_spec_str("broken");
        assert!(ctrl
            .invariant_text()
            .starts_with("FALSIFIED: spec parse error"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..30 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 30);
        assert!(ctrl.should_render());
        ctrl.mark_rendered();
        assert!(!ctrl.should_render());
        assert!(ctrl.metric_text().contains("S="));

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Twin-Hub"));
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
    fn controller_drives_heat_plate_live_edit_and_recovery() {
        let mut ctrl = SimPack04Controller::new(SimPreset::HeatEquation2d, false);
        assert!(ctrl.invariant_text().starts_with("OK: 4r="));
        assert!(ctrl.spec_text().contains("alpha=0.180"));
        assert!(
            ctrl.apply_shared_spec("alpha=0.200\ndt=0.500\ndx=1.000\nt_min=0.000\nt_max=100.000")
        );
        assert!(
            !ctrl.apply_shared_spec("alpha=0.900\ndt=0.500\ndx=1.000\nt_min=0.000\nt_max=100.000")
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("alpha=0.500"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        for _ in 0..10 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 10);
        assert!(ctrl.metric_text().contains("mean="));
        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Split Dipole"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
    }

    #[test]
    fn controller_drives_raymarch_sdf_live_edit_and_recovery() {
        let mut ctrl = SimPack04Controller::new(SimPreset::RaymarchSdf3d, false);
        assert!(ctrl.invariant_text().starts_with("OK: step=0.900"));
        assert!(ctrl.spec_text().contains("step_mult=0.900"));
        assert!(ctrl.apply_shared_spec("step_mult=1.000\nradius=0.900\nblend=0.400\nspin=0.600"));
        assert!(!ctrl.apply_shared_spec("step_mult=1.600\nradius=0.900\nblend=0.400\nspin=0.600"));
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("step_mult=1.000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

        ctrl.advance_frame(1.0 / 60.0);
        assert_eq!(ctrl.steps(), 1);
        assert!(ctrl.metric_text().contains("rays="));
        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Ring & Cube"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
    }
}
