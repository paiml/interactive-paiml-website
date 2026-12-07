//! Loopback static server and isolated headless Chrome helpers for `interactive.paiml.com` E2E tests.

pub mod layout_audit;

use chromiumoxide::browser::{Browser as CdpBrowser, BrowserConfig as CdpConfig};
use chromiumoxide::cdp::browser_protocol::page::CaptureScreenshotFormat;
use chromiumoxide::cdp::js_protocol::runtime::{
    ConsoleApiCalledType, EventConsoleApiCalled, EventExceptionThrown,
};
use chromiumoxide::page::{Page as CdpPage, ScreenshotParams};
use futures::StreamExt;
use image::GenericImageView;
use jugar_probar::zero_js::ZeroJsValidator;
use std::collections::BTreeSet;
use std::net::SocketAddr;
use std::path::{Component, Path as StdPath, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// Embedded HTTP static server serving `site/public` with strict MIME types and error logging.
pub struct StaticSiteServer {
    addr: SocketAddr,
    bad_responses: Arc<Mutex<Vec<String>>>,
    task: JoinHandle<()>,
}

impl StaticSiteServer {
    /// Start serving `root` on `127.0.0.1:0`.
    pub async fn start(root: PathBuf) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback static server");
        let addr = listener.local_addr().expect("local addr");
        let bad_responses = Arc::new(Mutex::new(Vec::new()));
        let bad_clone = Arc::clone(&bad_responses);
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let r = root.clone();
                let bad = Arc::clone(&bad_clone);
                tokio::spawn(async move {
                    serve_connection(stream, &r, &bad).await;
                });
            }
        });
        Self {
            addr,
            bad_responses,
            task,
        }
    }

    /// Return `http://127.0.0.1:<port><path>`.
    #[must_use]
    pub fn url(&self, path: &str) -> String {
        format!("http://{}{}", self.addr, path)
    }

    /// Drain recorded HTTP >= 400 responses.
    pub fn take_bad_responses(&self) -> Vec<String> {
        let mut guard = self.bad_responses.lock().expect("lock bad_responses");
        std::mem::take(&mut *guard)
    }
}

impl Drop for StaticSiteServer {
    fn drop(&mut self) {
        self.task.abort();
    }
}

fn content_type(path: &StdPath) -> &'static str {
    match path.extension().and_then(|e| e.to_str()) {
        Some("html") => "text/html; charset=utf-8",
        Some("js" | "mjs") => "application/javascript; charset=utf-8",
        Some("wasm") => "application/wasm",
        Some("css") => "text/css; charset=utf-8",
        Some("svg") => "image/svg+xml",
        Some("json") => "application/json; charset=utf-8",
        _ => "application/octet-stream",
    }
}

fn safe_resolve(root: &StdPath, raw_target: &str) -> Option<PathBuf> {
    let bare = raw_target.split(['?', '#']).next().unwrap_or("/");
    let trimmed = bare.trim_start_matches('/');
    let mut rel = PathBuf::new();
    for comp in StdPath::new(trimmed).components() {
        match comp {
            Component::Normal(s) => rel.push(s),
            Component::CurDir => {}
            _ => return None,
        }
    }
    let cand = root.join(rel);
    if bare.ends_with('/') || cand.is_dir() {
        Some(cand.join("index.html"))
    } else {
        Some(cand)
    }
}

async fn write_http_ok(stream: &mut TcpStream, method: &str, bytes: &[u8], mime: &str) {
    let hdr = format!(
        "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        bytes.len()
    );
    let _ = stream.write_all(hdr.as_bytes()).await;
    if method == "GET" {
        let _ = stream.write_all(bytes).await;
    }
}

