//! Data-driven model descriptors: every simulation in the pack is four parameters, a set of
//! presets, a contract check and two chart panels.

use crate::common::{
    fmt_fixed2, fmt_fixed4, in_closed, parse_kv_pairs, quantize_4, reject_unknown_keys, req_f64,
};
use crate::{ppp, tax, tips};

pub type Params = [f64; 4];

/// One slider-backed model parameter.
pub struct ParamDef {
    pub key: &'static str,
    pub label: &'static str,
    pub lo: f64,
    pub hi: f64,
    pub step: f64,
    pub int: bool,
}

impl ParamDef {
    /// Value as shown beside its slider.
    pub fn show(&self, v: f64) -> String {
        if self.int {
            (v.round() as i64).to_string()
        } else {
            fmt_fixed2(v)
        }
    }

    fn spec_value(&self, v: f64) -> String {
        if self.int && v.fract() == 0.0 {
            self.show(v)
        } else {
            fmt_fixed4(v)
        }
    }

    pub fn valid(&self, v: f64) -> bool {
        in_closed(v, self.lo, self.hi) && (!self.int || v.fract() == 0.0)
    }

    fn repair(&self, v: f64, fallback: f64) -> f64 {
        if !v.is_finite() {
            return fallback;
        }
        let c = v.clamp(self.lo, self.hi);
        if self.int {
            c.round()
        } else {
            quantize_4(c)
        }
    }
}

/// Palette role of a chart mark.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ink {
    Accent,
    Green,
    Blue,
    Coral,
    Text,
    Muted,
}

pub struct Line {
    pub ink: Ink,
    pub width: f64,
    pub pts: Vec<(f64, f64)>,
}

pub struct Bar {
    pub ink: Ink,
    pub x0: f64,
    pub x1: f64,
    pub y: f64,
}

/// One chart panel in data coordinates.
pub struct Panel {
    pub title: String,
    pub legend: &'static str,
    pub x: (f64, f64),
    pub y: (f64, f64),
    pub lines: Vec<Line>,
    pub bars: Vec<Bar>,
    pub marks: Vec<(Ink, f64, f64)>,
}

/// A vertical line across a panel's whole height.
pub fn upright(ink: Ink, width: f64, x: f64, y: (f64, f64)) -> Line {
    Line {
        ink,
        width,
        pts: vec![(x, y.0), (x, y.1)],
    }
}

/// Sample `f` at `n + 1` evenly spaced points of `[lo, hi]`.
pub fn sample(ink: Ink, width: f64, lo: f64, hi: f64, f: impl Fn(f64) -> f64) -> Line {
    let n = 96;
    let pts = (0..=n)
        .map(|i| lo + (hi - lo) * f64::from(i) / f64::from(n))
        .map(|x| (x, f(x)))
        .collect();
    Line { ink, width, pts }
}

/// `(invariant text, metric text)` when the contract holds.
pub type Verdict = Result<(String, String), String>;

