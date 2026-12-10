//! Loopback static server and isolated headless Chrome helpers for `interactive.paiml.com` E2E tests.

pub mod layout_audit;

use chromiumoxide::browser::{Browser as CdpBrowser, BrowserConfig as CdpConfig};
use chromiumoxide::cdp::browser_protocol::browser::{
    SetDownloadBehaviorBehavior, SetDownloadBehaviorParams,
};
use chromiumoxide::cdp::browser_protocol::emulation::SetDeviceMetricsOverrideParams;
use chromiumoxide::cdp::browser_protocol::input::{
    DispatchKeyEventParams, DispatchKeyEventType, InsertTextParams,
};
use chromiumoxide::cdp::browser_protocol::page::{
    CaptureScreenshotFormat, EventFrameNavigated, EventLifecycleEvent,
    EventNavigatedWithinDocument, GetLayoutMetricsParams,
};
use chromiumoxide::cdp::js_protocol::runtime::{
    ConsoleApiCalledType, EvaluateParams, EventConsoleApiCalled, EventExceptionThrown,
};
use chromiumoxide::error::CdpError;
use chromiumoxide::handler::Handler;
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

/// How to break the MP4 export worker's own `.wasm` fetch. The page's first fetch is
/// always served, so only the worker's initialization is affected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WorkerWasmFault {
    /// Never answer: the worker stays silent forever.
    Stall,
    /// Answer 503: worker initialization rejects.
    ServerError,
}

#[derive(Debug)]
struct FaultPlan {
    fault: WorkerWasmFault,
    fetches: AtomicU64,
}

/// Embedded HTTP static server serving `site/public` with strict MIME types and error logging.
pub struct StaticSiteServer {
    addr: SocketAddr,
    bad_responses: Arc<Mutex<Vec<String>>>,
    fault: Option<Arc<FaultPlan>>,
    task: JoinHandle<()>,
}

impl StaticSiteServer {
    /// Start serving `root` on `127.0.0.1:0`.
    pub async fn start(root: PathBuf) -> Self {
        Self::launch(root, None).await
    }

    /// Start serving `root`, injecting `fault` into the MP4 export worker's wasm fetch.
    pub async fn start_with_fault(root: PathBuf, fault: WorkerWasmFault) -> Self {
        let plan = FaultPlan {
            fault,
            fetches: AtomicU64::new(0),
        };
        Self::launch(root, Some(Arc::new(plan))).await
    }

    /// Number of MP4 export `.wasm` requests seen by a fault-injecting server.
    #[must_use]
    pub fn mp4_wasm_fetches(&self) -> u64 {
        self.fault
            .as_ref()
            .map_or(0, |p| p.fetches.load(Ordering::SeqCst))
    }

