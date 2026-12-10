//! Deterministic sorted RDF N-Triples emitter and `pv shape-validate` invocation.

use crate::ctx_err;
use crate::runner::GameRunTelemetry;
use crate::surfaces::{PlaybackRunKind, PlaybackRunTelemetry};
use crate::wasm_check::WasmCheckResult;
use std::collections::BTreeSet;
use std::fmt::Write as _;
use std::fs;
use std::path::Path;
use std::process::Command;

const ONT_BASE: &str = "https://ont.paiml.dev/v1alpha1/";
const RDF_TYPE: &str = "http://www.w3.org/1999/02/22-rdf-syntax-ns#type";
const XSD_BOOL: &str = "http://www.w3.org/2001/XMLSchema#boolean";
const XSD_INT: &str = "http://www.w3.org/2001/XMLSchema#integer";

/// Aggregated E2E suite report serialized to `game-played.nt`.
#[derive(Clone, Debug)]
pub struct SuiteReport {
    pub deployed_game_count: usize,
    pub runs: Vec<GameRunTelemetry>,
    pub wasm_checks: Vec<WasmCheckResult>,
}

fn iri(kind: &str, id: &str) -> String {
    let clean: String = id
        .bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'/' => b as char,
            _ => '-',
        })
        .collect();
    format!("{ONT_BASE}{kind}/{clean}")
}

fn game_pred(local: &str) -> String {
    format!("{ONT_BASE}game/{local}")
}

const NT_ESCAPES: &[(char, &str)] = &[
    ('\\', "\\\\"),
    ('"', "\\\""),
    ('\u{0008}', "\\b"),
    ('\u{000c}', "\\f"),
    ('\n', "\\n"),
    ('\r', "\\r"),
    ('\t', "\\t"),
];

fn escape_nt_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if let Some((_, esc)) = NT_ESCAPES.iter().find(|(c, _)| *c == ch) {
            out.push_str(esc);
        } else if ch.is_control() {
            let _ = write!(out, "\\u{:04X}", ch as u32);
        } else {
            out.push(ch);
        }
    }
    out
}

fn add_iri(triples: &mut BTreeSet<String>, s: &str, p: &str, o: &str) {
    triples.insert(format!("<{s}> <{p}> <{o}> ."));
}

fn add_str(triples: &mut BTreeSet<String>, s: &str, p: &str, val: &str) {
    triples.insert(format!("<{s}> <{p}> \"{}\" .", escape_nt_string(val)));
}

fn add_bool(triples: &mut BTreeSet<String>, s: &str, p: &str, val: bool) {
    triples.insert(format!("<{s}> <{p}> \"{val}\"^^<{XSD_BOOL}> ."));
}

fn add_int(triples: &mut BTreeSet<String>, s: &str, p: &str, val: usize) {
    triples.insert(format!("<{s}> <{p}> \"{val}\"^^<{XSD_INT}> ."));
}

fn emit_game_run_triples(
    triples: &mut BTreeSet<String>,
    suite: &str,
    run: &GameRunTelemetry,
    wasm_checks: &[WasmCheckResult],
) {
    let node = iri("game-run", &run.slug);
    add_iri(triples, suite, &format!("{ONT_BASE}hasGameRun"), &node);
    add_iri(triples, &node, RDF_TYPE, &format!("{ONT_BASE}GameRun"));
    for wasm in wasm_checks {
        if wasm.rel_path.split('/').next() == Some(run.bundle.as_str()) {
            add_iri(
                triples,
                &node,
                &format!("{ONT_BASE}usesWasmModule"),
                &iri("wasm-module", &wasm.rel_path),
            );
        }
    }
    add_str(triples, &node, &game_pred("slug"), &run.slug);
    add_int(
        triples,
        &node,
        &game_pred("consoleErrorCount"),
        run.console_error_count,
    );
    add_int(
        triples,
        &node,
        &game_pred("httpErrorCount"),
        run.http_error_count,
    );
    for (pred, val) in [
        ("wasmCompiled", run.wasm_compiled),
        ("posterHidden", run.poster_hidden),
        ("canvasNonBlank", run.canvas_non_blank),
        ("canvasAnimated", run.canvas_animated),
        ("stepsAdvanced", run.steps_advanced),
        ("inputResponded", run.input_responded),
        ("humanAiToggled", run.human_ai_toggled),
        ("keyActionResponded", run.key_action_responded),
        ("differentialInputOk", run.differential_input_ok),
        ("pauseFrozeSteps", run.pause_froze_steps),
        ("resumeAdvancedSteps", run.resume_advanced_steps),
        ("resetClean", run.reset_clean),
        ("resizeResponsive", run.resize_responsive),
        ("deterministicReplay", run.deterministic_replay),
        ("invariantOk", run.invariant_ok),
    ] {
        add_bool(triples, &node, &game_pred(pred), val);
    }
    add_str(
        triples,
        &node,
        &game_pred("frameHashBefore"),
        &run.frame_hash_before,
    );
    add_str(
        triples,
        &node,
        &game_pred("frameHashAfter"),
        &run.frame_hash_after,
    );
}

