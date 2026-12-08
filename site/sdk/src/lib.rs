//! Typed Rust SDK for `interactive.paiml.com` catalog, embed URLs, and site audits.

use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpStream;
use std::path::Path;

/// Standard 6-element CTA links attached to each catalog item.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CtaLinks {
    pub aprender: String,
    pub newsletter: String,
    pub courses: String,
    pub noahgift: String,
    pub interactive: String,
    pub paiml: String,
}

/// A single item in `api/v1/catalog.json` or `marketing-feed.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CatalogItem {
    pub kind: String,
    pub id: String,
    pub slug: String,
    pub title: String,
    pub summary: String,
    pub url: String,
    pub poster_url: String,
    pub contract: String,
    pub receipt_sha256: String,
    pub embed_capable: bool,
    pub pack: String,
    pub share_x_url: String,
    pub share_linkedin_url: String,
    pub cta_links: CtaLinks,
}

/// Canonical `api/v1/catalog.json` document.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Catalog {
    pub schema_version: String,
    pub api_version: String,
    pub origin: String,
    pub generated_by: String,
    pub item_count: usize,
    pub embed_capable_count: usize,
    pub kinds: BTreeMap<String, usize>,
    pub items: Vec<CatalogItem>,
}

/// Surface descriptor entry in `api/v1/surfaces.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfaceInfo {
    pub id: String,
    pub transport: String,
    pub protocol: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub protocol_version: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub binary: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub crate_name: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub endpoints: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub commands: Vec<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tools: Vec<String>,
}

/// Canonical `api/v1/surfaces.json` manifest.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SurfacesManifest {
    pub schema_version: String,
    pub api_version: String,
    pub origin: String,
    pub generated_by: String,
    pub surfaces: Vec<SurfaceInfo>,
}

/// Query filter for `Catalog::filter`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CatalogFilter<'a> {
    pub kind: Option<&'a str>,
    pub pack: Option<&'a str>,
    pub embed_only: bool,
    pub query: Option<&'a str>,
}

/// Options for building an interactive embed URL.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EmbedOptions {
    pub embed: bool,
    pub preset: Option<String>,
    pub seed: Option<u64>,
    pub autoplay: bool,
}

impl Default for EmbedOptions {
    fn default() -> Self {
        Self {
            embed: true,
            preset: None,
            seed: None,
            autoplay: false,
        }
    }
}

/// Single finding emitted by an offline or live catalog audit.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditFinding {
    pub rule: String,
    pub path: String,
    pub message: String,
}

/// Structured audit report across `api/v1/catalog.json` and `api/v1/surfaces.json`.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct AuditReport {
    pub ok: bool,
    pub item_count: usize,
    pub embed_capable_count: usize,
    pub surface_count: usize,
    pub findings: Vec<AuditFinding>,
}

fn read_text(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))
}

impl Catalog {
    /// Parse `api/v1/catalog.json` from a JSON string.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        serde_json::from_str(raw).map_err(|e| format!("catalog JSON parse error: {e}"))
    }

    /// Load `api/v1/catalog.json` from a file path.
    pub fn load_file(path: &Path) -> Result<Self, String> {
        Self::from_json(&read_text(path)?)
    }

    /// Load `<public_dir>/api/v1/catalog.json`.
    pub fn load_dir(public_dir: &Path) -> Result<Self, String> {
        Self::load_file(&public_dir.join("api/v1/catalog.json"))
    }

    /// Find an item by exact slug.
    pub fn get(&self, slug: &str) -> Option<&CatalogItem> {
        self.items.iter().find(|i| i.slug == slug)
    }

    /// Filter items by kind, pack, embed capability, and case-insensitive substring query.
    pub fn filter(&self, f: &CatalogFilter<'_>) -> Vec<&CatalogItem> {
        let q = f.query.map(str::to_ascii_lowercase);
        self.items
            .iter()
            .filter(|i| f.kind.is_none_or(|k| i.kind == k))
            .filter(|i| f.pack.is_none_or(|p| i.pack == p))
            .filter(|i| !f.embed_only || i.embed_capable)
            .filter(|i| match q.as_deref() {
                Some(needle) => {
                    i.slug.to_ascii_lowercase().contains(needle)
                        || i.title.to_ascii_lowercase().contains(needle)
                        || i.summary.to_ascii_lowercase().contains(needle)
                }
                None => true,
            })
            .collect()
    }
}

