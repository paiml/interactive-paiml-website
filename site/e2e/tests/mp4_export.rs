//! MP4 export lifecycle in headless Chrome: a worker that never answers, a worker
//! that fails to initialize, and complete and cancelled recordings on both the
//! WebCodecs path and the `MediaRecorder` fallback.

use chromiumoxide::page::Page as CdpPage;
use site_e2e::{
    assert_no_network_or_console_errors, click_element, open_and_check_clean, scroll_into_view,
    wait_element_attr, wait_element_text, CdpErrorLog, HeadlessSession, StaticSiteServer,
    WorkerWasmFault,
};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const ROUTE: &str = "/simulations/wave-equation-2d/";
const OUTPUT: &str = "output[data-mp4-output]";
const TRIGGER: &str = "[data-mp4-export-trigger]";
const CANCEL: &str = "[data-mp4-cancel]";
const WEBCODECS_MODE: &str = "Encoding 1080p MP4 (Worker):";
const FALLBACK_MODE: &str = "Encoding 1080p Video:";
/// Chrome switches that leave no H.264 `VideoEncoder`, hardware or software.
const NO_H264_ENCODER: &[&str] = &[
    "--disable-features=OpenH264SoftwareEncoder",
    "--disable-accelerated-video-encode",
];

fn public_dir() -> PathBuf {
    let p = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../public");
    assert!(
        p.join("index.html").is_file(),
        "site/public/index.html missing — run site-prerender first"
    );
    p
}

async fn open_sim(session: &HeadlessSession, srv: &StaticSiteServer) -> (CdpPage, CdpErrorLog) {
    let (page, log) = session.open_page().await;
    open_and_check_clean(&page, &log, srv, ROUTE).await;
    scroll_into_view(&page, "canvas[data-sim-canvas]").await;
    wait_element_attr(
        &page,
        ROUTE,
        "canvas[data-sim-canvas]",
        "data-sim-mounted",
        "1",
        Duration::from_secs(10),
    )
    .await;
    (page, log)
}

