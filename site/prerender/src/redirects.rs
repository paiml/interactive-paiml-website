//! Redirect table: `content/redirects.toml` rows (site path `from` now lives at `to`), the checks
//! every row must pass, and the static redirect page `emit` writes for each row.
//!
//! Contract (enforced by `verify`, pinned by the matrix in the tests):
//! 1. The served-URL set is derived once from the built `files` keys. An `index.html` page is
//!    served at its directory URL with a trailing slash (`games/index.html` -> `/games/`). Every
//!    other built file is served at its exact path with no trailing slash (`sitemap.xml` ->
//!    `/sitemap.xml`).
//! 2. A `from` is refused when its trailing-slash-stripped, ASCII-case-folded form equals a
//!    served URL (stripped and folded) or a built file key (with a leading '/', stripped and
//!    folded). So `/sitemap.xml/`, `/404.html/`, `/games/index.html/`, `/games/` (with
//!    `games/index.html` built) and `/apr/sha256sums/` (against `apr/SHA256SUMS`) are refused.
//!    A `from` that would write over a built file is refused; any other path is accepted.
//! 3. A `to` must equal a served URL exactly, case-sensitive. `/games/` and `/sitemap.xml` are
//!    served; `/sitemap.xml/`, `/games/index.html` and `/games` are not. Rule 4 still applies,
//!    so an uppercase served file such as `/apr/SHA256SUMS` is refused as a `to` by the charset.
//! 4. Both `from` and `to` are plain site paths: one leading '/', no empty segment, no segment
//!    that starts with '.', and only lowercase ASCII letters, digits, '-', '_', '.' and '/'.
//!    The dot rule is deliberate: no hidden name (`/.env/`, `/.active-bundles`, `/.well-known/`)
//!    is ever a redirect endpoint, so `/.well-known/` is refused on both sides.
//! 5. A `to` that is itself a `from` is a chain or a loop.

use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::{fs, path::Path};

/// One row of `content/redirects.toml`: the site path `from` now lives at `to`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Redirect {
    pub from: String,
    pub to: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RedirectsFile {
    #[serde(default)]
    redirect: Vec<Redirect>,
}

/// Load the table; a file with no rows is an empty table.
pub fn load(content_dir: &Path) -> Result<Vec<Redirect>, String> {
    let path = content_dir.join("redirects.toml");
    let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: RedirectsFile =
        toml::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file.redirect)
}

/// The served URLs and the `from` shadow keys, both derived once from the built file keys.
struct Served {
    /// Canonical served forms, case-sensitive: `/`, `/games/`, `/sitemap.xml`.
    urls: BTreeSet<String>,
    /// Folded (trailing '/' stripped, ASCII lowercase) served URLs and built file paths.
    shadows: BTreeSet<String>,
}

/// Trailing '/' stripped and ASCII-lowercased: the form `from` is compared in.
fn fold(p: &str) -> String {
    p.trim_end_matches('/').to_ascii_lowercase()
}

impl Served {
    fn new(built: &BTreeMap<String, Vec<u8>>) -> Self {
        let mut urls = BTreeSet::new();
        let mut shadows = BTreeSet::new();
        for key in built.keys() {
            let url = match key.strip_suffix("index.html") {
                Some(dir) if dir.is_empty() || dir.ends_with('/') => format!("/{dir}"),
                _ => format!("/{key}"),
            };
            shadows.insert(fold(&url));
            shadows.insert(fold(&format!("/{key}")));
            urls.insert(url);
        }
        Served { urls, shadows }
    }
}

/// A plain site path (rule 4), with or without a trailing '/'.
fn plain_path(p: &str) -> bool {
    p.starts_with('/')
        && !p.contains("//")
        && !p.split('/').skip(1).any(|s| s.starts_with('.'))
        && p.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'/' | b'-' | b'_' | b'.')
        })
}

/// A `from` is a plain site path with a trailing '/'.
fn valid_from(p: &str) -> bool {
    plain_path(p) && p.ends_with('/')
}

/// Load `content/redirects.toml` and refuse the build unless every row passes the table rules.
/// `built` maps the output paths the build writes (`games/index.html`) to their bytes.
pub fn verify(content_dir: &Path, built: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let rows = load(content_dir)?;
    let problems = check_table(&rows, &Served::new(built));
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("redirects.toml: {}", problems.join("; ")))
    }
}

