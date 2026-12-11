//! Static redirect pages from `content/redirects.toml`: meta refresh, canonical, `noindex`, no script.

use crate::html::escape_attr;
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

/// The built file a site path is served from.
pub fn page_key(path: &str) -> String {
    format!("{}index.html", path.trim_start_matches('/'))
}

/// A plain site path: one leading and one trailing '/', no empty or dot segments, and only
/// printable ASCII without `\ : ? # %`. The site emits no percent-encoded names, so `%` is out.
fn valid_path(p: &str) -> bool {
    p.starts_with('/')
        && p.ends_with('/')
        && !p.contains("//")
        && !p.split('/').any(|s| s == "." || s == "..")
        && p.bytes().all(|b| b.is_ascii_graphic())
        && !p
            .bytes()
            .any(|b| matches!(b, b'\\' | b':' | b'?' | b'#' | b'%'))
}

/// Every rule the table must meet, as messages (empty when sound). `is_built` says whether
/// a site path is a built page. A target that is itself redirected is a chain or a loop.
pub fn check_table(rows: &[Redirect], is_built: impl Fn(&str) -> bool) -> Vec<String> {
    let mut froms = BTreeSet::new();
    let mut uses: BTreeMap<&str, usize> = BTreeMap::new();
    for r in rows {
        froms.insert(r.from.as_str());
        *uses.entry(r.from.as_str()).or_insert(0) += 1;
    }
    let mut problems = Vec::new();
    for r in rows {
        if r.from == "/" || !valid_path(&r.from) || !valid_path(&r.to) {
            problems.push(format!("{} -> {}: not a plain site path", r.from, r.to));
            continue;
        }
        if uses[r.from.as_str()] > 1 {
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
pub fn place(
    files: &mut BTreeMap<String, Vec<u8>>,
    rows: &[Redirect],
    origin: &str,
) -> Result<(), String> {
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
        Redirect {
            from: from.into(),
            to: to.into(),
        }
    }

    #[test]
    fn loads_the_table_file_and_refuses_unknown_keys() {
        let dir = std::env::temp_dir().join(format!("redirects-load-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        assert!(load(Path::new("/nonexistent")).is_err());
        let ok = "[[redirect]]\nfrom = \"/old/\"\nto = \"/a/\"\n";
        let cases = [
            ("", true),
            (ok, true),
            ("redirect = 3\n", false),
            ("[[redirect_rows]]\nfrom = \"/old/\"\nto = \"/a/\"\n", false),
            ("[[redirects]]\nfrom = \"/old/\"\nto = \"/a/\"\n", false),
            ("[[redirect]]\nfrom = \"/o/\"\nx = 1\n", false),
            ("[[redirect]]\nto = \"/a/\"\n", false),
            ("[[redirect]]\nfrom = \"/o/\"\n", false),
        ];
        for (toml, good) in cases {
            fs::write(dir.join("redirects.toml"), toml).unwrap();
            assert_eq!(load(&dir).is_ok(), good, "{toml}");
        }
        fs::write(dir.join("redirects.toml"), ok).unwrap();
        assert_eq!(load(&dir).unwrap()[0].to, "/a/");
    }

    #[test]
    fn deserializes_rows_from_bytes_indexes_and_sequences() {
        use serde::de::value::{Error as E, MapDeserializer as M, SeqDeserializer as S};
        use serde::de::IntoDeserializer as I;
        let p = |a: &'static str| S::<_, E>::new([a, "/a/"].map(I::into_deserializer).into_iter());
        let seq = S::<_, E>::new(vec![S::<_, E>::new(vec![p("/old/")].into_iter())].into_iter());
        let f = RedirectsFile::deserialize(seq).unwrap().redirect;
        let b = vec![(&b"from"[..], "/old/"), (&b"to"[..], "/a/")];
        let r = Redirect::deserialize(M::<_, E>::new(b.into_iter())).unwrap();
        assert!(f[0].from == "/old/" && r.to == "/a/");
        let i = || M::<_, E>::new(vec![(7u64, "/x/")].into_iter());
        let z = || M::<_, E>::new(vec![(&b"zz"[..], "/x/")].into_iter());
        assert!(Redirect::deserialize(i()).is_err() && RedirectsFile::deserialize(i()).is_err());
        assert!(Redirect::deserialize(z()).is_err() && RedirectsFile::deserialize(z()).is_err());
        let short = S::<_, E>::new(["/old/"].map(I::into_deserializer).into_iter());
        assert!(Redirect::deserialize(short).is_err());
        let dup = M::<_, E>::new(vec![("from", "/a/"), ("from", "/b/")].into_iter());
        assert!(Redirect::deserialize(dup).is_err());
        let e = || S::<_, E>::new(std::iter::empty::<&str>());
        let dup = M::<_, E>::new(vec![("redirect", e()), ("redirect", e())].into_iter());
        assert!(RedirectsFile::deserialize(dup).is_err());
    }

    #[test]
    fn rejects_non_plain_paths_as_from_or_to() {
        const BAD: &str = "//games/ //old/ /games/../games/ /a/./b/ /a\\b/ https://x/ javascript:x /a//b/ old /a\tb/ /a\u{7}/ a/ /old /a:b/ /a?b/ /a#b/ /a%20b/ /café/";
        let n = |rows: &[Redirect]| check_table(rows, |_| true).len();
        for p in BAD.split(' ').chain(["/old page/"]) {
            assert_eq!(n(&[row(p, "/games/")]), 1, "from {p}");
            assert_eq!(n(&[row("/old/", p)]), 1, "to {p}");
        }
        assert_eq!(n(&[row("/", "/games/")]), 1);
        assert!(check_table(&[row("/old/", "/")], |_| true).is_empty());
        let dup = [row("/x/", "/games/"), row("/x/", "/games/")];
        assert_eq!(check_table(&dup, |_| true).len(), 2);
        assert_eq!(
            check_table(&[row("/old/", "/nowhere/")], |_| false).len(),
            1
        );
        assert_eq!(
            check_table(&[row("/a/", "/b/"), row("/b/", "/a/")], |_| true).len(),
            2
        );
    }

    #[test]
    fn check_table_passes_plain_paths_and_names_the_rest() {
        let built = |p: &str| ["/games/", "/a/", "/b/"].contains(&p);
        assert!(check_table(&[row("/old/", "/games/")], built).is_empty());
        let d = [row("/x/", "/games/"), row("/x/", "/games/")];
        assert!(check_table(&d, built)[0].contains("duplicate"));
        assert!(check_table(&[row("/old/", "/nowhere/")], built)[0].contains("not a built page"));
        assert!(check_table(&[row("/a/", "/a/")], built)[0].contains("chain"));
        let l = [row("/a/", "/b/"), row("/b/", "/a/")];
        assert_eq!(check_table(&l, built).len(), 2);
    }

    #[test]
    fn places_pages_and_refuses_bad_tables() {
        let real = || {
            BTreeMap::from([
                ("games/index.html".to_string(), vec![]),
                ("about/index.html".to_string(), vec![]),
            ])
        };
        let o = "https://x.test/";
        let mut files = real();
        place(&mut files, &[row("/old/", "/games/")], o).unwrap();
        let page = String::from_utf8(files["old/index.html"].clone()).unwrap();
        assert!(page.contains("href=\"https://x.test/games/\"") && page.contains("url=/games/"));
        assert!(!page.contains("<script"));
        let mut q = real();
        q.insert("g\"x&y/index.html".to_string(), vec![]);
        place(&mut q, &[row("/old/", "/g\"x&y/")], o).unwrap();
        let page = String::from_utf8(q["old/index.html"].clone()).unwrap();
        assert_eq!(page.matches("g&quot;x&amp;y/").count(), 4);
        let err = |rows: &[Redirect]| place(&mut real(), rows, o).unwrap_err();
        assert!(err(&[row("/old/", "/nowhere/")]).contains("not a built page"));
        assert!(err(&[row("/old/", "//about/")]).contains("not a plain site path"));
        assert!(err(&[row("/games/", "/about/")]).contains("collides"));
    }
}
