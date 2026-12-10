//! Integration tests for `--all-surfaces` discovery, per-surface adapters, Surface 7a CDP fixture,
//! and `PlaybackSuiteReport` SHACL validation (100% coverage without inflating `src/` CB-200).

use game_e2e::cdp::CdpDriver;
use game_e2e::rdf::{write_and_validate_playback, PlaybackSuiteReport};
use game_e2e::server::StaticServer;
use game_e2e::surfaces::cdp_fixture::{run_cdp_7a_fixture, write_cdp_7a_fixtures};
use game_e2e::surfaces::{
    discover_all_surfaces, verify_surface_target, PlaybackRunKind, PlaybackRunTelemetry,
    SurfaceKind, SurfaceTarget,
};
use game_e2e::wasm_check::WasmCheckResult;
use game_e2e::{finalize_playback_suite, format_playback_table, parse_args, run_cli};
use serde_json::{json, Value};
use std::cell::Cell;
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::thread;

const RECEIPT_BODY: &[u8] = b"STUDIO-PLAYBACK-001 SURFACE-7A DOWNLOAD RECEIPT SHA256-OK\n";

/// One way the mock notebook misbehaves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
enum NbFault {
    #[default]
    None,
    /// No frame ever repeats.
    Drift,
    DeadScenario,
    DeadRunAll,
    DeadFalsify,
    DeadRepair,
    /// Run all draws a plot of its own.
    WrongRunAll,
    /// Switching the scenario back does not draw the first plot; Repair does.
    LostWayBack,
    ScenarioKeepsPlot,
    FalsifyKeepsPlot,
    /// The FALSIFIED line shows up only after a few reads.
    SlowFalsify,
}

/// The mock notebook's state.
#[derive(Default)]
struct MockNotebook {
    fault: NbFault,
    runs: u32,
    switched: bool,
    rerun: bool,
    was_switched: bool,
    stale_reads: u32,
}

struct AllSurfaceMockDriver {
    route: String,
    steps: u64,
    paused: bool,
    human: bool,
    frame: Cell<u8>,
    bashrs_fixed: bool,
    tab_focused: bool,
    dl_dir: Option<PathBuf>,
    fail_boot: bool,
    boot_err: bool,
    blank_mobile: bool,
    viewport_w: u32,
    apr_editor_present: bool,
    apr_falsified: bool,
    nb: MockNotebook,
    has_missing_btn: bool,
    receipt_polls: Cell<u32>,
    done_polls: Cell<u32>,
}

impl AllSurfaceMockDriver {
    fn new() -> Self {
        Self {
            route: String::new(),
            steps: 0,
            paused: false,
            human: false,
            frame: Cell::new(1),
            bashrs_fixed: false,
            tab_focused: false,
            dl_dir: None,
            fail_boot: false,
            boot_err: false,
            blank_mobile: false,
            viewport_w: 1280,
            apr_editor_present: true,
            apr_falsified: false,
            nb: MockNotebook::default(),
            has_missing_btn: false,
            receipt_polls: Cell::new(0),
            done_polls: Cell::new(0),
        }
    }
    fn eval_click_probe(&mut self, expr: &str) -> Option<Value> {
        if expr.contains("scrollIntoView") && expr.contains("return true") {
            return Some(json!(!self.has_missing_btn));
        }
        if !expr.contains("r.left + r.width * 0.5") || expr.contains("data-sim-steps") {
            return None;
        }
        if self.has_missing_btn {
            return Some(Value::Null);
        }
        if expr.contains("#dl-link") {
            if let Some(dir) = &self.dl_dir {
                let _ = fs::write(dir.join("receipt.txt"), RECEIPT_BODY);
            }
        }
        if expr.contains("data-bashrs-autofix") || expr.contains("data-bashrs-preset") {
            self.bashrs_fixed = true;
        }
        if expr.contains("data-bashrs-reset") {
            self.bashrs_fixed = false;
        }
        if expr.contains("data-apr-fix") {
            self.apr_falsified = false;
        }
        self.click_notebook(expr);
        Some(json!({ "x": 50.0, "y": 50.0 }))
    }

