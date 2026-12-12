//! `group-by-bars-web`: a generic WebGL2 WASM scene. Rows fall into keyed groups, the bars
//! grow to each group's count, sum or mean, the bars sort, and one group can be highlighted.
//!
//! The scene is parameterised by a JSON payload carried in a `data-sim-data` attribute on
//! `[data-sim-root]`. The pure modules (`payload`, `scene`, `boot`) hold all the logic and
//! are covered by host tests; `wasm` is the thin WebGL2 and DOM driver.

pub mod boot;
pub mod payload;
pub mod scene;

#[cfg(target_arch = "wasm32")]
mod wasm;

/// Default `wasm-bindgen --target web` loader file name.
pub const DEFAULT_LOADER_FILENAME: &str = "group_by_bars_web.js";
