//! Unified controller for `sim-pack-03-web` managing Brachistochrone Race, Mandelbrot & Julia Explorer, A* vs Dijkstra Maze Lab, and apr-editor recovery.

use crate::astar_dijkstra::{
    project_and_recover as fix_astar_dijkstra, AstarDijkstraSim, AstarParams, AstarScenario,
};
use crate::brachistochrone::{
    project_and_recover as fix_brachistochrone, BrachistochroneParams, BrachistochroneScenario,
    BrachistochroneSim,
};
use crate::common::{base64url_decode, base64url_encode, SimPreset};
use crate::mandelbrot::{
    project_and_recover as fix_mandelbrot, MandelbrotParams, MandelbrotScenario, MandelbrotSim,
};

pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 100.0;

#[derive(Clone, Debug)]
pub enum SimKind {
    Brachistochrone(Box<BrachistochroneSim>),
    Mandelbrot(Box<MandelbrotSim>),
    AstarDijkstra(Box<AstarDijkstraSim>),
}

impl SimKind {
    pub fn new(preset: SimPreset) -> Self {
        match preset {
            SimPreset::BrachistochroneLab => Self::Brachistochrone(Box::new(
                BrachistochroneSim::new(BrachistochroneScenario::ClassicRace),
            )),
            SimPreset::MandelbrotZoom => Self::Mandelbrot(Box::new(MandelbrotSim::new(
                MandelbrotScenario::MandelbrotSeahorse,
            ))),
            SimPreset::AstarDijkstraLab => Self::AstarDijkstra(Box::new(AstarDijkstraSim::new(
                AstarScenario::WeightedSwamp,
            ))),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::Brachistochrone(s) => s.reset(),
            Self::Mandelbrot(s) => s.reset(),
            Self::AstarDijkstra(s) => s.reset(),
        }
    }

    pub fn cycle_scenario(&mut self) {
        match self {
            Self::Brachistochrone(s) => s.cycle_scenario(),
            Self::Mandelbrot(s) => s.cycle_scenario(),
            Self::AstarDijkstra(s) => s.cycle_scenario(),
        }
    }

    pub fn scenario_label(&self) -> &'static str {
        match self {
            Self::Brachistochrone(s) => s.scenario.label(),
            Self::Mandelbrot(s) => s.scenario.label(),
            Self::AstarDijkstra(s) => s.scenario.label(),
        }
    }

    pub fn apply_spec_str(&mut self, raw: &str) -> Result<(), String> {
        match self {
            Self::Brachistochrone(s) => {
                BrachistochroneParams::from_spec(raw).map(|p| s.apply_params(p))
            }
            Self::Mandelbrot(s) => MandelbrotParams::from_spec(raw).map(|p| s.apply_params(p)),
            Self::AstarDijkstra(s) => AstarParams::from_spec(raw).map(|p| s.apply_params(p)),
        }
    }

    pub fn bounds_valid(&self) -> bool {
        match self {
            Self::Brachistochrone(s) => s.params.bounds_valid(),
            Self::Mandelbrot(s) => s.params.bounds_valid(),
            Self::AstarDijkstra(s) => s.params.bounds_valid(),
        }
    }

    pub fn invariant_ok(&self) -> bool {
        match self {
            Self::Brachistochrone(s) => s.invariant_ok(),
            Self::Mandelbrot(s) => s.invariant_ok(),
            Self::AstarDijkstra(s) => s.invariant_ok(),
        }
    }

    pub fn fix_and_recover(&mut self) -> String {
        match self {
            Self::Brachistochrone(s) => {
                let mut p = s.params;
                fix_brachistochrone(&mut p, s);
                p.to_spec()
            }
            Self::Mandelbrot(s) => {
                let mut p = s.params;
                fix_mandelbrot(&mut p, s);
                p.to_spec()
            }
            Self::AstarDijkstra(s) => {
                let mut p = s.params;
                fix_astar_dijkstra(&mut p, s);
                p.to_spec()
            }
        }
    }

    pub fn spec_text(&self) -> String {
        match self {
            Self::Brachistochrone(s) => s.params.to_spec(),
            Self::Mandelbrot(s) => s.params.to_spec(),
            Self::AstarDijkstra(s) => s.params.to_spec(),
        }
    }

    pub fn invariant_text(&self) -> String {
        match self {
            Self::Brachistochrone(s) => s.invariant_text(),
            Self::Mandelbrot(s) => s.invariant_text(),
            Self::AstarDijkstra(s) => s.invariant_text(),
        }
    }

    pub fn metric_text(&self) -> String {
        match self {
            Self::Brachistochrone(s) => s.metric_text(),
            Self::Mandelbrot(s) => s.metric_text(),
            Self::AstarDijkstra(s) => s.metric_text(),
        }
    }

    pub fn steps(&self) -> u64 {
        match self {
            Self::Brachistochrone(s) => s.steps,
            Self::Mandelbrot(s) => s.steps,
            Self::AstarDijkstra(s) => s.steps,
        }
    }

    pub fn step(&mut self, dt_sec: f64) {
        match self {
            Self::Brachistochrone(s) => s.step(dt_sec),
            Self::Mandelbrot(s) => s.step(dt_sec),
            Self::AstarDijkstra(s) => s.step(dt_sec),
        }
    }
}

