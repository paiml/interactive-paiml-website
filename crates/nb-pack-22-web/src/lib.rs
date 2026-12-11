use nb_core::n22_propensity_ipw::{ipw_weights, weighted_group_means};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_22_web.js";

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

/// Inverse-probability weights; a refusal is the kernel's `IpwError` in Debug text.
pub fn weight_values(propensity: &[f64], treated: &[bool]) -> Result<Vec<f64>, String> {
    ipw_weights(propensity, treated).map_err(|e| format!("{e:?}"))
}

/// Weighted (treated, control) means of `v` under weights `w`.
pub fn group_mean_values(v: &[f64], t: &[bool], w: &[f64]) -> Result<(f64, f64), String> {
    weighted_group_means(v, t, w).map_err(|e| format!("{e:?}"))
}

#[cfg(target_arch = "wasm32")]
#[wasm_bindgen(start)]
pub fn start() {
    let Some(doc) = web_sys::window().and_then(|w| w.document()) else {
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
    fn boot_js_matches_the_n22_loader() {
        let want = "import init from \"./nb_pack_22_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        assert!(boot_js("nb_pack_22_web.mjs").is_ok());
        assert!(boot_js("../bad.js").is_err());
        assert!(boot_js("bad.wasm").is_err());
        assert!(boot_js(".js").is_err());
    }

    #[test]
    fn weights_are_hand_computed() {
        // Treated 1/p: 1/0.5 = 2 and 1/0.8 = 1.25. Control 1/(1-p): 1/(1-0.25) = 4/3.
        let w = weight_values(&[0.5, 0.25, 0.8], &[true, false, true]).unwrap();
        assert!((w[0] - 2.0).abs() < 1e-12);
        assert!((w[1] - 4.0 / 3.0).abs() < 1e-12);
        assert!((w[2] - 1.25).abs() < 1e-12);
    }

    #[test]
    fn group_means_are_hand_computed() {
        let t = [true, true, false, false];
        // Unit weights: treated (3 + 4) / 2 = 3.5, control (1 + 2) / 2 = 1.5.
        let (mt, mc) = group_mean_values(&[3.0, 4.0, 1.0, 2.0], &t, &[1.0; 4]).unwrap();
        assert!((mt - 3.5).abs() < 1e-12 && (mc - 1.5).abs() < 1e-12);
        // Treated weights 1 and 3: (1 * 3 + 3 * 4) / (1 + 3) = 15 / 4 = 3.75.
        let w = [1.0, 3.0, 1.0, 1.0];
        let (mt, _) = group_mean_values(&[3.0, 4.0, 1.0, 2.0], &t, &w).unwrap();
        assert!((mt - 3.75).abs() < 1e-12);
    }

    #[test]
    fn kernel_refusals_are_text() {
        assert_eq!(weight_values(&[], &[]).unwrap_err(), "Empty");
        assert_eq!(
            weight_values(&[0.5], &[true, false]).unwrap_err(),
            "LengthMismatch { expected: 1, found: 2 }"
        );
        assert_eq!(
            weight_values(&[1.5], &[false]).unwrap_err(),
            "PropensityOutOfRange(1.5)"
        );
        let (v, t) = ([1.0, 2.0], [false, false]);
        assert_eq!(
            group_mean_values(&v, &t, &[1.0, 1.0]).unwrap_err(),
            "EmptyGroup"
        );
        let t2 = [true, false];
        assert_eq!(
            group_mean_values(&[1.0, 2.0], &t2, &[0.0, 1.0]).unwrap_err(),
            "ValueOutOfRange(0.0)"
        );
        assert_eq!(
            group_mean_values(&[f64::NAN, 1.0], &t2, &[1.0, 1.0]).unwrap_err(),
            "NonFinite"
        );
        // 100001 units is one past the 100000 cap.
        let n = 100_001;
        let (big, bt) = (vec![1.0; n], vec![true; n]);
        assert_eq!(
            group_mean_values(&big, &bt, &big).unwrap_err(),
            "TooManyUnits(100001)"
        );
    }
}
