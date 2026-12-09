//! Live headless Chrome WebGL2 E2E verification for all 11 `dds-c1-web` simulations.
//!
//! Exercises the compiled `wasm-bindgen --target web` bundle and Rust-generated 2-line
//! `dds_c1_boot.js` (zero hand-written JS) across:
//! - all 11 presets mounting, dismissing posters, rendering non-blank WebGL2 frames, and
//!   populating live readouts with 0 console/page/network errors;
//! - Play/Pause toggle, Reset, Scenario cycling across all 7 `SchemaGraph` nodes,
//!   pointer-drag orbit, and wheel `deltaY == 0` vs `deltaY != 0` guard;
//! - `IntersectionObserver` off-screen rAF pause and on-screen resume;
//! - `webglcontextlost` + `webglcontextrestored` recovery;
//! - `window.__paimlSim` (`SIM-BRIDGE-001`) embed mode (`?embed=1&chrome=0&alpha=1&manual_step=1`);
//! - `prefers-reduced-motion: reduce` static first-frame mount.

use chromiumoxide::cdp::browser_protocol::emulation::{MediaFeature, SetEmulatedMediaParams};
use chromiumoxide::cdp::js_protocol::runtime::EvaluateParams;
use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_non_blank, assert_no_network_or_console_errors, click_element,
    open_and_check_clean, wait_element_attr, wait_element_text, wait_poster_hidden, CdpErrorLog,
    HeadlessSession, StaticSiteServer,
};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, Instant};

const PRESETS: [&str; 11] = [
    "c1-globe-leagues",
    "c1-two-engines",
    "c1-schema-graph",
    "c1-parquet-columns",
    "c1-where-filter-cloud",
    "c1-normalize-explode",
    "c1-join-particles",
    "c1-fanout-check",
    "c1-group-bars",
    "c1-season-team-terrain",
    "c1-points-race",
];

const SCHEMA_LABELS: [&str; 7] = [
    "Hub · Match",
    "Node · Player_Attrs",
    "Node · Player",
    "Node · Team_Attrs",
    "Node · Team",
    "Node · League",
    "Node · Country",
];

struct StageBundle {
    dir: PathBuf,
}

impl StageBundle {
    fn build() -> Self {
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = std::env::temp_dir().join(format!("ipaiml-dds-c1-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create dds-c1 e2e staging dir");

        if let Some(pkg_dir) = std::env::var_os("DDS_C1_PKG_DIR").map(PathBuf::from) {
            for name in ["dds_c1_web.js", "dds_c1_web_bg.wasm", "dds_c1_boot.js"] {
                std::fs::copy(pkg_dir.join(name), dir.join(name))
                    .unwrap_or_else(|e| panic!("copy {name} from {}: {e}", pkg_dir.display()));
            }
        } else {
            build_and_bindgen_into(&repo_root, &dir);
        }

        for slug in PRESETS {
            write_fixture_html(&dir.join(format!("{slug}.html")), slug, false);
        }
        write_fixture_html(&dir.join("tall.html"), "c1-globe-leagues", true);
        Self { dir }
    }
}

fn build_and_bindgen_into(repo_root: &Path, dir: &Path) {
    let manifest = repo_root.join("crates/dds-c1-web/Cargo.toml");
    run_checked(
        Command::new("cargo")
            .args([
                "build",
                "--locked",
                "--manifest-path",
                manifest.to_str().expect("manifest path"),
                "--target",
                "wasm32-unknown-unknown",
                "--release",
            ])
            .current_dir(repo_root),
        "cargo build dds-c1-web wasm32",
    );

    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root.join("crates/dds-c1-web/target"));
    let wasm = target_dir.join("wasm32-unknown-unknown/release/dds_c1_web.wasm");
    run_checked(
        Command::new("wasm-bindgen")
            .args([
                "--target",
                "web",
                "--no-typescript",
                "--out-dir",
                dir.to_str().expect("stage dir"),
                wasm.to_str().expect("wasm path"),
            ])
            .current_dir(repo_root),
        "wasm-bindgen dds-c1-web",
    );

