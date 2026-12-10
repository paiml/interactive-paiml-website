//! Headless Chrome E2E verification across core routes and WASM stages.

use chromiumoxide::cdp::browser_protocol::input::{DispatchKeyEventParams, DispatchKeyEventType};
use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_animates, assert_canvas_non_blank, assert_no_horizontal_overflow,
    assert_no_network_or_console_errors, assert_touch_pad_geometry, assert_zero_js_dir,
    click_element, navigate, open_and_check_clean, parse_positive_f64, replace_textarea_text,
    scroll_into_view, set_viewport, wait_element_attr, wait_element_text, wait_poster_hidden,
    CdpErrorLog, HeadlessSession, StaticSiteServer,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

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
        "/terminals/",
        "/maps/",
        "/finance/",
        "/notebooks/",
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
    verify_stage_canvas(
        &page,
        &log,
        &srv,
        &StageCheck {
            route: "/terminals/apr-sim-verify/",
            readout_sel: "[data-sim-readout]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("[data-sim-root]", "data-termsim-mounted", "1")),
        },
        |t| t.starts_with("frame=") && t.contains("state=PLAY"),
    )
    .await;

    verify_hour1_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour1_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour2_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour2_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour3_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour3_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour4_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour4_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour5_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour5_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour6_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour6_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour7_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour7_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour8_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour8_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour9_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour9_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour10_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour10_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour11_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour11_viewport(&page, &log, &srv, 375, 812, true).await;
    verify_hour12_viewport(&page, &log, &srv, 1440, 900, false).await;
    verify_hour12_viewport(&page, &log, &srv, 375, 812, true).await;

    session.close().await;
}

async fn ensure_apr_editor_open(page: &CdpPage, route: &str) {
    let details = page
        .find_element("details.apr-editor[data-apr-editor]")
        .await
        .unwrap_or_else(|e| panic!("{route}: missing details.apr-editor: {e}"));
    if details.attribute("open").await.ok().flatten().is_none() {
        click_element(page, route, "details.apr-editor[data-apr-editor] > summary").await;
        wait_element_attr(
            page,
            route,
            "details.apr-editor[data-apr-editor]",
            "open",
            "",
            Duration::from_secs(3),
        )
        .await;
    }
}

/// Click `button[data-apr-fix]` and wait until the invariant readout reports `OK:`.
///
/// The fix handler is idempotent (it projects the spec onto the verified manifold), so a
/// click that is lost under host load is re-issued every 2 s. The wait is on the readout
/// state, not on a fixed delay, and the 15 s deadline still fails the gate if the fix never
/// lands.
async fn click_fix_until_ok(page: &CdpPage, route: &str) {
    let start = Instant::now();
    let mut last_click = Instant::now();
    click_element(page, route, "button[data-apr-fix]").await;
    loop {
        let text = match page.find_element("[data-sim-invariant]").await {
            Ok(el) => el
                .inner_text()
                .await
                .ok()
                .flatten()
                .unwrap_or_default()
                .trim()
                .to_string(),
            Err(_) => String::from("<missing>"),
        };
        if text.starts_with("OK:") {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(15),
            "{route}: fix did not reach OK: after 15s (last seen: '{text}')"
        );
        if last_click.elapsed() >= Duration::from_secs(2) {
            click_element(page, route, "button[data-apr-fix]").await;
            last_click = Instant::now();
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn verify_apr_editor_roundtrip(
    page: &CdpPage,
    srv: &StaticSiteServer,
    route: &str,
    bad_spec: &str,
    expected_falsified_sub: &str,
    expected_projected_sub: &str,
    mounted_attr: (&str, &str, &str),
) {
    ensure_apr_editor_open(page, route).await;

    replace_textarea_text(page, route, "textarea[data-apr-spec]", bad_spec).await;
    let falsified = wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("FALSIFIED:"),
    )
    .await;
    assert!(
        falsified.contains(expected_falsified_sub),
        "{route}: unexpected FALSIFIED telemetry '{falsified}'"
    );

    let url = page.url().await.ok().flatten().unwrap_or_default();
    assert!(
        url.contains("#p="),
        "{route}: URL hash did not update to #p=..., got '{url}'"
    );
    click_fix_until_ok(page, route).await;

    let projected_spec = page
        .find_element("textarea[data-apr-spec]")
        .await
        .unwrap_or_else(|e| panic!("{route}: missing textarea after fix: {e}"))
        .property("value")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToString::to_string))
        .unwrap_or_default();
    assert!(
        projected_spec.contains(expected_projected_sub),
        "{route}: projected spec '{projected_spec}' missing '{expected_projected_sub}'"
    );

    let share_val = page
        .find_element("input[data-apr-share-url]")
        .await
        .unwrap_or_else(|e| panic!("{route}: missing input[data-apr-share-url]: {e}"))
        .property("value")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToString::to_string))
        .unwrap_or_default();
    assert!(
        share_val.contains("#p="),
        "{route}: share URL input missing #p=..., got '{share_val}'"
    );

    // Regression: navigating fresh to projected #p= share URL restores spec and OK: manifold state.
    let (_hash_part, share_hash) = share_val
        .split_once('#')
        .expect("share_val must contain #p=");
    let share_route = format!("{route}#{share_hash}");
    navigate(page, "about:blank")
        .await
        .expect("clear page state");
    navigate(page, &srv.url(&share_route))
        .await
        .unwrap_or_else(|e| panic!("navigate share URL {share_route}: {e}"));
    wait_element_attr(
        page,
        &share_route,
        mounted_attr.0,
        mounted_attr.1,
        mounted_attr.2,
        Duration::from_secs(10),
    )
    .await;
    wait_element_text(
        page,
        &share_route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK:"),
    )
    .await;
    let reloaded_spec = page
        .find_element("textarea[data-apr-spec]")
        .await
        .expect("reloaded textarea")
        .property("value")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToString::to_string))
        .unwrap_or_default();
    assert_eq!(
        reloaded_spec.trim(),
        projected_spec.trim(),
        "{share_route}: shared #p= spec did not match projected spec"
    );

    // Regression: invalid spec followed by Reset clears FALSIFIED: parse error and restores OK:.
    ensure_apr_editor_open(page, &share_route).await;
    replace_textarea_text(page, route, "textarea[data-apr-spec]", "not_a_kv").await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("FALSIFIED:"),
    )
    .await;
    click_element(page, route, "button[data-sim-reset]").await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK:"),
    )
    .await;
}

