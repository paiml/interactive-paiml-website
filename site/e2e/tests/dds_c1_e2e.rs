//! Live headless Chrome WebGL2 E2E verification for all 11 `dds-c1-web` simulations.
//!
//! Exercises the compiled `wasm-bindgen --target web` bundle and Rust-generated 2-line
//! `dds_c1_boot.js` (zero hand-written JS in the shipped site/loader; this E2E harness uses
//! CDP `Runtime.evaluate` expressions to dispatch synthetic DOM events and query
//! `window.__paimlSim`) across:
//! - all 11 presets mounting, dismissing posters, rendering non-blank WebGL2 frames, and
//!   populating live readouts with 0 console/page/network errors;
//! - Play/Pause round-trip (pause + resume advancing steps), Reset, Scenario cycling across
//!   all 7 `SchemaGraph` nodes, pointer-drag orbit pixel diff, plain-wheel scroll non-hijack,
//!   and Ctrl/Cmd+wheel zoom pixel diff;
//! - `IntersectionObserver` off-screen rAF pause and on-screen resume;
//! - `webglcontextlost` (poster becomes visible) + `webglcontextrestored` (poster hides, resumes);
//! - `window.__paimlSim` (`SIM-BRIDGE-001`) embed mode (`?embed=1&chrome=0&alpha=1&manual_step=1`),
//!   including `preset=` syncing `aria-label` and readouts;
//! - `prefers-reduced-motion` dynamic toggle (reduce pauses -> no-preference resumes) and static
//!   reduced-motion initial mount.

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
            write_fixture_html(&dir.join(format!("{slug}.html")), slug, false, "");
        }
        write_fixture_html(&dir.join("tall.html"), "c1-globe-leagues", true, "");
        write_fixture_html(
            &dir.join("author-aria.html"),
            "c1-two-engines",
            false,
            r#" aria-label="Custom author soccer visualization""#,
        );
        write_fixture_html(
            &dir.join("author-labelledby.html"),
            "c1-two-engines",
            false,
            r#" aria-labelledby="custom-sim-heading""#,
        );
        Self { dir }
    }
}

/// Enforces `wasm-bindgen 0.2.118` (matching `make dds-c1-gate`) on the default source-build
/// path when `DDS_C1_PKG_DIR` is unset.
fn assert_wasm_bindgen_version() {
    let ver = Command::new("wasm-bindgen")
        .arg("--version")
        .output()
        .expect("run wasm-bindgen --version");
    assert!(
        ver.status.success(),
        "wasm-bindgen --version failed: {}",
        String::from_utf8_lossy(&ver.stderr)
    );
    let out = String::from_utf8_lossy(&ver.stdout);
    assert!(
        out.trim().starts_with("wasm-bindgen 0.2.118"),
        "expected wasm-bindgen 0.2.118 (matching make dds-c1-gate), got: {}",
        out.trim()
    );
}