impl SurfacesManifest {
    /// Parse `api/v1/surfaces.json` from a JSON string.
    pub fn from_json(raw: &str) -> Result<Self, String> {
        serde_json::from_str(raw).map_err(|e| format!("surfaces JSON parse error: {e}"))
    }

    /// Load `api/v1/surfaces.json` from a file path.
    pub fn load_file(path: &Path) -> Result<Self, String> {
        Self::from_json(&read_text(path)?)
    }

    /// Load `<public_dir>/api/v1/surfaces.json`.
    pub fn load_dir(public_dir: &Path) -> Result<Self, String> {
        Self::load_file(&public_dir.join("api/v1/surfaces.json"))
    }
}

/// Percent-encode a query parameter value according to RFC 3986 unreserved characters.
pub fn url_encode_component(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    for b in input.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'~') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// Construct a deterministic embed URL for an `embed_capable` catalog item.
pub fn build_embed_url(item: &CatalogItem, opts: &EmbedOptions) -> Result<String, String> {
    if !item.embed_capable {
        return Err(format!(
            "item '{}' (kind '{}', pack '{}') is not embed-capable",
            item.slug, item.kind, item.pack
        ));
    }
    let mut params = Vec::new();
    if opts.embed {
        params.push("embed=1".to_string());
    }
    if let Some(preset) = opts.preset.as_deref().filter(|s| !s.is_empty()) {
        params.push(format!("preset={}", url_encode_component(preset)));
    }
    if let Some(seed) = opts.seed {
        params.push(format!("seed={seed}"));
    }
    if opts.autoplay {
        params.push("autoplay=1".to_string());
    }
    if params.is_empty() {
        Ok(item.url.clone())
    } else {
        Ok(format!("{}?{}", item.url, params.join("&")))
    }
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

const ORIGIN: &str = "https://interactive.paiml.com/";

fn contains_forbidden_word(raw: &str) -> bool {
    let lower = raw.to_ascii_lowercase();
    let needle = "proven";
    let bytes = lower.as_bytes();
    let mut pos = 0;
    while let Some(idx) = lower[pos..].find(needle) {
        let start = pos + idx;
        let end = start + needle.len();
        let before_ok = start == 0 || !bytes[start - 1].is_ascii_alphanumeric();
        let after_ok = end == bytes.len() || !bytes[end].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
        pos = end;
    }
    false
}

fn finding(rule: &str, path: &str, message: &str) -> AuditFinding {
    AuditFinding {
        rule: rule.to_string(),
        path: path.to_string(),
        message: message.to_string(),
    }
}

fn audit_catalog_items(cat: &Catalog, findings: &mut Vec<AuditFinding>) {
    let path = "api/v1/catalog.json";
    if cat.schema_version != "1.0" || cat.api_version != "v1" {
        findings.push(finding(
            "api-v1",
            path,
            "invalid schema_version/api_version",
        ));
    }
    if cat.items.is_empty() || cat.item_count != cat.items.len() {
        findings.push(finding(
            "api-v1",
            path,
            "empty catalog or item_count mismatch",
        ));
    }
    let embed_actual = cat.items.iter().filter(|i| i.embed_capable).count();
    if cat.embed_capable_count != embed_actual || embed_actual == 0 {
        findings.push(finding(
            "api-v1",
            path,
            "embed_capable_count mismatch or zero",
        ));
    }
    let mut seen_slugs = BTreeSet::new();
    for (idx, item) in cat.items.iter().enumerate() {
        if item.slug.is_empty() || !seen_slugs.insert(item.slug.as_str()) {
            findings.push(finding(
                "api-v1",
                path,
                &format!("item[{idx}] invalid/duplicate slug"),
            ));
        }
        if item.pack.is_empty() || !is_sha256_hex(&item.receipt_sha256) {
            findings.push(finding(
                "api-v1",
                path,
                &format!("item[{idx}] invalid pack/receipt"),
            ));
        }
        if !item.url.starts_with(ORIGIN) || !item.poster_url.starts_with(ORIGIN) {
            findings.push(finding(
                "public-links",
                path,
                &format!("item[{idx}] url/poster_url outside {ORIGIN}"),
            ));
        }
    }
}

fn audit_surfaces_payload(surfaces_raw: &str, findings: &mut Vec<AuditFinding>) -> usize {
    match SurfacesManifest::from_json(surfaces_raw) {
        Ok(surf) => {
            if surf.schema_version != "1.0" || surf.api_version != "v1" || surf.surfaces.len() < 4 {
                findings.push(finding(
                    "api-v1",
                    "api/v1/surfaces.json",
                    "invalid surfaces manifest version or count",
                ));
            }
            surf.surfaces.len()
        }
        Err(e) => {
            findings.push(finding("api-v1", "api/v1/surfaces.json", &e));
            0
        }
    }
}

/// Audit raw `api/v1/catalog.json` and `api/v1/surfaces.json` payloads.
pub fn audit_catalog_and_surfaces(catalog_raw: &str, surfaces_raw: &str) -> AuditReport {
    let mut findings = Vec::new();
    for (path, raw) in [
        ("api/v1/catalog.json", catalog_raw),
        ("api/v1/surfaces.json", surfaces_raw),
    ] {
        if contains_forbidden_word(raw) {
            findings.push(finding(
                "proof-first",
                path,
                "contains forbidden prose word",
            ));
        }
    }
    let (item_count, embed_capable_count) = match Catalog::from_json(catalog_raw) {
        Ok(cat) => {
            audit_catalog_items(&cat, &mut findings);
            (cat.items.len(), cat.embed_capable_count)
        }
        Err(e) => {
            findings.push(finding("api-v1", "api/v1/catalog.json", &e));
            (0, 0)
        }
    };
    let surface_count = audit_surfaces_payload(surfaces_raw, &mut findings);
    AuditReport {
        ok: findings.is_empty(),
        item_count,
        embed_capable_count,
        surface_count,
        findings,
    }
}

/// Audit a built static site directory (`<public_dir>/api/v1/*.json`).
pub fn audit_offline_dir(public_dir: &Path) -> Result<AuditReport, String> {
    let cat_raw = read_text(&public_dir.join("api/v1/catalog.json"))?;
    let surf_raw = read_text(&public_dir.join("api/v1/surfaces.json"))?;
    Ok(audit_catalog_and_surfaces(&cat_raw, &surf_raw))
}

fn split_host_port<'a>(authority: &'a str, url: &str) -> Result<(&'a str, u16), String> {
    if let Some(after_open) = authority.strip_prefix('[') {
        let (host, tail) = after_open
            .split_once(']')
            .ok_or_else(|| format!("unclosed IPv6 host in URL: {url}"))?;
        if tail.is_empty() {
            return Ok((host, 80));
        }
        let port_s = tail
            .strip_prefix(':')
            .ok_or_else(|| format!("invalid port '{tail}' in URL: {url}"))?;
        let port = port_s
            .parse::<u16>()
            .map_err(|_| format!("invalid port '{port_s}' in URL: {url}"))?;
        return Ok((host, port));
    }
    match authority.rsplit_once(':') {
        Some((host, port_s)) => {
            let port = port_s
                .parse::<u16>()
                .map_err(|_| format!("invalid port '{port_s}' in URL: {url}"))?;
            Ok((host, port))
        }
        None => Ok((authority, 80)),
    }
}

