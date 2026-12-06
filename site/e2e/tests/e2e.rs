//! Headless Chrome E2E verification across core routes and WASM stages.

use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_non_blank, assert_no_network_or_console_errors, assert_zero_js_dir,
    click_element, open_and_check_clean, parse_positive_f64, scroll_into_view, wait_element_attr,
    wait_element_text, wait_poster_hidden, CdpErrorLog, HeadlessSession, StaticSiteServer,
};
use std::path::PathBuf;
use std::time::Duration;

fn public_dir() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public");
    assert!(
        p.join("index.html").is_file(),
        "site/public/index.html missing — run site-prerender first"
    );
    p
}

async fn verify_static_routes(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    for route in [
        "/",
        "/simulations/",
        "/solutions/",
        "/math/",
        "/cheatsheets/",
        "/models/",
        "/games/",
        "/cheatsheets/aprender-contracts/",
    ] {
        open_and_check_clean(page, log, srv, route).await;
        let h1 =
            wait_element_text(page, route, "h1", Duration::from_secs(5), |t| !t.is_empty()).await;
        assert!(!h1.is_empty(), "{route}: empty h1");
        let scripts = page
            .find_elements("script")
            .await
            .expect("query script tags");
        assert!(
            scripts.is_empty(),
            "{route}: unexpected scripts: {}",
            scripts.len()
        );
    }
}

struct StageCheck<'a> {
    route: &'a str,
    readout_sel: &'a str,
    canvas_sel: &'a str,
    poster_sel: &'a str,
    mounted_attr: Option<(&'a str, &'a str, &'a str)>,
}

async fn verify_stage_canvas<F>(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    spec: &StageCheck<'_>,
    pred: F,
) where
    F: Fn(&str) -> bool,
{
    open_and_check_clean(page, log, srv, spec.route).await;
    scroll_into_view(page, spec.canvas_sel).await;
    if let Some((sel, attr, val)) = spec.mounted_attr {
        wait_element_attr(page, spec.route, sel, attr, val, Duration::from_secs(10)).await;
    }
    wait_element_text(
        page,
        spec.route,
        spec.readout_sel,
        Duration::from_secs(10),
        pred,
    )
    .await;
    wait_poster_hidden(page, spec.route, spec.poster_sel, Duration::from_secs(10)).await;
    assert_canvas_non_blank(page, spec.canvas_sel, spec.route).await;
    assert_no_network_or_console_errors(log, srv, spec.route);
}

fn is_receipt_sha(s: &str) -> bool {
    s.strip_prefix("sha256:")
        .is_some_and(|hex| hex.len() == 64 && hex.bytes().all(|b| b.is_ascii_hexdigit()))
}

async fn verify_bashrs_stage(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer) {
    let route = "/solutions/bashrs-strict-ci-gate/";
    open_and_check_clean(page, log, srv, route).await;
    scroll_into_view(page, "[data-bashrs-playground]").await;
    wait_element_attr(
        page,
        route,
        "[data-bashrs-playground]",
        "data-bashrs-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-bashrs-status]",
        Duration::from_secs(10),
        |t| t.starts_with("FAIL:") || t.starts_with("PASS:"),
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-bashrs-output]",
        Duration::from_secs(10),
        |t| !t.is_empty() && !t.starts_with("Diagnostics appear"),
    )
    .await;
    let initial_receipt = wait_element_text(
        page,
        route,
        "[data-bashrs-receipt]",
        Duration::from_secs(10),
        is_receipt_sha,
    )
    .await;

    click_element(page, route, "button[data-bashrs-autofix]").await;
    wait_element_text(
        page,
        route,
        "[data-bashrs-status]",
        Duration::from_secs(10),
        |t| t.starts_with("PASS: 0 issues"),
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-bashrs-output]",
        Duration::from_secs(10),
        |t| t.starts_with("All checks passed:"),
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-bashrs-receipt]",
        Duration::from_secs(10),
        |t| is_receipt_sha(t) && t != initial_receipt,
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

#[tokio::test]
async fn verifies_static_indexes_and_live_wasm_canvases() {
    let public = public_dir();
    assert_zero_js_dir(&public);

    let srv = StaticSiteServer::start(public).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;

    verify_static_routes(&page, &log, &srv).await;

    verify_stage_canvas(
        &page,
        &log,
        &srv,
        &StageCheck {
            route: "/simulations/earth-sun-kepler/",
            readout_sel: "[data-sim-readout=\"sim-days\"]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: None,
        },
        parse_positive_f64,
    )
    .await;
    for (route, mounted_attr) in [
        ("/simulations/fluid-vortex-2d/", None),
        ("/math/aperiodic-monotile/", None),
        ("/math/e8-sphere-packing/", None),
        (
            "/games/pong/",
            Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        ),
        (
            "/games/battlezone-3d/",
            Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        ),
        (
            "/games/studio/",
            Some(("[data-sim-root]", "data-studio-mounted", "1")),
        ),
    ] {
        verify_stage_canvas(
            &page,
            &log,
            &srv,
            &StageCheck {
                route,
                readout_sel: "[data-sim-steps]",
                canvas_sel: "canvas[data-sim-canvas]",
                poster_sel: "[data-sim-poster]",
                mounted_attr,
            },
            parse_positive_f64,
        )
        .await;
    }

    verify_bashrs_stage(&page, &log, &srv).await;
    verify_stage_canvas(
        &page,
        &log,
        &srv,
        &StageCheck {
            route: "/models/ols-regression/",
            readout_sel: "[data-apr-status]",
            canvas_sel: "canvas[data-apr-model]",
            poster_sel: "[data-apr-poster]",
            mounted_attr: Some(("canvas[data-apr-model]", "data-apr-mounted", "1")),
        },
        |t| t == "APR1 SHA-256 verified",
    )
    .await;

    session.close().await;
}