pub struct ModelDef {
    pub id: &'static str,
    pub slug: &'static str,
    pub hud: &'static str,
    pub select_label: &'static str,
    pub params: [ParamDef; 4],
    pub regimes: [(&'static str, Params); 5],
    pub falsify: Params,
    /// Contract check for in-range parameters.
    pub solve: fn(&Params) -> Verdict,
    /// Model-specific repair after range repair.
    pub settle: fn(&mut Params),
    /// Charts for repaired parameters and an animation cursor in `[0, 1]`.
    pub panels: fn(&Params, f64) -> [Panel; 2],
}

pub static MODELS: [ModelDef; 3] = [ppp::MODEL, tips::MODEL, tax::MODEL];

impl ModelDef {
    /// Find a model by its `data-sim-preset` attribute (either separator).
    pub fn find(attr: &str) -> Option<&'static ModelDef> {
        let slug = attr.trim().replace('_', "-");
        MODELS.iter().find(|m| m.slug == slug)
    }

    pub fn to_spec(&self, p: &Params) -> String {
        let rows: Vec<String> = self
            .params
            .iter()
            .zip(p)
            .map(|(d, v)| format!("{}={}", d.key, d.spec_value(*v)))
            .collect();
        rows.join("\n")
    }

    pub fn from_spec(&self, raw: &str) -> Result<Params, String> {
        let pairs = parse_kv_pairs(raw)?;
        let keys: Vec<&str> = self.params.iter().map(|d| d.key).collect();
        reject_unknown_keys(&pairs, &keys)?;
        let mut out = [0.0; 4];
        for (slot, key) in out.iter_mut().zip(keys) {
            *slot = req_f64(&pairs, key)?;
        }
        Ok(out)
    }

    pub fn check(&self, p: &Params) -> Verdict {
        for (d, v) in self.params.iter().zip(p) {
            if !d.valid(*v) {
                let kind = if d.int { " whole" } else { "" };
                return Err(format!(
                    "{} must be{kind} {}..{}",
                    d.key,
                    d.show(d.lo),
                    d.show(d.hi)
                ));
            }
        }
        (self.solve)(p)
    }

    /// Project any parameters back onto the valid domain.
    pub fn repair(&self, p: &Params) -> Params {
        let mut out = *p;
        for (i, d) in self.params.iter().enumerate() {
            out[i] = d.repair(p[i], self.regimes[0].1[i]);
        }
        (self.settle)(&mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_holds_on_presets_fails_on_falsify_and_repairs() {
        assert_eq!(MODELS.each_ref().map(|m| m.id), ["f19", "f23", "f28"]);
        for m in &MODELS {
            assert!(m.hud.contains(&m.id.to_uppercase()));
            let attr = m.slug.replace('-', "_");
            assert_eq!(ModelDef::find(&attr).map(|f| f.id), Some(m.id));
            for (label, p) in &m.regimes {
                assert!(label.len() <= 40, "{label}");
                let (inv, met) = m.check(p).expect(label);
                assert!(inv.starts_with("OK: "), "{inv}");
                assert!(inv.is_ascii() && met.is_ascii());
                assert!(inv.len() <= 89 && met.len() <= 97, "{inv} / {met}");
                assert_eq!(m.from_spec(&m.to_spec(p)).as_ref(), Ok(p));
                assert_eq!(&m.repair(p), p, "a valid preset is its own repair");
                for (d, v) in m.params.iter().zip(p) {
                    let ticks = (v - d.lo) / d.step;
                    assert!((ticks - ticks.round()).abs() < 1e-9, "{label}: {}", d.key);
                }
            }
            assert!(m.check(&m.falsify).is_err());
            assert!(m.check(&m.repair(&m.falsify)).is_ok());
            assert_eq!(m.repair(&[f64::NAN; 4]), m.regimes[0].1);
        }
        assert!(ModelDef::find("other").is_none());
    }

    #[test]
    fn every_corner_of_every_domain_holds_and_draws_finite_charts() {
        for m in &MODELS {
            for mask in 0..81_usize {
                let mut p = [0.0; 4];
                for (i, d) in m.params.iter().enumerate() {
                    let mid = d.lo + (d.hi - d.lo) / 2.0;
                    p[i] = [d.lo, mid, d.hi][mask / 3_usize.pow(i as u32) % 3];
                }
                let p = m.repair(&p);
                m.check(&p).expect("every repaired point holds");
                for cursor in [0.0, 0.4, 1.0] {
                    for panel in (m.panels)(&p, cursor) {
                        assert_panel_drawable(&panel);
                    }
                }
            }
        }
    }

    fn assert_panel_drawable(panel: &Panel) {
        assert!(panel.title.is_ascii() && panel.title.len() <= 97);
        assert!(panel.legend.is_ascii() && panel.legend.len() <= 97);
        assert!(panel.x.1 > panel.x.0 && panel.y.1 > panel.y.0);
        assert_points_drawable(panel);
        for b in &panel.bars {
            assert!(b.x1 > b.x0 && !b.y.is_nan());
        }
    }

    fn assert_points_drawable(panel: &Panel) {
        for (_, x, y) in &panel.marks {
            assert!(x.is_finite() && y.is_finite(), "{}", panel.title);
        }
        for (x, y) in panel.lines.iter().flat_map(|l| &l.pts) {
            assert!(x.is_finite() && !y.is_nan(), "{}", panel.title);
        }
    }

    #[test]
    fn specs_reject_bad_input_and_fractional_whole_numbers() {
        let m = &MODELS[1];
        assert!(m.from_spec("unknown=1").is_err());
        assert!(m.from_spec("nominal_pct=4.0").is_err());
        assert!(m.from_spec("broken").is_err());
        let half = [4.0, 1.5, 3.0, 10.5];
        assert!(m.to_spec(&half).contains("years=10.5000"));
        assert_eq!(m.check(&half), Err("years must be whole 1..30".to_string()));
        assert_eq!(m.repair(&half)[3], 11.0);
        assert_eq!(Ink::Accent, Ink::Accent);
    }
}

#[cfg(test)]
mod valid_edges {
    use super::*;

    #[test]
    fn nominal_accepts_0_to_15_inclusive_and_fractions() {
        let p = &MODELS[1].params;
        assert!(p[0].valid(0.0) && p[0].valid(15.0) && p[0].valid(4.25));
        assert!(!p[0].valid(-0.01) && !p[0].valid(15.01));
    }

    #[test]
    fn real_accepts_minus3_to_8_inclusive() {
        let p = &MODELS[1].params;
        assert!(p[1].valid(-3.0) && p[1].valid(8.0));
        assert!(!p[1].valid(-3.01) && !p[1].valid(8.01));
    }

    #[test]
    fn years_accepts_whole_1_to_30_only() {
        let p = &MODELS[1].params;
        assert!(p[3].valid(1.0) && p[3].valid(30.0));
        assert!(!p[3].valid(0.0) && !p[3].valid(31.0));
        assert!(!p[3].valid(10.5) && !p[3].valid(30.5));
    }
}