async fn wait_fullscreen_class(page: &CdpPage, route: &str, expected_active: bool) {
    let start = Instant::now();
    loop {
        if let Ok(root) = page.find_element("[data-sim-root]").await {
            let cls = root
                .attribute("class")
                .await
                .ok()
                .flatten()
                .unwrap_or_default();
            let has_fs = cls.split_whitespace().any(|c| c == "is-fullscreen");
            if has_fs == expected_active {
                return;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "{route}: timed out waiting for .is-fullscreen={expected_active}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn verify_fullscreen_toggle(page: &CdpPage, route: &str) {
    click_element(page, route, "button[data-sim-fullscreen]").await;
    wait_element_attr(
        page,
        route,
        "button[data-sim-fullscreen]",
        "aria-pressed",
        "true",
        Duration::from_secs(3),
    )
    .await;
    wait_fullscreen_class(page, route, true).await;

    let root = page
        .find_element("[data-sim-root]")
        .await
        .expect("find [data-sim-root]");
    root.press_key("Escape")
        .await
        .unwrap_or_else(|e| panic!("{route}: Escape from fullscreen: {e}"));
    wait_element_attr(
        page,
        route,
        "button[data-sim-fullscreen]",
        "aria-pressed",
        "false",
        Duration::from_secs(3),
    )
    .await;
    wait_fullscreen_class(page, route, false).await;
}

async fn verify_hour1_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;

    // 1. Arcade Pack 01: Frogger Crossing
    let frogger_route = "/games/frogger-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route: frogger_route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        frogger_route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK:"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, frogger_route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", frogger_route).await;
    assert_touch_pad_geometry(page, width as f64, frogger_route).await;
    click_element(page, frogger_route, "[data-touch-key=\"ArrowUp\"]").await;
    wait_element_text(
        page,
        frogger_route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    verify_fullscreen_toggle(page, frogger_route).await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        frogger_route,
        "lane_speed=3.42\nmin_safe_gap=1.00\nhop_cooldown=0.31\nlives=3",
        "safe",
        "min_safe_gap=2.07",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, frogger_route);

    // 2. Sim Pack 01: Coupled Oscillators (no [data-touch-pad] rendered)
    let osc_route = "/simulations/coupled-oscillators-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route: osc_route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        osc_route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK:"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, osc_route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{osc_route}: math/ODE simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", osc_route).await;
    verify_fullscreen_toggle(page, osc_route).await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        osc_route,
        "k=8.000\nkc=0.500\nm=1.000\nc=0.500\ne0=5.000",
        "c=",
        "e0=5.000",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, osc_route);
}

async fn verify_pac_maze_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/pac-maze-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    let canvas = page
        .find_element("canvas[data-sim-canvas]")
        .await
        .expect("find pac-maze canvas");
    assert_eq!(
        canvas
            .attribute("data-apr-url")
            .await
            .ok()
            .flatten()
            .as_deref(),
        Some("/games-apr/pac-maze-ghost.apr"),
        "{route}: missing/wrong data-apr-url"
    );
    let sha_attr = canvas
        .attribute("data-apr-sha256")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    assert_eq!(
        sha_attr, "5a0e18c4d3388ddc754096d2f5b357cf1400451113f4185f4f6182121e34b651",
        "{route}: unexpected data-apr-sha256"
    );
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: apr1=ok"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"ArrowRight\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Fix .apr Policy & Contract",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "policy_w0=99.00\npolicy_bias=0.25\nastar_weight=1.00\nghost_speed=4.20\nlives=3",
        "PolicyMlp w[0]=99.00",
        "policy_w0=6.00",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_game_of_life_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/game-of-life-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: B3/S23"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: cellular automaton simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("R-Pentomino"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "born_mask=1024\nsurvive_mask=12\ntick_hz=12\ngrid_w=48\ngrid_h=28",
        "born_mask",
        "born_mask=8",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour2_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_pac_maze_stage(page, log, srv, width).await;
    verify_game_of_life_stage(page, log, srv, width).await;
}

async fn verify_missile_command_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/missile-command-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: R_blast="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "blast_radius=120.00\ninterceptor_speed=140.00\nenemy_speed=90.00\nwave_missiles=10",
        "blast_radius",
        "blast_radius=64.00",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    // Regression: sustained AI play across multiple wave spawns with max blast_radius=64.00 never self-falsifies.
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: R_blast="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_mdp_value_iter_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/mdp-value-iteration/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: gamma=0.900 < 1"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: MDP simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Cliff Walk"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "gamma=1.050\nslip_prob=0.200\nstep_cost=-0.040\ngoal_reward=1.000\nsweeps_hz=6",
        "gamma=1.050",
        "gamma=0.990",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour3_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_missile_command_stage(page, log, srv, width).await;
    verify_mdp_value_iter_stage(page, log, srv, width).await;
}

async fn verify_centipede_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/centipede-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: chains="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "centipede_speed=32.00\nlink_stride=3\nmushroom_count=24\nbolt_speed=22.00\nlives=3",
        "centipede_speed",
        "link_stride=1",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: chains="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_cartpole_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/pid-inverted-pendulum/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    let canvas = page
        .find_element("canvas[data-sim-canvas]")
        .await
        .expect("find cartpole canvas");
    assert_eq!(
        canvas
            .attribute("data-apr-url")
            .await
            .ok()
            .flatten()
            .as_deref(),
        Some("/games-apr/cartpole-policy.apr"),
        "{route}: missing/wrong data-apr-url"
    );
    let sha_attr = canvas
        .attribute("data-apr-sha256")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    assert_eq!(
        sha_attr, "440c1c2940e12ec1478aa1e7afb202377b371ddc7d51a4a2cd4dec07c444677d",
        "{route}: unexpected data-apr-sha256"
    );
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: apr1=ok"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: Cart-Pole simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("APR1 PolicyMlp"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Fix .apr Policy & Contract",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "kp=-5.00\nki=2.50\nkd=0.00\npolicy_w0=99.00\npolicy_bias=0.00",
        "PolicyMlp w[0]=99.00",
        "policy_w0=6.00",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: apr1=ok"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour4_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_centipede_stage(page, log, srv, width).await;
    verify_cartpole_stage(page, log, srv, width).await;
}

async fn verify_flappy_physics_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/flappy-physics-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: gap="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "gravity=-980.00\nflap_impulse=340.00\npipe_gap=16.00\npipe_speed=155.00\nlives=3",
        "gravity=-980.00",
        "pipe_gap=64.00",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: gap="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_wave_2d_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/wave-equation-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: cfl="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: 2D wave PDE simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Double-Slit"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "c=24.000\ndt=0.0800\ndx=1.000\ndamping=0.005\nmax_energy=40.000",
        "0.7071",
        "dt=0.0291",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: cfl="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour5_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_flappy_physics_stage(page, log, srv, width).await;
    verify_wave_2d_stage(page, log, srv, width).await;
}

