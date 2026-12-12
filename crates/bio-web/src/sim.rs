//! Unified controller dispatching the three bioinformatics & drug discovery presets.

use crate::dna::{DnaScenario, DnaSim};
use crate::enzyme::{EnzymeSim, InhibitorMode};
use crate::pkpd::{PkPdScenario, PkPdSim};

/// Minimum and maximum clamped device pixel ratio.
pub const MIN_DPR: f64 = 1.0;
pub const MAX_DPR: f64 = 2.0;

/// Default throttle interval (ms) between DOM text readout updates.
pub const DEFAULT_READOUT_INTERVAL_MS: f64 = 120.0;

/// Clamp browser `devicePixelRatio` safely to `[1.0, 2.0]` with finiteness guard.
#[must_use]
pub fn clamped_dpr(raw_dpr: f64) -> f64 {
    if !raw_dpr.is_finite() || raw_dpr <= 0.0 {
        return MIN_DPR;
    }
    raw_dpr.clamp(MIN_DPR, MAX_DPR)
}

/// Supported `data-sim-preset` values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BioPreset {
    DnaAlignment,
    PkPdDosing,
    EnzymeKinetics,
}

impl BioPreset {
    /// Parse the `data-sim-preset` attribute string.
    #[must_use]
    pub fn from_attr(attr: &str) -> Option<Self> {
        match attr.trim() {
            "dna_alignment" => Some(Self::DnaAlignment),
            "pkpd_dosing" => Some(Self::PkPdDosing),
            "enzyme_kinetics" => Some(Self::EnzymeKinetics),
            _ => None,
        }
    }

    /// Canonical `data-sim-preset` attribute string.
    #[must_use]
    pub const fn as_attr(self) -> &'static str {
        match self {
            Self::DnaAlignment => "dna_alignment",
            Self::PkPdDosing => "pkpd_dosing",
            Self::EnzymeKinetics => "enzyme_kinetics",
        }
    }
}

/// Active simulation variant owned by a mounted canvas.
#[derive(Debug, Clone)]
pub enum BioSimKind {
    Dna(DnaSim),
    PkPd(PkPdSim),
    Enzyme(EnzymeSim),
}

/// Stateful controller for a single mounted canvas instance.
#[derive(Debug, Clone)]
pub struct BioController {
    pub sim: BioSimKind,
    playing: bool,
    reduced_motion: bool,
    dirty: bool,
    last_readout_ms: f64,
}

impl BioController {
    /// Construct a controller for the given preset and reduced-motion preference.
    #[must_use]
    pub fn new(preset: BioPreset, reduced_motion: bool) -> Self {
        let sim = match preset {
            BioPreset::DnaAlignment => BioSimKind::Dna(DnaSim::new(DnaScenario::HbbSickleSnp)),
            BioPreset::PkPdDosing => BioSimKind::PkPd(PkPdSim::new(PkPdScenario::OralMaintenance)),
            BioPreset::EnzymeKinetics => {
                BioSimKind::Enzyme(EnzymeSim::new(InhibitorMode::Competitive))
            }
        };
        Self {
            sim,
            playing: !reduced_motion,
            reduced_motion,
            dirty: true,
            last_readout_ms: -DEFAULT_READOUT_INTERVAL_MS,
        }
    }

    /// Whether the simulation is currently playing.
    #[must_use]
    pub const fn is_playing(&self) -> bool {
        self.playing
    }

    /// Whether `prefers-reduced-motion: reduce` is active.
    #[must_use]
    pub const fn is_reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    /// Toggle play/pause state.
    pub fn toggle_play(&mut self) {
        self.playing = !self.playing;
        self.dirty = true;
    }

    /// Reset simulation state to `t = 0`.
    pub fn reset(&mut self) {
        match &mut self.sim {
            BioSimKind::Dna(s) => s.reset(),
            BioSimKind::PkPd(s) => s.reset(),
            BioSimKind::Enzyme(s) => s.reset(),
        }
        self.dirty = true;
    }

    /// Cycle the teaching scenario (SNP / loading dose / inhibitor mode).
    pub fn next_scenario(&mut self) {
        match &mut self.sim {
            BioSimKind::Dna(s) => s.next_scenario(),
            BioSimKind::PkPd(s) => s.next_scenario(),
            BioSimKind::Enzyme(s) => s.next_scenario(),
        }
        self.dirty = true;
    }

    /// Advance one animation frame if playing.
    pub fn advance_frame(&mut self, dt_sec: f64) {
        if !self.playing || !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let clamped_dt = dt_sec.clamp(0.0, 0.1);
        match &mut self.sim {
            BioSimKind::Dna(s) => s.step(clamped_dt),
            BioSimKind::PkPd(s) => s.step(clamped_dt),
            BioSimKind::Enzyme(s) => s.step(clamped_dt),
        }
        self.dirty = true;
    }

    /// Whether a redraw is needed.
    #[must_use]
    pub const fn should_render(&self) -> bool {
        self.dirty
    }

