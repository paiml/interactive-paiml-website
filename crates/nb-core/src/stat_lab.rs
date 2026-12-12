//! Statistics notebooks (`N07-N10`), part a: `key=val` params, brush filter, p-value text, normal.

use crate::dag::SelectionMask;
use crate::fmt::{fmt_fixed2, fmt_fixed4, parse_f64_decimal, parse_kv_pairs};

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
    let s = fmt_fixed2(v.round());
    s[..s.len() - 3].into()
}

/// Read a `key=val` spec: a missing key keeps its default; an unknown or repeated key is an error.
pub fn parse<const N: usize>(spec: &str, fields: &[Field; N]) -> Result<[f64; N], String> {
    let mut out = core::array::from_fn(|i| fields[i].default);
    let mut seen = [false; N];
    for (key, val) in parse_kv_pairs(spec)? {
        let Some(i) = fields.iter().position(|f| f.key == key) else {
            return Err(["unknown parameter ", &key].concat());
        };
        if seen[i] {
            return Err(["duplicate parameter ", &key].concat());
        }
        seen[i] = true;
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

/// Standard normal distribution function (Abramowitz & Stegun 26.2.17, error below 7.5e-8).
pub fn normal_cdf(z: f64) -> f64 {
    let t = 1.0 / (1.0 + 0.231_641_9 * z.abs());
    let inner = t * (1.781_477_937 + t * (-1.821_255_978 + t * 1.330_274_429));
    let poly = t * (0.319_381_530 + t * (-0.356_563_782 + inner));
    let tail = 0.398_942_280_401 * (-0.5 * z * z).exp() * poly;
    if z < 0.0 {
        tail
    } else {
        1.0 - tail
    }
}

/// The `z` with `normal_cdf(z) = p`, found by halving `[-8, 8]`.
///
/// Domain `(0, 1)`, NaN outside it; accuracy follows `normal_cdf`; `p` below 6e-16 clamps to -8.
pub fn normal_quantile(p: f64) -> f64 {
    if !(p > 0.0 && p < 1.0) {
        return f64::NAN;
    }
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
            ("n=2;n=9", "duplicate parameter n"),
        ] {
            assert_eq!(parse(bad, &F), Err(why.to_string()));
        }
    }

    #[test]
    fn small_helpers_do_what_they_say() {
        assert_eq!(Field::whole("n", 1.0, 9.0, 4.0).show(4.0), "4");
        assert_eq!(Field::fixed2("a", 0.0, 1.0, 0.25).show(0.25), "0.25");
        assert_eq!(int(12.4), "12");
        assert_eq!(p_text(0.1), "p = 0.1000");
        assert_eq!(p_text(0.00001), "p is below 0.0001");
        assert!(keeps(&SelectionMask::empty(3), 0));
        let mut brushed = SelectionMask::empty(3);
        brushed.select(1);
        assert!(!keeps(&brushed, 0) && keeps(&brushed, 1));
    }

    #[test]
    fn normal_tables_domain_and_tails() {
        for (z, p) in [(0.0, 0.5), (1.0, 0.841_345), (1.96, 0.975_002)] {
            assert!((normal_cdf(z) - p).abs() < 1e-5);
            assert!((normal_cdf(-z) - (1.0 - p)).abs() < 1e-5);
        }
        for (p, z) in [(0.975, 1.959_964), (0.8, 0.841_621), (0.05, -1.644_854)] {
            assert!((normal_quantile(p) - z).abs() < 1e-5);
        }
        for p in [0.0, 1.0, f64::NAN, -0.1, 1.5] {
            assert!(normal_quantile(p).is_nan(), "p = {p}");
        }
        assert!((normal_quantile(1e-20) + 8.0).abs() < 1e-9);
        for p in [0.001, 0.999] {
            assert!((normal_cdf(normal_quantile(p)) - p).abs() < 1e-7, "p = {p}");
        }
    }
}

/// Button and control checks shared by the statistics notebooks, run on the controller the page uses.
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

#[cfg(test)]
mod rounding_and_boundary_pins {
    use super::*;

    #[test]
    fn fixed2_read_rounds_half_away_from_zero() {
        let fields = [Field::fixed2("a", 0.0, 1.0, 0.25)];
        assert_eq!(parse("a=0.125", &fields).unwrap()[0], 0.13);
        assert_eq!(parse("a=0.124", &fields).unwrap()[0], 0.12);
    }

    #[test]
    fn int_rounds_half_away_from_zero() {
        assert_eq!(int(2.5), "3");
        assert_eq!(int(0.4), "0");
    }

    #[test]
    fn p_text_threshold_is_strict_below() {
        assert_eq!(p_text(1e-4), "p = 0.0001");
        assert_eq!(p_text(9.999e-5), "p is below 0.0001");
    }
}
