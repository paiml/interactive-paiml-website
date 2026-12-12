//! N14 (`conformal-prediction-intervals`): split conformal prediction around a straight
//! line fitted to seeded synthetic data that is not straight.
//!
//! The contract is the coverage promise. With `n` held-out calibration scores the band
//! takes the `k`-th smallest, `k = ceil((n + 1)(1 - alpha))`, and a new point from the same
//! source falls inside with probability exactly `k / (n + 1)`, which is at least
//! `1 - alpha`, however bad the line is. Shifting the new points breaks it.

use crate::crypto::ChaCha8Rng;
use crate::dag::SelectionMask;
use crate::fmt::{fmt_fixed2, sin_compact};
use crate::n11_n14::{
    brushed_points, join, normal, parse_params, percent, plot_of, run_cells, spec_string, stream,
    whole, Cells, Param,
};
use crate::NotebookFrame;
use gg_core::{
    sort_f64_asc, AxisScale, Domain, Layer, PanelSpec, PlotSpec, ACCENT, BLUE, CORAL, GREEN,
    TEXT_MUTED, TEXT_PRIMARY,
};

/// New points shown on the plot.
pub const ROWS: usize = 200;
const SEED: u64 = 2005;
const TRAIN: usize = 100;
const REPEATS: usize = 100;
/// New points scored in each repeat.
const EACH: usize = 100;

const PARAMS: &[Param] = &[
    Param::real("alpha", 0.1, 0.05, 0.5),
    Param::whole("calib", 60.0, 20.0, 200.0),
    Param::real("noise", 0.3, 0.1, 1.0),
    Param::whole("method", 0.0, 0.0, 1.0),
    Param::real("shift", 0.0, 0.0, 2.0),
];

type P = (f64, f64);

/// How much wider the noise is at `x` than in the middle.
fn flare(x: f64) -> f64 {
    0.3 + x.abs()
}

/// Draw points: a wave plus a slope, with noise that grows away from the middle.
pub fn draw(rng: &mut ChaCha8Rng, n: usize, noise: f64) -> Vec<P> {
    (0..n)
        .map(|_| {
            let x = 2.0 * rng.next_f64() - 1.0;
            let wave = 0.8 * x + 0.4 * sin_compact(core::f64::consts::PI * x);
            (x, wave + noise * flare(x) * normal(rng))
        })
        .collect()
}

/// Least-squares intercept and slope.
fn fit_line(points: &[P]) -> P {
    let n = points.len() as f64;
    let mx = points.iter().map(|p| p.0).sum::<f64>() / n;
    let my = points.iter().map(|p| p.1).sum::<f64>() / n;
    let sxy: f64 = points.iter().map(|p| (p.0 - mx) * (p.1 - my)).sum();
    let sxx: f64 = points.iter().map(|p| (p.0 - mx) * (p.0 - mx)).sum();
    let slope = sxy / sxx;
    (my - slope * mx, slope)
}

/// Which calibration score, counting from 1, sets the width of the band.
fn rank(n: usize, alpha: f64) -> usize {
    ((n + 1) as f64 * (1.0 - alpha) - 1e-9).ceil() as usize
}

/// A fitted line and the rule that scores how far a point is from it.
#[derive(Clone, Copy)]
struct Model {
    line: P,
    /// Whether distances are divided by the noise flare, so the band widens with it.
    adaptive: bool,
}

impl Model {
    fn predict(self, x: f64) -> f64 {
        self.line.0 + self.line.1 * x
    }

    fn unit(self, x: f64) -> f64 {
        if self.adaptive {
            flare(x)
        } else {
            1.0
        }
    }

    fn score(self, (x, y): P) -> f64 {
        (y - self.predict(x)).abs() / self.unit(x)
    }

    /// Sorted scores of the calibration points.
    fn scores(self, points: &[P]) -> Vec<f64> {
        let mut s: Vec<f64> = points.iter().map(|&p| self.score(p)).collect();
        sort_f64_asc(&mut s);
        s
    }
}

struct Conformal {
    model: Model,
    alpha: f64,
    shift: f64,
    /// Sorted calibration scores of the plotted split, and the one the band uses.
    scores: Vec<f64>,
    cut: f64,
    /// New points, left to right.
    points: Vec<P>,
    /// Share of new points covered over every repeat.
    covered: f64,
    sel: SelectionMask,
}