    /// Mark frame rendered.
    pub fn mark_rendered(&mut self) {
        self.dirty = false;
    }

    /// Check and record readout throttle timestamp.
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

    /// Step counter for `[data-sim-steps]`.
    #[must_use]
    pub const fn steps(&self) -> u64 {
        match &self.sim {
            BioSimKind::Dna(s) => s.steps,
            BioSimKind::PkPd(s) => s.steps,
            BioSimKind::Enzyme(s) => s.steps,
        }
    }

    /// Invariant readout for `[data-sim-invariant]`.
    #[must_use]
    pub fn invariant_text(&self) -> String {
        match &self.sim {
            BioSimKind::Dna(s) => s.invariant_text(),
            BioSimKind::PkPd(s) => s.invariant_text(),
            BioSimKind::Enzyme(s) => s.invariant_text(),
        }
    }

    /// Short scenario label for `[data-sim-scenario]` button synchronization.
    #[must_use]
    pub const fn scenario_label(&self) -> &'static str {
        match &self.sim {
            BioSimKind::Dna(s) => s.scenario.label(),
            BioSimKind::PkPd(s) => s.scenario.label(),
            BioSimKind::Enzyme(s) => s.mode.label(),
        }
    }

    /// Metric readout for `[data-sim-metric]`.
    #[must_use]
    pub fn metric_text(&self) -> String {
        match &self.sim {
            BioSimKind::Dna(s) => s.metric_text(),
            BioSimKind::PkPd(s) => s.metric_text(),
            BioSimKind::Enzyme(s) => s.metric_text(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preset_parsing_round_trips() {
        for preset in [
            BioPreset::DnaAlignment,
            BioPreset::PkPdDosing,
            BioPreset::EnzymeKinetics,
        ] {
            assert_eq!(BioPreset::from_attr(preset.as_attr()), Some(preset));
        }
        assert_eq!(BioPreset::from_attr("unknown"), None);
    }

    #[test]
    fn dpr_clamping_handles_edge_values() {
        assert!((clamped_dpr(f64::NAN) - 1.0).abs() < 1e-12);
        assert!((clamped_dpr(f64::INFINITY) - 1.0).abs() < 1e-12);
        assert!((clamped_dpr(-2.0) - 1.0).abs() < 1e-12);
        assert!((clamped_dpr(0.5) - 1.0).abs() < 1e-12);
        assert!((clamped_dpr(1.5) - 1.5).abs() < 1e-12);
        assert!((clamped_dpr(3.0) - 2.0).abs() < 1e-12);
    }

    #[test]
    fn controller_advances_toggles_resets_and_cycles() {
        for preset in [
            BioPreset::DnaAlignment,
            BioPreset::PkPdDosing,
            BioPreset::EnzymeKinetics,
        ] {
            let mut ctrl = BioController::new(preset, false);
            assert!(ctrl.is_playing());
            ctrl.advance_frame(0.05);
            assert!(ctrl.steps() > 0);
            assert!(!ctrl.invariant_text().contains("VIOLATION"));
            assert!(!ctrl.metric_text().is_empty());

            ctrl.toggle_play();
            assert!(!ctrl.is_playing());
            let prev = ctrl.steps();
            ctrl.advance_frame(0.05);
            assert_eq!(ctrl.steps(), prev);

            ctrl.next_scenario();
            assert_eq!(ctrl.steps(), 0);
            ctrl.toggle_play();
            ctrl.advance_frame(0.05);
            assert!(ctrl.steps() > 0);
            ctrl.reset();
            assert_eq!(ctrl.steps(), 0);
        }
    }

    #[test]
    fn pkpd_controller_reaches_horizon_and_resets_cleanly() {
        let mut ctrl = BioController::new(BioPreset::PkPdDosing, false);
        let mut reached_horizon = false;
        let mut reset_after_horizon = false;

        for _ in 0..500 {
            ctrl.advance_frame(0.05);
            if let BioSimKind::PkPd(ref pk) = ctrl.sim {
                if pk.state.time_hr >= crate::pkpd::HORIZON_HR - 1e-9 {
                    reached_horizon = true;
                } else if reached_horizon && pk.state.time_hr < 1.0 {
                    reset_after_horizon = true;
                }
                assert!(pk.state.invariants_hold());
            }
        }

        assert!(reached_horizon, "PK/PD must reach 48h horizon");
        assert!(
            reset_after_horizon,
            "PK/PD must reset back to t=0 after hold instead of freezing at 48h"
        );
    }
}

#[cfg(test)]
mod dpr_threshold_pins {
    use super::*;

    #[test]
    fn clamped_dpr_pins_min_and_max_thresholds() {
        assert!((clamped_dpr(0.95) - 1.0).abs() < 1e-12);
        assert!((clamped_dpr(1.05) - 1.05).abs() < 1e-12);
        assert!((clamped_dpr(1.9) - 1.9).abs() < 1e-12);
        assert!((clamped_dpr(2.1) - 2.0).abs() < 1e-12);
    }
}
