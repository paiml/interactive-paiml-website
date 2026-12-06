//! `--self-test` mutant checks proving known-bad defects fail loudly under SHACL & WASM gates.

use crate::ctx_err;
use crate::rdf::{run_pv_shape_validate, write_and_shape_validate, SuiteReport};
use crate::runner::GameRunTelemetry;
use crate::wasm_check::{validate_wasm_bytes, WasmCheckResult};
use std::fs;
use std::path::Path;

fn baseline_run(slug: &str) -> GameRunTelemetry {
    GameRunTelemetry {
        slug: slug.to_string(),
        game_id: "GAME-TEST-01".to_string(),
        bundle: "games2d".to_string(),
        wasm_compiled: true,
        console_error_count: 0,
        http_error_count: 0,
        poster_hidden: true,
        canvas_non_blank: true,
        canvas_animated: true,
        steps_advanced: true,
        input_responded: true,
        human_ai_toggled: true,
        key_action_responded: true,
        pause_froze_steps: true,
        resume_advanced_steps: true,
        reset_clean: true,
        invariant_ok: true,
        frame_hash_before: "a".repeat(64),
        frame_hash_after: "b".repeat(64),
        steps_before: 5,
        steps_after: 30,
        invariant_text: "game-pong-v1 OK".to_string(),
        metric_text: "SCORE 0 | HUMAN".to_string(),
    }
}

fn baseline_wasm_for(bundle: &str) -> WasmCheckResult {
    WasmCheckResult {
        rel_path: format!("{bundle}/{bundle}_web_bg.wasm"),
        bytes: 4096,
        sha256: "c".repeat(64),
        valid: true,
        error: None,
    }
}

fn expect_mutant_fails(
    label: &str,
    report: &SuiteReport,
    pv_bin: &Path,
    shapes_path: &Path,
    nt_path: &Path,
) -> Result<(), String> {
    let nt = report.to_ntriples();
    ctx_err(&nt_path.display().to_string(), fs::write(nt_path, &nt))?;
    match run_pv_shape_validate(pv_bin, shapes_path, nt_path) {
        Ok(msg) => Err(format!(
            "self-test mutant '{label}' unexpectedly passed: {msg}"
        )),
        Err(_) => Ok(()),
    }
}

fn check_rejected_wasm(valid: bool) -> Result<(), String> {
    if valid {
        Err("self-test mutant 'broken-wasm' unexpectedly validated".into())
    } else {
        Ok(())
    }
}