impl Conformal {
    fn new(p: &[f64], sel: &SelectionMask) -> Self {
        let (alpha, n, noise, shift) = (p[0], p[1] as usize, p[2], p[4]);
        let moved = |rng: &mut ChaCha8Rng, n: usize| -> Vec<P> {
            let fresh = draw(rng, n, noise).into_iter();
            fresh.map(|(x, y)| (x, y + shift)).collect()
        };
        let model = Model {
            line: fit_line(&draw(&mut stream(SEED, "n14-train"), TRAIN, noise)),
            adaptive: p[3] > 0.0,
        };
        let k = rank(n, alpha);
        let mut inside = 0;
        for r in 0..REPEATS {
            let mut rng = ChaCha8Rng::from_seed(SEED + 1 + r as u64);
            let cut = model.scores(&draw(&mut rng, n, noise))[k - 1];
            let fresh = moved(&mut rng, EACH).into_iter();
            inside += fresh.filter(|&q| model.score(q) <= cut).count();
        }
        let scores = model.scores(&draw(&mut stream(SEED, "n14-calibration"), n, noise));
        let mut points = moved(&mut stream(SEED, "n14-new"), ROWS);
        points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            model,
            alpha,
            shift,
            cut: scores[k - 1],
            scores,
            points,
            covered: inside as f64 / (REPEATS * EACH) as f64,
            sel: sel.clone(),
        }
    }

    fn is_inside(&self, p: P) -> bool {
        self.model.score(p) <= self.cut
    }

    /// Four standard errors of the measured coverage. Given its calibration set, a band
    /// covers a share that follows Beta(k, n + 1 - k) (Vovk 2012); the new points then add
    /// binomial noise.
    fn slack(&self) -> f64 {
        let n1 = (self.scores.len() + 1) as f64;
        let share = rank(self.scores.len(), self.alpha) as f64 / n1;
        let var = share * (1.0 - share);
        let bands = var / (n1 + 1.0) / REPEATS as f64;
        4.0 * (bands + var / (REPEATS * EACH) as f64).sqrt()
    }

    fn band(&self) -> PanelSpec {
        let grid: Vec<f64> = (0..=40).map(|i| f64::from(i) / 20.0 - 1.0).collect();
        let edge = |sign: f64| -> Vec<f64> {
            let at = |&x: &f64| self.model.predict(x) + sign * self.cut * self.model.unit(x);
            grid.iter().map(at).collect()
        };
        let ys: Vec<f64> = self.points.iter().map(|p| p.1).collect();
        let (low, high) = (edge(-1.0), edge(1.0));
        let all: Vec<f64> = ys.iter().chain(&low).chain(&high).copied().collect();
        let dots = brushed_points(
            self.points.iter().map(|p| p.0).collect(),
            ys,
            &self.sel,
            |i| {
                if self.is_inside(self.points[i]) {
                    ACCENT
                } else {
                    CORAL
                }
            },
        );
        PanelSpec {
            title: "New points; red ones miss the green band".into(),
            x_domain: Domain::new(-1.2, 1.2),
            y_domain: Domain::from_values(&all, 0.05),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![
                dots,
                Layer::path(grid.clone(), edge(0.0), BLUE),
                Layer::path(grid.clone(), low, GREEN),
                Layer::path(grid, high, GREEN),
            ],
        }
    }

    fn ladder(&self) -> PanelSpec {
        let n = self.scores.len();
        let place = |i: usize| i as f64 / (n + 1) as f64;
        let here = place(rank(n, self.alpha));
        let top = 1.15 * self.scores[n - 1];
        PanelSpec {
            title: "Calibration misses, smallest to largest".into(),
            x_domain: Domain::new(0.0, 1.2),
            y_domain: Domain::new(0.0, top),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![
                Layer::points(
                    (1..=n).map(place).collect(),
                    self.scores.clone(),
                    TEXT_MUTED,
                ),
                Layer::segments(
                    vec![0.0, here],
                    vec![self.cut, 0.0],
                    vec![1.2, here],
                    vec![self.cut, top],
                    GREEN,
                    true,
                ),
                Layer::text(
                    vec![0.03],
                    vec![self.cut + 0.03 * top],
                    vec![join(&["cut-off ", &fmt_fixed2(self.cut)])],
                    TEXT_PRIMARY,
                ),
            ],
        }
    }

    /// A table row counting the points `pick` accepts.
    fn count_row(&self, name: &str, pick: &dyn Fn(usize, P) -> bool) -> Vec<String> {
        let all = self.points.iter().copied().enumerate();
        let picked: Vec<P> = all.filter(|&(i, p)| pick(i, p)).map(|(_, p)| p).collect();
        let inside = picked.iter().filter(|&&p| self.is_inside(p)).count();
        let (n, k) = (picked.len() as f64, inside as f64);
        let share = if n > 0.0 {
            percent(k / n)
        } else {
            "n/a".into()
        };
        vec![name.into(), whole(n), whole(k), share]
    }
}

