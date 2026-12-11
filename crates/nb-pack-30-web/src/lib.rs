use nb_core::n30_gsea::{enrichment_score, permutation_p, GseaError};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_30_web.js";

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

/// Refusal text: the kernel's `GseaError` in Debug form.
fn refusal(e: GseaError) -> String {
    format!("{e:?}")
}

/// Running enrichment score `(ES, 0-based position)`; a refusal is the kernel's `GseaError` as text.
pub fn enrichment_value(scores: &[f64], set: &[bool], p: f64) -> Result<(f64, usize), String> {
    enrichment_score(scores, set, p).map_err(refusal)
}

/// Permutation p-value `(ES, p, count)` from `b` seeded shuffles; a refusal is text.
pub fn permutation_value(
    scores: &[f64],
    set: &[bool],
    p: f64,
    seed: u64,
    b: usize,
) -> Result<(f64, f64, usize), String> {
    permutation_p(scores, set, p, seed, b).map_err(refusal)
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
        include_str!("../../../site/content/notebooks/data/synthetic_gsea_n30.csv");
    type Case<'a> = (&'a [f64], &'a [bool], f64, &'static str);

    fn data() -> (Vec<f64>, Vec<bool>) {
        DATA_CSV
            .lines()
            .skip(1)
            .map(|l| {
                let f: Vec<&str> = l.split(',').collect();
                (f[1].parse::<f64>().unwrap(), f[2] == "1")
            })
            .unzip()
    }

    #[test]
    fn boot_js_exact_text_for_each_valid_name() {
        let want = "import init from \"./nb_pack_30_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        let want = "import init from \"./a-b.js\";\ninit();\n";
        assert_eq!(boot_js("a-b.js").unwrap(), want);
        let want = "import init from \"./nb_pack_30_web.mjs\";\ninit();\n";
        assert_eq!(boot_js("nb_pack_30_web.mjs").unwrap(), want);
        let want = "import init from \"./NB30.js\";\ninit();\n";
        assert_eq!(boot_js("NB30.js").unwrap(), want);
    }

    #[test]
    fn boot_js_refuses_each_bad_name_class() {
        for bad in [
            "bad.wasm",
            ".hidden.js",
            "a..b.js",
            "sub/x.js",
            "bad name.js",
            ".js",
        ] {
            let want = format!("invalid loader filename {bad:?}");
            assert_eq!(boot_js(bad).unwrap_err(), want);
        }
    }

    #[test]
    fn data_table_matches_hand_running_sum() {
        // 5 members (weight sum 7.8 at p = 1), 11 non-members, step -1/11. Peak 21/26 - 1/11 = 205/286 at G04.
        // At p = 0 every member weighs 1 (sum 5): peak 4/5 - 3/11 = 29/55 at G07.
        let (s, set) = data();
        let (es, at) = enrichment_value(&s, &set, 1.0).unwrap();
        assert!((es - 205.0 / 286.0).abs() < 1e-12);
        assert_eq!(at, 3);
        let (es, at) = enrichment_value(&s, &set, 0.0).unwrap();
        assert!((es - 29.0 / 55.0).abs() < 1e-12);
        assert_eq!(at, 6);
    }

    #[test]
    fn ties_keep_the_first_position_and_sign() {
        // Steps 1/2 and -1/2 give |R| = 1/2 at positions 0 and 2; the first one wins.
        let set = [true, false, false, true];
        assert_eq!(enrichment_value(&[1.0; 4], &set, 1.0), Ok((0.5, 0)));
        // One member of weight 1 against one miss: R_0 = -1.
        assert_eq!(
            enrichment_value(&[1.0, 1.0], &[false, true], 1.0),
            Ok((-1.0, 0))
        );
    }

    #[test]
    fn permutation_counts_every_shuffle_of_two() {
        // Both shuffles of two equal scores give |ES| = 1 = observed, so count = B and p = 1.
        assert_eq!(
            permutation_value(&[1.0, 1.0], &[true, false], 1.0, 0, 1),
            Ok((1.0, 1.0, 1))
        );
        assert_eq!(
            permutation_value(&[1.0, 1.0], &[true, false], 1.0, 9, 7),
            Ok((1.0, 1.0, 7))
        );
        let (s, set) = data();
        let (es, p, count) = permutation_value(&s, &set, 1.0, 42, 100).unwrap();
        assert!((es - 205.0 / 286.0).abs() < 1e-12);
        assert_eq!(p, (1 + count) as f64 / 101.0);
    }

    #[test]
    fn every_refusal_is_its_debug_text() {
        let cases: [Case<'_>; 10] = [
            (&[1.0, 0.5], &[true], 1.0, "LengthMismatch(2, 1)"),
            (&[], &[], 1.0, "Empty"),
            (
                &[f64::NAN, 0.5],
                &[true, false],
                1.0,
                "NonFinite { index: 0 }",
            ),
            (&[1.0], &[true], 1.0, "Size { n: 1 }"),
            (
                &[1.0, 1e-51],
                &[true, false],
                1.0,
                "OutOfRange { index: 1 }",
            ),
            (&[1.0, 0.5], &[true, false], 5.0, "Exponent"),
            (&[0.5, 1.0], &[true, false], 1.0, "NotSorted { index: 1 }"),
            (&[1.0, 0.5], &[false, false], 1.0, "NoMembers"),
            (&[1.0, 0.5], &[true, true], 1.0, "NoNonMembers"),
            (&[0.0, 0.0], &[true, false], 1.0, "ZeroWeight"),
        ];
        for (s, set, p, want) in cases {
            assert_eq!(enrichment_value(s, set, p).unwrap_err(), want);
            assert_eq!(permutation_value(s, set, p, 0, 1).unwrap_err(), want);
        }
        let (s, set) = ([1.0, 0.5], [true, false]);
        assert_eq!(
            permutation_value(&s, &set, 1.0, 0, 0).unwrap_err(),
            "Permutations { b: 0 }"
        );
        assert_eq!(
            permutation_value(&s, &set, 1.0, 0, 10_001).unwrap_err(),
            "Permutations { b: 10001 }"
        );
    }
}
