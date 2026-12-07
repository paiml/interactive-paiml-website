//! Synchronous zero-flake Chrome DevTools Protocol (CDP) driver using `tungstenite`.

use crate::ctx_err;
use crate::pixel::decode_base64;
use serde_json::{json, Value};
use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};
use tungstenite::{client, Message, WebSocket};

/// Transport abstraction allowing deterministic unit testing of CDP logic without spawning Chrome.
pub trait CdpDriver {
    /// Navigate active page to `url` and wait until `document.readyState === "complete"`.
    fn navigate(&mut self, url: &str) -> Result<(), String>;
    /// Evaluate JavaScript expression returning a JSON value.
    fn eval_json(&mut self, expr: &str) -> Result<Value, String>;
    /// Dispatch a left mouse click at viewport `(x, y)`.
    fn click(&mut self, x: f64, y: f64) -> Result<(), String>;
    /// Dispatch a CDP keyboard event (`rawKeyDown` or `keyUp`).
    fn key_event(&mut self, kind: &str, key: &str, code: &str, vk: i64) -> Result<(), String>;
    /// Capture a PNG screenshot clipped to page coordinates `(x, y, width, height)`.
    fn capture_clip_png(&mut self, x: f64, y: f64, w: f64, h: f64) -> Result<Vec<u8>, String>;
    /// Install a test-harness init script via `Page.addScriptToEvaluateOnNewDocument`.
    fn add_init_script(&mut self, source: &str) -> Result<(), String>;
    /// Emulate `prefers-reduced-motion` media feature (`"no-preference"` or `"reduce"`).
    fn set_emulated_media(&mut self, reduced_motion: &str) -> Result<(), String>;
    /// Resize viewport and device scale factor via `Emulation.setDeviceMetricsOverride`.
    fn set_viewport(&mut self, width: u32, height: u32, dpr: f64) -> Result<(), String>;
    /// Grant `clipboardSanitizedWrite` permission for `origin` via `Browser.grantPermissions`.
    fn grant_clipboard_permission(&mut self, origin: &str) -> Result<(), String>;
    /// Configure browser download directory via `Browser.setDownloadBehavior`.
    fn set_download_dir(&mut self, dir: &Path) -> Result<(), String>;
    /// Drain any console errors, uncaught exceptions, or browser error logs captured so far.
    fn take_console_errors(&mut self) -> Vec<String>;
    /// Drain any CDP `Network.*` HTTP >= 400, load failure, or WebSocket errors captured so far.
    fn take_network_errors(&mut self) -> Vec<String>;
}

/// Abstract WebSocket message transport for `WsCdpClient`.
pub trait WsTransport {
    fn send_text(&mut self, text: String) -> Result<(), String>;
    fn read_text(&mut self) -> Result<Option<String>, String>;
}

impl<S: Read + Write> WsTransport for WebSocket<S> {
    fn send_text(&mut self, text: String) -> Result<(), String> {
        ctx_err("cdp ws send", self.send(Message::Text(text.into())))
    }

    fn read_text(&mut self) -> Result<Option<String>, String> {
        loop {
            let msg = self.read().map_err(|e| format!("cdp ws read: {e}"))?;
            if let Some(res) = self.classify_ws_msg(msg) {
                return Ok(res);
            }
        }
    }
}

trait WsMsgClassifier {
    fn classify_ws_msg(&mut self, msg: Message) -> Option<Option<String>>;
}

impl<S: Read + Write> WsMsgClassifier for WebSocket<S> {
    fn classify_ws_msg(&mut self, msg: Message) -> Option<Option<String>> {
        match msg {
            Message::Text(txt) => Some(Some(txt.to_string())),
            Message::Ping(payload) => {
                let _ = self.send(Message::Pong(payload));
                None
            }
            Message::Close(_) => Some(None),
            _ => None,
        }
    }
}

/// CDP JSON-RPC client over a synchronous WebSocket connection.
pub struct WsCdpClient {
    ws: Box<dyn WsTransport>,
    next_id: u64,
    console_errors: Vec<String>,
    network_errors: Vec<String>,
}

fn format_console_api_error(params: &Value) -> Option<String> {
    let kind = params.get("type").and_then(Value::as_str).unwrap_or("");
    if kind != "error" && kind != "assert" {
        return None;
    }
    let args: Vec<&str> = params
        .get("args")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|a| a.get("value").and_then(Value::as_str))
        .collect();
    Some(format!("console.{kind}: {}", args.join(" ")))
}

