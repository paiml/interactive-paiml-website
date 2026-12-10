//! `cloud-web`: 3D Reusable Router/Fleet WebGL2 Cinema Stage (`aws-load-balancer-3d` evolved).

pub mod geometry;
pub mod math3d;
pub mod overlay;
pub mod rng;
pub mod sim;
pub mod skin;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod renderer;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// The page's loader script, `cloud_boot.js`. `examples/cloud_boot.rs` prints it.
pub const BOOT_JS: &str = "import init from \"./cloud_web.js\";\ninit();\n";

/// WASM entry point invoked automatically by `cloud_boot.js`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    dom::mount_all();
}
