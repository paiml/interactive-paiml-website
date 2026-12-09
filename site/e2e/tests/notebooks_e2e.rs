//! Browser checks for the six `/notebooks/<slug>/` pages (apr-notebooks-001).
//!
//! The exported `.apr-nb.json` receipt carries the digest of every display list the
//! notebook drew, so the checks read what was plotted without reading pixels:
//! - display list: Run all reproduces it, the scenario button changes it, and
//!   toggling back or repairing after a falsification restores it exactly.
//! - resize: the plot stays visible, inside the page and undistorted at 768 and
//!   375 px, and a 375 px load draws its own mobile layout.

use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_non_blank, assert_no_horizontal_overflow, assert_no_network_or_console_errors,
    click_element, open_and_check_clean, scroll_into_view, set_viewport, wait_element_attr,
    wait_element_text, HeadlessSession, StaticSiteServer,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const SLUGS: [&str; 6] = [
    "anscombe-simpson-paradox",
    "bias-variance-regularization",
    "bls-cpi-seasonal-decomposition",
    "protein-kmer-gc-alignment",
    "rnaseq-volcano-differential-expr",
    "roc-pr-calibration-drift",
];
/// Its scenario button moves the fold-change threshold, which this plot does not draw:
/// the parameters change but the display list does not.
const PLOT_IGNORES_SCENARIO: &str = "rnaseq-volcano-differential-expr";
const CANVAS: &str = "canvas[data-notebook-preset]";
const STAGE: &str = "[data-notebook-stage]";
const ASSERTION: &str = "[data-nb-assertion]";
/// How many cells have run; only recomputing the notebook changes it.
const RUNS: &str = "[data-nb-kpi-exec]";
/// A notebook less than 540 CSS px wide draws a plot this tall; a wider one is shorter.
const NARROW_PLOT_HEIGHT: f64 = 460.0;
const WAIT: Duration = Duration::from_secs(10);

fn public_dir() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public");
    assert!(
        p.join("index.html").is_file(),
        "site/public/index.html missing — run site-prerender first"
    );
    p
}

/// Wait for Chrome to finish writing `path`, then return its bytes and delete it.
async fn take_download(path: &Path) -> Vec<u8> {
    let start = Instant::now();
    loop {
        // Chrome renames its partial file to the final name only when complete.
        let bytes = std::fs::read(path).unwrap_or_default();
        if !bytes.is_empty() {
            std::fs::remove_file(path).expect("delete read download");
            return bytes;
        }
        assert!(start.elapsed() < WAIT, "no download at {}", path.display());
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

/// What an exported receipt says was drawn, and from which parameters.
#[derive(Debug, PartialEq)]
struct Drawn {
    hash: String,
    params: String,
}

/// What was drawn after each button.
struct Transitions {
    first: Drawn,
    rerun: Drawn,
    scenario: Drawn,
    scenario_rerun: Drawn,
    back: Drawn,
    broken: Drawn,
    repaired: Drawn,
}

impl Transitions {
    /// The first rule the drawings break, if any.
    fn problem(&self, route: &str) -> Option<&'static str> {
        let scenario_drawn = !route.contains(PLOT_IGNORES_SCENARIO);
        [
            (
                self.rerun != self.first,
                "Run all redrew a different receipt",
            ),
            (
                self.scenario.params == self.first.params,
                "scenario kept the parameters",
            ),
            (
                scenario_drawn && self.scenario.hash == self.first.hash,
                "scenario kept the plot",
            ),
            (
                self.scenario_rerun != self.scenario,
                "Run all lost the scenario",
            ),
            (self.back != self.first, "scenario back lost the plot"),
            (self.broken.hash == self.first.hash, "Falsify kept the plot"),
            (self.repaired != self.first, "Repair lost the plot"),
        ]
        .into_iter()
        .find_map(|(bad, why)| bad.then_some(why))
    }
}

/// Whether `drawn` (backing width over height) is the aspect ratio of a plot `shown_width`
/// CSS px wide laid out for a narrow screen, which is `NARROW_PLOT_HEIGHT` px tall.
fn is_narrow_layout(shown_width: f64, drawn: f64) -> bool {
    (drawn * NARROW_PLOT_HEIGHT / shown_width - 1.0).abs() < 0.03
}

/// One open notebook page.
struct Notebook<'a> {
    page: &'a CdpPage,
    route: &'a str,
    receipt: PathBuf,
}