fn build_and_bindgen_into(repo_root: &Path, dir: &Path) {
    assert_wasm_bindgen_version();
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

fn write_fixture_html(path: &Path, slug: &str, tall_spacer: bool, extra_canvas_attrs: &str) {
    let spacer = if tall_spacer {
        "<div style=\"height:2600px\"></div>"
    } else {
        ""
    };
    let html = format!(
        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>{slug}</title>\
         <style>body{{margin:0;background:#0a0a0a;color:#ebe7dd;font-family:sans-serif}}\
         canvas{{display:block;width:640px;height:360px}}</style></head><body>\
         <h1 id=\"custom-sim-heading\">{slug}</h1>\
         <figure data-sim-root>\
         <div data-sim-poster>Poster</div>\
         <canvas data-sim-preset=\"{slug}\" data-sim-primary=\"1\"{extra_canvas_attrs} width=\"640\" height=\"360\"></canvas>\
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

async fn canvas_png_data_url(page: &CdpPage) -> String {
    let val = eval_json(
        page,
        "new Promise(r => requestAnimationFrame(() => \
         r(document.querySelector('canvas[data-sim-preset]').toDataURL('image/png'))))",
    )
    .await;
    let s = val.as_str().expect("canvas toDataURL string").to_string();
    assert!(
        s.starts_with("data:image/png;base64,"),
        "invalid canvas PNG data URL"
    );
    s
}

async fn set_reduced_motion_media(page: &CdpPage, value: &str) {
    let media = SetEmulatedMediaParams::builder()
        .features(vec![MediaFeature::new("prefers-reduced-motion", value)])
        .build();
    page.execute(media)
        .await
        .expect("set prefers-reduced-motion media");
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
            assert_eq!(inv, "Scan vs Sort-Group: 8/8 seasons");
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

async fn verify_play_pause_round_trip(page: &CdpPage, route: &str) {
    // Pause mid-throttle window (< 250ms after a readout update) so live rAF steps have accumulated
    // between throttled DOM ticks, then verify pause flushes [data-sim-steps] to exact controller count.
    tokio::time::sleep(Duration::from_millis(120)).await;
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
    eval_json(
        page,
        "new Promise(r => requestAnimationFrame(() => requestAnimationFrame(() => r(true))))",
    )
    .await;
    let paused_steps = read_steps(page).await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    assert_eq!(
        read_steps(page).await,
        paused_steps,
        "paused sim must not advance steps"
    );
    // Stepping controller by exactly 1 deterministic frame must advance [data-sim-steps] by +1,
    // proving the paused DOM readout had zero 250ms throttle lag behind the controller.
    eval_json(page, "window.__paimlSim.step(1 / 60)").await;
    let after_one_step = read_steps(page).await;
    assert_eq!(
        after_one_step,
        paused_steps + 1,
        "paused readout lagged controller: paused={paused_steps}, after +1 step={after_one_step}"
    );

    // Resume via Play/Pause button: aria-pressed="true" and steps advance again.
    click_element(page, route, "[data-sim-toggle]").await;
    wait_element_attr(
        page,
        route,
        "[data-sim-toggle]",
        "aria-pressed",
        "true",
        Duration::from_secs(3),
    )
    .await;
    wait_steps_gt(
        page,
        after_one_step,
        Duration::from_secs(5),
        "play button resume",
    )
    .await;

    // Pause again so subsequent drag/zoom pixel comparisons run on a stationary frame.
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
}

async fn verify_drag_and_wheel_visuals(page: &CdpPage) {
    // Pointer drag must visibly change the rendered WebGL2 frame while paused.
    let before_drag = canvas_png_data_url(page).await;
    eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            c.dispatchEvent(new PointerEvent('pointerdown', { pointerId: 1, clientX: 160, clientY: 180, buttons: 1 }));
            c.dispatchEvent(new PointerEvent('pointermove', { pointerId: 1, clientX: 320, clientY: 120, buttons: 1 }));
            c.dispatchEvent(new PointerEvent('pointerup', { pointerId: 1, clientX: 320, clientY: 120, buttons: 0 }));
        })()"#,
    )
    .await;
    let after_drag = canvas_png_data_url(page).await;
    assert_ne!(
        before_drag, after_drag,
        "pointer drag must visibly orbit the 3D scene while paused"
    );

    // Plain vertical wheel must NOT preventDefault (no scroll trap); Ctrl/Cmd+wheel MUST zoom and change pixels.
    let before_zoom = canvas_png_data_url(page).await;
    let wheel_res = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            const plain = new WheelEvent('wheel', { deltaY: 120, ctrlKey: false, metaKey: false, cancelable: true });
            const zeroCtrl = new WheelEvent('wheel', { deltaY: 0, ctrlKey: true, cancelable: true });
            const ctrlIn1 = new WheelEvent('wheel', { deltaY: -120, ctrlKey: true, cancelable: true });
            const ctrlIn2 = new WheelEvent('wheel', { deltaY: -120, ctrlKey: true, cancelable: true });
            const ctrlIn3 = new WheelEvent('wheel', { deltaY: -120, ctrlKey: true, cancelable: true });
            c.dispatchEvent(plain);
            c.dispatchEvent(zeroCtrl);
            c.dispatchEvent(ctrlIn1);
            c.dispatchEvent(ctrlIn2);
            c.dispatchEvent(ctrlIn3);
            return [plain.defaultPrevented, zeroCtrl.defaultPrevented, ctrlIn1.defaultPrevented];
        })()"#,
    )
    .await;
    assert_eq!(
        wheel_res,
        serde_json::json!([false, false, true]),
        "plain vertical wheel and deltaY=0 must not preventDefault; Ctrl+wheel must preventDefault"
    );
    let after_zoom = canvas_png_data_url(page).await;
    assert_ne!(
        before_zoom, after_zoom,
        "Ctrl+wheel zoom must visibly change the 3D scene while paused"
    );
    let meta_res = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            const ev = new WheelEvent('wheel', { deltaY: 120, metaKey: true, cancelable: true });
            c.dispatchEvent(ev);
            return ev.defaultPrevented;
        })()"#,
    )
    .await;
    assert_eq!(
        meta_res,
        serde_json::json!(true),
        "Cmd/Meta+wheel must preventDefault"
    );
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

    verify_play_pause_round_trip(page, route).await;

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

    verify_drag_and_wheel_visuals(page).await;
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

    // Synthetic WebGL context loss + restore must preventDefault, show poster visibly, then recover.
    let loss_state = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            const p = document.querySelector('[data-sim-poster]');
            const ev = new WebGLContextEvent('webglcontextlost', { cancelable: true });
            c.dispatchEvent(ev);
            return {
                prevented: ev.defaultPrevented,
                posterHidden: p.hidden,
                posterDisplay: getComputedStyle(p).display,
                canvasAriaHidden: c.getAttribute('aria-hidden'),
            };
        })()"#,
    )
    .await;
    assert_eq!(loss_state["prevented"], serde_json::json!(true));
    assert_eq!(
        loss_state["posterHidden"],
        serde_json::json!(false),
        "poster must become visible on webglcontextlost"
    );
    assert_ne!(
        loss_state["posterDisplay"],
        serde_json::json!("none"),
        "poster display must not be none on webglcontextlost"
    );
    assert_eq!(loss_state["canvasAriaHidden"], serde_json::json!("true"));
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

