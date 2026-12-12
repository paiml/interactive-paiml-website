//! N13 (`gradient-descent-momentum-adam`): plain gradient descent, Nesterov momentum and
//! Adam, from the same start on a stretched bowl or on Rosenbrock's curved valley.
//!
//! The contract is that every run ends lower than it started. Step sizes are given in
//! units of 1/L, where L is the curvature (on the valley, the larger of the curvatures
//! at the start and at the minimum), because that is what decides it: on the bowl, plain descent diverges past 2/L and Nesterov past (2 + 2m) / (1 + 2m) / L.

use crate::dag::SelectionMask;
use crate::fmt::{cos_compact, fmt_fixed2, fmt_fixed4, sin_compact};
use crate::n11_n14::{join, parse_params, plot_of, run_cells, spec_string, whole, Cells, Param};
use crate::NotebookFrame;
use gg_core::{
    AxisScale, Color, Domain, Layer, PanelSpec, PlotSpec, BLUE, CORAL, GREEN, TEXT_MUTED,
    TEXT_PRIMARY,
};

/// Steps every method takes.
pub const STEPS: usize = 240;
const ADAM_BETA1: f64 = 0.9;
const ADAM_BETA2: f64 = 0.999;
const ADAM_EPSILON: f64 = 1e-8;
/// A run that climbs past this many times its starting loss has diverged and is stopped.
const DIVERGED: f64 = 1e6;
/// The loss plot's floor: losses below ten to this power are drawn on it.
const FLOOR: f64 = -9.0;

const PARAMS: &[Param] = &[
    Param::whole("surface", 0.0, 0.0, 1.0),
    Param::whole("kappa", 50.0, 2.0, 100.0),
    Param::real("step", 1.0, 0.1, 2.5),
    Param::real("momentum", 0.9, 0.0, 0.95),
    Param::real("adam", 0.1, 0.01, 0.5),
];

type P = (f64, f64);

/// The function being minimised, `kappa` times steeper across than along.
#[derive(Clone, Copy)]
struct Surface {
    valley: bool,
    kappa: f64,
}

impl Surface {
    /// Bowl: `(x^2 + kappa y^2) / 2`. Valley: `(1 - x)^2 + kappa (y - x^2)^2`.
    fn loss(self, (x, y): P) -> f64 {
        if self.valley {
            let d = y - x * x;
            (1.0 - x) * (1.0 - x) + self.kappa * d * d
        } else {
            0.5 * (x * x + self.kappa * y * y)
        }
    }

    fn gradient(self, (x, y): P) -> P {
        if self.valley {
            let d = y - x * x;
            (
                -2.0 * (1.0 - x) - 4.0 * self.kappa * x * d,
                2.0 * self.kappa * d,
            )
        } else {
            (x, self.kappa * y)
        }
    }

    fn start(self) -> P {
        if self.valley {
            (-1.2, 1.0)
        } else {
            (-1.7, 1.0)
        }
    }

    fn minimum(self) -> P {
        if self.valley {
            (1.0, 1.0)
        } else {
            (0.0, 0.0)
        }
    }

    /// Largest eigenvalue of the second-derivative matrix at a point.
    fn curvature_at(self, (x, y): P) -> f64 {
        if !self.valley {
            return self.kappa;
        }
        let k = self.kappa;
        let (a, b, d) = (2.0 + 12.0 * k * x * x - 4.0 * k * y, -4.0 * k * x, 2.0 * k);
        0.5 * (a + d + ((a - d) * (a - d) + 4.0 * b * b).sqrt())
    }

    /// The L that step sizes are measured against.
    fn curvature(self) -> f64 {
        self.curvature_at(self.start())
            .max(self.curvature_at(self.minimum()))
    }

    /// The closed curve on which the loss is `level`.
    fn contour(self, level: f64) -> (Vec<f64>, Vec<f64>) {
        let half = if self.valley { level } else { 2.0 * level }.sqrt();
        let centre = self.minimum().0;
        (0..=120)
            .map(|i| {
                let t = core::f64::consts::PI * (f64::from(i) / 60.0 - 1.0);
                let x = centre + half * sin_compact(t);
                let floor = if self.valley { x * x } else { 0.0 };
                (x, floor + half * cos_compact(t) / self.kappa.sqrt())
            })
            .unzip()
    }
}