    fn click_notebook(&mut self, expr: &str) {
        let fault = self.nb.fault;
        if expr.contains("data-nb-run-all") && fault != NbFault::DeadRunAll {
            self.nb.runs += 1;
            self.nb.rerun = true;
        }
        if expr.contains("data-nb-scenario") && fault != NbFault::DeadScenario {
            self.nb.runs += 1;
            self.nb.rerun = false;
            self.nb.was_switched = true;
            self.nb.switched = !self.nb.switched;
        }
        if expr.contains("data-nb-falsify") && fault != NbFault::DeadFalsify {
            self.apr_falsified = true;
            self.nb.stale_reads = if fault == NbFault::SlowFalsify { 5 } else { 0 };
        }
        if expr.contains("data-nb-repair") && fault != NbFault::DeadRepair {
            self.apr_falsified = false;
            self.nb.was_switched = false;
        }
    }

    /// The plot of the mock notebook in its current state.
    fn notebook_frame(&self) -> u8 {
        let nb = &self.nb;
        match nb.fault {
            NbFault::WrongRunAll if nb.rerun => 0xdd,
            NbFault::LostWayBack if nb.was_switched && !nb.switched && !self.apr_falsified => 0xee,
            NbFault::FalsifyKeepsPlot if self.apr_falsified => 0xaa,
            NbFault::ScenarioKeepsPlot if nb.switched => 0xaa,
            _ if self.apr_falsified => 0xbb,
            _ if nb.switched => 0xcc,
            _ => 0xaa,
        }
    }

    /// Frame number of the next probe. A notebook's plot depends only on its state;
    /// every other surface animates.
    fn next_frame(&self, expr: &str) -> u8 {
        if expr.contains("data-notebook-preset") && self.nb.fault != NbFault::Drift {
            return self.notebook_frame();
        }
        let v = self.frame.get();
        self.frame.set(v.wrapping_add(1));
        v
    }

    fn eval_canvas_probe(&self, expr: &str) -> Value {
        if self.fail_boot {
            return json!({
                "ok": false, "width": 0.0, "height": 0.0,
                "backing_width": 0, "backing_height": 0,
                "distinct_colors": 0, "non_bg_pixels": 0, "frame_hash": ""
            });
        }
        let v = self.next_frame(expr);
        let colors = if self.blank_mobile && self.viewport_w < 500 {
            1
        } else {
            12
        };
        json!({
            "ok": true, "width": 320.0, "height": 180.0,
            "backing_width": 320, "backing_height": 180,
            "distinct_colors": colors, "non_bg_pixels": 400,
            "frame_hash": format!("{v:02x}").repeat(32)
        })
    }

    fn eval_stateful_probe(&mut self, expr: &str) -> Option<Value> {
        if expr.contains("invalid_contract") {
            self.apr_falsified = true;
            return Some(json!(true));
        }
        if expr.contains("data-nb-kpi-exec") {
            return Some(json!(format!("#{}", self.nb.runs)));
        }
        if expr.contains("data-sim-invariant") && expr.contains("data-apr-status") {
            let stale = self.nb.stale_reads > 0;
            self.nb.stale_reads = self.nb.stale_reads.saturating_sub(1);
            let txt = if self.apr_falsified && !stale {
                "FALSIFIED: parse error"
            } else {
                "OK: contract bounds satisfied"
            };
            return Some(json!(txt));
        }
        if expr.contains("r.width > 100 && r.height > 50") {
            return Some(json!(!(self.blank_mobile && self.viewport_w < 500)));
        }
        if expr.contains("details[data-apr-editor]") {
            return Some(json!(self.apr_editor_present));
        }
        None
    }

    fn eval_dom_probe(&mut self, expr: &str) -> Option<Value> {
        const TRUE_EXPRS: &[&str] = &[
            "scrollIntoView",
            "__studioClock.reseed",
            "querySelectorAll('canvas').length === 0",
            "data-maps-year",
            "data-apr-slider",
            "#use-tab-rust:checked",
            "validation-blocked",
            "document.getElementById('name').value",
            "data-sim-speed",
        ];
        if let Some(v) = self.eval_stateful_probe(expr) {
            return Some(v);
        }
        if expr.contains("done-heading") {
            let p = self.done_polls.get();
            self.done_polls.set(p + 1);
            return Some(json!(p > 0));
        }
        if expr.contains("data-bashrs-receipt") {
            let p = self.receipt_polls.get();
            self.receipt_polls.set(p + 1);
            let txt = match (p, self.bashrs_fixed) {
                (0, _) => "--",
                (_, true) => "SHA256:fixed",
                (_, false) => "SHA256:initial",
            };
            return Some(json!(txt));
        }
        if expr.contains("data-bashrs-output") {
            let txt = if self.bashrs_fixed {
                "FIXED: safe script"
            } else {
                "RAW: unsafe script"
            };
            return Some(json!(txt));
        }
        if expr.contains("activeElement") {
            return Some(json!(if self.tab_focused { "name" } else { "" }));
        }
        TRUE_EXPRS
            .iter()
            .any(|k| expr.contains(k))
            .then_some(json!(true))
    }

