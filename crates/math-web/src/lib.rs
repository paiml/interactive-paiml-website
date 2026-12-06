//! Interactive `Canvas2D` WASM visual proofs for 3 landmark mathematical
//! breakthroughs:
//! - `aperiodic_monotile` — Smith–Myers–Kaplan–Goodman-Strauss (2023)
//! - `pfr_lean4` — Gowers–Green–Manners–Tao Polynomial Freiman–Ruzsa (2023)
//! - `busy_beaver_5` — Marxen–Buntrock 5-state TM (`bbchallenge`, Coq 2024)

pub mod math_core;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod render2d;

pub use math_core::{
    capped_dpr, ActiveMathSim, BusyBeaver5Sim, MathController, MathPreset, MonotileSim, PfrSim,
    TilePoly, DEFAULT_READOUT_INTERVAL_MS, MAX_DPR,
};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "math_web.js";

/// Generate the 2-line ES module boot script (`math_boot.js`).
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
        assert_eq!(js, "import init from \"./math_web.js\";\ninit();\n");
        assert!(boot_js("").is_err());
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js(".js").is_err());
    }
}
