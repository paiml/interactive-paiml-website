//! N17 (`michaelis-menten-enzyme-kinetics`): the Puromycin reaction rates of Treloar (1974)
//! fitted two ways: least squares on the curve itself, and the Lineweaver-Burk straight line.

use crate::dag::SelectionMask;
use crate::nb_kit::{
    chosen, count, dashed, grid, join, line, number, panel, param, parse_params, plot, run, solve2,
    spec_string, Kernel, Param,
};
use crate::NotebookFrame;
use gg_core::{Layer, PanelSpec, PlotIr, BLUE, CORAL, GREEN, TEXT_MUTED};

/// `(concentration in ppm, rate in counts/min/min)`.
pub type Reading = (f64, f64);

/// Puromycin-treated enzyme (R `datasets::Puromycin`; Bates & Watts 1988, A1.3).
pub const TREATED: [Reading; 12] = [
    (0.02, 76.0),
    (0.02, 47.0),
    (0.06, 97.0),
    (0.06, 107.0),
    (0.11, 123.0),
    (0.11, 139.0),
    (0.22, 159.0),
    (0.22, 152.0),
    (0.56, 191.0),
    (0.56, 201.0),
    (1.10, 207.0),
    (1.10, 200.0),
];

/// Untreated enzyme, from the same table.
pub const UNTREATED: [Reading; 11] = [
    (0.02, 67.0),
    (0.02, 51.0),
    (0.06, 84.0),
    (0.06, 86.0),
    (0.11, 98.0),
    (0.11, 115.0),
    (0.22, 131.0),
    (0.22, 124.0),
    (0.56, 144.0),
    (0.56, 158.0),
    (1.10, 160.0),
];

const PARAMS: [Param; 4] = [
    param("state", 0.0, 0.0, 1.0, 0),
    param("low_scale", 1.0, 0.6, 2.0, 2),
    param("min_conc", 0.0, 0.0, 0.2, 2),
    param("view", 0.0, 0.0, 1.0, 0),
];

/// A fitted curve `rate = vmax * s / (km + s)`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Curve {
    pub vmax: f64,
    pub km: f64,
}

impl Curve {
    /// Rate at concentration `s`.
    pub fn rate(self, s: f64) -> f64 {
        self.vmax * s / (self.km + s)
    }

    /// Sum of squared misses.
    pub fn sse(self, data: &[Reading]) -> f64 {
        data.iter().map(|&(s, v)| (v - self.rate(s)).powi(2)).sum()
    }
}

/// Lineweaver-Burk: the straight line through `(1/s, 1/v)`.
pub fn lineweaver_burk(data: &[Reading]) -> Curve {
    let n = data.len() as f64;
    let (mut sx, mut sy, mut sxx, mut sxy) = (0.0, 0.0, 0.0, 0.0);
    for &(s, v) in data {
        let (x, y) = (1.0 / s, 1.0 / v);
        sx += x;
        sy += y;
        sxx += x * x;
        sxy += x * y;
    }
    let (slope, icept) = solve2(sxx, sx, n, sxy, sy).unwrap_or((0.0, sy / n));
    Curve {
        vmax: 1.0 / icept,
        km: slope / icept,
    }
}

/// Gauss-Newton least squares on the rates themselves, halving any step that overshoots.
pub fn direct_fit(data: &[Reading], start: Curve) -> Curve {
    let mut c = start;
    for _ in 0..30 {
        let (mut a, mut b, mut d, mut e, mut f) = (0.0, 0.0, 0.0, 0.0, 0.0);
        for &(s, v) in data {
            let gv = s / (c.km + s);
            let gk = -c.vmax * s / ((c.km + s) * (c.km + s));
            let r = v - c.rate(s);
            a += gv * gv;
            b += gv * gk;
            d += gk * gk;
            e += gv * r;
            f += gk * r;
        }
        let (dv, dk) = solve2(a, b, d, e, f).unwrap_or((0.0, 0.0));
        let mut step = 1.0;
        for _ in 0..20 {
            let next = Curve {
                vmax: c.vmax + step * dv,
                km: (c.km + step * dk).max(1e-4),
            };
            if next.sse(data) <= c.sse(data) {
                c = next;
                break;
            }
            step *= 0.5;
        }
    }
    c
}

/// The readings in use and both fits.
#[derive(Default)]
pub struct Model {
    data: Vec<Reading>,
    direct: Curve,
    burk: Curve,
}

struct Kinetics([Param; 4]);

fn curve_layer(c: Curve, color: gg_core::Color) -> Layer {
    let xs = grid(0.0, 1.2, 80);
    let ys = xs.iter().map(|&s| c.rate(s)).collect();
    Layer::path(xs, ys, color)
}

fn rates_panel(m: &Model) -> PanelSpec {
    let pts = Layer::points(
        m.data.iter().map(|d| d.0).collect(),
        m.data.iter().map(|d| d.1).collect(),
        BLUE,
    );
    panel(
        "Green: direct. Coral: straight line",
        (0.0, 1.2),
        (0.0, 250.0),
        vec![
            pts,
            curve_layer(m.direct, GREEN),
            dashed(curve_layer(m.burk, CORAL)),
        ],
    )
}

