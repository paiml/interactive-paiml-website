//! Every control of the statistics notebooks (`N07-N10`), driven by keyboard and mouse at
//! desktop and phone size. The telemetry line carries the digest of the plot, so the checks
//! read what was drawn without reading pixels.

use chromiumoxide::cdp::browser_protocol::input::{
    DispatchMouseEventParams, DispatchMouseEventType, MouseButton,
};
use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_non_blank, assert_no_horizontal_overflow, assert_no_network_or_console_errors,
    click_element, open_and_check_clean, replace_textarea_text, scroll_into_view, set_viewport,
    wait_element_attr, wait_element_text, HeadlessSession, StaticSiteServer,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const CANVAS: &str = "canvas[data-notebook-preset]";
const STAGE: &str = "[data-notebook-stage]";
const TELEMETRY: &str = "[data-nb-telemetry]";
const ASSERTION: &str = "[data-nb-assertion]";
const SELECTED: &str = "[data-nb-kpi-sel]";
const ROWS: &str = "[data-nb-table] tr";
const WAIT: Duration = Duration::from_secs(10);
/// Long enough for a control that does nothing to be caught doing nothing.
const SETTLE: Duration = Duration::from_millis(400);

/// Each page with its sliders and menus, and a spec that its own claim does not survive.
struct Case {
    slug: &'static str,
    sliders: &'static [&'static str],
    menu: &'static str,
    failing_spec: &'static str,
}

const CASES: [Case; 4] = [
    Case {
        slug: "bayesian-ab-beta-binomial",
        sliders: &["rate_a", "rate_b", "visitors"],
        menu: "prior",
        failing_spec: "rate_a=0.10\nrate_b=0.05\nvisitors=40\nprior=0",
    },
    Case {
        slug: "kaplan-meier-logrank-survival",
        sliders: &["horizon", "alpha"],
        menu: "weight",
        failing_spec: "horizon=2\nalpha=0.01\nweight=0",
    },
    Case {
        slug: "bootstrap-permutation-ci",
        sliders: &["shift", "reps", "level"],
        menu: "stat",
        failing_spec: "shift=0.00\nreps=500\nlevel=0.99\nstat=0",
    },
    Case {
        slug: "power-analysis-mde-curves",
        sliders: &["effect", "n", "alpha", "target"],
        menu: "tails",
        failing_spec: "effect=0.20\nn=20\nalpha=0.05\ntarget=0.80\ntails=2",
    },
];

fn public_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public")
}

/// One open notebook page.
struct Notebook<'a> {
    page: &'a CdpPage,
    route: &'a str,
}

