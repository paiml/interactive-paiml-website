// LAB (#400): not built by cargo, no [[test]] entry, no gate.
// Ignored until a CI job builds wasm-bindgen output; receipt gap tracked on #400.
// Lives here so no gated shard can list a test that can never fail.
//! Live headless Chrome E2E for the games2d `window.__paimlSim` bridge (SIM-BRIDGE-001, #400).
//!
//! For snake, tetris and pong the fixture marks the sim canvas `data-sim-export-target` (no page
//! change) and drives the bridge over CDP `Runtime.evaluate`, as `dds_c1_e2e.rs` does: the bridge
//! exists; `setSize` 1920x1080 then 2560x1440 + `render()` sets the backing size; manual `step`
//! returns 1 and changes the rendered frame; manual off makes `step` return 0. Sends no input.

use chromiumoxide::cdp::js_protocol::runtime::EvaluateParams;
use chromiumoxide::page::Page as CdpPage;
use serde_json::json;
use site_e2e::{
    assert_no_network_or_console_errors, open_and_check_clean, wait_element_attr, CdpErrorLog,
    HeadlessSession, StaticSiteServer,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;

const GAMES: [&str; 3] = ["snake", "tetris", "pong"];
const FRAME: &str = "document.querySelector('canvas[data-sim-preset]').toDataURL('image/png')";

fn stage_bundle() -> PathBuf {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dir = std::env::temp_dir().join(format!("ipaiml-games2d-bridge-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("create games2d staging dir");
    build_into(&root, &dir);
    for slug in GAMES {
        let html = format!(
            "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{slug}</title></head>\
             <body><figure data-sim-root><div class=\"sim-stage\"><div data-sim-poster>Poster</div>\
             <canvas data-sim-preset=\"{slug}\" data-sim-export-target width=\"640\" height=\"360\">\
             </canvas></div></figure><script type=\"module\" src=\"./games2d_boot.js\"></script></body></html>"
        );
        std::fs::write(dir.join(format!("{slug}.html")), html).expect("write fixture html");
    }
    dir
}

fn build_into(root: &Path, dir: &Path) {
    let manifest = root.join("crates/games2d-web/Cargo.toml");
    let manifest = manifest.to_str().expect("manifest path");
    let target = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("crates/games2d-web/target"));
    let wasm = target.join("wasm32-unknown-unknown/release/games2d_web.wasm");
    let boot = dir.join("games2d_boot.js");
    let mut build = Command::new("cargo");
    build.args(["build", "--locked", "--manifest-path", manifest]);
    build.args(["--target", "wasm32-unknown-unknown", "--release"]);
    run(&mut build, "cargo build games2d-web");
    let mut bindgen = Command::new("wasm-bindgen");
    bindgen.args(["--target", "web", "--no-typescript", "--out-dir"]);
    run(bindgen.arg(dir).arg(&wasm), "wasm-bindgen games2d-web");
    let mut boot_cmd = Command::new("cargo");
    boot_cmd.args(["run", "--locked", "--manifest-path", manifest]);
    run(
        boot_cmd
            .args(["--example", "games2d_boot", "--"])
            .arg(&boot),
        "games2d_boot",
    );
}

fn run(cmd: &mut Command, label: &str) {
    let out = cmd.output().unwrap_or_else(|e| panic!("{label}: {e}"));
    assert!(
        out.status.success(),
        "{label} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
}

async fn eval(page: &CdpPage, expr: &str) -> serde_json::Value {
    let params = EvaluateParams::builder()
        .expression(expr)
        .await_promise(true)
        .return_by_value(true)
        .build()
        .expect("build evaluate params");
    let resp = page.execute(params).await.expect("CDP Runtime.evaluate");
    assert!(
        resp.result.exception_details.is_none(),
        "JS exception in `{expr}`: {:?}",
        resp.result.exception_details
    );
    resp.result
        .result
        .value
        .clone()
        .unwrap_or(serde_json::Value::Null)
}

async fn verify_bridge(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer, slug: &str) {
    let route = format!("/{slug}.html");
    open_and_check_clean(page, log, srv, &route).await;
    wait_element_attr(
        page,
        &route,
        "canvas[data-sim-preset]",
        "data-games-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    let exists = eval(
        page,
        "typeof window.__paimlSim === 'object' && typeof window.__paimlSim.step === 'function'",
    )
    .await;
    assert_eq!(exists, json!(true), "{route}: window.__paimlSim missing");

    // Manual on: the frame loop must not advance the canvas (tick_mounted skip-while-manual).
    eval(page, "window.__paimlSim.setManualStep(true)").await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let frozen = eval(page, FRAME).await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_eq!(
        frozen,
        eval(page, FRAME).await,
        "{route}: manual must freeze the frame loop"
    );
    // Manual off: the frame loop resumes and the canvas advances.
    eval(page, "window.__paimlSim.setManualStep(false)").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_ne!(
        frozen,
        eval(page, FRAME).await,
        "{route}: frame loop must resume after manual off"
    );

    for (w, h) in [(1920, 1080), (2560, 1440)] {
        eval(page, &format!("window.__paimlSim.setSize({w}, {h})")).await;
        eval(page, "window.__paimlSim.render()").await;
        let cw = eval(
            page,
            "document.querySelector('canvas[data-sim-preset]').width",
        )
        .await;
        let ch = eval(
            page,
            "document.querySelector('canvas[data-sim-preset]').height",
        )
        .await;
        assert_eq!(cw, json!(w), "{route}: setSize({w}, {h}) width");
        assert_eq!(ch, json!(h), "{route}: setSize({w}, {h}) height");
    }

    eval(page, "window.__paimlSim.setManualStep(true)").await;
    let before = eval(page, FRAME).await;
    for _ in 0..30 {
        let advanced = eval(page, "window.__paimlSim.step(1 / 60)").await;
        assert_eq!(advanced, json!(1), "{route}: manual step must return 1");
    }
    eval(page, "window.__paimlSim.render()").await;
    assert_ne!(
        before,
        eval(page, FRAME).await,
        "{route}: stepped frame must change"
    );

    eval(page, "window.__paimlSim.setManualStep(false)").await;
    let idle = eval(page, "window.__paimlSim.step(1 / 60)").await;
    assert_eq!(
        idle,
        json!(0),
        "{route}: step must return 0 when manual is off"
    );
    assert_no_network_or_console_errors(log, srv, &route);
}

#[tokio::test]
#[ignore = "LAB (#400): opt-in games2d bridge probar run; builds the wasm bundle, needs wasm32 target and wasm-bindgen 0.2.118"]
async fn games2d_sim_bridge_e2e_snake_tetris_pong() {
    let dir = stage_bundle();
    let srv = StaticSiteServer::start(dir.clone()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    for slug in GAMES {
        verify_bridge(&page, &log, &srv, slug).await;
    }
    session.close().await;
    let _ = std::fs::remove_dir_all(&dir);
}
