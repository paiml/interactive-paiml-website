//! Surface 7a CDP Browser Automation local fixture verification:
//! multi-step navigation, form validation & submit, keyboard Tab focus order,
//! fail-closed `Network.enable`, and `Browser.setDownloadBehavior` SHA-256 verification.

use super::common::{click_selector, drain_http_errors, open_surface_route, step_frames};
use super::{PlaybackRunKind, PlaybackRunTelemetry};
use crate::cdp::CdpDriver;
use crate::ctx_err;
use crate::pixel::sha256_hex;
use crate::server::StaticServer;
use std::fs;
use std::path::Path;
use std::thread;
use std::time::{Duration, Instant};

const RECEIPT_BODY: &[u8] = b"STUDIO-PLAYBACK-001 SURFACE-7A DOWNLOAD RECEIPT SHA256-OK\n";

const PAGE1_HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>CDP 7a Step 1</title></head>
<body>
<form id="f7a" action="/cdp-7a/done/" method="get">
  <input id="name" name="name" required tabindex="1" />
  <input id="email" name="email" type="email" required tabindex="2" />
  <button id="submit-btn" type="submit" tabindex="3">Submit</button>
</form>
<div id="status">idle</div>
<script>
document.getElementById('f7a').addEventListener('invalid', () => {
  document.getElementById('status').textContent = 'validation-blocked';
}, true);
</script>
</body></html>"#;

const PAGE2_HTML: &str = r#"<!doctype html><html><head><meta charset="utf-8"><title>CDP 7a Step 2</title></head>
<body>
<h1 id="done-heading">Submitted</h1>
<a id="dl-link" href="/cdp-7a/receipt.txt" download="receipt.txt">Download Receipt</a>
</body></html>"#;

const VALIDATION_BLOCKED_JS: &str =
    "location.pathname === '/cdp-7a/' && (document.getElementById('status') || {}).textContent === 'validation-blocked'";

const FILL_7A_FORM_JS: &str = "(() => { document.getElementById('name').value = 'Ada'; \
     document.getElementById('email').value = 'ada@paiml.com'; return true; })()";

/// Write Surface 7a multi-page HTML + downloadable receipt artifact under `root/cdp-7a/`.
pub fn write_cdp_7a_fixtures(root: &Path) -> Result<(), String> {
    let base = root.join("cdp-7a");
    let done = base.join("done");
    ctx_err("mkdir 7a", fs::create_dir_all(&done))?;
    let files = [
        (base.join("index.html"), PAGE1_HTML.as_bytes()),
        (done.join("index.html"), PAGE2_HTML.as_bytes()),
        (base.join("receipt.txt"), RECEIPT_BODY),
    ];
    for (p, body) in files {
        ctx_err("write 7a", fs::write(p, body))?;
    }
    Ok(())
}

fn wait_for_download_sha(download_dir: &Path, expected_sha: &str) -> bool {
    let target = download_dir.join("receipt.txt");
    let deadline = Instant::now() + Duration::from_secs(5);
    while Instant::now() < deadline {
        if fs::read(&target)
            .ok()
            .is_some_and(|b| sha256_hex(&b) == expected_sha)
        {
            return true;
        }
        thread::sleep(Duration::from_millis(25));
    }
    false
}

/// Run Surface 7a CDP automation journey against a local `StaticServer` and return `ont:CdpAutomationRun`.
pub fn run_cdp_7a_fixture(
    driver: &mut dyn CdpDriver,
    server: &StaticServer,
    download_dir: &Path,
) -> Result<PlaybackRunTelemetry, String> {
    ctx_err("mkdir 7a dl", fs::create_dir_all(download_dir))?;
    driver.set_download_dir(download_dir)?;
    open_surface_route(driver, server, "/cdp-7a/", 7001)?;
    step_frames(driver, 2)?;

    driver.key_event("rawKeyDown", "Tab", "Tab", 9)?;
    driver.key_event("keyUp", "Tab", "Tab", 9)?;
    let focus_val = driver.eval_json("document.activeElement ? document.activeElement.id : ''")?;
    let tab_ok = focus_val.as_str().unwrap_or("") == "name";

    let _ = click_selector(driver, "#submit-btn")?;
    step_frames(driver, 2)?;
    let val_check = driver.eval_json(VALIDATION_BLOCKED_JS)?;
    let validation_ok = val_check.as_bool().unwrap_or(false);

    let _ = driver.eval_json(FILL_7A_FORM_JS)?;
    let _ = click_selector(driver, "#submit-btn")?;
    let mut on_done = false;
    for _ in 0..40 {
        if driver
            .eval_json("Boolean(document.getElementById('done-heading'))")
            .ok()
            .and_then(|v| v.as_bool())
            == Some(true)
        {
            on_done = true;
            break;
        }
        thread::sleep(Duration::from_millis(25));
    }

    // 4. Trigger file download and verify SHA-256 digest matches served receipt.
    let _ = click_selector(driver, "#dl-link")?;
    let dl_ok = wait_for_download_sha(download_dir, &sha256_hex(RECEIPT_BODY));

    let console_errs = driver.take_console_errors();
    let http_errs = drain_http_errors(driver, server);
    let passed = tab_ok
        && validation_ok
        && on_done
        && dl_ok
        && console_errs.is_empty()
        && http_errs.is_empty();

    Ok(PlaybackRunTelemetry {
        kind: PlaybackRunKind::CdpAutomation,
        slug: "cdp-7a-local-fixture".into(),
        surface: "cdp-automation".into(),
        bundle: String::new(),
        console_error_count: console_errs.len(),
        http_error_count: http_errs.len(),
        canvas_non_blank: false,
        differential_input_ok: passed,
        resize_responsive: true,
        deterministic_replay: None,
        invariant_ok: passed,
        assertion_passed: passed,
        frame_hash_before: String::new(),
        frame_hash_after: String::new(),
    })
}
