//! Real headless Chrome E2E verification for the 3 Wave 1B flagship simulations:
//! - `/simulations/glass-kernel-os/` (`webos-web` + `webos-core`)
//! - `/simulations/k8s-living-rack/` (`k8s-web` + `k8s-core`)
//! - `/simulations/llm-gpu-theater/` (`mlops-web` + `mlops-core`)
//!
//! Covers canvas rendering, interactive controls, `sim-state-v1` non-autorun `#s=...`
//! isolation, `window.__paimlSim` determinism, URL query param hydration, HF `config.json`
//! ingestion, all 7 Export Run Pack artifacts, 0 console/page/network errors, `390px`
//! mobile zero horizontal overflow, and optional Pixar QA PNG screenshot capture
//! (when `E2E_SCREENSHOT_DIR` is set).

use chromiumoxide::cdp::browser_protocol::page::CaptureScreenshotFormat;
use chromiumoxide::cdp::js_protocol::runtime::EvaluateParams;
use chromiumoxide::page::{Page as CdpPage, ScreenshotParams};
use site_e2e::{
    assert_canvas_non_blank, assert_no_horizontal_overflow, assert_no_network_or_console_errors,
    assert_png_non_blank, click_element, open_and_check_clean, parse_positive_f64,
    scroll_into_view, set_viewport, wait_element_text, wait_poster_hidden, CdpErrorLog,
    HeadlessSession, StaticSiteServer,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// Canonical `sim-state-v1` fragment for `webos-glass-kernel` carrying an untrusted
/// `script: "echo SHOULD_NOT_AUTORUN"` (must pre-fill input, NEVER auto-execute).
const UNTRUSTED_WEBOS_SCRIPT_HASH: &str = "#s=JczBCsIwDAbgV5GcLVQRhd4EDx5kA13PJXahK662NAOFsXc3ak4h359_BvYDJQSzWUPBQC72YOBF98wqjMisHlSfNIJwJabpH0DvSWzMQZVYSJSJBA5a_4oqJgYzQ8K3CyjrVn9HKPbs5Apmv1vky9dYJikkP-TV7dzay8k1beeOtmuvtoHlAw";

fn public_dir() -> PathBuf {
    let p = std::env::var_os("SITE_PUBLIC")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public"));
    assert!(
        p.join("index.html").is_file(),
        "site/public/index.html missing at {} — run site-prerender first",
        p.display()
    );
    p
}

async fn eval_string(page: &CdpPage, expr: &str, ctx: &str) -> String {
    let params = EvaluateParams::builder()
        .expression(expr)
        .await_promise(false)
        .return_by_value(true)
        .build()
        .expect("build evaluate params");
    let resp = page
        .execute(params)
        .await
        .unwrap_or_else(|e| panic!("{ctx}: eval failed: {e}"));
    if let Some(exc) = resp.result.exception_details {
        panic!("{ctx}: JS exception: {}", exc.text);
    }
    resp.result
        .result
        .value
        .as_ref()
        .and_then(|v| v.as_str())
        .map(ToString::to_string)
        .unwrap_or_else(|| {
            resp.result
                .result
                .value
                .as_ref()
                .map(ToString::to_string)
                .unwrap_or_default()
        })
}

async fn capture_screenshot(page: &CdpPage, route: &str, filename: &str) {
    let _ = eval_string(
        page,
        "(() => { const c = document.querySelector('canvas[data-sim-canvas]'); if (c) c.scrollIntoView({block: 'start', inline: 'nearest'}); window.scrollBy(0, -16); return 'ok'; })()",
        route,
    )
    .await;
    tokio::time::sleep(Duration::from_millis(180)).await;
    let png = page
        .screenshot(
            ScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Png)
                .build(),
        )
        .await
        .unwrap_or_else(|e| panic!("{route}: screenshot failed: {e}"));
    assert_png_non_blank(&png, route, "viewport-screenshot");
    if let Some(dir) = std::env::var_os("E2E_SCREENSHOT_DIR").map(PathBuf::from) {
        std::fs::create_dir_all(&dir).expect("create E2E_SCREENSHOT_DIR");
        let out = dir.join(filename);
        std::fs::write(&out, &png)
            .unwrap_or_else(|e| panic!("write screenshot {}: {e}", out.display()));
        eprintln!(
            "[flagship-e2e] saved screenshot {} ({} bytes)",
            out.display(),
            png.len()
        );
    }
}

