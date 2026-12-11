use nb_core::n25_shapley::shapley;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_25_web.js";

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

/// Exact Shapley values `phi_0..phi_{n-1}`; a refusal is the kernel's `ShapleyError` in Debug text.
pub fn shapley_values(n: usize, v: &[f64]) -> Result<Vec<f64>, String> {
    shapley(n, v).map_err(|e| format!("{e:?}"))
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

    const DATA_CSV: &str =
        include_str!("../../../site/content/notebooks/data/synthetic_shapley_n25.csv");

    type Case<'a> = (usize, &'a [f64], &'static str);

    #[test]
    fn boot_js_exact_text_for_each_valid_name() {
        let want = "import init from \"./nb_pack_25_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        let want = "import init from \"./a-b.js\";\ninit();\n";
        assert_eq!(boot_js("a-b.js").unwrap(), want);
        let want = "import init from \"./x_25.mjs\";\ninit();\n";
        assert_eq!(boot_js("x_25.mjs").unwrap(), want);
        let want = "import init from \"./NB_Pack.js\";\ninit();\n";
        assert_eq!(boot_js("NB_Pack.js").unwrap(), want);
    }

    #[test]
    fn boot_js_refuses_each_bad_name_class() {
        assert!(boot_js("../bad.js").is_err()); // ".." and "/"
        assert!(boot_js("bad name.js").is_err()); // space
        assert!(boot_js("bad.wasm").is_err()); // no .js or .mjs suffix
        assert!(boot_js("a..b.js").is_err()); // ".." alone
        assert!(boot_js(".hidden.js").is_err()); // leading dot
        assert!(boot_js(".js").is_err()); // empty stem
    }

    #[test]
    fn two_player_shapley_is_hand_computed() {
        // n = 2 weights are 1/2: phi_0 = (3 + 5) / 2 = 4, phi_1 = (5 + 7) / 2 = 6. n = 10 zeros: 0.
        let phi = shapley_values(2, &[0.0, 3.0, 5.0, 10.0]);
        assert_eq!(phi, Ok(vec![4.0, 6.0]));
        assert_eq!(shapley_values(10, &[0.0; 1024]), Ok(vec![0.0; 10]));
    }

    #[test]
    fn one_player_shapley_is_the_marginal() {
        // n = 1 has weight 1, so phi_0 = v(1) - v(0) = -2.0 - 0.5 = -2.5.
        assert_eq!(shapley_values(1, &[0.5, -2.0]), Ok(vec![-2.5]));
        assert_eq!(shapley_values(1, &[1e50, 1e-50]), Ok(vec![-1e50])); // 1e-50 is inclusive
    }

    #[test]
    fn data_table_matches_hand_shapley() {
        let v: Vec<f64> = DATA_CSV
            .lines() // N25 CSV value column, masks 0..7; weights for n = 3: 1/3, 1/6, 1/3
            .skip(1)
            .map(|l| l.split(',').nth(1).unwrap().parse().unwrap())
            .collect();
        // phi_0 = 2/3 + 7/12 + 5/12 + 5/4 = 35/12; phi_1 = 1 + 3/4 + 5/8 + 5/3 = 97/24;
        // phi_2 = 1/2 + 1/3 + 3/8 + 5/6 = 49/24. Efficiency: sum = v(7) - v(0) = 9.
        let phi = shapley_values(3, &v).unwrap();
        let want = [35.0 / 12.0, 97.0 / 24.0, 49.0 / 24.0];
        assert!(phi.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-12));
        assert!((phi.iter().sum::<f64>() - 9.0).abs() < 1e-12);
    }

    #[test]
    fn shapley_refusals_are_text() {
        let cases: [Case<'_>; 6] = [
            (11, &[0.0, 0.0], "TooManyPlayers { n: 11 }"),
            (2, &[1.0, 2.0], "LengthMismatch { expected: 4, got: 2 }"),
            (1, &[], "Empty"),
            (1, &[1.0, f64::NAN], "NonFinite { index: 1 }"),
            (1, &[1e51, 1.0], "OutOfRange { index: 0 }"),
            (1, &[1.0, 1e-51], "OutOfRange { index: 1 }"),
        ];
        for (n, v, want) in cases {
            assert_eq!(shapley_values(n, v).unwrap_err(), want);
        }
    }
}
