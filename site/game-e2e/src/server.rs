//! Synchronous loopback HTTP/1.1 static file server for `site/public`.

use crate::ctx_err;
use std::fs;
use std::io::{Read, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// Static site server listening on `127.0.0.1:<port>` and recording HTTP >= 400 errors.
pub struct StaticServer {
    addr: SocketAddr,
    bad_responses: Arc<Mutex<Vec<String>>>,
    stop: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl StaticServer {
    /// Bind an ephemeral loopback port and serve `root` until dropped.
    pub fn start(root: PathBuf) -> Result<Self, String> {
        let listener = ctx_err("bind loopback HTTP", TcpListener::bind("127.0.0.1:0"))?;
        let addr = ctx_err("local_addr", listener.local_addr())?;
        ctx_err("set_nonblocking", listener.set_nonblocking(true))?;
        let bad_responses = Arc::new(Mutex::new(Vec::new()));
        let bad_clone = Arc::clone(&bad_responses);
        let stop = Arc::new(AtomicBool::new(false));
        let stop_clone = Arc::clone(&stop);

        let worker = thread::spawn(move || {
            let root = Arc::new(root);
            while !stop_clone.load(Ordering::Relaxed) {
                if let Ok((stream, _)) = listener.accept() {
                    let r = Arc::clone(&root);
                    let b = Arc::clone(&bad_clone);
                    thread::spawn(move || handle_client(stream, &r, &b));
                } else {
                    thread::sleep(Duration::from_millis(10));
                }
            }
        });

        Ok(Self {
            addr,
            bad_responses,
            stop,
            worker: Some(worker),
        })
    }

    /// Return `http://127.0.0.1:<port><route>`.
    #[must_use]
    pub fn url(&self, route: &str) -> String {
        format!("http://{}{}", self.addr, route)
    }

    /// Drain recorded HTTP >= 400 errors since the previous call.
    pub fn take_errors(&self) -> Vec<String> {
        let mut guard = self.bad_responses.lock().expect("lock bad_responses");
        std::mem::take(&mut *guard)
    }
}

impl Drop for StaticServer {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let worker = self.worker.take().expect("server worker thread");
        let _ = worker.join();
    }
}

const MIME_TYPES: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("js", "application/javascript; charset=utf-8"),
    ("mjs", "application/javascript; charset=utf-8"),
    ("wasm", "application/wasm"),
    ("css", "text/css; charset=utf-8"),
    ("svg", "image/svg+xml"),
    ("json", "application/json; charset=utf-8"),
];

fn content_type(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    MIME_TYPES
        .iter()
        .find(|(k, _)| *k == ext)
        .map_or("application/octet-stream", |(_, v)| *v)
}

fn safe_resolve(root: &Path, raw_target: &str) -> Option<PathBuf> {
    let bare = raw_target.split(['?', '#']).next().unwrap_or("/");
    let trimmed = bare.trim_start_matches('/');
    let mut rel = PathBuf::new();
    for comp in Path::new(trimmed).components() {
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

fn record_bad_response(bad_responses: &Arc<Mutex<Vec<String>>>, entry: String) {
    bad_responses
        .lock()
        .expect("lock bad_responses")
        .push(entry);
}

fn cache_control(path: &Path) -> &'static str {
    match path.extension().and_then(|e| e.to_str()).unwrap_or("") {
        "wasm" | "js" | "mjs" => "public, max-age=3600, immutable",
        _ => "no-store",
    }
}

fn serve_resolved_file(
    stream: &mut TcpStream,
    root: &Path,
    method: &str,
    target: &str,
    bad_responses: &Arc<Mutex<Vec<String>>>,
) {
    let resolved = safe_resolve(root, target).and_then(|p| {
        fs::read(&p)
            .ok()
            .map(|bytes| (bytes, content_type(&p), cache_control(&p)))
    });
    match resolved {
        Some((bytes, mime, cc)) => {
            let hdr = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: {mime}\r\nContent-Length: {}\r\nCache-Control: {cc}\r\nConnection: close\r\n\r\n",
                bytes.len()
            );
            let _ = stream.write_all(hdr.as_bytes());
            if method == "GET" {
                let _ = stream.write_all(&bytes);
            }
        }
        None => {
            record_bad_response(bad_responses, format!("404 {target}"));
            let _ = stream.write_all(
                b"HTTP/1.1 404 Not Found\r\nContent-Length: 9\r\nConnection: close\r\n\r\nNot Found",
            );
        }
    }
}

