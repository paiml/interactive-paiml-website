//! Redirect table: `content/redirects.toml` rows (site path `from` now lives at `to`) and the
//! checks every row must pass. Writing the redirect pages is a separate change.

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

/// A plain site path: one leading '/', no empty or dot segments, and only lowercase ASCII
/// letters, digits, `/`, `-`, `_` and `.`. Whether it ends in '/' is left to the caller.
fn plain_path(p: &str) -> bool {
    p.starts_with('/')
        && !p.contains("//")
        && !p.split('/').any(|s| s == "." || s == "..")
        && p.bytes().all(|b| {
            b.is_ascii_lowercase() || b.is_ascii_digit() || matches!(b, b'/' | b'-' | b'_' | b'.')
        })
}

/// A `from` is a plain site path with a trailing '/'.
fn valid_from(p: &str) -> bool {
    plain_path(p) && p.ends_with('/')
}

/// Whether a `from` path is a built page: `/games/` is `games/index.html`, and a non-index path
/// such as `/sitemap.xml/` (trailing slash stripped) is the built file `sitemap.xml` itself.
/// This is the lenient test: a `from` that would shadow any built file is refused.
fn is_built_page(built: &BTreeMap<String, Vec<u8>>, p: &str) -> bool {
    let rel = p.trim_start_matches('/');
    built.contains_key(&format!("{rel}index.html")) || built.contains_key(rel.trim_end_matches('/'))
}

/// Whether the origin serves a built page at exactly `p`, which is the only form a `to` may use:
/// an `index.html` page at its directory URL with a trailing slash (`/games/` is
/// `games/index.html`), or a built non-index file at its path without a trailing slash
/// (`/sitemap.xml` is `sitemap.xml`). `/sitemap.xml/` and `/games/index.html` are not served.
fn is_served_path(built: &BTreeMap<String, Vec<u8>>, p: &str) -> bool {
    let rel = p.trim_start_matches('/');
    if p.ends_with('/') {
        built.contains_key(&format!("{rel}index.html"))
    } else {
        rel.rsplit('/').next() != Some("index.html") && built.contains_key(rel)
    }
}

/// Load `content/redirects.toml` and refuse the build unless every row passes `check_table`.
/// `built` maps the output paths the build writes (`games/index.html`) to their bytes.
pub fn verify(content_dir: &Path, built: &BTreeMap<String, Vec<u8>>) -> Result<(), String> {
    let rows = load(content_dir)?;
    let problems = check_table(&rows, &|p: &str| is_built_page(built, p), &|p: &str| {
        is_served_path(built, p)
    });
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("redirects.toml: {}", problems.join("; ")))
    }
}

