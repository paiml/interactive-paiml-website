//! Browser checks for every control on the notebooks N15 to N18, at desktop and phone size.
//!
//! `notebooks_e2e.rs` drives the buttons every notebook shares. This file drives what is
//! particular to these four: each slider and menu, moved with the keyboard as a reader
//! would, and the drag that picks out part of the plot. Each must redraw the plot.
//!
//! Phone checks run at 375x812 and 390x844. Set `E2E_SCREENSHOT_DIR` to keep a picture
//! of each page.

use chromiumoxide::cdp::browser_protocol::input::{
    DispatchMouseEventParams, DispatchMouseEventType, MouseButton,
};
use chromiumoxide::cdp::browser_protocol::page::{GetLayoutMetricsParams, Viewport};
use chromiumoxide::element::Element;
use chromiumoxide::page::{Page as CdpPage, ScreenshotParams};
use site_e2e::{
    assert_canvas_non_blank, assert_no_horizontal_overflow, assert_no_network_or_console_errors,
    click_element, open_and_check_clean, scroll_into_view, set_viewport, wait_element_attr,
    wait_element_text, HeadlessSession, StaticSiteServer,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// Each page, with the keys of its sliders and menus.
const PAGES: [(&str, &[&str]); 4] = [
    (
        "decision-tree-gini-entropy-pruning",
        &["criterion", "max_depth", "alpha", "flip"],
    ),
    (
        "logistic-log-loss-calibration",
        &["view", "sharpen", "cal_shift", "slope"],
    ),
    (
        "michaelis-menten-enzyme-kinetics",
        &["state", "low_scale", "min_conc", "view"],
    ),
    (
        "hardy-weinberg-wright-fisher-drift",
        &["middle", "pop_size", "generations", "advantage", "view"],
    ),
];
const CANVAS: &str = "canvas[data-notebook-preset]";
const STAGE: &str = "[data-notebook-stage]";
const RUNS: &str = "[data-nb-kpi-exec]";
const SELECTION: &str = "[data-nb-kpi-sel]";
const ASSERTION: &str = "[data-nb-assertion]";
const FILE_MENU: &str = ".nb-file-menu > summary";
const WAIT: Duration = Duration::from_secs(10);

struct Notebook<'a> {
    page: &'a CdpPage,
    route: String,
    slug: &'a str,
    downloads: &'a Path,
}