fn emit_wasm_triples(triples: &mut BTreeSet<String>, wasm: &WasmCheckResult) {
    let node = iri("wasm-module", &wasm.rel_path);
    add_iri(triples, &node, RDF_TYPE, &format!("{ONT_BASE}WasmModule"));
    add_bool(triples, &node, &game_pred("wasmValid"), wasm.valid);
    add_str(triples, &node, &game_pred("wasmSha256"), &wasm.sha256);
    add_int(triples, &node, &game_pred("wasmBytes"), wasm.bytes);
}

impl SuiteReport {
    /// Emit deterministic, sorted, blank-node-free RDF N-Triples for `pv shape-validate`.
    #[must_use]
    pub fn to_ntriples(&self) -> String {
        let mut triples = BTreeSet::new();
        let suite = iri("game-suite", "default");
        let validated_wasm = self.wasm_checks.iter().filter(|w| w.valid).count();

        add_iri(
            &mut triples,
            &suite,
            RDF_TYPE,
            &format!("{ONT_BASE}GameSuite"),
        );
        for (pred, val) in [
            ("deployedGameCount", self.deployed_game_count),
            ("testedGameCount", self.runs.len()),
            ("wasmBinaryCount", self.wasm_checks.len()),
            ("validatedWasmCount", validated_wasm),
        ] {
            add_int(&mut triples, &suite, &game_pred(pred), val);
        }

        for run in &self.runs {
            emit_game_run_triples(&mut triples, &suite, run, &self.wasm_checks);
        }
        for wasm in &self.wasm_checks {
            emit_wasm_triples(&mut triples, wasm);
        }

        let mut out = String::new();
        for t in triples {
            let _ = writeln!(out, "{t}");
        }
        out
    }
}

fn ensure_parent(nt_path: &Path) -> Result<(), String> {
    if let Some(parent) = nt_path.parent().filter(|p| !p.as_os_str().is_empty()) {
        ctx_err(&parent.display().to_string(), fs::create_dir_all(parent))?;
    }
    Ok(())
}

fn pb_pred(local: &str) -> String {
    format!("{ONT_BASE}pb/{local}")
}

/// Aggregated `--all-surfaces` report serialized to `studio-played.nt`.
#[derive(Clone, Debug)]
pub struct PlaybackSuiteReport {
    pub deployed_slug_count: usize,
    pub runs: Vec<PlaybackRunTelemetry>,
    pub wasm_checks: Vec<WasmCheckResult>,
}

