//! The 3D load-balancer lab at desktop and phone sizes: what the scene draws, every page
//! control, orbit drag, wheel and touch, reduced motion, a lost WebGL context, and the
//! `?skin=`, `?seed=` and `?canvas_only=1` variants.

use chromiumoxide::cdp::browser_protocol::emulation::{MediaFeature, SetEmulatedMediaParams};
use chromiumoxide::cdp::browser_protocol::input::{
    DispatchMouseEventParams, DispatchMouseEventType, DispatchTouchEventParams,
    DispatchTouchEventType, MouseButton, TouchPoint,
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
const POSTER: &str = "[data-sim-poster]";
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

async fn mouse(page: &CdpPage, kind: DispatchMouseEventType, x: f64, y: f64) {
    let params = DispatchMouseEventParams::builder()
        .r#type(kind)
        .x(x)
        .y(y)
        .button(MouseButton::Left)
        .buttons(1)
        .click_count(1)
        .build()
        .expect("mouse event");
    page.execute(params).await.expect("dispatch mouse event");
    tokio::time::sleep(Duration::from_millis(300)).await;
}

/// Where the test camera stands. The scene proof projects the model's own coordinates through
/// it, so it knows which pixels must show the load balancer, each zone and each target.
#[derive(Clone, Copy)]
struct Lens {
    yaw: f64,
    pitch: f64,
    distance: f64,
    target_y: f64,
    fov: f64,
}

/// The lab's opening camera.
const LAB_LENS: Lens = Lens {
    yaw: 0.58,
    pitch: 0.37,
    distance: 11.4,
    target_y: -0.15,
    fov: 0.64,
};
/// The `?canvas_only=1` camera.
const STAGE_LENS: Lens = Lens {
    yaw: 0.26,
    pitch: 0.42,
    distance: 14.4,
    target_y: -0.78,
    fov: 0.62,
};

type V3 = [f64; 3];

fn sub(a: V3, b: V3) -> V3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

fn dot(a: V3, b: V3) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: V3, b: V3) -> V3 {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

fn unit(a: V3) -> V3 {
    let n = dot(a, a).sqrt();
    [a[0] / n, a[1] / n, a[2] / n]
}

const ALB: V3 = [0.0, 2.35, 0.0];

fn zone_angle(zone: usize) -> f64 {
    zone as f64 * std::f64::consts::TAU / 3.0 + 0.3
}

fn zone_pos(zone: usize) -> V3 {
    let a = zone_angle(zone);
    [2.45 * a.cos(), 0.35, 2.45 * a.sin()]
}

/// Middle of a target's body, just above the floor.
fn target_pos(zone: usize, n: usize) -> V3 {
    let a = zone_angle(zone) + (n as f64 - 1.0) * 0.42;
    [3.37 * a.cos(), -1.45, 3.37 * a.sin()]
}

/// A screenshot of the stage with the label overlay hidden, and the camera that drew it.
struct SceneShot {
    img: image::RgbaImage,
    dpr: f64,
    left: f64,
    top: f64,
    width: f64,
    height: f64,
    lens: Lens,
}

impl SceneShot {
    /// Screenshot pixel of a world point, and pixels per world unit there.
    fn project(&self, p: V3) -> (f64, f64, f64) {
        let l = self.lens;
        let target = [0.0, l.target_y, 0.0];
        let back = [
            l.pitch.cos() * l.yaw.sin(),
            l.pitch.sin(),
            l.pitch.cos() * l.yaw.cos(),
        ];
        let forward = [-back[0], -back[1], -back[2]];
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        let up = cross(right, forward);
        let d = sub(
            sub(p, target),
            [
                back[0] * l.distance,
                back[1] * l.distance,
                back[2] * l.distance,
            ],
        );
        let scale = self.height * 0.5 / ((l.fov * 0.5).tan() * dot(d, forward));
        let x = self.left + self.width * 0.5 + dot(d, right) * scale;
        let y = self.top + self.height * 0.5 - dot(d, up) * scale;
        (x * self.dpr, y * self.dpr, scale * self.dpr)
    }

    fn rgb(&self, x: f64, y: f64) -> [u8; 3] {
        self.img
            .get_pixel_checked(x as u32, y as u32)
            .map_or([0, 0, 0], |p| [p.0[0], p.0[1], p.0[2]])
    }

    /// Share of the square `half` world units around `p` that is at least `floor` bright.
    /// The backdrop, floor grid and rings stay well below; thin conduits cannot fill a square.
    fn solid(&self, p: V3, half: f64, floor: u8) -> f64 {
        let (cx, cy, scale) = self.project(p);
        let r = (half * scale).ceil() as i32;
        let (mut bright, mut total) = (0, 0);
        for dy in -r..=r {
            for dx in -r..=r {
                let c = self.rgb(cx + f64::from(dx), cy + f64::from(dy));
                bright += i32::from(c.iter().any(|v| *v >= floor));
                total += 1;
            }
        }
        f64::from(bright) / f64::from(total)
    }

    /// How far along the load-balancer-to-zone conduit the leading packet is, if one is there: a
    /// packet is bright beyond the edge of the conduit ribbon, where `empty`, the same view
    /// before any traffic, is dark. The load balancer and its turning ring are left out.
    fn leading_packet(&self, empty: &SceneShot, zone: usize) -> Option<f64> {
        let end = zone_pos(zone);
        (45..=78).rev().map(|i| f64::from(i) / 100.0).find(|t| {
            let (now, before) = (self.bright_beside(end, *t), empty.bright_beside(end, *t));
            (0..2).any(|side| now[side] && !before[side])
        })
    }

    /// Whether it is bright just past each edge of the conduit to `end`, `t` of the way along.
    fn bright_beside(&self, end: V3, t: f64) -> [bool; 2] {
        let at = |k: f64| {
            let d = sub(end, ALB);
            [ALB[0] + d[0] * k, ALB[1] + d[1] * k, ALB[2] + d[2] * k]
        };
        let (x0, y0, _) = self.project(at(t - 0.02));
        let (x1, y1, _) = self.project(at(t + 0.02));
        let (x, y, scale) = self.project(at(t));
        let n = (x1 - x0).hypot(y1 - y0);
        let (nx, ny) = (-(y1 - y0) / n, (x1 - x0) / n);
        [-0.055, 0.055].map(|side| {
            let off = side * scale;
            let c = self.rgb(x + nx * off, y + ny * off);
            c.iter().any(|v| *v > 170)
        })
    }
}

async fn js(page: &CdpPage, expr: &str) {
    page.evaluate(expr)
        .await
        .unwrap_or_else(|e| panic!("{expr}: {e}"));
}

/// The simulation's own state, from the page's automation bridge.
async fn sim_state(page: &CdpPage) -> serde_json::Value {
    let json: String = page
        .evaluate("__paimlSim.getState()")
        .await
        .expect("getState")
        .into_value()
        .expect("getState text");
    serde_json::from_str(&json).expect("getState JSON")
}

async fn overlay_visibility(page: &CdpPage, value: &str) {
    js(
        page,
        &format!("document.querySelector(\"{OVERLAY}\").style.visibility = '{value}'"),
    )
    .await;
}

/// Put the camera at `lens` and photograph the stage without its labels.
async fn scene_shot(page: &CdpPage, lens: Lens) -> SceneShot {
    let Lens {
        yaw,
        pitch,
        distance,
        ..
    } = lens;
    js(
        page,
        &format!("__paimlSim.setCamera({yaw}, {pitch}, {distance}, 0)"),
    )
    .await;
    overlay_visibility(page, "hidden").await;
    tokio::time::sleep(Duration::from_millis(120)).await;
    let params = ScreenshotParams::builder()
        .format(CaptureScreenshotFormat::Png)
        .build();
    let png = page.screenshot(params).await.expect("screenshot");
    overlay_visibility(page, "visible").await;
    let img = image::load_from_memory(&png).expect("decode").to_rgba8();
    let canvas = page.find_element(CANVAS).await.expect("canvas");
    let b = canvas.bounding_box().await.expect("canvas box");
    let html = page.find_element("html").await.expect("html");
    let css_width = html.bounding_box().await.expect("html box").width;
    SceneShot {
        dpr: f64::from(img.width()) / css_width,
        img,
        left: b.x,
        top: b.y,
        width: b.width,
        height: b.height,
        lens,
    }
}

/// The load balancer, the three zones and the nine targets are drawn where the model puts them.
/// Every point is checked by itself, so the backdrop, rings or labels alone cannot pass.
async fn assert_scene_drawn(page: &CdpPage, route: &str, lens: Lens) {
    let shot = scene_shot(page, lens).await;
    let mut missing = Vec::new();
    let mut check = |what: String, p: V3, half: f64, floor: u8| {
        let share = shot.solid(p, half, floor);
        if share < 0.7 {
            missing.push(format!("{what} ({:.0}% solid)", share * 100.0));
        }
    };
    check("load balancer".into(), [0.0, 2.48, 0.0], 0.10, 110);
    for zone in 0..3 {
        check(format!("zone {zone}"), zone_pos(zone), 0.10, 75);
        for n in 0..3 {
            check(format!("target {zone}.{n}"), target_pos(zone, n), 0.10, 75);
        }
    }
    assert!(missing.is_empty(), "{route}: not drawn: {missing:?}");
}

/// Requests leave the load balancer and travel to a zone: none before the first step, then one
/// that is drawn on a conduit and moves along it.
async fn assert_packets_travel(page: &CdpPage, route: &str, lens: Lens) {
    let empty = scene_shot(page, lens).await;
    assert_eq!(sim_state(page).await["packets"], 0, "{route}: first frame");
    // Per zone, where the leading packet was seen in consecutive frames while it moved outward.
    let mut tracks: [Vec<f64>; 3] = Default::default();
    let mut longest = 0.0_f64;
    for _ in 0..90 {
        js(page, "__paimlSim.step(20)").await;
        let shot = scene_shot(page, lens).await;
        for (zone, track) in tracks.iter_mut().enumerate() {
            match shot.leading_packet(&empty, zone) {
                Some(t) if track.last().is_none_or(|prev| t >= *prev) => track.push(t),
                Some(t) => *track = vec![t],
                None => track.clear(),
            }
            if let (Some(a), Some(b)) = (track.first(), track.last()) {
                longest = longest.max(b - a);
            }
        }
        if longest > 0.12 {
            return;
        }
    }
    panic!("{route}: no packet moved along a conduit (longest run {longest:.2})");
}

/// Open `route`, wait for the lab to run, and check the overlay covers the canvas.
async fn open_lab(page: &CdpPage, log: &CdpErrorLog, srv: &StaticSiteServer, route: &str) {
    open_and_check_clean(page, log, srv, route).await;
    scroll_into_view(page, CANVAS).await;
    wait_poster_hidden(page, route, POSTER, WAIT).await;
    wait_steps_beyond(page, route, 10).await;
    assert_canvas_non_blank(page, CANVAS, route).await;
    assert_canvas_animates(page, CANVAS, route).await;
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

async fn scroll_y(page: &CdpPage) -> f64 {
    page.evaluate("window.scrollY")
        .await
        .expect("scrollY")
        .into_value()
        .expect("scrollY number")
}

async fn wheel(page: &CdpPage, x: f64, y: f64, delta: f64, ctrl: bool) {
    let params = DispatchMouseEventParams::builder()
        .r#type(DispatchMouseEventType::MouseWheel)
        .x(x)
        .y(y)
        .modifiers(if ctrl { 2 } else { 0 })
        .delta_x(0.0)
        .delta_y(delta)
        .build()
        .expect("wheel event");
    page.execute(params).await.expect("dispatch wheel");
    tokio::time::sleep(Duration::from_millis(500)).await;
}

async fn assert_still(page: &CdpPage, what: &str) -> Vec<u8> {
    // Let the page itself settle (fonts, the hover fade of a button just clicked).
    tokio::time::sleep(Duration::from_millis(600)).await;
    let first = shot(page, "still-a").await;
    tokio::time::sleep(Duration::from_millis(600)).await;
    let same = first == shot(page, "still-b").await;
    assert!(same, "{what}: the scene must be still");
    first
}

/// The wheel scrolls the page; only ctrl+wheel (or a trackpad pinch) zooms the scene.
async fn check_wheel(page: &CdpPage, x: f64, y: f64) {
    let before = assert_still(page, "paused").await;
    let top = scroll_y(page).await;
    wheel(page, x, y, 240.0, false).await;
    let scrolled = scroll_y(page).await;
    assert!(scrolled > top + 50.0, "wheel must scroll: {top} {scrolled}");
    js(page, &format!("window.scrollTo(0, {top})")).await;
    tokio::time::sleep(Duration::from_millis(400)).await;
    let back = shot(page, "wheeled").await;
    assert!(before == back, "a plain wheel must not zoom the scene");
    wheel(page, x, y, -240.0, true).await;
    assert_eq!(scroll_y(page).await, top, "ctrl+wheel must not scroll");
    let zoomed = shot(page, "zoomed").await;
    assert!(before != zoomed, "ctrl+wheel must zoom the scene");
}

/// Swiping up over the canvas scrolls the page on a phone.
async fn check_touch_scroll(page: &CdpPage, x: f64, y: f64) {
    let top = scroll_y(page).await;
    let touch = |kind, at: f64| DispatchTouchEventParams::new(kind, vec![TouchPoint::new(x, at)]);
    let start = touch(DispatchTouchEventType::TouchStart, y);
    page.execute(start).await.expect("touch start");
    for i in 1..=10 {
        let to = touch(DispatchTouchEventType::TouchMove, y - 15.0 * f64::from(i));
        page.execute(to).await.expect("touch move");
        tokio::time::sleep(Duration::from_millis(16)).await;
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let after = scroll_y(page).await;
    assert!(after > top + 50.0, "swipe must scroll: {top} {after}");
}

/// Paused, the scene is still and complete; dragging orbits it and the page can scroll past it.
async fn check_paused_scene(page: &CdpPage, mobile: bool) {
    click_element(page, ROUTE, TOGGLE).await;
    wait_text(page, TOGGLE, "Play").await;
    let canvas = page.find_element(CANVAS).await.expect("canvas");
    canvas.scroll_into_view().await.expect("scroll canvas");
    let b = canvas.bounding_box().await.expect("canvas box");
    let (x, y) = (b.x + b.width * 0.5, b.y + b.height * 0.5);
    use DispatchMouseEventType::{MouseMoved, MousePressed, MouseReleased};
    mouse(page, MouseMoved, x, y).await;
    assert_scene_drawn(page, ROUTE, LAB_LENS).await;
    check_wheel(page, x, y).await;
    let before = assert_still(page, "paused").await;
    mouse(page, MousePressed, x, y).await;
    mouse(page, MouseMoved, x + 70.0, y + 20.0).await;
    mouse(page, MouseReleased, x + 70.0, y + 20.0).await;
    let orbited = shot(page, "orbited").await;
    assert!(before != orbited, "drag must orbit the camera");
    if mobile {
        check_touch_scroll(page, x, y).await;
    }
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
    check_paused_scene(&page, mobile).await;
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
        click_element(&page, &route, TOGGLE).await;
        wait_text(&page, TOGGLE, "Play").await;
        scroll_into_view(&page, CANVAS).await;
        assert_scene_drawn(&page, &route, LAB_LENS).await;
    }
    set_viewport(&page, 1920, 1080, false).await;
    let bare = format!("{ROUTE}?canvas_only=1");
    open_and_check_clean(&page, &log, &srv, &bare).await;
    assert_canvas_non_blank(&page, CANVAS, &bare).await;
    assert_canvas_animates(&page, CANVAS, &bare).await;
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

async fn lab_session(width: i64, height: i64, mobile: bool) -> Lab {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    set_viewport(&page, width, height, mobile).await;
    Lab {
        srv,
        session,
        page,
        log,
    }
}

struct Lab {
    srv: StaticSiteServer,
    session: HeadlessSession,
    page: CdpPage,
    log: CdpErrorLog,
}

impl Lab {
    /// Open the lab with `query`, with the scene mounted and the canvas in view.
    async fn open(&self, query: &str) -> String {
        let route = format!("{ROUTE}{query}");
        open_and_check_clean(&self.page, &self.log, &self.srv, &route).await;
        wait_poster_hidden(&self.page, &route, POSTER, WAIT).await;
        scroll_into_view(&self.page, CANVAS).await;
        route
    }

    async fn finish(self, route: &str) {
        assert_no_network_or_console_errors(&self.log, &self.srv, route);
        self.session.close().await;
    }
}

/// The bridge reports no p99 until a request completes, then a positive one.
async fn assert_p99_waits_for_data(page: &CdpPage, route: &str) {
    for _ in 0..100 {
        js(page, "for (let i = 0; i < 5; i++) __paimlSim.step(50)").await;
        let p99 = sim_state(page).await["p99_ms"].clone();
        if !p99.is_null() {
            assert!(p99.as_f64() > Some(0.0), "{route}: p99 {p99}");
            return;
        }
    }
    panic!("{route}: p99 never reported");
}

async fn check_stepped_scene(width: i64, height: i64, mobile: bool) {
    let lab = lab_session(width, height, mobile).await;
    let route = lab.open("?manual_step=1").await;
    // Nothing has completed yet, so there is no rate or latency to report.
    let metric = wait_element_text(&lab.page, &route, METRIC, WAIT, |t| t.contains("AZs")).await;
    assert_eq!(metric, "AZs 3/3 · — req/s · p99 —");
    let p99 = sim_state(&lab.page).await["p99_ms"].clone();
    assert!(p99.is_null(), "{route}: p99 {p99} before any data");
    assert_scene_drawn(&lab.page, &route, LAB_LENS).await;
    assert_packets_travel(&lab.page, &route, LAB_LENS).await;
    assert_p99_waits_for_data(&lab.page, &route).await;
    lab.finish(&route).await;
}

#[tokio::test]
async fn desktop_scene_shows_the_load_balancer_targets_and_packets() {
    check_stepped_scene(1280, 900, false).await;
}

#[tokio::test]
async fn phone_scene_shows_the_load_balancer_targets_and_packets() {
    check_stepped_scene(390, 844, true).await;
}

#[tokio::test]
async fn reduced_motion_starts_still_and_never_orbits() {
    let lab = lab_session(1280, 900, false).await;
    let media = SetEmulatedMediaParams::builder()
        .feature(MediaFeature::new("prefers-reduced-motion", "reduce"))
        .build();
    lab.page.execute(media).await.expect("emulate media");
    let route = lab.open("").await;
    wait_text(&lab.page, TOGGLE, "Play").await;
    assert_still(&lab.page, &route).await;
    let yaw = sim_state(&lab.page).await["yaw"].clone();
    assert!(yaw.is_number(), "{route}: camera yaw in getState");
    click_element(&lab.page, &route, TOGGLE).await;
    wait_steps_beyond(&lab.page, &route, 10).await;
    assert_eq!(sim_state(&lab.page).await["yaw"], yaw, "no auto-orbit");
    click_element(&lab.page, &route, RESET).await;
    wait_text(&lab.page, TOGGLE, "Play").await;
    scroll_into_view(&lab.page, CANVAS).await;
    assert_still(&lab.page, "after reset").await;

    let bare = lab.open("?canvas_only=1").await;
    let before = sim_state(&lab.page).await;
    assert_still(&lab.page, &bare).await;
    js(&lab.page, "__paimlSim.triggerEvent('failover')").await;
    assert_still(&lab.page, &format!("{bare} after an event")).await;
    let steps = sim_state(&lab.page).await["steps"].clone();
    assert_eq!(steps, before["steps"], "{bare}: no steps");

    // A renderer that steps the stage itself still gets every frame.
    let stepped = lab.open("?canvas_only=1&manual_step=1").await;
    let before = sim_state(&lab.page).await;
    js(
        &lab.page,
        "for (let i = 0; i < 20; i++) __paimlSim.step(50)",
    )
    .await;
    let after = sim_state(&lab.page).await;
    let moved = after["steps"].as_u64() > before["steps"].as_u64();
    assert!(moved, "{stepped}: {before} {after}");
    assert_ne!(after["yaw"], before["yaw"], "{stepped}: the camera moves");
    lab.finish(&stepped).await;
}

async fn poster_hidden(page: &CdpPage) -> Option<String> {
    let el = page.find_element(POSTER).await.expect("poster");
    el.attribute("hidden").await.expect("poster attribute")
}

async fn overlay_style(page: &CdpPage) -> String {
    let el = page.find_element(OVERLAY).await.expect("overlay");
    el.attribute("style")
        .await
        .expect("style")
        .unwrap_or_default()
}

#[tokio::test]
async fn a_lost_webgl_context_shows_the_poster_and_recovers() {
    let lab = lab_session(1280, 900, false).await;
    let route = lab.open("").await;
    click_element(&lab.page, &route, TOGGLE).await;
    wait_text(&lab.page, TOGGLE, "Play").await;
    scroll_into_view(&lab.page, CANVAS).await;
    let get = "window.__gl = document.querySelector('canvas[data-sim-canvas]')\
               .getContext('webgl2').getExtension('WEBGL_lose_context')";
    js(&lab.page, get).await;
    js(&lab.page, "window.__gl.loseContext()").await;
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert_eq!(poster_hidden(&lab.page).await, None, "poster shown");
    let overlay = overlay_style(&lab.page).await;
    assert!(
        overlay.contains("display: none"),
        "labels hidden: {overlay}"
    );
    js(&lab.page, "window.__gl.restoreContext()").await;
    wait_poster_hidden(&lab.page, &route, POSTER, WAIT).await;
    let overlay = overlay_style(&lab.page).await;
    assert!(!overlay.contains("display: none"), "labels back: {overlay}");
    assert_scene_drawn(&lab.page, &route, LAB_LENS).await;
    lab.session.close().await;
}

#[tokio::test]
async fn the_printed_seed_is_the_seed_that_runs() {
    let lab = lab_session(1280, 900, false).await;
    let route = lab.open("?seed=77").await;
    for sel in [".sim-readouts", ".meta-grid"] {
        let text = wait_element_text(&lab.page, &route, sel, WAIT, |t| {
            t.to_lowercase().contains("seed")
        })
        .await;
        assert!(text.contains("77"), "{sel}: {text}");
        assert!(!text.contains("6010"), "{sel}: {text}");
    }
    lab.finish(&route).await;
}

#[tokio::test]
async fn scripted_events_keep_the_buttons_and_the_stage_in_step() {
    let lab = lab_session(1280, 900, false).await;
    let route = lab.open("").await;
    js(&lab.page, "__paimlSim.triggerEvent('failover')").await;
    wait_text(&lab.page, FAILOVER, "Recover AZ-1c").await;
    js(&lab.page, "__paimlSim.triggerEvent('recover')").await;
    wait_text(&lab.page, FAILOVER, "Trip AZ-1c Failover").await;
    js(&lab.page, "__paimlSim.triggerEvent('failover')").await;
    js(&lab.page, "__paimlSim.triggerEvent('reset')").await;
    wait_text(&lab.page, FAILOVER, "Trip AZ-1c Failover").await;
    lab.finish(&route).await;
}

#[tokio::test]
async fn the_bare_canvas_opens_and_resets_with_packets_in_flight() {
    let lab = lab_session(1920, 1080, false).await;
    let route = lab.open("?canvas_only=1&manual_step=1").await;
    assert_scene_drawn(&lab.page, &route, STAGE_LENS).await;
    let opened = sim_state(&lab.page).await["packets"].as_u64();
    assert!(opened > Some(0), "{route}: {opened:?} packets at the start");
    js(&lab.page, "__paimlSim.triggerEvent('reset')").await;
    let reset = sim_state(&lab.page).await["packets"].as_u64();
    assert_eq!(reset, opened, "{route}: packets after reset");
    lab.finish(&route).await;
}