/// Run positive control and all known-bad mutant falsifications against `shapes_path`.
pub fn run_self_test(pv_bin: &Path, shapes_path: &Path) -> Result<Vec<String>, String> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_nanos());
    let tmp = std::env::temp_dir().join(format!(
        "ipaiml-game-selftest-{}-{nanos}",
        std::process::id()
    ));
    ctx_err(&tmp.display().to_string(), fs::create_dir_all(&tmp))?;
    let nt_path = tmp.join("mutant.nt");

    // 1. Positive control must pass pv shape-validate.
    let mut g3d = baseline_run("battlezone-3d");
    g3d.bundle = "games3d".to_string();
    let good = SuiteReport {
        deployed_game_count: 2,
        runs: vec![baseline_run("pong"), g3d],
        wasm_checks: vec![baseline_wasm_for("games2d"), baseline_wasm_for("games3d")],
    };
    let good_msg = write_and_shape_validate(&good, pv_bin, shapes_path, &nt_path)?;

    // 2. Mutant: broken .wasm (wasm-opt --all-features invalid value type 0x01).
    let bad_wasm_bytes = [
        0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00, 0x01, 0x05, 0x01, 0x60, 0x01, 0x01, 0x00,
    ];
    let bad_wasm = validate_wasm_bytes("mutant/bad.wasm", &bad_wasm_bytes);
    check_rejected_wasm(bad_wasm.valid)?;
    let m_wasm = SuiteReport {
        deployed_game_count: 1,
        runs: vec![baseline_run("pong")],
        wasm_checks: vec![bad_wasm, baseline_wasm_for("games2d")],
    };
    expect_mutant_fails("broken-wasm", &m_wasm, pv_bin, shapes_path, &nt_path)?;

    // 3. Mutant: frozen canvas with lying canvasAnimated == true must STILL fail SHACL not:equals.
    let mut frozen = baseline_run("pong");
    frozen.frame_hash_after = frozen.frame_hash_before.clone();
    let m_frozen = SuiteReport {
        deployed_game_count: 1,
        runs: vec![frozen],
        wasm_checks: vec![baseline_wasm_for("games2d")],
    };
    expect_mutant_fails("frozen-canvas", &m_frozen, pv_bin, shapes_path, &nt_path)?;

    // 4. Mutant: console error during gameplay.
    let mut console_err = baseline_run("pong");
    console_err.console_error_count = 1;
    let m_console = SuiteReport {
        deployed_game_count: 1,
        runs: vec![console_err],
        wasm_checks: vec![baseline_wasm_for("games2d")],
    };
    expect_mutant_fails("console-error", &m_console, pv_bin, shapes_path, &nt_path)?;

    // 5. Mutant: HTTP >= 400 asset/API error during gameplay.
    let mut http_err = baseline_run("pong");
    http_err.http_error_count = 1;
    let m_http = SuiteReport {
        deployed_game_count: 1,
        runs: vec![http_err],
        wasm_checks: vec![baseline_wasm_for("games2d")],
    };
    expect_mutant_fails("http-error", &m_http, pv_bin, shapes_path, &nt_path)?;

    // 6. Mutant: missing game (< 100% E2E coverage).
    let m_coverage = SuiteReport {
        deployed_game_count: 2,
        runs: vec![baseline_run("pong")],
        wasm_checks: vec![baseline_wasm_for("games2d")],
    };
    expect_mutant_fails(
        "incomplete-coverage",
        &m_coverage,
        pv_bin,
        shapes_path,
        &nt_path,
    )?;

    // 7. Mutant: unresponsive input.
    let mut bad_input = baseline_run("pong");
    bad_input.input_responded = false;
    let m_input = SuiteReport {
        deployed_game_count: 1,
        runs: vec![bad_input],
        wasm_checks: vec![baseline_wasm_for("games2d")],
    };
    expect_mutant_fails(
        "unresponsive-input",
        &m_input,
        pv_bin,
        shapes_path,
        &nt_path,
    )?;

    // 8. Mutant: simulation invariant violation.
    let mut bad_inv = baseline_run("pong");
    bad_inv.invariant_ok = false;
    let m_inv = SuiteReport {
        deployed_game_count: 1,
        runs: vec![bad_inv],
        wasm_checks: vec![baseline_wasm_for("games2d")],
    };
    expect_mutant_fails("broken-invariant", &m_inv, pv_bin, shapes_path, &nt_path)?;

    let _ = fs::remove_dir_all(&tmp);
    Ok(vec![
        format!("positive-control: {good_msg}"),
        "mutant-rejected: broken-wasm (0x01 value type)".into(),
        "mutant-rejected: frozen-canvas (frameHashBefore == frameHashAfter, canvasAnimated=true)"
            .into(),
        "mutant-rejected: console-error (consoleErrorCount=1)".into(),
        "mutant-rejected: http-error (httpErrorCount=1)".into(),
        "mutant-rejected: incomplete-coverage (1/2 games)".into(),
        "mutant-rejected: unresponsive-input (inputResponded=false)".into(),
        "mutant-rejected: broken-invariant (invariantOk=false)".into(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_test_passes_all_mutants_and_catches_unexpected_pass() {
        let pv = Path::new("pv");
        let shapes = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../contracts/games/game-played.shapes.yaml");
        let log = run_self_test(pv, &shapes).expect("self-test");
        assert_eq!(log.len(), 8);

        let tmp = std::env::temp_dir().join(format!("ipaiml-st-err-{}", std::process::id()));
        fs::create_dir_all(&tmp).unwrap();
        let nt = tmp.join("ok.nt");
        let good = SuiteReport {
            deployed_game_count: 1,
            runs: vec![baseline_run("pong")],
            wasm_checks: vec![baseline_wasm_for("games2d")],
        };
        assert!(check_rejected_wasm(true).is_err());
        assert!(expect_mutant_fails("unexpected-good", &good, pv, &shapes, &nt).is_err());
        let _ = fs::remove_dir_all(&tmp);
    }
}