fn emit_canvas_playback_triples(
    triples: &mut BTreeSet<String>,
    node: &str,
    run: &PlaybackRunTelemetry,
    wasm_checks: &[WasmCheckResult],
) {
    add_iri(
        triples,
        node,
        RDF_TYPE,
        &format!("{ONT_BASE}CanvasPlaybackRun"),
    );
    for wasm in wasm_checks {
        if wasm.rel_path.split('/').next() == Some(run.bundle.as_str()) {
            add_iri(
                triples,
                node,
                &format!("{ONT_BASE}usesWasmModule"),
                &iri("wasm-module", &wasm.rel_path),
            );
        }
    }
    add_str(triples, node, &pb_pred("surface"), &run.surface);
    for (pred, val) in [
        ("canvasNonBlank", run.canvas_non_blank),
        ("differentialInputOk", run.differential_input_ok),
        ("resizeResponsive", run.resize_responsive),
        ("invariantOk", run.invariant_ok),
    ] {
        add_bool(triples, node, &pb_pred(pred), val);
    }
    add_str(
        triples,
        node,
        &pb_pred("frameHashBefore"),
        &run.frame_hash_before,
    );
    add_str(
        triples,
        node,
        &pb_pred("frameHashAfter"),
        &run.frame_hash_after,
    );
}

/// Whether the run must replay identically, and whether it did if that was measured.
fn emit_replay_triples(triples: &mut BTreeSet<String>, node: &str, run: &PlaybackRunTelemetry) {
    if run.requires_replay() {
        add_iri(
            triples,
            node,
            RDF_TYPE,
            &format!("{ONT_BASE}ReplayRequiredRun"),
        );
    }
    if let Some(exact) = run.deterministic_replay {
        add_bool(triples, node, &pb_pred("deterministicReplay"), exact);
    }
}

fn emit_playback_run_triples(
    triples: &mut BTreeSet<String>,
    suite: &str,
    run: &PlaybackRunTelemetry,
    wasm_checks: &[WasmCheckResult],
) {
    let node = iri("playback-run", &format!("{}-{}", run.surface, run.slug));
    add_iri(triples, suite, &format!("{ONT_BASE}hasPlaybackRun"), &node);
    add_str(triples, &node, &pb_pred("slug"), &run.slug);
    add_int(
        triples,
        &node,
        &pb_pred("consoleErrorCount"),
        run.console_error_count,
    );
    add_int(
        triples,
        &node,
        &pb_pred("httpErrorCount"),
        run.http_error_count,
    );
    emit_replay_triples(triples, &node, run);
    match run.kind {
        PlaybackRunKind::Canvas => {
            emit_canvas_playback_triples(triples, &node, run, wasm_checks);
        }
        PlaybackRunKind::Dom => {
            add_iri(
                triples,
                &node,
                RDF_TYPE,
                &format!("{ONT_BASE}DomInteractiveRun"),
            );
            add_bool(
                triples,
                &node,
                &pb_pred("differentialInputOk"),
                run.differential_input_ok,
            );
        }
        PlaybackRunKind::CdpAutomation => {
            add_iri(
                triples,
                &node,
                RDF_TYPE,
                &format!("{ONT_BASE}CdpAutomationRun"),
            );
            add_bool(
                triples,
                &node,
                &pb_pred("assertionPassed"),
                run.assertion_passed,
            );
        }
    }
}

impl PlaybackSuiteReport {
    /// Emit deterministic, sorted, blank-node-free N-Triples conforming to `studio-played.shapes.yaml`.
    #[must_use]
    pub fn to_ntriples(&self) -> String {
        let mut triples = BTreeSet::new();
        let suite = iri("playback-suite", "default");
        let validated_wasm = self.wasm_checks.iter().filter(|w| w.valid).count();

        add_iri(
            &mut triples,
            &suite,
            RDF_TYPE,
            &format!("{ONT_BASE}PlaybackSuite"),
        );
        for (pred, val) in [
            ("deployedSlugCount", self.deployed_slug_count),
            ("testedSlugCount", self.runs.len()),
            ("wasmBinaryCount", self.wasm_checks.len()),
            ("validatedWasmCount", validated_wasm),
        ] {
            add_int(&mut triples, &suite, &pb_pred(pred), val);
        }
        for run in &self.runs {
            emit_playback_run_triples(&mut triples, &suite, run, &self.wasm_checks);
        }
        for wasm in &self.wasm_checks {
            let node = iri("wasm-module", &wasm.rel_path);
            add_iri(
                &mut triples,
                &node,
                RDF_TYPE,
                &format!("{ONT_BASE}WasmModule"),
            );
            add_bool(&mut triples, &node, &pb_pred("wasmValid"), wasm.valid);
            add_str(&mut triples, &node, &pb_pred("wasmSha256"), &wasm.sha256);
            add_int(&mut triples, &node, &pb_pred("wasmBytes"), wasm.bytes);
        }

        let mut out = String::new();
        for t in triples {
            let _ = writeln!(out, "{t}");
        }
        out
    }
}

