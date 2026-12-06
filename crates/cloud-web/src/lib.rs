//! `cloud-web`: 3D AWS Load Balancer & Little's Law WebGL2 simulation.

pub mod geometry;
pub mod math3d;
pub mod rng;
pub mod sim;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod renderer;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// WASM entry point invoked automatically by `cloud_boot.js`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    dom::mount_all();
}
