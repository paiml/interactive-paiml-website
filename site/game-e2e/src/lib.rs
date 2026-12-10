//! Pure-Rust E2E WASM game mechanics harness & SHACL verifier for `interactive.paiml.com`.

pub mod catalog;
pub mod cdp;
pub mod clock;
pub mod pixel;
pub mod rdf;
pub mod runner;
pub mod selftest;
pub mod selftest_cdp;
pub mod server;
pub mod surfaces;
pub mod wasm_check;

use catalog::{discover_games, discover_wasm_files};
use cdp::{find_chrome, CdpDriver, ChromeProcess};
use clock::VIRTUAL_CLOCK_INIT_JS;
use rdf::{write_and_shape_validate, SuiteReport};
use runner::{verify_game_with_driver, GameRunTelemetry};
use selftest::run_self_test;
use selftest_cdp::run_self_test_cdp;
use server::StaticServer;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::time::Duration;
pub use surfaces::{finalize_playback_suite, format_playback_table};
use wasm_check::validate_all_wasm;

/// Format a contextual error uniformly without per-site closure duplication.
pub(crate) fn ctx_err<T, E: std::fmt::Display>(ctx: &str, res: Result<T, E>) -> Result<T, String> {
    res.map_err(|e| format!("{ctx}: {e}"))
}

/// Parsed CLI configuration for `game-e2e`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CliConfig {
    pub site_dir: PathBuf,
    pub public_dir: PathBuf,
    pub shapes_path: PathBuf,
    pub out_nt: PathBuf,
    pub pv_bin: PathBuf,
    pub chrome_bin: Option<String>,
    pub build_site: bool,
    pub self_test: bool,
    pub self_test_cdp: bool,
    pub all_surfaces: bool,
    pub max_per_surface: Option<usize>,
}

impl Default for CliConfig {
    fn default() -> Self {
        Self {
            site_dir: PathBuf::from("site"),
            public_dir: PathBuf::from("site/public"),
            shapes_path: PathBuf::from("contracts/games/game-played.shapes.yaml"),
            out_nt: PathBuf::from("game-played.nt"),
            pv_bin: PathBuf::from("pv"),
            chrome_bin: None,
            build_site: false,
            self_test: false,
            self_test_cdp: false,
            all_surfaces: false,
            max_per_surface: None,
        }
    }
}

fn apply_value_flag(cfg: &mut CliConfig, flag: &str, val: &str) {
    if flag == "--chrome" {
        cfg.chrome_bin = Some(val.to_string());
        return;
    }
    let path = PathBuf::from(val);
    let slot = match flag {
        "--site" => &mut cfg.site_dir,
        "--public" => &mut cfg.public_dir,
        "--shapes" => &mut cfg.shapes_path,
        "--out-nt" => &mut cfg.out_nt,
        _ => &mut cfg.pv_bin,
    };
    *slot = path;
}

fn apply_bool_flag(cfg: &mut CliConfig, flag: &str) -> bool {
    match flag {
        "--build" => cfg.build_site = true,
        "--self-test" => cfg.self_test = true,
        "--self-test-cdp" => cfg.self_test_cdp = true,
        "--all-surfaces" => cfg.all_surfaces = true,
        _ => return false,
    }
    true
}

fn apply_all_surfaces_defaults(cfg: &mut CliConfig, shapes_set: bool, out_nt_set: bool) {
    if cfg.all_surfaces && !shapes_set {
        cfg.shapes_path = PathBuf::from("contracts/playback/studio-played.shapes.yaml");
    }
    if cfg.all_surfaces && !out_nt_set {
        cfg.out_nt = PathBuf::from("studio-played.nt");
    }
}