/// Verify the table, then emit one redirect page per row into `files` and gate the result.
/// Runs before any page is written, so the table checks see only the real built site.
pub fn emit(content_dir: &Path, files: &mut BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    verify(content_dir, files)?;
    let rows = load(content_dir)?;
    files.extend(pages(&rows));
    check_pages(&rows, files)
}

/// The static page for one redirect: a meta refresh, a canonical link and a plain link to `to`.
/// It has no script.
fn render_page(to: &str) -> String {
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\">\n<head>\n<meta charset=\"utf-8\">\n\
         <meta http-equiv=\"refresh\" content=\"0; url={to}\">\n\
         <link rel=\"canonical\" href=\"{to}\">\n<title>Redirecting</title>\n</head>\n<body>\n\
         <p>This page has moved to <a href=\"{to}\">{to}</a>.</p>\n</body>\n</html>\n"
    )
}

/// The output path of a row's page: `/old/` is written as `old/index.html`.
fn page_key(from: &str) -> String {
    format!("{}index.html", from.trim_start_matches('/'))
}

/// One redirect page per row, keyed by its output path.
fn pages(rows: &[Redirect]) -> BTreeMap<String, Vec<u8>> {
    rows.iter()
        .map(|r| (page_key(&r.from), render_page(&r.to).into_bytes()))
        .collect()
}

/// The gate on the emitted pages: every row's page is a built page that redirects to its `to`.
fn check_pages(rows: &[Redirect], built: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let problems: Vec<String> = rows
        .iter()
        .filter(|r| {
            built.get(&page_key(&r.from)).map(Vec::as_slice) != Some(render_page(&r.to).as_bytes())
        })
        .map(|r| {
            format!(
                "{} -> {}: redirect page missing or not pointing at target",
                r.from, r.to
            )
        })
        .collect();
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("redirects: {}", problems.join("; ")))
    }
}

/// Every rule the table must meet (see the module contract), as messages; empty when sound.
fn check_table(rows: &[Redirect], served: &Served) -> Vec<String> {
    let uses = from_uses(rows);
    rows.iter()
        .flat_map(|r| row_problems(r, &uses, served))
        .collect()
}

/// How many rows name each `from`.
fn from_uses(rows: &[Redirect]) -> BTreeMap<&str, usize> {
    let mut uses = BTreeMap::new();
    for r in rows {
        *uses.entry(r.from.as_str()).or_insert(0) += 1;
    }
    uses
}

/// The problems one row has against the table and the served site, in rule order.
fn row_problems(r: &Redirect, uses: &BTreeMap<&str, usize>, served: &Served) -> Vec<String> {
    if let Some(shape) = shape_problem(r) {
        return vec![shape];
    }
    let mut problems = Vec::new();
    if uses[r.from.as_str()] > 1 {
        problems.push(format!("{}: duplicate from", r.from));
    }
    if served.shadows.contains(&fold(&r.from)) {
        problems.push(format!("{}: from is a built page", r.from));
    }
    if !served.urls.contains(&r.to) {
        problems.push(format!(
            "{} -> {}: target is not a served URL at that exact path",
            r.from, r.to
        ));
    }
    if uses.contains_key(r.to.as_str()) {
        problems.push(format!("{} -> {}: chain or loop", r.from, r.to));
    }
    problems
}