fn format_exception_error(params: &Value) -> String {
    let det = params.get("exceptionDetails").unwrap_or(&Value::Null);
    let txt = det
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("exception");
    let desc = det
        .get("exception")
        .and_then(|e| e.get("description"))
        .and_then(Value::as_str)
        .unwrap_or("");
    format!("exception: {txt} {desc}")
}

fn format_log_entry_error(params: &Value) -> Option<String> {
    let entry = params.get("entry").unwrap_or(&Value::Null);
    if entry.get("level").and_then(Value::as_str) != Some("error") {
        return None;
    }
    let txt = entry
        .get("text")
        .and_then(Value::as_str)
        .unwrap_or("log error");
    Some(format!("log.error: {txt}"))
}

fn format_network_response_error(params: &Value) -> Option<String> {
    let resp = params.get("response").unwrap_or(&Value::Null);
    let status = resp.get("status").and_then(Value::as_u64).unwrap_or(0);
    if status < 400 {
        return None;
    }
    let url = resp.get("url").and_then(Value::as_str).unwrap_or("");
    Some(format!("http.{status}: {url}"))
}

fn format_network_loading_failed(params: &Value) -> Option<String> {
    if params.get("canceled").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let err = params
        .get("errorText")
        .and_then(Value::as_str)
        .unwrap_or("loadingFailed");
    Some(format!("net.failed: {err}"))
}

fn format_network_event(method: &str, params: &Value) -> Option<String> {
    match method {
        "Network.responseReceived" => format_network_response_error(params),
        "Network.loadingFailed" => format_network_loading_failed(params),
        "Network.webSocketHandshakeResponseReceived" => {
            let status = params
                .get("response")
                .and_then(|r| r.get("status"))
                .and_then(Value::as_u64)
                .unwrap_or(0);
            (status >= 400).then(|| format!("ws.http.{status}"))
        }
        "Network.webSocketFrameError" => {
            let err = params
                .get("errorMessage")
                .and_then(Value::as_str)
                .unwrap_or("ws error");
            Some(format!("ws.error: {err}"))
        }
        _ => None,
    }
}

fn record_cdp_event(
    console_errors: &mut Vec<String>,
    network_errors: &mut Vec<String>,
    msg: &Value,
) {
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        return;
    };
    let params = msg.get("params").unwrap_or(&Value::Null);
    let console_entry = match method {
        "Runtime.consoleAPICalled" => format_console_api_error(params),
        "Runtime.exceptionThrown" => Some(format_exception_error(params)),
        "Log.entryAdded" => format_log_entry_error(params),
        _ => None,
    };
    if let Some(err) = console_entry {
        console_errors.push(err);
    }
    if let Some(err) = format_network_event(method, params) {
        network_errors.push(err);
    }
}

fn expected_pathname(url: &str) -> &str {
    let Some(after_scheme) = url.split("://").nth(1) else {
        return "/";
    };
    match after_scheme.find('/') {
        Some(idx) => after_scheme[idx..].split(['?', '#']).next().unwrap_or("/"),
        None => "/",
    }
}

impl WsCdpClient {
    /// Connect to a CDP page WebSocket URL (`ws://127.0.0.1:<port>/devtools/page/...`) and enable domains.
    pub fn connect_page(ws_url: &str) -> Result<Self, String> {
        let host_port = ws_url
            .strip_prefix("ws://")
            .and_then(|s| s.split('/').next())
            .ok_or_else(|| format!("invalid ws url: {ws_url}"))?;
        let sock = ctx_err("cdp tcp connect", TcpStream::connect(host_port))?;
        let _ = sock.set_read_timeout(Some(Duration::from_secs(15)));
        let _ = sock.set_write_timeout(Some(Duration::from_secs(15)));
        let (ws, _) = client(ws_url, sock).map_err(|e| format!("cdp connect {ws_url}: {e}"))?;
        let mut client = Self::new(Box::new(ws));
        client.enable_domains()?;
        Ok(client)
    }

    /// Construct a client from any `WsTransport` and start at command ID 1.
    pub fn new(ws: Box<dyn WsTransport>) -> Self {
        Self {
            ws,
            next_id: 1,
            console_errors: Vec::new(),
            network_errors: Vec::new(),
        }
    }

    /// Enable `Page`, `Runtime`, `Log`, and `Network` domains so console/exception/network errors are captured.
    pub fn enable_domains(&mut self) -> Result<(), String> {
        self.send_cmd("Page.enable", json!({}))?;
        self.send_cmd("Runtime.enable", json!({}))?;
        self.send_cmd("Log.enable", json!({}))?;
        self.send_cmd("Network.enable", json!({}))?;
        Ok(())
    }

