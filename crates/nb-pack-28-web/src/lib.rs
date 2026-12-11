use nb_core::n28_pwm::{counts_to_pwm, information_content, scan};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_28_web.js";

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

/// Count matrix to PWM; a refusal is the kernel's `PwmError` in Debug text.
pub fn pwm_value(columns: &[[u32; 4]], pseudocount: f64) -> Result<Vec<[f64; 4]>, String> {
    counts_to_pwm(columns, pseudocount).map_err(|e| format!("{e:?}"))
}

/// Information content in bits per PWM column; a refusal is the kernel's `PwmError` as text.
pub fn ic_value(pwm: &[[f64; 4]]) -> Result<Vec<f64>, String> {
    pwm.iter()
        .map(|col| information_content(col).map_err(|e| format!("{e:?}")))
        .collect()
}

/// Log-odds window score in bits; a refusal is the kernel's `PwmError` as text.
pub fn scan_value(pwm: &[[f64; 4]], window: &[u8]) -> Result<f64, String> {
    scan(pwm, window).map_err(|e| format!("{e:?}"))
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
        include_str!("../../../site/content/notebooks/data/synthetic_pwm_n28.csv");

    type Case<'a> = (&'a [[u32; 4]], f64, &'a str);

    #[test]
    fn boot_js_exact_text_for_each_valid_name() {
        let js = |n: &str| boot_js(n).unwrap();
        let want = "import init from \"./nb_pack_28_web.js\";\ninit();\n";
        assert_eq!(js(DEFAULT_LOADER_FILENAME), want);
        assert_eq!(js("a-b.js"), "import init from \"./a-b.js\";\ninit();\n");
        assert_eq!(js("NB28.js"), "import init from \"./NB28.js\";\ninit();\n");
        let mjs = "import init from \"./nb_pack_28_web.mjs\";\ninit();\n";
        assert_eq!(js("nb_pack_28_web.mjs"), mjs);
    }

    #[test]
    fn boot_js_refusals_are_text() {
        let err = |n: &str| boot_js(n).unwrap_err();
        assert_eq!(err("bad.wasm"), "invalid loader filename \"bad.wasm\"");
        assert_eq!(err(".js"), "invalid loader filename \".js\"");
        assert_eq!(err(".hidden.js"), "invalid loader filename \".hidden.js\"");
        assert_eq!(err("a..b.js"), "invalid loader filename \"a..b.js\"");
        assert_eq!(err("sub/x.js"), "invalid loader filename \"sub/x.js\"");
        assert_eq!(
            err("bad name.js"),
            "invalid loader filename \"bad name.js\""
        );
    }

    #[test]
    fn pwm_value_refusals_are_text_in_kernel_precedence() {
        let cases: [Case<'_>; 7] = [
            (&[], 4.0, "Empty"),
            (&[[4; 4]; 65], 4.0, "TooWide { width: 65 }"),
            (&[[4; 4]], f64::NAN, "PseudocountNotFinite"),
            (&[[4; 4]], 0.0005, "PseudocountOutOfRange"),
            (&[[0; 4]], 4.0, "ZeroTotal"),
            (&[[0; 4], [1, 0, 0, 0]], 4.0, "ZeroTotal"),
            (&[[4; 4], [1, 1, 1, 0]], 4.0, "RaggedTotals { column: 1 }"),
        ];
        for (columns, pseudo, want) in cases {
            assert_eq!(pwm_value(columns, pseudo).unwrap_err(), want);
        }
    }

    #[test]
    fn ic_and_scan_hand_values_and_refusals() {
        let col = [0.5, 0.25, 0.125, 0.125];
        // H = 1.75 bits gives IC 0.25; a uniform column gives 0.
        assert_eq!(ic_value(&[col, [0.25; 4]]), Ok(vec![0.25, 0.0]));
        // A scores +1 and G scores -1 at this column; "AG" over (col, uniform) is 1 + 0.
        assert_eq!(scan_value(&[col], b"A"), Ok(1.0));
        assert_eq!(scan_value(&[col], b"G"), Ok(-1.0));
        assert_eq!(scan_value(&[col, [0.25; 4]], b"AG"), Ok(1.0));
        let ic = |p: &[[f64; 4]]| ic_value(p).unwrap_err();
        let sc = |p: &[[f64; 4]], w: &[u8]| scan_value(p, w).unwrap_err();
        let wide = [[0.25; 4]; 65];
        assert_eq!(ic(&[[f64::NAN, 0.0, 0.5, 0.5]]), "NonFinite");
        assert_eq!(ic(&[[1.5, -0.5, 0.0, 0.0]]), "OutOfRange");
        assert_eq!(ic(&[[0.5; 4]]), "NotNormalized");
        assert_eq!(sc(&[col], b"AA"), "LengthMismatch { want: 1, got: 2 }");
        assert_eq!(sc(&[], b""), "Empty");
        assert_eq!(sc(&wide, &[b'A'; 65]), "TooWide { width: 65 }");
        assert_eq!(sc(&[[f64::NAN, 0.0, 0.0, 0.0]], b"A"), "NonFinite");
        assert_eq!(sc(&[[0.0, 0.5, 0.25, 0.25]], b"A"), "OutOfRange");
        assert_eq!(sc(&[col], b"x"), "BadBase { position: 0 }");
    }

    #[test]
    fn data_pack_pwm_ic_and_scan_are_hand_derived() {
        let cols: Vec<[u32; 4]> = DATA_CSV
            .lines()
            .skip(1)
            .map(|l| {
                let f: Vec<u32> = l.split(',').map(|x| x.parse().unwrap()).collect();
                [f[0], f[1], f[2], f[3]]
            })
            .collect();
        // Every column sums to n = 10; pseudocount 6 gives denominator 16. Column 0 is (8,1,0,1),
        // so its PWM column is (9.5, 2.5, 1.5, 2.5) / 16 = (19, 5, 3, 5) / 32, exact in binary.
        let pwm = pwm_value(&cols, 6.0).unwrap();
        assert_eq!(pwm[0], [0.59375, 0.15625, 0.09375, 0.15625]);
        // IC = 2 - H = (19 log2 19 + 10 log2 5 + 3 log2 3) / 32 - 3.
        let ic = ic_value(&pwm).unwrap();
        let want = (19.0 * 19f64.log2() + 10.0 * 5f64.log2() + 3.0 * 3f64.log2()) / 32.0 - 3.0;
        assert!((ic[0] - want).abs() < 1e-9);
        // Consensus AGCTTAGC: four columns with max count 8 (cell 19/8) and four with max 9
        // (cell 21/8), so the score is 4 log2(19/8) + 4 log2(21/8).
        let score = scan_value(&pwm, b"AGCTTAGC").unwrap();
        let want = 4.0 * (19f64.log2() + 21f64.log2()) - 24.0;
        assert!((score - want).abs() < 1e-9);
    }
}