    let boot = Command::new("cargo")
        .args([
            "run",
            "--locked",
            "--manifest-path",
            manifest.to_str().expect("manifest path"),
            "--example",
            "dds_c1_boot",
        ])
        .current_dir(repo_root)
        .output()
        .expect("run dds_c1_boot example");
    assert!(
        boot.status.success(),
        "dds_c1_boot failed: {}",
        String::from_utf8_lossy(&boot.stderr)
    );
    std::fs::write(dir.join("dds_c1_boot.js"), &boot.stdout).expect("write dds_c1_boot.js");
}

impl Drop for StageBundle {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

fn run_checked(cmd: &mut Command, label: &str) {
    let out = cmd.output().unwrap_or_else(|e| panic!("{label}: {e}"));
    assert!(
        out.status.success(),
        "{label} failed ({:?}):\nstdout: {}\nstderr: {}",
        out.status.code(),
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
}

fn write_fixture_html(path: &Path, slug: &str, tall_spacer: bool) {
    let spacer = if tall_spacer {
        "<div style=\"height:2600px\"></div>"
    } else {
        ""
    };
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{slug}</title>\
         <style>body{{margin:0;background:#0a0a0a;color:#ebe7dd;font-family:sans-serif}}\
         canvas{{display:block;width:640px;height:360px}}</style></head><body>\
         <figure data-sim-root>\
         <div data-sim-poster>Poster</div>\
         <canvas data-sim-preset=\"{slug}\" data-sim-primary=\"1\" width=\"640\" height=\"360\"></canvas>\
         <button type=\"button\" data-sim-toggle>Pause</button>\
         <button type=\"button\" data-sim-reset>Reset</button>\
         <button type=\"button\" data-sim-scenario>Scenario</button>\
         <span data-sim-steps>0</span>\
         <span data-sim-invariant></span>\
         <span data-sim-metric></span>\
         </figure>{spacer}\
         <script type=\"module\" src=\"./dds_c1_boot.js\"></script></body></html>"
    );
    std::fs::write(path, html).expect("write fixture html");
}

async fn eval_json(page: &CdpPage, expr: &str) -> serde_json::Value {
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

async fn read_steps(page: &CdpPage) -> u64 {
    let raw = eval_json(
        page,
        "document.querySelector('[data-sim-steps]')?.textContent?.trim() || '0'",
    )
    .await;
    raw.as_str()
        .and_then(|s| s.parse::<u64>().ok())
        .unwrap_or(0)
}

async fn wait_steps_gt(page: &CdpPage, min_steps: u64, timeout: Duration, label: &str) -> u64 {
    let start = Instant::now();
    loop {
        let s = read_steps(page).await;
        if s > min_steps {
            return s;
        }
        assert!(
            start.elapsed() < timeout,
            "{label}: steps stayed at {s} (expected > {min_steps})"
        );
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
}

async fn verify_all_11_presets(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    for slug in PRESETS {
        let route = format!("/{slug}.html");
        open_and_check_clean(page, log, srv, &route).await;
        wait_element_attr(
            page,
            &route,
            "canvas[data-sim-preset]",
            "data-dds-c1-mounted",
            "1",
            Duration::from_secs(10),
        )
        .await;
        wait_poster_hidden(page, &route, "[data-sim-poster]", Duration::from_secs(10)).await;
        assert_canvas_non_blank(page, "canvas[data-sim-preset]", &route).await;

        let inv = wait_element_text(
            page,
            &route,
            "[data-sim-invariant]",
            Duration::from_secs(5),
            |t| !t.is_empty(),
        )
        .await;
        if slug == "c1-two-engines" {
            assert_eq!(inv, "Algo parity: 8/8 seasons");
        }
        let metric = wait_element_text(
            page,
            &route,
            "[data-sim-metric]",
            Duration::from_secs(5),
            |t| t.contains("seed=1208"),
        )
        .await;
        assert!(metric.contains("seed=1208"), "{route}: metric={metric}");
        assert_no_network_or_console_errors(log, srv, &route);
    }
}

async fn verify_controls_drag_and_wheel(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    let route = "/c1-schema-graph.html";
    open_and_check_clean(page, log, srv, route).await;
    wait_element_attr(
        page,
        route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    wait_poster_hidden(page, route, "[data-sim-poster]", Duration::from_secs(10)).await;
    wait_steps_gt(page, 2, Duration::from_secs(5), "schema running").await;

    // Play/Pause toggle stops stepping.
    click_element(page, route, "[data-sim-toggle]").await;
    wait_element_attr(
        page,
        route,
        "[data-sim-toggle]",
        "aria-pressed",
        "false",
        Duration::from_secs(3),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(300)).await;
    let paused_steps = read_steps(page).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    assert_eq!(
        read_steps(page).await,
        paused_steps,
        "paused sim must not advance steps"
    );

    // Scenario cycling visits all 7 SchemaGraph nodes and wraps to Hub · Match.
    for expected in SCHEMA_LABELS {
        wait_element_text(
            page,
            route,
            "button[data-sim-scenario]",
            Duration::from_secs(3),
            |t| t == expected,
        )
        .await;
        click_element(page, route, "button[data-sim-scenario]").await;
    }
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t == SCHEMA_LABELS[0],
    )
    .await;

    // Cycle once more, then Reset returns to node 0 and steps == 0.
    click_element(page, route, "button[data-sim-scenario]").await;
    click_element(page, route, "[data-sim-reset]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t == SCHEMA_LABELS[0],
    )
    .await;
    assert_eq!(read_steps(page).await, 0, "reset must zero steps");

    // Pointer drag + wheel guard (`deltaY=0` must NOT preventDefault; `deltaY=±120` MUST).
    let wheel_res = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            c.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, clientX: 200, clientY: 180, buttons: 1 }));
            c.dispatchEvent(new PointerEvent('pointermove', { pointerId: 1, clientX: 290, clientY: 140, buttons: 1 }));
            c.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1, clientX: 290, clientY: 140, buttons: 0 }));
            const w0 = new WheelEvent('wheel', { deltaY: 0, cancelable: true });
            const wPos = new WheelEvent('wheel', { deltaY: 120, cancelable: true });
            const wNeg = new WheelEvent('wheel', { deltaY: -120, cancelable: true });
            c.dispatchEvent(w0);
            c.dispatchEvent(wPos);
            c.dispatchEvent(wNeg);
            return [w0.defaultPrevented, wPos.defaultPrevented, wNeg.defaultPrevented];
        })()"#,
    )
    .await;
    assert_eq!(
        wheel_res,
        serde_json::json!([false, true, true]),
        "wheel guard must ignore deltaY=0 and preventDefault on non-zero deltaY"
    );
    assert_canvas_non_blank(page, "canvas[data-sim-preset]", route).await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_offscreen_pause_and_context_loss(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
) {
    let route = "/tall.html";
    open_and_check_clean(page, log, srv, route).await;
    wait_element_attr(
        page,
        route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    wait_steps_gt(page, 3, Duration::from_secs(5), "tall initial run").await;

    // Scroll far off-screen (> 200px rootMargin) and verify rAF pauses cleanly.
    eval_json(page, "window.scrollTo(0, 2400)").await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    let offscreen_steps = read_steps(page).await;
    tokio::time::sleep(Duration::from_millis(550)).await;
    assert_eq!(
        read_steps(page).await,
        offscreen_steps,
        "off-screen canvas must pause rAF"
    );

    // Scroll back into view and verify rAF resumes.
    eval_json(page, "window.scrollTo(0, 0)").await;
    wait_steps_gt(
        page,
        offscreen_steps,
        Duration::from_secs(5),
        "on-screen resume",
    )
    .await;

    // Synthetic WebGL context loss + restore must preventDefault, show poster, then recover.
    let prevented = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            const ev = new WebGLContextEvent('webglcontextlost', { cancelable: true });
            c.dispatchEvent(ev);
            return ev.defaultPrevented;
        })()"#,
    )
    .await;
    assert_eq!(prevented, serde_json::json!(true));
    wait_element_attr(
        page,
        route,
        "[data-sim-toggle]",
        "aria-pressed",
        "false",
        Duration::from_secs(3),
    )
    .await;

    eval_json(
        page,
        "document.querySelector('canvas[data-sim-preset]').dispatchEvent(new Event('webglcontextrestored'))",
    )
    .await;
    wait_poster_hidden(page, route, "[data-sim-poster]", Duration::from_secs(5)).await;
    wait_element_attr(
        page,
        route,
        "[data-sim-toggle]",
        "aria-pressed",
        "true",
        Duration::from_secs(3),
    )
    .await;
    assert_canvas_non_blank(page, "canvas[data-sim-preset]", route).await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_embed_bridge_and_reduced_motion(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
) {
    let route = "/c1-two-engines.html?embed=1&chrome=0&alpha=1&manual_step=1";
    open_and_check_clean(page, log, srv, route).await;
    wait_element_attr(
        page,
        route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    let bridge_ok = eval_json(
        page,
        r#"(() => {
            const html = document.documentElement;
            const s = window.__paimlSim;
            if (!s) return { ok: false };
            s.setSize(640, 360);
            s.setParams('league=ESP');
            const afterEsp = document.querySelector('button[data-sim-scenario]').textContent;
            s.setParams('league=bad');
            s.setParams('league=');
            const afterBad = document.querySelector('button[data-sim-scenario]').textContent;
            s.stepTo(2.5);
            s.step(0.02);
            s.render();
            return {
                ok: true,
                chrome: html.getAttribute('data-embed-chrome'),
                alpha: html.getAttribute('data-embed-alpha'),
                afterEsp,
                afterBad,
                metric: document.querySelector('[data-sim-metric]').textContent,
            };
        })()"#,
    )
    .await;
    assert_eq!(bridge_ok["ok"], serde_json::json!(true));
    assert_eq!(bridge_ok["chrome"], serde_json::json!("0"));
    assert_eq!(bridge_ok["alpha"], serde_json::json!("1"));
    assert_eq!(bridge_ok["afterEsp"], serde_json::json!("ESP · Spain"));
    assert_eq!(bridge_ok["afterBad"], serde_json::json!("ESP · Spain"));
    assert!(
        bridge_ok["metric"]
            .as_str()
            .is_some_and(|m| m.starts_with("t=2.52s")),
        "unexpected metric: {bridge_ok:?}"
    );
    assert_canvas_non_blank(page, "canvas[data-sim-preset]", route).await;
    assert_no_network_or_console_errors(log, srv, route);

    // Emulate prefers-reduced-motion: reduce and verify static first-frame mount.
    let media = SetEmulatedMediaParams::builder()
        .features(vec![MediaFeature::new("prefers-reduced-motion", "reduce")])
        .build();
    page.execute(media).await.expect("set reduced-motion media");
    let rm_route = "/c1-globe-leagues.html";
    open_and_check_clean(page, log, srv, rm_route).await;
    wait_element_attr(
        page,
        rm_route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    wait_poster_hidden(page, rm_route, "[data-sim-poster]", Duration::from_secs(10)).await;
    wait_element_attr(
        page,
        rm_route,
        "[data-sim-toggle]",
        "aria-pressed",
        "false",
        Duration::from_secs(3),
    )
    .await;
    assert_canvas_non_blank(page, "canvas[data-sim-preset]", rm_route).await;
    tokio::time::sleep(Duration::from_millis(450)).await;
    assert_eq!(
        read_steps(page).await,
        0,
        "reduced-motion mount must remain paused at step 0"
    );
    assert_no_network_or_console_errors(log, srv, rm_route);
}

#[tokio::test]
async fn dds_c1_webgl2_e2e_all_presets_controls_bridge_and_lifecycle() {
    let bundle = StageBundle::build();
    let srv = StaticSiteServer::start(bundle.dir.clone()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;

    verify_all_11_presets(&page, &log, &srv).await;
    verify_controls_drag_and_wheel(&page, &log, &srv).await;
    verify_offscreen_pause_and_context_loss(&page, &log, &srv).await;
    verify_embed_bridge_and_reduced_motion(&page, &log, &srv).await;

    session.close().await;
}