    /// Send a CDP command and wait for the matching JSON-RPC response ID.
    pub fn send_cmd(&mut self, method: &str, params: Value) -> Result<Value, String> {
        let id = self.next_id;
        self.next_id += 1;
        let payload = json!({ "id": id, "method": method, "params": params }).to_string();
        self.ws.send_text(payload)?;

        loop {
            let Some(raw) = self.ws.read_text()? else {
                return Err(format!("cdp socket closed while waiting for {method}"));
            };
            let msg: Value =
                serde_json::from_str(&raw).map_err(|e| format!("cdp invalid JSON: {e}"))?;
            if msg.get("id").and_then(Value::as_u64) == Some(id) {
                if let Some(err) = msg.get("error") {
                    return Err(format!("cdp error on {method}: {err}"));
                }
                return Ok(msg.get("result").cloned().unwrap_or(Value::Null));
            }
            record_cdp_event(&mut self.console_errors, &mut self.network_errors, &msg);
        }
    }

    /// Navigate with explicit timeout (used by tests and `CdpDriver::navigate`).
    pub fn navigate_with_timeout(&mut self, url: &str, timeout: Duration) -> Result<(), String> {
        let res = self.send_cmd("Page.navigate", json!({ "url": url }))?;
        if let Some(err) = res.get("errorText").and_then(Value::as_str) {
            return Err(format!("navigate {url}: {err}"));
        }
        let check_js = format!(
            "document.readyState === 'complete' && location.pathname === {}",
            json!(expected_pathname(url))
        );
        let deadline = Instant::now() + timeout;
        while Instant::now() < deadline {
            if self.eval_json(&check_js)?.as_bool() == Some(true) {
                return Ok(());
            }
            thread::sleep(Duration::from_millis(20));
        }
        Err(format!(
            "timed out waiting for readyState=complete on {url}"
        ))
    }
}

impl CdpDriver for WsCdpClient {
    fn navigate(&mut self, url: &str) -> Result<(), String> {
        self.navigate_with_timeout(url, Duration::from_secs(10))
    }

    fn eval_json(&mut self, expr: &str) -> Result<Value, String> {
        let res = self.send_cmd(
            "Runtime.evaluate",
            json!({
                "expression": expr,
                "returnByValue": true,
                "awaitPromise": true
            }),
        )?;
        if let Some(exc) = res.get("exceptionDetails") {
            let text = exc
                .get("text")
                .and_then(Value::as_str)
                .unwrap_or("JS error");
            return Err(format!("Runtime.evaluate failed: {text}"));
        }
        Ok(res
            .get("result")
            .and_then(|r| r.get("value"))
            .cloned()
            .unwrap_or(Value::Null))
    }

    fn click(&mut self, x: f64, y: f64) -> Result<(), String> {
        let events = [
            json!({ "type": "mouseMoved", "x": x, "y": y }),
            json!({ "type": "mousePressed", "x": x, "y": y, "button": "left", "clickCount": 1 }),
            json!({ "type": "mouseReleased", "x": x, "y": y, "button": "left", "clickCount": 1 }),
        ];
        for ev in events {
            self.send_cmd("Input.dispatchMouseEvent", ev)?;
        }
        Ok(())
    }

    fn key_event(&mut self, kind: &str, key: &str, code: &str, vk: i64) -> Result<(), String> {
        self.send_cmd(
            "Input.dispatchKeyEvent",
            json!({
                "type": kind,
                "key": key,
                "code": code,
                "windowsVirtualKeyCode": vk,
                "nativeVirtualKeyCode": vk
            }),
        )?;
        Ok(())
    }

    fn capture_clip_png(&mut self, x: f64, y: f64, w: f64, h: f64) -> Result<Vec<u8>, String> {
        let res = self.send_cmd(
            "Page.captureScreenshot",
            json!({
                "format": "png",
                "captureBeyondViewport": true,
                "clip": { "x": x, "y": y, "width": w, "height": h, "scale": 1.0 }
            }),
        )?;
        let data = res
            .get("data")
            .and_then(Value::as_str)
            .ok_or_else(|| "missing screenshot data".to_string())?;
        decode_base64(data)
    }

    fn add_init_script(&mut self, source: &str) -> Result<(), String> {
        self.send_cmd(
            "Page.addScriptToEvaluateOnNewDocument",
            json!({ "source": source }),
        )?;
        Ok(())
    }

    fn set_emulated_media(&mut self, reduced_motion: &str) -> Result<(), String> {
        self.send_cmd(
            "Emulation.setEmulatedMedia",
            json!({
                "features": [{ "name": "prefers-reduced-motion", "value": reduced_motion }]
            }),
        )?;
        Ok(())
    }