/// Every rule the table must meet, as messages (empty when sound). `is_built` says whether a
/// `from` path would shadow a built page; `is_served` says whether the origin serves a built page
/// at exactly a `to` path. A target that is itself redirected is a chain or a loop.
pub fn check_table(
    rows: &[Redirect],
    is_built: &dyn Fn(&str) -> bool,
    is_served: &dyn Fn(&str) -> bool,
) -> Vec<String> {
    let mut froms = BTreeSet::new();
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for r in rows {
        froms.insert(r.from.as_str());
        *uses.entry(r.from.as_str()).or_insert(0) += 1;
    }
    let mut problems = Vec::new();
    for r in rows {
        if r.from == "/" || !valid_from(&r.from) || !plain_path(&r.to) {
            problems.push(format!("{} -> {}: not a plain site path", r.from, r.to));
            continue;
        }
        if uses[r.from.as_str()] > 1 {
            problems.push(format!("{}: duplicate from", r.from));
        }
        if r.from.split('/').any(|s| s.starts_with('.')) {
            problems.push(format!("{}: from has a dot segment", r.from));
        }
        if is_built(&r.from) {
            problems.push(format!("{}: from is a built page", r.from));
        }
        if !is_served(&r.to) {
            problems.push(format!(
                "{} -> {}: target is not a built page at that exact path",
                r.from, r.to
            ));
        }
        if froms.contains(r.to.as_str()) {
            problems.push(format!("{} -> {}: chain or loop", r.from, r.to));
        }
    }
    problems
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// A table checked with one predicate answering both the `from` and the `to` question.
    fn check(rows: &[Redirect], built: &dyn Fn(&str) -> bool) -> Vec<String> {
        check_table(rows, built, built)
    }

    fn built_map(paths: &[&str]) -> BTreeMap<String, Vec<u8>> {
        paths.iter().map(|k| (k.to_string(), Vec::new())).collect()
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
    fn accepts_plain_paths_to_built_pages() {
        let built = |p: &str| ["/games/", "/"].contains(&p);
        assert!(check(&[row("/old/", "/games/")], &built).is_empty());
        assert!(check(&[row("/old/", "/")], &built).is_empty());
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
        assert_eq!(check(&[row("/", "/games/")], &|_| true).len(), 1);
        assert_eq!(check(&[row("/old", "/games/")], &|_| true).len(), 1);
        for p in BAD {
            assert_eq!(check(&[row(p, "/games/")], &|_| true).len(), 1, "from {p}");
            assert_eq!(check(&[row("/old/", p)], &|_| true).len(), 1, "to {p}");
        }
    }

    #[test]
    fn refuses_path_characters_outside_lowercase_digits_and_slash_dash_underscore_dot() {
        for p in [
            "/a<b/", "/a>b/", "/a\"b/", "/a'b/", "/a=b/", "/a*b/", "/a|b/", "/Games/",
        ] {
            assert_eq!(check(&[row(p, "/games/")], &|_| true).len(), 1, "from {p}");
        }
        assert!(check(&[row("/a-b_c.d/", "/games/")], &|p| p == "/games/").is_empty());
    }

    #[test]
    fn refuses_a_from_that_is_a_built_page() {
        let built = |p: &str| ["/games/", "/a/"].contains(&p);
        let msgs = check(&[row("/games/", "/a/")], &built);
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("from is a built page"));
    }

    #[test]
    fn refuses_a_from_that_is_a_built_non_index_file_or_html_page() {
        let built = built_map(&[
            "sitemap.xml",
            "robots.txt",
            "404.html",
            "api/v1/catalog.json",
            "games/index.html",
        ]);
        for from in [
            "/sitemap.xml/",
            "/robots.txt/",
            "/404.html/",
            "/api/v1/catalog.json/",
            "/games/index.html/",
        ] {
            let msgs = check(&[row(from, "/games/")], &|p| is_built_page(&built, p));
            assert!(
                msgs.iter().any(|m| m.contains("from is a built page")),
                "from {from}: {msgs:?}"
            );
        }
        assert!(!is_built_page(&built, "/sitemap/"));
        assert!(!is_built_page(&built, "/sitemap.xml.bak/"));
        assert!(is_built_page(&built, "/games/"));
        assert!(is_built_page(&built, "/404.html/"));
    }

    #[test]
    fn refuses_a_from_with_a_dot_segment() {
        let msgs = check(&[row("/.env/", "/games/")], &|p| p == "/games/");
        assert_eq!(msgs.len(), 1);
        assert!(msgs[0].contains("dot segment"), "{msgs:?}");
    }

    #[test]
    fn to_is_the_directory_url_of_a_built_index_page_or_the_exact_path_of_a_built_file() {
        let built = built_map(&["games/index.html", "sitemap.xml", "404.html"]);
        let served = |p: &str| is_served_path(&built, p);
        assert!(check_table(&[row("/old/", "/games/")], &served, &served).is_empty());
        assert!(check_table(&[row("/old/", "/sitemap.xml")], &served, &served).is_empty());
        assert!(check_table(&[row("/old/", "/404.html")], &served, &served).is_empty());
    }

    #[test]
    fn refuses_a_to_the_origin_does_not_serve_at_that_exact_path() {
        let built = built_map(&["games/index.html", "sitemap.xml", "404.html"]);
        let served = |p: &str| is_served_path(&built, p);
        for to in [
            "/sitemap.xml/",
            "/404.html/",
            "/games",
            "/games/index.html",
            "/games/index.html/",
            "/nowhere/",
            "/nowhere",
        ] {
            let msgs = check_table(&[row("/old/", to)], &served, &served);
            assert!(
                msgs.iter()
                    .any(|m| m.contains("not a built page at that exact path")),
                "to {to}: {msgs:?}"
            );
        }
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
        assert!(verify(&dir.join("absent"), &built).is_err());
    }

    #[test]
    fn reports_duplicate_from_unbuilt_target_and_chains() {
        let built = |p: &str| ["/games/", "/a/", "/b/"].contains(&p);
        let dup = [row("/x/", "/games/"), row("/x/", "/games/")];
        let msgs = check(&dup, &built);
        assert_eq!(msgs.len(), 2);
        assert!(msgs.iter().all(|m| m.contains("duplicate")));
        assert!(check(&[row("/old/", "/nowhere/")], &built)[0].contains("not a built page"));
        let self_loop = check(&[row("/x/", "/x/")], &built);
        assert!(self_loop.iter().any(|m| m.contains("chain")));
        let chain = [row("/x/", "/y/"), row("/y/", "/games/")];
        let msgs = check(&chain, &built);
        assert_eq!(msgs.len(), 2);
        assert!(msgs.iter().any(|m| m.contains("chain")));
        let loop_ = [row("/x/", "/y/"), row("/y/", "/x/")];
        assert_eq!(check(&loop_, &built).len(), 4);
    }
}