    async fn launch(root: PathBuf, fault: Option<Arc<FaultPlan>>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0")
            .await
            .expect("bind loopback static server");
        let addr = listener.local_addr().expect("local addr");
        let bad_responses = Arc::new(Mutex::new(Vec::new()));
        let bad_clone = Arc::clone(&bad_responses);
        let plan = fault.clone();
        let task = tokio::spawn(async move {
            while let Ok((stream, _)) = listener.accept().await {
                let r = root.clone();
                let bad = Arc::clone(&bad_clone);
                let plan = plan.clone();
                tokio::spawn(async move {
                    serve_connection(stream, &r, &bad, plan.as_deref()).await;
                });
            }
        });
        Self {
            addr,
            bad_responses,
            fault,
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
    const MIME_TABLE: &[(&str, &str)] = &[
        ("html", "text/html; charset=utf-8"),
        ("js", "application/javascript; charset=utf-8"),
        ("mjs", "application/javascript; charset=utf-8"),
        ("wasm", "application/wasm"),
        ("css", "text/css; charset=utf-8"),
        ("svg", "image/svg+xml"),
        ("json", "application/json; charset=utf-8"),
    ];
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    MIME_TABLE
        .iter()
        .find_map(|&(k, v)| (k == ext).then_some(v))
        .unwrap_or("application/octet-stream")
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

/// The fault to apply to `target`, if it is a worker (non-first) MP4 export wasm fetch.
fn fault_for(target: &str, plan: Option<&FaultPlan>) -> Option<WorkerWasmFault> {
    let plan = plan?;
    if !(target.contains("/mp4-export/") && target.ends_with(".wasm")) {
        return None;
    }
    (plan.fetches.fetch_add(1, Ordering::SeqCst) > 0).then_some(plan.fault)
}

async fn apply_fault(stream: &mut TcpStream, fault: WorkerWasmFault) {
    match fault {
        WorkerWasmFault::Stall => std::future::pending::<()>().await,
        WorkerWasmFault::ServerError => {
            let _ = stream
                .write_all(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                .await;
        }
    }
}

async fn read_http_head(stream: &mut TcpStream) -> Option<String> {
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    while buf.len() < 8192 {
        let Ok(n) = stream.read(&mut chunk).await else {
            return None;
        };
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    (!buf.is_empty()).then(|| String::from_utf8_lossy(&buf).into_owned())
}

async fn serve_connection(
    mut stream: TcpStream,
    root: &StdPath,
    bad_responses: &Arc<Mutex<Vec<String>>>,
    plan: Option<&FaultPlan>,
) {
    let Some(req) = read_http_head(&mut stream).await else {
        return;
    };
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
    if let Some(fault) = fault_for(target, plan) {
        apply_fault(&mut stream, fault).await;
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

/// A cold CI runner starting several Chromes at once can pass chromiumoxide's default of 20 s.
const LAUNCH_TIMEOUT: Duration = Duration::from_secs(60);
/// The first launch and one retry.
const LAUNCH_ATTEMPTS: usize = 2;

async fn launch_once(
    chrome: &str,
    timeout: Duration,
    extra: &[&str],
    profile_dir: &StdPath,
) -> Result<(CdpBrowser, Handler), CdpError> {
    std::fs::create_dir_all(profile_dir).expect("create isolated chrome profile dir");
    let cfg = CdpConfig::builder()
        .no_sandbox()
        .arg("--enable-unsafe-swiftshader")
        .args(extra.iter().copied())
        .window_size(1280, 900)
        .user_data_dir(profile_dir)
        .chrome_executable(chrome)
        .launch_timeout(timeout)
        .build()
        .expect("build headless chrome config");
    CdpBrowser::launch(cfg).await
}

/// Start Chrome in a fresh profile. A start that times out (chromiumoxide kills that Chrome) is
/// tried once more; any other failure is returned at once.
async fn launch_chrome(
    chrome: &str,
    timeout: Duration,
    extra: &[&str],
) -> Result<(CdpBrowser, Handler, PathBuf), CdpError> {
    let mut attempt = 1;
    loop {
        let profile_dir = unique_profile_dir();
        match launch_once(chrome, timeout, extra, &profile_dir).await {
            Ok((browser, handler)) => return Ok((browser, handler, profile_dir)),
            Err(err) => {
                let _ = std::fs::remove_dir_all(&profile_dir);
                if attempt == LAUNCH_ATTEMPTS || !matches!(err, CdpError::LaunchTimeout(_)) {
                    return Err(err);
                }
                eprintln!("Chrome launch {attempt} of {LAUNCH_ATTEMPTS} failed: {err}");
                attempt += 1;
            }
        }
    }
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
        Self::launch_with_args(&[]).await
    }

    /// [`Self::launch`] with extra Chrome switches, e.g. to take a codec away.
    pub async fn launch_with_args(extra: &[&str]) -> Self {
        let (browser, mut handler, profile_dir) =
            launch_chrome(&find_chrome(), LAUNCH_TIMEOUT, extra)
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

    /// Save page-initiated downloads into `dir`, so a test can read the file back.
    pub async fn allow_downloads(&self, dir: &StdPath) {
        let params = SetDownloadBehaviorParams::builder()
            .behavior(SetDownloadBehaviorBehavior::Allow)
            .download_path(dir.to_string_lossy())
            .build()
            .expect("build download behavior");
        self.browser.execute(params).await.expect("allow downloads");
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
        "finance/index.html",
        "maps/index.html",
        "terminals/index.html",
        "notebooks/index.html",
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

const NAV_TIMEOUT: Duration = Duration::from_secs(30);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum NavKind {
    DocumentAssign,
    DocumentReload,
    SameDocumentHash,
}

fn classify_navigation(current_url: Option<&str>, target_url: &str) -> NavKind {
    let Some(cur) = current_url else {
        return NavKind::DocumentAssign;
    };
    if cur == target_url {
        return NavKind::DocumentReload;
    }
    let cur_base = cur.split('#').next().unwrap_or(cur);
    let (target_base, target_has_hash) = match target_url.split_once('#') {
        Some((base, _)) => (base, true),
        None => (target_url, false),
    };
    if target_has_hash && cur_base == target_base {
        NavKind::SameDocumentHash
    } else {
        NavKind::DocumentAssign
    }
}

/// Tracks main-frame navigation completion directly from CDP events.
///
/// Works around `chromiumoxide` 0.8's `FrameManager` race where a page calling
/// `history.replaceState` immediately after `load` emits `Page.frameStartedLoading`
/// (clearing `frame.lifecycle_events`) while `Target::on_event` drops
/// `Page.frameStoppedLoading`, causing `Page::goto` to stall until timeout.
#[derive(Debug)]
struct NavTracker {
    main_frame: String,
    navigated_loader: Option<String>,
    loaded_loaders: BTreeSet<String>,
}

impl NavTracker {
    fn new(main_frame: String) -> Self {
        Self {
            main_frame,
            navigated_loader: None,
            loaded_loaders: BTreeSet::new(),
        }
    }

    fn on_frame_navigated(
        &mut self,
        frame_id: &str,
        loader_id: &str,
        url: &str,
        unreachable: bool,
    ) -> Result<bool, String> {
        if frame_id != self.main_frame {
            return Ok(false);
        }
        if unreachable || url.starts_with("chrome-error://") {
            return Err(format!("navigation landed on error page: {url}"));
        }
        self.navigated_loader = Some(loader_id.to_string());
        Ok(self.is_complete())
    }

    fn on_lifecycle(&mut self, frame_id: &str, loader_id: &str, name: &str) -> bool {
        if frame_id != self.main_frame {
            return false;
        }
        if name == "load" {
            self.loaded_loaders.insert(loader_id.to_string());
        }
        self.is_complete()
    }

    fn is_complete(&self) -> bool {
        self.navigated_loader
            .as_deref()
            .is_some_and(|id| self.loaded_loaders.contains(id))
    }
}

async fn trigger_navigation_js(page: &CdpPage, kind: NavKind, url: &str) -> Result<(), String> {
    let expr = match kind {
        NavKind::DocumentReload => "(() => { window.location.reload(); return true; })()".into(),
        NavKind::DocumentAssign | NavKind::SameDocumentHash => {
            let quoted =
                serde_json::to_string(url).map_err(|e| format!("encode url {url}: {e}"))?;
            format!("(() => {{ window.location.assign({quoted}); return true; }})()")
        }
    };
    let params = EvaluateParams::builder()
        .expression(expr)
        .await_promise(false)
        .return_by_value(true)
        .build()
        .map_err(|e| format!("build evaluate params for {url}: {e}"))?;
    let resp = page
        .execute(params)
        .await
        .map_err(|e| format!("dispatch navigation to {url}: {e}"))?;
    if let Some(exc) = resp.result.exception_details {
        return Err(format!("navigation JS exception for {url}: {}", exc.text));
    }
    Ok(())
}

async fn await_same_document(
    within_doc: &mut chromiumoxide::listeners::EventStream<EventNavigatedWithinDocument>,
    main_frame: &str,
    url: &str,
) -> Result<(), String> {
    tokio::time::timeout(NAV_TIMEOUT, async {
        while let Some(ev) = within_doc.next().await {
            if ev.frame_id.as_ref() == main_frame && ev.url == url {
                return Ok(());
            }
        }
        Err(format!(
            "CDP stream closed waiting for same-document nav {url}"
        ))
    })
    .await
    .map_err(|_| format!("same-document navigation to {url} timed out after {NAV_TIMEOUT:?}"))?
}

async fn await_document_load(
    navigated: &mut chromiumoxide::listeners::EventStream<EventFrameNavigated>,
    lifecycle: &mut chromiumoxide::listeners::EventStream<EventLifecycleEvent>,
    tracker: &mut NavTracker,
    url: &str,
) -> Result<(), String> {
    let wait = async {
        loop {
            tokio::select! {
                ev = navigated.next() => {
                    let Some(ev) = ev else {
                        return Err(format!("frameNavigated stream closed for {url}"));
                    };
                    if tracker.on_frame_navigated(
                        ev.frame.id.as_ref(),
                        ev.frame.loader_id.as_ref(),
                        &ev.frame.url,
                        ev.frame.unreachable_url.is_some(),
                    )? {
                        return Ok(());
                    }
                }
                ev = lifecycle.next() => {
                    let Some(ev) = ev else {
                        return Err(format!("lifecycleEvent stream closed for {url}"));
                    };
                    if tracker.on_lifecycle(
                        ev.frame_id.as_ref(),
                        ev.loader_id.as_ref(),
                        &ev.name,
                    ) {
                        return Ok(());
                    }
                }
            }
        }
    };
    tokio::time::timeout(NAV_TIMEOUT, wait)
        .await
        .map_err(|_| {
            format!(
                "document load for {url} timed out after {NAV_TIMEOUT:?} (navigated_loader={:?}, loaded_loaders={:?})",
                tracker.navigated_loader, tracker.loaded_loaders
            )
        })?
}

/// Navigate `page` to `url` and wait until the main frame commits and fires its `load`
/// lifecycle event, without using `chromiumoxide`'s `Page::goto` watcher (which drops
/// `Page.frameStoppedLoading` and loses `load` when a page calls `history.replaceState`
/// immediately after load).
///
/// # Errors
/// Returns an error if the CDP listeners fail, Chrome navigates to an error page, or
/// the document does not finish loading within 30 seconds.
pub async fn navigate(page: &CdpPage, url: &str) -> Result<(), String> {
    let main_frame = page
        .mainframe()
        .await
        .map_err(|e| format!("query mainframe before {url}: {e}"))?
        .ok_or_else(|| format!("page has no main frame before {url}"))?;
    let current_url = page.url().await.ok().flatten();
    let kind = classify_navigation(current_url.as_deref(), url);

    if kind == NavKind::SameDocumentHash {
        let mut within_doc = page
            .event_listener::<EventNavigatedWithinDocument>()
            .await
            .map_err(|e| format!("listen navigatedWithinDocument for {url}: {e}"))?;
        trigger_navigation_js(page, kind, url).await?;
        return await_same_document(&mut within_doc, main_frame.as_ref(), url).await;
    }

    let mut navigated = page
        .event_listener::<EventFrameNavigated>()
        .await
        .map_err(|e| format!("listen frameNavigated for {url}: {e}"))?;
    let mut lifecycle = page
        .event_listener::<EventLifecycleEvent>()
        .await
        .map_err(|e| format!("listen lifecycleEvent for {url}: {e}"))?;
    let mut tracker = NavTracker::new(main_frame.as_ref().to_string());
    trigger_navigation_js(page, kind, url).await?;
    await_document_load(&mut navigated, &mut lifecycle, &mut tracker, url).await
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
    navigate(page, &srv.url(route))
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

struct ViewportBox {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    client_w: f64,
}

fn crop_canvas_from_viewport(
    viewport_png: &[u8],
    vbox: ViewportBox,
    route: &str,
    selector: &str,
) -> image::DynamicImage {
    let img = image::load_from_memory(viewport_png)
        .unwrap_or_else(|e| panic!("{route} {selector}: invalid viewport PNG: {e}"));
    let (iw, ih) = img.dimensions();
    let dpr = (iw as f64) / vbox.client_w.max(1.0);
    let sx = vbox.x * dpr;
    let sy = vbox.y * dpr;
    let sw = vbox.w * dpr;
    let sh = vbox.h * dpr;
    let x0 = ((sx.round().max(0.0) as u32) + 2).min(iw.saturating_sub(1));
    let y0 = ((sy.round().max(0.0) as u32) + 2).min(ih.saturating_sub(1));
    let x1 = ((sx + sw).round().max(0.0) as u32)
        .saturating_sub(2)
        .min(iw);
    let y1 = ((sy + sh).round().max(0.0) as u32)
        .saturating_sub(2)
        .min(ih);
    let w = x1.saturating_sub(x0);
    let h = y1.saturating_sub(y0);
    assert!(
        w > 100 && h > 50,
        "{route} {selector}: cropped canvas {w}x{h} out of viewport {iw}x{ih} (vx={:.1}, vy={:.1}, dpr={dpr:.2})",
        vbox.x,
        vbox.y
    );
    img.crop_imm(x0, y0, w, h)
}

async fn capture_cropped_canvas(
    page: &CdpPage,
    selector: &str,
    route: &str,
) -> image::DynamicImage {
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
    let metrics = page
        .execute(GetLayoutMetricsParams::default())
        .await
        .unwrap_or_else(|e| panic!("{route}: getLayoutMetrics failed: {e}"));
    let vp = &metrics.css_layout_viewport;
    let png = page
        .screenshot(
            ScreenshotParams::builder()
                .format(CaptureScreenshotFormat::Png)
                .build(),
        )
        .await
        .unwrap_or_else(|e| panic!("{route}: viewport screenshot for '{selector}': {e}"));
    crop_canvas_from_viewport(
        &png,
        ViewportBox {
            x: bbox.x,
            y: bbox.y,
            w: bbox.width,
            h: bbox.height,
            client_w: (vp.client_width as f64).max(1.0),
        },
        route,
        selector,
    )
}

/// Capture viewport PNG, crop the canvas element's exact viewport box (2px inset), and verify pixel diversity.
pub async fn assert_canvas_non_blank(page: &CdpPage, selector: &str, route: &str) {
    let start = Instant::now();
    let mut last_err = String::new();
    while start.elapsed() < Duration::from_secs(2) {
        let cropped = capture_cropped_canvas(page, selector, route).await;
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

/// Set CDP emulated viewport dimensions and mobile flag.
pub async fn set_viewport(page: &CdpPage, width: i64, height: i64, mobile: bool) {
    let params = SetDeviceMetricsOverrideParams::builder()
        .width(width)
        .height(height)
        .device_scale_factor(if mobile { 2.0 } else { 1.0 })
        .mobile(mobile)
        .build()
        .expect("valid viewport metrics");
    page.execute(params)
        .await
        .expect("set CDP viewport override");
}

/// Assert document CSS content width fits cleanly inside `max_width` (zero horizontal overflow).
pub async fn assert_no_horizontal_overflow(page: &CdpPage, max_width: f64, route: &str) {
    let metrics = page
        .execute(GetLayoutMetricsParams::default())
        .await
        .unwrap_or_else(|e| panic!("{route}: getLayoutMetrics failed: {e}"));
    let content_w = metrics.css_content_size.width;
    assert!(
        content_w <= max_width + 1.0,
        "{route}: horizontal overflow {content_w} > {max_width}"
    );
}

/// Capture two canvas screenshots 250ms apart and assert live pixel animation.
pub async fn assert_canvas_animates(page: &CdpPage, selector: &str, route: &str) {
    let crop_a = capture_cropped_canvas(page, selector, route).await;
    tokio::time::sleep(Duration::from_millis(260)).await;
    let crop_b = capture_cropped_canvas(page, selector, route).await;
    assert!(
        crop_a.to_rgba8().into_raw() != crop_b.to_rgba8().into_raw(),
        "{route} {selector}: canvas pixels stayed static across 260ms"
    );
}

/// Verify `[data-touch-pad]` fits within `0..=max_right` and all `[data-touch-key]` buttons are >= 48x48 px.
pub async fn assert_touch_pad_geometry(page: &CdpPage, max_right: f64, route: &str) {
    let pad = page
        .find_element("[data-touch-pad]")
        .await
        .unwrap_or_else(|e| panic!("{route}: missing [data-touch-pad]: {e}"));
    pad.scroll_into_view()
        .await
        .unwrap_or_else(|e| panic!("{route}: scroll [data-touch-pad]: {e}"));
    let pad_box = pad
        .bounding_box()
        .await
        .unwrap_or_else(|e| panic!("{route}: bbox [data-touch-pad]: {e}"));
    assert!(
        pad_box.x >= -1.0 && pad_box.x + pad_box.width <= max_right + 1.0,
        "{route}: [data-touch-pad] overflows viewport (x={}, right={}, max={max_right})",
        pad_box.x,
        pad_box.x + pad_box.width
    );
    let btns = page
        .find_elements("[data-touch-pad] [data-touch-key]")
        .await
        .unwrap_or_else(|e| panic!("{route}: query [data-touch-key]: {e}"));
    assert!(!btns.is_empty(), "{route}: no [data-touch-key] buttons");
    for btn in btns {
        let key_name = btn
            .attribute("data-touch-key")
            .await
            .ok()
            .flatten()
            .unwrap_or_default();
        let b = btn
            .bounding_box()
            .await
            .unwrap_or_else(|e| panic!("{route}: bbox for '{key_name}': {e}"));
        assert!(
            b.width >= 48.0 && b.height >= 48.0,
            "{route}: touch key '{key_name}' too small: {}x{} (< 48x48)",
            b.width,
            b.height
        );
    }
}

/// Focus `<textarea>` matching `selector`, select all, delete, and insert `new_text` via CDP Input events.
pub async fn replace_textarea_text(page: &CdpPage, route: &str, selector: &str, new_text: &str) {
    let ta = page
        .find_element(selector)
        .await
        .unwrap_or_else(|e| panic!("{route}: missing textarea '{selector}': {e}"));
    ta.scroll_into_view()
        .await
        .unwrap_or_else(|e| panic!("{route}: scroll '{selector}': {e}"));
    ta.click()
        .await
        .unwrap_or_else(|e| panic!("{route}: click '{selector}': {e}"));
    tokio::time::sleep(Duration::from_millis(40)).await;

    let ctrl_a_down = DispatchKeyEventParams::builder()
        .r#type(DispatchKeyEventType::RawKeyDown)
        .modifiers(2)
        .windows_virtual_key_code(65)
        .code("KeyA")
        .key("a")
        .build()
        .expect("ctrl+a down");
    let ctrl_a_up = DispatchKeyEventParams::builder()
        .r#type(DispatchKeyEventType::KeyUp)
        .modifiers(2)
        .windows_virtual_key_code(65)
        .code("KeyA")
        .key("a")
        .build()
        .expect("ctrl+a up");
    page.execute(ctrl_a_down).await.expect("send ctrl+a down");
    page.execute(ctrl_a_up).await.expect("send ctrl+a up");
    ta.press_key("Backspace")
        .await
        .unwrap_or_else(|e| panic!("{route}: clear '{selector}': {e}"));
    page.execute(InsertTextParams::new(new_text))
        .await
        .unwrap_or_else(|e| panic!("{route}: insert text in '{selector}': {e}"));
    tokio::time::sleep(Duration::from_millis(80)).await;
    let current = ta
        .property("value")
        .await
        .ok()
        .flatten()
        .and_then(|v| v.as_str().map(ToString::to_string))
        .unwrap_or_default();
    assert_eq!(
        current.trim(),
        new_text.trim(),
        "{route}: textarea '{selector}' value did not update via CDP Input"
    );
}

#[cfg(test)]
mod nav_tests {
    use super::*;

    #[test]
    fn nav_tracker_completes_regardless_of_event_order_and_ignores_replace_state() {
        let mut tracker = NavTracker::new("F1".into());
        assert!(!tracker
            .on_frame_navigated("F1", "L2", "http://127.0.0.1/games/frogger-2d/", false)
            .unwrap());
        assert!(tracker.on_lifecycle("F1", "L2", "load"));
        // Subsequent replaceState / child-frame events do not undo completion.
        assert!(tracker.on_lifecycle("F1", "L2", "firstPaint"));
        assert!(tracker.is_complete());

        // Reverse order: load observed before frameNavigated still completes once navigated arrives.
        let mut rev = NavTracker::new("F1".into());
        assert!(!rev.on_lifecycle("F1", "L3", "load"));
        assert!(rev
            .on_frame_navigated(
                "F1",
                "L3",
                "http://127.0.0.1/simulations/wave-equation-2d/",
                false
            )
            .unwrap());
    }

    #[test]
    fn nav_tracker_ignores_stale_loaders_and_child_frames() {
        let mut tracker = NavTracker::new("F1".into());
        assert!(!tracker.on_lifecycle("F1", "L_OLD", "load"));
        assert!(!tracker
            .on_frame_navigated("CHILD", "L_CHILD", "http://127.0.0.1/sub", false)
            .unwrap());
        assert!(!tracker.on_lifecycle("CHILD", "L_CHILD", "load"));
        assert!(!tracker
            .on_frame_navigated(
                "F1",
                "L_NEW",
                "http://127.0.0.1/games/minesweeper-2d/",
                false
            )
            .unwrap());
        assert!(!tracker.is_complete());
        assert!(tracker.on_lifecycle("F1", "L_NEW", "load"));
    }

    #[test]
    fn nav_tracker_fails_fast_on_chrome_error_page() {
        let mut tracker = NavTracker::new("F1".into());
        let err = tracker
            .on_frame_navigated("F1", "L_ERR", "chrome-error://chromewebdata/", true)
            .expect_err("error page must fail");
        assert!(err.contains("error page"));
    }

    #[test]
    fn classify_navigation_distinguishes_assign_reload_and_hash() {
        assert_eq!(
            classify_navigation(None, "http://127.0.0.1/"),
            NavKind::DocumentAssign
        );
        assert_eq!(
            classify_navigation(
                Some("about:blank"),
                "http://127.0.0.1/games/frogger-2d/#p=abc"
            ),
            NavKind::DocumentAssign
        );
        assert_eq!(
            classify_navigation(
                Some("http://127.0.0.1/games/frogger-2d/#p=abc"),
                "about:blank"
            ),
            NavKind::DocumentAssign
        );
        assert_eq!(
            classify_navigation(
                Some("http://127.0.0.1/games/frogger-2d/#p=abc"),
                "http://127.0.0.1/games/frogger-2d/",
            ),
            NavKind::DocumentAssign
        );
        assert_eq!(
            classify_navigation(
                Some("http://127.0.0.1/games/frogger-2d/"),
                "http://127.0.0.1/games/frogger-2d/#p=abc",
            ),
            NavKind::SameDocumentHash
        );
        assert_eq!(
            classify_navigation(
                Some("http://127.0.0.1/games/frogger-2d/#p=abc"),
                "http://127.0.0.1/games/frogger-2d/#p=def",
            ),
            NavKind::SameDocumentHash
        );
        assert_eq!(
            classify_navigation(
                Some("http://127.0.0.1/games/frogger-2d/"),
                "http://127.0.0.1/games/frogger-2d/",
            ),
            NavKind::DocumentReload
        );
    }

    #[tokio::test]
    async fn read_http_head_handles_empty_close_and_split_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
        let addr = listener.local_addr().expect("addr");

        let client_empty = tokio::spawn(async move {
            let _s = TcpStream::connect(addr).await.expect("connect empty");
        });
        let (mut srv_empty, _) = listener.accept().await.expect("accept empty");
        client_empty.await.expect("join empty");
        assert!(read_http_head(&mut srv_empty).await.is_none());

        let client_split = tokio::spawn(async move {
            let mut s = TcpStream::connect(addr).await.expect("connect split");
            s.write_all(b"GET /games/minesweeper-2d/ HTTP/1.1\r\n")
                .await
                .expect("write part 1");
            tokio::time::sleep(Duration::from_millis(10)).await;
            s.write_all(b"Host: 127.0.0.1\r\n\r\n")
                .await
                .expect("write part 2");
        });
        let (mut srv_split, _) = listener.accept().await.expect("accept split");
        let head = read_http_head(&mut srv_split).await.expect("read split");
        client_split.await.expect("join split");
        assert!(head.starts_with("GET /games/minesweeper-2d/ HTTP/1.1\r\n"));
        assert!(head.ends_with("\r\n\r\n"));
    }
}

#[cfg(test)]
mod launch_tests {
    use super::*;
    use std::os::unix::fs::PermissionsExt;

    /// Launch a stand-in for Chrome that runs `body`; returns the error and how often it started.
    async fn launch_fake(body: &str) -> (CdpError, usize) {
        let dir = unique_profile_dir();
        std::fs::create_dir_all(&dir).expect("create fake chrome dir");
        let (exe, starts) = (dir.join("chrome"), dir.join("starts"));
        let script = format!("#!/bin/sh\necho x >> '{}'\n{body}\n", starts.display());
        std::fs::write(&exe, script).expect("write fake chrome");
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).expect("chmod");
        let timeout = Duration::from_secs(2);
        let err = launch_chrome(&exe.to_string_lossy(), timeout, &[])
            .await
            .err()
            .expect("a fake Chrome cannot launch");
        let started = std::fs::read_to_string(&starts)
            .expect("fake chrome started")
            .lines()
            .count();
        let _ = std::fs::remove_dir_all(&dir);
        (err, started)
    }

    #[tokio::test]
    async fn a_launch_that_times_out_is_retried_once_and_a_crash_is_not() {
        let (err, started) = launch_fake("exec sleep 60").await;
        assert!(matches!(err, CdpError::LaunchTimeout(_)), "{err}");
        assert_eq!(started, LAUNCH_ATTEMPTS);
        let (err, started) = launch_fake("exit 3").await;
        assert!(!matches!(err, CdpError::LaunchTimeout(_)), "{err}");
        assert_eq!(started, 1);
    }
}