/// Write `nt_path` for a `PlaybackSuiteReport` and validate with `pv shape-validate`.
pub fn write_and_validate_playback(
    report: &PlaybackSuiteReport,
    pv_bin: &Path,
    shapes_path: &Path,
    nt_path: &Path,
) -> Result<String, String> {
    ensure_parent(nt_path)?;
    let nt = report.to_ntriples();
    ctx_err(&nt_path.display().to_string(), fs::write(nt_path, &nt))?;
    run_pv_shape_validate(pv_bin, shapes_path, nt_path)
}

/// Write `nt_path` and execute `pv shape-validate --shapes <shapes_path> <nt_path>`.
pub fn write_and_shape_validate(
    report: &SuiteReport,
    pv_bin: &Path,
    shapes_path: &Path,
    nt_path: &Path,
) -> Result<String, String> {
    ensure_parent(nt_path)?;
    let nt = report.to_ntriples();
    ctx_err(&nt_path.display().to_string(), fs::write(nt_path, &nt))?;
    run_pv_shape_validate(pv_bin, shapes_path, nt_path)
}

/// Run `pv shape-validate` and require exit code 0.
pub fn run_pv_shape_validate(
    pv_bin: &Path,
    shapes_path: &Path,
    nt_path: &Path,
) -> Result<String, String> {
    let out = ctx_err(
        &format!("run {}", pv_bin.display()),
        Command::new(pv_bin)
            .arg("shape-validate")
            .arg("--shapes")
            .arg(shapes_path)
            .arg(nt_path)
            .output(),
    )?;
    let combined = format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    if out.status.success() {
        Ok(combined.trim().to_string())
    } else {
        Err(format!(
            "pv shape-validate exited {:?}: {}",
            out.status.code(),
            combined.trim()
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(crate) fn sample_passing_run(slug: &str) -> GameRunTelemetry {
        GameRunTelemetry {
            slug: slug.to_string(),
            game_id: "GAME-2D-001".to_string(),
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
            differential_input_ok: true,
            pause_froze_steps: true,
            resume_advanced_steps: true,
            reset_clean: true,
            resize_responsive: true,
            deterministic_replay: true,
            invariant_ok: true,
            frame_hash_before: "0".repeat(64),
            frame_hash_after: "1".repeat(64),
            steps_before: 10,
            steps_after: 42,
            invariant_text: "game-pong-v1 OK".to_string(),
            metric_text: "SCORE 0-0 | HUMAN".to_string(),
        }
    }

    #[test]
    fn emits_deterministic_sorted_ntriples_and_escapes_special_chars() {
        let mut r = sample_passing_run("pong test");
        r.slug = "pong\\\"\u{0008}\u{000c}\n\r\t\u{0001}".to_string();
        let report = SuiteReport {
            deployed_game_count: 1,
            runs: vec![r],
            wasm_checks: vec![WasmCheckResult {
                rel_path: "games2d/mod.wasm".into(),
                bytes: 1024,
                sha256: "a".repeat(64),
                valid: true,
                error: None,
            }],
        };
        let a = report.to_ntriples();
        let b = report.to_ntriples();
        assert_eq!(a, b);
        assert!(a.contains("\\\\\\\"\\b\\f\\n\\r\\t\\u0001"));
        assert!(a.contains("usesWasmModule"));
        assert!(a.contains("<https://ont.paiml.dev/v1alpha1/game-suite/default>"));
        assert!(!a.contains("_:"));

        ensure_parent(Path::new("relative-file.nt")).unwrap();
        assert!(run_pv_shape_validate(
            Path::new("/nonexistent-pv-binary"),
            Path::new("a"),
            Path::new("b"),
        )
        .is_err());
    }
}
