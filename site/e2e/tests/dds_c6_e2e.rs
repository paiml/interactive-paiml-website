//! Live headless Chrome WebGL2 E2E verification for all 12 `dds-c6-web` simulations.
//!
//! Exercises the compiled `wasm-bindgen --target web` bundle and Rust-generated 2-line
//! `dds_c6_boot.js` (zero hand-written JS in the shipped site/loader; this E2E harness uses
//! CDP `Runtime.evaluate` expressions to dispatch synthetic DOM events and query
//! `window.__paimlSim`) across:
//! - all 12 presets mounting, dismissing posters, rendering non-blank WebGL2 frames, and
//!   populating live readouts with 0 console/page/network errors;
//! - Play/Pause round-trip (pause + exact readout flush + paused bridge repaint + resume),
//!   Reset, Scenario cycling across all 4 preset scenarios, pointer-drag orbit pixel diff,
//!   plain-wheel scroll non-hijack, and Ctrl/Cmd+wheel zoom pixel diff;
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

const PRESETS: [&str; 12] = [
    "c6-proposal-shells",
    "c6-permission-lattice",
    "c6-context-knee",
    "c6-stage-hold-dag",
    "c6-gate-detection-surface",
    "c6-score-vs-comply",
    "c6-receipt-fork-tree",
    "c6-andon-parallel-lines",
    "c6-nested-eval-loops",
    "c6-leakage-gap-cloud",
    "c6-baseline-beat-region",
    "c6-drift-rollback-stairs",
];

const SCENARIO_LABELS: [&str; 4] = [
    "Shells · Base",
    "Shells · Swapped",
    "Gate · Strict 0.08",
    "Swapped · Strict",
];

struct StageBundle {
    dir: PathBuf,
}

impl StageBundle {
    fn build() -> Self {
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = std::env::temp_dir().join(format!("ipaiml-dds-c6-e2e-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).expect("create dds-c6 e2e staging dir");

        if let Some(pkg_dir) = std::env::var_os("DDS_C6_PKG_DIR").map(PathBuf::from) {
            for name in ["dds_c6_web.js", "dds_c6_web_bg.wasm", "dds_c6_boot.js"] {
                std::fs::copy(pkg_dir.join(name), dir.join(name))
                    .unwrap_or_else(|e| panic!("copy {name} from {}: {e}", pkg_dir.display()));
            }
        } else {
            build_and_bindgen_into(&repo_root, &dir);
        }

        for slug in PRESETS {
            write_fixture_html(&dir.join(format!("{slug}.html")), slug, false, "");
        }
        write_fixture_html(&dir.join("tall.html"), "c6-proposal-shells", true, "");
        write_fixture_html(
            &dir.join("author-aria.html"),
            "c6-stage-hold-dag",
            false,
            r#" aria-label="Custom author harness visualization""#,
        );
        write_fixture_html(
            &dir.join("author-labelledby.html"),
            "c6-stage-hold-dag",
            false,
            r#" aria-labelledby="custom-sim-heading""#,
        );
        Self { dir }
    }
}

/// Enforces `wasm-bindgen 0.2.118` (matching `make dds-c6-gate`) on the default source-build
/// path when `DDS_C6_PKG_DIR` is unset.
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
    assert_eq!(
        out.trim(),
        "wasm-bindgen 0.2.118",
        "expected exact wasm-bindgen 0.2.118 (matching make dds-c6-gate)"
    );
}

fn build_and_bindgen_into(repo_root: &Path, dir: &Path) {
    assert_wasm_bindgen_version();
    let manifest = repo_root.join("crates/dds-c6-web/Cargo.toml");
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
        "cargo build dds-c6-web wasm32",
    );

