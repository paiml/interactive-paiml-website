//! `nb-pack-21-web` — Sovereign Rust/WASM Notebook Pack 21 (`N21` difference-in-differences).

use nb_core::n21_did::{did, placebo, Panel, Placebo};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Generate the 2-line ES module boot script (`nb_pack_21_boot.js`).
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

fn panel<'a>(tb: &'a [f64], ta: &'a [f64], cb: &'a [f64], ca: &'a [f64]) -> Panel<'a> {
    Panel {
        treated_before: tb,
        treated_after: ta,
        control_before: cb,
        control_after: ca,
    }
}

/// Difference-in-differences estimate; `*_before` is the earlier period. Kernel errors are text.
pub fn did_estimate(tb: &[f64], ta: &[f64], cb: &[f64], ca: &[f64]) -> Result<f64, String> {
    did(&panel(tb, ta, cb, ca)).map_err(|e| format!("{e:?}"))
}

/// Parallel-trends placebo on pre-period data: the estimate and whether `|estimate| <= tolerance`.
pub fn placebo_verdict(
    tb: &[f64],
    ta: &[f64],
    cb: &[f64],
    ca: &[f64],
    tol: f64,
) -> Result<Placebo, String> {
    placebo(&panel(tb, ta, cb, ca), tol).map_err(|e| format!("{e:?}"))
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

    const OK: &[f64] = &[1.0, 2.0];

    #[test]
    fn boot_js_matches_the_n21_loader() {
        let want = "import init from \"./nb_pack_21_web.js\";\ninit();\n";
        assert_eq!(boot_js("nb_pack_21_web.js").unwrap(), want);
        assert!(boot_js("nb_pack_21_web.mjs").is_ok());
        assert!(boot_js("../bad.js").is_err());
        assert!(boot_js("bad.wasm").is_err());
        assert!(boot_js(".js").is_err());
    }

    #[test]
    fn did_estimate_is_hand_computed() {
        // Treated 15 -> 35 (+20), control 2 -> 2 (+0): effect 20.
        let a = did_estimate(&[10.0, 20.0], &[30.0, 40.0], &[0.0, 4.0], &[1.0, 3.0]);
        assert_eq!(a, Ok(20.0));
        // Treated 3 -> 2 (-1), control 2 -> 6 (+4): effect -5.
        let b = did_estimate(&[2.0, 4.0], &[1.0, 3.0], &[1.0, 3.0], &[5.0, 7.0]);
        assert_eq!(b, Ok(-5.0));
    }

    #[test]
    fn placebo_verdict_pass_and_fail() {
        // Pre-period: treated +1 (3 -> 4), control +1 (2 -> 3). Placebo 0, and 0 <= 0.
        let (t, c) = ([2.0, 4.0], [1.0, 3.0]);
        let r = placebo_verdict(&t, &[3.0, 5.0], &c, &[2.0, 4.0], 0.0).unwrap();
        assert_eq!((r.estimate, r.passed), (0.0, true));
        // Treated +1 (3 -> 4), control +3 (2 -> 5). Placebo -2, and |-2| > 0.5.
        let r = placebo_verdict(&t, &[3.0, 5.0], &c, &[4.0, 6.0], 0.5).unwrap();
        assert_eq!((r.estimate, r.passed), (-2.0, false));
    }

    #[test]
    fn bad_tolerance_and_kernel_errors_are_text() {
        for tol in [-0.5, f64::NAN, f64::INFINITY] {
            let e = placebo_verdict(OK, OK, OK, OK, tol);
            assert_eq!(e.unwrap_err(), "BadTolerance");
        }
        let (nan, big) = ([f64::NAN, 1.0], [f64::MAX, f64::MAX]);
        assert_eq!(
            did_estimate(&[], OK, OK, OK).unwrap_err(),
            "EmptyCell(TreatedBefore)"
        );
        assert_eq!(
            did_estimate(OK, OK, OK, &[5.0]).unwrap_err(),
            "TooFewObservations(ControlAfter)"
        );
        assert_eq!(
            did_estimate(OK, &nan, OK, OK).unwrap_err(),
            "NonFinite(TreatedAfter)"
        );
        assert_eq!(did_estimate(&big, OK, OK, OK).unwrap_err(), "Overflow");
    }
}
