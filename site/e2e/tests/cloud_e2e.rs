//! The 3D load-balancer lab at desktop and phone sizes: every page control, orbit drag,
//! wheel zoom, the label overlay, and the `?skin=` and `?canvas_only=1` variants.

use chromiumoxide::cdp::browser_protocol::input::{
    DispatchMouseEventParams, DispatchMouseEventType, MouseButton,
};
use chromiumoxide::cdp::browser_protocol::page::CaptureScreenshotFormat;
use chromiumoxide::page::{Page as CdpPage, ScreenshotParams};
use site_e2e::{
    assert_canvas_animates, assert_canvas_non_blank, assert_no_horizontal_overflow,
    assert_no_network_or_console_errors, click_element, open_and_check_clean, scroll_into_view,
    set_viewport, wait_element_text, wait_poster_hidden, CdpErrorLog, HeadlessSession,
    StaticSiteServer,
};
use std::path::PathBuf;
use std::time::Duration;

const ROUTE: &str = "/simulations/aws-load-balancer-3d/";
const CANVAS: &str = "canvas[data-sim-canvas]";
const OVERLAY: &str = "canvas[data-sim-overlay='diegetic']";
const STEPS: &str = "[data-sim-steps]";
const METRIC: &str = "[data-sim-metric]";
const TOGGLE: &str = "button[data-sim-toggle]";
const RESET: &str = "button[data-sim-reset]";
const FAILOVER: &str = "button[data-sim-failover]";
const WAIT: Duration = Duration::from_secs(10);

fn public_dir() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public");
    assert!(
        p.join("index.html").is_file(),
        "site/public/index.html missing — run site-prerender first"
    );
    p
}

async fn steps(page: &CdpPage, route: &str) -> u64 {
    wait_element_text(page, route, STEPS, WAIT, |t| t.parse::<u64>().is_ok())
        .await
        .parse()
        .expect("step count")
}

async fn wait_steps_beyond(page: &CdpPage, route: &str, n: u64) {
    wait_element_text(page, route, STEPS, WAIT, |t| {
        t.parse::<u64>().is_ok_and(|v| v > n)
    })
    .await;
}

async fn wait_text(page: &CdpPage, selector: &str, want: &'static str) {
    wait_element_text(page, ROUTE, selector, WAIT, move |t| t == want).await;
}

async fn wait_zones(page: &CdpPage, want: &'static str) {
    wait_element_text(page, ROUTE, METRIC, WAIT, move |t| t.starts_with(want)).await;
}

/// Decoded viewport pixels. `SITE_E2E_SHOTS=<dir>` also saves the PNG as `<dir>/<name>.png`.
async fn shot(page: &CdpPage, name: &str) -> Vec<u8> {
    let params = ScreenshotParams::builder()
        .format(CaptureScreenshotFormat::Png)
        .build();
    let png = page.screenshot(params).await.expect("screenshot");
    if let Ok(dir) = std::env::var("SITE_E2E_SHOTS") {
        std::fs::write(PathBuf::from(dir).join(format!("{name}.png")), &png).expect("save shot");
    }
    image::load_from_memory(&png)
        .expect("decode screenshot")
        .to_rgba8()
        .into_raw()
}

async fn mouse(page: &CdpPage, kind: DispatchMouseEventType, x: f64, y: f64, wheel: f64) {
    let params = DispatchMouseEventParams::builder()
        .r#type(kind)
        .x(x)
        .y(y)
        .button(MouseButton::Left)
        .buttons(1)
        .click_count(1)
        .delta_x(0.0)
        .delta_y(wheel)
        .build()
        .expect("mouse event");
    page.execute(params).await.expect("dispatch mouse event");
    tokio::time::sleep(Duration::from_millis(300)).await;
}

