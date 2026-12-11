//! Shared plumbing for notebooks N15-N18: range-checked parameters, plot helpers,
//! and one DAG runner, so each kernel module holds only its own maths.

use crate::colab::{push_i32, push_u32};
use crate::dag::{DagGraph, DagStages, NodeKind, SelectionMask};
use crate::fmt::{fmt_fixed2, fmt_fixed3, parse_f64_decimal, parse_kv_pairs};
use crate::{NotebookFrame, NotebookId};
use gg_core::{
    compile_plot, AxisScale, Domain, FacetWrap, Layer, MarkKind, PanelSpec, PlotIr, PlotSpec,
};

/// One numeric notebook parameter with its allowed range and printed decimals.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Param {
    pub key: &'static str,
    pub value: f64,
    pub lo: f64,
    pub hi: f64,
    pub decimals: u8,
}

/// Declare a parameter: key, default, range, decimals.
pub const fn param(key: &'static str, value: f64, lo: f64, hi: f64, decimals: u8) -> Param {
    Param {
        key,
        value,
        lo,
        hi,
        decimals,
    }
}

/// Read a `key=val` spec over the defaults; unknown keys and out-of-range values are errors.
pub fn parse_params<const N: usize>(
    mut params: [Param; N],
    spec: &str,
) -> Result<[Param; N], String> {
    for (k, v) in parse_kv_pairs(spec)? {
        let p = params
            .iter_mut()
            .find(|p| p.key == k)
            .ok_or("unknown parameter")?;
        let x = parse_f64_decimal(&v).ok_or("value is not a number")?;
        if x < p.lo || x > p.hi {
            return Err("value is out of range".into());
        }
        p.value = if p.decimals == 0 { x.round() } else { x };
    }
    Ok(params)
}

/// Print a number with 0, 2 or 3 decimals.
pub fn number(v: f64, decimals: u8) -> String {
    match decimals {
        0 => {
            let mut s = String::new();
            push_i32(&mut s, v as i32);
            s
        }
        2 => fmt_fixed2(v),
        _ => fmt_fixed3(v),
    }
}

/// Canonical `key=val` lines.
pub fn spec_string(params: &[Param]) -> String {
    let mut s = String::with_capacity(64);
    for p in params {
        if !s.is_empty() {
            s.push('\n');
        }
        s.push_str(p.key);
        s.push('=');
        s.push_str(&number(p.value, p.decimals));
    }
    s
}

/// Print a whole number.
pub fn count(n: usize) -> String {
    let mut s = String::new();
    push_u32(&mut s, n as u32);
    s
}

/// Join text pieces into one `String` (no `format!`, which pulls in float printing).
pub fn join(parts: &[&str]) -> String {
    parts.concat()
}

/// Indices the reader brushed, or every index when fewer than `min` are brushed.
pub fn chosen(sel: &SelectionMask, n: usize, min: usize) -> Vec<usize> {
    let picked: Vec<usize> = (0..n).filter(|&i| sel.is_selected(i)).collect();
    if picked.len() < min {
        (0..n).collect()
    } else {
        picked
    }
}

/// A linear-axis panel.
pub fn panel(title: &str, x: (f64, f64), y: (f64, f64), layers: Vec<Layer>) -> PanelSpec {
    PanelSpec {
        title: title.into(),
        x_domain: Domain::new(x.0, x.1),
        y_domain: Domain::new(y.0, y.1),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers,
    }
}

/// Compile panels side by side (stacked on a phone).
pub fn plot(title: &str, labels: (&str, &str), size: (f64, f64), panels: Vec<PanelSpec>) -> PlotIr {
    compile_plot(&PlotSpec {
        title: title.into(),
        x_label: labels.0.into(),
        y_label: labels.1.into(),
        width: size.0,
        height: size.1,
        facet: FacetWrap {
            cols: 2,
            gap_x: 10.0,
            gap_y: 10.0,
        },
        panels,
    })
}

/// A dashed copy of a layer.
pub fn dashed(mut l: Layer) -> Layer {
    l.dashed = true;
    l
}

