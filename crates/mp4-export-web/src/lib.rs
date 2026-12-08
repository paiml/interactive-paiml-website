//! Universal client-side 1080p MP4 exporter (`VIDEO-EXPORT-001`) with mandatory
//! lower-right PAIML brain-emblem watermark and `window.__paimlSim` deterministic synergy.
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

/// Emit the tiny lazy ES module booter (~300 B gz).
///
/// Attaches a single delegated click listener on `document` matching
/// `[data-mp4-export-trigger]` and dynamically imports `./<loader_filename>` ONLY
/// on first click (0 bytes WASM on initial page load).
pub fn boot_js(loader_filename: &str) -> Result<String, &'static str> {
    if !is_valid_loader_name(loader_filename) {
        return Err("loader filename must be a simple .js filename");
    }
    let mut js = String::with_capacity(240 + loader_filename.len());
    js.push_str(
        "let m;document.addEventListener(\"click\",async e=>{\
         const b=e.target&&e.target.closest&&e.target.closest(\"[data-mp4-export-trigger]\");\
         if(!b)return;\
         if(!m){m=await import(\"./",
    );
    js.push_str(loader_filename);
    js.push_str("\");await m.default();}m.mp4_export_trigger(b);});\n");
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
        assert!(js.contains("import(\"./mp4_export_web.js\")"));
        assert!(js.contains("mp4_export_trigger"));
        assert!(js.len() < 320);

        assert!(boot_js("").is_err());
        assert!(boot_js("../evil.js").is_err());
        assert!(boot_js("bad/path.js").is_err());
        assert!(boot_js("not_js.wasm").is_err());
        assert!(boot_js("bad name.js").is_err());
    }
}
