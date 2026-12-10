//! Browser checks of every slider, menu and plot button on notebooks N11-N14, on a
//! desktop and a phone (apr-notebooks-001).
//!
//! The page shows the digest of the plot it drew, so each check reads off whether a
//! control redrew the plot, and whether undoing it drew the first plot again.

use chromiumoxide::cdp::browser_protocol::input::{
    DispatchMouseEventParams, DispatchMouseEventType, MouseButton,
};
use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_non_blank, assert_no_horizontal_overflow, assert_no_network_or_console_errors,
    click_element, open_and_check_clean, scroll_into_view, set_viewport, wait_element_attr,
    wait_element_text, HeadlessSession, StaticSiteServer,
};
use std::path::PathBuf;
use std::time::Duration;

const CANVAS: &str = "canvas[data-notebook-preset]";
const ASSERTION: &str = "[data-nb-assertion]";
const TELEMETRY: &str = "[data-nb-telemetry]";
const SELECTION: &str = "[data-nb-kpi-sel]";
const WAIT: Duration = Duration::from_secs(10);

/// One notebook page: its slug, and each slider with the verdict that pressing `go` on it
/// must give, and the keys that do it and undo it.
struct Page {
    slug: &'static str,
    menu: &'static str,
    sliders: &'static [Slider],
}

type Slider = (&'static str, &'static str, (&'static str, &'static str));

/// One step up, and back.
const STEP: (&str, &str) = ("ArrowRight", "ArrowLeft");
/// All the way up, and back to a default that is the lowest value.
const FAR: (&str, &str) = ("End", "Home");

const PAGES: [Page; 4] = [
    Page {
        slug: "pca-scree-loadings-biplot",
        menu: "scale",
        sliders: &[
            ("unit", "OK:", STEP),
            ("noise", "OK:", STEP),
            ("tilt", "FALSIFIED:", STEP),
        ],
    },
    Page {
        slug: "kmeans-elbow-silhouette-drift",
        menu: "init",
        sliders: &[
            ("k", "OK:", STEP),
            ("spread", "OK:", STEP),
            ("shift", "FALSIFIED:", STEP),
        ],
    },
    Page {
        slug: "gradient-descent-momentum-adam",
        menu: "surface",
        sliders: &[
            ("kappa", "OK:", STEP),
            ("step", "OK:", STEP),
            ("momentum", "OK:", STEP),
            ("adam", "OK:", STEP),
        ],
    },
    Page {
        slug: "conformal-prediction-intervals",
        menu: "method",
        sliders: &[
            ("alpha", "OK:", STEP),
            ("calib", "OK:", STEP),
            ("noise", "OK:", STEP),
            // A lift of 0.10 misses the promise by only 0.1 points, so lift it by 2.00.
            ("shift", "FALSIFIED:", FAR),
        ],
    },
];

fn public_dir() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public");
    assert!(
        p.join("index.html").is_file(),
        "site/public/index.html missing — run site-prerender first"
    );
    p
}

/// The plot digest inside a line of telemetry.
fn digest(telemetry: &str) -> Option<&str> {
    telemetry.split("digest=").nth(1)?.split(' ').next()
}

/// One open notebook page.
struct Notebook<'a> {
    page: &'a CdpPage,
    route: &'a str,
    /// The digest of the plot the page drew first.
    first: String,
}

impl<'a> Notebook<'a> {
    async fn ready(page: &'a CdpPage, route: &'a str) -> Self {
        scroll_into_view(page, CANVAS).await;
        wait_element_attr(
            page,
            route,
            "[data-notebook-stage]",
            "data-stage-mounted",
            "1",
            WAIT,
        )
        .await;
        let shown = wait_element_text(page, route, TELEMETRY, WAIT, |t| {
            digest(t).is_some_and(|d| d.len() == 16)
        })
        .await;
        let first = digest(&shown).expect("digest").to_string();
        Self { page, route, first }
    }

    async fn click(&self, selector: &str) {
        click_element(self.page, self.route, selector).await;
    }

    /// Wait for a plot that is, or is not, the first one, with the verdict given.
    async fn wait_plot(&self, first: bool, verdict: &str) {
        wait_element_text(self.page, self.route, TELEMETRY, WAIT, |t| {
            (digest(t) == Some(self.first.as_str())) == first
        })
        .await;
        wait_element_text(self.page, self.route, ASSERTION, WAIT, |t| {
            t.trim().starts_with(verdict)
        })
        .await;
    }

