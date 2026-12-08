//! Minimal zero-dependency HTTP/1.1 REST/JSON and static-file server for `interactive.paiml.com`.

use interactive_paiml_sdk::{build_embed_url, Catalog, CatalogFilter, EmbedOptions};
use serde_json::json;
use std::collections::BTreeMap;
use std::fs;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};

struct HttpResponse {
    status: &'static str,
    content_type: &'static str,
    body: Vec<u8>,
}

impl HttpResponse {
    fn json(status: &'static str, value: &serde_json::Value) -> Self {
        Self {
            status,
            content_type: "application/json; charset=utf-8",
            body: serde_json::to_vec_pretty(value).expect("json serializes"),
        }
    }

    fn text(status: &'static str, msg: &str) -> Self {
        Self {
            status,
            content_type: "text/plain; charset=utf-8",
            body: msg.as_bytes().to_vec(),
        }
    }
}

const MIME_TYPES: &[(&str, &str)] = &[
    ("html", "text/html; charset=utf-8"),
    ("json", "application/json; charset=utf-8"),
    ("css", "text/css; charset=utf-8"),
    ("js", "text/javascript; charset=utf-8"),
    ("wasm", "application/wasm"),
    ("svg", "image/svg+xml"),
    ("xml", "application/xml"),
];

fn content_type_for(path: &Path) -> &'static str {
    let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("");
    MIME_TYPES
        .iter()
        .find_map(|&(k, v)| (k == ext).then_some(v))
        .unwrap_or("application/octet-stream")
}