/// How one method moves; `rate` is its step size.
#[derive(Clone, Copy)]
enum Method {
    Descent { rate: f64 },
    Nesterov { rate: f64, momentum: f64 },
    Adam { rate: f64 },
}

/// What a method carries from step to step.
#[derive(Default)]
struct Memory {
    first: P,
    second: P,
    steps: u32,
}

/// One coordinate of Adam's step (Kingma and Ba 2015, Algorithm 1).
fn adam_axis(g: f64, m: &mut f64, v: &mut f64, (fix1, fix2): P) -> f64 {
    *m = ADAM_BETA1 * *m + (1.0 - ADAM_BETA1) * g;
    *v = ADAM_BETA2 * *v + (1.0 - ADAM_BETA2) * g * g;
    (*m / fix1) / ((*v / fix2).sqrt() + ADAM_EPSILON)
}

fn power(base: f64, n: u32) -> f64 {
    (0..n).fold(1.0, |acc, _| acc * base)
}

impl Method {
    fn name(self) -> &'static str {
        match self {
            Self::Descent { .. } => "Descent",
            Self::Nesterov { .. } => "Nesterov",
            Self::Adam { .. } => "Adam",
        }
    }

    fn color(self) -> Color {
        match self {
            Self::Descent { .. } => CORAL,
            Self::Nesterov { .. } => BLUE,
            Self::Adam { .. } => GREEN,
        }
    }

    fn advance(self, s: Surface, at: P, mem: &mut Memory) -> P {
        match self {
            Self::Descent { rate } => {
                let g = s.gradient(at);
                (at.0 - rate * g.0, at.1 - rate * g.1)
            }
            Self::Nesterov { rate, momentum } => {
                let ahead = (at.0 + momentum * mem.first.0, at.1 + momentum * mem.first.1);
                let g = s.gradient(ahead);
                let next = (ahead.0 - rate * g.0, ahead.1 - rate * g.1);
                mem.first = (next.0 - at.0, next.1 - at.1);
                next
            }
            Self::Adam { rate } => {
                mem.steps += 1;
                let fix = (
                    1.0 - power(ADAM_BETA1, mem.steps),
                    1.0 - power(ADAM_BETA2, mem.steps),
                );
                let g = s.gradient(at);
                let dx = adam_axis(g.0, &mut mem.first.0, &mut mem.second.0, fix);
                let dy = adam_axis(g.1, &mut mem.first.1, &mut mem.second.1, fix);
                (at.0 - rate * dx, at.1 - rate * dy)
            }
        }
    }

    /// Every point visited, the start included; cut short if the run diverges.
    fn run(self, s: Surface) -> Vec<P> {
        let mut mem = Memory::default();
        let mut path = vec![s.start()];
        let cap = DIVERGED * s.loss(s.start());
        for i in 0..STEPS {
            let next = self.advance(s, path[i], &mut mem);
            path.push(next);
            if s.loss(next) > cap {
                break;
            }
        }
        path
    }
}

struct Race {
    surface: Surface,
    step: f64,
    runs: Vec<(Method, Vec<P>)>,
    sel: SelectionMask,
}

impl Race {
    fn new(p: &[f64], sel: &SelectionMask) -> Self {
        let surface = Surface {
            valley: p[0] > 0.0,
            kappa: p[1],
        };
        let rate = p[2] / surface.curvature();
        let methods = [
            Method::Descent { rate },
            Method::Nesterov {
                rate,
                momentum: p[3],
            },
            Method::Adam { rate: p[4] },
        ];
        Self {
            surface,
            step: p[2],
            runs: methods.into_iter().map(|m| (m, m.run(surface))).collect(),
            sel: sel.clone(),
        }
    }

    fn start_loss(&self) -> f64 {
        self.surface.loss(self.surface.start())
    }

    fn end_loss(&self, path: &[P]) -> f64 {
        self.surface.loss(path[path.len() - 1])
    }

    /// The numbered steps of a path the reader has selected.
    fn selected<'a>(&'a self, path: &'a [P]) -> impl Iterator<Item = (usize, P)> + 'a {
        let all = path.iter().copied().enumerate();
        all.filter(|(i, _)| self.sel.is_selected(i.saturating_sub(1)))
    }

