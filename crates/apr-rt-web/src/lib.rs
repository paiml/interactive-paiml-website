//! `apr-rt-web` — Model Zoo live `.apr` (`APR1`) WASM inference runtime.

pub mod format;
pub mod models;
pub mod render;
pub mod sha256;

#[cfg(target_arch = "wasm32")]
mod dom;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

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