/// Parse CLI arguments into `CliConfig`.
pub fn parse_args(args: &[String]) -> Result<CliConfig, String> {
    let mut cfg = CliConfig::default();
    let mut shapes_set = false;
    let mut out_nt_set = false;
    let mut idx = 0;
    while idx < args.len() {
        let arg = args[idx].as_str();
        if apply_bool_flag(&mut cfg, arg) {
            idx += 1;
            continue;
        }
        match arg {
            "--max-per-surface" => {
                let val = args
                    .get(idx + 1)
                    .ok_or_else(|| "missing value after --max-per-surface".to_string())?;
                cfg.max_per_surface = Some(ctx_err("parse --max-per-surface", val.parse())?);
                idx += 2;
            }
            "--site" | "--public" | "--shapes" | "--out-nt" | "--pv" | "--chrome" => {
                let val = args
                    .get(idx + 1)
                    .ok_or_else(|| format!("missing value after {arg}"))?;
                shapes_set |= arg == "--shapes";
                out_nt_set |= arg == "--out-nt";
                apply_value_flag(&mut cfg, arg, val);
                idx += 2;
            }
            other => return Err(format!("unknown argument: {other}")),
        }
    }
    apply_all_surfaces_defaults(&mut cfg, shapes_set, out_nt_set);
    Ok(cfg)
}

/// Format an aligned ASCII summary table across all tested games.
#[must_use]
pub fn format_summary_table(runs: &[GameRunTelemetry], shape_verdict: &str) -> String {
    let mut out = String::from(
        "SLUG | BUNDLE | STEPS | FRAME_A..FRAME_B | MODE | KEYS | PAUSE | RESUME | RESET | INV | ERR | VERDICT\n",
    );
    for r in runs {
        let ha = &r.frame_hash_before[..8.min(r.frame_hash_before.len())];
        let hb = &r.frame_hash_after[..8.min(r.frame_hash_after.len())];
        let verdict = if r.all_passed() {
            "GAME PLAYED"
        } else {
            "FAIL"
        };
        use std::fmt::Write;
        let _ = writeln!(
            out,
            "{} | {} | {}->{} | {}..{} | {} | {} | {} | {} | {} | {} | c:{} h:{} | {}",
            r.slug,
            r.bundle,
            r.steps_before,
            r.steps_after,
            ha,
            hb,
            r.human_ai_toggled,
            r.key_action_responded,
            r.pause_froze_steps,
            r.resume_advanced_steps,
            r.reset_clean,
            r.invariant_ok,
            r.console_error_count,
            r.http_error_count,
            verdict
        );
    }
    out.push_str(shape_verdict);
    out
}

/// Evaluate all game runs and enforce 100% pass rate + `pv shape-validate`.
pub fn finalize_suite(
    report: &SuiteReport,
    pv_bin: &Path,
    shapes_path: &Path,
    out_nt: &Path,
) -> Result<String, String> {
    let invalid_wasm: Vec<String> = report
        .wasm_checks
        .iter()
        .filter(|w| !w.valid)
        .map(|w| {
            format!(
                "{} ({})",
                w.rel_path,
                w.error.as_deref().unwrap_or("invalid")
            )
        })
        .collect();
    if !invalid_wasm.is_empty() {
        return Err(format!("invalid .wasm binary detected: {invalid_wasm:?}"));
    }
    if report.runs.len() != report.deployed_game_count {
        return Err(format!(
            "incomplete game coverage: tested {} of {} deployed games",
            report.runs.len(),
            report.deployed_game_count
        ));
    }
    let mut seen_slugs = BTreeSet::new();
    for r in &report.runs {
        if !seen_slugs.insert(r.slug.as_str()) {
            return Err(format!("duplicate game run slug: {}", r.slug));
        }
    }
    let failed: Vec<&str> = report
        .runs
        .iter()
        .filter(|r| !r.all_passed())
        .map(|r| r.slug.as_str())
        .collect();
    let verdict = write_and_shape_validate(report, pv_bin, shapes_path, out_nt)?;
    if !failed.is_empty() {
        return Err(format!("games failed gameplay invariants: {failed:?}"));
    }
    Ok(format_summary_table(&report.runs, &verdict))
}

