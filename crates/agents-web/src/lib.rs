//! 3D WebGL2 Agentic Coding Orchestration DAG & Gate FSM WASM visualizer.
//!
//! Pure-Rust core (`dag`, `shaders`) compiles and unit-tests natively on Linux;
//! `#[cfg(target_arch = "wasm32")]` modules (`webgl`, `dom`) drive the browser
//! `<canvas data-sim-preset="agentic_coding">` / `[data-agents-canvas]` mount.

pub mod dag;
pub mod shaders;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod webgl;

pub use dag::{
    build_edge_ribbons, capped_dpr, generate_uv_sphere, verify_dag_acyclic, AgentsController,
    Camera3D, EdgeRibbonMesh, GateOutcome, NodeId, SphereMesh, TaskFsm, TaskPhase, Xorshift64,
    DEFAULT_READOUT_INTERVAL_MS, FORWARD_EDGES, INSTANCE_FLOATS, MAX_DPR, NODE_COUNT,
    RIBBON_VERTEX_FLOATS, SPHERE_VERTEX_FLOATS,
};
pub use shaders::{
    NODE_FRAGMENT_SHADER, NODE_VERTEX_SHADER, RIBBON_FRAGMENT_SHADER, RIBBON_VERTEX_SHADER,
};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "agents_web.js";

/// Generate the 2-line ES module boot script (`agents_boot.js`).
pub fn boot_js(loader_filename: &str) -> Result<String, String> {
    let stem = loader_filename
        .strip_suffix(".js")
        .or_else(|| loader_filename.strip_suffix(".mjs"))
        .ok_or_else(|| {
            format!("invalid loader filename {loader_filename:?}: must end with .js or .mjs")
        })?;

    if stem.is_empty()
        || loader_filename.starts_with('.')
        || loader_filename.contains("..")
        || !loader_filename
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err(format!(
            "invalid loader filename {loader_filename:?}: must match [A-Za-z0-9._-]+ with non-empty stem"
        ));
    }

    Ok(format!(
        "import init from \"./{loader_filename}\";\ninit();\n"
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_js_emits_two_line_module_and_rejects_bad_filenames() {
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("default loader valid");
        assert_eq!(js, "import init from \"./agents_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
    }
}