async fn assert_mobile_390_clean(page: &CdpPage, route: &str) {
    set_viewport(page, 390, 844, true).await;
    tokio::time::sleep(Duration::from_millis(180)).await;
    let widths = eval_string(
        page,
        "(() => JSON.stringify({sw: document.documentElement.scrollWidth, cw: document.documentElement.clientWidth}))()",
        route,
    )
    .await;
    let parsed: serde_json::Value = serde_json::from_str(&widths).expect("parse widths json");
    let sw = parsed["sw"].as_u64().expect("scrollWidth");
    let cw = parsed["cw"].as_u64().expect("clientWidth");
    eprintln!("[flagship-e2e] {route} @ 390px: scrollWidth={sw}, clientWidth={cw}");
    assert!(
        sw <= cw,
        "{route}: 390px mobile horizontal overflow (scrollWidth={sw} > clientWidth={cw})"
    );
    assert_no_horizontal_overflow(page, 390.0, route).await;
    set_viewport(page, 1280, 900, false).await;
    tokio::time::sleep(Duration::from_millis(120)).await;
}

async fn verify_glass_kernel_os(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    let t0 = Instant::now();
    let route = "/simulations/glass-kernel-os/";
    open_and_check_clean(page, log, srv, route).await;
    scroll_into_view(page, "canvas[data-sim-canvas]").await;
    wait_poster_hidden(page, route, "[data-sim-poster]", Duration::from_secs(10)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-steps]",
        Duration::from_secs(10),
        parse_positive_f64,
    )
    .await;
    assert_canvas_non_blank(page, "canvas[data-sim-canvas]", route).await;

    // 1) Click preset 0 (`cat /var/log/access.log | grep 500 | wc -l`)
    click_element(page, route, "button[data-webos-preset=\"0\"]").await;
    let term = wait_element_text(
        page,
        route,
        "[data-webos-terminal]",
        Duration::from_secs(5),
        |t| t.contains("cat /var/log/access.log | grep 500 | wc -l") && t.contains("\n3\n"),
    )
    .await;
    assert!(
        term.contains("exit=0"),
        "{route}: preset 0 expected exit=0, got: {term}"
    );

    // 2) Run custom POSIX shell command
    let _ = eval_string(
        page,
        "(() => { const i = document.querySelector('input[data-webos-cmd]'); i.value = 'pwd && echo wave1c_ok'; return i.value; })()",
        route,
    )
    .await;
    click_element(page, route, "button[data-webos-run]").await;
    wait_element_text(
        page,
        route,
        "[data-webos-terminal]",
        Duration::from_secs(5),
        |t| t.contains("/home/user") && t.contains("wave1c_ok"),
    )
    .await;

    capture_screenshot(page, route, "e2e_glass_kernel_os.png").await;
    assert_no_network_or_console_errors(log, srv, route);
    assert_mobile_390_clean(page, route).await;

    // 3) Untrusted `#s=...` with `script` MUST pre-fill input and NEVER auto-run
    open_and_check_clean(page, log, srv, "/simulations/").await;
    let hash_route = format!("{route}{UNTRUSTED_WEBOS_SCRIPT_HASH}");
    open_and_check_clean(page, log, srv, &hash_route).await;
    wait_poster_hidden(
        page,
        &hash_route,
        "[data-sim-poster]",
        Duration::from_secs(10),
    )
    .await;
    wait_element_text(
        page,
        &hash_route,
        "[data-sim-steps]",
        Duration::from_secs(10),
        parse_positive_f64,
    )
    .await;
    let prefilled = eval_string(
        page,
        "document.querySelector('input[data-webos-cmd]').value",
        &hash_route,
    )
    .await;
    assert_eq!(
        prefilled, "echo SHOULD_NOT_AUTORUN",
        "{hash_route}: expected script pre-filled in input[data-webos-cmd]"
    );
    let term_after = eval_string(
        page,
        "document.querySelector('[data-webos-terminal]').innerText",
        &hash_route,
    )
    .await;
    assert!(
        !term_after.contains("SHOULD_NOT_AUTORUN"),
        "{hash_route}: SECURITY VIOLATION — untrusted script auto-executed! terminal={term_after}"
    );
    assert_no_network_or_console_errors(log, srv, &hash_route);
    eprintln!(
        "[flagship-e2e] glass-kernel-os passed in {:.2}s",
        t0.elapsed().as_secs_f64()
    );
}

