//! Data-driven model descriptors: every simulation in the pack is five parameters, a set of
//! presets, a contract check and two chart panels.

use crate::common::{
    fmt_fixed2, fmt_fixed4, in_closed, parse_kv_pairs, quantize_4, reject_unknown_keys, req_f64,
};
use crate::{averaging, premium, rebalance};

/// Parameters per model.
pub const N: usize = 5;
pub type Params = [f64; N];

/// One slider-backed model parameter.
pub struct ParamDef {
    pub key: &'static str,
    pub label: &'static str,
    pub lo: f64,
    pub hi: f64,
    pub step: f64,
    pub int: bool,
}

/// A whole-number parameter.
pub const fn num(key: &'static str, label: &'static str, lo: f64, hi: f64, step: f64) -> ParamDef {
    ParamDef {
        key,
        label,
        lo,
        hi,
        step,
        int: true,
    }
}

/// A real-valued parameter.
pub const fn real(key: &'static str, label: &'static str, lo: f64, hi: f64, step: f64) -> ParamDef {
    ParamDef {
        int: false,
        ..num(key, label, lo, hi, step)
    }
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

impl Line {
    /// A line through `ys` at x = 0, 1, 2, ...
    pub fn steps(ink: Ink, width: f64, ys: &[f64]) -> Self {
        let pts = ys.iter().enumerate().map(|(i, y)| (i as f64, *y)).collect();
        Self { ink, width, pts }
    }

    /// A thin horizontal rule.
    pub fn rule(x0: f64, x1: f64, y: f64) -> Self {
        Self {
            ink: Ink::Muted,
            width: 1.0,
            pts: vec![(x0, y), (x1, y)],
        }
    }

    /// Height of the drawn line at `x`.
    pub fn at(&self, x: f64) -> f64 {
        let last = self.pts[self.pts.len() - 1].1;
        self.pts.windows(2).find(|w| x <= w[1].0).map_or(last, |w| {
            let part = (x - w[0].0) / (w[1].0 - w[0].0);
            w[0].1 * (1.0 - part) + w[1].1 * part
        })
    }
}

pub struct Bar {
    pub ink: Ink,
    pub x0: f64,
    pub x1: f64,
    pub base: f64,
    pub y: f64,
}

/// One bar per value in order, green above zero and coral below.
pub fn rank_bars(sorted: &[f64]) -> Vec<Bar> {
    sorted
        .iter()
        .enumerate()
        .map(|(i, y)| Bar {
            ink: if *y < 0.0 { Ink::Coral } else { Ink::Green },
            x0: i as f64,
            x1: i as f64 + 0.75,
            base: 0.0,
            y: *y,
        })
        .collect()
}

/// Y range that fits every sorted value, at least `floor` either side of zero.
pub fn rank_range(sorted: &[f64], floor: f64) -> (f64, f64) {
    let (lo, hi) = (sorted[0], sorted[sorted.len() - 1]);
    (lo.min(-floor) * 1.1, hi.max(floor) * 1.1)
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
    /// Centred captions under the plot: `(x, text)`.
    pub labels: Vec<(f64, String)>,
}

/// `(invariant text, metric text)` when the contract holds.
pub type Verdict = Result<(String, String), String>;

pub struct ModelDef {
    pub id: &'static str,
    pub slug: &'static str,
    pub hud: &'static str,
    pub select_label: &'static str,
    pub params: [ParamDef; N],
    pub regimes: [(&'static str, Params); 5],
    pub falsify: Params,
    /// Contract check for in-range parameters.
    pub solve: fn(&Params) -> Verdict,
    /// Charts for repaired parameters and an animation cursor in `[0, 1]`.
    pub panels: fn(&Params, f64) -> [Panel; 2],
}

pub static MODELS: [ModelDef; 3] = [averaging::MODEL, premium::MODEL, rebalance::MODEL];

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
        let mut out = [0.0; N];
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
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_holds_on_presets_fails_on_falsify_and_repairs() {
        for (id, m) in ["f18", "f22", "f24"].iter().zip(&MODELS) {
            assert_eq!(m.id, *id);
            assert!(m.hud.contains(&m.id.to_uppercase()));
            let attr = m.slug.replace('-', "_");
            assert_eq!(ModelDef::find(&attr).map(|f| f.id), Some(m.id));
            for (label, p) in &m.regimes {
                assert!(label.len() <= 40, "{label}");
                let (inv, met) = m.check(p).expect(label);
                assert!(inv.starts_with("OK: "), "{inv}");
                assert_eq!(m.from_spec(&m.to_spec(p)).as_ref(), Ok(p));
                assert_eq!(&m.repair(p), p, "a valid preset is its own repair");
                assert!(!met.is_empty());
            }
            assert!(m.check(&m.falsify).is_err());
            assert!(m.check(&m.repair(&m.falsify)).is_ok());
            assert_eq!(m.repair(&[f64::NAN; N]), m.regimes[0].1);
        }
        assert!(ModelDef::find("other").is_none());
    }

    #[test]
    fn every_corner_of_every_domain_holds_and_nothing_is_clipped() {
        for m in &MODELS {
            for mask in 0..3_usize.pow(N as u32) {
                let mut p = [0.0; N];
                for (i, d) in m.params.iter().enumerate() {
                    let mid = d.lo + (d.hi - d.lo) / 2.0;
                    p[i] = [d.lo, mid, d.hi][mask / 3_usize.pow(i as u32) % 3];
                }
                let p = m.repair(&p);
                let (inv, met) = m.check(&p).expect("every repaired point holds");
                assert!(inv.is_ascii() && met.is_ascii());
                assert!(inv.len() <= 89 && met.len() <= 97, "{inv} / {met}");
                for panel in [0.0, 0.4, 1.0].iter().flat_map(|c| (m.panels)(&p, *c)) {
                    assert_text_fits(&panel);
                    assert_inside(&panel);
                }
            }
        }
    }

    fn assert_text_fits(panel: &Panel) {
        assert!(
            panel.title.is_ascii() && panel.title.len() <= 95,
            "{}",
            panel.title
        );
        assert!(panel.legend.is_ascii() && panel.legend.len() <= 95);
        let room = 95 / panel.labels.len().max(1);
        for (_, text) in &panel.labels {
            assert!(text.is_ascii() && text.len() <= room, "{text}");
        }
    }

    /// Every drawn point must lie in the panel's range, where the renderer does not clamp it.
    fn assert_inside(panel: &Panel) {
        assert!(panel.x.1 > panel.x.0 && panel.y.1 > panel.y.0);
        let bars = panel
            .bars
            .iter()
            .flat_map(|b| [(b.x0, b.base), (b.x1, b.y)]);
        let labels = panel.labels.iter().map(|(x, _)| (*x, panel.y.0));
        let lines = panel.lines.iter().flat_map(|l| l.pts.iter().copied());
        let marks = panel.marks.iter().map(|m| (m.1, m.2));
        for (x, y) in lines.chain(marks).chain(bars).chain(labels) {
            assert!(
                in_closed(x, panel.x.0, panel.x.1) && in_closed(y, panel.y.0, panel.y.1),
                "{}: ({x}, {y})",
                panel.title
            );
        }
    }

    #[test]
    fn specs_reject_bad_input_and_fractional_whole_numbers() {
        let m = &MODELS[0];
        assert!(m.from_spec("unknown=1").is_err());
        assert!(m.from_spec("buys=4").is_err());
        assert!(m.from_spec("broken").is_err());
        let half = [12.5, 7.0, 16.0, 3.0, 1.0];
        assert!(m.to_spec(&half).contains("buys=12.5000"));
        assert_eq!(m.check(&half), Err("buys must be whole 1..36".to_string()));
        assert_eq!(m.repair(&half)[0], 13.0);
    }

    /// The model tables build these at compile time, so call them at run time here.
    #[test]
    fn whole_and_real_parameters_show_accept_and_repair_differently() {
        let hi = std::hint::black_box(9.0);
        let (whole, part) = (
            num("w", "Whole", 1.0, hi, 1.0),
            real("r", "Real", 1.0, hi, 0.5),
        );
        assert_eq!((whole.key, whole.label, whole.step), ("w", "Whole", 1.0));
        assert_eq!((part.key, part.label, part.step), ("r", "Real", 0.5));
        assert_eq!(
            (whole.show(2.0), part.show(2.5)),
            ("2".into(), "2.50".into())
        );
        assert!(!whole.valid(2.5) && part.valid(2.5) && !part.valid(9.5));
        assert_eq!((whole.repair(2.5, 1.0), part.repair(2.5, 1.0)), (3.0, 2.5));
    }

    #[test]
    fn lines_bars_and_ranges() {
        let line = Line::steps(Ink::Text, 1.0, &[10.0, 20.0, 0.0]);
        assert_eq!(line.at(0.0), 10.0);
        assert_eq!(line.at(0.5), 15.0);
        assert_eq!(line.at(2.0), 0.0);
        assert_eq!(line.at(9.0), 0.0);
        assert_eq!(Line::rule(0.0, 2.0, 1.0).at(1.0), 1.0);
        let bars = rank_bars(&[-2.0, 3.0]);
        assert_eq!((bars[0].ink, bars[1].ink), (Ink::Coral, Ink::Green));
        let (lo, hi) = rank_range(&[-2.0, 0.5], 1.0);
        assert!((lo + 2.2).abs() < 1e-12 && (hi - 1.1).abs() < 1e-12);
    }
}

#[cfg(test)]
mod rank_range_floor_pins {
    use super::rank_range;

    /// Low side: the floor (-1.0) dominates the data (-0.95), so the floor sets the bound.
    #[test]
    fn floor_sets_low_bound_when_data_is_inside_it() {
        let (low, high) = rank_range(&[-0.95, 2.0], 1.0);
        assert!((low + 1.1).abs() < 1e-9);
        assert!((high - 2.2).abs() < 1e-9);
    }

    /// Low side: the data (-1.05) dominates the floor (-1.0), so the data sets the bound.
    #[test]
    fn data_sets_low_bound_when_it_is_past_the_floor() {
        let (low, high) = rank_range(&[-1.05, 2.0], 1.0);
        assert!((low + 1.155).abs() < 1e-9);
        assert!((high - 2.2).abs() < 1e-9);
    }
}