fn handle_client(mut stream: TcpStream, root: &Path, bad_responses: &Arc<Mutex<Vec<String>>>) {
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let mut buf = [0u8; 8192];
    let n = match stream.read(&mut buf) {
        Ok(n) if n > 0 => n,
        _ => return,
    };
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut parts = req.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    if method != "GET" && method != "HEAD" {
        record_bad_response(bad_responses, format!("405 {target}"));
        let _ = stream.write_all(
            b"HTTP/1.1 405 Method Not Allowed\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    if target == "/favicon.ico" {
        let _ = stream.write_all(
            b"HTTP/1.1 204 No Content\r\nContent-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    serve_resolved_file(&mut stream, root, method, target, bad_responses);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn http_roundtrip(addr: &str, raw_req: &str) -> String {
        let host_port = addr
            .strip_prefix("http://")
            .unwrap()
            .split('/')
            .next()
            .unwrap();
        let mut s = TcpStream::connect(host_port).expect("connect");
        s.write_all(raw_req.as_bytes()).unwrap();
        let mut out = Vec::new();
        s.read_to_end(&mut out).unwrap();
        String::from_utf8_lossy(&out).into_owned()
    }

    #[test]
    fn serves_mime_types_and_records_404_and_rejects_traversal() {
        let dir = std::env::temp_dir().join(format!("ipaiml-srv-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("games/pong")).unwrap();
        fs::write(dir.join("games/pong/index.html"), "<h1>Pong</h1>").unwrap();
        fs::write(dir.join("app.js"), "console.log(1);").unwrap();
        fs::write(dir.join("mod.wasm"), b"\0asm").unwrap();
        fs::write(dir.join("site.css"), "body{}").unwrap();
        fs::write(dir.join("poster.svg"), "<svg/>").unwrap();
        fs::write(dir.join("feed.json"), "{}").unwrap();
        fs::write(dir.join("blob.apr"), "APR1").unwrap();

        let srv = StaticServer::start(dir.clone()).expect("start");
        let base = srv.url("/");

        let r_html = http_roundtrip(&base, "GET /./games/pong/ HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(
            r_html.contains("200 OK")
                && r_html.contains("text/html")
                && r_html.contains("Cache-Control: no-store")
                && r_html.contains("Pong")
        );

        let host_port = base
            .strip_prefix("http://")
            .unwrap()
            .split('/')
            .next()
            .unwrap();
        let eof_s = TcpStream::connect(host_port).unwrap();
        drop(eof_s);

        let r_head = http_roundtrip(&base, "HEAD /app.js?v=1 HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(
            r_head.contains("200 OK")
                && r_head.contains("application/javascript")
                && r_head.contains("Cache-Control: public, max-age=3600, immutable")
        );

        for (p, mime) in [
            ("/mod.wasm", "application/wasm"),
            ("/site.css", "text/css"),
            ("/poster.svg", "image/svg+xml"),
            ("/feed.json", "application/json"),
            ("/blob.apr", "application/octet-stream"),
        ] {
            let r = http_roundtrip(&base, &format!("GET {p} HTTP/1.1\r\nHost: x\r\n\r\n"));
            assert!(r.contains(mime), "{p}: {r}");
            if p.ends_with(".wasm") {
                assert!(r.contains("Cache-Control: public, max-age=3600, immutable"));
            }
        }

        let r_ico = http_roundtrip(&base, "GET /favicon.ico HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(r_ico.contains("204 No Content"));

        let r_post = http_roundtrip(&base, "POST /games/pong/ HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(r_post.contains("405 Method Not Allowed"));

        let r_404 = http_roundtrip(&base, "GET /missing/ HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(r_404.contains("404 Not Found"));
        let r_trav = http_roundtrip(&base, "GET /../etc/passwd HTTP/1.1\r\nHost: x\r\n\r\n");
        assert!(r_trav.contains("404 Not Found"));

        let errs = srv.take_errors();
        assert_eq!(errs.len(), 3);
        assert!(srv.take_errors().is_empty());

        drop(srv);
        let _ = fs::remove_dir_all(&dir);
    }
}