async fn verify_galaga_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/galaga-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: dive_y<="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "dive_speed=135.00\ndive_span=240.00\ndive_max_y=390.00\nshot_cap=12\nlives=3",
        "dive_span",
        "dive_max_y=316.00",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: dive_y<="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_reaction_diffusion_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/reaction-diffusion-gs/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: F="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: Gray-Scott PDE simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Mitosis Spots"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "f=0.1600\nk=0.0950\ndu=0.4500\ndv=0.2500\ndt=1.500",
        "f=0.1600",
        "f=0.0900",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: F="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour6_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_galaga_stage(page, log, srv, width).await;
    verify_reaction_diffusion_stage(page, log, srv, width).await;
}

async fn verify_grid_2048_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/grid-2048/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: sum="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "spawn_base=3\nmerge_ratio=3\nfour_prob=0.10\ntarget_tile=2048\nai_hz=6.00",
        "spawn_base=3",
        "merge_ratio=2",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: sum="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_brachistochrone_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/brachistochrone-lab/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: T_cyc="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: Brachistochrone simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Deep Tautochrone"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    for spec in [
        "gravity=9.810\nspan_x=5.000\ndrop_y=2.500\ncurvature=1.050\nfriction=0.000",
        "gravity=15.000\nspan_x=6.000\ndrop_y=3.000\ncurvature=0.950\nfriction=0.000",
    ] {
        replace_textarea_text(page, route, "textarea[data-apr-spec]", spec).await;
        tokio::time::sleep(Duration::from_millis(250)).await;
        wait_element_text(
            page,
            route,
            "[data-sim-invariant]",
            Duration::from_secs(3),
            |t| t.starts_with("OK: T_cyc="),
        )
        .await;
    }
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "gravity=9.810\nspan_x=5.000\ndrop_y=2.500\ncurvature=0.200\nfriction=-0.200",
        "invalid curvature=0.200",
        "friction=0.000",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: T_cyc="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour7_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_grid_2048_stage(page, log, srv, width).await;
    verify_brachistochrone_stage(page, log, srv, width).await;
}

async fn verify_minesweeper_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/minesweeper-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: mines="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"ArrowRight\"]").await;
    click_element(page, route, "canvas[data-sim-canvas]").await;
    click_element(page, route, "[data-touch-key=\"f\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "cols=12\nrows=9\nmine_count=99\nclue_offset=1\nai_hz=5.00",
        "mine_count=99",
        "clue_offset=0",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: mines="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_mandelbrot_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/mandelbrot-zoom/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: |z|>2.000"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: Mandelbrot simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Julia"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "escape_radius=6.000\ncenter_x=-0.745\ncenter_y=0.130\nzoom=4.000\nmax_iter=96",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: |z|>2.000"),
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "escape_radius=1.200\ncenter_x=-0.550\ncenter_y=0.000\nzoom=1.000\nmax_iter=64",
        "escape_radius=1.200",
        "escape_radius=2.000",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: |z|>2.000"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour8_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_minesweeper_stage(page, log, srv, width).await;
    verify_mandelbrot_stage(page, log, srv, width).await;
}

async fn verify_tower_defense_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/tower-defense-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: path="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    let m_before = page
        .find_element("[data-sim-metric]")
        .await
        .expect("td initial metric")
        .inner_text()
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    click_element(page, route, "[data-touch-key=\"ArrowRight\"]").await;
    click_element(page, route, "canvas[data-sim-canvas]").await;
    click_element(page, route, "[data-touch-key=\"u\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    click_element(page, route, "[data-touch-key=\"ArrowLeft\"]").await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "[data-sim-metric]",
        Duration::from_secs(3),
        |t| t.contains("GOLD") && t != m_before,
    )
    .await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("AI"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "tower_dps=14.00\nmax_dps_budget=96.00\ntower_cost=25\nblock_exit=0\nai_hz=4.00",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: path=") && t.contains("/96.00"),
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "tower_dps=45.00\nmax_dps_budget=72.00\ntower_cost=25\nblock_exit=0\nai_hz=4.00",
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("FALSIFIED: total_dps="),
    )
    .await;
    click_element(page, route, "button[data-apr-fix]").await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: path="),
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "tower_dps=12.00\nmax_dps_budget=72.00\ntower_cost=25\nblock_exit=1\nai_hz=4.00",
        "disconnected",
        "block_exit=0",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: path="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_astar_dijkstra_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/astar-dijkstra-lab/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: w="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: A* vs Dijkstra simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Concave"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "w=0.500\nstep_cost=1.000\nmud_cost=4.000\nsteps_hz=18.000\nmax_expansions=200",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: w=0.500"),
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "w=1.000\nstep_cost=1.000\nmud_cost=4.000\nsteps_hz=18.000\nmax_expansions=64",
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("FALSIFIED:"),
    )
    .await;
    click_element(page, route, "button[data-apr-fix]").await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: w="),
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "w=2.500\nstep_cost=1.000\nmud_cost=4.000\nsteps_hz=18.000\nmax_expansions=200",
        "suboptimal cost",
        "w=1.000",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: w="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour9_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_tower_defense_stage(page, log, srv, width).await;
    verify_astar_dijkstra_stage(page, log, srv, width).await;
}