impl Notebook<'_> {
    /// Wait until the notebook has mounted and its own assertion holds, then open the file menu.
    async fn wait_ready(&self) {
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
        self.wait_assertion("OK:").await;
        self.click(".nb-file-menu > summary").await;
    }

    async fn click(&self, selector: &str) {
        click_element(self.page, self.route, selector).await;
    }

    async fn wait_assertion(&self, prefix: &str) {
        wait_element_text(self.page, self.route, ASSERTION, WAIT, |t| {
            t.trim().starts_with(prefix)
        })
        .await;
    }

    /// Export the receipt and read it back after checking `assertion_ok`.
    async fn export(&self, assertion_ok: bool) -> Drawn {
        self.click("[data-nb-act=\"exp-json\"]").await;
        let bytes = take_download(&self.receipt).await;
        let doc: serde_json::Value = serde_json::from_slice(&bytes).expect("receipt is JSON");
        assert_eq!(doc["assertion_ok"], assertion_ok, "{}: {doc}", self.route);
        let hashes = doc["display_list_hashes"].as_array().expect("hash list");
        assert_eq!(hashes.len(), 1, "{}: {doc}", self.route);
        let hash = hashes[0].as_str().expect("hash is text").to_string();
        assert!(
            hash.len() == 16 && hash.chars().all(|c| c.is_ascii_hexdigit()),
            "{}: bad display-list hash {hash}",
            self.route
        );
        Drawn {
            hash,
            params: doc["params"].to_string(),
        }
    }

    /// Wait until the execution counter satisfies `done`; return its text (like `#4`).
    async fn wait_runs(&self, done: impl Fn(&str) -> bool) -> String {
        wait_element_text(self.page, self.route, RUNS, WAIT, |t| {
            t.starts_with('#') && done(t)
        })
        .await
    }

    /// Click something that recomputes the notebook, prove from the execution counter
    /// that it did, then export. The assertion line alone would prove nothing: it
    /// already reads `OK:` before the click.
    async fn export_after_run(&self, selector: &str) -> Drawn {
        let before = self.wait_runs(|_| true).await;
        self.click(selector).await;
        self.wait_runs(|now| now != before).await;
        self.wait_assertion("OK:").await;
        self.export(true).await
    }

    /// Drive every display-list transition; return what the desktop page drew.
    async fn check_display_list(&self) -> Drawn {
        let first = self.export(true).await;
        let rerun = self.export_after_run("[data-nb-run-all]").await;
        let scenario = self.export_after_run("[data-nb-scenario]").await;
        let scenario_rerun = self.export_after_run("[data-nb-run-all]").await;
        let back = self.export_after_run("[data-nb-scenario]").await;
        self.click("[data-nb-falsify]").await;
        self.wait_assertion("FALSIFIED:").await;
        let broken = self.export(false).await;
        self.click("[data-nb-repair]").await;
        self.wait_assertion("OK:").await;
        let repaired = self.export(true).await;
        let seen = Transitions {
            first,
            rerun,
            scenario,
            scenario_rerun,
            back,
            broken,
            repaired,
        };
        assert_eq!(seen.problem(self.route), None, "{}", self.route);
        seen.first
    }

    async fn canvas_backing(&self, name: &str) -> f64 {
        let el = self.page.find_element(CANVAS).await.expect("canvas");
        let value = el.attribute(name).await.expect("read canvas attribute");
        value.and_then(|v| v.parse().ok()).expect("canvas size")
    }

    /// The plot is drawn, fits the page, and is shown at the aspect ratio it was drawn at.
    /// Returns the width it is shown at and that aspect ratio.
    async fn check_layout(&self, width: i64) -> (f64, f64) {
        let route = self.route;
        scroll_into_view(self.page, CANVAS).await;
        assert_canvas_non_blank(self.page, CANVAS, route).await;
        assert_no_horizontal_overflow(self.page, width as f64, route).await;
        let el = self.page.find_element(CANVAS).await.expect("canvas");
        let shown = el.bounding_box().await.expect("canvas box");
        let drawn = self.canvas_backing("width").await / self.canvas_backing("height").await;
        let ratio = shown.width / shown.height / drawn;
        assert!(
            (ratio - 1.0).abs() < 0.03,
            "{route} at {width}px: plot distorted, shown {}x{} but drawn at aspect {drawn:.3}",
            shown.width,
            shown.height
        );
        (shown.width, drawn)
    }
}

