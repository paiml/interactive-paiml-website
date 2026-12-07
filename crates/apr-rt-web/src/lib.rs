//! `apr-rt-web` — Model Zoo live `.apr` (`APR1`) WASM inference runtime.

pub mod format;
pub mod inspect;
pub mod models;
pub mod render;
pub mod sha256;

#[cfg(not(target_arch = "wasm32"))]
pub mod train;

#[cfg(target_arch = "wasm32")]
mod dom;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

#[cfg(not(target_arch = "wasm32"))]
fn write_out(path: &std::path::Path, data: &[u8]) -> Result<(), String> {
    std::fs::write(path, data).map_err(|e| format!("{}: {e}", path.display()))
}

/// Generate all 55 `.apr` blobs and `SHA256SUMS` into `out_dir` (native only).
#[cfg(not(target_arch = "wasm32"))]
pub fn generate_all_to_dir(out_dir: &std::path::Path) -> Result<usize, String> {
    use format::MODEL_CATALOG;
    use sha2::{hex_encode, sha256};

    std::fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let blobs = train::generate_all_blobs();
    let mut sums = String::new();
    for (_spec, (slug, bytes)) in MODEL_CATALOG.iter().zip(&blobs) {
        let hash = hex_encode(&sha256(bytes));
        let fname = format!("{slug}.apr");
        write_out(&out_dir.join(&fname), bytes)?;
        sums.push_str(&format!("{hash}  {fname}\n"));
    }
    write_out(&out_dir.join("SHA256SUMS"), sums.as_bytes())?;
    Ok(blobs.len())
}

/// Alias to `sha256` module so native code stays tidy.
#[cfg(not(target_arch = "wasm32"))]
use sha256 as sha2;

/// WASM module entrypoint invoked automatically by `apr_rt_boot.js`.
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