/// The 3D scene itself is on screen. The labels alone cover a few percent of the canvas, so a
/// stage hidden behind the overlay fails here.
async fn assert_scene_visible(page: &CdpPage, route: &str) {
    let png = page
        .screenshot(
            ScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Png)
                .build(),
        )
        .await
        .expect("screenshot");
    let img = image::load_from_memory(&png).expect("decode").to_rgba8();
    let canvas = page.find_element(CANVAS).await.expect("canvas");
    let b = canvas.bounding_box().await.expect("canvas box");
    let width = page.find_element("html").await.expect("html");
    let css_width = width.bounding_box().await.expect("html box").width;
    let dpr = f64::from(img.width()) / css_width;
    let (mut lit, mut total) = (0_u32, 0_u32);
    for y in ((b.y + 4.0) as u32..(b.y + b.height - 4.0) as u32).step_by(2) {
        for x in ((b.x + 4.0) as u32..(b.x + b.width - 4.0) as u32).step_by(2) {
            let (px, py) = (f64::from(x) * dpr, f64::from(y) * dpr);
            if let Some(p) = img.get_pixel_checked(px as u32, py as u32) {
                total += 1;
                // The page ground is #0a0a0a.
                lit += u32::from(p.0[..3].iter().any(|c| c.abs_diff(10) > 5));
            }
        }
    }
    let share = f64::from(lit) / f64::from(total.max(1));
    println!("{route}: scene covers {:.1}% of the canvas", share * 100.0);
    assert!(share > 0.2, "{route}: 3D scene not visible ({share:.3})");
}

/// Open `route`, wait for the lab to run, and check the overlay covers the canvas.
async fn open_lab(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer, route: &str) {
    open_and_check_clean(page, log, srv, route).await;
    scroll_into_view(page, CANVAS).await;
    wait_poster_hidden(page, route, "[data-sim-poster]", WAIT).await;
    wait_steps_beyond(page, route, 10).await;
    assert_canvas_non_blank(page, CANVAS, route).await;
    assert_canvas_animates(page, CANVAS, route).await;
    assert_scene_visible(page, route).await;
    let overlays = page.find_elements(OVERLAY).await.expect("query overlay");
    assert_eq!(overlays.len(), 1, "{route}: one label overlay");
    let canvas = page.find_element(CANVAS).await.expect("canvas");
    let (c, o) = (
        canvas.bounding_box().await.expect("canvas box"),
        overlays[0].bounding_box().await.expect("overlay box"),
    );
    for (what, a, b) in [
        ("x", c.x, o.x),
        ("y", c.y, o.y),
        ("width", c.width, o.width),
        ("height", c.height, o.height),
    ] {
        assert!(
            (a - b).abs() <= 2.0,
            "{route}: overlay {what} {b} is not the canvas {what} {a}"
        );
    }
}

async fn check_pause_and_play(page: &CdpPage) {
    click_element(page, ROUTE, TOGGLE).await;
    wait_text(page, TOGGLE, "Play").await;
    let frozen = steps(page, ROUTE).await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    assert_eq!(
        steps(page, ROUTE).await,
        frozen,
        "pause must stop the steps"
    );
    click_element(page, ROUTE, TOGGLE).await;
    wait_text(page, TOGGLE, "Pause").await;
    wait_steps_beyond(page, ROUTE, frozen).await;
}

async fn check_failover(page: &CdpPage, name: &str) {
    wait_zones(page, "AZs 3/3").await;
    click_element(page, ROUTE, FAILOVER).await;
    wait_text(page, FAILOVER, "Recover AZ-1c").await;
    wait_zones(page, "AZs 2/3").await;
    scroll_into_view(page, CANVAS).await;
    shot(page, &format!("{name}-tripped")).await;
    click_element(page, ROUTE, FAILOVER).await;
    wait_text(page, FAILOVER, "Trip AZ-1c Failover").await;
    wait_zones(page, "AZs 3/3").await;
}

/// Reset from the hardest state: paused with a zone tripped.
async fn check_reset(page: &CdpPage) {
    click_element(page, ROUTE, FAILOVER).await;
    wait_zones(page, "AZs 2/3").await;
    click_element(page, ROUTE, TOGGLE).await;
    wait_text(page, TOGGLE, "Play").await;
    let before = steps(page, ROUTE).await;
    click_element(page, ROUTE, RESET).await;
    wait_element_text(page, ROUTE, STEPS, WAIT, |t| {
        t.parse::<u64>().is_ok_and(|v| v < before)
    })
    .await;
    wait_text(page, TOGGLE, "Pause").await;
    wait_text(page, FAILOVER, "Trip AZ-1c Failover").await;
    wait_zones(page, "AZs 3/3").await;
    wait_steps_beyond(page, ROUTE, 10).await;
}