/// The drawings of a notebook that works.
fn working() -> Transitions {
    let drawn = |hash: &str, params: &str| Drawn {
        hash: hash.into(),
        params: params.into(),
    };
    Transitions {
        first: drawn("a", "1"),
        rerun: drawn("a", "1"),
        scenario: drawn("b", "2"),
        scenario_rerun: drawn("b", "2"),
        back: drawn("a", "1"),
        broken: drawn("c", "3"),
        repaired: drawn("a", "1"),
    }
}

#[test]
fn each_broken_button_is_reported() {
    assert_eq!(working().problem("/notebooks/x/"), None);
    type Break = (fn(&mut Transitions), &'static str);
    let breaks: [Break; 7] = [
        (
            |t| t.rerun.hash = "z".into(),
            "Run all redrew a different receipt",
        ),
        (
            |t| t.scenario.params = "1".into(),
            "scenario kept the parameters",
        ),
        (|t| t.scenario.hash = "a".into(), "scenario kept the plot"),
        (
            |t| t.scenario_rerun.hash = "a".into(),
            "Run all lost the scenario",
        ),
        (|t| t.back.hash = "b".into(), "scenario back lost the plot"),
        (|t| t.broken.hash = "a".into(), "Falsify kept the plot"),
        (|t| t.repaired.hash = "c".into(), "Repair lost the plot"),
    ];
    for (break_it, why) in breaks {
        let mut seen = working();
        break_it(&mut seen);
        assert_eq!(seen.problem("/notebooks/x/"), Some(why));
    }
    let mut volcano = working();
    volcano.scenario.hash = "a".into();
    volcano.scenario_rerun.hash = "a".into();
    assert_eq!(volcano.problem(PLOT_IGNORES_SCENARIO), None);
}

#[test]
fn only_the_narrow_layout_passes_as_narrow() {
    assert!(is_narrow_layout(343.0, 343.0 / NARROW_PLOT_HEIGHT));
    // The wide layout, 380 px tall, at the same width or scaled down from 900 px.
    assert!(!is_narrow_layout(343.0, 343.0 / 380.0));
    assert!(!is_narrow_layout(343.0, 900.0 / 380.0));
}

#[tokio::test]
async fn notebooks_redraw_exactly_and_survive_resize() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let downloads = std::env::temp_dir().join(format!("ipaiml-nb-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&downloads);
    std::fs::create_dir_all(&downloads).expect("create download dir");
    session.allow_downloads(&downloads).await;

    for slug in SLUGS {
        let route = format!("/notebooks/{slug}/");
        let (page, log) = session.open_page().await;
        let nb = Notebook {
            page: &page,
            route: &route,
            receipt: downloads.join(format!("{slug}.apr-nb.json")),
        };
        set_viewport(&page, 1440, 900, false).await;
        open_and_check_clean(&page, &log, &srv, &route).await;
        nb.wait_ready().await;
        nb.check_layout(1440).await;
        let desktop = nb.check_display_list().await;

        for (width, height, mobile) in [(768, 1024, false), (375, 812, true)] {
            set_viewport(&page, width, height, mobile).await;
            nb.check_layout(width).await;
        }

        open_and_check_clean(&page, &log, &srv, &route).await;
        nb.wait_ready().await;
        let (shown_width, drawn) = nb.check_layout(375).await;
        assert!(
            is_narrow_layout(shown_width, drawn),
            "{route}: loaded at 375px, the plot is {shown_width}px wide with aspect {drawn:.3}, not the narrow layout"
        );
        let mobile = nb.export(true).await;
        assert_ne!(
            mobile.hash, desktop.hash,
            "{route}: loaded at 375px, drew the same plot as at 1440px"
        );
        assert_no_network_or_console_errors(&log, &srv, &route);
        page.close().await.expect("close page");
    }
    session.close().await;
    let _ = std::fs::remove_dir_all(&downloads);
}