impl Notebook<'_> {
    async fn text(&self, selector: &str, done: impl Fn(&str) -> bool) -> String {
        wait_element_text(self.page, &self.route, selector, WAIT, done).await
    }

    async fn click(&self, selector: &str) {
        click_element(self.page, &self.route, selector).await;
    }

    async fn element(&self, selector: &str) -> Element {
        let found = self.page.find_element(selector).await;
        found.unwrap_or_else(|e| panic!("{}: no {selector}: {e}", self.route))
    }

    async fn wait_ready(&self) {
        scroll_into_view(self.page, CANVAS).await;
        let (attr, on) = ("data-stage-mounted", "1");
        wait_element_attr(self.page, &self.route, STAGE, attr, on, WAIT).await;
        self.text(ASSERTION, |t| t.trim().starts_with("OK:")).await;
    }

    /// The digest of the plot on show, from the exported receipt. The file menu is shut
    /// again after: open, it sits over the page on a phone.
    async fn plot(&self) -> String {
        let path = self.downloads.join(format!("{}.apr-nb.json", self.slug));
        self.click(FILE_MENU).await;
        self.click("[data-nb-act=\"exp-json\"]").await;
        self.click(FILE_MENU).await;
        let start = Instant::now();
        loop {
            let bytes = std::fs::read(&path).unwrap_or_default();
            if !bytes.is_empty() {
                std::fs::remove_file(&path).expect("delete read download");
                let doc: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
                let hash = doc["display_list_hashes"][0].as_str().expect("plot digest");
                return hash.to_string();
            }
            assert!(start.elapsed() < WAIT, "{}: receipt never came", self.route);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Put every parameter back and check the first plot returns.
    async fn repair(&self, first: &str, after: &str) {
        let before = self.text(RUNS, |t| t.starts_with('#')).await;
        self.click("[data-nb-repair]").await;
        self.text(RUNS, |t| t != before).await;
        let route = &self.route;
        assert_eq!(self.plot().await, first, "{route}: Repair after {after}");
    }

    /// Move one slider or menu by keyboard: the plot must change.
    async fn check_control(&self, key: &str, first: &str) {
        let selector = format!("[data-nb-param=\"{key}\"]");
        let el = self.element(&selector).await;
        let attr = |name: &'static str| el.attribute(name);
        let max = attr("max").await.expect("read max");
        let value = attr("value").await.expect("read value");
        let press = match (max.is_some(), max == value) {
            (false, _) => "ArrowDown",
            (true, true) => "Home",
            (true, false) => "End",
        };
        let before = self.text(RUNS, |t| t.starts_with('#')).await;
        el.scroll_into_view().await.expect("scroll to control");
        el.focus().await.expect("focus control");
        el.press_key(press).await.expect("press key");
        self.text(RUNS, |t| t != before).await;
        let route = &self.route;
        assert_ne!(self.plot().await, first, "{route}: {key} kept the plot");
        self.repair(first, key).await;
    }

    async fn mouse(&self, kind: DispatchMouseEventType, (x, y): (f64, f64)) {
        let event = DispatchMouseEventParams::builder()
            .r#type(kind)
            .x(x)
            .y(y)
            .button(MouseButton::Left)
            .buttons(1)
            .click_count(1)
            .build()
            .expect("mouse event");
        self.page.execute(event).await.expect("send mouse event");
    }

    /// Drag a box over the left part of the plot, as `Mode` allows: only some rows stay.
    async fn check_drag(&self, first: &str) {
        self.click("[data-nb-mode]").await;
        scroll_into_view(self.page, CANVAS).await;
        let all = self.text(SELECTION, |_| true).await;
        let canvas = self.element(CANVAS).await;
        let shown = canvas.bounding_box().await.expect("canvas box");
        let at = |fx: f64| (shown.x + shown.width * fx, shown.y + shown.height * 0.5);
        use DispatchMouseEventType::{MouseMoved, MousePressed, MouseReleased};
        self.mouse(MouseMoved, at(0.02)).await;
        self.mouse(MousePressed, at(0.02)).await;
        self.mouse(MouseMoved, at(0.2)).await;
        self.mouse(MouseMoved, at(0.3)).await;
        self.mouse(MouseReleased, at(0.3)).await;
        self.text(SELECTION, |t| t != all).await;
        let route = &self.route;
        assert_ne!(self.plot().await, first, "{route}: the drag kept the plot");
    }

    async fn picture(&self, name: &str) {
        let Some(dir) = std::env::var_os("E2E_SCREENSHOT_DIR") else {
            return;
        };
        // A raw capture: `full_page` would change the viewport the next page opens with.
        let metrics = self.page.execute(GetLayoutMetricsParams::default()).await;
        let size = &metrics.expect("layout metrics").result.css_content_size;
        let clip = Viewport {
            x: 0.0,
            y: 0.0,
            width: size.width,
            height: size.height,
            scale: 1.0,
        };
        let shot = ScreenshotParams::builder()
            .clip(clip)
            .capture_beyond_viewport(true)
            .build();
        let png = self.page.screenshot(shot).await.expect("screenshot");
        let out = PathBuf::from(dir).join(format!("{}-{name}.png", self.slug));
        std::fs::write(out, png).expect("save screenshot");
    }

    /// The plot is drawn and nothing is wider than the page.
    async fn check_layout(&self, width: i64, name: &str) {
        scroll_into_view(self.page, CANVAS).await;
        assert_canvas_non_blank(self.page, CANVAS, &self.route).await;
        assert_no_horizontal_overflow(self.page, width as f64, &self.route).await;
        self.picture(name).await;
    }
}

#[tokio::test]
async fn every_control_redraws_the_plot_on_desktop_and_phone() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public");
    let srv = StaticSiteServer::start(root).await;
    let session = HeadlessSession::launch().await;
    let downloads = std::env::temp_dir().join(format!("ipaiml-n15-{}", std::process::id()));
    std::fs::create_dir_all(&downloads).expect("create download dir");
    session.allow_downloads(&downloads).await;

    for (slug, keys) in PAGES {
        for (width, height, mobile) in [(1280, 1000, false), (375, 812, true), (390, 844, true)] {
            let (page, log) = session.open_page().await;
            let route = format!("/notebooks/{slug}/");
            set_viewport(&page, width, height, mobile).await;
            open_and_check_clean(&page, &log, &srv, &route).await;
            let nb = Notebook {
                page: &page,
                route: format!("{route} at {width}px"),
                slug,
                downloads: &downloads,
            };
            nb.wait_ready().await;
            nb.check_layout(width, &format!("{width}")).await;
            let controls = page.find_elements("[data-nb-param]").await;
            let found = controls.expect("find controls").len();
            assert_eq!(found, keys.len(), "{}: a control is untested", nb.route);
            let first = nb.plot().await;
            for key in keys {
                nb.check_control(key, &first).await;
            }
            nb.check_drag(&first).await;
            nb.check_layout(width, &format!("{width}-drag")).await;
            assert_no_network_or_console_errors(&log, &srv, &nb.route);
            page.close().await.expect("close page");
        }
    }
    session.close().await;
    let _ = std::fs::remove_dir_all(&downloads);
}