/// Paused and held, the scene is still; moving the pointer orbits it and the wheel zooms it.
async fn check_drag_and_zoom(page: &CdpPage) {
    click_element(page, ROUTE, TOGGLE).await;
    wait_text(page, TOGGLE, "Play").await;
    let canvas = page.find_element(CANVAS).await.expect("canvas");
    canvas.scroll_into_view().await.expect("scroll canvas");
    let b = canvas.bounding_box().await.expect("canvas box");
    let (x, y) = (b.x + b.width * 0.5, b.y + b.height * 0.5);
    mouse(page, DispatchMouseEventType::MouseMoved, x, y, 0.0).await;
    mouse(page, DispatchMouseEventType::MousePressed, x, y, 0.0).await;
    let held = shot(page, "held").await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(
        held == shot(page, "held").await,
        "a held, paused scene must be still"
    );
    mouse(
        page,
        DispatchMouseEventType::MouseMoved,
        x + 70.0,
        y + 20.0,
        0.0,
    )
    .await;
    let orbited = shot(page, "orbited").await;
    assert!(held != orbited, "drag must orbit the camera");
    mouse(
        page,
        DispatchMouseEventType::MouseWheel,
        x + 70.0,
        y + 20.0,
        -240.0,
    )
    .await;
    assert!(
        orbited != shot(page, "zoomed").await,
        "wheel must zoom the camera"
    );
    mouse(
        page,
        DispatchMouseEventType::MouseReleased,
        x + 70.0,
        y + 20.0,
        0.0,
    )
    .await;
    click_element(page, ROUTE, TOGGLE).await;
    wait_text(page, TOGGLE, "Pause").await;
}

async fn check_lab(width: i64, height: i64, mobile: bool, name: &str) {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    set_viewport(&page, width, height, mobile).await;
    open_lab(&page, &log, &srv, ROUTE).await;
    shot(&page, name).await;
    check_pause_and_play(&page).await;
    check_failover(&page, name).await;
    check_reset(&page).await;
    check_drag_and_zoom(&page).await;
    wait_element_text(&page, ROUTE, "[data-sim-invariant]", WAIT, |t| {
        t.starts_with("|L - λW| = ")
    })
    .await;
    assert_no_horizontal_overflow(&page, width as f64, ROUTE).await;
    assert_no_network_or_console_errors(&log, &srv, ROUTE);
    session.close().await;
}

#[tokio::test]
async fn desktop_lab_controls_work() {
    check_lab(1280, 900, false, "desktop").await;
}

#[tokio::test]
async fn phone_lab_controls_work() {
    check_lab(390, 844, true, "phone").await;
}

#[tokio::test]
async fn lesson_skins_and_the_bare_canvas_open_clean() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    set_viewport(&page, 1280, 900, false).await;
    for skin in [
        "aws-alb-jar",
        "databricks-ai-gateway",
        "uc-model-registry",
        "mlflow-lineage",
        "pmat-tdg-gate",
        "lakehouse-medallion",
    ] {
        let route = format!("{ROUTE}?skin={skin}");
        open_lab(&page, &log, &srv, &route).await;
        shot(&page, skin).await;
    }
    set_viewport(&page, 1920, 1080, false).await;
    let bare = format!("{ROUTE}?canvas_only=1");
    open_and_check_clean(&page, &log, &srv, &bare).await;
    assert_canvas_non_blank(&page, CANVAS, &bare).await;
    assert_canvas_animates(&page, CANVAS, &bare).await;
    assert_scene_visible(&page, &bare).await;
    shot(&page, "canvas-only").await;
    let header = page.find_element("header").await.expect("header");
    let style = header.attribute("style").await.expect("header style");
    assert!(
        style.unwrap_or_default().contains("display: none"),
        "{bare}: page chrome must be hidden"
    );
    assert_no_network_or_console_errors(&log, &srv, &bare);
    session.close().await;
}
