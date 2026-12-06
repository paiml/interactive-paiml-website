//! `bio-web`: 3 Bioinformatics & Drug Discovery Educational In-Silico Simulations
//! compiled to WebAssembly with `Canvas2D` rendering.
//!
//! Pure-Rust simulation cores (`dna`, `pkpd`, `enzyme`, `sim`) compile and unit-test
//! natively on Linux; `#[cfg(target_arch = "wasm32")]` modules (`render`, `dom`) drive
//! browser `canvas[data-sim-preset="dna_alignment" | "pkpd_dosing" | "enzyme_kinetics"]`.

pub mod dna;
pub mod enzyme;
pub mod pkpd;
pub mod sim;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod render;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::wasm_bindgen;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "bio_web.js";

/// Generate the 2-line ES module boot script (`bio_boot.js`).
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

/// WASM entry point invoked automatically by `bio_boot.js`.
#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    dom::mount_all();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_js_emits_two_line_module_and_rejects_bad_filenames() {
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("default loader valid");
        assert_eq!(js, "import init from \"./bio_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("bio_web.wasm").is_err());
    }
}