async fn verify_pinball_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/pinball-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: e=0.90<=1.00"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    click_element(page, route, "[data-touch-key=\"ArrowLeft\"]").await;
    click_element(page, route, "[data-touch-key=\"ArrowRight\"]").await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("AI"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "restitution=0.80\ngravity=420.00\nbumper_radius=18.00\nmax_ball_speed=520.00\nflipper_omega=16.00",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: e=0.80<=1.00"),
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "restitution=1.25\ngravity=420.00\nbumper_radius=18.00\nmax_ball_speed=520.00\nflipper_omega=16.00",
        "restitution e=1.25",
        "restitution=1.00",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: e="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_spatial_seir_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/epidemic-seir-spatial/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: S+E+I+R=1.000"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: Spatial SEIR simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Twin-Hub"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "beta=0.600\nsigma=0.300\ngamma=0.150\ndiff=0.160\ndt=0.250",
    )
    .await;
    tokio::time::sleep(Duration::from_millis(250)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: S+E+I+R=1.000"),
    )
    .await;
    replace_textarea_text(
        page,
        route,
        "textarea[data-apr-spec]",
        "beta=0.720\nsigma=0.320\ngamma=0.140\ndiff=0.900\ndt=0.450",
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("FALSIFIED: non-conservative diffusion"),
    )
    .await;
    click_element(page, route, "button[data-apr-fix]").await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: S+E+I+R=1.000"),
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "beta=-0.200\nsigma=0.320\ngamma=0.140\ndiff=0.800\ndt=0.450",
        "beta=-0.200",
        "beta=0.000",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: S+E+I+R=1.000"),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_heat_runner_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/heat-field-runner-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: 4k=0.80<=1.00") && t.contains("APR1=OK"),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    click_element(page, route, "[data-touch-key=\"ArrowLeft\"]").await;
    click_element(page, route, "[data-touch-key=\"Space\"]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Human"),
    )
    .await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("AI"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Fix .apr Policy & Contract",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "diffusion=0.40\ncooling=0.03\nburn=0.60\nsource_heat=0.10",
        "4k=1.60 > 1.00",
        "diffusion=0.25",
        ("canvas[data-sim-canvas]", "data-games-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(650)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: 4k="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour10_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_pinball_stage(page, log, srv, width).await;
    verify_spatial_seir_stage(page, log, srv, width).await;
    verify_heat_runner_stage(page, log, srv, width).await;
}

async fn verify_heat_equation_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/heat-equation-2d/";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with("OK: 4r="),
    )
    .await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: 2D Heat Plate simulation must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    click_element(page, route, "button[data-sim-scenario]").await;
    wait_element_text(
        page,
        route,
        "button[data-sim-scenario]",
        Duration::from_secs(3),
        |t| t.contains("Split Dipole"),
    )
    .await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_element_text(
        page,
        route,
        "button[data-apr-fix]",
        Duration::from_secs(3),
        |t| t.trim() == "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "alpha=0.900\ndt=0.500\ndx=1.000\nt_min=0.000\nt_max=100.000",
        "FTCS unstable",
        "alpha=0.500",
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(3),
        |t| t.starts_with("OK: 4r="),
    )
    .await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour11_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_heat_equation_stage(page, log, srv, width).await;
}

async fn wait_text_contains(page: &CdpPage, route: &str, sel: &str, want: &str) {
    wait_element_text(page, route, sel, Duration::from_secs(5), |t| {
        t.contains(want)
    })
    .await;
}

/// Click pause then resume and check the button's label follows.
async fn verify_pause_button(page: &CdpPage, route: &str) {
    for want in ["Play", "Pause"] {
        click_element(page, route, "button[data-sim-toggle]").await;
        wait_text_contains(page, route, "button[data-sim-toggle]", want).await;
    }
}

async fn verify_raymarch_sdf_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/simulations/raymarch-sdf-3d/";
    let mounted = ("canvas[data-sim-canvas]", "data-sim-mounted", "1");
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(mounted),
        },
        parse_positive_f64,
    )
    .await;
    wait_text_contains(page, route, "[data-sim-invariant]", "OK: step=").await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    let touch_pads = page
        .find_elements("[data-touch-pad]")
        .await
        .expect("query touch-pad on sim");
    assert!(
        touch_pads.is_empty(),
        "{route}: SDF raymarcher must not render [data-touch-pad]"
    );
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    verify_pause_button(page, route).await;
    for label in ["Ring & Cube", "Carved Block", "Blended Orbs"] {
        click_element(page, route, "button[data-sim-scenario]").await;
        wait_text_contains(page, route, "button[data-sim-scenario]", label).await;
        wait_text_contains(page, route, "[data-sim-invariant]", "OK: step=").await;
    }
    click_element(page, route, "button[data-sim-reset]").await;
    verify_fullscreen_toggle(page, route).await;
    ensure_apr_editor_open(page, route).await;
    wait_text_contains(
        page,
        route,
        "button[data-apr-fix]",
        "Project to Verified Manifold",
    )
    .await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        "step_mult=1.600\nradius=0.900\nblend=0.400\nspin=0.600",
        "Lipschitz step unsafe",
        "step_mult=1.000",
        mounted,
    )
    .await;
    wait_text_contains(page, route, "[data-sim-invariant]", "OK: step=").await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn send_key(page: &CdpPage, kind: DispatchKeyEventType, key: &str, code: &str) {
    let event = DispatchKeyEventParams::builder()
        .r#type(kind)
        .key(key)
        .code(code)
        .build()
        .expect("build key event");
    page.execute(event).await.expect("dispatch key event");
}

async fn tap_key(page: &CdpPage, key: &str, code: &str) {
    send_key(page, DispatchKeyEventType::RawKeyDown, key, code).await;
    send_key(page, DispatchKeyEventType::KeyUp, key, code).await;
}

/// The number after `name` (such as `x=`) in a metric readout, or 0.
fn metric_value(text: &str, name: &str) -> f64 {
    text.split_whitespace()
        .find_map(|word| word.strip_prefix(name)?.parse().ok())
        .unwrap_or(0.0)
}

/// Restart the run and hold one steering key until the probe has moved that way.
async fn verify_steering_key(page: &CdpPage, route: &str, key: &str, axis: &str, sign: f64) {
    let code = match key.len() {
        1 => format!("Key{}", key.to_uppercase()),
        _ => key.to_string(),
    };
    tap_key(page, "r", "KeyR").await;
    send_key(page, DispatchKeyEventType::RawKeyDown, key, &code).await;
    wait_element_text(
        page,
        route,
        "[data-sim-metric]",
        Duration::from_secs(5),
        |t| metric_value(t, axis) * sign > 0.8,
    )
    .await;
    send_key(page, DispatchKeyEventType::KeyUp, key, &code).await;
}

