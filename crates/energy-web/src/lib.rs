//! `energy-web`: 6 interactive Energy & Power Systems Canvas2D simulations.

#![deny(unsafe_code)]

pub mod nuclear;
pub mod otto;
pub mod phev;
pub mod photosynthesis;
pub mod solar;
pub mod stirling;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod render;

use crate::nuclear::NuclearReactorSim;
use crate::otto::IcEngineSim;
use crate::phev::PhevPowertrainSim;
use crate::photosynthesis::PhotosynthesisSim;
use crate::solar::SolarBatterySim;
use crate::stirling::StirlingEngineSim;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Supported `data-sim-preset` values for `energy-web`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnergyPreset {
    NuclearReactor,
    Photosynthesis,
    SolarBattery,
    IcEngine,
    PhevPowertrain,
    StirlingEngine,
}

impl EnergyPreset {
    /// Parses a `data-sim-preset` attribute string.
    #[must_use]
    pub fn from_attr(name: &str) -> Option<Self> {
        match name {
            "nuclear_reactor" => Some(Self::NuclearReactor),
            "photosynthesis" => Some(Self::Photosynthesis),
            "solar_battery" => Some(Self::SolarBattery),
            "ic_engine" => Some(Self::IcEngine),
            "phev_powertrain" => Some(Self::PhevPowertrain),
            "stirling_engine" => Some(Self::StirlingEngine),
            _ => None,
        }
    }

    /// Default label for the `[data-sim-scenario]` button.
    #[must_use]
    pub const fn default_scenario_label(self) -> &'static str {
        match self {
            Self::NuclearReactor => "SCRAM Rods",
            Self::Photosynthesis => "Canopy Shade",
            Self::SolarBattery => "Cloud Cover",
            Self::IcEngine => "High CR 13.5",
            Self::PhevPowertrain => "6% Hill Climb",
            Self::StirlingEngine => "High Th 1200 K",
        }
    }
}

/// Unified enum holding any of the 6 energy simulation engines.
#[derive(Debug, Clone)]
pub enum EnergySim {
    Nuclear(Box<NuclearReactorSim>),
    Photosynthesis(PhotosynthesisSim),
    Solar(SolarBatterySim),
    Otto(IcEngineSim),
    Phev(PhevPowertrainSim),
    Stirling(StirlingEngineSim),
}

impl EnergySim {
    #[must_use]
    pub fn from_preset(preset: EnergyPreset) -> Self {
        match preset {
            EnergyPreset::NuclearReactor => Self::Nuclear(Box::default()),
            EnergyPreset::Photosynthesis => Self::Photosynthesis(PhotosynthesisSim::new()),
            EnergyPreset::SolarBattery => Self::Solar(SolarBatterySim::new()),
            EnergyPreset::IcEngine => Self::Otto(IcEngineSim::new()),
            EnergyPreset::PhevPowertrain => Self::Phev(PhevPowertrainSim::new()),
            EnergyPreset::StirlingEngine => Self::Stirling(StirlingEngineSim::new()),
        }
    }

    #[must_use]
    pub const fn preset(&self) -> EnergyPreset {
        match self {
            Self::Nuclear(_) => EnergyPreset::NuclearReactor,
            Self::Photosynthesis(_) => EnergyPreset::Photosynthesis,
            Self::Solar(_) => EnergyPreset::SolarBattery,
            Self::Otto(_) => EnergyPreset::IcEngine,
            Self::Phev(_) => EnergyPreset::PhevPowertrain,
            Self::Stirling(_) => EnergyPreset::StirlingEngine,
        }
    }

    pub fn step(&mut self, dt: f64) {
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        match self {
            Self::Nuclear(s) => s.step(dt),
            Self::Photosynthesis(s) => s.step(dt),
            Self::Solar(s) => s.step(dt),
            Self::Otto(s) => s.step(dt),
            Self::Phev(s) => s.step(dt),
            Self::Stirling(s) => s.step(dt),
        }
    }

    pub fn reset(&mut self) {
        match self {
            Self::Nuclear(s) => s.reset(),
            Self::Photosynthesis(s) => s.reset(),
            Self::Solar(s) => s.reset(),
            Self::Otto(s) => s.reset(),
            Self::Phev(s) => s.reset(),
            Self::Stirling(s) => s.reset(),
        }
    }

    pub fn toggle_scenario(&mut self) -> &'static str {
        match self {
            Self::Nuclear(s) => s.toggle_scenario(),
            Self::Photosynthesis(s) => s.toggle_scenario(),
            Self::Solar(s) => s.toggle_scenario(),
            Self::Otto(s) => s.toggle_scenario(),
            Self::Phev(s) => s.toggle_scenario(),
            Self::Stirling(s) => s.toggle_scenario(),
        }
    }

    #[must_use]
    pub fn steps(&self) -> u64 {
        match self {
            Self::Nuclear(s) => s.steps,
            Self::Photosynthesis(s) => s.steps,
            Self::Solar(s) => s.steps,
            Self::Otto(s) => s.steps,
            Self::Phev(s) => s.steps,
            Self::Stirling(s) => s.steps,
        }
    }

    #[must_use]
    pub fn invariant_text(&self) -> String {
        match self {
            Self::Nuclear(s) => s.invariant_text(),
            Self::Photosynthesis(s) => s.invariant_text(),
            Self::Solar(s) => s.invariant_text(),
            Self::Otto(s) => s.invariant_text(),
            Self::Phev(s) => s.invariant_text(),
            Self::Stirling(s) => s.invariant_text(),
        }
    }

    #[must_use]
    pub fn metric_text(&self) -> String {
        match self {
            Self::Nuclear(s) => s.metric_text(),
            Self::Photosynthesis(s) => s.metric_text(),
            Self::Solar(s) => s.metric_text(),
            Self::Otto(s) => s.metric_text(),
            Self::Phev(s) => s.metric_text(),
            Self::Stirling(s) => s.metric_text(),
        }
    }
}

/// WASM entry point invoked automatically by `energy_boot.js`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    dom::mount_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_six_presets_parse_step_toggle_and_reset_cleanly() {
        let names = [
            "nuclear_reactor",
            "photosynthesis",
            "solar_battery",
            "ic_engine",
            "phev_powertrain",
            "stirling_engine",
        ];
        for name in names {
            let preset = EnergyPreset::from_attr(name);
            assert!(preset.is_some(), "missing preset {name}");
            if let Some(p) = preset {
                let mut sim = EnergySim::from_preset(p);
                sim.step(0.02);
                sim.step(f64::NAN);
                sim.step(f64::INFINITY);
                assert_eq!(sim.steps(), 1);
                let _ = sim.toggle_scenario();
                sim.step(0.02);
                assert!(!sim.invariant_text().is_empty());
                assert!(!sim.metric_text().is_empty());
                sim.reset();
                assert_eq!(sim.steps(), 0);
            }
        }
        assert!(EnergyPreset::from_attr("unknown_preset").is_none());
    }
}