    let target_dir = std::env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| repo_root.join("crates/dds-c6-web/target"));
    let wasm = target_dir.join("wasm32-unknown-unknown/release/dds_c6_web.wasm");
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
        "wasm-bindgen dds-c6-web",
    );

    let boot = Command::new("cargo")
        .args([
            "run",
            "--locked",
            "--manifest-path",
            manifest.to_str().expect("manifest path"),
            "--example",
            "dds_c6_boot",
        ])
        .current_dir(repo_root)
        .output()
        .expect("run dds_c6_boot example");
    assert!(
        boot.status.success(),
        "dds_c6_boot failed: {}",
        String::from_utf8_lossy(&boot.stderr)
    );
    std::fs::write(dir.join("dds_c6_boot.js"), &boot.stdout).expect("write dds_c6_boot.js");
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
         <script type=\"module\" src=\"./dds_c6_boot.js\"></script></body></html>"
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

async fn verify_all_12_presets(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    for slug in PRESETS {
        let route = format!("/{slug}.html");
        open_and_check_clean(page, log, srv, &route).await;
        wait_element_attr(
            page,
            &route,
            "canvas[data-sim-preset]",
            "data-dds-c6-mounted",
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
        if slug == "c6-stage-hold-dag" {
            assert_eq!(
                inv, "5 nodes: 1 failed · 2 held · 2 green",
                "{route}: inv={inv}"
            );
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
    // Bridge calls on a paused non-manual-step sim must update readouts AND repaint immediately.
    let before_bridge = canvas_png_data_url(page).await;
    eval_json(page, "window.__paimlSim.setParams('yaw=0.65')").await;
    let after_bridge = canvas_png_data_url(page).await;
    assert_ne!(
        before_bridge, after_bridge,
        "setParams on paused non-manual-step sim must repaint immediately"
    );
    eval_json(page, "window.__paimlSim.step(1 / 60)").await;
    let after_one_step = read_steps(page).await;
    assert_eq!(
        after_one_step,
        paused_steps + 1,
        "paused readout lagged controller: paused={paused_steps}, after +1 step={after_one_step}"
    );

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
    let route = "/c6-proposal-shells.html";
    open_and_check_clean(page, log, srv, route).await;
    wait_element_attr(
        page,
        route,
        "canvas[data-sim-preset]",
        "data-dds-c6-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    wait_poster_hidden(page, route, "[data-sim-poster]", Duration::from_secs(10)).await;
    wait_steps_gt(page, 2, Duration::from_secs(5), "c6 running").await;

    verify_play_pause_round_trip(page, route).await;

    for expected in SCENARIO_LABELS {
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
        |t| t == SCENARIO_LABELS[0],
    )
    .await;

    click_element(page, route, "button[data-sim-scenario]").await;
    click_element(page, route, "[data-sim-reset]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t == SCENARIO_LABELS[0],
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
        "data-dds-c6-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    wait_steps_gt(page, 3, Duration::from_secs(5), "tall initial run").await;

    eval_json(page, "window.scrollTo(0, 2400)").await;
    tokio::time::sleep(Duration::from_millis(350)).await;
    let offscreen_steps = read_steps(page).await;
    tokio::time::sleep(Duration::from_millis(550)).await;
    assert_eq!(
        read_steps(page).await,
        offscreen_steps,
        "off-screen canvas must pause rAF"
    );

    eval_json(page, "window.scrollTo(0, 0)").await;
    wait_steps_gt(
        page,
        offscreen_steps,
        Duration::from_secs(5),
        "on-screen resume",
    )
    .await;

    let loss_state = eval_json(
        page,
        r#"new Promise(resolve => {
            const c = document.querySelector('canvas[data-sim-preset]');
            const p = document.querySelector('[data-sim-poster]');
            const gl = c.getContext('webgl2');
            const ext = gl && gl.getExtension('WEBGL_lose_context');
            window.__ddsLoseExt = ext;
            let prevented = false;
            c.addEventListener('webglcontextlost', (ev) => {
                prevented = ev.defaultPrevented;
                queueMicrotask(() => resolve({
                    realLoss: Boolean(ext && gl.isContextLost()),
                    prevented,
                    posterHidden: p.hidden,
                    posterDisplay: getComputedStyle(p).display,
                    canvasAriaHidden: c.getAttribute('aria-hidden'),
                }));
            }, { once: true });
            if (ext) {
                ext.loseContext();
            } else {
                c.dispatchEvent(new WebGLContextEvent('webglcontextlost', { cancelable: true }));
            }
        })"#,
    )
    .await;
    assert_eq!(loss_state["realLoss"], serde_json::json!(true));
    assert_eq!(loss_state["prevented"], serde_json::json!(true));
    assert_eq!(loss_state["posterHidden"], serde_json::json!(false));
    assert_ne!(loss_state["posterDisplay"], serde_json::json!("none"));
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
        r#"new Promise(resolve => {
            const c = document.querySelector('canvas[data-sim-preset]');
            c.addEventListener('webglcontextrestored', () => queueMicrotask(() => resolve(true)), { once: true });
            if (window.__ddsLoseExt) {
                window.__ddsLoseExt.restoreContext();
            } else {
                c.dispatchEvent(new Event('webglcontextrestored'));
            }
        })"#,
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
    let route = "/c6-stage-hold-dag.html?embed=1&chrome=0&alpha=1&manual_step=1";
    open_and_check_clean(page, log, srv, route).await;
    wait_element_attr(
        page,
        route,
        "canvas[data-sim-preset]",
        "data-dds-c6-mounted",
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
            s.setParams('scenario=2');
            const afterScen = document.querySelector('button[data-sim-scenario]').textContent;
            s.setParams('fail_day=bad');
            s.setParams('seed=bad');
            const afterBad = document.querySelector('button[data-sim-scenario]').textContent;
            s.stepTo(2.5);
            s.step(0.02);
            s.render();
            const metric = document.querySelector('[data-sim-metric]').textContent;
            s.setParams('preset=c6-drift-rollback-stairs');
            s.render();
            return {
                ok: true,
                chrome: html.getAttribute('data-embed-chrome'),
                alpha: html.getAttribute('data-embed-alpha'),
                afterScen,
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
    assert_eq!(
        bridge_ok["afterScen"],
        serde_json::json!("Fault · season_tbl")
    );
    assert_eq!(
        bridge_ok["afterBad"],
        serde_json::json!("Fault · season_tbl")
    );
    assert!(
        bridge_ok["metric"]
            .as_str()
            .is_some_and(|m| m.starts_with("t=2.52s")),
        "unexpected metric: {bridge_ok:?}"
    );
    assert_eq!(
        bridge_ok["switchedSlug"],
        serde_json::json!("c6-drift-rollback-stairs")
    );
    assert!(
        bridge_ok["switchedAria"]
            .as_str()
            .is_some_and(|a| a.contains("PSI drift ribbon")),
        "preset switch must sync canvas aria-label: {bridge_ok:?}"
    );
    assert!(
        bridge_ok["switchedInv"]
            .as_str()
            .is_some_and(|i| i.contains("breach")),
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
    let route = "/c6-proposal-shells.html?embed=1&chrome=0&alpha=1&manual_step=1";
    open_and_check_clean(page, log, srv, route).await;
    wait_element_attr(
        page,
        route,
        "canvas[data-sim-preset]",
        "data-dds-c6-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    for _ in 0..2 {
        click_element(page, route, "button[data-sim-scenario]").await;
    }
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t == "Gate · Strict 0.08",
    )
    .await;
    let switched_label = eval_json(
        page,
        r#"(() => {
            window.__paimlSim.setParams('preset=c6-drift-rollback-stairs');
            window.__paimlSim.render();
            return document.querySelector('button[data-sim-scenario]').textContent;
        })()"#,
    )
    .await;
    assert_eq!(
        switched_label,
        serde_json::json!("Ref · 2008/2009"),
        "preset= switch must reset stale scenario state"
    );
    assert_no_network_or_console_errors(log, srv, route);

    let sim_route = "/c6-stage-hold-dag.html?embed=1&sim=c6-nested-eval-loops&manual_step=1";
    open_and_check_clean(page, log, srv, sim_route).await;
    wait_element_attr(
        page,
        sim_route,
        "canvas[data-sim-preset]",
        "data-dds-c6-mounted",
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
        serde_json::json!("c6-nested-eval-loops"),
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
        "data-dds-c6-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    let aria_after = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            window.__paimlSim.setParams('preset=c6-drift-rollback-stairs');
            window.__paimlSim.render();
            return { slug: c.getAttribute('data-sim-preset'), aria: c.getAttribute('aria-label') };
        })()"#,
    )
    .await;
    assert_eq!(
        aria_after["slug"],
        serde_json::json!("c6-drift-rollback-stairs")
    );
    assert_eq!(
        aria_after["aria"],
        serde_json::json!("Custom author harness visualization"),
        "preset= switch must not overwrite author aria-label"
    );
    assert_no_network_or_console_errors(log, srv, aria_route);

    let labelled_route = "/author-labelledby.html?embed=1&chrome=0&alpha=1&manual_step=1";
    open_and_check_clean(page, log, srv, labelled_route).await;
    wait_element_attr(
        page,
        labelled_route,
        "canvas[data-sim-preset]",
        "data-dds-c6-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    let labelled_after = eval_json(
        page,
        r#"(() => {
            const c = document.querySelector('canvas[data-sim-preset]');
            window.__paimlSim.setParams('preset=c6-drift-rollback-stairs');
            window.__paimlSim.render();
            return {
                slug: c.getAttribute('data-sim-preset'),
                aria: c.getAttribute('aria-label'),
                labelledby: c.getAttribute('aria-labelledby'),
            };
        })()"#,
    )
    .await;
    assert_eq!(
        labelled_after["slug"],
        serde_json::json!("c6-drift-rollback-stairs")
    );
    assert_eq!(labelled_after["aria"], serde_json::Value::Null);
    assert_eq!(
        labelled_after["labelledby"],
        serde_json::json!("custom-sim-heading")
    );
    assert_no_network_or_console_errors(log, srv, labelled_route);
}

