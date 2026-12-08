//! Core `SimProduct` trait and optional capability facets (`CommandCap`, `ManifestCap`, `Camera3dCap`).

use crate::state::{CameraState, ContractError, SimStateV1};

/// Static metadata describing a simulation product.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ProductMeta {
    pub page_id: &'static str,
    pub title: &'static str,
    pub domain: &'static str,
    pub default_preset: &'static str,
}

/// Numeric parameter specification used to clamp untrusted `sim-state-v1` inputs.
#[derive(Clone, Debug, PartialEq)]
pub struct ControlSpec {
    pub key: &'static str,
    pub label: &'static str,
    pub min: f64,
    pub max: f64,
    pub step: f64,
    pub default: f64,
    pub unit: &'static str,
}

/// Falsifiable check result produced by a simulation product.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CheckResult {
    pub id: String,
    pub passed: bool,
    pub detail: String,
}

/// Core deterministic simulation contract shared across all domains.
pub trait SimProduct {
    fn meta(&self) -> ProductMeta;
    fn controls(&self) -> Vec<ControlSpec>;
    fn export_state(&self) -> SimStateV1;
    fn import_state(&mut self, state: &SimStateV1) -> Result<(), ContractError>;
    fn state_hash(&self) -> [u8; 32];
    fn step_tick(&mut self, dt_s: f64);
    fn checks(&self) -> Vec<CheckResult>;
}

/// Execution output returned by `CommandCap`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutput {
    pub exit_code: i32,
    pub stdout: String,
    pub stderr: String,
    pub gas_used: u32,
    pub fault: Option<String>,
}

/// Optional capability facet for Web OS / POSIX shell simulations.
pub trait CommandCap {
    fn exec_command(&mut self, line: &str) -> CommandOutput;
    fn terminal_cells(&self) -> Vec<String>;
}

/// Result of applying a declarative manifest to a `ManifestCap` product.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ManifestDiff {
    pub applied: Vec<String>,
    pub rejected: Vec<String>,
}

/// Optional capability facet for Kubernetes / MLOps declarative simulations.
pub trait ManifestCap {
    fn apply_manifest(&mut self, manifest: &str) -> Result<ManifestDiff, String>;
    fn export_manifest(&self) -> String;
}

/// Optional capability facet for 3D WebGL2 Maya-style camera simulations.
pub trait Camera3dCap {
    fn camera(&self) -> CameraState;
    fn set_camera(&mut self, cam: CameraState);
    fn orbit(&mut self, dyaw: f64, dpitch: f64);
    fn pan(&mut self, dx: f64, dy: f64);
    fn dolly(&mut self, delta: f64);
    fn reset_camera(&mut self);
}