impl Cells for Conformal {
    fn plot(&self) -> PlotSpec {
        plot_of(
            "Conformal band and its calibration",
            "x / share of misses",
            "y / size of miss",
            vec![self.band(), self.ladder()],
        )
    }

    fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let heads = ["Points", "Count", "Inside", "Coverage"];
        let rows = vec![
            self.count_row("All shown", &|_, _| true),
            self.count_row("Brushed", &|i, _| self.sel.is_selected(i)),
            self.count_row("Middle", &|_, (x, _)| x.abs() < 0.5),
            self.count_row("Edges", &|_, (x, _)| x.abs() >= 0.5),
        ];
        (heads.map(String::from).to_vec(), rows)
    }

    fn verdict(&self) -> (bool, String) {
        let n = self.scores.len();
        let expected = rank(n, self.alpha) as f64 / (n + 1) as f64;
        let ok = (self.covered - expected).abs() <= self.slack();
        let why = if ok {
            String::new()
        } else {
            join(&[
                ". The new points sit ",
                &fmt_fixed2(self.shift),
                " higher than the calibration points, so the promise does not cover them",
            ])
        };
        let found = join(&[
            &percent(self.covered),
            " of ",
            &whole((REPEATS * EACH) as f64),
            " new points fell inside; the promise is at least ",
            &percent(1.0 - self.alpha),
            &why,
        ]);
        (ok, found)
    }
}

