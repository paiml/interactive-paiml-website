//! Shared pieces of the statistics notebooks (`N07-N10`): the table-driven `key=val` parameter
//! parser, small plot builders, the result frame, and the normal distribution.

use crate::dag::SelectionMask;
use crate::fmt::{fmt_fixed2, fmt_fixed4, parse_f64_decimal, parse_kv_pairs};
use crate::NotebookFrame;
use gg_core::{
    compile_plot, AxisScale, Color, Domain, FacetWrap, Layer, MarkKind, PanelSpec, PlotIr, PlotSpec,
};

/// What Cycle View switches between, and a spec whose claim fails, for one notebook.
pub struct Presets {
    pub cycle: [&'static str; 2],
    pub falsify: &'static str,
}

const PRESETS: &[(crate::NotebookId, Presets)] = &[
    #[cfg(feature = "pack07")]
    (
        crate::NotebookId::N07BayesianAb,
        Presets {
            cycle: ["prior=0", "prior=1"],
            falsify: "rate_a=0.10\nrate_b=0.10\nvisitors=40\nprior=0",
        },
    ),
    #[cfg(feature = "pack08")]
    (
        crate::NotebookId::N08Survival,
        Presets {
            cycle: ["weight=0", "weight=1"],
            falsify: "horizon=1\nalpha=0.05\nweight=0",
        },
    ),
    #[cfg(feature = "pack09")]
    (
        crate::NotebookId::N09Resampling,
        Presets {
            cycle: ["stat=0", "stat=1"],
            falsify: "shift=0.00\nreps=1000\nlevel=0.95\nstat=0",
        },
    ),
    #[cfg(feature = "pack10")]
    (
        crate::NotebookId::N10Power,
        Presets {
            cycle: ["tails=2", "tails=1"],
            falsify: "effect=0.50\nn=30\nalpha=0.05\ntarget=0.80\ntails=2",
        },
    ),
];

/// The presets of a statistics notebook. Only the controller asks, and only for these.
pub fn presets(id: crate::NotebookId) -> &'static Presets {
    let found = PRESETS.iter().find(|(of, _)| *of == id);
    &found.expect("a statistics notebook").1
}

/// One notebook parameter: its allowed range, its default, and whether it is a whole number.
pub struct Field {
    pub key: &'static str,
    pub lo: f64,
    pub hi: f64,
    pub default: f64,
    pub whole: bool,
}

impl Field {
    /// A whole-number parameter.
    pub const fn whole(key: &'static str, lo: f64, hi: f64, default: f64) -> Self {
        Self {
            key,
            lo,
            hi,
            default,
            whole: true,
        }
    }

    /// A parameter kept to two decimals.
    pub const fn fixed2(key: &'static str, lo: f64, hi: f64, default: f64) -> Self {
        Self {
            key,
            lo,
            hi,
            default,
            whole: false,
        }
    }

    /// `v` written the way this parameter is written.
    pub fn show(&self, v: f64) -> String {
        if self.whole {
            int(v)
        } else {
            fmt_fixed2(v)
        }
    }

    fn read(&self, raw: &str) -> Result<f64, String> {
        let Some(v) = parse_f64_decimal(raw) else {
            return Err([self.key, " needs a number"].concat());
        };
        if v < self.lo || v > self.hi {
            let (lo, hi) = (self.show(self.lo), self.show(self.hi));
            return Err([self.key, " must be from ", &lo, " to ", &hi].concat());
        }
        let scale = if self.whole { 1.0 } else { 100.0 };
        Ok((v * scale).round() / scale)
    }
}

/// `v` rounded to a whole number and written without decimals.
pub fn int(v: f64) -> String {
    let mut s = fmt_fixed2(v.round());
    s.truncate(s.len() - 3);
    s
}

/// Read a `key=val` spec: a missing key keeps its default, an unknown key is an error.
pub fn parse<const N: usize>(spec: &str, fields: &[Field; N]) -> Result<[f64; N], String> {
    let mut out = core::array::from_fn(|i| fields[i].default);
    for (key, val) in parse_kv_pairs(spec)? {
        let Some(i) = fields.iter().position(|f| f.key == key) else {
            return Err(["unknown parameter ", &key].concat());
        };
        out[i] = fields[i].read(&val)?;
    }
    Ok(out)
}

/// Write parameter values back as a canonical `key=val` spec.
pub fn spec_of<const N: usize>(values: &[f64; N], fields: &[Field; N]) -> String {
    let mut out = String::new();
    for (f, v) in fields.iter().zip(values) {
        if !out.is_empty() {
            out.push('\n');
        }
        out.push_str(f.key);
        out.push('=');
        out.push_str(&f.show(*v));
    }
    out
}