    /// Focus parameter control `key` and press `pressed` on it.
    async fn press(&self, key: &str, pressed: &str) {
        let selector = format!("[data-nb-param=\"{key}\"]");
        let el = self.page.find_element(selector).await.expect("control");
        el.focus().await.expect("focus control");
        el.press_key(pressed).await.expect("press key");
    }

    /// Pressing `go` on `key` changes the plot and gives `verdict`; `back` undoes it.
    async fn check_control(&self, key: &str, (go, back): (&str, &str), verdict: &str) {
        println!("{} {key}", self.route);
        self.press(key, go).await;
        self.wait_plot(false, verdict).await;
        assert_canvas_non_blank(self.page, CANVAS, self.route).await;
        self.press(key, back).await;
        self.wait_plot(true, "OK:").await;
    }

    async fn check_plot_buttons(&self) {
        self.click("[data-nb-scenario]").await;
        self.wait_plot(false, "OK:").await;
        self.click("[data-nb-scenario]").await;
        self.wait_plot(true, "OK:").await;
        self.click("[data-nb-falsify]").await;
        self.wait_plot(false, "FALSIFIED:").await;
        self.click("[data-nb-repair]").await;
        self.wait_plot(true, "OK:").await;
    }

    async fn mouse(&self, kind: DispatchMouseEventType, x: f64, y: f64) {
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

    /// Drag across the plot between two shares of its width.
    async fn drag(&self, from: f64, to: f64) {
        scroll_into_view(self.page, CANVAS).await;
        let el = self.page.find_element(CANVAS).await.expect("canvas");
        let b = el.bounding_box().await.expect("canvas box");
        let y = b.y + b.height * 0.3;
        let (x0, x1) = (b.x + b.width * from, b.x + b.width * to);
        self.mouse(DispatchMouseEventType::MousePressed, x0, y)
            .await;
        self.mouse(DispatchMouseEventType::MouseMoved, x1, y).await;
        self.mouse(DispatchMouseEventType::MouseReleased, x1, y)
            .await;
    }

    /// Brushing picks out some rows and redraws; a click without a drag picks all again.
    async fn check_brush(&self) {
        let picked_all = |t: &str| t.split_once('/').is_some_and(|(some, all)| some == all);
        self.click("[data-nb-mode]").await;
        self.drag(0.1, 0.4).await;
        wait_element_text(self.page, self.route, SELECTION, WAIT, |t| !picked_all(t)).await;
        self.wait_plot(false, "OK:").await;
        self.drag(0.5, 0.5).await;
        wait_element_text(self.page, self.route, SELECTION, WAIT, picked_all).await;
        self.wait_plot(true, "OK:").await;
    }

    /// Both ends of every slider give a verdict and keep the page within the screen; Reset
    /// Params brings the first plot back.
    async fn check_extremes(&self, sliders: &[Slider], width: i64) {
        for end in ["Home", "End"] {
            for (key, _, _) in sliders {
                self.press(key, end).await;
            }
            wait_element_text(self.page, self.route, ASSERTION, WAIT, |t| {
                t.starts_with("OK:") || t.starts_with("FALSIFIED:")
            })
            .await;
            assert_canvas_non_blank(self.page, CANVAS, self.route).await;
            assert_no_horizontal_overflow(self.page, width as f64, self.route).await;
        }
        self.click("[data-nb-reset-params]").await;
        self.wait_plot(true, "OK:").await;
    }
}

#[test]
fn the_digest_is_read_out_of_the_telemetry() {
    assert_eq!(digest("N11 | k=1 | digest=abc | OK: fine"), Some("abc"));
    assert_eq!(digest("loading"), None);
}

#[tokio::test]
async fn every_control_of_n11_to_n14_works_on_desktop_and_phone() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    for Page {
        slug,
        menu,
        sliders,
    } in PAGES
    {
        let route = format!("/notebooks/{slug}/");
        for (width, height, mobile) in [(1280, 1000, false), (375, 812, true)] {
            let (page, log) = session.open_page().await;
            set_viewport(&page, width, height, mobile).await;
            open_and_check_clean(&page, &log, &srv, &route).await;
            let nb = Notebook::ready(&page, &route).await;
            nb.check_control(menu, ("ArrowDown", "ArrowUp"), "OK:")
                .await;
            for &(key, verdict, keys) in sliders {
                nb.check_control(key, keys, verdict).await;
            }
            nb.check_plot_buttons().await;
            nb.check_brush().await;
            nb.check_extremes(sliders, width).await;
            assert_no_network_or_console_errors(&log, &srv, &route);
            page.close().await.expect("close page");
        }
    }
    session.close().await;
}
