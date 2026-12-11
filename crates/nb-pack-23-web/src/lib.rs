use nb_core::n23_acf_pacf::{autocorrelation, difference, ljung_box, partial_autocorrelation};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_23_web.js";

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

pub fn acf_values(x: &[f64], max_lag: usize) -> Result<Vec<f64>, String> {
    autocorrelation(x, max_lag).map_err(|e| format!("{e:?}"))
}

pub fn pacf_values(x: &[f64], max_lag: usize) -> Result<Vec<f64>, String> {
    partial_autocorrelation(x, max_lag).map_err(|e| format!("{e:?}"))
}

pub fn ljung_box_value(x: &[f64], lag: usize) -> Result<f64, String> {
    ljung_box(x, lag).map_err(|e| format!("{e:?}"))
}

pub fn difference_values(x: &[f64]) -> Result<Vec<f64>, String> {
    difference(x).map_err(|e| format!("{e:?}"))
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
    fn boot_js_matches_the_n23_loader() {
        let want = "import init from \"./nb_pack_23_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        assert!(boot_js("nb_pack_23_web.mjs").is_ok());
        assert!(boot_js("../bad.js").is_err());
        assert!(boot_js("bad.wasm").is_err());
        assert!(boot_js(".js").is_err());
    }

    #[test]
    fn acf_and_pacf_are_hand_computed() {
        // x = 1..5: mean 3, deviations -2..2, c0 = 10, cov1 = 4, cov2 = -1.
        // r1 = 0.4, r2 = -0.1; phi_22 = (r2 - r1^2) / (1 - r1^2) = -0.26 / 0.84 = -13/42.
        let x = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(acf_values(&x, 2), Ok(vec![0.4, -0.1]));
        let p = pacf_values(&x, 2).unwrap();
        assert!((p[0] - 0.4).abs() < 1e-12);
        assert!((p[1] + 13.0 / 42.0).abs() < 1e-12);
    }

    #[test]
    fn ljung_box_is_hand_computed() {
        // Q = n(n+2) * (r1^2 / (n-1) + r2^2 / (n-2)) = 35 * (0.16 / 4 + 0.01 / 3) = 91/60.
        let x = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert!((ljung_box_value(&x, 2).unwrap() - 91.0 / 60.0).abs() < 1e-12);
    }

    #[test]
    fn difference_of_the_n23_series_head() {
        // Series is 20 + 0.5 t + s(t), s = (+2, -1, -2, +1) period 4, so
        // d_t = 0.5 + s(t) - s(t-1): t=1..4 gives -2.5, -0.5, 3.5, 1.5.
        let head = [22.0, 19.5, 19.0, 22.5, 24.0];
        assert_eq!(difference_values(&head), Ok(vec![-2.5, -0.5, 3.5, 1.5]));
    }

    #[test]
    fn kernel_errors_are_text() {
        assert_eq!(acf_values(&[], 1).unwrap_err(), "Empty");
        assert_eq!(pacf_values(&[1.0, 2.0], 0).unwrap_err(), "ZeroLag");
        assert_eq!(
            ljung_box_value(&[2.0, 2.0, 2.0], 1).unwrap_err(),
            "ConstantSeries"
        );
        assert_eq!(
            difference_values(&[1.0]).unwrap_err(),
            "TooShort { need: 2, got: 1 }"
        );
    }
}