async fn wait_canvas_unfocused(page: &CdpPage, route: &str) {
    let start = Instant::now();
    while page
        .find_elements("canvas[data-sim-canvas]:focus")
        .await
        .is_ok_and(|found| !found.is_empty())
    {
        assert!(
            start.elapsed() < Duration::from_secs(3),
            "{route}: Escape must release canvas focus"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// Every key the page lists: arrows, WASD, Space, P, M and Escape (R restarts each check).
async fn verify_tunnel_runner_keys(page: &CdpPage, route: &str) {
    let mode = "button[data-sim-scenario]";
    click_element(page, route, "canvas[data-sim-canvas]").await;
    for (key, axis, sign) in [
        ("ArrowRight", "x=", 1.0),
        ("ArrowLeft", "x=", -1.0),
        ("ArrowUp", "y=", 1.0),
        ("ArrowDown", "y=", -1.0),
        ("d", "x=", 1.0),
        ("a", "x=", -1.0),
        ("w", "y=", 1.0),
        ("s", "y=", -1.0),
    ] {
        verify_steering_key(page, route, key, axis, sign).await;
    }
    wait_text_contains(page, route, mode, "Human").await;
    for bound in ["<= 2.70", "<= 2.40"] {
        tap_key(page, " ", "Space").await;
        wait_text_contains(page, route, "[data-sim-invariant]", bound).await;
    }
    for want in ["Play", "Pause"] {
        tap_key(page, "p", "KeyP").await;
        wait_text_contains(page, route, "button[data-sim-toggle]", want).await;
    }
    tap_key(page, "m", "KeyM").await;
    wait_text_contains(page, route, mode, "AI Attract").await;
    tap_key(page, "Escape", "Escape").await;
    wait_canvas_unfocused(page, route).await;
}

async fn verify_tunnel_runner_stage(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
) {
    let route = "/games/tunnel-runner-3d/";
    let mode = "button[data-sim-scenario]";
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    wait_text_contains(page, route, "[data-sim-invariant]", "OK: |x|").await;
    assert_no_horizontal_overflow(page, width as f64, route).await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_touch_pad_geometry(page, width as f64, route).await;
    for key in ["ArrowLeft", "ArrowRight", "ArrowUp", "ArrowDown", "Space"] {
        wait_text_contains(page, route, mode, "AI Attract").await;
        click_element(page, route, &format!("[data-touch-key=\"{key}\"]")).await;
        wait_text_contains(page, route, mode, "Human").await;
        click_element(page, route, mode).await;
    }
    verify_pause_button(page, route).await;
    click_element(page, route, "button[data-sim-reset]").await;
    wait_text_contains(page, route, "[data-sim-metric]", "bulkhead=0/24").await;
    verify_tunnel_runner_keys(page, route).await;
    verify_fullscreen_toggle(page, route).await;
    wait_text_contains(page, route, "[data-sim-invariant]", "OK: |x|").await;
    assert_no_network_or_console_errors(log, srv, route);
}

async fn verify_hour12_viewport(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    width: i64,
    height: i64,
    mobile: bool,
) {
    set_viewport(page, width, height, mobile).await;
    verify_raymarch_sdf_stage(page, log, srv, width).await;
    verify_tunnel_runner_stage(page, log, srv, width).await;
}

async fn assert_hydrated_controls_have_explicit_labels(page: &CdpPage, route: &str) {
    let missing: Vec<String> = page
        .evaluate(
            r#"(() => {
                const labels = new Set(
                    Array.from(document.querySelectorAll('label[for]'))
                        .map((l) => l.getAttribute('for'))
                        .filter(Boolean)
                );
                const bad = [];
                for (const el of document.querySelectorAll('input:not([type="hidden"]), select, textarea')) {
                    const id = el.getAttribute('id') || '';
                    if (!id || !labels.has(id)) {
                        bad.push(`${el.tagName.toLowerCase()}[id="${id}"][aria-label="${el.getAttribute('aria-label') || ''}"]`);
                    }
                }
                return bad;
            })()"#,
        )
        .await
        .unwrap_or_else(|e| panic!("{route}: evaluate label check failed: {e}"))
        .into_value()
        .unwrap_or_else(|e| panic!("{route}: parse label check result failed: {e}"));
    assert!(
        missing.is_empty(),
        "{route}: post-WASM-hydration form controls missing explicit id + <label for>: {missing:?}"
    );
}

async fn assert_zero_csp_violations(page: &CdpPage, route: &str) {
    let violations: Vec<String> = page
        .evaluate("window.__qa120CspViolations || []")
        .await
        .unwrap_or_else(|e| panic!("{route}: read CSP violations failed: {e}"))
        .into_value()
        .unwrap_or_else(|e| panic!("{route}: parse CSP violations failed: {e}"));
    assert!(
        violations.is_empty(),
        "{route}: detected Content-Security-Policy violation(s): {violations:?}"
    );
}

async fn install_csp_listener(page: &CdpPage) {
    page.evaluate_on_new_document(
        "window.__qa120CspViolations = []; document.addEventListener('securitypolicyviolation', (e) => window.__qa120CspViolations.push(`${e.violatedDirective}: ${e.blockedURI || 'inline'}`));",
    )
    .await
    .expect("install CSP violation listener");
}

#[tokio::test]
async fn verifies_qa120_focus_labels_falsify_and_maps_zoom() {
    let public = public_dir();
    let srv = StaticSiteServer::start(public).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    install_csp_listener(&page).await;
    set_viewport(&page, 1440, 900, false).await;

    // 1. QA-069: /games/dracula-boss-3d/ canvas tabindex="0" & 0px scroll on Space + ArrowDown
    let drac_route = "/games/dracula-boss-3d/";
    verify_stage_canvas(
        &page,
        &log,
        &srv,
        &StageCheck {
            route: drac_route,
            readout_sel: "[data-sim-steps]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-games-mounted", "1")),
        },
        parse_positive_f64,
    )
    .await;
    let drac_canvas = page
        .find_element("canvas[data-sim-canvas]")
        .await
        .expect("find dracula canvas");
    assert_eq!(
        drac_canvas
            .attribute("tabindex")
            .await
            .ok()
            .flatten()
            .as_deref(),
        Some("0"),
        "{drac_route}: interactive 3D game canvas must have tabindex=\"0\""
    );
    page.evaluate("document.querySelector('canvas[data-sim-canvas]').focus()")
        .await
        .expect("focus dracula canvas");
    let before_y: f64 = page
        .evaluate("window.scrollY")
        .await
        .expect("read scrollY before")
        .into_value()
        .expect("parse scrollY before");
    drac_canvas
        .press_key(" ")
        .await
        .expect("press Space on dracula canvas");
    for _ in 0..3 {
        drac_canvas
            .press_key("ArrowDown")
            .await
            .expect("press ArrowDown on dracula canvas");
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let after_y: f64 = page
        .evaluate("window.scrollY")
        .await
        .expect("read scrollY after")
        .into_value()
        .expect("parse scrollY after");
    assert!(
        (after_y - before_y).abs() <= 0.5,
        "{drac_route}: focused canvas Space + ArrowDown scrolled window from {before_y} to {after_y}"
    );
    assert_zero_csp_violations(&page, drac_route).await;
    assert_no_network_or_console_errors(&log, &srv, drac_route);

    // 2. QA-057 & QA-101: F13 & F14 Falsify + Repair + explicit id & <label for>
    for fin_route in [
        "/finance/markowitz-efficient-frontier/",
        "/finance/mortgage-amortization-refinance/",
    ] {
        verify_stage_canvas(
            &page,
            &log,
            &srv,
            &StageCheck {
                route: fin_route,
                readout_sel: "[data-sim-invariant]",
                canvas_sel: "canvas[data-sim-canvas]",
                poster_sel: "[data-sim-poster]",
                mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
            },
            |t| t.starts_with("OK:"),
        )
        .await;
        assert_hydrated_controls_have_explicit_labels(&page, fin_route).await;
        ensure_apr_editor_open(&page, fin_route).await;
        click_element(&page, fin_route, "button[data-sim-falsify]").await;
        wait_element_text(
            &page,
            fin_route,
            "[data-sim-invariant]",
            Duration::from_secs(5),
            |t| t.starts_with("FALSIFIED:"),
        )
        .await;
        click_element(&page, fin_route, "button[data-apr-fix]").await;
        wait_element_text(
            &page,
            fin_route,
            "[data-sim-invariant]",
            Duration::from_secs(5),
            |t| t.starts_with("OK:"),
        )
        .await;
        assert_zero_csp_violations(&page, fin_route).await;
        assert_no_network_or_console_errors(&log, &srv, fin_route);
    }

    // 3. QA-101: Post-WASM-hydration id + <label for> on F07, Ridge Model, and N01 Notebook
    for (route, mounted_sel, attr) in [
        (
            "/finance/taylor-rule-fed-funds/",
            "canvas[data-sim-canvas]",
            "data-sim-mounted",
        ),
        (
            "/models/ridge-regression/",
            "canvas[data-apr-model]",
            "data-apr-mounted",
        ),
    ] {
        open_and_check_clean(&page, &log, &srv, route).await;
        scroll_into_view(&page, mounted_sel).await;
        wait_element_attr(
            &page,
            route,
            mounted_sel,
            attr,
            "1",
            Duration::from_secs(10),
        )
        .await;
        assert_hydrated_controls_have_explicit_labels(&page, route).await;
        assert_zero_csp_violations(&page, route).await;
        assert_no_network_or_console_errors(&log, &srv, route);
    }
    let nb_route = "/notebooks/anscombe-simpson-paradox/";
    open_and_check_clean(&page, &log, &srv, nb_route).await;
    scroll_into_view(&page, "[data-notebook-stage]").await;
    wait_element_text(
        &page,
        nb_route,
        "[data-nb-assertion]",
        Duration::from_secs(10),
        |t| t.starts_with("OK:"),
    )
    .await;
    assert_hydrated_controls_have_explicit_labels(&page, nb_route).await;
    assert_zero_csp_violations(&page, nb_route).await;
    assert_no_network_or_console_errors(&log, &srv, nb_route);

    // 4. QA-081: /maps/us-economic-atlas/ live zoom/pan stats + zoom buttons
    let maps_route = "/maps/us-economic-atlas/";
    open_and_check_clean(&page, &log, &srv, maps_route).await;
    scroll_into_view(&page, "[data-maps-atlas] canvas").await;
    let init_stats = wait_element_text(
        &page,
        maps_route,
        "[data-maps-stats]",
        Duration::from_secs(10),
        |t| t.contains("zoom=1.00x"),
    )
    .await;
    click_element(&page, maps_route, "button[data-maps-zoom-in]").await;
    let zoomed_in_stats = wait_element_text(
        &page,
        maps_route,
        "[data-maps-stats]",
        Duration::from_secs(5),
        |t| t != init_stats && t.contains("zoom=") && !t.contains("zoom=1.00x"),
    )
    .await;
    click_element(&page, maps_route, "button[data-maps-zoom-out]").await;
    wait_element_text(
        &page,
        maps_route,
        "[data-maps-stats]",
        Duration::from_secs(5),
        |t| t != zoomed_in_stats && t.contains("zoom="),
    )
    .await;
    click_element(&page, maps_route, "button[data-maps-reset]").await;
    wait_element_text(
        &page,
        maps_route,
        "[data-maps-stats]",
        Duration::from_secs(5),
        |t| t.contains("zoom=1.00x"),
    )
    .await;
    assert_zero_csp_violations(&page, maps_route).await;
    assert_no_network_or_console_errors(&log, &srv, maps_route);

    // 5. VIDEO-EXPORT-002: Live click of [data-mp4-export-trigger] must have zero ReferenceError,
    // show <progress data-mp4-progress> + [data-mp4-cancel], and cancel/finish cleanly without error.
    let mp4_route = "/simulations/wave-equation-2d/";
    open_and_check_clean(&page, &log, &srv, mp4_route).await;
    scroll_into_view(&page, "canvas[data-sim-canvas]").await;
    wait_element_attr(
        &page,
        mp4_route,
        "canvas[data-sim-canvas]",
        "data-sim-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    click_element(&page, mp4_route, "[data-mp4-export-trigger]").await;
    let mp4_status = wait_element_text(
        &page,
        mp4_route,
        "output[data-mp4-output]",
        Duration::from_secs(8),
        |t| t != "1080p 30fps ready" && !t.is_empty(),
    )
    .await;
    assert!(
        !mp4_status.starts_with("Export failed:"),
        "{mp4_route}: MP4 export failed unexpectedly: {mp4_status}"
    );
    if !mp4_status.starts_with("Saved ") {
        click_element(&page, mp4_route, "[data-mp4-cancel]").await;
        wait_element_text(
            &page,
            mp4_route,
            "output[data-mp4-output]",
            Duration::from_secs(5),
            |t| t == "Export cancelled",
        )
        .await;
    }
    assert_zero_csp_violations(&page, mp4_route).await;
    assert_no_network_or_console_errors(&log, &srv, mp4_route);

    session.close().await;
}

/// One simulation of finance-pack-08 to -11: its sliders and an out-of-contract spec with its expected outcome.
struct RiskSim {
    route: &'static str,
    id: &'static str,
    keys: &'static [&'static str],
    bad_spec: &'static str,
    bad_text: &'static str,
    fixed_text: &'static str,
}