async fn verify_k8s_living_rack(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    let t0 = Instant::now();
    let route = "/simulations/k8s-living-rack/";
    open_and_check_clean(page, log, srv, route).await;
    scroll_into_view(page, "canvas[data-sim-canvas]").await;
    wait_poster_hidden(page, route, "[data-sim-poster]", Duration::from_secs(10)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-steps]",
        Duration::from_secs(10),
        parse_positive_f64,
    )
    .await;
    assert_canvas_non_blank(page, "canvas[data-sim-canvas]", route).await;

    // Pause rAF via bridge so stateHash comparisons across actions are exact
    let _ = eval_string(
        page,
        "(() => { window.__paimlSim.setManualStep(true); return 'ok'; })()",
        route,
    )
    .await;
    let h0 = eval_string(page, "window.__paimlSim.stateHash()", route).await;
    assert_eq!(h0.len(), 64, "{route}: expected 64-hex stateHash, got {h0}");

    // Trigger 3x Surge -> Rolling Update -> OOMKill Cascade and verify deterministic state changes
    click_element(page, route, "button[data-k8s-action=\"0\"]").await;
    let h1 = eval_string(page, "window.__paimlSim.stateHash()", route).await;
    assert_ne!(h1, h0, "{route}: 3x Surge must mutate stateHash");

    click_element(page, route, "button[data-k8s-action=\"1\"]").await;
    let h2 = eval_string(page, "window.__paimlSim.stateHash()", route).await;
    assert_ne!(h2, h1, "{route}: Rolling Update must mutate stateHash");

    click_element(page, route, "button[data-k8s-action=\"2\"]").await;
    let h3 = eval_string(page, "window.__paimlSim.stateHash()", route).await;
    assert_ne!(h3, h2, "{route}: OOMKill Cascade must mutate stateHash");
    wait_element_text(page, route, "[data-k8s-log]", Duration::from_secs(5), |t| {
        t.contains("OOMKill")
    })
    .await;

    capture_screenshot(page, route, "e2e_k8s_living_rack.png").await;

    // Determinism: two independent `stepTo(2.0)` calls must yield identical 64-hex stateHash
    let det_a = eval_string(
        page,
        "(() => { window.__paimlSim.stepTo(2.0); return window.__paimlSim.stateHash(); })()",
        route,
    )
    .await;
    let det_b = eval_string(
        page,
        "(() => { window.__paimlSim.stepTo(2.0); return window.__paimlSim.stateHash(); })()",
        route,
    )
    .await;
    assert_eq!(
        det_a, det_b,
        "{route}: stepTo(2.0) stateHash must be byte-exact deterministic"
    );

    assert_no_network_or_console_errors(log, srv, route);
    assert_mobile_390_clean(page, route).await;
    eprintln!(
        "[flagship-e2e] k8s-living-rack passed in {:.2}s (det_hash={}..)",
        t0.elapsed().as_secs_f64(),
        &det_a[..16]
    );
}

async fn verify_llm_gpu_theater(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    let t0 = Instant::now();
    let route = "/simulations/llm-gpu-theater/?model=qwen25-7b&quant=q4_k_m";
    open_and_check_clean(page, log, srv, route).await;
    scroll_into_view(page, "canvas[data-sim-canvas]").await;
    wait_poster_hidden(page, route, "[data-sim-poster]", Duration::from_secs(10)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-steps]",
        Duration::from_secs(10),
        parse_positive_f64,
    )
    .await;
    assert_canvas_non_blank(page, "canvas[data-sim-canvas]", route).await;

    // 1) Assert query params hydrated `qwen2.5-7b` + `q4_k_m`
    let model_val = eval_string(
        page,
        "document.querySelector('select[data-mlops-model]').value",
        route,
    )
    .await;
    let quant_val = eval_string(
        page,
        "document.querySelector('select[data-mlops-quant]').value",
        route,
    )
    .await;
    assert_eq!(model_val, "qwen2.5-7b", "{route}: model query hydration");
    assert_eq!(quant_val, "q4_k_m", "{route}: quant query hydration");

    capture_screenshot(page, route, "e2e_llm_gpu_theater.png").await;

    // 2) Paste custom HF config.json and trigger ingest
    let _ = eval_string(
        page,
        r#"(() => {
            const ta = document.querySelector('textarea[data-mlops-hf-json]');
            const det = ta.closest('details');
            if (det) det.open = true;
            ta.value = JSON.stringify({
                model_type: "mixtral",
                num_hidden_layers: 32,
                hidden_size: 4096,
                num_attention_heads: 32,
                num_key_value_heads: 8,
                intermediate_size: 14336,
                vocab_size: 32000,
                num_local_experts: 8,
                num_experts_per_tok: 2
            });
            return 'set';
        })()"#,
        route,
    )
    .await;
    click_element(page, route, "button[data-mlops-parse-hf]").await;
    wait_element_text(
        page,
        route,
        "[data-mlops-hf-status]",
        Duration::from_secs(5),
        |t| t.contains("Loaded HF Custom (mixtral 46.70B)"),
    )
    .await;

    // 3) Cycle through all 7 Export Run Pack artifacts and verify non-empty valid outputs
    for (kind, expected_marker) in [
        ("accelerate", "distributed_type"),
        ("trl", "SFTConfig"),
        ("vllm", "vllm serve"),
        ("entrenar", "[model]"),
        ("k8s", "kind: Job"),
        ("receipt", "FinOps"),
        ("classic", "optimism_bias"),
    ] {
        let out = eval_string(
            page,
            &format!(
                "(() => {{ const s = document.querySelector('select[data-mlops-export-kind]'); s.value = '{kind}'; s.dispatchEvent(new Event('change', {{ bubbles: true }})); return document.querySelector('[data-mlops-export-out]').innerText; }})()"
            ),
            route,
        )
        .await;
        assert!(
            !out.trim().is_empty() && out.contains(expected_marker),
            "{route}: export '{kind}' missing '{expected_marker}', got:\n{out}"
        );
    }

    assert_no_network_or_console_errors(log, srv, route);
    assert_mobile_390_clean(page, route).await;
    eprintln!(
        "[flagship-e2e] llm-gpu-theater passed in {:.2}s",
        t0.elapsed().as_secs_f64()
    );
}