    fn map(&self) -> PanelSpec {
        let levels = [1.0, 0.4, 0.1, 0.02];
        let mut layers: Vec<Layer> = levels
            .iter()
            .map(|l| {
                let (xs, ys) = self.surface.contour(l * self.start_loss());
                let mut ring = Layer::path(xs, ys, TEXT_MUTED);
                ring.stroke_width = 0.8;
                ring
            })
            .collect();
        for (method, path) in &self.runs {
            let (xs, ys) = self.selected(path).map(|(_, p)| p).unzip();
            layers.push(Layer::path(xs, ys, method.color()));
        }
        let goal = self.surface.minimum();
        let mut mark = Layer::points(vec![goal.0], vec![goal.1], TEXT_PRIMARY);
        mark.radius = 5.0;
        layers.push(mark);
        let y_domain = if self.surface.valley {
            Domain::new(-0.6, 2.4)
        } else {
            Domain::new(-1.5, 1.5)
        };
        PanelSpec {
            title: "Paths downhill to the white dot".into(),
            x_domain: Domain::new(-2.1, 2.1),
            y_domain,
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers,
        }
    }

    fn losses(&self) -> PanelSpec {
        let log = |v: f64| (v.max(1e-300).ln() / core::f64::consts::LN_10).max(FLOOR);
        let mut layers = Vec::new();
        let mut top = 3.0_f64;
        for (method, path) in &self.runs {
            let heights = self
                .selected(path)
                .map(|(n, p)| (n as f64, log(self.surface.loss(p))));
            let (xs, ys): (Vec<f64>, Vec<f64>) = heights.unzip();
            top = ys.iter().copied().fold(top, f64::max);
            layers.push(Layer::path(xs, ys, method.color()));
        }
        let ceiling = if top > 3.0 { 9.0 } else { 3.0 };
        for (i, (method, _)) in self.runs.iter().enumerate() {
            let x = 4.0 + 82.0 * i as f64;
            let name = vec![method.name().into()];
            let label = Layer::text(vec![x], vec![ceiling - 0.9], name, method.color());
            layers.push(label);
        }
        PanelSpec {
            title: "Loss at each step, as a power of ten".into(),
            x_domain: Domain::new(0.0, STEPS as f64),
            y_domain: Domain::new(FLOOR, ceiling),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers,
        }
    }
}

/// A loss in words, since a diverged one has no sensible number of digits.
fn climbed_to(loss: f64) -> String {
    if loss > 1e6 {
        "more than a million".into()
    } else {
        fmt_fixed2(loss)
    }
}

impl Cells for Race {
    fn plot(&self) -> PlotSpec {
        plot_of(
            "Three ways downhill",
            "x / step",
            "y / power of ten",
            vec![self.map(), self.losses()],
        )
    }

    fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let heads = ["Method", "Start", "End", "Steps to 1%"];
        let goal = 0.01 * self.start_loss();
        let rows = self.runs.iter().map(|(method, path)| {
            let hit = path.iter().position(|&p| self.surface.loss(p) <= goal);
            let end = self.end_loss(path);
            vec![
                method.name().to_string(),
                fmt_fixed2(self.start_loss()),
                if end > 1e6 {
                    "over 1e6".into()
                } else {
                    fmt_fixed4(end)
                },
                hit.map_or("never".into(), |n| whole(n as f64)),
            ]
        });
        (heads.map(String::from).to_vec(), rows.collect())
    }

    fn verdict(&self) -> (bool, String) {
        let start = self.start_loss();
        let up = self.runs.iter().find(|(_, p)| self.end_loss(p) >= start);
        let Some((method, path)) = up else {
            let ends = self
                .runs
                .iter()
                .map(|(m, p)| join(&[", ", m.name(), " ", &fmt_fixed4(self.end_loss(p))]));
            let ends: String = ends.collect();
            return (
                true,
                join(&[
                    "all three end below the starting loss of ",
                    &fmt_fixed2(start),
                    &ends,
                ]),
            );
        };
        (
            false,
            join(&[
                method.name(),
                " climbed from a loss of ",
                &fmt_fixed2(start),
                " to ",
                &climbed_to(self.end_loss(path)),
                " in ",
                &whole((path.len() - 1) as f64),
                " steps; a step of ",
                &fmt_fixed2(self.step),
                " is too long for this slope",
            ]),
        )
    }
}