/// Decode one form-urlencoded query component; a malformed `%` escape stays literal.
fn decode_component(raw: &str) -> String {
    let bytes = raw.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let escaped = bytes
            .get(i + 1..i + 3)
            .filter(|h| bytes[i] == b'%' && h.iter().all(u8::is_ascii_hexdigit))
            .and_then(|h| std::str::from_utf8(h).ok())
            .and_then(|h| u8::from_str_radix(h, 16).ok());
        let plain = if bytes[i] == b'+' { b' ' } else { bytes[i] };
        out.push(escaped.unwrap_or(plain));
        i += if escaped.is_some() { 3 } else { 1 };
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn parse_query(qs: &str) -> BTreeMap<String, String> {
    let mut map = BTreeMap::new();
    for pair in qs.split('&').filter(|p| !p.is_empty()) {
        let (k, v) = pair.split_once('=').unwrap_or((pair, ""));
        map.insert(decode_component(k), decode_component(v));
    }
    map
}

fn push_safe_component(out: &mut PathBuf, comp: Component<'_>) -> bool {
    match comp {
        Component::Normal(seg) => {
            out.push(seg);
            true
        }
        Component::CurDir => true,
        _ => false,
    }
}

fn safe_static_path(public_dir: &Path, raw_path: &str) -> Option<PathBuf> {
    if raw_path.contains('\0') {
        return None;
    }
    let rel = raw_path.trim_start_matches('/');
    let mut out = public_dir.to_path_buf();
    for comp in Path::new(rel).components() {
        if !push_safe_component(&mut out, comp) {
            return None;
        }
    }
    if out.is_dir() {
        out.push("index.html");
    }
    Some(out)
}

fn handle_api_items(public_dir: &Path, qs: &BTreeMap<String, String>) -> HttpResponse {
    let Ok(cat) = Catalog::load_dir(public_dir) else {
        return HttpResponse::json(
            "500 Internal Server Error",
            &json!({ "error": "failed to load api/v1/catalog.json" }),
        );
    };
    let filter = CatalogFilter {
        kind: qs.get("kind").map(String::as_str),
        pack: qs.get("pack").map(String::as_str),
        embed_only: qs.get("embed").is_some_and(|v| v == "1" || v == "true"),
        query: qs.get("q").map(String::as_str),
    };
    let items = cat.filter(&filter);
    HttpResponse::json("200 OK", &json!({ "count": items.len(), "items": items }))
}

fn handle_api_item_get(public_dir: &Path, slug: &str) -> HttpResponse {
    let Ok(cat) = Catalog::load_dir(public_dir) else {
        return HttpResponse::json(
            "500 Internal Server Error",
            &json!({ "error": "failed to load api/v1/catalog.json" }),
        );
    };
    match cat.get(slug) {
        Some(item) => HttpResponse::json("200 OK", &serde_json::to_value(item).unwrap()),
        None => HttpResponse::json("404 Not Found", &json!({ "error": "item not found" })),
    }
}

fn handle_api_embed_url(public_dir: &Path, qs: &BTreeMap<String, String>) -> HttpResponse {
    let Some(slug) = qs.get("slug") else {
        return HttpResponse::json("400 Bad Request", &json!({ "error": "missing slug" }));
    };
    let Ok(cat) = Catalog::load_dir(public_dir) else {
        return HttpResponse::json(
            "500 Internal Server Error",
            &json!({ "error": "failed to load api/v1/catalog.json" }),
        );
    };
    let Some(item) = cat.get(slug) else {
        return HttpResponse::json("404 Not Found", &json!({ "error": "item not found" }));
    };
    let Ok(seed) = qs.get("seed").map(|s| s.parse::<u64>()).transpose() else {
        return HttpResponse::json("400 Bad Request", &json!({ "error": "invalid seed" }));
    };
    let opts = EmbedOptions {
        embed: true,
        preset: qs.get("preset").cloned(),
        seed,
        autoplay: qs.get("autoplay").is_some_and(|v| v == "1" || v == "true"),
    };
    match build_embed_url(item, &opts) {
        Ok(url) => HttpResponse::json("200 OK", &json!({ "slug": slug, "url": url })),
        Err(e) => HttpResponse::json("400 Bad Request", &json!({ "error": e })),
    }
}

fn serve_static(public_dir: &Path, path: &str) -> HttpResponse {
    match safe_static_path(public_dir, path) {
        Some(file) if file.is_file() => HttpResponse {
            status: "200 OK",
            content_type: content_type_for(&file),
            body: fs::read(&file).unwrap_or_default(),
        },
        Some(_) => HttpResponse::text("404 Not Found", "not found\n"),
        None => HttpResponse::text("400 Bad Request", "invalid path\n"),
    }
}

fn route_api(public_dir: &Path, path: &str, qs: &BTreeMap<String, String>) -> Option<HttpResponse> {
    if let Some(slug) = path.strip_prefix("/api/v1/items/") {
        return Some(handle_api_item_get(public_dir, slug.trim_end_matches('/')));
    }
    match path {
        "/api/v1/health" => Some(HttpResponse::json("200 OK", &json!({ "status": "ok" }))),
        "/api/v1/items" => Some(handle_api_items(public_dir, qs)),
        "/api/v1/embed-url" => Some(handle_api_embed_url(public_dir, qs)),
        _ => None,
    }
}

fn route_request(public_dir: &Path, method: &str, target: &str) -> HttpResponse {
    if method != "GET" {
        return HttpResponse::text("405 Method Not Allowed", "method not allowed\n");
    }
    let (path, qs_raw) = target.split_once('?').unwrap_or((target, ""));
    let qs = parse_query(qs_raw);
    route_api(public_dir, path, &qs).unwrap_or_else(|| serve_static(public_dir, path))
}

fn handle_connection(public_dir: &Path, mut stream: TcpStream) {
    let mut buf = [0u8; 4096];
    let n = stream.read(&mut buf).unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]);
    let mut parts = req.lines().next().unwrap_or("").split_whitespace();
    let method = parts.next().unwrap_or("");
    let target = parts.next().unwrap_or("/");
    let resp = route_request(public_dir, method, target);
    let header = format!(
        "HTTP/1.1 {}\r\nContent-Type: {}\r\nContent-Length: {}\r\nX-Content-Type-Options: nosniff\r\nConnection: close\r\n\r\n",
        resp.status,
        resp.content_type,
        resp.body.len()
    );
    let _ = stream.write_all(header.as_bytes());
    let _ = stream.write_all(&resp.body);
}

/// Serve `public_dir` + `/api/v1/*` on an already-bound `TcpListener`.
pub fn serve_listener(
    public_dir: &Path,
    listener: TcpListener,
    max_requests: Option<usize>,
) -> Result<(), String> {
    for (idx, stream) in listener.incoming().flatten().enumerate() {
        handle_connection(public_dir, stream);
        if max_requests.is_some_and(|limit| idx + 1 >= limit) {
            break;
        }
    }
    Ok(())
}