/// Execute CLI workflow (`--self-test`, `--self-test-cdp`, `--all-surfaces`, or full live headless-Chrome games suite).
pub fn run_cli(args: &[String]) -> Result<String, String> {
    let cfg = parse_args(args)?;
    if cfg.self_test {
        let log = run_self_test(&cfg.pv_bin, &cfg.shapes_path)?;
        return Ok(log.join("\n"));
    }
    if cfg.self_test_cdp {
        let chrome_bin = cfg.chrome_bin.map_or_else(find_chrome, Ok)?;
        let log = run_self_test_cdp(&chrome_bin)?;
        return Ok(log.join("\n"));
    }
    if cfg.build_site {
        let stamp = site_prerender::stamp::BuildStamp::from_git(&cfg.site_dir)?;
        site_prerender::build(&cfg.site_dir, &cfg.public_dir, &stamp)?;
    }
    if cfg.all_surfaces {
        return surfaces::run_all_surfaces_cli(&cfg);
    }
    let games = discover_games(&cfg.site_dir)?;
    let wasm_paths = discover_wasm_files(&cfg.public_dir)?;
    let wasm_checks = validate_all_wasm(&cfg.public_dir, &wasm_paths)?;

    let server = StaticServer::start(cfg.public_dir.clone())?;
    let chrome_bin = cfg.chrome_bin.map_or_else(find_chrome, Ok)?;
    let chrome = ChromeProcess::launch(&chrome_bin, Duration::from_secs(45))?;
    let mut client = chrome.connect_page()?;
    client.add_init_script(VIRTUAL_CLOCK_INIT_JS)?;

    let mut runs = Vec::with_capacity(games.len());
    for g in &games {
        runs.push(verify_game_with_driver(&mut client, &server, g)?);
    }

    let report = SuiteReport {
        deployed_game_count: games.len(),
        runs,
        wasm_checks,
    };
    finalize_suite(&report, &cfg.pv_bin, &cfg.shapes_path, &cfg.out_nt)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wasm_check::WasmCheckResult;

    fn sample_passing_run(slug: &str) -> GameRunTelemetry {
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
    fn parses_cli_flags_formats_table_and_validates_suite_invariants() {
        let args: Vec<String> = [
            "--build",
            "--self-test",
            "--self-test-cdp",
            "--all-surfaces",
            "--max-per-surface",
            "3",
            "--site",
            "s",
            "--public",
            "p",
            "--shapes",
            "sh",
            "--out-nt",
            "nt",
            "--pv",
            "pv",
        ]
        .into_iter()
        .map(String::from)
        .collect();
        let cfg = parse_args(&args).expect("parse");
        assert!(cfg.build_site && cfg.self_test && cfg.self_test_cdp);
        assert_eq!(cfg.site_dir, PathBuf::from("s"));
        assert_eq!(cfg.public_dir, PathBuf::from("p"));
        assert_eq!(cfg.shapes_path, PathBuf::from("sh"));
        assert_eq!(cfg.out_nt, PathBuf::from("nt"));
        assert_eq!(cfg.pv_bin, PathBuf::from("pv"));

        assert!(parse_args(&["--site".into()]).is_err());
        assert!(parse_args(&["--max-per-surface".into()]).is_err());
        assert!(parse_args(&["--max-per-surface".into(), "x".into()]).is_err());
        assert!(parse_args(&["--unknown".into()]).is_err());

        let shapes = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../contracts/games/game-played.shapes.yaml");
        let tmp = std::env::temp_dir().join(format!("ipaiml-lib-test-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let out_nt = tmp.join("sub/out.nt");

        let mut bad_run = sample_passing_run("pong");
        bad_run.canvas_animated = false;
        let table_fail = format_summary_table(std::slice::from_ref(&bad_run), "verdict");
        assert!(table_fail.contains("FAIL"));

        let good_wasm = WasmCheckResult {
            rel_path: "games2d/a.wasm".into(),
            bytes: 100,
            sha256: "a".repeat(64),
            valid: true,
            error: None,
        };
        let rep_bad_run = SuiteReport {
            deployed_game_count: 1,
            runs: vec![bad_run],
            wasm_checks: vec![good_wasm.clone()],
        };
        assert!(finalize_suite(&rep_bad_run, Path::new("/bin/true"), &shapes, &out_nt).is_err());

        let rep_dup = SuiteReport {
            deployed_game_count: 2,
            runs: vec![sample_passing_run("pong"), sample_passing_run("pong")],
            wasm_checks: vec![good_wasm.clone()],
        };
        assert!(finalize_suite(&rep_dup, Path::new("pv"), &shapes, &out_nt).is_err());

        let mut bad_wasm = good_wasm.clone();
        bad_wasm.valid = false;

        let rep_bad_wasm = SuiteReport {
            deployed_game_count: 1,
            runs: vec![sample_passing_run("pong")],
            wasm_checks: vec![bad_wasm],
        };
        assert!(finalize_suite(&rep_bad_wasm, Path::new("pv"), &shapes, &out_nt).is_err());

        let rep_short = SuiteReport {
            deployed_game_count: 2,
            runs: vec![sample_passing_run("pong")],
            wasm_checks: vec![good_wasm.clone()],
        };
        assert!(finalize_suite(&rep_short, Path::new("pv"), &shapes, &out_nt).is_err());

        let rep_ok = SuiteReport {
            deployed_game_count: 1,
            runs: vec![sample_passing_run("pong")],
            wasm_checks: vec![good_wasm],
        };
        let summary = finalize_suite(&rep_ok, Path::new("pv"), &shapes, &out_nt).expect("ok");
        assert!(summary.contains("GAME PLAYED"));

        let st_out = run_cli(&[
            "--self-test".into(),
            "--shapes".into(),
            shapes.to_string_lossy().into_owned(),
        ])
        .expect("self-test via run_cli");
        assert!(st_out.contains("positive-control"));
        assert!(run_cli(&[
            "--self-test-cdp".into(),
            "--chrome".into(),
            "/nonexistent-chrome-bin".into(),
        ])
        .is_err());
        assert!(run_cli(&[
            "--all-surfaces".into(),
            "--site".into(),
            "/nonexistent-site-dir".into(),
        ])
        .is_err());

        let _ = std::fs::remove_dir_all(&tmp);
    }

    struct MockPageState {
        route: String,
        steps: u64,
        paused: bool,
        human: bool,
        frame: u8,
    }

    fn mock_eval_reply(expr: &str, st: &mut MockPageState) -> serde_json::Value {
        if expr.contains("document.readyState")
            || expr.contains("scrollIntoView")
            || expr.contains("__studioClock.reseed")
        {
            return serde_json::json!({"result":{"value":true}});
        }
        if expr.contains("__studioClock.stepFrames")
            || expr.contains("__studioClock.flushCompositorFrames")
        {
            if !st.paused {
                st.steps += 4;
            }
            return serde_json::json!({"result":{"value":1016.6667}});
        }
        if expr.contains("__studioClock.probeCanvas") {
            let v = if st.route.contains("frozen-canvas") {
                0
            } else {
                st.frame = st.frame.wrapping_add(1);
                st.frame
            };
            let hash = format!("{v:02x}").repeat(32);
            return serde_json::json!({"result":{"value":{
                "ok": true, "width": 320.0, "height": 180.0,
                "backing_width": 320, "backing_height": 180,
                "distinct_colors": 10, "non_bg_pixels": 400,
                "frame_hash": hash
            }}});
        }
        let scen = if st.human {
            "Mode: Human (Switch)"
        } else {
            "Mode: AI (Switch)"
        };
        serde_json::json!({"result":{"value":{
            "steps": st.steps,
            "poster_hidden": true,
            "canvas_visible": true,
            "wasm_mounted": true,
            "scenario_text": scen,
            "invariant_text": "game-pong-v1 OK",
            "metric_text": "SCORE 0-0",
            "canvas_clip": {"w":200.0,"h":120.0},
            "canvas_center": {"x":100.0,"y":60.0},
            "scenario_btn": {"x":10.0,"y":10.0},
            "toggle_btn": {"x":20.0,"y":10.0},
            "reset_btn": {"x":30.0,"y":10.0}
        }}})
    }

    fn mock_mouse_press(x: f64, st: &mut MockPageState) {
        if (x - 10.0).abs() < 1.0 {
            st.human = !st.human;
        } else if (x - 20.0).abs() < 1.0 {
            st.paused = !st.paused;
        } else if (x - 30.0).abs() < 1.0 {
            st.steps = 0;
        }
    }

    fn mock_page_reply(req: &serde_json::Value, st: &mut MockPageState) -> serde_json::Value {
        let method = req["method"].as_str().unwrap();
        if method == "Page.navigate" {
            st.route = req["params"]["url"].as_str().unwrap_or("").to_string();
            st.steps = 0;
            st.paused = false;
            st.human = false;
            if !st.route.contains("nondeterministic") {
                st.frame = 0;
            }
        } else if method == "Runtime.evaluate" {
            let expr = req["params"]["expression"].as_str().unwrap_or("");
            return mock_eval_reply(expr, st);
        } else if method == "Input.dispatchMouseEvent" && req["params"]["type"] == "mousePressed" {
            mock_mouse_press(req["params"]["x"].as_f64().unwrap_or(0.0), st);
        } else if method == "Input.dispatchKeyEvent" && !st.route.contains("swallowed-keydown") {
            st.human = true;
        }
        serde_json::json!({})
    }

    fn spawn_mock_cdp_page() -> (u16, std::thread::JoinHandle<()>) {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let ws_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let ws_port = ws_listener.local_addr().unwrap().port();
        let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let http_port = http_listener.local_addr().unwrap().port();
        std::thread::spawn(move || {
            for _ in 0..2 {
                let (mut s, _) = http_listener.accept().unwrap();
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf);
                let body = format!(
                    r#"[{{"type":"page","webSocketDebuggerUrl":"ws://127.0.0.1:{ws_port}/devtools/page/1"}}]"#
                );
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{body}",
                    body.len()
                );
                let _ = s.write_all(resp.as_bytes());
            }
        });
        let ws_thread = std::thread::spawn(move || {
            for _ in 0..2 {
                let (stream, _) = ws_listener.accept().unwrap();
                let mut ws = tungstenite::accept(stream).unwrap();
                let mut st = MockPageState {
                    route: String::new(),
                    steps: 0,
                    paused: false,
                    human: false,
                    frame: 0,
                };
                while let Ok(msg) = ws.read() {
                    let txt = msg.into_text().unwrap();
                    let req: serde_json::Value = serde_json::from_str(&txt).unwrap();
                    let id = req["id"].as_u64().unwrap();
                    let res = mock_page_reply(&req, &mut st);
                    if req["method"].as_str() == Some("Page.navigate") {
                        if st.route.contains("console-error") {
                            let _ = ws.send(tungstenite::Message::Text(
                                serde_json::json!({"method":"Runtime.consoleAPICalled","params":{"type":"error","args":[{"value":"injected-cdp-defect"}]}})
                                    .to_string()
                                    .into(),
                            ));
                        } else if st.route.contains("http-404") {
                            let _ = ws.send(tungstenite::Message::Text(
                                serde_json::json!({"method":"Network.responseReceived","params":{"response":{"status":404,"url":"/missing-cdp-asset.wasm"}}})
                                    .to_string()
                                    .into(),
                            ));
                        }
                    }
                    let _ = ws.send(tungstenite::Message::Text(
                        serde_json::json!({"id":id,"result":res}).to_string().into(),
                    ));
                }
            }
        });
        (http_port, ws_thread)
    }

    #[test]
    fn runs_full_end_to_end_pipeline_against_local_mock_devtools_and_build() {
        use std::os::unix::fs::PermissionsExt;

        let tmp = std::env::temp_dir().join(format!("ipaiml-e2e-full-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&tmp);
        let site_dir = tmp.join("site");
        let public_dir = tmp.join("public");
        std::fs::create_dir_all(&site_dir).unwrap();
        let real_site = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        assert!(run_cli(&[
            "--build".into(),
            "--site".into(),
            site_dir.to_string_lossy().into_owned(),
            "--public".into(),
            public_dir.to_string_lossy().into_owned(),
        ])
        .is_err());

        std::fs::create_dir_all(site_dir.join("content/games")).unwrap();
        std::fs::write(
            site_dir.join("content/games/one.toml"),
            "[[game]]\nslug = \"pong\"\ngame_id = \"GAME-2D-001\"\ntitle = \"Pong\"\nbundle = \"games2d\"\npreset = \"pong\"\nseed = 8001\n",
        )
        .unwrap();
        std::fs::create_dir_all(public_dir.join("games/pong")).unwrap();
        std::fs::create_dir_all(public_dir.join("games2d")).unwrap();
        std::fs::write(public_dir.join("games/pong/index.html"), "<html/>").unwrap();
        std::fs::write(
            public_dir.join("games2d/ok.wasm"),
            [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00],
        )
        .unwrap();

        let (http_port, ws_thread) = spawn_mock_cdp_page();

        let fake_chrome = tmp.join("chrome");
        std::fs::write(
            &fake_chrome,
            format!("#!/bin/sh\necho 'DevTools listening on ws://127.0.0.1:{http_port}/devtools/browser/x' >&2\nsleep 10\n"),
        )
        .unwrap();
        std::fs::set_permissions(&fake_chrome, std::fs::Permissions::from_mode(0o755)).unwrap();

        let out = run_cli(&[
            "--site".into(),
            site_dir.to_string_lossy().into_owned(),
            "--public".into(),
            public_dir.to_string_lossy().into_owned(),
            "--shapes".into(),
            real_site
                .join("../contracts/games/game-played.shapes.yaml")
                .to_string_lossy()
                .into_owned(),
            "--out-nt".into(),
            tmp.join("sub/game-played.nt")
                .to_string_lossy()
                .into_owned(),
            "--chrome".into(),
            fake_chrome.to_string_lossy().into_owned(),
        ])
        .expect("full mock run");
        assert!(out.contains("GAME PLAYED"));
        assert!(tmp.join("sub/game-played.nt").is_file());

        let cdp_st = run_cli(&[
            "--self-test-cdp".into(),
            "--chrome".into(),
            fake_chrome.to_string_lossy().into_owned(),
        ])
        .expect("cdp self-test via run_cli");
        assert!(cdp_st.contains("cdp-positive-control: PASS"));
        assert!(cdp_st.contains("cdp-mutant-killed: swallowed-keydown"));
        assert!(cdp_st.contains("cdp-mutant-killed: nondeterministic"));

        // Exercise --build success path (into temp dir) failing cleanly at missing Chrome binary.
        let built_pub = tmp.join("built-public");
        assert!(run_cli(&[
            "--build".into(),
            "--site".into(),
            real_site.to_string_lossy().into_owned(),
            "--public".into(),
            built_pub.to_string_lossy().into_owned(),
            "--chrome".into(),
            "/nonexistent-chrome-bin".into(),
        ])
        .is_err());

        drop(ws_thread);
        let _ = std::fs::remove_dir_all(&tmp);
    }
}