    fn set_viewport(&mut self, width: u32, height: u32, dpr: f64) -> Result<(), String> {
        self.send_cmd(
            "Emulation.setDeviceMetricsOverride",
            json!({
                "width": width,
                "height": height,
                "deviceScaleFactor": dpr,
                "mobile": width < 600
            }),
        )?;
        Ok(())
    }

    fn grant_clipboard_permission(&mut self, origin: &str) -> Result<(), String> {
        self.send_cmd(
            "Browser.grantPermissions",
            json!({
                "origin": origin,
                "permissions": ["clipboardSanitizedWrite"]
            }),
        )?;
        Ok(())
    }

    fn set_download_dir(&mut self, dir: &Path) -> Result<(), String> {
        self.send_cmd(
            "Browser.setDownloadBehavior",
            json!({
                "behavior": "allow",
                "downloadPath": dir.to_string_lossy(),
                "eventsEnabled": true
            }),
        )?;
        Ok(())
    }

    fn take_console_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.console_errors)
    }

    fn take_network_errors(&mut self) -> Vec<String> {
        std::mem::take(&mut self.network_errors)
    }
}

/// Default Chrome/Chromium candidates checked in priority order.
pub const DEFAULT_CHROME_CANDIDATES: &[&str] = &[
    "/usr/local/bin/chrome-headless-shell",
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    "/usr/bin/chrome",
];

/// Locate a Chrome executable using `CHROME_PATH` override or standard paths.
pub fn find_chrome_with(env_val: Option<&str>, candidates: &[&str]) -> Result<String, String> {
    if let Some(p) = env_val.filter(|s| !s.is_empty() && Path::new(s).is_file()) {
        return Ok(p.to_string());
    }
    for cand in candidates {
        if Path::new(cand).is_file() {
            return Ok((*cand).to_string());
        }
    }
    Err(
        "No Chrome/chrome-headless-shell executable found (checked CHROME_PATH and standard paths)"
            .into(),
    )
}

/// Locate Chrome executable in the current environment.
pub fn find_chrome() -> Result<String, String> {
    let env_val = std::env::var("CHROME_PATH").ok();
    find_chrome_with(env_val.as_deref(), DEFAULT_CHROME_CANDIDATES)
}

/// Extract port from Chrome stderr `DevTools listening on ws://127.0.0.1:<port>/...`.
#[must_use]
pub fn parse_devtools_port(line: &str) -> Option<u16> {
    let ws = line.split("DevTools listening on ").nth(1)?.trim();
    let after_scheme = ws.strip_prefix("ws://")?;
    let host_port = after_scheme.split('/').next()?;
    let port_str = host_port.rsplit(':').next()?;
    port_str.parse::<u16>().ok()
}

fn parse_content_length(headers: &str) -> usize {
    headers
        .lines()
        .find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case("content-length")
                .then(|| v.trim().parse::<usize>().ok())
                .flatten()
        })
        .unwrap_or(0)
}

fn read_http_response(stream: &mut TcpStream) -> Result<String, String> {
    let mut raw = Vec::new();
    let mut buf = [0u8; 4096];
    let header_end = loop {
        let n = ctx_err("read /json/list", stream.read(&mut buf))?;
        if n == 0 {
            return Err("unexpected EOF from /json/list".into());
        }
        raw.extend_from_slice(&buf[..n]);
        if let Some(pos) = raw.windows(4).position(|w| w == b"\r\n\r\n") {
            break pos + 4;
        }
    };
    let headers = String::from_utf8_lossy(&raw[..header_end]);
    let content_len = parse_content_length(&headers);
    while raw.len() < header_end + content_len {
        let n = ctx_err("read /json/list body", stream.read(&mut buf))?;
        if n == 0 {
            break;
        }
        raw.extend_from_slice(&buf[..n]);
    }
    Ok(String::from_utf8_lossy(&raw[header_end..]).into_owned())
}

/// Query Chrome's `/json/list` HTTP endpoint for the first page target WebSocket URL.
pub fn fetch_page_ws_url(port: u16) -> Result<String, String> {
    for attempt in 0..10 {
        let mut stream = ctx_err("connect devtools", TcpStream::connect(("127.0.0.1", port)))?;
        let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
        let req = format!(
            "GET /json/list HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\nConnection: close\r\n\r\n"
        );
        ctx_err("write /json/list", stream.write_all(req.as_bytes()))?;
        let body = read_http_response(&mut stream)?;
        let targets: Value = ctx_err("parse /json/list JSON", serde_json::from_str(&body))?;
        if let Some(ws) = targets
            .as_array()
            .into_iter()
            .flatten()
            .find(|t| t.get("type").and_then(Value::as_str) == Some("page"))
            .and_then(|t| t.get("webSocketDebuggerUrl").and_then(Value::as_str))
        {
            return Ok(ws.to_string());
        }
        if attempt < 9 {
            thread::sleep(Duration::from_millis(50));
        }
    }
    Err("no page target in /json/list".into())
}