fn reciprocal_panel(m: &Model) -> PanelSpec {
    let pts = Layer::points(
        m.data.iter().map(|d| 1.0 / d.0).collect(),
        m.data.iter().map(|d| 1000.0 / d.1).collect(),
        BLUE,
    );
    let straight = |c: Curve, color| {
        let at = |x: f64| 1000.0 * (1.0 + c.km * x) / c.vmax;
        Layer::path(vec![0.0, 55.0], vec![at(0.0), at(55.0)], color)
    };
    panel(
        "1000/rate (up) vs 1/conc (across)",
        (0.0, 55.0),
        (0.0, 36.0),
        vec![
            pts,
            straight(m.direct, GREEN),
            dashed(straight(m.burk, CORAL)),
        ],
    )
}

fn residual_panel(m: &Model) -> PanelSpec {
    let misses = |c: Curve, color| {
        Layer::points(
            m.data.iter().map(|d| d.0).collect(),
            m.data.iter().map(|d| d.1 - c.rate(d.0)).collect(),
            color,
        )
    };
    panel(
        "Reading minus fit",
        (0.0, 1.2),
        (-40.0, 60.0),
        vec![
            line((0.0, 0.0), (1.2, 0.0), TEXT_MUTED),
            misses(m.burk, CORAL),
            misses(m.direct, GREEN),
        ],
    )
}

impl Kernel for Kinetics {
    type Model = Model;
    const CODE: &'static str = "N17";
    const HEADERS: &'static [&'static str] =
        &["Conc (ppm)", "Rate", "Direct fit", "Straight-line fit"];

    fn solve(&self, sel: &SelectionMask) -> Model {
        let [state, low_scale, min_conc, _] = self.0.map(|p| p.value);
        let table: &[Reading] = if state > 0.5 { &UNTREATED } else { &TREATED };
        let mut used = table.to_vec();
        used[1].1 *= low_scale;
        let data: Vec<Reading> = chosen(sel, used.len(), 4)
            .iter()
            .map(|&i| used[i])
            .filter(|d| d.0 >= min_conc - 1e-9)
            .collect();
        let data = if data.len() < 4 { used } else { data };
        let top = data.iter().map(|d| d.1).fold(0.0, f64::max);
        let start = Curve {
            vmax: top,
            km: 0.06,
        };
        Model {
            direct: direct_fit(&data, start),
            burk: lineweaver_burk(&data),
            data,
        }
    }

    fn plot(&self, m: &Model, size: (f64, f64)) -> PlotIr {
        let right = if self.0[3].value > 0.5 {
            residual_panel(m)
        } else {
            reciprocal_panel(m)
        };
        plot(
            "Enzyme speed against substrate",
            ("substrate, ppm", "rate, counts/min/min"),
            size,
            vec![rates_panel(m), right],
        )
    }

    fn rows(&self, m: &Model) -> Vec<Vec<String>> {
        let mut rows: Vec<Vec<String>> = m
            .data
            .iter()
            .map(|&(s, v)| {
                let fits = [m.direct.rate(s), m.burk.rate(s)];
                vec![
                    number(s, 2),
                    number(v, 2),
                    number(fits[0], 2),
                    number(fits[1], 2),
                ]
            })
            .collect();
        let pair = |name: &str, a: f64, b: f64, d: u8| {
            vec![name.into(), String::new(), number(a, d), number(b, d)]
        };
        rows.push(pair("Vmax", m.direct.vmax, m.burk.vmax, 2));
        rows.push(pair("Km", m.direct.km, m.burk.km, 3));
        rows.push(pair(
            "Squared error",
            m.direct.sse(&m.data),
            m.burk.sse(&m.data),
            2,
        ));
        rows
    }

    fn verdict(&self, m: &Model) -> (bool, String) {
        let off = 100.0 * (m.burk.vmax - m.direct.vmax).abs() / m.direct.vmax;
        let msg = join(&[
            "from ",
            &count(m.data.len()),
            " readings the straight line puts Vmax at ",
            &number(m.burk.vmax, 2),
            ", the direct fit at ",
            &number(m.direct.vmax, 2),
            ": ",
            &number(off, 2),
            "% apart (claim: at least 5%)",
        ]);
        (off >= 5.0, msg)
    }

    fn spec(&self) -> String {
        spec_string(&self.0)
    }
}