fn extract_route_slug(crate_rel_path: &str) -> String {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let src = std::fs::read_to_string(repo_root.join(crate_rel_path))
        .unwrap_or_else(|e| panic!("read {crate_rel_path}: {e}"));
    let marker = "route_slug: \"";
    let start = src
        .find(marker)
        .unwrap_or_else(|| panic!("{crate_rel_path}: missing `route_slug` in flagship_lab_pack"))
        + marker.len();
    let end = src[start..]
        .find('"')
        .unwrap_or_else(|| panic!("{crate_rel_path}: unterminated route_slug"));
    src[start..start + end].to_string()
}

async fn http_get_status(url: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let rest = url
        .strip_prefix("http://")
        .unwrap_or_else(|| panic!("expected http:// url, got {url}"));
    let (host, path) = rest.split_once('/').unwrap_or((rest, ""));
    let mut stream = tokio::net::TcpStream::connect(host)
        .await
        .unwrap_or_else(|e| panic!("connect {host}: {e}"));
    let req = format!("GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n");
    stream
        .write_all(req.as_bytes())
        .await
        .expect("write HTTP request");
    let mut buf = [0u8; 64];
    let n = stream.read(&mut buf).await.expect("read HTTP status line");
    let head = String::from_utf8_lossy(&buf[..n]);
    head.split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .unwrap_or_else(|| panic!("malformed HTTP status line for {url}: {head:?}"))
}

async fn verify_coursera_lab_routes_resolve_live(srv: &StaticSiteServer, public: &std::path::Path) {
    let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    let labs_toml = std::fs::read_to_string(repo_root.join("site/content/simulations/labs.toml"))
        .expect("read site/content/simulations/labs.toml");
    for (crate_src, expected_slug) in [
        ("crates/webos-core/src/lib.rs", "glass-kernel-os"),
        ("crates/k8s-core/src/lib.rs", "k8s-living-rack"),
        ("crates/mlops-core/src/lib.rs", "llm-gpu-theater"),
    ] {
        let slug = extract_route_slug(crate_src);
        assert_eq!(
            slug, expected_slug,
            "{crate_src}: Coursera launch route_slug drifted from live catalog slug"
        );
        assert!(
            labs_toml.contains(&format!("slug = \"{slug}\"")),
            "labs.toml missing slug = \"{slug}\""
        );
        let built_index = public.join("simulations").join(&slug).join("index.html");
        assert!(
            built_index.is_file(),
            "Coursera launch target missing on built site: {}",
            built_index.display()
        );
        let url = srv.url(&format!("/simulations/{slug}/"));
        let status = http_get_status(&url).await;
        assert_eq!(
            status, 200,
            "Coursera launch URL {url} did not return HTTP 200 (got {status})"
        );
        eprintln!("[flagship-e2e] Coursera lab launch route /simulations/{slug}/ -> HTTP 200 OK");
    }
}

#[tokio::test]
async fn verifies_wave1b_flagship_simulations_in_real_chrome() {
    let public = public_dir();
    let srv = StaticSiteServer::start(public.clone()).await;
    verify_coursera_lab_routes_resolve_live(&srv, &public).await;

    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    set_viewport(&page, 1280, 900, false).await;

    verify_glass_kernel_os(&page, &log, &srv).await;
    verify_k8s_living_rack(&page, &log, &srv).await;
    verify_llm_gpu_theater(&page, &log, &srv).await;
}
