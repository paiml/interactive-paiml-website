//! N16 (`logistic-log-loss-calibration`): logistic regression fitted by iteratively
//! reweighted least squares (IRLS), made over-confident on purpose, then repaired with
//! Platt scaling. All rows are disclosed synthetic data.

use crate::crypto::{derive_cell_seed, ChaCha8Rng};
use crate::dag::SelectionMask;
use crate::nb_kit::{
    chosen, dot, grid, join, line, number, panel, param, parse_params, plot, run, solve2,
    spec_string, Kernel, Param,
};
use crate::NotebookFrame;
use gg_core::{clamp_f64, Layer, PanelSpec, PlotIr, ACCENT, BLUE, CORAL, GREEN, TEXT_MUTED};

pub const SEED: u64 = 1999;
pub const TRAIN_ROWS: usize = 80;
pub const CALIBRATION_ROWS: usize = 120;
pub const TEST_ROWS: usize = 400;

const PARAMS: [Param; 4] = [
    param("sharpen", 3.0, 0.5, 5.0, 2),
    param("cal_shift", 0.0, -2.0, 2.0, 2),
    param("slope", 1.5, 0.5, 3.0, 2),
    param("view", 0.0, 0.0, 1.0, 0),
];

/// Feature and 0/1 outcome.
pub type Row = (f64, f64);

/// The logistic curve.
pub fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-clamp_f64(z, -35.0, 35.0)).exp())
}

/// Draw rows with `P(y = 1) = sigmoid(slope * x + shift)` and `x` uniform on [-3, 3].
pub fn draw(cell: &str, n: usize, slope: f64, shift: f64) -> Vec<Row> {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(SEED, cell, "v1"));
    let mut rows: Vec<Row> = (0..n)
        .map(|_| {
            let x = 6.0 * rng.next_f64() - 3.0;
            let hit = rng.next_f64() < sigmoid(slope * x + shift);
            (x, f64::from(u8::from(hit)))
        })
        .collect();
    rows.sort_by(|a, b| a.0.total_cmp(&b.0));
    rows
}

/// Mean log-loss of the line `a * x + b`; targets may be fractions.
pub fn log_loss(rows: &[Row], a: f64, b: f64) -> f64 {
    let total: f64 = rows
        .iter()
        .map(|&(x, t)| {
            let p = sigmoid(a * x + b);
            -(t * p.ln() + (1.0 - t) * (1.0 - p).ln())
        })
        .sum();
    total / rows.len() as f64
}

/// A fitted line on the log-odds scale and the log-loss after every step.
#[derive(Clone, Debug, Default)]
pub struct Fit {
    pub a: f64,
    pub b: f64,
    pub losses: Vec<f64>,
}

/// Iteratively reweighted least squares from a flat start, at most eight steps.
pub fn irls(rows: &[Row]) -> Fit {
    let mut f = Fit {
        a: 0.0,
        b: 0.0,
        losses: vec![log_loss(rows, 0.0, 0.0)],
    };
    for _ in 0..8 {
        let (mut sxx, mut sx, mut s1, mut gx, mut g1) = (1e-9, 0.0, 1e-9, 0.0, 0.0);
        for &(x, t) in rows {
            let p = sigmoid(f.a * x + f.b);
            let w = p * (1.0 - p);
            sxx += w * x * x;
            sx += w * x;
            s1 += w;
            gx += (t - p) * x;
            g1 += t - p;
        }
        let (da, db) = solve2(sxx, sx, s1, gx, g1).unwrap_or((0.0, 0.0));
        f.a = clamp_f64(f.a + da, -20.0, 20.0);
        f.b = clamp_f64(f.b + db, -60.0, 60.0);
        f.losses.push(log_loss(rows, f.a, f.b));
    }
    f
}

/// Platt's smoothed targets: `(n1 + 1) / (n1 + 2)` for hits and `1 / (n0 + 2)` for misses.
pub fn platt_targets(rows: &[Row]) -> Vec<Row> {
    let n1 = rows.iter().map(|r| r.1).sum::<f64>();
    let n0 = rows.len() as f64 - n1;
    let soft = [1.0 / (n0 + 2.0), (n1 + 1.0) / (n1 + 2.0)];
    rows.iter()
        .map(|&(s, y)| (s, soft[usize::from(y > 0.5)]))
        .collect()
}

/// Ten equal-width bins as `(mean predicted, share of hits, rows)`.
fn reliability(rows: &[Row], a: f64, b: f64) -> Vec<[f64; 3]> {
    let mut bins = vec![[0.0; 3]; 10];
    for &(x, y) in rows {
        let p = sigmoid(a * x + b);
        let k = ((p * 10.0) as usize).min(9);
        bins[k][0] += p;
        bins[k][1] += y;
        bins[k][2] += 1.0;
    }
    bins.retain(|c| c[2] >= 5.0);
    for c in &mut bins {
        c[0] /= c[2];
        c[1] /= c[2];
    }
    bins
}

