//! Universal client-side 1440p60 MP4 exporter (`VIDEO-EXPORT-002` / `NASA-ERS-EXPORT-001`).
//!
//! Deep-link page URL watermark, composable burn-in presets/toggles, and
//! `window.__paimlSim` deterministic synergy.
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

/// Emit the tiny lazy ES module booter (~320 B gz) that ALSO serves as the
/// same-origin Dedicated Web Worker entry point (`worker-src 'self'`).
///
/// - In a Dedicated Worker (no `self.document`): imports `./<loader_filename>` once and
///   forwards `onmessage` to `Mp4Worker.on_message`.
/// - On the main thread:
///   1. Delegated `click` listener on `[data-mp4-export-trigger],[data-mp4-cancel]` lazily
///      loads WASM only on first export click (0 B WASM on initial page load).
///   2. Delegated `change` listener on `[data-mp4-preset]` syncs the 5 burn-in checkboxes
///      instantly without loading WASM (clean=0, learner=19, nasa=31, marketing=25).
pub fn boot_js(loader_filename: &str) -> Result<String, &'static str> {
    if !is_valid_loader_name(loader_filename) {
        return Err("loader filename must be a simple .js filename");
    }
    let mut js = String::with_capacity(600 + loader_filename.len());
    js.push_str("let m;const u=\"./");
    js.push_str(loader_filename);
    js.push_str(
        "\";if(!self.document){\
         onunhandledrejection=()=>postMessage({kind:\"err\"});\
         const r=import(u).then(async x=>{await x.default();return new x.Mp4Worker();});\
         onmessage=async e=>(await r).on_message(e.data);\
         }else{\
         const w=import.meta.url,P={clean:0,learner:19,nasa:31,marketing:25},K={url:1,math:2,static:4,dynamic:8,code:16};\
         document.addEventListener(\"change\",e=>{\
         const s=e.target?.closest?.(\"[data-mp4-preset]\"),v=s&&P[s.value];\
         if(v===undefined)return;\
         s.closest(\"[data-mp4-export-bar]\")?.querySelectorAll(\"[data-mp4-burn]\").forEach(c=>{c.checked=!!(v&K[c.dataset.mp4Burn]);});});\
         document.addEventListener(\"click\",async e=>{\
         const b=e.target?.closest?.(\"[data-mp4-export-trigger],[data-mp4-cancel]\");\
         if(!b)return;\
         if(!m){m=await import(u);await m.default();}\
         m.mp4_export_trigger(b,w);});}\n",
    );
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
        assert!(js.contains("data-mp4-preset"));
        assert!(js.contains("data-mp4-burn"));
        assert!(js.contains("Mp4Worker"));
        assert!(js.contains("import.meta.url"));
        assert!(js.contains("mp4_export_trigger"));
        assert!(js.contains("onunhandledrejection=()=>postMessage({kind:\"err\"})"));
        assert!(js.len() < 900);

        assert!(boot_js("").is_err());
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("bad/path.js").is_err());
        assert!(boot_js("not_js.wasm").is_err());
        assert!(boot_js("bad name.js").is_err());
    }
}