const RISK_SIMS: [RiskSim; 12] = [
    RiskSim {
        route: "/finance/sequence-of-returns-risk/",
        id: "f15",
        keys: &["withdraw_pct", "mean_pct", "spread_pct", "years"],
        bad_spec: "withdraw_pct=4.0000\nmean_pct=5.0000\nspread_pct=35.0000\nyears=30",
        bad_text: "spread_pct must be",
        fixed_text: "spread_pct=20.0000",
    },
    RiskSim {
        route: "/finance/kelly-criterion-log-growth/",
        id: "f16",
        keys: &["win_prob_pct", "gain_pct", "loss_pct", "kelly_mult"],
        bad_spec: "win_prob_pct=55.0000\ngain_pct=100.0000\nloss_pct=100.0000\nkelly_mult=5.0000",
        bad_text: "kelly_mult must be",
        fixed_text: "kelly_mult=3.0000",
    },
    RiskSim {
        route: "/finance/corporate-credit-spreads-baa/",
        id: "f17",
        keys: &["aaa_bp", "baa_bp", "recovery_pct", "years"],
        bad_spec: "aaa_bp=250\nbaa_bp=100\nrecovery_pct=40.0000\nyears=10",
        bad_text: "Baa spread is below Aaa spread",
        fixed_text: "baa_bp=250",
    },
    RiskSim {
        route: "/finance/dollar-cost-averaging-vs-lump-sum/",
        id: "f18",
        keys: &["buys", "return_pct", "vol_pct", "cash_pct", "path"],
        bad_spec: "buys=48\nreturn_pct=7.0000\nvol_pct=16.0000\ncash_pct=3.0000\npath=1",
        bad_text: "buys must be whole",
        fixed_text: "buys=36",
    },
    RiskSim {
        route: "/finance/equity-risk-premium-decomposition/",
        id: "f22",
        keys: &[
            "dividend_pct",
            "growth_pct",
            "end_pe",
            "inflation_pct",
            "bond_pct",
        ],
        bad_spec: "dividend_pct=2.0000\ngrowth_pct=2.0000\nend_pe=60.0000\ninflation_pct=2.5000\nbond_pct=4.0000",
        bad_text: "end_pe must be",
        fixed_text: "end_pe=40.0000",
    },
    RiskSim {
        route: "/finance/portfolio-rebalancing-bonus/",
        id: "f24",
        keys: &["stock_pct", "edge_pct", "vol_pct", "corr", "cost_bp"],
        bad_spec: "stock_pct=130\nedge_pct=3.0000\nvol_pct=16.0000\ncorr=0.0000\ncost_bp=10",
        bad_text: "stock_pct must be whole",
        fixed_text: "stock_pct=100",
    },
    RiskSim {
        route: "/finance/tax-advantaged-compound-drag/",
        id: "f20",
        keys: &["return_pct", "years", "tax_now_pct", "tax_later_pct"],
        bad_spec: "return_pct=7.0000\nyears=30\ntax_now_pct=24.0000\ntax_later_pct=80.0000",
        bad_text: "tax_later_pct must be",
        fixed_text: "tax_later_pct=50.0000",
    },
    RiskSim {
        route: "/finance/bank-run-diamond-dybvig/",
        id: "f25",
        keys: &["early_pct", "payout", "reserve_pct", "sale_pct"],
        bad_spec: "early_pct=25.0000\npayout=1.1000\nreserve_pct=120.0000\nsale_pct=60.0000",
        bad_text: "reserve_pct must be",
        fixed_text: "reserve_pct=100.0000",
    },
    RiskSim {
        route: "/finance/hyperinflation-cagan-money-demand/",
        id: "f26",
        keys: &["alpha", "inflation_pct", "money_pct", "deficit_pct"],
        bad_spec: "alpha=0.0000\ninflation_pct=10.0000\nmoney_pct=100.0000\ndeficit_pct=5.0000",
        bad_text: "alpha must be",
        fixed_text: "alpha=1.0000",
    },
    RiskSim {
        route: "/finance/federal-budget-deficits/",
        id: "f21",
        keys: &["revenue_pct", "program_pct", "rate_pct", "debt_pct"],
        bad_spec: "revenue_pct=18.0000\nprogram_pct=20.0000\nrate_pct=15.0000\ndebt_pct=100.0000",
        bad_text: "rate_pct must be",
        fixed_text: "rate_pct=12.0000",
    },
    RiskSim {
        route: "/finance/okuns-law-output-gap/",
        id: "f27",
        keys: &["from_year", "to_year", "gap_change_pct", "u_start_pct"],
        bad_spec: "from_year=2010\nto_year=2015\ngap_change_pct=-2.0000\nu_start_pct=4.0000",
        bad_text: "window must span 10 years or more",
        fixed_text: "to_year=2020",
    },
    RiskSim {
        route: "/finance/social-security-trust-fund/",
        id: "f29",
        keys: &[
            "replacement_pct",
            "workers_now",
            "workers_later",
            "payroll_pct",
        ],
        bad_spec:
            "replacement_pct=40.0000\nworkers_now=3.0000\nworkers_later=2.0000\npayroll_pct=60.0000",
        bad_text: "payroll_pct must be",
        fixed_text: "payroll_pct=30.0000",
    },
];