/// Bind and serve `public_dir` + `/api/v1/*`, writing the bound `http://...` URL to `out`
/// before accepting requests.
pub fn serve_dir_with_writer(
    public_dir: &Path,
    bind: &str,
    max_requests: Option<usize>,
    out: &mut dyn Write,
) -> Result<(), String> {
    let listener = TcpListener::bind(bind).map_err(|e| format!("failed to bind {bind}: {e}"))?;
    let addr = listener.local_addr().expect("bound listener local_addr");
    let banner = format!("listening on http://{addr}\n");
    out.write_all(banner.as_bytes())
        .map_err(|e| format!("write error: {e}"))?;
    let _ = out.flush();
    serve_listener(public_dir, listener, max_requests)
}

/// Bind and serve `public_dir` + `/api/v1/*` for `max_requests` (or forever when `None`).
pub fn serve_dir(public_dir: &Path, bind: &str, max_requests: Option<usize>) -> Result<(), String> {
    serve_dir_with_writer(public_dir, bind, max_requests, &mut std::io::sink())
}

#[cfg(test)]
mod tests {
    use super::*;
    use interactive_paiml_sdk::{audit_live_url, http_get_text};
    use std::thread;

    fn write_fixture_site(dir: &Path) {
        fs::create_dir_all(dir.join("api/v1")).unwrap();
        let sha = "c".repeat(64);
        let cat = json!({
            "schema_version": "1.0",
            "api_version": "v1",
            "origin": "https://interactive.paiml.com/",
            "generated_by": "site-prerender",
            "item_count": 2,
            "embed_capable_count": 1,
            "kinds": { "map": 1, "solution": 1 },
            "items": [
                {
                    "kind": "map",
                    "id": "APR-MAP-001",
                    "slug": "us-economic-atlas",
                    "title": "U.S. Economic Atlas",
                    "summary": "Atlas",
                    "url": "https://interactive.paiml.com/maps/us-economic-atlas/",
                    "poster_url": "https://interactive.paiml.com/posters/maps/us-economic-atlas.svg",
                    "contract": "AlbersUsa",
                    "receipt_sha256": sha,
                    "embed_capable": true,
                    "pack": "maps",
                    "share_x_url": "https://x.com/",
                    "share_linkedin_url": "https://linkedin.com/",
                    "cta_links": {
                        "aprender": "https://github.com/paiml/aprender",
                        "newsletter": "https://noahgift.com/#newsletter",
                        "courses": "https://noahgift.com/courses/",
                        "noahgift": "https://noahgift.com/",
                        "interactive": "https://interactive.paiml.com/",
                        "paiml": "https://paiml.com/"
                    }
                },
                {
                    "kind": "solution",
                    "id": "SOL-01",
                    "slug": "bashrs-strict-ci-gate",
                    "title": "Strict CI Gate",
                    "summary": "Shell",
                    "url": "https://interactive.paiml.com/solutions/bashrs-strict-ci-gate/",
                    "poster_url": "https://interactive.paiml.com/posters/solutions/bashrs-strict-ci-gate.svg",
                    "contract": "bashrs",
                    "receipt_sha256": sha,
                    "embed_capable": false,
                    "pack": "bashrs",
                    "share_x_url": "https://x.com/",
                    "share_linkedin_url": "https://linkedin.com/",
                    "cta_links": {
                        "aprender": "https://github.com/paiml/aprender",
                        "newsletter": "https://noahgift.com/#newsletter",
                        "courses": "https://noahgift.com/courses/",
                        "noahgift": "https://noahgift.com/",
                        "interactive": "https://interactive.paiml.com/",
                        "paiml": "https://paiml.com/"
                    }
                }
            ]
        });
        let surf = json!({
            "schema_version": "1.0",
            "api_version": "v1",
            "origin": "https://interactive.paiml.com/",
            "generated_by": "site-prerender",
            "surfaces": [
                {"id": "a", "transport": "t", "protocol": "p"},
                {"id": "b", "transport": "t", "protocol": "p"},
                {"id": "c", "transport": "t", "protocol": "p"},
                {"id": "d", "transport": "t", "protocol": "p"}
            ]
        });
        fs::write(dir.join("index.html"), "<!DOCTYPE html><h1>ok</h1>").unwrap();
        fs::write(dir.join("site.css"), "body{}").unwrap();
        fs::write(dir.join("api/v1/catalog.json"), cat.to_string()).unwrap();
        fs::write(dir.join("api/v1/surfaces.json"), surf.to_string()).unwrap();
    }

