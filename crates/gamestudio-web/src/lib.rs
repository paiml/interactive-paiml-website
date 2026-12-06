//! `gamestudio-web` — Declarative Dual-Pane Game Studio WASM bundle (`[lib] name = "gamestudio_web"`).

pub mod apr_brain;
pub mod contracts;
pub mod engine;
pub mod fmt_util;
pub mod scene;
pub mod spec;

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
pub const DEFAULT_LOADER_FILENAME: &str = "gamestudio_web.js";

/// Generate the 2-line ES module boot script (`gamestudio_boot.js`).
pub fn boot_js(loader_filename: &str) -> Result<String, &'static str> {
    let stem = loader_filename
        .strip_suffix(".js")
        .or_else(|| loader_filename.strip_suffix(".mjs"))
        .ok_or("invalid loader filename: must end with .js or .mjs")?;
    if stem.is_empty()
        || loader_filename.starts_with('.')
        || loader_filename.contains("..")
        || !loader_filename
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'))
    {
        return Err("invalid loader filename");
    }
    let mut out = String::with_capacity(loader_filename.len() + 28);
    out.push_str("import init from \"./");
    out.push_str(loader_filename);
    out.push_str("\";\ninit();\n");
    Ok(out)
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
        assert_eq!(js, "import init from \"./gamestudio_web.js\";\ninit();\n");
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert!(boot_js("gamestudio_web.wasm").is_err());
    }
}
