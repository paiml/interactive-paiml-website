use nb_core::n26_bandit::{pseudo_regret, run};

#[cfg(target_arch = "wasm32")]
use wasm_bindgen::{closure::Closure, prelude::*, JsCast};

/// Default `wasm-bindgen --target web` loader filename.
pub const DEFAULT_LOADER_FILENAME: &str = "nb_pack_26_web.js";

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

/// Cumulative pseudo-regret; a refusal is the kernel's `BanditError` in Debug text.
pub fn regret_value(means: &[f64], pulls: &[u64]) -> Result<f64, String> {
    pseudo_regret(means, pulls).map_err(|e| format!("{e:?}"))
}

/// UCB1 play: pulls per arm and pseudo-regret; a refusal is the kernel's `BanditError` as text.
pub fn play_value(means: &[f64], rounds: u64, seed: u64) -> Result<(Vec<u64>, f64), String> {
    run(means, rounds, seed).map_err(|e| format!("{e:?}"))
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
        include_str!("../../../site/content/notebooks/data/synthetic_bandit_n26.csv");
    type Case<'a> = (&'a [f64], &'a [u64], &'a str);
    #[test]
    fn boot_js_matches_the_n26_loader() {
        let want = "import init from \"./nb_pack_26_web.js\";\ninit();\n";
        assert_eq!(boot_js(DEFAULT_LOADER_FILENAME).unwrap(), want);
        let hyphen = "import init from \"./a-b.js\";\ninit();\n";
        assert_eq!(boot_js("a-b.js").unwrap(), hyphen);
        let mjs = "import init from \"./nb_pack_26_web.mjs\";\ninit();\n";
        assert_eq!(boot_js("nb_pack_26_web.mjs").unwrap(), mjs);
        let upper = "import init from \"./NB_Pack.js\";\ninit();\n";
        assert_eq!(boot_js("NB_Pack.js").unwrap(), upper);
        for bad in ["../bad.js", "bad.wasm", "bad name.js", ".js"] {
            assert!(boot_js(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn regret_value_is_hand_computed() {
        // Best 0.75 is the middle arm: terms 1 * 0.5 + 2 * 0 + 4 * 0.25 = 1.5.
        // A min-based best gives 1 * 0 + 2 * (-0.5) + 4 * (-0.25) = -2.
        assert_eq!(regret_value(&[0.25, 0.75, 0.5], &[1, 2, 4]), Ok(1.5));
        // Zero mean is exempt from the floor: gap 0.5, one pull: 0.5.
        assert_eq!(regret_value(&[0.0, 0.5], &[1, 1]), Ok(0.5));
        // 100000 pulls of gap 0.5 is 50000; 100001 is over the total.
        assert_eq!(regret_value(&[1.0, 0.5], &[0, 100_000]), Ok(50_000.0));
        let cases: &[Case<'_>] = &[
            (&[1.0, 0.5], &[0, 100_001], "Rounds"),
            (&[0.5], &[1], "ArmCount { got: 1 }"),
            (&[0.5, 0.5], &[0, 0], "Empty"),
            (&[f64::NAN, 0.5], &[1, 1], "NonFinite { index: 0 }"),
            (&[1.0, 2.0], &[1, 1], "OutOfRange { index: 1 }"),
        ];
        for (means, pulls, want) in cases {
            assert_eq!(regret_value(means, pulls).unwrap_err(), *want);
        }
    }

    #[test]
    fn play_value_is_hand_computed() {
        // Means 1.0 and 0.0 are deterministic. Rounds 1-2 play arms 0 then 1 (unplayed first).
        // Round 3 ties at index 1 + b against b, so arm 0: pulls [2, 1], regret 1 * (1 - 0) = 1.
        assert_eq!(play_value(&[1.0, 0.0], 1, 7), Ok((vec![1, 0], 0.0)));
        assert_eq!(play_value(&[1.0, 0.0], 2, 7), Ok((vec![1, 1], 1.0)));
        assert_eq!(play_value(&[1.0, 0.0], 3, 7), Ok((vec![2, 1], 1.0)));
        // Draws pinned in the kernel's run_table: seed 0 gives [1, 2], regret 2 * 0.25 = 0.5;
        // seed 7 gives [2, 1], regret 1 * 0.25 = 0.25.
        assert_eq!(play_value(&[0.75, 0.5], 3, 0), Ok((vec![1, 2], 0.5)));
        assert_eq!(play_value(&[0.75, 0.5], 3, 7), Ok((vec![2, 1], 0.25)));
        assert_eq!(play_value(&[0.5], 1, 0).unwrap_err(), "ArmCount { got: 1 }");
        assert_eq!(play_value(&[1.0, 0.0], 0, 0).unwrap_err(), "Rounds");
        assert_eq!(play_value(&[1.0, 0.0], 100_001, 0).unwrap_err(), "Rounds");
    }

    #[test]
    fn data_pack_regret_is_hand_computed() {
        // Rows (true_mean, pulls): (0.20, 40), (0.55, 300), (0.35, 120), (0.80, 540). Best 0.80,
        // gaps 0.60, 0.25, 0.45, 0: regret 40 * 0.6 + 300 * 0.25 + 120 * 0.45 = 24 + 75 + 54 = 153.
        let mut means = Vec::new();
        let mut pulls = Vec::new();
        for line in DATA_CSV.lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            means.push(f[1].parse::<f64>().unwrap());
            pulls.push(f[2].parse::<u64>().unwrap());
        }
        assert_eq!((means.len(), pulls.iter().sum::<u64>()), (4, 1000));
        assert!((regret_value(&means, &pulls).unwrap() - 153.0).abs() < 1e-9);
    }
}