pub struct SimPack03Controller {
    pub preset: SimPreset,
    pub sim: SimKind,
    pub spec_error: Option<String>,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl SimPack03Controller {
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

    /// Apply a URL-shared `#p=` spec while preserving valid live edits on the conservative surface.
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
    fn controller_drives_brachistochrone_live_edit_and_recovery() {
        let mut ctrl = SimPack03Controller::new(SimPreset::BrachistochroneLab, false);
        assert!(ctrl.is_playing());
        assert!(!ctrl.is_reduced_motion());
        assert!(ctrl.invariant_text().starts_with("OK: T_cyc="));

        let spec = ctrl.spec_text();
        let hash = SimPack03Controller::encode_share_hash(&spec);
        assert_eq!(
            SimPack03Controller::decode_share_hash(&hash).as_deref(),
            Some(spec.as_str())
        );
        assert_eq!(SimPack03Controller::decode_share_hash("bad"), None);
        let huge_payload = "x".repeat(crate::common::MAX_SPEC_BYTES + 1);
        let huge_hash = SimPack03Controller::encode_share_hash(&huge_payload);
        assert_eq!(SimPack03Controller::decode_share_hash(&huge_hash), None);

        ctrl.apply_spec_str(
            "gravity=9.810\nspan_x=5.000\ndrop_y=2.500\ncurvature=0.200\nfriction=-0.200",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "gravity=9.810\nspan_x=5.000\ndrop_y=2.500\ncurvature=0.200\nfriction=-0.200"
        ));

        nudge_sim_for_test(&mut ctrl.sim);
        let shifted = "gravity=15.000\nspan_x=6.000\ndrop_y=3.000\ncurvature=1.040\nfriction=0.000";
        assert!(ctrl.apply_shared_spec(shifted));
        assert!(ctrl.invariant_text().starts_with("OK:"));
        assert!(ctrl.spec_text().contains("curvature=1.040"));

        ctrl.apply_spec_str(
            "gravity=9.810\nspan_x=5.000\ndrop_y=2.500\ncurvature=0.200\nfriction=-0.200",
        );
        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("curvature=1.000"));
        assert!(fixed.contains("friction=0.000"));
        assert!(ctrl.invariant_text().starts_with("OK:"));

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
        assert!(ctrl.metric_text().contains("T_cyc="));

        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Deep Tautochrone"));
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
    fn controller_drives_mandelbrot_live_edit_and_recovery() {
        let mut ctrl = SimPack03Controller::new(SimPreset::MandelbrotZoom, false);
        assert!(ctrl.invariant_text().starts_with("OK: |z|>2.000"));
        assert!(ctrl.spec_text().contains("escape_radius=4.000"));

        ctrl.apply_spec_str(
            "escape_radius=1.200\ncenter_x=-0.550\ncenter_y=0.000\nzoom=1.000\nmax_iter=64",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "escape_radius=1.200\ncenter_x=-0.550\ncenter_y=0.000\nzoom=1.000\nmax_iter=64"
        ));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("escape_radius=2.000"));
        assert!(ctrl.invariant_text().starts_with("OK: |z|>2.000"));
        assert!(ctrl.apply_shared_spec(&fixed));

        for _ in 0..18 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 18);
        assert!(ctrl.metric_text().contains("zoom="));
        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Julia"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
        nudge_sim_for_test(&mut ctrl.sim);
    }

    #[test]
    fn controller_drives_astar_dijkstra_live_edit_and_recovery() {
        let mut ctrl = SimPack03Controller::new(SimPreset::AstarDijkstraLab, false);
        assert!(ctrl.invariant_text().starts_with("OK: w=1.000"));
        assert!(ctrl.spec_text().contains("w=1.000"));

        ctrl.apply_spec_str(
            "w=2.500\nstep_cost=1.000\nmud_cost=4.000\nsteps_hz=18.000\nmax_expansions=200",
        );
        assert!(ctrl.invariant_text().starts_with("FALSIFIED:"));
        assert!(!ctrl.apply_shared_spec(
            "w=2.500\nstep_cost=1.000\nmud_cost=4.000\nsteps_hz=18.000\nmax_expansions=200"
        ));

        let fixed = ctrl.fix_and_recover();
        assert!(fixed.contains("w=1.000"));
        assert!(ctrl.invariant_text().starts_with("OK: w=1.000"));
        assert!(ctrl.apply_shared_spec(&fixed));

        for _ in 0..24 {
            ctrl.advance_frame(1.0 / 60.0);
        }
        assert_eq!(ctrl.steps(), 24);
        assert!(ctrl.metric_text().contains("A* cost="));
        ctrl.cycle_scenario();
        assert!(ctrl.scenario_label().contains("Concave"));
        ctrl.reset();
        assert!(ctrl.invariant_text().starts_with("OK:"));
        nudge_sim_for_test(&mut ctrl.sim);
    }

    fn nudge_sim_for_test(sim: &mut SimKind) {
        match sim {
            SimKind::Brachistochrone(s) => s.beads[0].v = 25.0,
            SimKind::Mandelbrot(m) => m.steps = m.steps.saturating_add(1),
            SimKind::AstarDijkstra(a) => a.steps = a.steps.saturating_add(1),
        }
    }
}
