use nb_core::n30_gsea::{enrichment_score, permutation_p, GseaError};
#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};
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

fn refusal(e: GseaError) -> String {
    format!("{e:?}")
}
pub fn enrichment_value(scores: &[f64], set: &[bool], p: f64) -> Result<(f64, usize), String> {
    enrichment_score(scores, set, p).map_err(refusal)
}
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

    #[test]
    fn boot_js_exact_text_and_refusals() {
        let want = "import init from \"./nb_pack_30_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        let want = "import init from \"./a-b.js\";\ninit();\n";
        assert_eq!(boot_js("a-b.js").unwrap(), want);
        let want = "import init from \"./nb_pack_30_web.mjs\";\ninit();\n";
        assert_eq!(boot_js("nb_pack_30_web.mjs").unwrap(), want);
        let want = "import init from \"./NB30.js\";\ninit();\n";
        assert_eq!(boot_js("NB30.js").unwrap(), want);
        for b in "bad.wasm,.hidden.js,a..b.js,sub/x.js,bad name.js,.js".split(',') {
            let want = format!("invalid loader filename {b:?}");
            assert_eq!(boot_js(b).unwrap_err(), want);
        }
    }

    #[test]
    fn gsea_values_and_every_refusal() {
        let (s, set): (Vec<f64>, Vec<bool>) = DATA_CSV
            .lines()
            .skip(1)
            .map(|l| {
                let f: Vec<&str> = l.split(',').collect();
                (f[1].parse::<f64>().unwrap(), f[2] == "1")
            })
            .unzip();
        let (es, at) = enrichment_value(&s, &set, 1.0).unwrap();
        assert!((es - 205.0 / 286.0).abs() < 1e-12);
        assert_eq!(at, 3);
        let (es, at) = enrichment_value(&s, &set, 0.0).unwrap();
        assert!((es - 29.0 / 55.0).abs() < 1e-12);
        assert_eq!(at, 6);
        let t = enrichment_value(&[1.0; 4], &[true, false, false, true], 1.0);
        assert_eq!(t, Ok((0.5, 0)));
        let t = enrichment_value(&[1.0, 1.0], &[false, true], 1.0);
        assert_eq!(t, Ok((-1.0, 0)));
        let (s3, m) = ([3.0, 2.0, 1.0], [false, false, true]);
        let (es, p, count) = permutation_value(&s3, &m, 1.0, 7, 10).unwrap();
        assert_eq!((es, p, count), (-1.0, 6.0 / 11.0, 5));
        let c9 = permutation_value(&s3, &m, 1.0, 9, 10).unwrap().2;
        assert_eq!(c9, 6);
        let (nan, tiny) = ([f64::NAN, 0.5], [1.0, 1e-51]);
        let cases: [Case<'_>; 10] = [
            (&[1.0, 0.5], &[true], 1.0, "LengthMismatch(2, 1)"),
            (&[], &[], 1.0, "Empty"),
            (&nan, &[true, false], 1.0, "NonFinite { index: 0 }"),
            (&[1.0], &[true], 1.0, "Size { n: 1 }"),
            (&tiny, &[true, false], 1.0, "OutOfRange { index: 1 }"),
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
        let e = |b| permutation_value(&[1.0, 0.5], &[true, false], 1.0, 0, b).unwrap_err();
        assert_eq!(e(0), "Permutations { b: 0 }");
        assert_eq!(e(10_001), "Permutations { b: 10001 }");
    }
}
