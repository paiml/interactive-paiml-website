use nb_core::n27_upgma::upgma;

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_27_web.js";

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

/// UPGMA merges `(a, b, height, size)` of the row-major `n` by `n` matrix; a refusal is the kernel's `UpgmaError` in Debug text.
pub fn upgma_merges(n: usize, matrix: &[f64]) -> Result<Vec<(usize, usize, f64, usize)>, String> {
    let merges = upgma(n, matrix).map_err(|e| format!("{e:?}"))?;
    Ok(merges
        .iter()
        .map(|m| (m.a, m.b, m.height, m.size))
        .collect())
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
        include_str!("../../../site/content/notebooks/data/synthetic_upgma_n27.csv");

    #[test]
    fn boot_js_matches_the_n27_loader() {
        let want = "import init from \"./nb_pack_27_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        let mjs = "import init from \"./nb_pack_27_web.mjs\";\ninit();\n";
        assert_eq!(boot_js("nb_pack_27_web.mjs").unwrap(), mjs);
        let hyphen = "import init from \"./a-b.js\";\ninit();\n";
        assert_eq!(boot_js("a-b.js").unwrap(), hyphen);
        let upper = "import init from \"./NB27.js\";\ninit();\n";
        assert_eq!(boot_js("NB27.js").unwrap(), upper);
        assert!(boot_js("../bad.js").is_err());
        assert!(boot_js("sub/x.js").is_err());
        assert!(boot_js("a..b.js").is_err());
        assert!(boot_js(".hidden.js").is_err());
        assert!(boot_js("bad.wasm").is_err());
        assert!(boot_js("bad name.js").is_err());
        assert!(boot_js(".js").is_err());
    }

    #[test]
    fn three_taxa_are_hand_computed() {
        // Step 1: (0,1) at 2 -> height 1, size 2; d(3,2) = (1 * 6 + 1 * 6) / 2 = 6.
        // Step 2: (2,3) at 6 -> height 3, size 3.
        let m = [0.0, 2.0, 6.0, 2.0, 0.0, 6.0, 6.0, 6.0, 0.0];
        assert_eq!(
            upgma_merges(3, &m),
            Ok(vec![(0, 1, 1.0, 2), (2, 3, 3.0, 3)])
        );
    }

    #[test]
    fn data_pack_merges_are_hand_computed() {
        // Rows t0..t3 of the N27 CSV. Step 1: (0,1) at 2 -> height 1; d(4,2) = (8 + 7.5) / 2 = 7.75,
        // d(4,3) = (8.5 + 8) / 2 = 8.25. Step 2: (2,3) at 4 -> height 2; d(5,4) = (7.75 + 8.25) / 2 = 8.
        // Step 3: (4,5) at 8 -> height 4, size 4.
        let rows: Vec<Vec<f64>> = DATA_CSV
            .lines()
            .skip(1)
            .map(|l| l.split(',').map(|v| v.parse::<f64>().unwrap()).collect())
            .collect();
        let flat = rows.concat();
        assert_eq!((rows.len(), flat.len()), (4, 16));
        assert_eq!(
            upgma_merges(rows.len(), &flat),
            Ok(vec![(0, 1, 1.0, 2), (2, 3, 2.0, 2), (4, 5, 4.0, 4)])
        );
    }

    #[test]
    fn refusals_are_text() {
        type Case<'a> = (usize, &'a [f64], &'static str);
        let nan = f64::NAN;
        let cases: [Case<'_>; 8] = [
            (0, &[], "Empty"),
            (1, &[0.0], "TaxaOutOfRange { n: 1 }"),
            (2, &[0.0, 1.0, 1.0], "LengthMismatch { n: 2, got: 3 }"),
            (2, &[0.0, nan, 1.0, 0.0], "NonFinite { index: 1 }"),
            (2, &[0.0, -1.0, -1.0, 0.0], "OutOfRange { index: 1 }"),
            (2, &[0.0, 1.0, 2.0, 0.0], "Asymmetric { i: 0, j: 1 }"),
            (2, &[1.0, 1.0, 1.0, 0.0], "NonZeroDiagonal { index: 0 }"),
            (33, &[0.0; 1089], "TaxaOutOfRange { n: 33 }"),
        ];
        for (n, m, want) in cases {
            assert_eq!(upgma_merges(n, m).unwrap_err(), want, "n={n}");
        }
    }
}
