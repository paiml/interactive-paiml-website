use nb_core::n24_pinball::{pinball_loss, quantile_fit};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_24_web.js";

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

/// Mean pinball loss; a refusal is the kernel's `PinballError` in Debug text.
pub fn pinball_loss_value(y: &[f64], yhat: &[f64], tau: f64) -> Result<f64, String> {
    pinball_loss(y, yhat, tau).map_err(|e| format!("{e:?}"))
}

/// Quantile line `(a, b)` of `y ~ a + b x`; a refusal is the kernel's `PinballError` in Debug text.
pub fn quantile_line(x: &[f64], y: &[f64], tau: f64) -> Result<(f64, f64), String> {
    quantile_fit(x, y, tau).map_err(|e| format!("{e:?}"))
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
#[rustfmt::skip]
mod tests {
    use super::*;

    const DATA_CSV: &str = include_str!("../../../site/content/notebooks/data/synthetic_quantile_n24.csv");

    #[test]
    fn boot_js_matches_the_n24_loader() {
        let want = "import init from \"./nb_pack_24_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        assert!(boot_js("nb_pack_24_web.mjs").is_ok());
        assert!(boot_js("a-b.js").is_ok());
        assert!(boot_js("../bad.js").is_err());
        assert!(boot_js("bad.wasm").is_err());
        assert!(boot_js("bad name.js").is_err());
        assert!(boot_js(".js").is_err());
    }

    #[test]
    fn pinball_loss_is_hand_computed() {
        // tau 0.5, u = y - yhat = -1, 0, 2: terms 0.5, 0, 1; sum 1.5, mean 0.5.
        assert_eq!(pinball_loss_value(&[1.0, 2.0, 3.0], &[2.0, 2.0, 1.0], 0.5), Ok(0.5));
        // tau 0.25, u = 1: term 0.25. tau 0.25, u = -1: term (0.25 - 1) * (-1) = 0.75.
        assert_eq!(pinball_loss_value(&[1.0], &[0.0], 0.25), Ok(0.25));
        assert_eq!(pinball_loss_value(&[0.0], &[1.0], 0.25), Ok(0.75));
    }

    #[test]
    fn pinball_refusals_are_text() {
        assert_eq!(pinball_loss_value(&[], &[], 0.5).unwrap_err(), "Empty");
        assert_eq!(pinball_loss_value(&[1.0], &[], 0.5).unwrap_err(), "LengthMismatch { left: 1, right: 0 }");
        assert_eq!(pinball_loss_value(&[1.0], &[1.0], 0.0).unwrap_err(), "TauOutOfRange(0.0)");
        assert_eq!(pinball_loss_value(&[f64::NAN], &[1.0], 0.5).unwrap_err(), "NonFinite");
        assert_eq!(pinball_loss_value(&[1e60], &[0.0], 0.5).unwrap_err(), "OutOfRange");
    }

    #[test]
    fn quantile_line_is_hand_computed() {
        // (0,2), (1,5), (2,8), (3,11) on y = 2 + 3x: every pair has loss 0, first pair (0,1) wins; slope 3, intercept 2.
        assert_eq!(quantile_line(&[0.0, 1.0, 2.0, 3.0], &[2.0, 5.0, 8.0, 11.0], 0.5), Ok((2.0, 3.0)));
        // Outlier (4, 100): pairs among x = 0..3 have loss 9.6 (residual 96 at x = 4); pairs with x = 4 have more. First minimum: (0,1).
        assert_eq!(quantile_line(&[0.0, 1.0, 2.0, 3.0, 4.0], &[0.0, 1.0, 2.0, 3.0, 100.0], 0.5), Ok((0.0, 1.0)));
        // 5e49 = 1e50 / 2 and 2.5e49 = 5e49 / 2 exactly: slope 2.5e49 / 5e49 = 0.5, intercept 0.
        assert_eq!(quantile_line(&[5e49, 1e50], &[2.5e49, 5e49], 0.5), Ok((0.0, 0.5)));
        // Same at 1e-50: slope 1e-50 / 2e-50 = 0.5, intercept 1e-50 - 0.5 * 2e-50 = 0.
        assert_eq!(quantile_line(&[2e-50, 4e-50], &[1e-50, 2e-50], 0.5), Ok((0.0, 0.5)));
        // x = [0,0,1], y = [0,5,1]: pair (0,2) residuals 0,5,0; pair (1,2) residuals -5,0,0. tau 0.9: (0,2) 0.9*5/3 = 1.5, (1,2) (0.9-1)(-5)/3 = 1/6 wins, line (5,-4). tau 0.1: (0,2) 0.1*5/3 = 1/6 wins, line (0,1).
        for (tau, want) in [(0.9, (5.0, -4.0)), (0.1, (0.0, 1.0))] { assert_eq!(quantile_line(&[0.0, 0.0, 1.0], &[0.0, 5.0, 1.0], tau), Ok(want)); }
    }

    #[test]
    fn quantile_refusals_are_text() {
        assert_eq!(quantile_line(&[], &[], 0.5).unwrap_err(), "Empty");
        assert_eq!(quantile_line(&[0.0], &[0.0, 1.0], 0.5).unwrap_err(), "LengthMismatch { left: 1, right: 2 }");
        assert_eq!(quantile_line(&[0.0, 1.0], &[0.0, 1.0], 1.0).unwrap_err(), "TauOutOfRange(1.0)");
        assert_eq!(quantile_line(&[f64::NAN, 1.0], &[0.0, 1.0], 0.5).unwrap_err(), "NonFinite");
        let big = [1.0; 513];
        assert_eq!(quantile_line(&big, &big, 0.5).unwrap_err(), "TooLarge(513)");
        assert_eq!(quantile_line(&[1e60, 0.0], &[0.0, 1.0], 0.5).unwrap_err(), "OutOfRange");
        assert_eq!(quantile_line(&[2.0, 2.0], &[1.0, 3.0], 0.5).unwrap_err(), "DegenerateX");
    }

    #[test]
    fn data_pack_is_accepted_by_the_fit() {
        // Lock: 36 rows; row i (1-based) has x = 0.5 + 0.25 (i - 1), so sum x = 18 + 0.25 * 630 = 175.5.
        let cols: Vec<Vec<f64>> = DATA_CSV.lines().skip(1).map(|l| l.split(',').skip(1).map(|v| v.parse::<f64>().unwrap()).collect()).collect();
        let (xs, ys): (Vec<f64>, Vec<f64>) = cols.iter().map(|r| (r[0], r[1])).unzip();
        assert_eq!((xs.len(), xs.iter().sum::<f64>()), (36, 175.5));
        assert!(quantile_line(&xs, &ys, 0.5).unwrap().1 > 0.0);
    }
}