/// Wait for Chrome to finish writing `path`, then return its bytes.
async fn read_download(path: &Path) -> Vec<u8> {
    let start = Instant::now();
    loop {
        // Chrome renames its partial file to the final name only when complete.
        if let Ok(bytes) = std::fs::read(path) {
            if !bytes.is_empty() {
                return bytes;
            }
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "no downloaded file at {}",
            path.display()
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn attr(page: &CdpPage, selector: &str, name: &str) -> Option<String> {
    let el = page.find_element(selector).await.expect("export control");
    el.attribute(name).await.expect("read attribute")
}

async fn assert_controls_reset(page: &CdpPage) {
    assert_eq!(
        attr(page, TRIGGER, "disabled").await,
        None,
        "export button must be usable again"
    );
    assert!(
        attr(page, CANCEL, "hidden").await.is_some(),
        "cancel button must be hidden again"
    );
}

#[tokio::test]
async fn cancel_resets_the_ui_when_the_worker_never_answers() {
    let srv = StaticSiteServer::start_with_fault(public_dir(), WorkerWasmFault::Stall).await;
    let session = HeadlessSession::launch().await;
    let (page, _log) = open_sim(&session, &srv).await;

    click_element(&page, ROUTE, TRIGGER).await;
    let start = Instant::now();
    while srv.mp4_wasm_fetches() < 2 {
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "worker never requested its wasm"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    click_element(&page, ROUTE, CANCEL).await;
    wait_element_text(&page, ROUTE, OUTPUT, Duration::from_secs(5), |t| {
        t == "Export cancelled"
    })
    .await;
    assert_controls_reset(&page).await;
    session.close().await;
}

#[tokio::test]
async fn worker_init_failure_is_reported_and_resets_the_ui() {
    let srv = StaticSiteServer::start_with_fault(public_dir(), WorkerWasmFault::ServerError).await;
    let session = HeadlessSession::launch().await;
    let (page, _log) = open_sim(&session, &srv).await;

    click_element(&page, ROUTE, TRIGGER).await;
    wait_element_text(&page, ROUTE, OUTPUT, Duration::from_secs(10), |t| {
        t.starts_with("Export failed:")
    })
    .await;
    assert!(srv.mp4_wasm_fetches() >= 2, "fault was never injected");
    assert_controls_reset(&page).await;
    session.close().await;
}

/// Wait for the first status that names the running backend (or ends the export).
async fn first_progress(page: &CdpPage) -> String {
    wait_element_text(page, ROUTE, OUTPUT, Duration::from_secs(30), |t| {
        t.starts_with("Encoding ") || t.starts_with("Saved ") || t.starts_with("Export failed:")
    })
    .await
}

/// Record the default duration on `session`, require the backend tagged `mode`,
/// and read the downloaded file back. Returns its name.
async fn record_to_file(session: HeadlessSession, mode: &str, tag: &str) -> String {
    let srv = StaticSiteServer::start(public_dir()).await;
    let downloads = std::env::temp_dir().join(format!("ipaiml-mp4-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&downloads);
    std::fs::create_dir_all(&downloads).expect("create download dir");
    session.allow_downloads(&downloads).await;
    let (page, log) = open_sim(&session, &srv).await;

    click_element(&page, ROUTE, TRIGGER).await;
    let progress = first_progress(&page).await;
    assert!(
        progress.starts_with(mode),
        "wrong export backend, expected {mode:?}: {progress}"
    );
    let status = wait_element_text(&page, ROUTE, OUTPUT, Duration::from_secs(120), |t| {
        t.starts_with("Saved ") || t.starts_with("Export failed:")
    })
    .await;
    assert!(status.starts_with("Saved "), "export failed: {status}");
    assert_controls_reset(&page).await;

    let name = status.split_whitespace().nth(1).expect("saved file name");
    let bytes = read_download(&downloads.join(name)).await;
    let is_mp4 = name.ends_with(".mp4") && bytes.get(4..8) == Some(b"ftyp".as_slice());
    // MediaRecorder may only offer WebM (EBML magic).
    let is_webm = name.ends_with(".webm") && bytes.starts_with(&[0x1a, 0x45, 0xdf, 0xa3]);
    assert!(
        is_mp4 || is_webm,
        "{name}: not a video container ({} B)",
        bytes.len()
    );
    println!("downloaded {name}: {} B", bytes.len());
    assert_no_network_or_console_errors(&log, &srv, ROUTE);

    session.close().await;
    let _ = std::fs::remove_dir_all(&downloads);
    name.to_string()
}

#[tokio::test]
async fn webcodecs_recording_runs_to_a_saved_mp4() {
    let session = HeadlessSession::launch().await;
    let name = record_to_file(session, WEBCODECS_MODE, "webcodecs").await;
    assert_eq!(Path::new(&name).extension(), Some("mp4".as_ref()));
}

#[tokio::test]
async fn fallback_recording_runs_to_a_saved_file() {
    let session = HeadlessSession::launch_with_args(NO_H264_ENCODER).await;
    record_to_file(session, FALLBACK_MODE, "fallback").await;
}

/// Cancelling a running `MediaRecorder` queues one more `dataavailable`, which
/// must not reach a dropped Rust closure.
#[tokio::test]
async fn fallback_cancel_mid_recording_throws_nothing() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch_with_args(NO_H264_ENCODER).await;
    let (page, log) = open_sim(&session, &srv).await;

    click_element(&page, ROUTE, TRIGGER).await;
    let progress = first_progress(&page).await;
    assert!(
        progress.starts_with(FALLBACK_MODE),
        "fallback not exercised: {progress}"
    );
    click_element(&page, ROUTE, CANCEL).await;
    wait_element_text(&page, ROUTE, OUTPUT, Duration::from_secs(5), |t| {
        t == "Export cancelled"
    })
    .await;
    // Let the events queued by `stop()` run before reading the error log.
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert_controls_reset(&page).await;
    assert_no_network_or_console_errors(&log, &srv, ROUTE);
    session.close().await;
}
