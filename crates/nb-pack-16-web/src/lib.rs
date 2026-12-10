//! `nb-pack-16-web` — Sovereign Rust/WASM Notebook Pack 16 (`N16` Logistic Regression and Platt Scaling).

pub use nb_core::colab::{InteractionMode, NotebookController};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_16_web.js";

/// Generate the 2-line ES module boot script (`nb_pack_16_boot.js`).
pub fn boot_js(loader_filename: &str) -> Result<String, String> {
    let stem = loader_filename
        .strip_suffix(".js")
        .or_else(|| loader_filename.strip_suffix(".mjs"))
        .ok_or_else(|| format!("invalid loader filename {loader_filename:?}"))?;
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
        let cb = Closure::once(|| nb_core::web_dom::mount_all(env!("NB_PACK_GIT_SHA")));
        let _ =
            doc.add_event_listener_with_callback("DOMContentLoaded", cb.as_ref().unchecked_ref());
        cb.forget();
    } else {
        nb_core::web_dom::mount_all(env!("NB_PACK_GIT_SHA"));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nb_core::NotebookId;

    #[test]
    fn boot_js_and_pack16_controller_work() {
        assert_eq!(
            boot_js(DEFAULT_LOADER_FILENAME).unwrap(),
            "import init from \"./nb_pack_16_web.js\";\ninit();\n"
        );
        assert!(boot_js("../bad.js").is_err());
        assert!(boot_js("bad.wasm").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        let c = NotebookController::new(
            NotebookId::N16LogisticPlatt,
            640.0,
            360.0,
            "s".into(),
            "w".into(),
            env!("NB_PACK_GIT_SHA").into(),
        );
        assert!(c.frame.assertion_ok);
    }
}
