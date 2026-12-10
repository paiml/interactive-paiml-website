//! RM-23 probe: does a Rust+WASM file input hash a local file under the live headers, with no
//! `blob:`/`data:` source? Generated files are unpacked from `fixtures/replay-picker/bundle.tar.gz`.
//! Case 1 (live headers, no CSP) is asserted. Case 2 (strict CSP, no blob:/data:) is recorded.

use chromiumoxide::cdp::browser_protocol::dom::SetFileInputFilesParams;
use sha2::{Digest, Sha256};
use site_e2e::{navigate, HeadlessSession};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// The five live `/` headers (2026-12-10), set by CloudFront policy ELY820FVFXAFF (deploy/deploy.sh).
const LIVE: &str = "X-Frame-Options: DENY\r\nX-Content-Type-Options: nosniff\r\n\
X-XSS-Protection: 1; mode=block\r\nReferrer-Policy: strict-origin-when-cross-origin\r\n\
Strict-Transport-Security: max-age=63072000; includeSubDomains\r\n";
const STRICT_CSP: &str =
    "Content-Security-Policy: default-src 'self'; script-src 'self' 'wasm-unsafe-eval'\r\n";
const TAR: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/fixtures/replay-picker/bundle.tar.gz"
);
const INDEX: &[u8] = include_bytes!("../fixtures/replay-picker/index.html");
type Out = (Option<String>, Vec<String>);

fn asset(dir: &Path, path: &str) -> Option<(&'static str, Vec<u8>)> {
    let (ctype, name) = match path {
        "/" => return Some(("text/html; charset=utf-8", INDEX.to_vec())),
        "/boot.js" => ("text/javascript; charset=utf-8", "boot.js"),
        "/replay_picker_web.js" => ("text/javascript; charset=utf-8", "replay_picker_web.js"),
        "/replay_picker_web_bg.wasm" => ("application/wasm", "replay_picker_web_bg.wasm"),
        _ => return None,
    };
    Some((ctype, std::fs::read(dir.join(name)).ok()?))
}
async fn serve(mut s: TcpStream, dir: PathBuf, csp: &'static str) {
    let mut buf = [0u8; 4096];
    let n = s.read(&mut buf).await.unwrap_or(0);
    let req = String::from_utf8_lossy(&buf[..n]).into_owned();
    let path = req.split_whitespace().nth(1).unwrap_or("/");
    let (status, ctype, body) = match asset(&dir, path) {
        Some((c, b)) => ("200 OK", c, b),
        None => ("404 Not Found", "text/plain", Vec::new()),
    };
    let len = body.len();
    let head = format!("HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {len}\r\n{LIVE}{csp}Connection: close\r\n\r\n");
    let _ = s.write_all(&[head.as_bytes(), &body].concat()).await;
}

/// Pick `file` on a page served with `csp`; return the `#out` text (if any) and console errors.
async fn run(s: &HeadlessSession, dir: &Path, csp: &'static str, file: &Path) -> Out {
    let l = TcpListener::bind("127.0.0.1:0").await.expect("bind");
    let addr = l.local_addr().expect("addr");
    let d = dir.to_path_buf();
    let server = tokio::spawn(async move {
        while let Ok((stream, _)) = l.accept().await {
            tokio::spawn(serve(stream, d.clone(), csp));
        }
    });
    let (page, log) = s.open_page().await;
    navigate(&page, &format!("http://{addr}/"))
        .await
        .expect("navigate");
    let node = page.find_element("#replay").await.expect("input").node_id;
    let f = vec![file.display().to_string()];
    let p = SetFileInputFilesParams::builder()
        .files(f)
        .node_id(node)
        .build()
        .expect("params");
    page.execute(p).await.expect("pick local file");
    let mut digest = None;
    for _ in 0..200 {
        if let Ok(el) = page.find_element("#out").await {
            if let Ok(Some(t)) = el.inner_text().await {
                if !t.is_empty() {
                    digest = Some(t);
                    break;
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    server.abort();
    (digest, log.take())
}

#[tokio::test(flavor = "multi_thread")]
async fn replay_picker_hashes_local_file_in_wasm_under_live_headers() {
    let payload: Vec<u8> = (0..4096u32).map(|i| (i * 131 % 251) as u8).collect();
    let want = format!("sha256={:x}", Sha256::digest(&payload));
    let pid = std::process::id();
    let file = std::env::temp_dir().join(format!("replay-picker-{pid}.bin"));
    let dir = std::env::temp_dir().join(format!("replay-picker-bundle-{pid}"));
    std::fs::write(&file, &payload).expect("write probe file");
    std::fs::create_dir_all(&dir).expect("bundle dir");
    let tar = Command::new("tar")
        .args(["-xzf", TAR, "-C"])
        .arg(&dir)
        .status();
    assert!(tar.expect("tar").success(), "unpack replay-picker bundle");

    let session = HeadlessSession::launch().await;
    let (live, live_errors) = run(&session, &dir, "", &file).await;
    println!("live headers, no CSP: page={live:?} expected={want} console_errors={live_errors:?}");
    let (strict, strict_errors) = run(&session, &dir, STRICT_CSP, &file).await;
    println!("strict CSP without blob:/data:: page={strict:?} console_errors={strict_errors:?}");

    let _ = std::fs::remove_file(&file);
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(
        live.as_deref(),
        Some(want.as_str()),
        "live-header case: page digest != file digest"
    );
}
