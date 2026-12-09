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
        let h0 = self.export(true).await;
        let route = self.route;
        let rerun = self.export_after_run("[data-nb-run-all]").await;
        assert_eq!(rerun, h0, "{route}: Run all redrew a different plot");
        let scenario = self.export_after_run("[data-nb-scenario]").await;
        assert_ne!(scenario.params, h0.params, "{route}: scenario did nothing");
        if !route.contains(PLOT_IGNORES_SCENARIO) {
            assert_ne!(scenario.hash, h0.hash, "{route}: scenario kept the plot");
        }
        let rerun = self.export_after_run("[data-nb-run-all]").await;
        assert_eq!(rerun, scenario, "{route}: Run all lost the scenario");
        let back = self.export_after_run("[data-nb-scenario]").await;
        assert_eq!(
            back, h0,
            "{route}: toggling the scenario back lost the plot"
        );
        self.click("[data-nb-falsify]").await;
        self.wait_assertion("FALSIFIED:").await;
        self.export(false).await;
        self.click("[data-nb-repair]").await;
        self.wait_assertion("OK:").await;
        let repaired = self.export(true).await;
        assert_eq!(repaired, h0, "{route}: Repair did not restore the plot");
        h0
    }

    async fn canvas_backing(&self, name: &str) -> f64 {
        let el = self.page.find_element(CANVAS).await.expect("canvas");
        let value = el.attribute(name).await.expect("read canvas attribute");
        value.and_then(|v| v.parse().ok()).expect("canvas size")
    }

    /// The plot is drawn, fits the page, and is shown at the aspect ratio it was drawn at.
    async fn check_layout(&self, width: i64) {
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
    }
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
        nb.check_layout(375).await;
        let mobile = nb.export(true).await;
        assert_ne!(
            mobile.hash, desktop.hash,
            "{route}: 375px drew the desktop layout"
        );
        assert_no_network_or_console_errors(&log, &srv, &route);
        page.close().await.expect("close page");
    }
    session.close().await;
    let _ = std::fs::remove_dir_all(&downloads);
}
