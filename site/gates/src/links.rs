//! Internal asset/link resolution and offline outbound link lockfile verification.

use crate::checks::Finding;
use scraper::{Html, Selector};
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// Outbound link lockfile root table (`site/content/links.lock.toml`).
#[derive(Deserialize)]
pub struct LinksLock {
    pub schema_version: String,
    #[serde(default)]
    pub url: Vec<LinkLockEntry>,
}

/// One HTTP-200 verified outbound link row in `links.lock.toml`.
#[derive(Deserialize)]
pub struct LinkLockEntry {
    pub href: String,
    pub status: u16,
    pub final_url: String,
    pub checked_at: String,
}

/// Measured outbound link fact exported to the SHACL graph.
pub struct OutboundLinkFact {
    pub href: String,
    pub status: u16,
    pub final_matches: bool,
}

fn strip_fragment(url: &str) -> &str {
    url.split('#').next().unwrap_or(url)
}

fn is_tracked_external(href: &str) -> bool {
    href.starts_with("http://") || href.starts_with("https://")
}

const SELF_ORIGIN_NO_SLASH: &str = "https://interactive.paiml.com";

fn is_excluded_external(href: &str) -> bool {
    href.starts_with("https://x.com/intent/")
        || href.starts_with("https://www.linkedin.com/sharing/")
}

fn internal_target(val: &str) -> Option<&str> {
    if val.starts_with('/') {
        Some(val)
    } else if val == SELF_ORIGIN_NO_SLASH {
        Some("/")
    } else {
        val.strip_prefix(SELF_ORIGIN_NO_SLASH)
            .filter(|rest| rest.starts_with('/'))
    }
}

fn resolve_internal_path(built_dir: &Path, attr_val: &str) -> bool {
    let bare = strip_fragment(attr_val);
    let trimmed = bare.trim_start_matches('/');
    if trimmed.is_empty() {
        return built_dir.join("index.html").is_file();
    }
    let cand = built_dir.join(trimmed);
    if bare.ends_with('/') || cand.is_dir() {
        cand.join("index.html").is_file()
    } else {
        cand.is_file()
    }
}

/// Inspect `<a href>`, `<img src>`, `<link href>`, and `<script src>` on one page.
/// Returns broken internal target count and records every tracked outbound URL.
pub fn collect_page_links(
    doc: &Html,
    page_path: &str,
    built_dir: &Path,
    external_urls: &mut BTreeSet<String>,
    findings: &mut Vec<Finding>,
) -> usize {
    let mut broken_internal = 0usize;
    let selectors = [("a, link", "href"), ("img, script", "src")];
    for (sel_str, attr) in selectors {
        let sel = Selector::parse(sel_str).expect("valid selector");
        for el in doc.select(&sel) {
            let Some(val) = el.value().attr(attr) else {
                continue;
            };
            if let Some(target) = internal_target(val) {
                if !resolve_internal_path(built_dir, target) {
                    broken_internal += 1;
                    findings.push(Finding::new(
                        "internal-link",
                        page_path,
                        format!("broken internal {attr} target: {val}"),
                    ));
                }
            } else if attr == "href" && is_tracked_external(val) && !is_excluded_external(val) {
                external_urls.insert(val.to_string());
            }
        }
    }
    broken_internal
}

/// Parse `site/content/links.lock.toml` and verify every observed external URL.
pub fn verify_links_lock(
    site_dir: &Path,
    observed_urls: &BTreeSet<String>,
    findings: &mut Vec<Finding>,
) -> Result<Vec<OutboundLinkFact>, String> {
    let lock_path = site_dir.join("content/links.lock.toml");
    let raw =
        fs::read_to_string(&lock_path).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    let parsed: LinksLock =
        toml::from_str(&raw).map_err(|e| format!("{}: {e}", lock_path.display()))?;
    if parsed.schema_version != "1.0" {
        findings.push(Finding::new(
            "links-lock",
            "content/links.lock.toml",
            format!("unexpected schema_version: {}", parsed.schema_version),
        ));
    }
    let mut map: BTreeMap<String, LinkLockEntry> = BTreeMap::new();
    for entry in parsed.url {
        if map.insert(entry.href.clone(), entry).is_some() {
            findings.push(Finding::new(
                "links-lock",
                "content/links.lock.toml",
                "duplicate [[url]] href entry in links.lock.toml",
            ));
        }
    }
    let mut facts = Vec::new();
    for href in observed_urls {
        facts.push(judge_external_link(href, map.get(href), findings));
    }
    Ok(facts)
}