/// Whether row `i` counts: it is brushed, or nothing is.
pub fn keeps(sel: &SelectionMask, i: usize) -> bool {
    sel.selected_count() == 0 || sel.is_selected(i)
}

/// A p-value in words, for the start of a sentence.
pub fn p_text(p: f64) -> String {
    if p < 0.0001 {
        "p is below 0.0001".into()
    } else {
        ["p = ", &fmt_fixed4(p)].concat()
    }
}

/// One linear panel.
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

/// Two panels: side by side on a wide plot, stacked on a narrow one.
pub fn plot(title: &str, axes: (&str, &str), size: (f64, f64), panels: Vec<PanelSpec>) -> PlotIr {
    compile_plot(&PlotSpec {
        title: title.into(),
        x_label: axes.0.into(),
        y_label: axes.1.into(),
        width: size.0,
        height: size.1,
        facet: FacetWrap {
            cols: if size.0 < 540.0 { 1 } else { 2 },
            gap_x: 10.0,
            gap_y: 10.0,
        },
        panels,
    })
}

/// A dashed line from one point to another.
pub fn dash(from: (f64, f64), to: (f64, f64), color: Color) -> Layer {
    Layer::segments(
        vec![from.0],
        vec![from.1],
        vec![to.0],
        vec![to.1],
        color,
        true,
    )
}

/// A short label whose left end is at `(x, y)`.
pub fn label(x: f64, y: f64, text: &str, color: Color) -> Layer {
    Layer::text(vec![x], vec![y], vec![text.into()], color)
}

/// Bars of equal `width`, the first starting at `x0`, with these heights.
pub fn bars(x0: f64, width: f64, heights: &[f64], color: Color) -> Layer {
    let at = |i: usize| x0 + width * i as f64;
    let mut l = Layer::points(
        (0..heights.len()).map(at).collect(),
        vec![0.0; heights.len()],
        color,
    );
    l.mark = MarkKind::Rect;
    l.x2s = (1..=heights.len()).map(at).collect();
    l.y2s = heights.to_vec();
    l
}

/// A step curve that holds each value until the next `x`, as Kaplan-Meier curves are drawn.
pub fn steps(points: &[(f64, f64)], end: f64, color: Color) -> Layer {
    let (mut xs, mut ys) = (Vec::new(), Vec::new());
    for &(x, y) in points {
        if let Some(&last) = ys.last() {
            xs.push(x);
            ys.push(last);
        }
        xs.push(x);
        ys.push(y);
    }
    if let Some(&last) = ys.last() {
        xs.push(end);
        ys.push(last);
    }
    Layer::path(xs, ys, color)
}

/// What a notebook worked out, before it is wrapped in a frame.
pub struct Draft<'a> {
    pub code: &'a str,
    pub spec: String,
    pub plot: PlotIr,
    pub headers: &'a [&'a str],
    pub rows: Vec<Vec<String>>,
    pub ok: bool,
    pub claim: String,
}

/// Wrap a draft in the frame the page shows.
pub fn frame(d: Draft) -> NotebookFrame {
    let verdict = if d.ok { "OK: " } else { "FALSIFIED: " };
    let msg = [verdict, &d.claim].concat();
    let telemetry = [d.code, " | digest=", &d.plot.digest_hex(), " | ", &msg].concat();
    NotebookFrame {
        plot: d.plot,
        table_headers: d.headers.iter().map(|h| (*h).into()).collect(),
        table_rows: d.rows,
        assertion_ok: d.ok,
        assertion_msg: msg,
        telemetry,
        canonical_spec: d.spec,
        heatmap_rgba: None,
    }
}

/// Standard normal distribution function (Abramowitz & Stegun 26.2.17, error below 7.5e-8).
pub fn normal_cdf(z: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * z.abs());
    let poly = t
        * (0.319_381_530
            + t * (-0.356_563_782
                + t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429))));
    let tail = 0.398_942_280_401 * (-0.5 * z * z).exp() * poly;
    if z < 0.0 {
        tail
    } else {
        1.0 - tail
    }
}

