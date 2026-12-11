//! Browser checks of every control of notebook N10 (`power-analysis-mde-curves`) on a
//! desktop and a phone. The telemetry line carries the digest of the plot, so each check
//! reads whether a control redrew the plot without reading pixels. The claim line carries
//! the sample size the formula gives, so some controls are also checked by that number.

use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_non_blank, assert_no_horizontal_overflow, assert_no_network_or_console_errors,
    click_element, open_and_check_clean, replace_textarea_text, scroll_into_view, set_viewport,
    wait_element_attr, wait_element_text, HeadlessSession, StaticSiteServer,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const ROUTE: &str = "/notebooks/power-analysis-mde-curves/";
const CANVAS: &str = "canvas[data-notebook-preset]";
const STAGE: &str = "[data-notebook-stage]";
const TELEMETRY: &str = "[data-nb-telemetry]";
const ASSERTION: &str = "[data-nb-assertion]";
const WAIT: Duration = Duration::from_secs(10);
/// Long enough for a control that does nothing to be caught doing nothing.
const SETTLE: Duration = Duration::from_millis(400);

/// The default spec: 80 in each group, a two-sided test at 5%, target 80%. The formula
/// gives 63 in each group (worked by hand in the kernel's tests).
const DEFAULT_TAKES: &str = "It takes 63 in each group";
/// Effect 1.00 with the other defaults: 16 in each group.
const FULL_EFFECT_TAKES: &str = "It takes 16 in each group";
/// One-sided test with the other defaults: 50 in each group.
const ONE_SIDED_TAKES: &str = "It takes 50 in each group";
/// Thirty people in each group cannot reach 80% power at this effect, so the claim fails.
const FAILING_SPEC: &str = "effect=0.50\nn=30\nalpha=0.05\ntarget=0.80\ntails=2";

fn public_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public")
}

/// One open N10 page.
struct Notebook<'a> {
    page: &'a CdpPage,
}

impl Notebook<'_> {
    async fn ready(&self) {
        scroll_into_view(self.page, CANVAS).await;
        wait_element_attr(self.page, ROUTE, STAGE, "data-stage-mounted", "1", WAIT).await;
        self.text(ASSERTION, |t| t.trim().starts_with("OK:")).await;
    }

    async fn click(&self, selector: &str) {
        click_element(self.page, ROUTE, selector).await;
    }

    async fn text(&self, selector: &str, done: impl Fn(&str) -> bool) -> String {
        wait_element_text(self.page, ROUTE, selector, WAIT, done).await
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

    /// Put the keyboard on `selector` and press `key`.
    async fn press(&self, selector: &str, key: &str) {
        let el = self.page.find_element(selector).await;
        let el = el.unwrap_or_else(|e| panic!("{ROUTE}: no {selector}: {e}"));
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
        assert!(moved, "{ROUTE}: {key} never redrew the plot");
        self.click("[data-nb-reset-params]").await;
        assert!(
            self.plot_changes(first, false).await,
            "{ROUTE}: Reset Params lost the plot after {key}"
        );
    }

    /// Press one end of `key` and wait for the claim to carry `takes`, the sample size only
    /// the formula gives at that setting. Reset puts the defaults back.
    async fn control_gives(&self, key: &str, press: &str, takes: &str) {
        let selector = format!("[data-nb-param=\"{key}\"]");
        self.press(&selector, press).await;
        self.text(ASSERTION, |t| t.contains(takes)).await;
        self.click("[data-nb-reset-params]").await;
        self.text(ASSERTION, |t| t.contains(DEFAULT_TAKES)).await;
    }

    /// The default claim carries the sample size the formula gives, and a spec typed into
    /// the code box is the one that is applied.
    async fn check_claim_and_spec(&self) {
        let claim = self.text(ASSERTION, |t| t.contains(DEFAULT_TAKES)).await;
        assert!(claim.contains(DEFAULT_TAKES), "{ROUTE}: claim was {claim}");
        let first = self.plot().await;
        replace_textarea_text(self.page, ROUTE, "[data-nb-spec]", FAILING_SPEC).await;
        self.click("[data-nb-apply]").await;
        self.text(ASSERTION, |t| t.trim().starts_with("FALSIFIED:"))
            .await;
        self.click("[data-nb-reset-params]").await;
        self.text(ASSERTION, |t| t.trim().starts_with("OK:")).await;
        assert!(self.plot_changes(&first, false).await, "{ROUTE}");
    }
}

/// The plot digest in a telemetry line.
fn digest(telemetry: &str) -> String {
    let after = telemetry.split("digest=").nth(1).unwrap_or("");
    after.split_whitespace().next().unwrap_or("").to_string()
}

#[test]
fn the_digest_is_read_from_the_telemetry() {
    assert_eq!(digest("N10 | digest=0a1b | OK: yes"), "0a1b");
    assert_eq!(digest("N10"), "");
}

async fn drive(width: i64, height: i64, mobile: bool) {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    set_viewport(&page, width, height, mobile).await;
    open_and_check_clean(&page, &log, &srv, ROUTE).await;
    let nb = Notebook { page: &page };
    nb.ready().await;
    assert_canvas_non_blank(&page, CANVAS, ROUTE).await;
    let first = nb.plot().await;
    for key in ["effect", "n", "alpha", "target"] {
        nb.control_redraws(key, ["End", "Home"], &first).await;
    }
    nb.control_redraws("tails", ["ArrowDown", "ArrowUp"], &first)
        .await;
    nb.control_gives("effect", "End", FULL_EFFECT_TAKES).await;
    // Options run 1 (One Direction) then 2 (Either Direction), and the default is 2, the last
    // one, so ArrowDown does nothing; ArrowUp reaches 1.
    nb.control_gives("tails", "ArrowUp", ONE_SIDED_TAKES).await;
    nb.check_claim_and_spec().await;
    assert_no_horizontal_overflow(&page, width as f64, ROUTE).await;
    assert_no_network_or_console_errors(&log, &srv, ROUTE);
    page.close().await.expect("close page");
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