/// Managed headless Chrome child process with an isolated temporary user-data directory.
pub struct ChromeProcess {
    child: Child,
    user_data_dir: PathBuf,
    port: u16,
}

fn read_devtools_port_from_stderr(stderr: std::process::ChildStderr, tx: &mpsc::Sender<u16>) {
    let reader = BufReader::new(stderr);
    let mut sent = false;
    for line in reader.lines().map_while(Result::ok) {
        if !sent {
            if let Some(p) = parse_devtools_port(&line) {
                let _ = tx.send(p);
                sent = true;
            }
        }
    }
}

static CHROME_DIR_SEQ: AtomicU64 = AtomicU64::new(1);

impl ChromeProcess {
    /// Launch `chrome_bin` with SwiftShader WebGL2 enabled and wait for its DevTools port.
    pub fn launch(chrome_bin: &str, timeout: Duration) -> Result<Self, String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let seq = CHROME_DIR_SEQ.fetch_add(1, Ordering::Relaxed);
        let user_data_dir = std::env::temp_dir().join(format!(
            "ipaiml-chrome-{}-{nanos}-{seq}",
            std::process::id()
        ));
        ctx_err("create user-data-dir", fs::create_dir_all(&user_data_dir))?;

        let mut child = ctx_err(
            "spawn chrome",
            Command::new(chrome_bin)
                .args([
                    "--headless",
                    "--no-sandbox",
                    "--disable-gpu-sandbox",
                    "--use-gl=angle",
                    "--use-angle=swiftshader",
                    "--enable-webgl",
                    "--enable-unsafe-swiftshader",
                    "--font-render-hinting=none",
                    "--disable-lcd-text",
                    "--disable-dev-shm-usage",
                    "--no-first-run",
                    "--no-default-browser-check",
                    "--mute-audio",
                    "--window-size=1280,900",
                    "--remote-debugging-port=0",
                ])
                .arg(format!("--user-data-dir={}", user_data_dir.display()))
                .arg("about:blank")
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::piped())
                .spawn(),
        )?;

        let stderr = child.stderr.take().expect("piped stderr");
        let (tx, rx) = mpsc::channel();
        thread::spawn(move || read_devtools_port_from_stderr(stderr, &tx));

        match rx.recv_timeout(timeout) {
            Ok(port) => Ok(Self {
                child,
                user_data_dir,
                port,
            }),
            Err(_) => {
                let _ = child.kill();
                let _ = child.wait();
                let _ = fs::remove_dir_all(&user_data_dir);
                Err(format!(
                    "timed out waiting for DevTools port from {chrome_bin}"
                ))
            }
        }
    }

    /// Connect a `WsCdpClient` to this Chrome process's page target.
    pub fn connect_page(&self) -> Result<WsCdpClient, String> {
        let ws_url = fetch_page_ws_url(self.port)?;
        WsCdpClient::connect_page(&ws_url)
    }
}

impl Drop for ChromeProcess {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
        let _ = fs::remove_dir_all(&self.user_data_dir);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::os::unix::fs::PermissionsExt;