async fn verify_reduced_motion(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    let rm_route = "/c6-proposal-shells.html";
    set_reduced_motion_media(page, "no-preference").await;
    open_and_check_clean(page, log, srv, rm_route).await;
    wait_element_attr(
        page,
        rm_route,
        "canvas[data-sim-preset]",
        "data-dds-c6-mounted",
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

    set_reduced_motion_media(page, "reduce").await;
    open_and_check_clean(page, log, srv, rm_route).await;
    wait_element_attr(
        page,
        rm_route,
        "canvas[data-sim-preset]",
        "data-dds-c6-mounted",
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
#[ignore = "LAB (#83, owner: course-builder): opt-in local/nightly WebGL2 E2E requiring wasm-bindgen 0.2.118; graduates after 3 green nightly runs + operator approval; run via make dds-c6-e2e"]
async fn dds_c6_webgl2_e2e_all_presets_controls_bridge_and_lifecycle() {
    let bundle = StageBundle::build();
    let srv = StaticSiteServer::start(bundle.dir.clone()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;

    verify_all_12_presets(&page, &log, &srv).await;
    verify_controls_drag_and_wheel(&page, &log, &srv).await;
    verify_offscreen_pause_and_context_loss(&page, &log, &srv).await;
    verify_embed_bridge(&page, &log, &srv).await;
    verify_preset_switch_resets_scenario(&page, &log, &srv).await;
    verify_preset_switch_preserves_author_aria(&page, &log, &srv).await;
    verify_reduced_motion(&page, &log, &srv).await;

    session.close().await;
}