    fn default_snapshot(&self) -> Value {
        let scen = if self.human {
            "Mode: Human (Switch)"
        } else {
            "Mode: AI (Switch)"
        };
        json!({
            "steps": self.steps, "poster_hidden": true, "canvas_visible": true,
            "wasm_mounted": true, "scenario_text": scen, "invariant_text": "game-pong-v1 OK",
            "metric_text": "SCORE 0", "canvas_clip": {"w": 320.0, "h": 180.0},
            "canvas_center": {"x": 160.0, "y": 90.0}, "scenario_btn": {"x": 10.0, "y": 10.0},
            "toggle_btn": {"x": 20.0, "y": 10.0}, "reset_btn": {"x": 30.0, "y": 10.0}
        })
    }
}

impl CdpDriver for AllSurfaceMockDriver {
    fn navigate(&mut self, url: &str) -> Result<(), String> {
        self.route = url.to_string();
        self.steps = 0;
        self.paused = false;
        self.human = false;
        self.bashrs_fixed = false;
        self.tab_focused = false;
        self.apr_falsified = false;
        self.frame.set(1);
        self.nb = MockNotebook {
            fault: self.nb.fault,
            ..MockNotebook::default()
        };
        Ok(())
    }

    fn eval_json(&mut self, expr: &str) -> Result<Value, String> {
        if let Some(v) = self.eval_click_probe(expr) {
            return Ok(v);
        }
        if expr.contains("__studioClock.stepFrames")
            || expr.contains("__studioClock.flushCompositorFrames")
        {
            if !self.paused {
                self.steps += 4;
            }
            return Ok(json!(1016.6667));
        }
        if expr.contains("__studioClock.probeCanvas") {
            return Ok(self.eval_canvas_probe(expr));
        }
        Ok(self
            .eval_dom_probe(expr)
            .unwrap_or_else(|| self.default_snapshot()))
    }

    fn click(&mut self, x: f64, _y: f64) -> Result<(), String> {
        if (x - 10.0).abs() < 1.0 {
            self.human = !self.human;
        } else if (x - 20.0).abs() < 1.0 {
            self.paused = !self.paused;
        } else if (x - 30.0).abs() < 1.0 {
            self.steps = 0;
        }
        Ok(())
    }

    fn key_event(&mut self, _k: &str, key: &str, _c: &str, _vk: i64) -> Result<(), String> {
        if key == "Tab" {
            self.tab_focused = true;
        } else {
            self.human = true;
        }
        Ok(())
    }

    fn capture_clip_png(&mut self, _x: f64, _y: f64, _w: f64, _h: f64) -> Result<Vec<u8>, String> {
        Ok(Vec::new())
    }

    fn add_init_script(&mut self, _source: &str) -> Result<(), String> {
        Ok(())
    }

    fn set_emulated_media(&mut self, _reduced_motion: &str) -> Result<(), String> {
        Ok(())
    }

    fn set_viewport(&mut self, width: u32, _height: u32, _dpr: f64) -> Result<(), String> {
        self.viewport_w = width;
        Ok(())
    }

    fn grant_clipboard_permission(&mut self, _origin: &str) -> Result<(), String> {
        Ok(())
    }

    fn set_download_dir(&mut self, dir: &Path) -> Result<(), String> {
        self.dl_dir = Some(dir.to_path_buf());
        Ok(())
    }

    fn take_console_errors(&mut self) -> Vec<String> {
        if self.boot_err {
            vec!["console.error: boot".into()]
        } else {
            Vec::new()
        }
    }

    fn take_network_errors(&mut self) -> Vec<String> {
        Vec::new()
    }
}