/// Evaluate N13.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse_params(PARAMS, spec)?;
    let compute = || Box::new(Race::new(&p, sel)) as Box<dyn Cells>;
    Ok(run_cells("N13", spec_string(PARAMS, &p), (w, h), &compute))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ROUND: Surface = Surface {
        valley: false,
        kappa: 1.0,
    };
    const VALLEY: Surface = Surface {
        valley: true,
        kappa: 100.0,
    };

    fn frame(spec: &str) -> NotebookFrame {
        eval(spec, &SelectionMask::all_selected(STEPS), 900.0, 380.0).unwrap()
    }

    /// Bowl with kappa 2 and step 1.0: descent's rate is 1/2, so x halves and y is 0 after
    /// step 1. Losses are 2.445, 0.36125, 0.0903125 and 0.0225781 against a goal of 0.02445,
    /// so the first step at or under the goal is step 3.
    #[test]
    fn descent_reaches_one_percent_at_step_three() {
        let rows = frame("kappa=2").table_rows;
        assert_eq!(rows[0][0], "Descent", "the first row is Descent");
        assert_eq!(
            rows[0][3], "3",
            "descent first reaches 1% of its start at step 3"
        );
    }

    fn near(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-6, "{a} is not {b}");
    }

    /// On `x^2 / 2` the gradient is `x`, so by hand: descent at rate 0.1 goes 1, 0.9, 0.81;
    /// Nesterov with momentum 0.9 goes 1, 0.9, then looks ahead to 0.81 and lands on 0.729;
    /// and Adam's first step is its rate, whatever the gradient (Kingma and Ba 2015, 2.1).
    #[test]
    fn matches_hand_worked_steps() {
        let two = |m: Method| {
            let mut mem = Memory::default();
            let a = m.advance(ROUND, (1.0, 5.0), &mut mem);
            (a, m.advance(ROUND, a, &mut mem))
        };
        let (a, b) = two(Method::Descent { rate: 0.1 });
        near(a.0, 0.9);
        near(b.0, 0.81);
        let (a, b) = two(Method::Nesterov {
            rate: 0.1,
            momentum: 0.9,
        });
        near(a.0, 0.9);
        near(b.0, 0.729);
        let (a, _) = two(Method::Adam { rate: 0.1 });
        near(a.0, 0.9);
        near(a.1, 4.9);
    }

    /// Rosenbrock (1960): the minimum is 0 at (1, 1), and the loss at (-1.2, 1) is 24.2.
    #[test]
    fn the_valley_is_rosenbrocks() {
        near(VALLEY.loss((1.0, 1.0)), 0.0);
        near(VALLEY.loss((-1.2, 1.0)), 24.2);
        assert_eq!(VALLEY.gradient((1.0, 1.0)), (0.0, 0.0));
        for s in [ROUND, VALLEY] {
            let (x, y) = (-0.7, 0.4);
            let h = 1e-6;
            let g = s.gradient((x, y));
            let dx = (s.loss((x + h, y)) - s.loss((x - h, y))) / (2.0 * h);
            let dy = (s.loss((x, y + h)) - s.loss((x, y - h))) / (2.0 * h);
            assert!((g.0 - dx).abs() < 1e-3 && (g.1 - dy).abs() < 1e-3);
            let (xs, ys) = s.contour(2.0);
            for p in xs.into_iter().zip(ys) {
                near(s.loss(p), 2.0);
            }
        }
        // Trace 1002 and determinant 400 at the minimum, so the larger root is 1001.6.
        near(
            VALLEY.curvature_at((1.0, 1.0)),
            501.0 + (501.0_f64 * 501.0 - 400.0).sqrt(),
        );
    }

    /// The stability limits in the module notes, from both sides.
    #[test]
    fn the_bowl_diverges_exactly_past_the_limits() {
        let bowl = Surface {
            valley: false,
            kappa: 50.0,
        };
        let ends_lower = |m: Method| {
            let path = m.run(bowl);
            bowl.loss(path[path.len() - 1]) < bowl.loss(bowl.start())
        };
        for (units, stable) in [(1.99, true), (2.01, false)] {
            let rate = units / 50.0;
            assert_eq!(ends_lower(Method::Descent { rate }), stable);
        }
        for momentum in [0.0, 0.5, 0.9] {
            let limit = (2.0 + 2.0 * momentum) / (1.0 + 2.0 * momentum);
            for (units, stable) in [(limit - 0.02, true), (limit + 0.02, false)] {
                let rate = units / 50.0;
                let m = Method::Nesterov { rate, momentum };
                assert_eq!(ends_lower(m), stable, "{momentum} {units}");
            }
        }
    }

    #[test]
    fn holds_for_every_safe_step_and_breaks_for_long_ones() {
        for surface in ["0", "1"] {
            for kappa in ["2", "50", "100"] {
                for rest in [
                    "step=0.10\nmomentum=0.00\nadam=0.01",
                    "step=1.00\nmomentum=0.90\nadam=0.10",
                    "step=1.00\nmomentum=0.95\nadam=0.50",
                ] {
                    let spec = ["surface=", surface, "\nkappa=", kappa, "\n", rest].concat();
                    let f = frame(&spec);
                    assert!(f.assertion_ok, "{spec}: {}", f.assertion_msg);
                }
            }
        }
        let f = frame("step=2.50\nmomentum=0.00");
        assert!(f
            .assertion_msg
            .starts_with("FALSIFIED: Descent climbed from"));
        let f = frame("step=1.50");
        assert!(f.assertion_msg.starts_with("FALSIFIED: Nesterov climbed"));
        assert_eq!(f.table_rows[1][3], "never");
        assert!(f.assertion_msg.contains("more than a million"));
        let f = frame("step=2.01\nmomentum=0.00");
        // The steep part grows 1.01 times a step: 25 x 1.01^480 is just under 2966.
        assert!(f.assertion_msg.contains(" to 2966.19 in 240 steps"));
        // The steepness changes what is drawn on both surfaces.
        assert_ne!(frame("kappa=2").plot, frame("kappa=100").plot);
        assert_ne!(frame("adam=0.50").plot, frame("adam=0.01").plot);
    }

    #[test]
    fn nesterov_beats_descent_on_a_stretched_bowl() {
        let rows = frame("kappa=100").table_rows;
        assert_eq!(
            rows.iter().map(|r| r[0].as_str()).collect::<Vec<_>>(),
            ["Descent", "Nesterov", "Adam"]
        );
        let end = |i: usize| crate::fmt::parse_f64_decimal(&rows[i][2]).unwrap();
        assert!(end(1) < end(0));
    }

    #[test]
    fn the_locked_hash_is_the_table_of_starts() {
        let mut text = String::from("surface,x,y\n");
        for (name, s) in [("bowl", ROUND), ("valley", VALLEY)] {
            let (x, y) = s.start();
            text.push_str(&[name, ",", &fmt_fixed4(x), ",", &fmt_fixed4(y), "\n"].concat());
        }
        assert_eq!(
            crate::crypto::sha256_hex(text.as_bytes()),
            "326dc81a5839bbbb8bbcf22f5545740610be8a645ed0deb408a7ee9c5987faf0"
        );
    }

    /// The comparison is strict, so exactly one million is still digits: `fmt_fixed2` scales
    /// 1e6 to 1e8, giving "1000000.00". One above is words, and 999999 gives "999999.00".
    /// Every value here is exact in f64.
    #[test]
    fn climbed_to_pins_the_million_boundary() {
        assert_eq!(climbed_to(1e6), fmt_fixed2(1e6));
        assert_eq!(climbed_to(1e6), "1000000.00");
        assert_eq!(climbed_to(1e6 + 1.0), "more than a million");
        assert_eq!(climbed_to(999_999.0), "999999.00");
    }
}

#[cfg(test)]
mod ipw479_hand_derived_descent {
    use super::*;

    /// Bowl, kappa 2, rate 0.5: x runs -1.7, -0.85, -0.425, -0.2125 (y = 0). Losses are
    /// 0.0903125 at step 2 and 0.022578125 at step 3, against a goal of 0.02445.
    #[test]
    fn descent_row_reads_step_three_on_kappa_two() {
        let all = SelectionMask::all_selected(STEPS);
        let rows = eval("kappa=2", &all, 900.0, 380.0).unwrap().table_rows;
        assert_eq!(rows[0][0], "Descent");
        assert_eq!(rows[0][3], "3");
    }
}