fn bin_gap(rows: &[Row], a: f64, b: f64) -> f64 {
    let bins = reliability(rows, a, b);
    let n: f64 = bins.iter().map(|c| c[2]).sum();
    let gap: f64 = bins.iter().map(|c| c[2] * (c[0] - c[1]).abs()).sum();
    gap / n.max(1.0)
}

/// The fitted, sharpened and repaired scorers.
#[derive(Default)]
pub struct Model {
    train: Vec<Row>,
    test: Vec<Row>,
    fit: Fit,
    platt: Fit,
    /// Log-odds lines `(slope, intercept)`: fitted, sharpened, after Platt.
    lines: [(f64, f64); 3],
    losses: [f64; 3],
}

struct Logistic([Param; 4]);

fn scatter(m: &Model) -> Vec<Layer> {
    let xs = grid(-3.0, 3.0, 60);
    let curve = |l: (f64, f64), c| {
        let ys = xs.iter().map(|x| sigmoid(l.0 * x + l.1)).collect();
        Layer::path(xs.clone(), ys, c)
    };
    let mut pts = Layer::points(
        m.train.iter().map(|r| r.0).collect(),
        m.train.iter().map(|r| r.1).collect(),
        BLUE,
    );
    pts.radius = 3.0;
    vec![
        pts,
        curve(m.lines[0], ACCENT),
        curve(m.lines[1], CORAL),
        curve(m.lines[2], GREEN),
    ]
}

fn reliability_panel(m: &Model) -> PanelSpec {
    let mut layers = vec![line((0.0, 0.0), (1.0, 1.0), TEXT_MUTED)];
    for (l, color) in [(m.lines[1], CORAL), (m.lines[2], GREEN)] {
        let bins = reliability(&m.test, l.0, l.1);
        let xs: Vec<f64> = bins.iter().map(|c| c[0]).collect();
        let ys: Vec<f64> = bins.iter().map(|c| c[1]).collect();
        layers.push(Layer::path(xs.clone(), ys.clone(), color));
        layers.push(Layer::points(xs, ys, color));
    }
    panel(
        "Said (across) vs happened (up)",
        (0.0, 1.0),
        (-0.05, 1.05),
        layers,
    )
}

fn steps_panel(m: &Model) -> PanelSpec {
    let mut layers = Vec::new();
    for (f, color) in [(&m.fit, ACCENT), (&m.platt, GREEN)] {
        let xs = grid(0.0, 8.0, 8);
        layers.push(Layer::path(xs.clone(), f.losses.clone(), color));
        layers.push(Layer::points(xs, f.losses.clone(), color));
        layers.push(dot(8.0, f.losses[8], color));
    }
    panel(
        "Log-loss after each IRLS step",
        (0.0, 8.4),
        (0.0, 0.8),
        layers,
    )
}

impl Kernel for Logistic {
    type Model = Model;
    const CODE: &'static str = "N16";
    const HEADERS: &'static [&'static str] =
        &["Scorer", "Slope", "Intercept", "Log-loss", "Average gap"];

    fn solve(&self, sel: &SelectionMask) -> Model {
        let [sharpen, shift, slope, _] = self.0.map(|p| p.value);
        let all = draw("train", TRAIN_ROWS, slope, 0.0);
        let train: Vec<Row> = chosen(sel, TRAIN_ROWS, 10)
            .iter()
            .map(|&i| all[i])
            .collect();
        let test = draw("test", TEST_ROWS, slope, 0.0);
        let fit = irls(&train);
        let sharp = (sharpen * fit.a, sharpen * fit.b);
        let scored: Vec<Row> = draw("calibrate", CALIBRATION_ROWS, slope, shift)
            .iter()
            .map(|&(x, y)| (sharp.0 * x + sharp.1, y))
            .collect();
        let platt = irls(&platt_targets(&scored));
        let fixed = (platt.a * sharp.0, platt.a * sharp.1 + platt.b);
        let lines = [(fit.a, fit.b), sharp, fixed];
        let losses = lines.map(|l| log_loss(&test, l.0, l.1));
        Model {
            train,
            test,
            fit,
            platt,
            lines,
            losses,
        }
    }

    fn plot(&self, m: &Model, size: (f64, f64)) -> PlotIr {
        let right = if self.0[3].value > 0.5 {
            steps_panel(m)
        } else {
            reliability_panel(m)
        };
        let left = panel(
            "Orange fit, coral sharp, green fixed",
            (-3.0, 3.0),
            (-0.05, 1.05),
            scatter(m),
        );
        plot(
            "Logistic regression and Platt scaling",
            ("x (left)", "chance of a 1"),
            size,
            vec![left, right],
        )
    }

    fn rows(&self, m: &Model) -> Vec<Vec<String>> {
        ["Fitted by IRLS", "Sharpened", "After Platt scaling"]
            .iter()
            .zip(m.lines.iter().zip(m.losses))
            .map(|(name, (l, loss))| {
                vec![
                    (*name).into(),
                    number(l.0, 3),
                    number(l.1, 3),
                    number(loss, 3),
                    number(bin_gap(&m.test, l.0, l.1), 3),
                ]
            })
            .collect()
    }

    fn verdict(&self, m: &Model) -> (bool, String) {
        let msg = join(&[
            "log-loss on 400 fresh points is ",
            &number(m.losses[1], 3),
            " before Platt scaling and ",
            &number(m.losses[2], 3),
            " after",
        ]);
        (m.losses[2] < m.losses[1], msg)
    }

    fn spec(&self) -> String {
        spec_string(&self.0)
    }
}