async fn verify_embed_bridge(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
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
            const c = document.querySelector('canvas[data-sim-preset]');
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
            const metric = document.querySelector('[data-sim-metric]').textContent;
            s.setParams('preset=c1-points-race');
            s.render();
            return {
                ok: true,
                chrome: html.getAttribute('data-embed-chrome'),
                alpha: html.getAttribute('data-embed-alpha'),
                afterEsp,
                afterBad,
                metric,
                switchedSlug: c.getAttribute('data-sim-preset'),
                switchedAria: c.getAttribute('aria-label'),
                switchedInv: document.querySelector('[data-sim-invariant]').textContent,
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
    assert_eq!(
        bridge_ok["switchedSlug"],
        serde_json::json!("c1-points-race")
    );
    assert!(
        bridge_ok["switchedAria"]
            .as_str()
            .is_some_and(|a| a.contains("points leaderboard bar race")),
        "preset switch must sync canvas aria-label: {bridge_ok:?}"
    );
    assert!(
        bridge_ok["switchedInv"]
            .as_str()
            .is_some_and(|i| i.contains("pts")),
        "preset switch must sync invariant readout: {bridge_ok:?}"
    );
    assert_canvas_non_blank(page, "canvas[data-sim-preset]", route).await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_preset_switch_resets_scenario(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
) {
    let schema_route = "/c1-schema-graph.html?embed=1&chrome=0&alpha=1&manual_step=1";
    open_and_check_clean(page, log, srv, schema_route).await;
    wait_element_attr(
        page,
        schema_route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    for _ in 0..5 {
        click_element(page, schema_route, "button[data-sim-scenario]").await;
    }
    wait_element_text(
        page,
        schema_route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t == "Node · League",
    )
    .await;
    let switched_label = eval_json(
        page,
        r#"(() => {
            window.__paimlSim.setParams('preset=c1-normalize-explode');
            window.__paimlSim.render();
            return document.querySelector('button[data-sim-scenario]').textContent;
        })()"#,
    )
    .await;
    assert_eq!(
        switched_label,
        serde_json::json!("Strata · All 3"),
        "preset= switch must reset stale scenario/highlight state"
    );
    assert_no_network_or_console_errors(log, srv, schema_route);

    // Query override `?sim=c1-points-race` must sync `canvas[data-sim-preset]` immediately on mount.
    let sim_route = "/c1-two-engines.html?embed=1&sim=c1-points-race&manual_step=1";
    open_and_check_clean(page, log, srv, sim_route).await;
    wait_element_attr(
        page,
        sim_route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    let mounted_slug = eval_json(
        page,
        "document.querySelector('canvas[data-sim-preset]').getAttribute('data-sim-preset')",
    )
    .await;
    assert_eq!(
        mounted_slug,
        serde_json::json!("c1-points-race"),
        "?sim= override must sync canvas[data-sim-preset] at mount"
    );
    assert_no_network_or_console_errors(log, srv, sim_route);
}

async fn verify_preset_switch_preserves_author_aria(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
) {
    let aria_route = "/author-aria.html?embed=1&chrome=0&alpha=1&manual_step=1";
    open_and_check_clean(page, log, srv, aria_route).await;
    wait_element_attr(
        page,
        aria_route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    let aria_after = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            window.__paimlSim.setParams('preset=c1-points-race');
            window.__paimlSim.render();
            return { slug: c.getAttribute('data-sim-preset'), aria: c.getAttribute('aria-label') };
        })()"#,
    )
    .await;
    assert_eq!(aria_after["slug"], serde_json::json!("c1-points-race"));
    assert_eq!(
        aria_after["aria"],
        serde_json::json!("Custom author soccer visualization"),
        "preset= switch must not overwrite author aria-label"
    );
    assert_no_network_or_console_errors(log, srv, aria_route);

    let labelled_route = "/author-labelledby.html?embed=1&chrome=0&alpha=1&manual_step=1";
    open_and_check_clean(page, log, srv, labelled_route).await;
    wait_element_attr(
        page,
        labelled_route,
        "canvas[data-sim-preset]",
        "data-dds-c1-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    let labelled_after = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            window.__paimlSim.setParams('preset=c1-points-race');
            window.__paimlSim.render();
            return {
                slug: c.getAttribute('data-sim-preset'),
                aria: c.getAttribute('aria-label'),
                labelledby: c.getAttribute('aria-labelledby'),
            };
        })()"#,
    )
    .await;
    assert_eq!(labelled_after["slug"], serde_json::json!("c1-points-race"));
    assert_eq!(labelled_after["aria"], serde_json::Value::Null);
    assert_eq!(
        labelled_after["labelledby"],
        serde_json::json!("custom-sim-heading")
    );
    assert_no_network_or_console_errors(log, srv, labelled_route);
}