/// Evaluate N14.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse_params(PARAMS, spec)?;
    let compute = || Box::new(Conformal::new(&p, sel)) as Box<dyn Cells>;
    Ok(run_cells("N14", spec_string(PARAMS, &p), (w, h), &compute))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(spec: &str) -> NotebookFrame {
        eval(spec, &SelectionMask::all_selected(ROWS), 900.0, 380.0).unwrap()
    }

    /// By hand: nine scores at alpha 0.2 use the 8th, since 10 x 0.8 = 8; nineteen at 0.1
    /// use the 18th; twenty at 0.1 use the 19th, since 21 x 0.9 = 18.9 rounds up.
    #[test]
    fn the_rank_matches_hand_worked_cases() {
        assert_eq!(rank(9, 0.2), 8);
        assert_eq!(rank(19, 0.1), 18);
        assert_eq!(rank(20, 0.1), 19);
        let m = Model {
            line: (0.0, 0.0),
            adaptive: false,
        };
        let nine: Vec<P> = (1..10).rev().map(|y| (0.0, f64::from(y))).collect();
        assert_eq!(m.scores(&nine)[rank(9, 0.2) - 1], 8.0);
    }

    /// The exact fact behind the promise: among ten scores in any order, each is equally
    /// likely to be the new one, and 8 of the 10 choices fall at or below the 8th smallest
    /// of the other nine (Vovk, Gammerman and Shafer 2005).
    #[test]
    fn leaving_each_point_out_covers_exactly_the_promised_share() {
        let scores: Vec<f64> = (1..=10).map(f64::from).collect();
        let covered = scores.iter().filter(|&&new| {
            let mut rest: Vec<f64> = scores.iter().copied().filter(|&s| s != new).collect();
            sort_f64_asc(&mut rest);
            new <= rest[rank(9, 0.2) - 1]
        });
        assert_eq!(covered.count(), 8);
    }

    #[test]
    fn a_line_is_fitted_exactly_to_a_line() {
        let (a, b) = fit_line(&[(0.0, 1.0), (1.0, 3.0), (2.0, 5.0)]);
        assert!((a - 1.0).abs() < 1e-12 && (b - 2.0).abs() < 1e-12);
    }

    #[test]
    fn the_promise_holds_for_every_setting_and_breaks_under_a_shift() {
        for alpha in ["0.05", "0.10", "0.30", "0.50"] {
            for calib in ["20", "60", "200"] {
                for rest in [
                    "noise=0.10\nmethod=0",
                    "noise=0.30\nmethod=1",
                    "noise=1.00\nmethod=0",
                ] {
                    let spec = ["alpha=", alpha, "\ncalib=", calib, "\n", rest].concat();
                    let f = frame(&spec);
                    assert!(f.assertion_ok, "{spec}: {}", f.assertion_msg);
                    let moved = frame(&[&spec, "\nshift=2.00"].concat());
                    assert!(!moved.assertion_ok, "{spec}");
                    assert!(moved.assertion_msg.contains("sit 2.00 higher"));
                }
            }
        }
    }

    /// At n = 60 and alpha 0.10 the promise is k/(n+1) = 55/61 = 90.16%, give or take four
    /// standard errors (1.93 points): 88.24% to 92.09%. The defaults cover 91.14%. A lift of
    /// 0.10 covers 88.13%, just outside; a lift of 2.00 covers almost nothing.
    #[test]
    fn the_measured_coverage_against_the_promise() {
        let at =
            |shift: f64| Conformal::new(&[0.1, 60.0, 0.3, 0.0, shift], &SelectionMask::empty(1));
        let calm = at(0.0);
        let expected = 55.0 / 61.0;
        assert!((calm.slack() - 0.019_255).abs() < 1e-6, "{}", calm.slack());
        assert_eq!(calm.covered, 0.9114);
        assert_eq!(at(0.1).covered, 0.8813);
        assert!(expected - calm.slack() > 0.8813);
        assert!(at(2.0).covered < 0.05, "{}", at(2.0).covered);
        assert!(!frame("shift=2.00").assertion_ok);
    }

    /// One width for every x over-covers the middle and under-covers the edges; a width
    /// that follows the noise evens them out.
    #[test]
    fn the_promise_is_about_the_average_point() {
        let gap = |spec: &str| {
            let rows = frame(spec).table_rows;
            let pct = |r: usize| {
                let text = rows[r][3].strip_suffix('%').unwrap();
                crate::fmt::parse_f64_decimal(text).unwrap()
            };
            pct(2) - pct(3)
        };
        assert!(gap("method=0") > 8.0, "{}", gap("method=0"));
        assert!(gap("method=1") < gap("method=0"));
    }

    /// A residual of 1.0 at x = 0.5 scores 1.0 / flare(0.5) = 1.0 / 0.8 = 1.25 when
    /// adaptive, and 1.0 when not.
    #[test]
    fn the_score_divides_by_the_flare_only_when_adaptive() {
        let at = |adaptive: bool| Model {
            line: (0.0, 0.0),
            adaptive,
        };
        assert!((at(true).score((0.5, 1.0)) - 1.25).abs() < 1e-12);
        assert_eq!(at(false).score((0.5, 1.0)), 1.0);
    }

    #[test]
    fn an_empty_brush_has_no_coverage() {
        let f = eval("", &SelectionMask::empty(ROWS), 900.0, 380.0).unwrap();
        assert_eq!(f.table_rows[1], ["Brushed", "0", "0", "n/a"]);
        assert!(f.assertion_ok);
    }

    #[test]
    fn the_locked_hash_is_the_table() {
        let mut text = String::from("x,y\n");
        for (x, y) in draw(&mut stream(SEED, "n14-new"), ROWS, 0.3) {
            let cells = [crate::fmt::fmt_fixed4(x), crate::fmt::fmt_fixed4(y)];
            text.push_str(&cells.join(","));
            text.push('\n');
        }
        assert_eq!(
            crate::crypto::sha256_hex(text.as_bytes()),
            "efe7005c6c1ffc66f0927446a51833acccfeb421107608750c91260bff2b2ad3"
        );
    }
}
