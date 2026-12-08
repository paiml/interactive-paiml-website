//! `finance-pack-04-web` — Cited Financial Simulations F07 (Taylor Rule vs Effective Federal Funds Rate, 1960-2024)
//! and F08 (US Real Home Prices & Price-to-Income, FHFA HPI 1975-2024) in zero-JS Rust+WASM Canvas2D.

pub mod common;
pub mod data;
pub mod housing_hpi;
pub mod sim;
pub mod taylor_rule;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod render;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "finance_pack_04_web.js";

/// Generate the 2-line ES module boot script (`finance_pack_04_boot.js`).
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
        return Err(format!("invalid loader filename {loader_filename:?}"));
    }
    Ok(format!(
        "import init from \"./{loader_filename}\";\ninit();\n"
    ))
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    let Some(window) = web_sys::window() else {
        return;
    };
    let Some(doc) = window.document() else {
        return;
    };
    if doc.ready_state() == "loading" {
        let cb = Closure::once(dom::mount_all);
        let _ =
            doc.add_event_listener_with_callback("DOMContentLoaded", cb.as_ref().unchecked_ref());
        cb.forget();
    } else {
        dom::mount_all();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_js_emits_two_line_module_and_rejects_bad_filenames() {
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("valid");
        assert_eq!(
            js,
            "import init from \"./finance_pack_04_web.js\";\ninit();\n"
        );
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("finance_pack_04_web.wasm").is_err());
    }
}