impl Notebook<'_> {
    async fn ready(&self) {
        scroll_into_view(self.page, CANVAS).await;
        wait_element_attr(
            self.page,
            self.route,
            STAGE,
            "data-stage-mounted",
            "1",
            WAIT,
        )
        .await;
        self.verdict("OK:").await;
    }

    async fn click(&self, selector: &str) {
        click_element(self.page, self.route, selector).await;
    }

    async fn verdict(&self, prefix: &str) -> String {
        self.text(ASSERTION, |t| t.trim().starts_with(prefix)).await
    }

    async fn text(&self, selector: &str, done: impl Fn(&str) -> bool) -> String {
        wait_element_text(self.page, self.route, selector, WAIT, done).await
    }

    async fn plot(&self) -> String {
        digest(&self.text(TELEMETRY, |t| t.contains("digest=")).await)
    }

    /// Wait for the plot to differ from (`true`) or equal (`false`) `old`.
    async fn plot_changes(&self, old: &str, differs: bool) -> bool {
        let start = Instant::now();
        while (self.plot().await != old) != differs {
            if start.elapsed() > SETTLE * 5 {
                return false;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        true
    }

    async fn rows(&self) -> usize {
        let found = self.page.find_elements(ROWS).await;
        found.map_or(0, |r| r.len())
    }

    async fn wait_rows(&self, what: &str, done: impl Fn(usize) -> bool) -> usize {
        let start = Instant::now();
        loop {
            let n = self.rows().await;
            if done(n) {
                return n;
            }
            assert!(start.elapsed() < WAIT, "{}: {what}: {n} rows", self.route);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Put the keyboard on `selector` and press `key`.
    async fn press(&self, selector: &str, key: &str) {
        let el = self.page.find_element(selector).await;
        let el = el.unwrap_or_else(|e| panic!("{}: no {selector}: {e}", self.route));
        el.scroll_into_view().await.expect("scroll to control");
        el.focus().await.expect("focus control");
        el.press_key(key).await.expect("press key");
    }

    /// One end of the control, or the other, must redraw the plot. Reset puts it back.
    async fn control_redraws(&self, key: &str, presses: [&str; 2], first: &str) {
        let selector = format!("[data-nb-param=\"{key}\"]");
        let mut moved = false;
        for press in presses {
            self.press(&selector, press).await;
            moved = moved || self.plot_changes(first, true).await;
        }
        assert!(moved, "{}: {key} never redrew the plot", self.route);
        self.click("[data-nb-reset-params]").await;
        assert!(
            self.plot_changes(first, false).await,
            "{}: Reset Params lost the plot after {key}",
            self.route
        );
    }

    async fn check_controls(&self, case: &Case) {
        let first = self.plot().await;
        for key in case.sliders {
            self.control_redraws(key, ["End", "Home"], &first).await;
        }
        self.control_redraws(case.menu, ["ArrowDown", "ArrowUp"], &first)
            .await;
    }

    /// The parameter form and the code box take turns, and a spec typed there is used.
    async fn check_spec(&self, case: &Case) {
        for (view, form, code) in [
            ("code", false, true),
            ("form", true, false),
            ("both", true, true),
        ] {
            self.click(&format!("[data-nb-param-view=\"{view}\"]"))
                .await;
            for (el, shown) in [("form", form), ("code", code)] {
                self.wait_shown(&format!("[data-nb-param-{el}]"), shown)
                    .await;
            }
        }
        let first = self.plot().await;
        replace_textarea_text(self.page, self.route, "[data-nb-spec]", case.failing_spec).await;
        self.click("[data-nb-apply]").await;
        self.verdict("FALSIFIED:").await;
        self.click("[data-nb-reset-params]").await;
        self.verdict("OK:").await;
        assert!(self.plot_changes(&first, false).await, "{}", self.route);
    }

    async fn wait_shown(&self, selector: &str, shown: bool) {
        let start = Instant::now();
        loop {
            let el = self.page.find_element(selector).await.expect("part");
            let hidden = el.attribute("hidden").await.expect("hidden").is_some();
            if hidden != shown {
                return;
            }
            assert!(start.elapsed() < WAIT, "{}: {selector}", self.route);
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
    }

    /// Drag a box over the plot in Brush mode: some rows are selected and the plot follows.
    async fn check_brush(&self) {
        let first = self.plot().await;
        let before = self.text(SELECTED, |t| t.contains('/')).await;
        let mode = "[data-nb-mode]";
        self.text(mode, |t| t.contains("Pan")).await;
        for _ in 0..3 {
            if self.text(mode, |_| true).await.contains("Brush") {
                break;
            }
            self.click(mode).await;
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        self.text(mode, |t| t.contains("Brush")).await;
        self.drag().await;
        self.text(SELECTED, |t| t != before && !t.starts_with("0/"))
            .await;
        assert!(
            self.plot_changes(&first, true).await,
            "{}: brushing changed nothing",
            self.route
        );
    }

    async fn drag(&self) {
        scroll_into_view(self.page, CANVAS).await;
        let el = self.page.find_element(CANVAS).await.expect("canvas");
        let b = el.bounding_box().await.expect("canvas box");
        let at = |fx: f64, fy: f64| (b.x + b.width * fx, b.y + b.height * fy);
        let (from, to) = (at(0.15, 0.3), at(0.45, 0.7));
        for (kind, (x, y)) in [
            (DispatchMouseEventType::MousePressed, from),
            (DispatchMouseEventType::MouseMoved, at(0.3, 0.5)),
            (DispatchMouseEventType::MouseMoved, to),
            (DispatchMouseEventType::MouseReleased, to),
        ] {
            let event = DispatchMouseEventParams::builder()
                .r#type(kind)
                .x(x)
                .y(y)
                .button(MouseButton::Left)
                .buttons(1)
                .click_count(1)
                .build()
                .expect("mouse event");
            self.page.execute(event).await.expect("drag on plot");
        }
    }

    /// The table narrows to a search, sorts by a column, and empties with the outputs.
    async fn check_table(&self) {
        let all = self.wait_rows("table", |n| n > 1).await;
        self.press("[data-nb-df-search]", "9").await;
        let found = self.wait_rows("search", |n| n < all).await;
        assert!(found > 0, "{}: no row has a 9", self.route);
        self.press("[data-nb-df-search]", "Backspace").await;
        self.wait_rows("search cleared", |n| n == all).await;
        for order in ["[ASC]", "[DESC]"] {
            self.click("[data-nb-sort-col=\"0\"]").await;
            self.text("[data-nb-sort-col=\"0\"]", |t| t.contains(order))
                .await;
        }
        self.click("[data-nb-clear-outputs]").await;
        self.wait_rows("outputs cleared", |n| n == 0).await;
        self.click("[data-nb-restart-run]").await;
        self.wait_rows("run again", |n| n == all).await;
    }

    /// Falsify fails the claim and says why; Repair mends it.
    async fn check_verdict(&self) {
        self.click("[data-nb-scenario]").await;
        self.click("[data-nb-scenario]").await;
        self.click("[data-nb-falsify]").await;
        self.verdict("FALSIFIED:").await;
        let status = "[data-nb-kpi-status]";
        self.text(status, |t| t == "FALSIFIED").await;
        self.click("[data-nb-repair]").await;
        self.verdict("OK:").await;
        self.text(status, |t| t == "OK").await;
    }
}

/// The plot digest in a telemetry line.
fn digest(telemetry: &str) -> String {
    let after = telemetry.split("digest=").nth(1).unwrap_or("");
    after.split_whitespace().next().unwrap_or("").to_string()
}

#[test]
fn the_digest_is_read_from_the_telemetry() {
    assert_eq!(digest("N07 | digest=0a1b | OK: yes"), "0a1b");
    assert_eq!(digest("N07"), "");
}

async fn drive(width: i64, height: i64, mobile: bool) {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    for case in &CASES {
        let route = format!("/notebooks/{}/", case.slug);
        let (page, log) = session.open_page().await;
        set_viewport(&page, width, height, mobile).await;
        open_and_check_clean(&page, &log, &srv, &route).await;
        let nb = Notebook {
            page: &page,
            route: &route,
        };
        nb.ready().await;
        assert_canvas_non_blank(&page, CANVAS, &route).await;
        nb.check_controls(case).await;
        nb.check_spec(case).await;
        nb.check_verdict().await;
        nb.check_table().await;
        nb.check_brush().await;
        assert_no_horizontal_overflow(&page, width as f64, &route).await;
        assert_no_network_or_console_errors(&log, &srv, &route);
        page.close().await.expect("close page");
    }
    session.close().await;
}

#[tokio::test]
async fn every_control_works_on_a_desktop() {
    drive(1280, 1000, false).await;
}

#[tokio::test]
async fn every_control_works_on_a_phone() {
    drive(375, 812, true).await;
}
