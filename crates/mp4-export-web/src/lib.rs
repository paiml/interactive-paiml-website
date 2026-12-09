//! Universal client-side 1440p60 MP4 exporter (`VIDEO-EXPORT-002` / `NASA-ERS-EXPORT-001`) with
//! a mandatory PAIML watermark pill and `window.__paimlSim` deterministic synergy.
//!
//! Pure-Rust modules (`muxer`, `framing`, `cadence`, `watermark`) have zero
//! `web_sys_unstable_apis` dependencies and are verified at 100% LLVM line coverage
//! on native Linux. Browser WebCodecs/DOM glue lives strictly under
//! `#[cfg(target_arch = "wasm32")]`.

pub mod cadence;
pub mod framing;
pub mod muxer;
pub mod watermark;

#[cfg(target_arch = "wasm32")]
mod dom;
#[cfg(target_arch = "wasm32")]
mod encoder;
#[cfg(target_arch = "wasm32")]
mod worker;

/// Default `wasm-bindgen --target web` loader filename replaced by `vendor.rs`.
pub const DEFAULT_LOADER_FILENAME: &str = "mp4_export_web.js";

fn is_valid_loader_name(name: &str) -> bool {
    let is_js = std::path::Path::new(name)
        .extension()
        .is_some_and(|ext| ext.eq_ignore_ascii_case("js"));
    let safe_chars = name
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.'));
    !name.is_empty() && is_js && !name.contains("..") && safe_chars
}

/// Dedicated-Worker branch of the boot script.
const BOOT_WORKER: &str = "onunhandledrejection=()=>postMessage({kind:\"err\"});\
     const r=import(u).then(async x=>{await x.default();return new x.Mp4Worker();});\
     onmessage=async e=>(await r).on_message(e.data);";

/// Main-thread branch of the boot script: delegated `click` and `change` listeners.
const BOOT_MAIN: &str = "const w=import.meta.url;\
     const h=s=>async e=>{\
     const b=e.target?.closest?.(s);\
     if(!b)return;\
     p??=import(u).then(async x=>(await x.default(),x)).catch(e=>{p=null;throw e});\
     (await p).mp4_export_trigger(b,w);};\
     document.addEventListener(\"click\",h(\"[data-mp4-export-trigger],[data-mp4-cancel]\"));\
     document.addEventListener(\"change\",h(\"[data-mp4-preset],[data-mp4-resolution]\"));";

/// Emit the tiny lazy ES module booter (~360 B gz) that ALSO serves as the
/// same-origin Dedicated Web Worker entry point (`worker-src 'self'`).
///
/// - In a Dedicated Worker (no `self.document`): imports `./<loader_filename>` once and
///   forwards `onmessage` to `Mp4Worker.on_message`. A failed import, init or message
///   is an unhandled rejection, which `Worker.onerror` on main never sees, so it is
///   posted back as `{kind:"err"}`.
/// - On the main thread: attaches delegated listeners on `document`: `click` on
///   `[data-mp4-export-trigger],[data-mp4-cancel]` and `change` on the Preset and Quality menus
///   (`[data-mp4-preset],[data-mp4-resolution]`). Each only forwards its target to
///   `mp4_export_trigger`, dynamically importing `./<loader_filename>` ONLY on the first event
///   (0 bytes WASM on initial page load) and passing `import.meta.url` as the same-origin
///   worker URL. All preset and label logic lives in Rust.
pub fn boot_js(loader_filename: &str) -> Result<String, &'static str> {
    if !is_valid_loader_name(loader_filename) {
        return Err("loader filename must be a simple .js filename");
    }
    let mut js = String::with_capacity(420 + loader_filename.len());
    js.push_str("let p;const u=\"./");
    js.push_str(loader_filename);
    js.push_str("\";if(!self.document){");
    js.push_str(BOOT_WORKER);
    js.push_str("}else{");
    js.push_str(BOOT_MAIN);
    js.push_str("}\n");
    Ok(js)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn boot_js_validates_and_emits_lazy_loader() {
        let js = boot_js(DEFAULT_LOADER_FILENAME).expect("valid boot");
        assert_eq!(js.matches(DEFAULT_LOADER_FILENAME).count(), 1);
        assert!(js.contains("data-mp4-export-trigger"));
        assert!(js.contains("data-mp4-cancel"));
        assert!(js.contains("Mp4Worker"));
        assert!(js.contains("import.meta.url"));
        assert!(js.contains("mp4_export_trigger"));
        assert!(js.contains("onunhandledrejection=()=>postMessage({kind:\"err\"})"));
        assert!(js.len() < 640);
        // The Preset and Quality menus are handled in Rust (`dom.rs`, from
        // `framing::burn_mask_for_preset`): the script only forwards the `change` event to wasm
        // (loading it then) and carries no preset table.
        assert!(js.contains("[data-mp4-preset],[data-mp4-resolution]"));
        assert_eq!(js.matches("addEventListener").count(), 2);
        assert_eq!(js.matches("(await p).mp4_export_trigger(b,w)").count(), 1);
        // A rejected load is not cached: the next event retries it.
        assert!(js.contains(".catch(e=>{p=null;throw e})"));
        assert!(!js.contains("marketing") && !js.contains("checked"));

        assert!(boot_js("").is_err());
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("bad/path.js").is_err());
        assert!(boot_js("not_js.wasm").is_err());
        assert!(boot_js("bad name.js").is_err());
    }
}
