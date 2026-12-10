//! Static redirect pages for renamed routes, from `content/redirects.toml`.
//!
//! Each `[[redirect]]` row writes one HTML page at `from` pointing at `to`: a meta refresh,
//! a canonical link, `noindex` and a visible link. The page carries no script.

use crate::html::escape_attr;
use serde::Deserialize;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::Path;

/// One row of `content/redirects.toml`: the site path `from` now lives at `to`.
#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
pub struct Redirect {
    pub from: String,
    pub to: String,
}

#[derive(Deserialize)]
struct RedirectsFile {
    #[serde(default)]
    redirect: Vec<Redirect>,
}

/// Load the table; a file with no rows is an empty table.
pub fn load(content_dir: &Path) -> Result<Vec<Redirect>, String> {
    let path = content_dir.join("redirects.toml");
    let raw = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    let file: RedirectsFile = toml::from_str(&raw).map_err(|e| format!("{}: {e}", path.display()))?;
    Ok(file.redirect)
}

/// The built file a site path is served from.
pub fn page_key(path: &str) -> String {
    format!("{}index.html", path.trim_start_matches('/'))
}

/// Every rule the table must meet, as messages (empty when sound). `is_built` says whether
/// a site path is a built page. A target that is itself redirected is a chain or a loop.
pub fn check_table(rows: &[Redirect], is_built: impl Fn(&str) -> bool) -> Vec<String> {
    let froms: BTreeSet<&str> = rows.iter().map(|r| r.from.as_str()).collect();
    let mut problems = Vec::new();
    for r in rows {
        let shaped = r.from.len() > 1 && r.from.starts_with('/') && r.from.ends_with('/');
        let shaped = shaped && r.to.starts_with('/') && r.to.ends_with('/');
        if !shaped {
            problems.push(format!("{} -> {}: paths must start and end with '/'", r.from, r.to));
            continue;
        }
        if rows.iter().filter(|o| o.from == r.from).count() > 1 {
            problems.push(format!("{}: duplicate from", r.from));
        }
        if !is_built(&r.to) {
            problems.push(format!("{}: target {} is not a built page", r.from, r.to));
        }
        if froms.contains(r.to.as_str()) {
            problems.push(format!("{} -> {}: chain or loop", r.from, r.to));
        }
    }
    problems
}

/// The static page written at a redirect's `from`.
pub fn render_page(origin: &str, to: &str) -> String {
    let to = escape_attr(to);
    let canonical = format!("{}{to}", origin.trim_end_matches('/'));
    format!(
        "<!DOCTYPE html>\n<html lang=\"en\"><head><meta charset=\"utf-8\"><meta name=\"robots\" content=\"noindex\"><link rel=\"canonical\" href=\"{canonical}\"><meta http-equiv=\"refresh\" content=\"0; url={to}\"><title>Moved</title></head><body><p>This page has moved to <a href=\"{to}\">{to}</a>.</p></body></html>\n"
    )
}

/// Check the table against the built pages, then write each redirect page into `files`.
pub fn place(files: &mut BTreeMap<String, Vec<u8>>, rows: &[Redirect], origin: &str) -> Result<(), String> {
    let problems = check_table(rows, |p| files.contains_key(&page_key(p)));
    if !problems.is_empty() {
        return Err(format!("redirects.toml: {}", problems.join("; ")));
    }
    for r in rows {
        let key = page_key(&r.from);
        if files.contains_key(&key) {
            return Err(format!("{}: collides with a built page", r.from));
        }
        files.insert(key, render_page(origin, &r.to).into_bytes());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(from: &str, to: &str) -> Redirect {
        Redirect { from: from.into(), to: to.into() }
    }

    #[test]
    fn loads_the_table_file() {
        let dir = std::env::temp_dir().join(format!("redirects-load-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(load(&dir).is_err());
        fs::write(dir.join("redirects.toml"), "").unwrap();
        assert!(load(&dir).unwrap().is_empty());
        fs::write(dir.join("redirects.toml"), "[[redirect]]\nfrom = \"/old/\"\nto = \"/a/\"\n").unwrap();
        assert_eq!(load(&dir).unwrap(), vec![row("/old/", "/a/")]);
        fs::write(dir.join("redirects.toml"), "redirect = 3\n").unwrap();
        assert!(load(&dir).is_err());
    }

    #[test]
    fn check_table_names_each_failure() {
        let built = |p: &str| p == "/games/" || p == "/a/" || p == "/b/";
        assert!(check_table(&[row("/old/", "/games/")], built).is_empty());
        assert_eq!(check_table(&[row("old", "/games/"), row("/", "/games/")], built).len(), 2);
        assert!(check_table(&[row("/a/", "/a/")], built)[0].contains("chain"));
        let dup = check_table(&[row("/x/", "/games/"), row("/x/", "/games/")], built);
        assert!(dup[0].contains("duplicate"));
        assert!(check_table(&[row("/old/", "/nowhere/")], built)[0].contains("not a built page"));
        assert_eq!(check_table(&[row("/a/", "/b/"), row("/b/", "/a/")], built).len(), 2);
    }

    #[test]
    fn places_pages_and_refuses_bad_tables() {
        let real = || {
            BTreeMap::from([
                ("games/index.html".to_string(), b"real".to_vec()),
                ("about/index.html".to_string(), b"real".to_vec()),
            ])
        };
        let mut files = real();
        place(&mut files, &[row("/old/", "/games/")], "https://x.test/").unwrap();
        let page = String::from_utf8(files["old/index.html"].clone()).unwrap();
        assert!(page.contains("<link rel=\"canonical\" href=\"https://x.test/games/\">"));
        assert!(page.contains("<meta http-equiv=\"refresh\" content=\"0; url=/games/\">"));
        assert!(page.contains("<a href=\"/games/\">/games/</a>"));
        assert!(!page.contains("<script"));
        let nowhere = place(&mut real(), &[row("/old/", "/nowhere/")], "https://x.test/");
        assert!(nowhere.unwrap_err().contains("not a built page"));
        let collide = place(&mut real(), &[row("/games/", "/about/")], "https://x.test/");
        assert!(collide.unwrap_err().contains("collides"));
    }
}