async fn verify_reduced_motion(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    // Dynamic media-query toggle: playing -> reduce pauses -> no-preference resumes rAF.
    let rm_route = "/c1-globe-leagues.html";
    set_reduced_motion_media(page, "no-preference").await;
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
    wait_steps_gt(page, 2, Duration::from_secs(5), "pre-reduced running").await;

    set_reduced_motion_media(page, "reduce").await;
    wait_element_attr(
        page,
        rm_route,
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
        "enabling prefers-reduced-motion must pause rAF"
    );

    set_reduced_motion_media(page, "no-preference").await;
    wait_element_attr(
        page,
        rm_route,
        "[data-sim-toggle]",
        "aria-pressed",
        "true",
        Duration::from_secs(3),
    )
    .await;
    wait_steps_gt(
        page,
        paused_steps,
        Duration::from_secs(5),
        "reduced-motion off auto-resume",
    )
    .await;

    // Initial mount under prefers-reduced-motion: reduce renders static frame 0 without rAF.
    set_reduced_motion_media(page, "reduce").await;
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
#[ignore = "LAB (#83, owner: course-builder): opt-in local/nightly WebGL2 E2E requiring wasm-bindgen 0.2.118; graduates after 3 green nightly runs + operator approval; run via make dds-c1-e2e"]
async fn dds_c1_webgl2_e2e_all_presets_controls_bridge_and_lifecycle() {
    let bundle = StageBundle::build();
    let srv = StaticSiteServer::start(bundle.dir.clone()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;

    verify_all_11_presets(&page, &log, &srv).await;
    verify_controls_drag_and_wheel(&page, &log, &srv).await;
    verify_offscreen_pause_and_context_loss(&page, &log, &srv).await;
    verify_embed_bridge(&page, &log, &srv).await;
    verify_preset_switch_resets_scenario(&page, &log, &srv).await;
    verify_preset_switch_preserves_author_aria(&page, &log, &srv).await;
    verify_reduced_motion(&page, &log, &srv).await;

    session.close().await;
}
