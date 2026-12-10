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
/// Backend suffix after the tier tag in `Encoding <tier> <suffix> <progress>`.
const WEBCODECS_MODE: &str = "MP4 (Worker):";
const FALLBACK_MODE: &str = "Video:";
/// The export cascade, best first: 4K60, 1440p60, 1080p60, then 720p30 (the default).
const CASCADE_TIERS: [&str; 4] = ["4k60", "1440p60", "1080p60", "720p30"];
/// `MediaRecorder` has no tier negotiation: the page locks it to 720p30.
const FALLBACK_TIER: &str = "720p30";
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

/// A worker that fails to initialize before the first frame is retried on the main thread:
/// the export still ends in a saved file and the controls reset.
#[tokio::test]
async fn worker_init_failure_falls_back_to_the_main_thread() {
    let srv = StaticSiteServer::start_with_fault(public_dir(), WorkerWasmFault::ServerError).await;
    let session = HeadlessSession::launch().await;
    let downloads = std::env::temp_dir().join(format!("ipaiml-mp4-wf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&downloads);
    std::fs::create_dir_all(&downloads).expect("create download dir");
    session.allow_downloads(&downloads).await;
    let (page, log) = open_sim(&session, &srv).await;
    shorten_clip(&page).await;

    click_element(&page, ROUTE, TRIGGER).await;
    let progress = first_progress(&page).await;
    assert!(
        progress.starts_with("Encoding ") && !progress.contains("(Worker)"),
        "expected the main-thread backend after the worker failed: {progress}"
    );
    assert!(srv.mp4_wasm_fetches() >= 2, "fault was never injected");
    let status = wait_element_text(&page, ROUTE, OUTPUT, Duration::from_secs(120), |t| {
        t.starts_with("Saved ") || t.starts_with("Export failed:")
    })
    .await;
    assert!(
        status.starts_with("Saved "),
        "fallback export failed: {status}"
    );
    assert_controls_reset(&page).await;
    let _ = log.take();
    session.close().await;
    let _ = std::fs::remove_dir_all(&downloads);
}

/// Wait for the first status that names the running backend (or ends the export).
async fn first_progress(page: &CdpPage) -> String {
    wait_element_text(page, ROUTE, OUTPUT, Duration::from_secs(30), |t| {
        t.starts_with("Encoding ") || t.starts_with("Saved ") || t.starts_with("Export failed:")
    })
    .await
}

/// Split `Encoding <tier> <mode> ...` into its tier tag. The tag must be one of the cascade
/// tiers and `mode` must name the backend; nothing looser is accepted.
fn progress_tier(progress: &str, mode: &str) -> String {
    let rest = progress
        .strip_prefix("Encoding ")
        .unwrap_or_else(|| panic!("not an encoding status: {progress}"));
    let (tier, after) = rest
        .split_once(' ')
        .unwrap_or_else(|| panic!("no tier tag in: {progress}"));
    assert!(
        CASCADE_TIERS.contains(&tier),
        "tier {tier:?} is not one of {CASCADE_TIERS:?}: {progress}"
    );
    assert!(
        after.starts_with(mode),
        "wrong export backend, expected {mode:?} after the tier: {progress}"
    );
    tier.to_string()
}

/// The download is named `<slug>-<tier>.<ext>`, so the saved file reports the tier that ran.
fn assert_file_tier(name: &str, tier: &str) {
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    assert!(
        stem.ends_with(&format!("-{tier}")),
        "saved {name:?} does not report the {tier} tier the progress named"
    );
}

/// Pick the 5 s clip (one ArrowUp from the default 10 s) so a full recording stays short.
async fn shorten_clip(page: &CdpPage) {
    step_select(page, "[data-mp4-duration]", "ArrowUp").await;
}

/// Record a 5 s clip on `session`, require the backend tagged `mode`, after `quality_downs`
/// ArrowDown steps on Quality (0 keeps the preselected 720p30), and read the downloaded file
/// back. Returns the tier tag shown while encoding, the file name and the file bytes.
async fn record_to_file(
    session: HeadlessSession,
    mode: &str,
    tag: &str,
    quality_downs: usize,
) -> (String, String, Vec<u8>) {
    let srv = StaticSiteServer::start(public_dir()).await;
    let downloads = std::env::temp_dir().join(format!("ipaiml-mp4-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&downloads);
    std::fs::create_dir_all(&downloads).expect("create download dir");
    session.allow_downloads(&downloads).await;
    let (page, log) = open_sim(&session, &srv).await;
    shorten_clip(&page).await;
    for _ in 0..quality_downs {
        step_select(&page, QUALITY, "ArrowDown").await;
    }
    if quality_downs > 0 {
        wait_element_text(&page, ROUTE, TRIGGER, Duration::from_secs(10), |t| {
            t == "Download MP4 (1440p60)"
        })
        .await;
    }

    click_element(&page, ROUTE, TRIGGER).await;
    let progress = first_progress(&page).await;
    let tier = progress_tier(&progress, mode);
    let status = wait_element_text(&page, ROUTE, OUTPUT, Duration::from_secs(120), |t| {
        t.starts_with("Saved ") || t.starts_with("Export failed:")
    })
    .await;
    assert!(status.starts_with("Saved "), "export failed: {status}");
    assert_controls_reset(&page).await;

    let name = status.split_whitespace().nth(1).expect("saved file name");
    assert_file_tier(name, &tier);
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
    (tier, name.to_string(), bytes)
}

/// `(width, height, fps)` from an MP4's headers: the tkhd size, the avc1 sample entry, the mdhd
/// timescale and the first stts sample delta (fps = timescale / delta).
fn mp4_header_geometry(file: &[u8]) -> (u32, u32, u32) {
    let be = |b: &[u8]| u32::from_be_bytes(b.try_into().expect("4 bytes"));
    let trak = child(child(file, b"moov"), b"trak");
    let tkhd = child(trak, b"tkhd");
    let n = tkhd.len();
    let (tw, th) = (be(&tkhd[n - 8..n - 4]) >> 16, be(&tkhd[n - 4..]) >> 16);
    let mdia = child(trak, b"mdia");
    let mdhd = child(mdia, b"mdhd");
    let timescale = be(&mdhd[if mdhd[0] == 1 { 20 } else { 12 }..][..4]);
    let stbl = child(child(mdia, b"minf"), b"stbl");
    // Visual sample entry: width and height are u16 at offsets 24 and 26 of the avc1 payload.
    let avc1 = child(&child(stbl, b"stsd")[8..], b"avc1");
    let aw = u32::from(u16::from_be_bytes([avc1[24], avc1[25]]));
    let ah = u32::from(u16::from_be_bytes([avc1[26], avc1[27]]));
    assert_eq!((tw, th), (aw, ah), "tkhd and avc1 disagree on the size");
    let delta = be(&child(stbl, b"stts")[12..16]);
    (tw, th, timescale / delta)
}

/// The payload of the first ISO-BMFF box of type `kind` in `buf`, header stripped.
fn child<'a>(buf: &'a [u8], kind: &[u8; 4]) -> &'a [u8] {
    let mut at = 0;
    while at + 8 <= buf.len() {
        let size = u32::from_be_bytes(buf[at..at + 4].try_into().expect("4 bytes"));
        let (size, head) = match size {
            0 => (buf.len() - at, 8),
            1 => (
                u64::from_be_bytes(buf[at + 8..at + 16].try_into().expect("8 bytes")) as usize,
                16,
            ),
            n => (n as usize, 8),
        };
        assert!(size >= head && at + size <= buf.len(), "malformed MP4 box");
        if buf[at + 4..at + 8] == kind[..] {
            return &buf[at + head..at + size];
        }
        at += size;
    }
    panic!("no {} box in the MP4", String::from_utf8_lossy(kind));
}

#[tokio::test]
async fn webcodecs_recording_runs_to_a_saved_mp4() {
    let session = HeadlessSession::launch().await;
    let (tier, name, bytes) = record_to_file(session, WEBCODECS_MODE, "webcodecs", 0).await;
    println!("WebCodecs tier selected in headless Chrome: {tier}");
    assert_eq!(Path::new(&name).extension(), Some("mp4".as_ref()));
    assert_eq!(
        tier, "720p30",
        "no choice made: the 720p30 default must run"
    );
    assert_eq!(
        mp4_header_geometry(&bytes),
        (1280, 720, 30),
        "default export headers"
    );
}

/// With the 1440p60 option chosen, the file's headers report 2560x1440 at 60 fps.
#[tokio::test]
async fn webcodecs_1440p60_option_exports_2560x1440_at_60fps() {
    let session = HeadlessSession::launch().await;
    let (tier, _name, bytes) = record_to_file(session, WEBCODECS_MODE, "webcodecs-1440", 1).await;
    assert_eq!(tier, "1440p60", "the 1440p60 option did not run");
    assert_eq!(
        mp4_header_geometry(&bytes),
        (2560, 1440, 60),
        "1440p60 export headers"
    );
}

#[tokio::test]
async fn fallback_recording_runs_to_a_saved_file() {
    let session = HeadlessSession::launch_with_args(NO_H264_ENCODER).await;
    let (tier, _name, _bytes) = record_to_file(session, FALLBACK_MODE, "fallback", 0).await;
    assert_eq!(tier, FALLBACK_TIER, "MediaRecorder is locked to 720p30");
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
    assert_eq!(
        progress_tier(&progress, FALLBACK_MODE),
        FALLBACK_TIER,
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

const PRESET: &str = "[data-mp4-preset]";
const QUALITY: &str = "[data-mp4-resolution]";
const BURN_KEYS: [&str; 5] = ["url", "math", "static", "dynamic", "code"];

/// Focus the `<select>` and press ArrowDown (`down`) or ArrowUp: a real keyboard `change`.
async fn step_select(page: &CdpPage, selector: &str, key: &str) {
    let select = page.find_element(selector).await.expect("select control");
    select.focus().await.expect("focus select");
    select.press_key(key).await.expect("press key on select");
}

/// The five burn-in checkboxes in `BURN_KEYS` order.
async fn burn_state(page: &CdpPage) -> Vec<bool> {
    let mut state = Vec::new();
    for key in BURN_KEYS {
        let el = page
            .find_element(format!("[data-mp4-burn=\"{key}\"]"))
            .await
            .expect("burn-in checkbox");
        let checked = el.property("checked").await.expect("read checked");
        state.push(checked.and_then(|v| v.as_bool()).unwrap_or(false));
    }
    state
}

async fn wait_burn_state(page: &CdpPage, want: &[bool]) {
    let start = Instant::now();
    loop {
        let got = burn_state(page).await;
        if got == want {
            return;
        }
        assert!(
            start.elapsed() < Duration::from_secs(10),
            "burn-in boxes {got:?} never became {want:?} (order {BURN_KEYS:?})"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Changing Preset ticks the boxes at once (no export click needed), and a hand edit made
/// afterwards is kept when the export starts and while it runs.
#[tokio::test]
async fn preset_change_ticks_boxes_and_hand_edits_survive_export() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = open_sim(&session, &srv).await;
    click_element(&page, ROUTE, "[data-mp4-burnins] summary").await;

    // Marketing is the default: URL, Live Telemetry, Code Link.
    wait_burn_state(&page, &[true, false, false, true, true]).await;
    step_select(&page, PRESET, "ArrowDown").await; // Learner: URL, Math, Code Link.
    wait_burn_state(&page, &[true, true, false, false, true]).await;
    step_select(&page, PRESET, "ArrowDown").await; // NASA: everything.
    wait_burn_state(&page, &[true, true, true, true, true]).await;

    // Hand edit: untick Math. The export must honour it, not re-apply the preset.
    let edited = [true, false, true, true, true];
    click_element(&page, ROUTE, "[data-mp4-burn=\"math\"]").await;
    wait_burn_state(&page, &edited).await;
    click_element(&page, ROUTE, TRIGGER).await;
    first_progress(&page).await;
    assert_eq!(burn_state(&page).await, edited, "export overwrote the edit");
    click_element(&page, ROUTE, CANCEL).await;
    wait_element_text(&page, ROUTE, OUTPUT, Duration::from_secs(5), |t| {
        t == "Export cancelled"
    })
    .await;
    assert_eq!(burn_state(&page).await, edited, "edit lost after export");
    assert_no_network_or_console_errors(&log, &srv, ROUTE);
    session.close().await;
}

/// Changing Quality relabels the idle button on the change itself.
#[tokio::test]
async fn quality_change_relabels_the_idle_button() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = open_sim(&session, &srv).await;
    let label = |want: &'static str| {
        wait_element_text(&page, ROUTE, TRIGGER, Duration::from_secs(10), move |t| {
            t == want
        })
    };

    // The page preselects 720p30; option order is 720p30, 1440p60, 4k60, 1080p60.
    label("Download MP4 (720p30)").await;
    step_select(&page, QUALITY, "ArrowDown").await; // 720p30 -> 1440p60
    label("Download MP4 (1440p60)").await;
    step_select(&page, QUALITY, "ArrowDown").await; // -> 4k60
    label("Download MP4 (4k60)").await;
    step_select(&page, QUALITY, "ArrowDown").await; // -> 1080p60
    label("Download MP4 (1080p60)").await;
    step_select(&page, QUALITY, "ArrowUp").await;
    step_select(&page, QUALITY, "ArrowUp").await; // back to 1440p60
    label("Download MP4 (1440p60)").await;
    step_select(&page, QUALITY, "ArrowUp").await; // back to 720p30
    label("Download MP4 (720p30)").await;
    assert_no_network_or_console_errors(&log, &srv, ROUTE);
    session.close().await;
}

/// Two changes before the wasm has finished loading both land: the boot script awaits the one
/// shared init promise on every event instead of calling into an uninitialised module.
#[tokio::test]
async fn changes_during_wasm_load_all_apply() {
    let srv = StaticSiteServer::start(public_dir()).await;
    let session = HeadlessSession::launch().await;
    let (page, log) = open_sim(&session, &srv).await;
    click_element(&page, ROUTE, "[data-mp4-burnins] summary").await;

    step_select(&page, PRESET, "ArrowDown").await;
    step_select(&page, PRESET, "ArrowDown").await;
    wait_burn_state(&page, &[true, true, true, true, true]).await;
    assert_no_network_or_console_errors(&log, &srv, ROUTE);
    session.close().await;
}