/// One straight line from `(x, y)` to `(x2, y2)`.
pub fn line(from: (f64, f64), to: (f64, f64), color: gg_core::Color) -> Layer {
    dashed(Layer::path(vec![from.0, to.0], vec![from.1, to.1], color))
}

/// One big dot.
pub fn dot(x: f64, y: f64, color: gg_core::Color) -> Layer {
    let mut l = Layer::points(vec![x], vec![y], color);
    l.radius = 6.0;
    l
}

/// One filled box with corners `(x, y)` and `(x2, y2)`.
pub fn tint(from: (f64, f64), to: (f64, f64), color: gg_core::Color) -> Layer {
    let mut l = Layer::points(vec![from.0], vec![from.1], color);
    l.mark = MarkKind::Rect;
    l.x2s = vec![to.0];
    l.y2s = vec![to.1];
    l
}

/// `n + 1` evenly spaced points from `lo` to `hi`.
pub fn grid(lo: f64, hi: f64, n: usize) -> Vec<f64> {
    (0..=n)
        .map(|i| lo + (hi - lo) * (i as f64) / (n as f64))
        .collect()
}

/// Solve the 2x2 system `[a b; b d] x = (e, f)`; `None` when singular.
pub fn solve2(a: f64, b: f64, d: f64, e: f64, f: f64) -> Option<(f64, f64)> {
    let det = a * d - b * b;
    (det.abs() > 1e-12).then(|| ((e * d - f * b) / det, (a * f - b * e) / det))
}

/// One notebook's maths and views.
pub trait Kernel {
    type Model: Default;
    const CODE: &'static str;
    const HEADERS: &'static [&'static str];
    fn solve(&self, sel: &SelectionMask) -> Self::Model;
    fn plot(&self, m: &Self::Model, size: (f64, f64)) -> PlotIr;
    fn rows(&self, m: &Self::Model) -> Vec<Vec<String>>;
    /// Whether the claim holds, and the sentence saying so.
    fn verdict(&self, m: &Self::Model) -> (bool, String);
    fn spec(&self) -> String;
}

struct Runner<'a, K: Kernel> {
    kernel: &'a K,
    sel: &'a SelectionMask,
    size: (f64, f64),
    model: K::Model,
    frame: NotebookFrame,
}

impl<K: Kernel> DagStages for Runner<'_, K> {
    fn transform(&mut self) {
        self.model = self.kernel.solve(self.sel);
    }

    fn view_plot(&mut self) {
        self.frame.plot = self.kernel.plot(&self.model, self.size);
    }

    fn view_table(&mut self) {
        self.frame.table_headers = K::HEADERS.iter().map(|h| (*h).into()).collect();
        self.frame.table_rows = self.kernel.rows(&self.model);
    }

    fn view_assertion(&mut self) {
        let (ok, msg) = self.kernel.verdict(&self.model);
        self.frame.assertion_ok = ok;
        self.frame.assertion_msg = join(&[if ok { "OK: " } else { "FALSIFIED: " }, &msg]);
    }
}

fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("src_data", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("src_params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("src_selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "xf_model",
        NodeKind::Transform,
        &["src_data", "src_params", "src_selection"],
    );
    let _ = g.add_node("view_plot", NodeKind::ViewPlot, &["xf_model"]);
    let _ = g.add_node("view_table", NodeKind::ViewTable, &["xf_model"]);
    let _ = g.add_node("view_assert", NodeKind::ViewAssertion, &["xf_model"]);
    g
}

/// Run a kernel through the reactive DAG.
pub fn run<K: Kernel>(kernel: &K, sel: &SelectionMask, w: f64, h: f64) -> NotebookFrame {
    let mut r = Runner {
        kernel,
        sel,
        size: (w, h),
        model: K::Model::default(),
        frame: NotebookFrame::default(),
    };
    build_dag().run(&mut r);
    let mut frame = r.frame;
    frame.telemetry = join(&[
        K::CODE,
        " | digest=",
        &frame.plot.digest_hex(),
        " | ",
        &frame.assertion_msg,
    ]);
    frame.canonical_spec = kernel.spec();
    frame
}