/// Evaluate N17 from its `key=val` spec.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    Ok(run(&Kinetics(parse_params(PARAMS, spec)?), sel, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: Curve = Curve {
        vmax: 200.0,
        km: 0.05,
    };

    fn full() -> SelectionMask {
        SelectionMask::all_selected(12)
    }

    /// Bates & Watts (1988), "Nonlinear Regression Analysis and Its Applications", treated
    /// Puromycin: least squares gives 212.7 and 0.0641; the straight line 195.8 and 0.0484.
    #[test]
    fn bates_watts_1988_puromycin() {
        let nls = direct_fit(&TREATED, START);
        assert!((nls.vmax - 212.7).abs() < 0.05, "{nls:?}");
        assert!((nls.km - 0.0641).abs() < 5e-5, "{nls:?}");
        let lb = lineweaver_burk(&TREATED);
        assert!((lb.vmax - 195.8).abs() < 0.05, "{lb:?}");
        assert!((lb.km - 0.0484).abs() < 5e-5, "{lb:?}");
    }

    /// Readings made from a known curve must give that curve back, both ways.
    #[test]
    fn noise_free_readings_give_the_curve_back() {
        let truth = Curve {
            vmax: 100.0,
            km: 0.2,
        };
        let data: Vec<Reading> = [0.1, 0.2, 0.4, 0.8]
            .iter()
            .map(|&s| (s, truth.rate(s)))
            .collect();
        for c in [direct_fit(&data, START), lineweaver_burk(&data)] {
            assert!(
                (c.vmax - 100.0).abs() < 1e-6 && (c.km - 0.2).abs() < 1e-8,
                "{c:?}"
            );
        }
        assert!((truth.rate(0.2) - 50.0).abs() < 1e-12);
    }

    /// The page's contract: the direct fit always has the smaller squared error, and on the
    /// readings as measured the straight line's Vmax is at least 5% off.
    #[test]
    fn straight_line_misses_vmax_until_the_faintest_readings_go() {
        for spec in [
            "",
            "state=1",
            "low_scale=2",
            "low_scale=0.6",
            "state=1\nlow_scale=0.6",
            "min_conc=0.2",
        ] {
            let m = Kinetics(parse_params(PARAMS, spec).unwrap()).solve(&full());
            assert!(m.direct.sse(&m.data) <= m.burk.sse(&m.data), "{spec}");
            assert!(m.burk.vmax > 0.0 && m.direct.vmax > 0.0, "{spec}");
        }
        for spec in ["", "state=1", "low_scale=1.6"] {
            let f = eval(spec, &full(), 640.0, 380.0).unwrap();
            assert!(f.assertion_ok, "{}", f.assertion_msg);
        }
        // Without the two faintest readings the two ways agree within 5%.
        for spec in ["min_conc=0.06", "low_scale=0.8"] {
            let f = eval(spec, &full(), 640.0, 380.0).unwrap();
            assert!(!f.assertion_ok, "{}", f.assertion_msg);
        }
        assert!(eval("state=2", &full(), 640.0, 380.0).is_err());
    }

    /// Brushing only the two lowest concentrations out of range still leaves a fit.
    #[test]
    fn narrow_brush_falls_back_to_every_reading() {
        let mut sel = SelectionMask::empty(12);
        (0..4).for_each(|i| sel.select(i));
        let f = eval("min_conc=0.2\nview=1", &sel, 375.0, 460.0).unwrap();
        assert_eq!(f.table_rows.len(), 15);
    }

    #[test]
    fn table_file_holds_these_readings() {
        let mut csv = String::from("conc_ppm,rate,state\n");
        for (name, data) in [("treated", &TREATED[..]), ("untreated", &UNTREATED[..])] {
            for &(s, v) in data {
                csv.push_str(&join(&[&number(s, 2), ",", &number(v, 0), ",", name, "\n"]));
            }
        }
        let file = include_str!("../../../site/content/notebooks/data/puromycin_treloar_1974.csv");
        assert_eq!(csv, file);
        crate::nb_kit::assert_locked("r-datasets-puromycin", file.as_bytes());
    }
}

/// Pins the verdict rule (claim holds when the Vmax gap is at least 5%), with the
/// direct Vmax fixed at 100.0. The Model is built by hand, so the fit is not involved.
#[cfg(test)]
mod verdict_claim_threshold_862 {
    use super::*;

    fn claim_holds_with_burk_vmax(burk_vmax: f64) -> bool {
        let model = Model {
            data: Vec::new(),
            direct: Curve {
                vmax: 100.0,
                km: 0.1,
            },
            burk: Curve {
                vmax: burk_vmax,
                km: 0.1,
            },
        };
        Kinetics(PARAMS).verdict(&model).0
    }

    /// Off exactly 5.0 percent sits on the threshold, and the claim is "at least 5%".
    #[test]
    fn claim_holds_exactly_at_five_percent_off() {
        assert!(claim_holds_with_burk_vmax(105.0));
    }

    /// One 0.25 point step above the threshold (off 5.25) still holds.
    #[test]
    fn claim_holds_at_five_point_two_five_percent_off() {
        assert!(claim_holds_with_burk_vmax(105.25));
    }

    /// One 0.25 point step below the threshold (off 4.75) fails.
    #[test]
    fn claim_fails_at_four_point_seven_five_percent_off() {
        assert!(!claim_holds_with_burk_vmax(104.75));
    }

    /// Straight-line Vmax 95.0 is 5.0 percent below the direct 100.0, so the absolute gap
    /// holds at the threshold too.
    #[test]
    fn claim_holds_exactly_at_five_percent_below() {
        assert!(claim_holds_with_burk_vmax(95.0));
    }
}
