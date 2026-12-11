//! Browser check for notebook N19 (`codon-usage-rscu-bias`) at desktop and phone size.
//!
//! The one control, the GC3 slider, is moved by keyboard as a reader would. The plot must
//! redraw and the receipt's digest must change, then Repair must bring the first digest back.
//! Each page must also draw a plot that is not blank and never wider than the page.

use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_canvas_non_blank, assert_no_horizontal_overflow, assert_no_network_or_console_errors,
    click_element, open_and_check_clean, scroll_into_view, set_viewport, wait_element_attr,
    wait_element_text, HeadlessSession, StaticSiteServer,
};
use std::path::PathBuf;
use std::time::{Duration, Instant};

const SLUG: &str = "codon-usage-rscu-bias";
const CANVAS: &str = "canvas[data-notebook-preset]";
const STAGE: &str = "[data-notebook-stage]";
const RUNS: &str = "[data-nb-kpi-exec]";
const ASSERTION: &str = "[data-nb-assertion]";
const FILE_MENU: &str = ".nb-file-menu > summary";
const GC3: &str = "[data-nb-param=\"gc3\"]";
const WAIT: Duration = Duration::from_secs(10);

/// The digest of the plot on show, from the exported receipt.
async fn digest(page: &CdpPage, route: &str, downloads: &std::path::Path) -> String {
    let path = downloads.join(format!("{SLUG}.apr-nb.json"));
    click_element(page, route, FILE_MENU).await;
    click_element(page, route, "[data-nb-act=\"exp-json\"]").await;
    click_element(page, route, FILE_MENU).await;
    let start = Instant::now();
    loop {
        let bytes = std::fs::read(&path).unwrap_or_default();
        if !bytes.is_empty() {
            std::fs::remove_file(&path).expect("delete read download");
            let doc: serde_json::Value = serde_json::from_slice(&bytes).expect("JSON");
            let hash = doc["display_list_hashes"][0].as_str().expect("plot digest");
            return hash.to_string();
        }
        assert!(start.elapsed() < WAIT, "{route}: receipt never came");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
}

#[tokio::test]
async fn gc3_slider_redraws_the_codon_plot_on_desktop_and_phone() {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public");
    let srv = StaticSiteServer::start(root).await;
    let session = HeadlessSession::launch().await;
    let downloads = std::env::temp_dir().join(format!("ipaiml-n19-{}", std::process::id()));
    std::fs::create_dir_all(&downloads).expect("create download dir");
    session.allow_downloads(&downloads).await;

    for (width, height, mobile) in [(1280, 1000, false), (375, 812, true), (390, 844, true)] {
        let (page, log) = session.open_page().await;
        let route = format!("/notebooks/{SLUG}/");
        set_viewport(&page, width, height, mobile).await;
        open_and_check_clean(&page, &log, &srv, &route).await;
        let at = format!("{route} at {width}px");

        scroll_into_view(&page, CANVAS).await;
        wait_element_attr(&page, &at, STAGE, "data-stage-mounted", "1", WAIT).await;
        wait_element_text(&page, &at, ASSERTION, WAIT, |t| t.trim().starts_with("OK:")).await;
        assert_canvas_non_blank(&page, CANVAS, &at).await;
        assert_no_horizontal_overflow(&page, width as f64, &at).await;

        let first = digest(&page, &at, &downloads).await;
        let before = wait_element_text(&page, &at, RUNS, WAIT, |t| t.starts_with('#')).await;
        let slider = page.find_element(GC3).await.expect("gc3 slider");
        slider.scroll_into_view().await.expect("scroll to slider");
        slider.focus().await.expect("focus slider");
        slider.press_key("End").await.expect("press End");
        wait_element_text(&page, &at, RUNS, WAIT, |t| t != before).await;
        assert_ne!(
            digest(&page, &at, &downloads).await,
            first,
            "{at}: gc3 kept the plot"
        );

        click_element(&page, &at, "[data-nb-repair]").await;
        assert_eq!(digest(&page, &at, &downloads).await, first, "{at}: Repair");
        assert_no_network_or_console_errors(&log, &srv, &at);
        page.close().await.expect("close page");
    }
    session.close().await;
    let _ = std::fs::remove_dir_all(&downloads);
}