/// What the Scenario button swaps (from, to), and the parameters Falsify sets.
const BUTTONS: &[(NotebookId, [&str; 3])] = &[
    #[cfg(feature = "pack15")]
    (
        NotebookId::N15CartPruning,
        [
            "criterion=0",
            "criterion=1",
            "criterion=0\nmax_depth=6\nalpha=0.300\nflip=0.15",
        ],
    ),
    #[cfg(feature = "pack16")]
    (
        NotebookId::N16LogisticPlatt,
        [
            "view=0",
            "view=1",
            "sharpen=1.00\ncal_shift=2.00\nslope=1.50\nview=0",
        ],
    ),
    #[cfg(feature = "pack17")]
    (
        NotebookId::N17MichaelisMenten,
        [
            "view=0",
            "view=1",
            "state=0\nlow_scale=1.00\nmin_conc=0.06\nview=0",
        ],
    ),
    #[cfg(feature = "pack18")]
    (
        NotebookId::N18Drift,
        [
            "view=0",
            "view=1",
            "middle=138\npop_size=50\ngenerations=40\nadvantage=0.20\nview=0",
        ],
    ),
];

/// The Scenario and Falsify buttons of one of these notebooks.
pub fn buttons(id: NotebookId) -> [&'static str; 3] {
    BUTTONS.iter().find(|b| b.0 == id).map_or([""; 3], |b| b.1)
}

/// The dataset lock must list `id` with the hash of exactly these bytes.
#[cfg(test)]
pub fn assert_locked(id: &str, csv: &[u8]) {
    let dir = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../site/content/notebooks/locks"
    );
    let hash = crate::crypto::sha256_hex(csv);
    assert!(
        lock_lists(std::path::Path::new(dir), id, &hash),
        "{id} needs sha256 {hash}"
    );
}

/// Same rule as `site-prerender` `load_dataset_locks`: only `*.lock.toml` files are dataset locks,
/// and a file name that is not UTF-8 is a panic naming the path, never a silent skip. Every name is
/// checked before any file is read. Within one table the id must match exactly and the hash must
/// equal `source_sha256` or `normalized_sha256` (no substring matches). Keys and strings are read
/// the way the TOML loader reads them (see `toml_key_value`).
#[cfg(test)]
fn lock_lists(dir: &std::path::Path, id: &str, hash: &str) -> bool {
    let mut locks = Vec::new();
    for e in std::fs::read_dir(dir)
        .expect("dataset locks dir")
        .filter_map(Result::ok)
    {
        let Some(name) = e.file_name().to_str().map(str::to_owned) else {
            panic!(
                "{}: dataset lock file name is not valid UTF-8",
                e.path().to_string_lossy()
            );
        };
        if name.ends_with(".lock.toml") {
            locks.push(e.path());
        }
    }
    locks.iter().any(|path| {
        let lock =
            std::fs::read_to_string(path).unwrap_or_else(|err| panic!("{}: {err}", path.display()));
        let mut tables: Vec<Vec<&str>> = Vec::new();
        for line in lock.lines() {
            if line.trim_start().starts_with('[') {
                tables.push(Vec::new());
            } else if let Some(t) = tables.last_mut() {
                t.push(line);
            }
        }
        tables.iter().any(|t| {
            t.iter()
                .any(|l| toml_key_value(l, "id").as_deref() == Some(id))
                && ["source_sha256", "normalized_sha256"].iter().any(|k| {
                    t.iter()
                        .any(|l| toml_key_value(l, k).as_deref() == Some(hash))
                })
        })
    })
}