/// Evaluate N16 from its `key=val` spec.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    Ok(run(&Logistic(parse_params(PARAMS, spec)?), sel, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> SelectionMask {
        SelectionMask::all_selected(TRAIN_ROWS)
    }

    /// Hosmer & Lemeshow, "Applied Logistic Regression", heart disease by age (55 and over):
    /// 21 of 27 older and 22 of 73 younger patients had it. With one yes/no feature the
    /// answer is exact: intercept ln(22/51) and slope ln((21/6) / (22/51)), odds ratio 8.11.
    #[test]
    fn irls_matches_the_two_by_two_table_answer() {
        let mut rows = Vec::new();
        for (x, y, n) in [
            (1.0, 1.0, 21),
            (1.0, 0.0, 6),
            (0.0, 1.0, 22),
            (0.0, 0.0, 51),
        ] {
            rows.extend(vec![(x, y); n]);
        }
        let f = irls(&rows);
        assert!((f.b - (22.0f64 / 51.0).ln()).abs() < 1e-8);
        assert!((f.a.exp() - 8.1136).abs() < 1e-3, "{}", f.a.exp());
    }

    /// The flat start scores exactly ln 2, and every later step scores no worse.
    #[test]
    fn irls_starts_at_ln_two_and_only_goes_down() {
        let f = irls(&draw("train", TRAIN_ROWS, 1.5, 0.0));
        assert!((f.losses[0] - core::f64::consts::LN_2).abs() < 1e-12);
        assert!(f.losses.windows(2).all(|w| w[1] <= w[0] + 1e-12));
    }

    /// Platt (1999) targets by hand: 2 hits and 1 miss give 3/4 and 1/3.
    #[test]
    fn platt_targets_by_hand() {
        let t = platt_targets(&[(0.0, 1.0), (1.0, 1.0), (2.0, 0.0)]);
        assert_eq!(t[0].1, 0.75);
        assert_eq!(t[2].1, 1.0 / 3.0);
    }

    /// Bins with fewer than five rows are dropped. Five rows at sigmoid(0) = 0.5 with three
    /// hits make one bin: mean 0.5, hit share 0.6 (3/5, exact in f64), five rows. Four give none.
    #[test]
    fn reliability_drops_bins_under_five_rows() {
        let five = [(0.0, 1.0), (0.0, 0.0), (0.0, 1.0), (0.0, 0.0), (0.0, 1.0)];
        assert_eq!(reliability(&five, 0.0, 0.0), vec![[0.5, 0.6, 5.0]]);
        assert!(reliability(&five[..4], 0.0, 0.0).is_empty());
    }

    /// The page's contract, and the two sliders that break it.
    #[test]
    fn platt_lowers_held_out_loss_until_its_rows_mislead_it() {
        let ok = eval("", &full(), 640.0, 380.0).unwrap();
        assert!(ok.assertion_ok, "{}", ok.assertion_msg);
        let bad = eval("sharpen=1\ncal_shift=2", &full(), 640.0, 380.0).unwrap();
        assert!(!bad.assertion_ok, "{}", bad.assertion_msg);
        let m = Logistic(PARAMS).solve(&full());
        assert!(m.losses[2] < m.losses[1] - 0.05);
        assert!(
            bin_gap(&m.test, m.lines[2].0, m.lines[2].1)
                < bin_gap(&m.test, m.lines[1].0, m.lines[1].1)
        );
        assert!(eval("slope=9", &full(), 640.0, 380.0).is_err());
    }

    /// A brush over rows that are all misses must not blow up.
    #[test]
    fn one_sided_brush_stays_finite() {
        let mut sel = SelectionMask::empty(TRAIN_ROWS);
        (0..12).for_each(|i| sel.select(i));
        let f = eval("view=1", &sel, 375.0, 460.0).unwrap();
        assert!(!f.telemetry.contains("NaN"), "{}", f.telemetry);
        assert!(f.table_rows.iter().flatten().all(|c| c != "NaN"));
    }

    /// Pins the generated training table the dataset lock records.
    #[test]
    fn training_table_hash_matches_the_lock() {
        let mut csv = String::from("x,y\n");
        for (x, y) in draw("train", TRAIN_ROWS, 1.5, 0.0) {
            csv.push_str(&join(&[
                &crate::fmt::fmt_fixed4(x),
                ",",
                &number(y, 0),
                "\n",
            ]));
        }
        crate::nb_kit::assert_locked("synth-logistic-line", csv.as_bytes());
    }
}