fn spawn_all_surfaces_mock_cdp() -> (u16, thread::JoinHandle<()>) {
    let ws_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ws_port = ws_listener.local_addr().unwrap().port();
    let http_listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let http_port = http_listener.local_addr().unwrap().port();
    thread::spawn(move || {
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
    let ws_thread = thread::spawn(move || {
        for _ in 0..2 {
            let (stream, _) = ws_listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let mut drv = AllSurfaceMockDriver::new();
            while let Ok(msg) = ws.read() {
                let txt = msg.into_text().unwrap();
                let req: Value = serde_json::from_str(&txt).unwrap();
                let id = req["id"].as_u64().unwrap();
                let method = req["method"].as_str().unwrap();
                let res = match method {
                    "Page.navigate" => {
                        let _ = drv.navigate(req["params"]["url"].as_str().unwrap_or(""));
                        json!({})
                    }
                    "Browser.setDownloadBehavior" => {
                        let p = req["params"]["downloadPath"].as_str().unwrap_or("");
                        let _ = drv.set_download_dir(Path::new(p));
                        json!({})
                    }
                    "Runtime.evaluate" => {
                        let expr = req["params"]["expression"].as_str().unwrap_or("");
                        if expr.contains("document.readyState") {
                            json!({"result":{"value":true}})
                        } else {
                            let v = drv.eval_json(expr).unwrap();
                            json!({"result":{"value":v}})
                        }
                    }
                    "Input.dispatchMouseEvent" if req["params"]["type"] == "mousePressed" => {
                        let _ = drv.click(req["params"]["x"].as_f64().unwrap_or(0.0), 0.0);
                        json!({})
                    }
                    "Input.dispatchKeyEvent" => {
                        let _ =
                            drv.key_event("", req["params"]["key"].as_str().unwrap_or(""), "", 0);
                        json!({})
                    }
                    _ => json!({}),
                };
                let _ = ws.send(tungstenite::Message::Text(
                    json!({"id":id,"result":res}).to_string().into(),
                ));
            }
        }
    });
    (http_port, ws_thread)
}

#[test]
fn exercises_all_nine_surfaces_cdp_7a_and_playback_shacl() {
    let cfg = parse_args(&[
        "--all-surfaces".into(),
        "--max-per-surface".into(),
        "2".into(),
    ])
    .expect("parse");
    assert!(cfg.all_surfaces);
    assert_eq!(cfg.max_per_surface, Some(2));
    assert_eq!(
        cfg.shapes_path,
        PathBuf::from("contracts/playback/studio-played.shapes.yaml")
    );
    assert_eq!(cfg.out_nt, PathBuf::from("studio-played.nt"));
    assert!(parse_args(&["--max-per-surface".into()]).is_err());
    assert!(parse_args(&["--max-per-surface".into(), "nope".into()]).is_err());

    let tmp = std::env::temp_dir().join(format!("ipaiml-surf-test-{}", std::process::id()));
    let _ = fs::remove_dir_all(&tmp);
    let site_dir = tmp.join("site");
    let pub_dir = tmp.join("public");
    fs::create_dir_all(site_dir.join("content/games")).unwrap();
    fs::write(
        site_dir.join("content/games/one.toml"),
        "[[game]]\nslug = \"pong\"\ngame_id = \"G1\"\ntitle = \"Pong\"\nbundle = \"games2d\"\npreset = \"pong\"\nseed = 1\n",
    )
    .unwrap();
    for (rel, script) in [
        ("simulations/orbit", "<script src=\"/sim/sim.js\"></script>"),
        (
            "finance/black-scholes",
            "<script src=\"/assets/x.js\"></script><script src=\"/quant/q.js\"></script>",
        ),
        (
            "maps/us-economic-atlas",
            "<script src=\"/maps/m.js\"></script>",
        ),
        (
            "terminals/bashrs",
            "<script src=\"/termsim/t.js\"></script>",
        ),
        (
            "models/linear-reg",
            "<script src=\"/apr_rt/a.js\"></script>",
        ),
        ("math/fourier", "<html>no script</html>"),
        (
            "notebooks/anscombe-simpson-paradox",
            "<script src=\"/nb-pack-01/n.js\"></script>",
        ),
        ("solutions/bashrs-strict-ci-gate", "<html>bashrs</html>"),
    ] {
        let d = pub_dir.join(rel);
        fs::create_dir_all(&d).unwrap();
        fs::write(d.join("index.html"), script).unwrap();
    }
    for b in [
        "games2d",
        "sim",
        "quant",
        "maps",
        "termsim",
        "apr_rt",
        "math",
        "nb-pack-01",
    ] {
        fs::create_dir_all(pub_dir.join(b)).unwrap();
        fs::write(
            pub_dir.join(b).join("m.wasm"),
            [0x00, 0x61, 0x73, 0x6d, 0x01, 0x00, 0x00, 0x00],
        )
        .unwrap();
    }

    let discovered = discover_all_surfaces(&site_dir, &pub_dir, Some(1)).expect("discover");
    assert_eq!(discovered.targets.len(), 9);
    assert_eq!(discovered.total_deployed, 9);
    let targets = discovered.targets;
    let empty_pub = tmp.join("empty-pub");
    fs::create_dir_all(&empty_pub).unwrap();
    assert_eq!(
        discover_all_surfaces(&site_dir, &empty_pub, None)
            .unwrap()
            .targets
            .len(),
        1
    );
    assert!(discover_all_surfaces(&site_dir, &empty_pub, Some(1)).is_err());
    assert_eq!(SurfaceKind::Games.as_str(), "games");
    assert_eq!(SurfaceKind::Maps.as_str(), "maps");
    assert_eq!(SurfaceKind::Terminals.as_str(), "terminals");
    assert_eq!(SurfaceKind::Models.as_str(), "models");
    assert_eq!(SurfaceKind::Math.as_str(), "math");
    assert_eq!(SurfaceKind::Bashrs.as_str(), "bashrs");
    assert_eq!(SurfaceKind::Notebooks.as_str(), "notebooks");

    let srv = StaticServer::start(pub_dir.clone()).unwrap();
    let mut drv = AllSurfaceMockDriver::new();
    let mut runs = Vec::new();
    for t in &targets {
        let r = verify_surface_target(&mut drv, &srv, t).expect("verify surface");
        assert!(r.all_passed(), "{r:?}");
        // Only games and notebooks report a replay.
        let reports = ["games", "notebooks"].contains(&r.surface.as_str());
        assert_eq!(r.deterministic_replay, reports.then_some(true), "{r:?}");
        runs.push(r);
    }

    // Each notebook fault fails its own checks: [reacted, plot changes, plot returns].
    for (fault, want) in [
        (NbFault::None, [true, true, true]),
        (NbFault::SlowFalsify, [true, true, true]),
        (NbFault::Drift, [true, true, false]),
        (NbFault::DeadScenario, [false, false, true]),
        (NbFault::DeadRunAll, [false, true, true]),
        (NbFault::DeadFalsify, [false, false, true]),
        (NbFault::DeadRepair, [false, true, false]),
        (NbFault::WrongRunAll, [true, true, false]),
        (NbFault::LostWayBack, [true, true, false]),
        (NbFault::ScenarioKeepsPlot, [true, false, true]),
        (NbFault::FalsifyKeepsPlot, [true, false, true]),
    ] {
        drv.nb.fault = fault;
        let r = verify_surface_target(&mut drv, &srv, &targets[7]).expect("notebook");
        assert_eq!(r.surface, "notebooks");
        let got = [
            r.invariant_ok,
            r.differential_input_ok,
            r.deterministic_replay == Some(true),
        ];
        assert_eq!(got, want, "{fault:?}");
        assert_eq!(r.all_passed(), want == [true; 3], "{fault:?}");
        assert_eq!(r.assertion_passed, want == [true; 3], "{fault:?}");
    }
    // No notebook may keep its plot, the volcano one included.
    drv.nb.fault = NbFault::ScenarioKeepsPlot;
    let mut volcano = targets[7].clone();
    volcano.slug = "rnaseq-volcano-differential-expr".into();
    let r_volcano = verify_surface_target(&mut drv, &srv, &volcano).expect("volcano");
    assert!(!r_volcano.all_passed(), "{r_volcano:?}");
    drv.nb.fault = NbFault::None;

    // Exercise no-apr-editor branch, blank mobile resize (canvas + DOM), missing button, boot error, and timeout.
    drv.apr_editor_present = false;
    drv.blank_mobile = true;
    let r_mob = verify_surface_target(&mut drv, &srv, &targets[1]).expect("mobile fail");
    assert!(!r_mob.resize_responsive);
    assert!(!r_mob.all_passed());
    let r_dom_mob = verify_surface_target(&mut drv, &srv, &targets[8]).expect("dom mobile fail");
    assert!(!r_dom_mob.resize_responsive);
    let tbl_fail = format_playback_table(std::slice::from_ref(&r_mob), "v");
    assert!(tbl_fail.contains("FAIL"));

    drv.has_missing_btn = true;
    let _ = verify_surface_target(&mut drv, &srv, &targets[1]).expect("missing btn");
    drv.has_missing_btn = false;
    drv.boot_err = true;
    assert!(verify_surface_target(&mut drv, &srv, &targets[1]).is_err());
    drv.boot_err = false;
    drv.fail_boot = true;
    assert!(verify_surface_target(&mut drv, &srv, &targets[1]).is_err());

    // Surface 7a fixture + download SHA-256 verification (both success and timeout).
    let root_7a = tmp.join("www7a");
    let dl_7a = tmp.join("dl7a");
    write_cdp_7a_fixtures(&root_7a).unwrap();
    let srv_7a = StaticServer::start(root_7a).unwrap();
    let mut drv_7a = AllSurfaceMockDriver::new();
    let r_7a = run_cdp_7a_fixture(&mut drv_7a, &srv_7a, &dl_7a).expect("7a ok");
    assert!(r_7a.all_passed(), "{r_7a:?}");
    runs.push(r_7a);

    // Validate PlaybackSuiteReport against contracts/playback/studio-played.shapes.yaml!
    let shapes = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../contracts/playback/studio-played.shapes.yaml");
    let wasms: Vec<WasmCheckResult> = [
        "games2d",
        "sim",
        "quant",
        "maps",
        "termsim",
        "apr_rt",
        "math",
        "nb-pack-01",
    ]
    .into_iter()
    .map(|b| WasmCheckResult {
        rel_path: format!("{b}/m.wasm"),
        bytes: 8,
        sha256: "a".repeat(64),
        valid: true,
        error: None,
    })
    .collect();
    let report = PlaybackSuiteReport {
        deployed_slug_count: runs.len(),
        runs: runs.clone(),
        wasm_checks: wasms.clone(),
    };
    let out_nt = tmp.join("studio-played.nt");
    let summary =
        finalize_playback_suite(&report, Path::new("pv"), &shapes, &out_nt).expect("shacl");
    assert!(summary.contains("PLAYED"));
    assert!(summary.contains("conforms"));

    // The report states a replay for the game and the notebook only.
    let nt = fs::read_to_string(&out_nt).unwrap();
    let replays: Vec<&str> = nt
        .lines()
        .filter(|l| l.contains("deterministicReplay"))
        .collect();
    assert_eq!(replays.len(), 2, "{replays:?}");
    for surface in ["games", "notebooks"] {
        let node = format!("playback-run/{surface}-");
        assert!(replays.iter().any(|l| l.contains(&node)), "{replays:?}");
    }

    // Games and notebooks must report an exact replay. Elsewhere it may be absent, not false.
    // `all_passed` and the shapes each refuse on their own.
    for (i, replay) in (0..9).flat_map(|i| [(i, None), (i, Some(false))]) {
        let mut seen = runs.clone();
        seen[i].deterministic_replay = replay;
        let allowed = replay.is_none() && ![0, 7].contains(&i);
        assert_eq!(seen[i].all_passed(), allowed, "{:?}", seen[i]);
        let rep = PlaybackSuiteReport {
            deployed_slug_count: seen.len(),
            runs: seen,
            wasm_checks: wasms.clone(),
        };
        let shaped = write_and_validate_playback(&rep, Path::new("pv"), &shapes, &out_nt);
        assert_eq!(shaped.is_ok(), allowed, "run {i} {replay:?}: {shaped:?}");
    }

    let mut bad_runs = runs.clone();
    bad_runs[0].console_error_count = 1;
    let bad_rep = PlaybackSuiteReport {
        deployed_slug_count: bad_runs.len(),
        runs: bad_runs,
        wasm_checks: wasms.clone(),
    };
    assert!(finalize_playback_suite(&bad_rep, Path::new("/bin/true"), &shapes, &out_nt).is_err());

    let short_rep = PlaybackSuiteReport {
        deployed_slug_count: runs.len() + 1,
        runs: runs.clone(),
        wasm_checks: wasms.clone(),
    };
    assert!(finalize_playback_suite(&short_rep, Path::new("pv"), &shapes, &out_nt).is_err());

    let dup_rep = PlaybackSuiteReport {
        deployed_slug_count: 2,
        runs: vec![runs[0].clone(), runs[0].clone()],
        wasm_checks: wasms.clone(),
    };
    assert!(finalize_playback_suite(&dup_rep, Path::new("pv"), &shapes, &out_nt).is_err());

    let mut bad_wasm = wasms;
    bad_wasm[0].valid = false;
    let bad_wasm_rep = PlaybackSuiteReport {
        deployed_slug_count: runs.len(),
        runs,
        wasm_checks: bad_wasm,
    };
    assert!(finalize_playback_suite(&bad_wasm_rep, Path::new("pv"), &shapes, &out_nt).is_err());

    // Exercise run_cli --all-surfaces end-to-end against mock CDP (both capped and uncapped)!
    let (http_port, ws_thread) = spawn_all_surfaces_mock_cdp();
    let fake_chrome = tmp.join("chrome-all");
    fs::write(
        &fake_chrome,
        format!("#!/bin/sh\necho 'DevTools listening on ws://127.0.0.1:{http_port}/devtools/browser/x' >&2\nsleep 10\n"),
    )
    .unwrap();
    fs::set_permissions(&fake_chrome, fs::Permissions::from_mode(0o755)).unwrap();
    let cli_out = run_cli(&[
        "--all-surfaces".into(),
        "--site".into(),
        site_dir.to_string_lossy().into_owned(),
        "--public".into(),
        pub_dir.to_string_lossy().into_owned(),
        "--shapes".into(),
        shapes.to_string_lossy().into_owned(),
        "--out-nt".into(),
        tmp.join("cli-studio.nt").to_string_lossy().into_owned(),
        "--chrome".into(),
        fake_chrome.to_string_lossy().into_owned(),
    ])
    .expect("run_cli --all-surfaces");
    assert!(cli_out.contains("PLAYED"));
    let cli_capped = run_cli(&[
        "--all-surfaces".into(),
        "--max-per-surface".into(),
        "1".into(),
        "--site".into(),
        site_dir.to_string_lossy().into_owned(),
        "--public".into(),
        pub_dir.to_string_lossy().into_owned(),
        "--shapes".into(),
        shapes.to_string_lossy().into_owned(),
        "--out-nt".into(),
        tmp.join("cli-studio2.nt").to_string_lossy().into_owned(),
        "--chrome".into(),
        fake_chrome.to_string_lossy().into_owned(),
    ])
    .expect("run_cli --all-surfaces capped");
    assert!(cli_capped.contains("PLAYED"));
    assert!(run_cli(&[
        "--all-surfaces".into(),
        "--site".into(),
        site_dir.to_string_lossy().into_owned(),
        "--public".into(),
        pub_dir.to_string_lossy().into_owned(),
        "--chrome".into(),
        "/nonexistent-chrome-bin".into(),
    ])
    .is_err());

    // Exercise missing download timeout path (quick check via fake empty dir, no receipt written).
    let mut drv_no_dl = AllSurfaceMockDriver::new();
    drv_no_dl.has_missing_btn = true;
    let dl_empty = tmp.join("dl-empty");
    let r_no_dl = run_cdp_7a_fixture(&mut drv_no_dl, &srv_7a, &dl_empty).expect("7a fail");
    assert!(!r_no_dl.all_passed());

    let _ = SurfaceTarget {
        surface: SurfaceKind::Games,
        slug: String::new(),
        route: String::new(),
        bundle: String::new(),
        seed: 0,
    };
    let _ = PlaybackRunTelemetry {
        kind: PlaybackRunKind::Dom,
        slug: String::new(),
        surface: String::new(),
        bundle: String::new(),
        console_error_count: 0,
        http_error_count: 0,
        canvas_non_blank: false,
        differential_input_ok: true,
        resize_responsive: true,
        deterministic_replay: None,
        invariant_ok: true,
        assertion_passed: true,
        frame_hash_before: String::new(),
        frame_hash_after: String::new(),
    };

    drop(ws_thread);
    drop(srv_7a);
    drop(srv);
    let _ = fs::remove_dir_all(&tmp);
}