fn parse_http_url(url: &str) -> Result<(&str, u16, &str), String> {
    let rest = url
        .strip_prefix("http://")
        .ok_or_else(|| format!("unsupported URL scheme (expected http://): {url}"))?;
    let (authority, path) = match rest.find('/') {
        Some(idx) => (&rest[..idx], &rest[idx..]),
        None => (rest, "/"),
    };
    if authority.is_empty() {
        return Err(format!("missing host in URL: {url}"));
    }
    let (host, port) = split_host_port(authority, url)?;
    Ok((host, port, path))
}

fn http_io_err(e: std::io::Error) -> String {
    format!("http io error: {e}")
}

/// Minimal zero-dependency HTTP/1.1 GET client for `http://` URLs.
pub fn http_get_text(url: &str) -> Result<(u16, String), String> {
    let (host, port, path) = parse_http_url(url)?;
    let mut stream = TcpStream::connect((host, port)).map_err(http_io_err)?;
    let req = format!("GET {path} HTTP/1.1\r\nHost: {host}:{port}\r\nConnection: close\r\n\r\n");
    stream.write_all(req.as_bytes()).map_err(http_io_err)?;
    let mut buf = Vec::new();
    stream.read_to_end(&mut buf).map_err(http_io_err)?;
    let raw = String::from_utf8(buf).map_err(|e| format!("non-UTF-8 HTTP response: {e}"))?;
    let (head, body) = raw
        .split_once("\r\n\r\n")
        .ok_or_else(|| "malformed HTTP response (missing header separator)".to_string())?;
    let status_line = head.lines().next().unwrap_or("");
    let code = status_line
        .split_whitespace()
        .nth(1)
        .and_then(|s| s.parse::<u16>().ok())
        .ok_or_else(|| format!("malformed HTTP status line: '{status_line}'"))?;
    Ok((code, body.to_string()))
}

