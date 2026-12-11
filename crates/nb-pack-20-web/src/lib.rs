//! `nb-pack-20-web` — Sovereign Rust/WASM Notebook Pack 20 (`N20` Needleman-Wunsch global alignment).

use nb_core::n20_needleman_wunsch::{needleman_wunsch, Alignment};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::closure::Closure;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::prelude::*;
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::JsCast;

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_20_web.js";

/// Generate the 2-line ES module boot script (`nb_pack_20_boot.js`).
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

/// Optimal global alignment score of two residue strings under PAM250 and a linear gap.
/// Kernel errors (unknown residue, gap out of range) are returned as their `Debug` text.
pub fn align_score(a: &str, b: &str, gap: i32) -> Result<i32, String> {
    align(a, b, gap).map(|r| r.score)
}

/// Full optimal global alignment under PAM250 and a linear gap.
pub fn align(a: &str, b: &str, gap: i32) -> Result<Alignment, String> {
    needleman_wunsch(
        a.as_bytes(),
        b.as_bytes(),
        &nb_core::n20_needleman_wunsch::PAM250,
        gap,
    )
    .map_err(|e| format!("{e:?}"))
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

    #[test]
    fn boot_js_and_n20_kernel_work() {
        assert_eq!(
            boot_js(DEFAULT_LOADER_FILENAME).unwrap(),
            "import init from \"./nb_pack_20_web.js\";\ninit();\n"
        );
        assert!(boot_js("../bad.js").is_err());
        assert!(boot_js("bad.wasm").is_err());
        assert!(boot_js("").is_err());
        assert!(boot_js(".js").is_err());
        assert_eq!(align_score("AWC", "AC", -4), Ok(10));
        assert_eq!(align_score("AW", "AW", -5), Ok(19));
        assert_eq!(align_score("", "", -4), Ok(0));
        assert!(align_score("AX", "A", -4).is_err());
        assert!(align_score("AAA", "A", i32::MIN).is_err());
    }

    #[test]
    fn align_returns_the_gapped_rows() {
        let r = align("AWC", "AC", -4).unwrap();
        assert_eq!(r.aligned_a, b"AWC".to_vec());
        assert_eq!(r.aligned_b, b"A-C".to_vec());
        assert_eq!(r.score, 10);
    }
}
