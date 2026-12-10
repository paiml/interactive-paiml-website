//! RM-23 probe: can a local file reach the server through a native file input under the
//! live response headers, with no `blob:` or `data:` source?
//!
//! The fixture has no script. The server sends the five headers the live `/` returned on
//! 2026-12-10 and no `Content-Security-Policy`. The test sets a local file on the input with
//! CDP `DOM.setFileInputFiles`, submits the form as `multipart/form-data`, and hashes the
//! file bytes that arrived. The policy is set outside this repo (see `deploy/deploy.sh`).

use chromiumoxide::cdp::browser_protocol::dom::SetFileInputFilesParams;
use sha2::{Digest, Sha256};
use site_e2e::{navigate, HeadlessSession};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc;

const FIXTURE: &str = include_str!("../fixtures/replay-picker/index.html");
/// Copied from the live `/` response on 2026-12-10 (minus the CloudFront and S3 headers).
const LIVE_HEADERS: &str = "X-Frame-Options: DENY\r\n\
X-Content-Type-Options: nosniff\r\n\
X-XSS-Protection: 1; mode=block\r\n\
Referrer-Policy: strict-origin-when-cross-origin\r\n\
Strict-Transport-Security: max-age=63072000; includeSubDomains\r\n";

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn respond(status: &str, ctype: &str, body: &[u8]) -> Vec<u8> {
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\n{LIVE_HEADERS}Connection: close\r\n\r\n",
        body.len()
    );
    [head.as_bytes(), body].concat()
}

/// Read one request: the head, then `Content-Length` bytes of body.
async fn read_request(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
    let mut buf = Vec::new();
    let head_end = loop {
        if let Some(i) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
            break i + 4;
        }
        let mut chunk = [0u8; 8192];
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            return None;
        }
        buf.extend_from_slice(&chunk[..n]);
    };
    let head = String::from_utf8_lossy(&buf[..head_end]).into_owned();
    let len = head
        .lines()
        .find_map(|l| {
            let l = l.to_ascii_lowercase();
            l.strip_prefix("content-length:")?
                .trim()
                .parse::<usize>()
                .ok()
        })
        .unwrap_or(0);
    while buf.len() < head_end + len {
        let mut chunk = [0u8; 8192];
        let n = stream.read(&mut chunk).await.ok()?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    Some((head, buf[head_end..].to_vec()))
}

/// Serve the fixture on GET; on POST /upload, send the request body to `tx`.
async fn serve(listener: TcpListener, tx: mpsc::UnboundedSender<Vec<u8>>) {
    while let Ok((mut stream, _)) = listener.accept().await {
        let tx = tx.clone();
        tokio::spawn(async move {
            let Some((head, body)) = read_request(&mut stream).await else {
                return;
            };
            let reply = if head.starts_with("GET / ") {
                respond("200 OK", "text/html; charset=utf-8", FIXTURE.as_bytes())
            } else if head.starts_with("POST /upload ") {
                let _ = tx.send(body);
                respond("200 OK", "text/plain; charset=utf-8", b"received")
            } else {
                respond("404 Not Found", "text/plain; charset=utf-8", b"not found")
            };
            let _ = stream.write_all(&reply).await;
        });
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn replay_picker_delivers_local_file_bytes_under_live_headers() {
    let payload: Vec<u8> = (0..4096u32)
        .map(|i| (i.wrapping_mul(131) % 251) as u8)
        .collect();
    let want = hex(&Sha256::digest(&payload));
    let file = std::env::temp_dir().join(format!("replay-picker-probe-{}.bin", std::process::id()));
    std::fs::write(&file, &payload).expect("write probe file");

    let listener = TcpListener::bind("127.0.0.1:0")
        .await
        .expect("bind probe server");
    let addr = listener.local_addr().expect("probe server address");
    let (tx, mut rx) = mpsc::unbounded_channel();
    let server = tokio::spawn(serve(listener, tx));

    let session = HeadlessSession::launch().await;
    let (page, _log) = session.open_page().await;
    navigate(&page, &format!("http://{addr}/"))
        .await
        .expect("navigate fixture");
    let input = page.find_element("#replay").await.expect("file input");
    let params = SetFileInputFilesParams::builder()
        .files(vec![file.to_string_lossy().into_owned()])
        .node_id(input.node_id)
        .build()
        .expect("build setFileInputFiles");
    page.execute(params).await.expect("pick local file");
    page.find_element("button")
        .await
        .expect("submit button")
        .click()
        .await
        .expect("submit form");

    let body = tokio::time::timeout(Duration::from_secs(30), rx.recv())
        .await
        .expect("upload reached the server within 30 s")
        .expect("upload channel open");
    server.abort();
    let _ = std::fs::remove_file(&file);

    let at = body
        .windows(payload.len())
        .position(|w| w == payload.as_slice())
        .expect("uploaded body carries the local file bytes");
    let got = hex(&Sha256::digest(&body[at..at + payload.len()]));
    println!("replay picker: {} bytes, sha256={got}", payload.len());
    assert_eq!(got, want, "uploaded file bytes differ from the picked file");
}