async fn serve_connection(
    mut stream: TcpStream,
    root: &StdPath,
    bad_responses: &Arc<Mutex<Vec<String>>>,
) {
    let mut buf = [0u8; 8192];
    let Ok(n) = stream.read(&mut buf).await else {
        return;
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut parts = req.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        let _ = stream
            .write_all(b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\n\r\n")
            .await;
        return;
    }
    if target == "/favicon.ico" {
        let _ = stream
            .write_all(b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
            .await;
        return;
    }
    let found = safe_resolve(root, target)
        .and_then(|p| std::fs::read(&p).ok().map(|b| (b, content_type(&p))));
    match found {
        Some((bytes, mime)) => write_http_ok(&mut stream, method, &bytes, mime).await,
        None => {
            bad_responses
                .lock()
                .expect("lock bad_responses")
                .push(format!("404 {target}"));
            let _ = stream
                .write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found")
                .await;
        }
    }
}

/// Locate Chrome / Chromium executable unconditionally (panics if absent).
#[must_use]
pub fn find_chrome() -> String {
    let env_hit = std::env::var("CHROME_PATH")
        .ok()
        .filter(|p| StdPath::new(p).is_file());
    if let Some(p) = env_hit {
        return p;
    }
    for cand in [
        "/usr/bin/google-chrome",
        "/usr/bin/chromium",
        "/usr/bin/chromium-browser",
        "/usr/bin/chrome",
    ] {
        if StdPath::new(cand).is_file() {
            return cand.to_string();
        }
    }
    panic!("No Chrome/Chromium binary found (checked CHROME_PATH and /usr/bin/*)");
}

fn unique_profile_dir() -> PathBuf {
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let n = SEQ.fetch_add(1, Ordering::Relaxed);
    std::env::temp_dir().join(format!("ipaiml-chrome-{}-{n}", std::process::id()))
}

/// Headless Chrome session owning an isolated temporary user-data-dir cleaned up on drop.
pub struct HeadlessSession {
    browser: CdpBrowser,
    profile_dir: PathBuf,
    pump: JoinHandle<()>,
}

impl HeadlessSession {
    /// Launch headless Chrome with sandbox disabled and isolated per-process profile dir.
    pub async fn launch() -> Self {
        let profile_dir = unique_profile_dir();
        std::fs::create_dir_all(&profile_dir).expect("create isolated chrome profile dir");
        let cfg = CdpConfig::builder()
            .no_sandbox()
            .arg("--enable-unsafe-swiftshader")
            .window_size(1280, 900)
            .user_data_dir(&profile_dir)
            .chrome_executable(find_chrome())
            .build()
            .expect("build headless chrome config");
        let (browser, mut handler) = CdpBrowser::launch(cfg)
            .await
            .expect("launch headless Chrome");
        let pump = tokio::spawn(async move {
            while let Some(ev) = handler.next().await {
                if ev.is_err() {
                    break;
                }
            }
        });
        Self {
            browser,
            profile_dir,
            pump,
        }
    }

    /// Open a blank page and attach runtime console/exception listeners.
    pub async fn open_page(&self) -> (CdpPage, CdpErrorLog) {
        let page = self
            .browser
            .new_page("about:blank")
            .await
            .expect("open browser page");
        let log = CdpErrorLog::attach(&page).await;
        (page, log)
    }

    /// Shut down browser cleanly.
    pub async fn close(mut self) {
        let _ = self.browser.close().await;
    }
}

impl Drop for HeadlessSession {
    fn drop(&mut self) {
        self.pump.abort();
        let _ = std::fs::remove_dir_all(&self.profile_dir);
    }
}

/// Console error collector attached via CDP Runtime events prior to navigation.
pub struct CdpErrorLog {
    errors: Arc<Mutex<Vec<String>>>,
}

async fn spawn_console_listener(cdp: &CdpPage, errors: Arc<Mutex<Vec<String>>>) {
    let Ok(mut con) = cdp.event_listener::<EventConsoleApiCalled>().await else {
        return;
    };
    tokio::spawn(async move {
        while let Some(ev) = con.next().await {
            if !matches!(
                ev.r#type,
                ConsoleApiCalledType::Error | ConsoleApiCalledType::Assert
            ) {
                continue;
            }
            let msg: Vec<String> = ev
                .args
                .iter()
                .filter_map(|a| a.value.as_ref().map(ToString::to_string))
                .collect();
            errors
                .lock()
                .expect("lock console errors")
                .push(format!("console.error: {}", msg.join(" ")));
        }
    });
}

async fn spawn_exception_listener(cdp: &CdpPage, errors: Arc<Mutex<Vec<String>>>) {
    let Ok(mut exc) = cdp.event_listener::<EventExceptionThrown>().await else {
        return;
    };
    tokio::spawn(async move {
        while let Some(ev) = exc.next().await {
            let desc = ev
                .exception_details
                .exception
                .as_ref()
                .and_then(|r| r.description.as_deref())
                .unwrap_or("");
            let url = ev.exception_details.url.as_deref().unwrap_or("");
            errors.lock().expect("lock exception errors").push(format!(
                "exception: {} ({url}) {desc}",
                ev.exception_details.text
            ));
        }
    });
}

impl CdpErrorLog {
    /// Attach CDP Runtime console/exception listeners to `cdp`.
    pub async fn attach(cdp: &CdpPage) -> Self {
        let errors = Arc::new(Mutex::new(Vec::new()));
        spawn_console_listener(cdp, Arc::clone(&errors)).await;
        spawn_exception_listener(cdp, Arc::clone(&errors)).await;
        Self { errors }
    }

    /// Drain collected CDP errors.
    pub fn take(&self) -> Vec<String> {
        let mut g = self.errors.lock().expect("lock console errors");
        std::mem::take(&mut *g)
    }
}

/// Validate core index HTML pages with `jugar_probar::zero_js::ZeroJsValidator`.
pub fn assert_zero_js_dir(public_dir: &StdPath) {
    let validator = ZeroJsValidator::new();
    for rel in [
        "index.html",
        "simulations/index.html",
        "solutions/index.html",
        "math/index.html",
        "cheatsheets/index.html",
        "models/index.html",
        "games/index.html",
    ] {
        let p = public_dir.join(rel);
        let html =
            std::fs::read_to_string(&p).unwrap_or_else(|e| panic!("read {}: {e}", p.display()));
        let violations = validator.validate_html_content(&html, &p);
        assert!(
            violations.is_empty(),
            "{rel}: ZeroJsValidator found inline scripts: {violations:?}"
        );
    }
}

/// Navigate to `route`, wait briefly for load settle, and assert zero 404/console errors.
pub async fn open_and_check_clean(
    page: &CdpPage,
    log: &CdpErrorLog,
    srv: &StaticSiteServer,
    route: &str,
) {
    srv.take_bad_responses();
    log.take();
    page.goto(&srv.url(route))
        .await
        .unwrap_or_else(|e| panic!("navigate {route}: {e}"));
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert_no_network_or_console_errors(log, srv, route);
}

/// Assert neither HTTP >= 400 responses nor console/exception errors occurred on `route`.
pub fn assert_no_network_or_console_errors(log: &CdpErrorLog, srv: &StaticSiteServer, route: &str) {
    let bad = srv.take_bad_responses();
    assert!(bad.is_empty(), "{route} hit 404/error responses: {bad:?}");
    let errs = log.take();
    assert!(
        errs.is_empty(),
        "{route} threw runtime/console errors: {errs:?}"
    );
}

/// Scroll element matching `selector` into view so visibility observers activate.
pub async fn scroll_into_view(page: &CdpPage, selector: &str) {
    if let Ok(el) = page.find_element(selector).await {
        let _ = el.scroll_into_view().await;
    }
}

async fn read_trimmed_text(page: &CdpPage, selector: &str) -> Option<String> {
    let el = page.find_element(selector).await.ok()?;
    let text = el.inner_text().await.ok()??;
    Some(text.trim().to_string())
}

/// Return `true` when `raw` does not show a loading state and contains any finite positive number (`> 0.0`).
#[must_use]
pub fn parse_positive_f64(raw: &str) -> bool {
    if raw.to_ascii_lowercase().starts_with("loading") {
        return false;
    }
    raw.split(|c: char| !c.is_ascii_digit() && c != '.')
        .filter(|tok| !tok.is_empty() && *tok != ".")
        .filter_map(|tok| tok.parse::<f64>().ok())
        .any(|n| n.is_finite() && n > 0.0)
}

/// Poll an element's `inner_text` until `pred` returns `true`, or panic on timeout.
pub async fn wait_element_text<F>(
    page: &CdpPage,
    route: &str,
    selector: &str,
    timeout: Duration,
    pred: F,
) -> String
where
    F: Fn(&str) -> bool,
{
    let start = Instant::now();
    let mut last_seen = String::from("<missing>");
    loop {
        if let Some(trimmed) = read_trimmed_text(page, selector).await {
            if pred(&trimmed) {
                return trimmed;
            }
            last_seen = trimmed;
        }
        assert!(
            start.elapsed() < timeout,
            "{route}: timed out waiting for selector '{selector}' (last seen: '{last_seen}')"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Poll until element `selector` exposes `attr == expected`, or panic on timeout.
pub async fn wait_element_attr(
    page: &CdpPage,
    route: &str,
    selector: &str,
    attr: &str,
    expected: &str,
    timeout: Duration,
) {
    let start = Instant::now();
    let mut last_seen = String::from("<missing>");
    loop {
        if let Ok(el) = page.find_element(selector).await {
            let val = el.attribute(attr).await.ok().flatten();
            if val.as_deref() == Some(expected) {
                return;
            }
            last_seen = val.unwrap_or_else(|| "<unset>".into());
        }
        assert!(
            start.elapsed() < timeout,
            "{route}: timed out waiting for '{selector}'[{attr}={expected}] (last seen: '{last_seen}')"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

async fn is_element_hidden(el: &chromiumoxide::Element) -> bool {
    let has_hidden = el.attribute("hidden").await.ok().flatten().is_some();
    let style = el
        .attribute("style")
        .await
        .ok()
        .flatten()
        .unwrap_or_default();
    let css_none = style
        .to_ascii_lowercase()
        .replace(' ', "")
        .contains("display:none");
    if !(has_hidden || css_none) {
        return false;
    }
    el.bounding_box()
        .await
        .map_or(true, |b| b.width < 1.0 || b.height < 1.0)
}

/// Poll until the poster overlay matching `poster_sel` is dismissed and collapses to 0px.
pub async fn wait_poster_hidden(page: &CdpPage, route: &str, poster_sel: &str, timeout: Duration) {
    let start = Instant::now();
    loop {
        if let Ok(el) = page.find_element(poster_sel).await {
            if is_element_hidden(&el).await {
                return;
            }
        }
        assert!(
            start.elapsed() < timeout,
            "{route}: poster overlay '{poster_sel}' remained visible (did WASM dismiss poster?)"
        );
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Click the first element matching `selector`.
pub async fn click_element(page: &CdpPage, route: &str, selector: &str) {
    let el = page
        .find_element(selector)
        .await
        .unwrap_or_else(|e| panic!("{route}: missing clickable '{selector}': {e}"));
    el.scroll_into_view()
        .await
        .unwrap_or_else(|e| panic!("{route}: scroll '{selector}': {e}"));
    el.click()
        .await
        .unwrap_or_else(|e| panic!("{route}: click '{selector}': {e}"));
}

fn crop_canvas_from_viewport(
    viewport_png: &[u8],
    bx: f64,
    by: f64,
    bw: f64,
    bh: f64,
    route: &str,
    selector: &str,
) -> image::DynamicImage {
    let img = image::load_from_memory(viewport_png)
        .unwrap_or_else(|e| panic!("{route} {selector}: invalid viewport PNG: {e}"));
    let (iw, ih) = img.dimensions();
    let x0 = ((bx.round().max(0.0) as u32) + 2).min(iw.saturating_sub(1));
    let y0 = ((by.round().max(0.0) as u32) + 2).min(ih.saturating_sub(1));
    let x1 = ((bx + bw).round().max(0.0) as u32)
        .saturating_sub(2)
        .min(iw);
    let y1 = ((by + bh).round().max(0.0) as u32)
        .saturating_sub(2)
        .min(ih);
    let w = x1.saturating_sub(x0);
    let h = y1.saturating_sub(y0);
    assert!(
        w > 100 && h > 50,
        "{route} {selector}: cropped canvas {w}x{h} out of viewport {iw}x{ih}"
    );
    img.crop_imm(x0, y0, w, h)
}

/// Capture viewport PNG, crop the canvas element's exact viewport box (2px inset), and verify pixel diversity.
pub async fn assert_canvas_non_blank(page: &CdpPage, selector: &str, route: &str) {
    let el = page
        .find_element(selector)
        .await
        .unwrap_or_else(|e| panic!("{route}: missing canvas '{selector}': {e}"));
    el.scroll_into_view()
        .await
        .unwrap_or_else(|e| panic!("{route}: scroll canvas '{selector}': {e}"));
    let bbox = el
        .bounding_box()
        .await
        .unwrap_or_else(|e| panic!("{route}: bounding_box '{selector}': {e}"));
    let start = Instant::now();
    let mut last_err = String::new();
    while start.elapsed() < Duration::from_secs(2) {
        let png = page
            .screenshot(
                ScreenshotParams::builder()
                    .format(CaptureScreenshotFormat::Png)
                    .build(),
            )
            .await
            .unwrap_or_else(|e| panic!("{route}: viewport screenshot for '{selector}': {e}"));
        let cropped = crop_canvas_from_viewport(
            &png,
            bbox.x,
            bbox.y,
            bbox.width,
            bbox.height,
            route,
            selector,
        );
        match image_has_diversity(&cropped, route, selector) {
            Ok(()) => return,
            Err(msg) => last_err = msg,
        }
        tokio::time::sleep(Duration::from_millis(80)).await;
    }
    panic!("{last_err}");
}

fn pixel_differs(p: [u8; 4], bg: [u8; 4]) -> bool {
    let diff = u16::from(p[0].abs_diff(bg[0]))
        + u16::from(p[1].abs_diff(bg[1]))
        + u16::from(p[2].abs_diff(bg[2]));
    diff > 8
}

fn scan_non_bg_colors(img: &image::DynamicImage, w: u32, h: u32) -> (usize, usize) {
    let bg = img.get_pixel(0, 0).0;
    let mut distinct = BTreeSet::new();
    let mut non_bg = 0usize;
    let coords = (0..h)
        .step_by(2)
        .flat_map(|y| (0..w).step_by(2).map(move |x| (x, y)));
    for (x, y) in coords {
        let p = img.get_pixel(x, y).0;
        distinct.insert((p[0], p[1], p[2]));
        non_bg += usize::from(pixel_differs(p, bg));
        if distinct.len() >= 6 && non_bg >= 25 {
            break;
        }
    }
    (distinct.len(), non_bg)
}

fn image_has_diversity(
    img: &image::DynamicImage,
    route: &str,
    selector: &str,
) -> Result<(), String> {
    let (w, h) = img.dimensions();
    if w <= 100 || h <= 50 {
        return Err(format!("{route} {selector}: tiny canvas {w}x{h}"));
    }
    let bg = img.get_pixel(0, 0).0;
    let (colors, non_bg) = scan_non_bg_colors(img, w, h);
    if colors >= 6 && non_bg >= 25 {
        Ok(())
    } else {
        Err(format!(
            "{route} {selector}: canvas appears blank ({colors} distinct RGB colors, {non_bg} non-bg pixels across {w}x{h}, top-left={:?})",
            [bg[0], bg[1], bg[2]]
        ))
    }
}

/// Decode PNG bytes and verify nonzero dimensions plus multiple distinct non-background pixels.
pub fn assert_png_non_blank(png_bytes: &[u8], route: &str, selector: &str) {
    let img = image::load_from_memory(png_bytes)
        .unwrap_or_else(|e| panic!("{route} {selector}: invalid PNG screenshot: {e}"));
    if let Err(msg) = image_has_diversity(&img, route, selector) {
        panic!("{msg}");
    }
}