fn judge_external_link(
    href: &str,
    locked: Option<&LinkLockEntry>,
    findings: &mut Vec<Finding>,
) -> OutboundLinkFact {
    let Some(entry) = locked else {
        findings.push(Finding::new(
            "links-lock",
            "content/links.lock.toml",
            format!("outbound href missing from links.lock.toml: {href}"),
        ));
        return OutboundLinkFact {
            href: href.to_string(),
            status: 0,
            final_matches: false,
        };
    };
    let final_matches = strip_fragment(&entry.final_url) == strip_fragment(&entry.href);
    if entry.status != 200 {
        findings.push(Finding::new(
            "links-lock",
            "content/links.lock.toml",
            format!("outbound link {} has non-200 status {}", href, entry.status),
        ));
    }
    if !final_matches || entry.checked_at.trim().is_empty() {
        findings.push(Finding::new(
            "links-lock",
            "content/links.lock.toml",
            format!("outbound link {} redirect/timestamp mismatch", href),
        ));
    }
    OutboundLinkFact {
        href: href.to_string(),
        status: entry.status,
        final_matches,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn collects_and_judges_internal_and_external_links() {
        let dir = std::env::temp_dir().join(format!("ipaiml-links-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("content")).unwrap();
        fs::create_dir_all(dir.join("public/models")).unwrap();
        fs::write(dir.join("public/index.html"), "ok").unwrap();
        fs::write(dir.join("public/models/index.html"), "ok").unwrap();
        fs::write(
            dir.join("content/links.lock.toml"),
            r#"
schema_version = "2.0"
[[url]]
href = "https://example.org/ok"
status = 200
final_url = "https://example.org/ok"
checked_at = "2026-12-06"
[[url]]
href = "https://example.org/ok"
status = 404
final_url = "https://other.org/"
checked_at = ""
"#,
        )
        .unwrap();

        let doc = Html::parse_document(
            r##"<html><body>
                <a>no-href</a>
                <a href="/">home</a>
                <a href="/models/">models</a>
                <a href="/missing.html">broken</a>
                <a href="https://interactive.paiml.com">self-root</a>
                <a href="https://interactive.paiml.com/">self</a>
                <a href="https://interactive.paiml.com/missing-self">broken-self</a>
                <a href="https://example.org/ok">ok</a>
                <a href="https://example.org/untracked">untracked</a>
            </body></html>"##,
        );
        let mut ext = BTreeSet::new();
        let mut findings = Vec::new();
        let broken = collect_page_links(
            &doc,
            "test.html",
            &dir.join("public"),
            &mut ext,
            &mut findings,
        );
        assert_eq!(broken, 2);
        assert_eq!(ext.len(), 2);

        let facts = verify_links_lock(&dir, &ext, &mut findings).expect("lock reads");
        assert_eq!(facts.len(), 2);
        assert!(findings.iter().any(|f| f.rule == "internal-link"));
        assert!(findings
            .iter()
            .any(|f| f.message.contains("schema_version")));
        assert!(findings.iter().any(|f| f.message.contains("duplicate")));
        assert!(findings.iter().any(|f| f.message.contains("non-200")));
        assert!(findings.iter().any(|f| f.message.contains("mismatch")));
        assert!(findings.iter().any(|f| f.message.contains("missing from")));

        let bad_toml =
            std::env::temp_dir().join(format!("ipaiml-links-bad-{}", std::process::id()));
        fs::create_dir_all(bad_toml.join("content")).unwrap();
        fs::write(bad_toml.join("content/links.lock.toml"), "not valid [[[").unwrap();
        assert!(verify_links_lock(&bad_toml, &ext, &mut findings).is_err());
        assert!(verify_links_lock(
            Path::new("/nonexistent_ipaiml_lock_dir"),
            &ext,
            &mut findings
        )
        .is_err());

        let _ = fs::remove_dir_all(&dir);
        let _ = fs::remove_dir_all(&bad_toml);
    }
}

#[cfg(test)]
mod boundary_pins {
    use super::*;

    fn collect(html: &str) -> (usize, BTreeSet<String>) {
        let dir = std::env::temp_dir().join(format!("ipaiml-links-bound-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let doc = Html::parse_document(html);
        let mut ext = BTreeSet::new();
        let broken = collect_page_links(&doc, "boundary.html", &dir, &mut ext, &mut Vec::new());
        let _ = fs::remove_dir_all(&dir);
        (broken, ext)
    }

    #[test]
    fn x_intent_excluded_only_with_trailing_slash() {
        let (broken, ext) = collect(
            r#"<a href="https://x.com/intent/tweet">t</a><a href="https://x.com/intent">n</a>"#,
        );
        assert_eq!(broken, 0);
        assert_eq!(ext, BTreeSet::from(["https://x.com/intent".to_string()]));
    }

    #[test]
    fn linkedin_sharing_excluded_only_with_trailing_slash() {
        let (broken, ext) = collect(
            r#"<a href="https://www.linkedin.com/sharing/share-offsite/">s</a><a href="https://www.linkedin.com/sharing">n</a>"#,
        );
        assert_eq!(broken, 0);
        assert_eq!(
            ext,
            BTreeSet::from(["https://www.linkedin.com/sharing".to_string()])
        );
    }

    #[test]
    fn http_scheme_tracked_and_single_slash_not() {
        let (broken, ext) =
            collect(r#"<a href="http://example.org/ok">h</a><a href="http:/example.org/x">s</a>"#);
        assert_eq!(broken, 0);
        assert_eq!(ext, BTreeSet::from(["http://example.org/ok".to_string()]));
    }
}

#[cfg(test)]
mod self_origin_pins {
    use super::*;

    fn collect(tag: &str, html: &str) -> (usize, BTreeSet<String>) {
        let root = std::env::temp_dir().join(format!("ipaiml-self-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(root.join("public/models")).unwrap();
        fs::write(root.join("public/models/index.html"), "ok").unwrap();
        let doc = Html::parse_document(html);
        let mut ext = BTreeSet::new();
        let broken = collect_page_links(
            &doc,
            "self.html",
            &root.join("public"),
            &mut ext,
            &mut Vec::new(),
        );
        let _ = fs::remove_dir_all(&root);
        (broken, ext)
    }

    #[test]
    fn self_origin_needs_slash_after_host() {
        let (broken, ext) = collect(
            "origin",
            r#"<a href="https://interactive.paiml.com/models/">m</a><a href="https://interactive.paiml.comx/">x</a>"#,
        );
        assert_eq!(broken, 0);
        assert_eq!(
            ext,
            BTreeSet::from(["https://interactive.paiml.comx/".to_string()])
        );
    }

    #[test]
    fn directory_without_slash_resolves_and_child_breaks() {
        let (broken, ext) = collect(
            "dir",
            r#"<a href="/models">d</a><a href="/models#top">f</a><a href="/models/x">x</a>"#,
        );
        assert_eq!(broken, 1);
        assert!(ext.is_empty());
    }
}