/// One TOML string at the start of `s`: a basic `"..."` (with `\n \t \r \" \\` escapes) or a
/// literal `'...'`. Returns the value and the text after the closing quote; `None` if unterminated
/// or if it uses an escape the loader would not accept.
#[cfg(test)]
fn toml_string(s: &str) -> Option<(String, &str)> {
    match s.chars().next()? {
        '\'' => {
            let end = s[1..].find('\'')? + 1;
            Some((s[1..end].to_string(), &s[end + 1..]))
        }
        '"' => toml_basic(&s[1..]),
        _ => None,
    }
}

/// The body of a basic string, after its opening quote.
#[cfg(test)]
fn toml_basic(body: &str) -> Option<(String, &str)> {
    let mut out = String::new();
    let mut chars = body.char_indices();
    while let Some((i, c)) = chars.next() {
        match c {
            '"' => return Some((out, &body[i + 1..])),
            '\\' => {
                let (_, e) = chars.next()?;
                out.push(match e {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    '"' | '\\' => e,
                    _ => return None,
                });
            }
            _ => out.push(c),
        }
    }
    None
}

/// The string value of `key` on one line: `key = "v"`, `key='v'` or `"key" = 'v'`, any spacing,
/// a trailing comment allowed. Numbers, arrays and other keys give `None`.
#[cfg(test)]
fn toml_key_value(line: &str, key: &str) -> Option<String> {
    let line = line.trim_start();
    let (name, rest) = match line.chars().next()? {
        '"' | '\'' => toml_string(line)?,
        _ => {
            let end = line
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_' || c == '-'))
                .unwrap_or(line.len());
            (line[..end].to_string(), &line[end..])
        }
    };
    if name != key {
        return None;
    }
    let value = rest.trim_start().strip_prefix('=')?.trim_start();
    toml_string(value).map(|(v, _)| v)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DEMO: [Param; 2] = [param("n", 3.0, 0.0, 9.0, 0), param("x", 0.5, -1.0, 1.0, 2)];

    #[test]
    fn params_parse_round_trip_and_reject() {
        assert_eq!(spec_string(&DEMO), "n=3\nx=0.50");
        let p = parse_params(DEMO, "n=4\nx=-0.25").unwrap();
        assert_eq!(spec_string(&p), "n=4\nx=-0.25");
        for bad in ["q=1", "n=ten", "n=10", "n=-1", "no_equals"] {
            assert!(parse_params(DEMO, bad).is_err(), "{bad}");
        }
        assert_eq!(number(0.0125, 3), "0.013");
        // `param` also runs outside a `const`, as a kernel may build one at run time.
        let k = std::hint::black_box("k");
        assert_eq!(param(k, 1.0, 0.0, 2.0, 2).key, "k");
    }

    #[test]
    fn singular_systems_and_tiny_brushes_are_handled() {
        assert_eq!(solve2(1.0, 1.0, 1.0, 2.0, 2.0), None);
        assert_eq!(solve2(2.0, 0.0, 4.0, 2.0, 4.0), Some((1.0, 1.0)));
        let mut sel = SelectionMask::empty(5);
        sel.select(2);
        assert_eq!(chosen(&sel, 5, 2).len(), 5);
        assert_eq!(chosen(&sel, 5, 1), vec![2]);
    }

    #[test]
    fn only_lock_toml_files_count_as_dataset_locks() {
        let dir = std::env::temp_dir().join(format!("nb-kit-locks-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let entry = "[[datasets]]\nid = \"ghost\"\nsource_sha256 = \"abc\"\n";
        std::fs::write(dir.join("notes.toml"), entry).unwrap();
        assert!(!lock_lists(&dir, "ghost", "abc"));
        std::fs::write(dir.join("real.lock.toml"), entry).unwrap();
        assert!(lock_lists(&dir, "ghost", "abc"));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn id_must_match_exactly_and_hash_must_sit_in_the_same_section() {
        let dir = std::env::temp_dir().join(format!("nb-kit-exact-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock = "[[datasets]]\nid = \"synth-pca-table\"\nnormalized_sha256 = \"def\"\n\
                    [[datasets]]\nid = \"other\"\nsource_sha256 = \"zzz\"\n";
        std::fs::write(dir.join("real.lock.toml"), lock).unwrap();
        assert!(lock_lists(&dir, "synth-pca-table", "def"));
        assert!(
            !lock_lists(&dir, "synth", "def"),
            "a prefix id is not locked"
        );
        assert!(!lock_lists(&dir, "synth-pca-table", "abc"), "wrong hash");
        assert!(
            !lock_lists(&dir, "other", "def"),
            "hash from another section"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    #[should_panic(expected = "x.lock.toml")]
    fn unreadable_lock_panics_naming_the_path() {
        let dir = std::env::temp_dir().join(format!("nb-kit-dir-lock-{}", std::process::id()));
        std::fs::create_dir_all(dir.join("x.lock.toml")).unwrap();
        let _ = lock_lists(&dir, "x", "abc");
    }

    #[cfg(unix)]
    #[test]
    #[should_panic(expected = "not valid UTF-8")]
    fn non_utf8_lock_name_panics_naming_the_path() {
        use std::os::unix::ffi::OsStringExt;
        let dir = std::env::temp_dir().join(format!("nb-kit-bad-name-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let bad = std::ffi::OsString::from_vec(b"bad-\xff.lock.toml".to_vec());
        std::fs::write(dir.join(bad), "[[datasets]]\nid = \"x\"\n").unwrap();
        // A matching sibling must not hide the bad name, whatever order the directory lists in.
        std::fs::write(
            dir.join("a.lock.toml"),
            "[[datasets]]\nid = \"x\"\nsource_sha256 = \"abc\"\n",
        )
        .unwrap();
        let _ = lock_lists(&dir, "x", "abc");
    }

    #[test]
    fn lock_accepts_the_toml_forms_the_loader_accepts() {
        let dir = std::env::temp_dir().join(format!("nb-kit-forms-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let lock = "# header comment\n[[ datasets ]]\n'id'='single' # trailing\n\
                    source_sha256 = 'abc'\n[[datasets]]\n\"id\" = \"quoted\"\n\
                    normalized_sha256=\"def\"\n[[datasets]]\nid = \"esc\\\"aped\"\n\
                    source_sha256 = \"ghi\"\n";
        std::fs::write(dir.join("forms.lock.toml"), lock).unwrap();
        assert!(lock_lists(&dir, "single", "abc"));
        assert!(lock_lists(&dir, "quoted", "def"));
        assert!(lock_lists(&dir, "esc\"aped", "ghi"));
        assert!(
            !lock_lists(&dir, "single", "def"),
            "hash from another table"
        );
        assert!(
            !lock_lists(&dir, "quoted", "abc"),
            "hash from another table"
        );
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn toml_reader_reads_strings_and_refuses_the_rest() {
        assert_eq!(
            toml_string("\"a\\tb\\nc\\r\\\\\""),
            Some(("a\tb\nc\r\\".to_string(), ""))
        );
        assert_eq!(
            toml_string("'lit\\' rest"),
            Some(("lit\\".to_string(), " rest"))
        );
        assert_eq!(toml_string("\"bad\\q\""), None, "unknown escape");
        assert_eq!(toml_string("\"open"), None, "unterminated basic");
        assert_eq!(toml_string("\"ends\\"), None, "escape at the end");
        assert_eq!(toml_string("'open"), None, "unterminated literal");
        assert_eq!(toml_string("bare"), None, "not a string");
        assert_eq!(toml_key_value("id = \"x\"", "id").as_deref(), Some("x"));
        assert_eq!(toml_key_value("\"id\" = 'x'", "id").as_deref(), Some("x"));
        assert_eq!(toml_key_value("idx = \"x\"", "id"), None, "other key");
        assert_eq!(toml_key_value("id \"x\"", "id"), None, "no equals sign");
        assert_eq!(toml_key_value("id = 5", "id"), None, "not a string");
        assert_eq!(toml_key_value("[[datasets]]", "id"), None, "table header");
        assert_eq!(
            toml_key_value("\"open = 'x'", "id"),
            None,
            "unterminated key"
        );
    }
}
