//! Browser check of N09 (`bootstrap-permutation-ci`): the page states the claim the kernel
//! computes, changes an input, and checks the new values that only the correct bootstrap and
//! shuffle give (apr-notebooks-001).
//!
//! The expected text was produced by the kernel's own evaluation of each spec; a wrong
//! resampling scheme, a wrong label shuffle or a wrong gap changes these numbers.

use site_e2e::{
    assert_canvas_non_blank, assert_no_network_or_console_errors, click_element,
    open_and_check_clean, scroll_into_view, wait_element_attr, wait_element_text, HeadlessSession,
    StaticSiteServer,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const ROUTE: &str = "/notebooks/bootstrap-permutation-ci/";
const CANVAS: &str = "canvas[data-notebook-preset]";
const ASSERTION: &str = "[data-nb-assertion]";
const TELEMETRY: &str = "[data-nb-telemetry]";
const WAIT: Duration = Duration::from_secs(10);

/// With the extra wait in place, both methods find the gap: 4.09 minutes, range 2.70 to 5.61,
/// and a shuffle p-value of 0.0010 (1 of 1000 shuffles is as far out).
const OK_TEXT: &str = "OK: both methods find a gap: 4.09 min, range 2.70 to 5.61, p = 0.0010";
/// With no extra wait, the gap is 1.09 minutes, the range includes zero, and p = 0.1818.
const FALSIFIED_TEXT: &str =
    "FALSIFIED: the methods do not both find a gap: 1.09 min, range -0.30 to 2.61, p = 0.1818";
/// Cycle View compares medians: the gap between medians is 4.45 minutes.
const MEDIAN_TEXT: &str = "OK: both methods find a gap: 4.45 min, range 2.20 to 6.50, p = 0.0010";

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

#[test]
fn the_digest_is_read_out_of_the_telemetry() {
    assert_eq!(digest("N09 | digest=abc | OK: fine"), Some("abc"));
    assert_eq!(digest("loading"), None);
}

#[tokio::test]
async fn shifting_the_gap_to_zero_changes_the_claim_and_its_numbers() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = session.open_page().await;
    open_and_check_clean(&page, &log, &srv, ROUTE).await;
    scroll_into_view(&page, CANVAS).await;
    wait_element_attr(
        &page,
        ROUTE,
        "[data-notebook-stage]",
        "data-stage-mounted",
        "1",
        WAIT,
    )
    .await;

    let shown = wait_element_text(&page, ROUTE, ASSERTION, WAIT, |t| t.starts_with("OK:")).await;
    assert_eq!(shown.trim(), OK_TEXT);
    let first = wait_element_text(&page, ROUTE, TELEMETRY, WAIT, |t| digest(t).is_some()).await;
    let first = digest(&first).expect("digest").to_string();
    assert_canvas_non_blank(&page, CANVAS, ROUTE).await;

    // Home is the lowest value of the shift slider: no extra wait for group B. The page
    // re-renders after each input, so a node handle held across that re-render goes stale
    // (CDP -32000). Re-query the control on every attempt until Home is accepted.
    let started = Instant::now();
    loop {
        if let Ok(el) = page.find_element("[data-nb-param=\"shift\"]").await {
            if el.focus().await.is_ok() && el.press_key("Home").await.is_ok() {
                break;
            }
        }
        assert!(
            started.elapsed() < WAIT,
            "{ROUTE}: shift control never accepted Home"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let shown = wait_element_text(&page, ROUTE, ASSERTION, WAIT, |t| {
        t.starts_with("FALSIFIED:")
    })
    .await;
    assert_eq!(shown.trim(), FALSIFIED_TEXT);
    let moved = wait_element_text(&page, ROUTE, TELEMETRY, WAIT, |t| {
        digest(t).is_some_and(|d| d != first)
    })
    .await;
    assert_ne!(digest(&moved), Some(first.as_str()));
    assert_canvas_non_blank(&page, CANVAS, ROUTE).await;

    // Repair puts the 3 minutes back.
    click_element(&page, ROUTE, "[data-nb-repair]").await;
    let shown = wait_element_text(&page, ROUTE, ASSERTION, WAIT, |t| t.starts_with("OK:")).await;
    assert_eq!(shown.trim(), OK_TEXT);

    // Cycle View switches the statistic to the median.
    click_element(&page, ROUTE, "[data-nb-scenario]").await;
    let shown = wait_element_text(&page, ROUTE, ASSERTION, WAIT, |t| t.starts_with("OK:")).await;
    assert_eq!(shown.trim(), MEDIAN_TEXT);

    assert_no_network_or_console_errors(&log, &srv, ROUTE);
    page.close().await.expect("close page");
    session.close().await;
}
