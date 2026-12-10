//! Data-driven model descriptors: every simulation in the pack is four parameters, a set of
//! presets, a contract check and two chart panels.

use crate::common::{
    fmt_fixed2, fmt_fixed4, in_closed, parse_kv_pairs, quantize_4, reject_unknown_keys, req_f64,
};
use crate::{bank, cagan, drag};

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

/// A square marker at a data point, `half` pixels from its centre to its edge.
pub struct Mark {
    pub ink: Ink,
    pub x: f64,
    pub y: f64,
    pub half: f64,
    pub hollow: bool,
}

impl Mark {
    const fn filled(ink: Ink, x: f64, y: f64, half: f64) -> Self {
        Self {
            ink,
            x,
            y,
            half,
            hollow: false,
        }
    }

    /// The small animated cursor.
    pub const fn dot(x: f64, y: f64) -> Self {
        Self::filled(Ink::Text, x, y, 2.5)
    }

    /// A point the model works out.
    pub const fn spot(ink: Ink, x: f64, y: f64) -> Self {
        Self::filled(ink, x, y, 4.5)
    }

    /// A smaller point that can sit on top of a spot without hiding it.
    pub const fn pip(ink: Ink, x: f64, y: f64) -> Self {
        Self::filled(ink, x, y, 2.5)
    }

    /// The reader's own setting, hollow so that it never covers another mark.
    pub const fn ring(x: f64, y: f64) -> Self {
        Self {
            hollow: true,
            ..Self::filled(Ink::Accent, x, y, 6.5)
        }
    }
}

/// A `0..top` axis with room above and below for whole marks.
pub fn padded(top: f64) -> (f64, f64) {
    (-0.08 * top, 1.08 * top)
}

/// One chart panel in data coordinates.
pub struct Panel {
    pub title: String,
    pub legend: &'static str,
    pub x: (f64, f64),
    pub y: (f64, f64),
    pub lines: Vec<Line>,
    pub marks: Vec<Mark>,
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

pub static MODELS: [ModelDef; 3] = [drag::MODEL, bank::MODEL, cagan::MODEL];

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
        for (m, id) in MODELS.iter().zip(["f20", "f25", "f26"]) {
            assert_eq!(m.id, id);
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
                let (inv, met) = m.check(&p).expect("every repaired point holds");
                assert!(inv.len() <= 89 && met.len() <= 97, "{inv} / {met}");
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
        // The renderer clamps to the axes, so a point outside them would be drawn in a wrong place.
        let line_pts = panel.lines.iter().flat_map(|l| l.pts.iter().copied());
        let mark_pts = panel.marks.iter().map(|m| (m.x, m.y));
        for (x, y) in line_pts.chain(mark_pts) {
            let on =
                in_closed(x, panel.x.0, panel.x.1 + 1e-9) && in_closed(y, panel.y.0, panel.y.1);
            assert!(on, "({x}, {y}) is off the chart: {}", panel.title);
        }
    }

    #[test]
    fn the_readers_ring_is_always_drawn_and_hollow() {
        for m in &MODELS {
            for (_, p) in &m.regimes {
                let panels = (m.panels)(p, 0.5);
                assert!(panels.iter().flat_map(|c| &c.marks).any(|k| k.hollow));
            }
        }
        let ring = Mark::ring(0.0, 0.0);
        assert!(ring.hollow && ring.half > Mark::spot(Ink::Blue, 0.0, 0.0).half);
        assert!(Mark::pip(Ink::Green, 0.0, 0.0).half < Mark::spot(Ink::Blue, 0.0, 0.0).half);
    }

    #[test]
    fn specs_reject_bad_input_and_fractional_whole_numbers() {
        let m = &MODELS[0];
        assert!(m.from_spec("unknown=1").is_err());
        assert!(m.from_spec("return_pct=4.0").is_err());
        assert!(m.from_spec("broken").is_err());
        let half = [7.0, 30.5, 24.0, 24.0];
        assert!(m.to_spec(&half).contains("years=30.5000"));
        assert_eq!(m.check(&half), Err("years must be whole 1..50".to_string()));
        assert_eq!(m.repair(&half)[1], 31.0);
        assert_eq!(Ink::Accent, Ink::Accent);
    }
}