async fn value_of(page: &CdpPage, route: &str, sel: &str) -> String {
    page.find_element(sel)
        .await
        .unwrap_or_else(|e| panic!("{route}: missing '{sel}': {e}"))
        .property("value")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToString::to_string))
        .unwrap_or_default()
}

/// Focus `sel` and press `key`, then wait for its value to become something other than `before`.
async fn press_until_changed(page: &CdpPage, route: &str, sel: &str, key: &str) -> String {
    let before = value_of(page, route, sel).await;
    let el = page
        .find_element(sel)
        .await
        .unwrap_or_else(|e| panic!("{route}: missing '{sel}': {e}"));
    el.scroll_into_view().await.expect("scroll control");
    el.focus().await.expect("focus control");
    el.press_key(key).await.expect("press key on control");
    let start = Instant::now();
    loop {
        let now = value_of(page, route, sel).await;
        if now != before {
            return now;
        }
        assert!(
            start.elapsed() < Duration::from_secs(5),
            "{route}: '{sel}' stayed at '{before}' after {key}"
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

async fn wait_invariant(page: &CdpPage, route: &str, prefix: &str) -> String {
    wait_element_text(
        page,
        route,
        "[data-sim-invariant]",
        Duration::from_secs(5),
        |t| t.starts_with(prefix),
    )
    .await
}

async fn verify_risk_sliders(page: &CdpPage, sim: &RiskSim) {
    let spec = "textarea[data-apr-spec]";
    let original = value_of(page, sim.route, spec).await;
    for &key in sim.keys {
        let sel = format!("#{}-{key}", sim.id);
        let arrow = if key == "loss_pct" {
            "ArrowLeft"
        } else {
            "ArrowRight"
        };
        let before = value_of(page, sim.route, spec).await;
        let shown = press_until_changed(page, sim.route, &sel, arrow).await;
        let after = value_of(page, sim.route, spec).await;
        assert_ne!(
            after, before,
            "{}: {sel} did not change the spec",
            sim.route
        );
        assert!(
            after.contains(&format!("{key}={shown}")),
            "{}: spec '{after}' does not show {key}={shown}",
            sim.route
        );
        let want: f64 = shown.parse().expect("numeric slider value");
        wait_element_text(
            page,
            sim.route,
            &format!("label[for=\"{}-{key}\"] span", sim.id),
            Duration::from_secs(3),
            |t| t.parse() == Ok(want),
        )
        .await;
        wait_invariant(page, sim.route, "OK:").await;
    }
    click_element(page, sim.route, "button[data-sim-reset]").await;
    wait_invariant(page, sim.route, "OK:").await;
    assert_eq!(value_of(page, sim.route, spec).await, original);
}

async fn verify_risk_presets(page: &CdpPage, sim: &RiskSim) {
    let sel = format!("#{}-regime-select", sim.id);
    let mut seen = vec![value_of(page, sim.route, "textarea[data-apr-spec]").await];
    for want in ["1", "2", "3", "4"] {
        let got = press_until_changed(page, sim.route, &sel, "ArrowDown").await;
        assert_eq!(got, want, "{}: preset select", sim.route);
        wait_invariant(page, sim.route, "OK:").await;
        let spec = value_of(page, sim.route, "textarea[data-apr-spec]").await;
        assert!(
            !seen.contains(&spec),
            "{}: preset {want} repeats",
            sim.route
        );
        seen.push(spec);
    }
    click_element(page, sim.route, "button[data-sim-scenario]").await;
    wait_invariant(page, sim.route, "OK:").await;
    assert_eq!(value_of(page, sim.route, &sel).await, "0");
    assert_eq!(
        value_of(page, sim.route, "textarea[data-apr-spec]").await,
        seen[0]
    );
}

async fn verify_risk_toggle(page: &CdpPage, route: &str) {
    let toggle = "button[data-sim-toggle]";
    for (label, pressed) in [("Play", "false"), ("Pause", "true")] {
        click_element(page, route, toggle).await;
        wait_element_text(page, route, toggle, Duration::from_secs(3), |t| t == label).await;
        wait_element_attr(
            page,
            route,
            toggle,
            "aria-pressed",
            pressed,
            Duration::from_secs(3),
        )
        .await;
    }
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
}

async fn verify_risk_tap_targets(page: &CdpPage, route: &str) {
    for sel in [
        ".sim-controls button",
        ".sim-controls select",
        "input.studio-slider",
    ] {
        for el in page.find_elements(sel).await.expect("query controls") {
            let b = el.bounding_box().await.expect("control box");
            assert!(b.height >= 44.0, "{route}: '{sel}' is {} px tall", b.height);
        }
    }
}

async fn verify_risk_sim(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer, sim: &RiskSim) {
    let route = sim.route;
    verify_stage_canvas(
        page,
        log,
        srv,
        &StageCheck {
            route,
            readout_sel: "[data-sim-invariant]",
            canvas_sel: "canvas[data-sim-canvas]",
            poster_sel: "[data-sim-poster]",
            mounted_attr: Some(("canvas[data-sim-canvas]", "data-sim-mounted", "1")),
        },
        |t| t.starts_with("OK:"),
    )
    .await;
    assert_canvas_animates(page, "canvas[data-sim-canvas]", route).await;
    assert_hydrated_controls_have_explicit_labels(page, route).await;
    verify_risk_tap_targets(page, route).await;
    ensure_apr_editor_open(page, route).await;
    verify_risk_sliders(page, sim).await;
    verify_risk_presets(page, sim).await;
    verify_risk_toggle(page, route).await;
    verify_fullscreen_toggle(page, route).await;
    click_element(page, route, "button[data-sim-falsify]").await;
    wait_invariant(page, route, "FALSIFIED:").await;
    click_element(page, route, "button[data-apr-fix]").await;
    wait_invariant(page, route, "OK:").await;
    verify_apr_editor_roundtrip(
        page,
        srv,
        route,
        sim.bad_spec,
        sim.bad_text,
        sim.fixed_text,
        ("canvas[data-sim-canvas]", "data-sim-mounted", "1"),
    )
    .await;
    assert_zero_csp_violations(page, route).await;
    assert_no_network_or_console_errors(log, srv, route);
}

#[tokio::test]
async fn verifies_every_control_of_the_risk_simulations() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    install_csp_listener(&page).await;
    for (width, height, mobile) in [(1440, 900, false), (375, 812, true)] {
        set_viewport(&page, width, height, mobile).await;
        for sim in &RISK_SIMS {
            verify_risk_sim(&page, &log, &srv, sim).await;
            assert_no_horizontal_overflow(&page, width as f64, sim.route).await;
        }
    }
    session.close().await;
}

const PACK12_SIMS: [RiskSim; 3] = [
    RiskSim {
        route: "/finance/purchasing-power-parity-fx/",
        id: "f19",
        keys: &["gap_pct", "half_life_yr", "infl_diff_pct", "shock_pct"],
        bad_spec: "gap_pct=25.0000\nhalf_life_yr=0.0000\ninfl_diff_pct=1.0000\nshock_pct=2.0000",
        bad_text: "half_life_yr must be",
        fixed_text: "half_life_yr=0.5000",
    },
    RiskSim {
        route: "/finance/tips-breakeven-inflation/",
        id: "f23",
        keys: &["nominal_pct", "real_pct", "inflation_pct", "years"],
        bad_spec: "nominal_pct=4.2500\nreal_pct=12.0000\ninflation_pct=3.0000\nyears=10",
        bad_text: "real_pct must be",
        fixed_text: "real_pct=8.0000",
    },
    RiskSim {
        route: "/finance/gini-tax-transfer-redistribution/",
        id: "f28",
        keys: &[
            "bottom_rate_pct",
            "top_rate_pct",
            "transfer_pct",
            "top_share_pct",
        ],
        bad_spec: "bottom_rate_pct=10.0000\ntop_rate_pct=90.0000\ntransfer_pct=50.0000\ntop_share_pct=52.0000",
        bad_text: "top_rate_pct must be",
        fixed_text: "top_rate_pct=60.0000",
    },
];

#[tokio::test]
async fn verifies_every_control_of_the_finance_pack_12_simulations() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    install_csp_listener(&page).await;
    for (width, height, mobile) in [(1440, 900, false), (375, 812, true)] {
        set_viewport(&page, width, height, mobile).await;
        for sim in &PACK12_SIMS {
            verify_risk_sim(&page, &log, &srv, sim).await;
            assert_no_horizontal_overflow(&page, width as f64, sim.route).await;
        }
    }
    session.close().await;
}
