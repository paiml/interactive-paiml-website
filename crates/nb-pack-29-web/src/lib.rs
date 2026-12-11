use nb_core::n29_sir::{integrate, r0};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_29_web.js";

pub fn boot_js(loader_filename: &str) -> Result<String, String> {
    let stem = loader_filename
        .strip_suffix(".js")
        .or_else(|| loader_filename.strip_suffix(".mjs"))
        .unwrap_or("");
    let chars = loader_filename
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
    if stem.is_empty()
        || !chars
        || loader_filename.starts_with('.')
        || loader_filename.contains("..")
    {
        return Err(format!("invalid loader filename {loader_filename:?}"));
    }
    Ok(format!(
        "import init from \"./{loader_filename}\";\ninit();\n"
    ))
}

pub fn r0_value(beta: f64, gamma: f64) -> Result<f64, String> {
    r0(beta, gamma).map_err(|e| format!("{e:?}"))
}

type Traj = Result<Vec<[f64; 3]>, String>;

pub fn trajectory_value(beta: f64, gamma: f64, step: f64, steps: usize, init: [f64; 3]) -> Traj {
    integrate(beta, gamma, step, steps, init).map_err(|e| format!("{e:?}"))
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
    type Case<'a> = (f64, f64, f64, usize, [f64; 3], &'a str);

    #[test]
    fn n29_boot_js_exact_and_refusals() {
        let js = |n: &str, want: &str| assert_eq!(boot_js(n).unwrap(), want);
        let e = |n: &str| boot_js(n).unwrap_err();
        let d = "import init from \"./nb_pack_29_web.js\";\ninit();\n";
        js(DEFAULT_LOADER_FILENAME, d);
        js("a-b.js", "import init from \"./a-b.js\";\ninit();\n");
        js("x.mjs", "import init from \"./x.mjs\";\ninit();\n");
        js("NB29.js", "import init from \"./NB29.js\";\ninit();\n");
        assert_eq!(e("bad.wasm"), "invalid loader filename \"bad.wasm\"");
        assert_eq!(e(".hidden.js"), "invalid loader filename \".hidden.js\"");
        assert_eq!(e("a..b.js"), "invalid loader filename \"a..b.js\"");
        assert_eq!(e("sub/x.js"), "invalid loader filename \"sub/x.js\"");
        assert_eq!(e("bad name.js"), "invalid loader filename \"bad name.js\"");
        assert_eq!(e(".js"), "invalid loader filename \".js\"");
    }

    #[test]
    fn n29_refusals_exact_each_variant() {
        assert_eq!(r0_value(2.5, 0.5), Ok(5.0));
        assert_eq!(r0_value(0.5, 2.0), Ok(0.25));
        assert_eq!(r0_value(f64::NAN, 1.0).unwrap_err(), "NonFinite(Beta)");
        assert_eq!(r0_value(1.0, 0.0).unwrap_err(), "OutOfRange(Gamma)");
        let cases: [Case<'_>; 4] = [
            (2.0, 1.0, 0.5, 10, [0.5, 0.5, 0.5], "StateSum"),
            (100.0, 1.0, 1.0, 10, [0.5, 0.5, 0.0], "Diverged { step: 1 }"),
            (2.0, 1.0, 0.5, 0, [0.5, 0.375, 0.125], "OutOfRange(Steps)"),
            (2.0, 1.0, 0.5, 10, [0.5, f64::NAN, 0.0], "NonFinite(I)"),
        ];
        for (b, g, h, n, init, want) in cases {
            assert_eq!(trajectory_value(b, g, h, n, init).unwrap_err(), want);
        }
    }

    #[test]
    fn n29_trajectory_hand_values_and_decay() {
        // beta 4, gamma 1, h 0.5: stage products 4 s i are 0.75, 0.5859375, 37467/65536, 0.3929232450.
        let t = trajectory_value(4.0, 1.0, 0.5, 1, [0.5, 0.375, 0.125]).unwrap();
        for (got, want) in t[1].iter().zip([0.2118166380, 0.4482003756, 0.3399829865]) {
            assert!((got - want).abs() < 1e-9);
        }
        // R0 = 0.0005: R(-1) = 3/8 per step, so i_n ~ 0.5 (3/8)^n (beta shifts it by under 1e-4).
        let dec = trajectory_value(0.001, 2.0, 0.5, 20, [0.3, 0.5, 0.2]).unwrap();
        for (n, want) in [(1, 0.1875), (2, 0.0703125), (3, 0.0263671875)] {
            assert!((dec[n][1] - want).abs() < 1e-3, "step {n}");
        }
        assert!(dec.windows(2).all(|w| w[1][1] < w[0][1]));
        assert!(dec[20][1] < 1e-6);
        for n in [1, 10, 200] {
            let t = trajectory_value(0.001, 2.0, 0.5, n, [0.3, 0.5, 0.2]).unwrap();
            assert_eq!(t.len(), n + 1);
        }
    }

    #[test]
    fn n29_epidemic_peak_matches_closed_form() {
        // gamma/beta = 1/2: i + s - ln(s)/2 is invariant, so i_max is reached at s = 1/2.
        let peak = trajectory_value(2.0, 1.0, 0.1, 600, [0.75, 0.0625, 0.1875]).unwrap();
        let cap = 0.8125 - 0.5 * 0.75f64.ln() - 0.5 + 0.5 * 0.5f64.ln();
        let top = peak.iter().map(|y| y[1]).fold(0.0, f64::max);
        assert!((top - cap).abs() < 1e-3);
        assert!(peak[600][1] < 1e-6);
        for y in &peak {
            assert!((y[0] + y[1] + y[2] - 1.0).abs() < 1e-10);
        }
    }
}