    #[test]
    fn routes_api_static_and_live_audit() {
        let dir = std::env::temp_dir().join(format!("ipaiml-srv-test-{}", std::process::id()));
        write_fixture_site(&dir);

        assert_eq!(
            content_type_for(Path::new("a.html")),
            "text/html; charset=utf-8"
        );
        assert_eq!(
            content_type_for(Path::new("a.json")),
            "application/json; charset=utf-8"
        );
        assert_eq!(
            content_type_for(Path::new("a.css")),
            "text/css; charset=utf-8"
        );
        assert_eq!(
            content_type_for(Path::new("a.js")),
            "text/javascript; charset=utf-8"
        );
        assert_eq!(content_type_for(Path::new("a.wasm")), "application/wasm");
        assert_eq!(content_type_for(Path::new("a.svg")), "image/svg+xml");
        assert_eq!(content_type_for(Path::new("a.xml")), "application/xml");
        assert_eq!(
            content_type_for(Path::new("a.bin")),
            "application/octet-stream"
        );

        assert!(safe_static_path(&dir, "/../etc/passwd").is_none());
        assert!(safe_static_path(&dir, "/a\0b").is_none());
        assert!(safe_static_path(&dir, "/./site.css").is_some());

        assert_eq!(
            route_request(&dir, "POST", "/").status,
            "405 Method Not Allowed"
        );
        assert_eq!(
            route_request(&dir, "GET", "/api/v1/health").status,
            "200 OK"
        );
        assert_eq!(
            route_request(&dir, "GET", "/api/v1/items?kind=map&embed=1&q=atlas").status,
            "200 OK"
        );
        assert_eq!(
            route_request(&dir, "GET", "/api/v1/items/us-economic-atlas").status,
            "200 OK"
        );
        assert_eq!(
            route_request(&dir, "GET", "/api/v1/items/nope").status,
            "404 Not Found"
        );
        assert_eq!(
            route_request(&dir, "GET", "/api/v1/embed-url").status,
            "400 Bad Request"
        );
        assert_eq!(
            route_request(&dir, "GET", "/api/v1/embed-url?slug=nope").status,
            "404 Not Found"
        );
        assert_eq!(
            route_request(
                &dir,
                "GET",
                "/api/v1/embed-url?slug=us-economic-atlas&seed=42&autoplay=1"
            )
            .status,
            "200 OK"
        );
        assert_eq!(
            route_request(&dir, "GET", "/api/v1/embed-url?slug=bashrs-strict-ci-gate").status,
            "400 Bad Request"
        );
        assert_eq!(
            route_request(
                &dir,
                "GET",
                "/api/v1/embed-url?slug=us-economic-atlas&seed=x"
            )
            .status,
            "400 Bad Request"
        );
        assert_eq!(decode_component("a%20b+c%2B%zz%4"), "a b c+%zz%4");
        let body = |target: &str| {
            String::from_utf8(route_request(&dir, "GET", target).body).expect("utf-8 body")
        };
        let embed = body("/api/v1/embed-url?slug=us-economic-atlas&preset=lens%200");
        assert!(embed.contains("preset=lens%200"), "{embed}");
        assert!(body("/api/v1/items?q=Economic%20Atlas").contains("\"count\": 1"));
        assert_eq!(route_request(&dir, "GET", "/").status, "200 OK");
        assert_eq!(
            route_request(&dir, "GET", "/missing.html").status,
            "404 Not Found"
        );
        assert_eq!(
            route_request(&dir, "GET", "/../secret").status,
            "400 Bad Request"
        );

        let missing_dir = Path::new("/nonexistent-ipaiml-srv");
        assert_eq!(
            route_request(missing_dir, "GET", "/api/v1/items").status,
            "500 Internal Server Error"
        );
        assert_eq!(
            route_request(missing_dir, "GET", "/api/v1/items/x").status,
            "500 Internal Server Error"
        );
        assert_eq!(
            route_request(missing_dir, "GET", "/api/v1/embed-url?slug=x").status,
            "500 Internal Server Error"
        );
        assert!(serve_dir(&dir, "invalid:bind:addr", Some(1)).is_err());

        // End-to-end TCP server test with audit_live_url.
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let srv_dir = dir.clone();
        let handle = thread::spawn(move || serve_listener(&srv_dir, listener, Some(3)).unwrap());
        let base = format!("http://{addr}");
        let (code, body) = http_get_text(&format!("{base}/api/v1/health")).unwrap();
        assert_eq!(code, 200);
        assert!(body.contains("ok"));
        let rep = audit_live_url(&base).unwrap();
        assert!(rep.ok);
        handle.join().unwrap();

        let _ = fs::remove_dir_all(&dir);
    }
}