/// The `z` with `normal_cdf(z) = p`, found by halving `[-8, 8]`.
pub fn normal_quantile(p: f64) -> f64 {
    let (mut lo, mut hi) = (-8.0, 8.0);
    for _ in 0..50 {
        let mid = 0.5 * (lo + hi);
        if normal_cdf(mid) < p {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    0.5 * (lo + hi)
}

#[cfg(test)]
mod tests {
    use super::*;

    const F: [Field; 2] = [
        Field::whole("n", 1.0, 9.0, 4.0),
        Field::fixed2("a", 0.0, 1.0, 0.25),
    ];

    #[test]
    fn specs_are_read_checked_and_written_back() {
        assert_eq!(parse("", &F), Ok([4.0, 0.25]));
        let values = parse("a=0.5;n=7", &F).unwrap();
        assert_eq!(spec_of(&values, &F), "n=7\na=0.50");
        assert_eq!(parse("n=2.6", &F).unwrap()[0], 3.0);
        for (bad, why) in [
            ("b=1", "unknown parameter b"),
            ("n=x", "n needs a number"),
            ("n=0", "n must be from 1 to 9"),
            ("a=1.01", "a must be from 0.00 to 1.00"),
            ("a", "expected key=val"),
        ] {
            assert_eq!(parse(bad, &F), Err(why.to_string()));
        }
    }

    /// Printed tables: Phi(1) = .8413, Phi(1.96) = .9750, and z(.80) = .8416.
    #[test]
    fn normal_matches_printed_tables() {
        for (z, p) in [(0.0, 0.5), (1.0, 0.841_345), (1.96, 0.975_002)] {
            assert!((normal_cdf(z) - p).abs() < 1e-5);
            assert!((normal_cdf(-z) - (1.0 - p)).abs() < 1e-5);
        }
        for (p, z) in [(0.975, 1.959_964), (0.8, 0.841_621), (0.05, -1.644_854)] {
            assert!((normal_quantile(p) - z).abs() < 1e-5);
        }
    }

    #[test]
    fn small_builders_do_what_they_say() {
        let (n, a) = (
            Field::whole("n", 1.0, 9.0, 4.0),
            Field::fixed2("a", 0.0, 1.0, 0.25),
        );
        assert_eq!((n.show(4.0), a.show(0.25)), ("4".into(), "0.25".into()));
        assert_eq!(int(12.4), "12");
        assert_eq!(p_text(0.1), "p = 0.1000");
        assert_eq!(p_text(0.00001), "p is below 0.0001");
        let l = steps(&[(0.0, 1.0), (2.0, 0.5)], 3.0, gg_core::BLUE);
        assert_eq!(l.xs, [0.0, 2.0, 2.0, 3.0]);
        assert_eq!(l.ys, [1.0, 1.0, 0.5, 0.5]);
        assert!(steps(&[], 1.0, gg_core::BLUE).xs.is_empty());
        let none = SelectionMask::empty(3);
        assert!(keeps(&none, 0));
    }
}

/// Button and control checks shared by `N07-N10`, run on the same controller the page uses.
#[cfg(test)]
pub(crate) mod bench {
    use super::*;
    use crate::colab::NotebookController;
    use crate::NotebookId;

    fn open(id: NotebookId, w: f64, h: f64) -> NotebookController {
        NotebookController::new(id, w, h, "d".into(), "w".into(), "g".into())
    }

    fn check_buttons(id: NotebookId) {
        let mut c = open(id, 640.0, 380.0);
        assert!(c.frame.assertion_ok, "{}", c.frame.assertion_msg);
        let first = c.frame.plot.clone();
        c.cycle_scenario();
        assert!(c.frame.assertion_ok, "{}", c.frame.assertion_msg);
        assert_ne!(c.frame.plot, first);
        c.cycle_scenario();
        assert_eq!(c.frame.plot, first);

        c.commit_brush(100.0, 20.0, 300.0, 140.0);
        assert_ne!(c.frame.plot, first, "{id:?}: brushing changed nothing");
        c.falsify();
        assert!(c.frame.assertion_msg.starts_with("FALSIFIED: "));
        c.repair();
        assert!(c.frame.assertion_ok);
        c.falsify();
        assert!(!c.frame.assertion_ok, "{}", c.frame.assertion_msg);
        assert_ne!(c.frame.plot, first);
        c.repair();
        assert_eq!(c.frame.plot, first);
        assert!(c.apply_spec("no_equals_sign").is_err());

        let mut wide = open(id, 900.0, 380.0);
        wide.resize(343.0, 460.0);
        assert_eq!(wide.frame.plot, open(id, 343.0, 460.0).frame.plot);
    }

    fn check_controls(id: NotebookId, fields: &[Field]) {
        for f in fields {
            let mut c = open(id, 640.0, 380.0);
            let first = c.frame.plot.clone();
            let moved = [f.lo, f.hi].iter().any(|v| {
                c.set_param_value(f.key, &f.show(*v), 1.0).unwrap();
                c.frame.plot != first
            });
            assert!(moved, "{id:?}: {} changes nothing", f.key);
        }
    }

    /// Every button and control of notebook `code` does something the reader can see.
    pub(crate) fn check<const N: usize>(code: &str, fields: &[Field; N]) {
        let id = NotebookId::from_attr(code).unwrap();
        let defaults = core::array::from_fn(|i| fields[i].default);
        assert_eq!(id.default_spec(), spec_of(&defaults, fields));
        check_buttons(id);
        check_controls(id, fields);
    }
}