/// Audit a live HTTP server exposing `/api/v1/catalog.json` and `/api/v1/surfaces.json`.
pub fn audit_live_url(base_url: &str) -> Result<AuditReport, String> {
    let base = base_url.trim_end_matches('/');
    let (cat_code, cat_body) = http_get_text(&format!("{base}/api/v1/catalog.json"))?;
    if cat_code != 200 {
        return Err(format!(
            "GET {base}/api/v1/catalog.json returned HTTP {cat_code}"
        ));
    }
    let (surf_code, surf_body) = http_get_text(&format!("{base}/api/v1/surfaces.json"))?;
    if surf_code != 200 {
        return Err(format!(
            "GET {base}/api/v1/surfaces.json returned HTTP {surf_code}"
        ));
    }
    Ok(audit_catalog_and_surfaces(&cat_body, &surf_body))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::thread;

    fn sample_cta() -> CtaLinks {
        CtaLinks {
            aprender: "https://github.com/paiml/aprender".into(),
            newsletter: "https://noahgift.com/#newsletter".into(),
            courses: "https://noahgift.com/courses/".into(),
            noahgift: "https://noahgift.com/".into(),
            interactive: "https://interactive.paiml.com/".into(),
            paiml: "https://paiml.com/".into(),
        }
    }

    fn sample_catalog() -> Catalog {
        let sha = "a".repeat(64);
        let mut kinds = BTreeMap::new();
        kinds.insert("map".into(), 1);
        kinds.insert("solution".into(), 1);
        Catalog {
            schema_version: "1.0".into(),
            api_version: "v1".into(),
            origin: "https://interactive.paiml.com/".into(),
            generated_by: "site-prerender".into(),
            item_count: 2,
            embed_capable_count: 1,
            kinds,
            items: vec![
                CatalogItem {
                    kind: "map".into(),
                    id: "APR-MAP-001".into(),
                    slug: "us-economic-atlas".into(),
                    title: "U.S. Economic Atlas".into(),
                    summary: "AlbersUsa hex choropleth".into(),
                    url: "https://interactive.paiml.com/maps/us-economic-atlas/".into(),
                    poster_url: "https://interactive.paiml.com/posters/maps/us-economic-atlas.svg"
                        .into(),
                    contract: "AlbersUsa".into(),
                    receipt_sha256: sha.clone(),
                    embed_capable: true,
                    pack: "maps".into(),
                    share_x_url: "https://x.com/".into(),
                    share_linkedin_url: "https://linkedin.com/".into(),
                    cta_links: sample_cta(),
                },
                CatalogItem {
                    kind: "solution".into(),
                    id: "SOL-01".into(),
                    slug: "bashrs-strict-ci-gate".into(),
                    title: "Strict CI Gate".into(),
                    summary: "Shell lint playground".into(),
                    url: "https://interactive.paiml.com/solutions/bashrs-strict-ci-gate/".into(),
                    poster_url:
                        "https://interactive.paiml.com/posters/solutions/bashrs-strict-ci-gate.svg"
                            .into(),
                    contract: "bashrs".into(),
                    receipt_sha256: sha,
                    embed_capable: false,
                    pack: "bashrs".into(),
                    share_x_url: "https://x.com/".into(),
                    share_linkedin_url: "https://linkedin.com/".into(),
                    cta_links: sample_cta(),
                },
            ],
        }
    }

    fn sample_surfaces() -> SurfacesManifest {
        SurfacesManifest {
            schema_version: "1.0".into(),
            api_version: "v1".into(),
            origin: "https://interactive.paiml.com/".into(),
            generated_by: "site-prerender".into(),
            surfaces: ["static-json", "cli", "http-rest", "mcp"]
                .iter()
                .map(|id| SurfaceInfo {
                    id: (*id).into(),
                    transport: "local".into(),
                    protocol: "json".into(),
                    protocol_version: None,
                    binary: None,
                    crate_name: None,
                    endpoints: Vec::new(),
                    commands: Vec::new(),
                    tools: Vec::new(),
                })
                .collect(),
        }
    }

    #[test]
    fn filters_embeds_and_audits_offline() {
        let cat = sample_catalog();
        let surf = sample_surfaces();
        let cat_json = serde_json::to_string(&cat).unwrap();
        let surf_json = serde_json::to_string(&surf).unwrap();

        let dir = std::env::temp_dir().join(format!("ipaiml-sdk-test-{}", std::process::id()));
        fs::create_dir_all(dir.join("api/v1")).unwrap();
        fs::write(dir.join("api/v1/catalog.json"), &cat_json).unwrap();
        fs::write(dir.join("api/v1/surfaces.json"), &surf_json).unwrap();

        let loaded = Catalog::load_dir(&dir).unwrap();
        assert_eq!(loaded.items.len(), 2);
        let loaded_surf = SurfacesManifest::load_dir(&dir).unwrap();
        assert_eq!(loaded_surf.surfaces.len(), 4);

        assert!(Catalog::load_dir(Path::new("/nonexistent-ipaiml-sdk")).is_err());
        assert!(SurfacesManifest::load_dir(Path::new("/nonexistent-ipaiml-sdk")).is_err());
        assert!(Catalog::from_json("{bad").is_err());
        assert!(SurfacesManifest::from_json("{bad").is_err());

        let atlas = loaded.get("us-economic-atlas").unwrap();
        assert!(loaded.get("missing").is_none());

        assert_eq!(loaded.filter(&CatalogFilter::default()).len(), 2);
        assert_eq!(
            loaded
                .filter(&CatalogFilter {
                    kind: Some("map"),
                    pack: Some("maps"),
                    embed_only: true,
                    query: Some("CHOROPLETH"),
                })
                .len(),
            1
        );

        let url = build_embed_url(
            atlas,
            &EmbedOptions {
                embed: true,
                preset: Some("lens 0".into()),
                seed: Some(42),
                autoplay: true,
            },
        )
        .unwrap();
        assert_eq!(
            url,
            "https://interactive.paiml.com/maps/us-economic-atlas/?embed=1&preset=lens%200&seed=42&autoplay=1"
        );
        let bare = build_embed_url(
            atlas,
            &EmbedOptions {
                embed: false,
                preset: None,
                seed: None,
                autoplay: false,
            },
        )
        .unwrap();
        assert_eq!(bare, atlas.url);
        let sol = loaded.get("bashrs-strict-ci-gate").unwrap();
        assert!(build_embed_url(sol, &EmbedOptions::default()).is_err());

        let rep = audit_offline_dir(&dir).unwrap();
        assert!(rep.ok);
        assert_eq!(rep.item_count, 2);
        assert_eq!(rep.surface_count, 4);

        let _ = fs::remove_dir_all(&dir);
        assert!(audit_offline_dir(&dir).is_err());
    }

    #[test]
    fn audit_catches_schema_link_and_word_violations() {
        let rep_bad = audit_catalog_and_surfaces("{bad proven}", "{bad proven}");
        assert!(!rep_bad.ok);
        assert!(rep_bad.findings.iter().any(|f| f.rule == "proof-first"));
        assert!(!contains_forbidden_word("data provenance verified"));

        let mut bad_cat = sample_catalog();
        bad_cat.api_version = "v0".into();
        bad_cat.item_count = 99;
        bad_cat.embed_capable_count = 0;
        bad_cat.items[0].slug = String::new();
        bad_cat.items[1].pack = String::new();
        bad_cat.items[0].url = "https://example.com/".into();
        let mut bad_surf = sample_surfaces();
        bad_surf.surfaces.truncate(1);
        let rep_schema = audit_catalog_and_surfaces(
            &serde_json::to_string(&bad_cat).unwrap(),
            &serde_json::to_string(&bad_surf).unwrap(),
        );
        assert!(!rep_schema.ok);
        assert!(rep_schema.findings.len() >= 5);
        assert!(rep_schema.findings.iter().any(|f| f.rule == "public-links"));
    }

    #[test]
    fn parses_http_urls_and_handles_bad_responses() {
        assert!(parse_http_url("https://example.com").is_err());
        assert!(parse_http_url("http:///no-host").is_err());
        assert!(parse_http_url("http://127.0.0.1:notaport/x").is_err());
        assert_eq!(
            parse_http_url("http://example.com").unwrap(),
            ("example.com", 80, "/")
        );
        assert_eq!(
            parse_http_url("http://[::1]/api").unwrap(),
            ("::1", 80, "/api")
        );
        assert_eq!(
            parse_http_url("http://[::1]:8080/x").unwrap(),
            ("::1", 8080, "/x")
        );
        assert!(parse_http_url("http://[::1/").is_err());
        assert!(parse_http_url("http://[::1]bad/").is_err());
        assert!(parse_http_url("http://[::1]:bad/").is_err());
        assert!(http_get_text("http://127.0.0.1:1/").is_err());

        let bad_listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let bad_addr = bad_listener.local_addr().unwrap();
        let bad_handle = thread::spawn(move || {
            for payload in [
                &b"no-crlf"[..],
                &b"HTTP/1.1 bad\r\n\r\n"[..],
                &[0xff, 0xfe][..],
            ] {
                let (mut s, _) = bad_listener.accept().unwrap();
                let mut req = [0u8; 128];
                let _ = s.read(&mut req);
                let _ = s.write_all(payload);
            }
        });
        assert!(http_get_text(&format!("http://{bad_addr}/a")).is_err());
        assert!(http_get_text(&format!("http://{bad_addr}/b")).is_err());
        assert!(http_get_text(&format!("http://{bad_addr}/c")).is_err());
        bad_handle.join().unwrap();
    }

    #[test]
    fn live_audit_succeeds_and_reports_http_errors() {
        let cat_json = serde_json::to_string(&sample_catalog()).unwrap();
        let surf_json = serde_json::to_string(&sample_surfaces()).unwrap();
        let ok_cat = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
            cat_json.len(),
            cat_json
        );
        let ok_surf = format!(
            "HTTP/1.1 200 OK\r\nContent-Length: {}\r\n\r\n{}",
            surf_json.len(),
            surf_json
        );
        let responses = [
            ok_cat.clone(),
            ok_surf,
            "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\n\r\n".into(),
            ok_cat,
            "HTTP/1.1 500 Err\r\nContent-Length: 0\r\n\r\n".into(),
        ];

        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let handle = thread::spawn(move || {
            for resp in responses {
                let (mut stream, _) = listener.accept().unwrap();
                let mut req = [0u8; 512];
                let _ = stream.read(&mut req);
                let _ = stream.write_all(resp.as_bytes());
            }
        });

        let base = format!("http://{addr}");
        let ok_rep = audit_live_url(&base).unwrap();
        assert!(ok_rep.ok);
        assert!(audit_live_url(&base).is_err());
        assert!(audit_live_url(&base).is_err());
        handle.join().unwrap();
    }
}