/// The row is not a plain site path on both sides (rules 2 to 4), so no other rule applies.
fn shape_problem(r: &Redirect) -> Option<String> {
    if r.from == "/" || !valid_from(&r.from) || !plain_path(&r.to) {
        Some(format!("{} -> {}: not a plain site path", r.from, r.to))
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Built output for the matrix: a root index, a nested index, and non-index files with a
    /// mixed-case name, a leading dot and a nested path.
    const BUILT: &[&str] = &[
        "index.html",
        "games/index.html",
        "sitemap.xml",
        "404.html",
        "robots.txt",
        "apr/SHA256SUMS",
        ".active-bundles",
        "api/v1/catalog.json",
    ];

    fn row(from: &str, to: &str) -> Redirect {
        Redirect {
            from: from.into(),
            to: to.into(),
        }
    }

    fn scratch(name: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("redirects-{name}-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn built_map(paths: &[&str]) -> BTreeMap<String, Vec<u8>> {
        paths.iter().map(|k| (k.to_string(), Vec::new())).collect()
    }

    /// The problems for one row against the BUILT site.
    fn one(from: &str, to: &str) -> Vec<String> {
        check_table(&[row(from, to)], &Served::new(&built_map(BUILT)))
    }

    #[test]
    fn load_reads_rows_and_treats_a_file_with_no_rows_as_empty() {
        let dir = scratch("rows");
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/old/\"\nto = \"/a/\"\n",
        )
        .unwrap();
        let rows = load(&dir).unwrap();
        assert_eq!(
            (rows.len(), rows[0].from.as_str(), rows[0].to.as_str()),
            (1, "/old/", "/a/")
        );
        fs::write(dir.join("redirects.toml"), "").unwrap();
        assert!(load(&dir).unwrap().is_empty());
    }

    #[test]
    fn load_refuses_a_missing_file_and_malformed_tables() {
        let dir = scratch("bad");
        assert!(load(&dir).err().unwrap().contains("redirects.toml"));
        let bad = [
            "redirect = 3\n",
            "[[redirect]]\nfrom = \"/o/\"\nto = \"/a/\"\nx = 1\n",
            "[[redirect]]\nto = \"/a/\"\n",
            "[[redirects]]\nfrom = \"/o/\"\nto = \"/a/\"\n",
        ];
        for toml in bad {
            fs::write(dir.join("redirects.toml"), toml).unwrap();
            assert!(
                load(&dir).err().unwrap().contains("redirects.toml"),
                "{toml}"
            );
        }
    }

    #[test]
    fn served_urls_are_derived_from_the_built_file_keys() {
        let served = Served::new(&built_map(&[
            "index.html",
            "games/index.html",
            "foo-index.html",
            "sitemap.xml",
            "apr/SHA256SUMS",
        ]));
        for url in [
            "/",
            "/games/",
            "/foo-index.html",
            "/sitemap.xml",
            "/apr/SHA256SUMS",
        ] {
            assert!(served.urls.contains(url), "{url}");
        }
        for url in [
            "/games",
            "/games/index.html",
            "/sitemap.xml/",
            "/apr/sha256sums",
        ] {
            assert!(!served.urls.contains(url), "{url}");
        }
        assert!(served.shadows.contains("/games/index.html"));
        assert!(served.shadows.contains("/apr/sha256sums"));
    }

    /// Rule 4 and the from-shape rules, on the from side: every case is (from, accepted).
    #[test]
    fn from_matrix() {
        let cases: &[(&str, bool)] = &[
            ("/old/", true),
            ("/sitemap/", true),
            ("/sitemap.xml.bak/", true),
            ("/api/", true),
            ("/games/", false),
            ("/games/index.html/", false),
            ("/sitemap.xml/", false),
            ("/404.html/", false),
            ("/robots.txt/", false),
            ("/api/v1/catalog.json/", false),
            ("/apr/sha256sums/", false),
            ("/APR/SHA256SUMS/", false),
            ("/.active-bundles/", false),
            ("/.well-known/", false),
            ("/.env/", false),
            ("//games/", false),
            ("//old/", false),
            ("/old//", false),
            ("/games/../old/", false),
            ("/old/./x/", false),
            ("/old", false),
            ("/old?q/", false),
            ("/old#f/", false),
            ("/old%2fx/", false),
            ("/old page/", false),
            ("https://x/", false),
            ("//host/", false),
            ("/", false),
            ("old/", false),
            ("", false),
        ];
        for (from, ok) in cases {
            let msgs = one(from, "/sitemap.xml");
            assert_eq!(msgs.is_empty(), *ok, "from {from}: {msgs:?}");
        }
    }

    /// Rules 3 and 4, on the to side: every case is (to, accepted), with a valid from.
    #[test]
    fn to_matrix() {
        let cases: &[(&str, bool)] = &[
            ("/games/", true),
            ("/sitemap.xml", true),
            ("/404.html", true),
            ("/robots.txt", true),
            ("/apr/SHA256SUMS", false),
            ("/", true),
            ("/sitemap.xml/", false),
            ("/404.html/", false),
            ("/games/index.html", false),
            ("/games/index.html/", false),
            ("/games", false),
            ("/apr/sha256sums", false),
            ("/APR/SHA256SUMS", false),
            ("/Games/", false),
            ("/nowhere/", false),
            ("/nowhere", false),
            ("/.active-bundles", false),
            ("/.active-bundles/", false),
            ("/.well-known/", false),
            ("/games//", false),
            ("//games/", false),
            ("/games/../games/", false),
            ("/games/?q=1", false),
            ("/games/#x", false),
            ("/games/%41", false),
            ("https://x/games/", false),
            ("//host/", false),
            ("", false),
        ];
        for (to, ok) in cases {
            let msgs = one("/old/", to);
            assert_eq!(msgs.is_empty(), *ok, "to {to}: {msgs:?}");
        }
    }

    /// Valid rows the matrix does not cover: a directory URL that is not built, and the from
    /// `/games/` when `games/index.html` is not built.
    #[test]
    fn valid_rows_pass_and_the_shadow_rule_follows_the_built_set() {
        let unbuilt = Served::new(&built_map(&["sitemap.xml"]));
        assert!(check_table(&[row("/games/", "/sitemap.xml")], &unbuilt).is_empty());
        assert!(check_table(&[row("/old/", "/sitemap.xml")], &unbuilt).is_empty());
        let msgs = one("/games/", "/sitemap.xml");
        assert!(
            msgs.iter().any(|m| m.contains("from is a built page")),
            "{msgs:?}"
        );
    }

    #[test]
    fn refuses_a_from_or_to_that_is_not_a_plain_site_path() {
        const BAD: [&str; 20] = [
            "//games/",
            "//old/",
            "/games/../games/",
            "/a/./b/",
            "/a\\b/",
            "https://x/",
            "javascript:x",
            "/a//b/",
            "old",
            "a/",
            "/a\tb/",
            "/a\u{7}/",
            "/a:b/",
            "/a?b/",
            "/a#b/",
            "/a%20b/",
            "/café/",
            "/old page/",
            "/a b/",
            "",
        ];
        assert_eq!(one("/", "/games/").len(), 1);
        assert_eq!(one("/old", "/games/").len(), 1);
        for p in BAD {
            assert_eq!(one(p, "/games/").len(), 1, "from {p}");
            assert_eq!(one("/old/", p).len(), 1, "to {p}");
        }
    }

    #[test]
    fn refuses_path_characters_outside_lowercase_digits_and_slash_dash_underscore_dot() {
        for p in [
            "/a<b/", "/a>b/", "/a\"b/", "/a'b/", "/a=b/", "/a*b/", "/a|b/", "/Games/",
        ] {
            assert_eq!(one(p, "/games/").len(), 1, "from {p}");
        }
        assert!(one("/a-b_c.d/", "/sitemap.xml").is_empty());
    }

    #[test]
    fn a_from_that_would_write_over_a_built_file_is_refused_with_its_reason() {
        for from in [
            "/games/",
            "/games/index.html/",
            "/sitemap.xml/",
            "/404.html/",
            "/robots.txt/",
            "/api/v1/catalog.json/",
            "/apr/sha256sums/",
        ] {
            let msgs = one(from, "/sitemap.xml");
            assert!(
                msgs.iter().any(|m| m.contains("from is a built page")),
                "from {from}: {msgs:?}"
            );
        }
    }

    #[test]
    fn a_from_with_a_dot_segment_is_refused_as_not_plain() {
        let msgs = one("/.env/", "/sitemap.xml");
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("not a plain site path"), "{msgs:?}");
    }

    #[test]
    fn duplicate_from_unserved_target_and_chains_are_reported() {
        let served = Served::new(&built_map(BUILT));
        let dup = [row("/x/", "/sitemap.xml"), row("/x/", "/sitemap.xml")];
        let msgs = check_table(&dup, &served);
        assert_eq!(msgs.len(), 2);
        assert!(msgs.iter().all(|m| m.contains("duplicate")));
        assert!(one("/old/", "/nowhere/")[0].contains("not a served URL"));
        let self_loop = one("/x/", "/x/");
        assert!(self_loop.iter().any(|m| m.contains("chain")));
        let chain = [row("/x/", "/y/"), row("/y/", "/sitemap.xml")];
        let msgs = check_table(&chain, &served);
        assert!(msgs.iter().any(|m| m.contains("chain")), "{msgs:?}");
        let loop_ = [row("/x/", "/y/"), row("/y/", "/x/")];
        assert_eq!(check_table(&loop_, &served).len(), 4);
    }

    #[test]
    fn verify_fails_the_build_on_a_bad_entry_and_passes_a_sound_table() {
        let dir = scratch("verify");
        let built = built_map(&["games/index.html", "sitemap.xml"]);
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/old/\"\nto = \"/games/\"\n",
        )
        .unwrap();
        assert!(verify(&dir, &built).is_ok());
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/old/\"\nto = \"/sitemap.xml\"\n",
        )
        .unwrap();
        assert!(verify(&dir, &built).is_ok());
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/old/\"\nto = \"/sitemap.xml/\"\n",
        )
        .unwrap();
        let err = verify(&dir, &built).err().unwrap();
        assert!(err.contains("/sitemap.xml/"), "{err}");
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/games/\"\nto = \"/nowhere/\"\n",
        )
        .unwrap();
        let err = verify(&dir, &built).err().unwrap();
        assert!(err.contains("from is a built page"), "{err}");
        assert!(err.contains("/nowhere/"), "{err}");
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/old/\"\nto = \"/.active-bundles\"\n",
        )
        .unwrap();
        let err = verify(&dir, &built).err().unwrap();
        assert!(err.contains("not a plain site path"), "{err}");
        assert!(verify(&dir.join("absent"), &built).is_err());
    }

    #[test]
    fn emit_writes_one_page_per_row_that_points_at_its_target() {
        let dir = scratch("emit");
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/old/\"\nto = \"/games/\"\n",
        )
        .unwrap();
        let mut files = built_map(&["games/index.html"]);
        emit(&dir, &mut files).unwrap();
        let page = String::from_utf8(files["old/index.html"].clone()).unwrap();
        assert!(page.contains("url=/games/\""), "{page}");
        assert!(page.contains("href=\"/games/\""), "{page}");
        assert!(!page.contains("<script"), "{page}");
        assert!(check_pages(&load(&dir).unwrap(), &files).is_ok());
    }

    #[test]
    fn emit_with_no_rows_writes_nothing() {
        let dir = scratch("emit-empty");
        fs::write(dir.join("redirects.toml"), "").unwrap();
        let mut files = built_map(&["games/index.html"]);
        emit(&dir, &mut files).unwrap();
        assert_eq!(files.len(), 1);
    }

    #[test]
    fn emit_refuses_a_bad_table_before_writing_any_page() {
        let dir = scratch("emit-bad");
        fs::write(
            dir.join("redirects.toml"),
            "[[redirect]]\nfrom = \"/old/\"\nto = \"/nowhere/\"\n",
        )
        .unwrap();
        let mut files = built_map(&["games/index.html"]);
        assert!(emit(&dir, &mut files).is_err());
        assert!(!files.contains_key("old/index.html"));
    }

    /// The shipped table sends the old slug `/simulations/rocket-launch/` (never a catalog
    /// entry; the sim is `rocket-ascent-3d`) to the live simulation, and its page points there.
    #[test]
    fn the_shipped_table_routes_rocket_launch_to_its_simulation() {
        let content = Path::new(env!("CARGO_MANIFEST_DIR")).join("../content");
        let rows = load(&content).unwrap();
        let row = rows
            .iter()
            .find(|r| r.from == "/simulations/rocket-launch/")
            .expect("rocket-launch row");
        assert_eq!(row.to, "/simulations/rocket-ascent-3d/");
        let built = built_map(&["simulations/rocket-ascent-3d/index.html"]);
        assert!(check_table(&rows, &Served::new(&built)).is_empty());
        let key = "simulations/rocket-launch/index.html";
        let page = String::from_utf8(pages(&rows)[key].clone()).unwrap();
        assert!(
            page.contains("url=/simulations/rocket-ascent-3d/\""),
            "{page}"
        );
    }

    #[test]
    fn check_pages_refuses_a_missing_or_wrong_page() {
        let rows = [row("/old/", "/games/")];
        let err = check_pages(&rows, &BTreeMap::new()).unwrap_err();
        assert!(err.contains("/old/ -> /games/"), "{err}");
        let wrong = pages(&[row("/old/", "/sitemap.xml")]);
        assert!(check_pages(&rows, &wrong).is_err());
        assert!(check_pages(&rows, &pages(&rows)).is_ok());
    }
}