    #[test]
    fn finds_chrome_parses_ports_and_queries_json_list() {
        let dir = std::env::temp_dir().join(format!("ipaiml-cdp-helpers-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let fake = dir.join("fake-chrome");
        fs::write(
            &fake,
            "#!/bin/sh\necho '[000:INFO] starting' >&2\necho 'DevTools listening on ws://127.0.0.1:9999/devtools/browser/x' >&2\necho '[000:INFO] running' >&2\nsleep 2\n",
        )
        .unwrap();
        assert_eq!(expected_pathname("http://x/a?q=1"), "/a");
        assert_eq!(expected_pathname("http://ok"), "/");
        assert_eq!(expected_pathname("bare"), "/");
        fs::set_permissions(&fake, fs::Permissions::from_mode(0o755)).unwrap();

        let f_str = fake.to_string_lossy().to_string();
        assert_eq!(find_chrome_with(Some(&f_str), &[]).unwrap(), f_str);
        assert_eq!(find_chrome_with(None, &[&f_str]).unwrap(), f_str);
        assert!(find_chrome_with(Some("/nonexistent"), &["/nope"]).is_err());

        assert_eq!(
            parse_devtools_port("DevTools listening on ws://127.0.0.1:41234/devtools/browser/abc"),
            Some(41234)
        );
        assert_eq!(parse_devtools_port("unrelated log line"), None);

        // Mock /json/list server: first empty array (triggers retry), then split-write page target.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for idx in 0..2 {
                let (mut s, _) = listener.accept().unwrap();
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf);
                if idx == 0 {
                    let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]");
                } else {
                    let body = r#"[{"type":"page","webSocketDebuggerUrl":"ws://127.0.0.1:1/devtools/page/1"}]"#;
                    let hdr = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n", body.len());
                    let _ = s.write_all(&hdr.as_bytes()[..12]);
                    thread::sleep(Duration::from_millis(15));
                    let _ = s.write_all(&hdr.as_bytes()[12..]);
                    thread::sleep(Duration::from_millis(15));
                    let _ = s.write_all(&body.as_bytes()[..10]);
                    thread::sleep(Duration::from_millis(15));
                    let _ = s.write_all(&body.as_bytes()[10..]);
                }
            }
        });
        assert_eq!(
            fetch_page_ws_url(port).unwrap(),
            "ws://127.0.0.1:1/devtools/page/1"
        );
        assert!(fetch_page_ws_url(1).is_err());

        // Mock /json/list returning EOF before headers, truncated body, and non-page targets.
        let eof_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let eof_port = eof_listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut s, _) = eof_listener.accept().unwrap();
            let mut buf = [0u8; 256];
            let _ = s.read(&mut buf);
            drop(s);
        });
        assert!(fetch_page_ws_url(eof_port).is_err());

        let trunc_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let trunc_port = trunc_listener.local_addr().unwrap().port();
        thread::spawn(move || {
            let (mut s, _) = trunc_listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 99\r\n\r\n[");
        });
        assert!(fetch_page_ws_url(trunc_port).is_err());

        let empty_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let empty_port = empty_listener.local_addr().unwrap().port();
        thread::spawn(move || {
            for _ in 0..10 {
                let (mut s, _) = empty_listener.accept().unwrap();
                let mut buf = [0u8; 512];
                let _ = s.read(&mut buf);
                let _ = s.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 2\r\n\r\n[]");
            }
        });
        assert!(fetch_page_ws_url(empty_port).is_err());

        // Spawn fake chrome process and test timeout + drop cleanup
        let proc_ok = ChromeProcess::launch(&f_str, Duration::from_secs(2)).expect("launch fake");
        assert_eq!(proc_ok.port, 9999);
        assert!(proc_ok.connect_page().is_err());
        drop(proc_ok);

        let silent = dir.join("silent-chrome");
        fs::write(&silent, "#!/bin/sh\nsleep 2\n").unwrap();
        fs::set_permissions(&silent, fs::Permissions::from_mode(0o755)).unwrap();
        assert!(
            ChromeProcess::launch(&silent.to_string_lossy(), Duration::from_millis(120)).is_err()
        );
        assert!(
            ChromeProcess::launch("/nonexistent-chrome-bin", Duration::from_millis(50)).is_err()
        );

        let _ = fs::remove_dir_all(&dir);
    }

    fn mock_eval_reply(expr: &str, ready_polls: &mut u32) -> Value {
        if expr.contains("document.readyState") {
            *ready_polls += 1;
            json!({"result":{"value": *ready_polls > 1}})
        } else if expr == "throw" {
            json!({"exceptionDetails":{"text":"SyntaxError"}})
        } else {
            json!({"result":{"value":42}})
        }
    }

    fn mock_cdp_reply(req: &Value, ready_polls: &mut u32) -> Value {
        match req["method"].as_str().unwrap() {
            "Page.navigate" if req["params"]["url"].as_str() == Some("http://fail-nav") => {
                json!({"errorText": "net::ERR_FAILED"})
            }
            "Runtime.evaluate" => {
                let expr = req["params"]["expression"].as_str().unwrap_or("");
                mock_eval_reply(expr, ready_polls)
            }
            "Page.captureScreenshot" => json!({"data":"YWJj"}),
            _ => json!({}),
        }
    }

    fn send_page_enable_events(ws: &mut tungstenite::WebSocket<TcpStream>) {
        let events = [
            Message::Ping(vec![1, 2].into()),
            Message::Binary(vec![0].into()),
            Message::Text(
                json!({"method":"Runtime.consoleAPICalled","params":{"type":"error","args":[{"value":"boom"}]}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Runtime.exceptionThrown","params":{"exceptionDetails":{"text":"Uncaught","exception":{"description":"TypeError"}}}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Log.entryAdded","params":{"entry":{"level":"error","text":"404"}}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Network.responseReceived","params":{"response":{"status":200,"url":"http://ok/"}}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Network.responseReceived","params":{"response":{"status":404,"url":"http://ok/miss.wasm"}}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Network.loadingFailed","params":{"canceled":true,"errorText":"net::ERR_ABORTED"}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Network.loadingFailed","params":{"canceled":false,"errorText":"net::ERR_FAILED"}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Network.webSocketHandshakeResponseReceived","params":{"response":{"status":502}}})
                    .to_string()
                    .into(),
            ),
            Message::Text(
                json!({"method":"Network.webSocketFrameError","params":{"errorMessage":"ws reset"}})
                    .to_string()
                    .into(),
            ),
        ];
        for m in events {
            let _ = ws.send(m);
        }
    }

    fn handle_mock_ws_msg(
        ws: &mut tungstenite::WebSocket<TcpStream>,
        msg: Message,
        ready_polls: &mut u32,
    ) -> bool {
        if msg.is_pong() {
            return true;
        }
        let txt = msg.into_text().unwrap();
        let req: Value = serde_json::from_str(&txt).unwrap();
        let id = req["id"].as_u64().unwrap();
        let method = req["method"].as_str().unwrap();
        if method == "Page.enable" {
            send_page_enable_events(ws);
        }
        if method == "Bad.cmd" {
            let _ = ws.send(Message::Text(
                json!({"id":id,"error":{"message":"bad"}})
                    .to_string()
                    .into(),
            ));
            return true;
        }
        if method == "Close.now" {
            let _ = ws.send(Message::Close(None));
            return false;
        }
        let res = mock_cdp_reply(&req, ready_polls);
        let _ = ws.send(Message::Text(
            json!({"id":id,"result":res}).to_string().into(),
        ));
        true
    }

    fn spawn_mock_ws_server() -> (u16, thread::JoinHandle<()>) {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let srv = thread::spawn(move || {
            let (stream, _) = listener.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            let mut ready_polls = 0u32;
            while let Ok(msg) = ws.read() {
                if !handle_mock_ws_msg(&mut ws, msg, &mut ready_polls) {
                    break;
                }
            }
        });
        (port, srv)
    }

    #[test]
    fn ws_cdp_client_handles_commands_events_navigation_and_errors() {
        let (port, srv) = spawn_mock_ws_server();
        let url = format!("ws://127.0.0.1:{port}");
        let mut client = WsCdpClient::connect_page(&url).expect("connect");
        assert!(WsCdpClient::connect_page("ws://127.0.0.1:1").is_err());
        let _ = find_chrome();
        let errs = client.take_console_errors();
        assert_eq!(errs.len(), 3);
        assert!(client.take_console_errors().is_empty());
        let net_errs = client.take_network_errors();
        assert_eq!(net_errs.len(), 4);
        assert!(client.take_network_errors().is_empty());

        client.add_init_script("window.__x = 1;").unwrap();
        client.set_emulated_media("no-preference").unwrap();
        client.set_viewport(1440, 900, 1.0).unwrap();
        client.set_viewport(375, 812, 2.0).unwrap();
        client
            .grant_clipboard_permission("http://127.0.0.1:8080")
            .unwrap();
        client.set_download_dir(Path::new("/tmp")).unwrap();

        client.navigate("http://ok").expect("nav");
        assert!(client.navigate("http://fail-nav").is_err());
        assert_eq!(client.eval_json("1+1").unwrap(), json!(42));
        assert!(client.eval_json("throw").is_err());
        client.click(10.0, 20.0).unwrap();
        client.key_event("rawKeyDown", "a", "KeyA", 65).unwrap();
        assert_eq!(
            client.capture_clip_png(0.0, 0.0, 10.0, 10.0).unwrap(),
            b"abc"
        );
        assert!(client.send_cmd("Bad.cmd", json!({})).is_err());
        assert!(client.send_cmd("Close.now", json!({})).is_err());
        let _ = srv.join();
    }

    #[test]
    fn ws_cdp_client_handles_drop_and_reject() {
        let bad_shot_ws = TcpListener::bind("127.0.0.1:0").unwrap();
        let bport = bad_shot_ws.local_addr().unwrap().port();
        let bsrv = thread::spawn(move || {
            let (stream, _) = bad_shot_ws.accept().unwrap();
            let mut ws = tungstenite::accept(stream).unwrap();
            while let Ok(msg) = ws.read() {
                let txt = msg.into_text().unwrap();
                let req: Value = serde_json::from_str(&txt).unwrap();
                let id = req["id"].as_u64().unwrap();
                let _ = ws.send(Message::Text(
                    json!({"id":id,"result":{}}).to_string().into(),
                ));
                if req["method"].as_str() == Some("Page.captureScreenshot") {
                    break;
                }
            }
        });
        let mut bclient = WsCdpClient::connect_page(&format!("ws://127.0.0.1:{bport}")).unwrap();
        assert!(bclient.capture_clip_png(0.0, 0.0, 1.0, 1.0).is_err());
        let _ = bsrv.join();
        assert!(bclient.send_cmd("After.drop", json!({})).is_err());
        assert!(WsCdpClient::connect_page("bad://x").is_err());
        assert!(WsCdpClient::connect_page(&format!("ws://127.0.0.1:{bport}")).is_err());
        let reject_ws = TcpListener::bind("127.0.0.1:0").unwrap();
        let rport = reject_ws.local_addr().unwrap().port();
        let rsrv = thread::spawn(move || {
            let (mut s, _) = reject_ws.accept().unwrap();
            let mut buf = [0u8; 256];
            let _ = s.read(&mut buf);
            let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n");
        });
        assert!(WsCdpClient::connect_page(&format!("ws://127.0.0.1:{rport}/p")).is_err());
        let _ = rsrv.join();
    }

    #[test]
    fn ws_cdp_client_handles_scripted_errors() {
        struct ScriptedWs {
            replies: Vec<Result<Option<String>, String>>,
            fail_send: bool,
        }
        impl WsTransport for ScriptedWs {
            fn send_text(&mut self, _text: String) -> Result<(), String> {
                if self.fail_send {
                    Err("send fail".into())
                } else {
                    Ok(())
                }
            }
            fn read_text(&mut self) -> Result<Option<String>, String> {
                if self.replies.is_empty() {
                    Ok(None)
                } else {
                    self.replies.remove(0)
                }
            }
        }
        let mut stalled = WsCdpClient::new(Box::new(ScriptedWs {
            replies: vec![
                Ok(Some(r#"{"ignored":1}"#.into())),
                Ok(Some(r#"{"method":"Other.event","params":{}}"#.into())),
                Ok(Some(
                    r#"{"method":"Runtime.consoleAPICalled","params":{"type":"log","args":[{"value":"ok"}]}}"#.into(),
                )),
                Ok(Some(
                    r#"{"method":"Log.entryAdded","params":{"entry":{"level":"info","text":"fyi"}}}"#.into(),
                )),
                Ok(Some(r#"{"id":1,"result":{}}"#.into())),
                Ok(Some(r#"{"id":2,"result":{"result":{"value":false}}}"#.into())),
                Ok(Some(r#"{"id":3,"result":{"result":{"value":false}}}"#.into())),
            ],
            fail_send: false,
        }));
        assert!(stalled
            .navigate_with_timeout("http://stall", Duration::from_millis(25))
            .is_err());
        assert!(stalled.take_console_errors().is_empty());
        let mut bad_json = WsCdpClient::new(Box::new(ScriptedWs {
            replies: vec![Ok(Some("not-json".into()))],
            fail_send: false,
        }));
        assert!(bad_json.send_cmd("X", json!({})).is_err());
        let mut read_err = WsCdpClient::new(Box::new(ScriptedWs {
            replies: vec![Err("read err".into())],
            fail_send: false,
        }));
        assert!(read_err.send_cmd("X", json!({})).is_err());
        let mut send_err = WsCdpClient::new(Box::new(ScriptedWs {
            replies: vec![],
            fail_send: true,
        }));
        assert!(send_err.send_cmd("X", json!({})).is_err());
        assert!(send_err.eval_json("1").is_err());
        assert!(send_err.click(1.0, 2.0).is_err());
        assert!(send_err.key_event("rawKeyDown", "a", "KeyA", 65).is_err());
        assert!(send_err.capture_clip_png(0.0, 0.0, 1.0, 1.0).is_err());
        assert!(send_err.add_init_script("").is_err());
        assert!(send_err.set_emulated_media("reduce").is_err());
        assert!(send_err.set_viewport(375, 812, 1.0).is_err());
        assert!(send_err.grant_clipboard_permission("http://x").is_err());
        assert!(send_err.set_download_dir(Path::new("/tmp")).is_err());
        let mut closed = WsCdpClient::new(Box::new(ScriptedWs {
            replies: vec![],
            fail_send: false,
        }));
        assert!(closed.send_cmd("X", json!({})).is_err());
    }
}
