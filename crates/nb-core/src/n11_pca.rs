//! N11 (`pca-scree-loadings-biplot`): principal components of a seeded synthetic table,
//! found with Jacobi rotations.
//!
//! The contract is the pair of facts that make a set of axes the principal ones: the
//! scores on different axes do not vary together, and their variances add up to the
//! variance of the table. Turning the first two axes breaks the first fact.

use crate::dag::SelectionMask;
use crate::fmt::{cos_compact, fmt_fixed2, fmt_fixed4};
use crate::n11_n14::{
    brushed_points, join, normal, parse_params, percent, plot_of, run_cells, spec_string, stream,
    Cells, Param,
};
use crate::NotebookFrame;
use gg_core::{
    AxisScale, Domain, Layer, MarkKind, PanelSpec, PlotSpec, ACCENT, BLUE, CORAL, GREEN,
    TEXT_PRIMARY,
};

/// Rows of the synthetic table.
pub const ROWS: usize = 60;
const VARS: usize = 5;
/// Largest covariance between two sets of scores, as a share of the total variance, that
/// counts as none.
const TOLERANCE: f64 = 1e-9;

const PARAMS: &[Param] = &[
    Param::whole("scale", 0.0, 0.0, 1.0),
    Param::real("unit", 3.0, 1.0, 10.0),
    Param::real("noise", 0.5, 0.1, 2.0),
    Param::whole("tilt", 0.0, 0.0, 45.0),
];

type Mat = Vec<Vec<f64>>;

/// The synthetic table: V1-V3 share one hidden cause, V4 and V5 share another, and V4 is
/// written in a unit that makes its numbers `unit` times larger.
pub fn dataset(unit: f64, noise: f64) -> Mat {
    let mut rng = stream(1901, "n11-table");
    let mut main: Vec<f64> = (0..ROWS).map(|_| normal(&mut rng)).collect();
    gg_core::sort_f64_asc(&mut main);
    main.iter()
        .map(|&f| {
            let g = normal(&mut rng);
            let mut e = || noise * normal(&mut rng);
            vec![
                f + e(),
                0.9 * f + e(),
                e() - 0.7 * f,
                unit * (g + e()),
                0.6 * g + e(),
            ]
        })
        .collect()
}

fn column(rows: &[Vec<f64>], j: usize) -> Vec<f64> {
    rows.iter().map(|r| r[j]).collect()
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// Columns with their means taken off and, if `scale`, divided by their standard deviations.
fn prepared_columns(rows: &[Vec<f64>], scale: bool) -> Mat {
    (0..rows[0].len())
        .map(|j| {
            let mut c = column(rows, j);
            let m = mean(&c);
            c.iter_mut().for_each(|v| *v -= m);
            let sd = (dot(&c, &c) / (c.len() - 1) as f64).sqrt();
            if scale {
                c.iter_mut().for_each(|v| *v /= sd);
            }
            c
        })
        .collect()
}

/// Sample covariance (divisor `n - 1`) of centred columns.
fn covariance(columns: &[Vec<f64>]) -> Mat {
    let n = (columns[0].len() - 1) as f64;
    columns
        .iter()
        .map(|a| columns.iter().map(|b| dot(a, b) / n).collect())
        .collect()
}

/// Turn rows `p` and `q` of `m` through the angle with cosine `c` and sine `s`.
fn turn_rows(m: &mut [Vec<f64>], (p, q): (usize, usize), (c, s): (f64, f64)) {
    let (a, b) = (m[p].clone(), m[q].clone());
    m[p] = a.iter().zip(&b).map(|(x, y)| c * x - s * y).collect();
    m[q] = a.iter().zip(&b).map(|(x, y)| s * x + c * y).collect();
}

/// One Jacobi rotation, which makes `a[p][q]` zero.
fn jacobi_step(a: &mut Mat, axes: &mut Mat, p: usize, q: usize) {
    if a[p][q].abs() < 1e-14 {
        return;
    }
    let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
    let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
    let c = 1.0 / (t * t + 1.0).sqrt();
    let cs = (c, t * c);
    turn_rows(a, (p, q), cs);
    for row in a.iter_mut() {
        let (x, y) = (row[p], row[q]);
        row[p] = cs.0 * x - cs.1 * y;
        row[q] = cs.1 * x + cs.0 * y;
    }
    turn_rows(axes, (p, q), cs);
}

/// Eigenvectors of a symmetric matrix, one per row, with the largest eigenvalue first.
/// Each points the way its largest entry is positive.
pub fn principal_axes(mut a: Mat) -> (Vec<f64>, Mat) {
    let n = a.len();
    let mut axes: Mat = (0..n)
        .map(|i| (0..n).map(|j| f64::from(u8::from(i == j))).collect())
        .collect();
    for _ in 0..30 {
        for p in 0..n {
            for q in p + 1..n {
                jacobi_step(&mut a, &mut axes, p, q);
            }
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_unstable_by(|&i, &j| a[j][j].total_cmp(&a[i][i]));
    let values = order.iter().map(|&i| a[i][i]).collect();
    (values, order.iter().map(|&i| upright(&axes[i])).collect())
}

fn upright(v: &[f64]) -> Vec<f64> {
    let top = v
        .iter()
        .fold(0.0_f64, |t, &x| if x.abs() > t.abs() { x } else { t });
    v.iter().map(|x| x * top.signum()).collect()
}

struct Pca {
    axes: Mat,
    /// Scores on each axis, one row per axis.
    scores: Mat,
    /// Covariance of the scores: variances on the diagonal.
    spread: Mat,
    total: f64,
    tilt: f64,
    sel: SelectionMask,
}

impl Pca {
    fn new(p: &[f64], sel: &SelectionMask) -> Self {
        let columns = prepared_columns(&dataset(p[1], p[2]), p[0] > 0.0);
        let cov = covariance(&columns);
        let total = (0..VARS).map(|i| cov[i][i]).sum();
        let (_, mut axes) = principal_axes(cov);
        let angle = p[3] * core::f64::consts::PI / 180.0;
        // Taking the sine from the cosine keeps this an exact turn, and none at all at zero.
        let c = cos_compact(angle);
        turn_rows(&mut axes, (0, 1), (c, (1.0 - c * c).sqrt()));
        let scores: Mat = axes
            .iter()
            .map(|axis| (0..ROWS).map(|r| dot(axis, &column(&columns, r))).collect())
            .collect();
        Self {
            spread: covariance(&scores),
            axes,
            scores,
            total,
            tilt: p[3],
            sel: sel.clone(),
        }
    }

    fn share(&self, axis: usize) -> f64 {
        self.spread[axis][axis] / self.total
    }

    /// Largest covariance between scores on two different axes.
    fn worst_link(&self) -> f64 {
        (0..VARS)
            .flat_map(|i| (0..i).map(move |j| self.spread[i][j]))
            .fold(0.0, |w, v| w.max(v.abs()))
    }

    fn scree(&self) -> PanelSpec {
        let at = |dx: f64| (1..=VARS).map(|i| i as f64 + dx).collect::<Vec<f64>>();
        let shares: Vec<f64> = (0..VARS).map(|i| self.share(i)).collect();
        // From the second axis on: on the first, the total is the bar itself.
        let running: Vec<f64> = (2..=VARS).map(|n| shares[..n].iter().sum()).collect();
        let second_on = at(0.0).split_off(1);
        let mut bars = Layer::segments(
            at(-0.3),
            vec![0.0; VARS],
            at(0.3),
            shares.clone(),
            BLUE,
            false,
        );
        bars.mark = MarkKind::Rect;
        let labels = shares.iter().map(|&s| percent(s)).collect();
        let above = shares.iter().map(|s| s + 0.02).collect();
        PanelSpec {
            title: "Share of the spread on each axis".into(),
            x_domain: Domain::new(0.0, 6.0),
            y_domain: Domain::new(0.0, 1.2),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![
                bars,
                Layer::path(second_on.clone(), running.clone(), CORAL),
                Layer::points(second_on, running, CORAL),
                Layer::text(at(-0.3), above, labels, TEXT_PRIMARY),
                Layer::text(
                    vec![0.2],
                    vec![1.08],
                    vec!["red line: running total".into()],
                    CORAL,
                ),
            ],
        }
    }

    fn biplot(&self) -> PanelSpec {
        let (xs, ys) = (self.scores[0].clone(), self.scores[1].clone());
        let reach = xs.iter().chain(&ys).fold(0.0_f64, |m, v| m.max(v.abs()));
        let tip = |axis: usize, by: f64| -> Vec<f64> {
            self.axes[axis].iter().map(|l| l * by * reach).collect()
        };
        // V1 and V2 nearly coincide: every second name stands further out.
        let label = |axis: usize| -> Vec<f64> {
            let far = tip(axis, 1.25);
            let near = tip(axis, 0.92);
            (0..VARS)
                .map(|i| if i % 2 == 0 { near[i] } else { far[i] })
                .collect()
        };
        let mut arrows = Layer::segments(
            vec![0.0; VARS],
            vec![0.0; VARS],
            tip(0, 0.85),
            tip(1, 0.85),
            GREEN,
            false,
        );
        arrows.stroke_width = 2.4;
        let names = (1..=VARS).map(variable).collect();
        let d = Domain::new(-1.15 * reach, 1.15 * reach);
        PanelSpec {
            title: "Rows as dots, variables as green arrows".into(),
            x_domain: d,
            y_domain: d,
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![
                brushed_points(xs, ys, &self.sel, |_| ACCENT),
                arrows,
                Layer::text(label(0), label(1), names, TEXT_PRIMARY),
            ],
        }
    }
}

fn variable(i: usize) -> String {
    join(&["V", &crate::n11_n14::whole(i as f64)])
}

impl Cells for Pca {
    fn plot(&self) -> PlotSpec {
        plot_of(
            "Scree plot and biplot",
            "axis number / PC1 score",
            "share / PC2 score",
            vec![self.scree(), self.biplot()],
        )
    }

    fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let labelled = |name: String, cell: &dyn Fn(usize) -> String| {
            let mut row = vec![name];
            row.extend((0..VARS).map(cell));
            row
        };
        let heads = labelled("Item".into(), &|i| {
            join(&["PC", &crate::n11_n14::whole((i + 1) as f64)])
        });
        let mut rows = vec![labelled("Share".into(), &|i| percent(self.share(i)))];
        rows.extend((0..VARS).map(|j| labelled(variable(j + 1), &|i| fmt_fixed2(self.axes[i][j]))));
        (heads, rows)
    }

    fn verdict(&self) -> (bool, String) {
        let sum: f64 = (0..VARS).map(|i| self.spread[i][i]).sum();
        let link = self.worst_link();
        let adds_up = (sum - self.total).abs() <= TOLERANCE * self.total;
        if adds_up && link <= TOLERANCE * self.total {
            let first_two = percent(self.share(0) + self.share(1));
            return (
                true,
                join(&[
                    "no two axes' scores vary together, the five variances add up to the total of ",
                    &fmt_fixed2(self.total),
                    ", and PC1 and PC2 hold ",
                    &first_two,
                    " of it",
                ]),
            );
        }
        (
            false,
            join(&[
                "with PC1 and PC2 turned ",
                &crate::n11_n14::whole(self.tilt),
                " degrees, their scores vary together (covariance ",
                &fmt_fixed4(link),
                "), so they are no longer the principal axes",
            ]),
        )
    }
}

/// Evaluate N11.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse_params(PARAMS, spec)?;
    let compute = || Box::new(Pca::new(&p, sel)) as Box<dyn Cells>;
    Ok(run_cells("N11", spec_string(PARAMS, &p), (w, h), &compute))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(spec: &str) -> NotebookFrame {
        eval(spec, &SelectionMask::all_selected(ROWS), 900.0, 380.0).unwrap()
    }

    /// The worked example in L. I. Smith, "A tutorial on Principal Components Analysis"
    /// (University of Otago, 2002), sections 3.1-3.3: ten points, their covariance matrix,
    /// its eigenvalues and eigenvectors, as printed there.
    #[test]
    fn matches_the_worked_example_in_smith_2002() {
        let xs = [2.5, 0.5, 2.2, 1.9, 3.1, 2.3, 2.0, 1.0, 1.5, 1.1];
        let ys = [2.4, 0.7, 2.9, 2.2, 3.0, 2.7, 1.6, 1.1, 1.6, 0.9];
        let rows: Mat = xs.iter().zip(ys).map(|(&x, y)| vec![x, y]).collect();
        let cov = covariance(&prepared_columns(&rows, false));
        let near = |a: f64, b: f64| assert!((a - b).abs() < 1e-8, "{a} is not {b}");
        near(cov[0][0], 0.616555556);
        near(cov[0][1], 0.615444444);
        near(cov[1][1], 0.716555556);
        let (values, axes) = principal_axes(cov);
        near(values[0], 1.28402771);
        near(values[1], 0.0490833989);
        near(axes[0][0].abs(), 0.677873399);
        near(axes[0][1].abs(), 0.735178656);
        near(dot(&axes[0], &axes[1]), 0.0);
    }

    /// [[2, 1], [1, 2]] has eigenvalues 3 and 1 on the diagonals, by hand.
    #[test]
    fn finds_hand_worked_eigenvectors() {
        let (values, axes) = principal_axes(vec![vec![2.0, 1.0], vec![1.0, 2.0]]);
        assert!((values[0] - 3.0).abs() < 1e-12 && (values[1] - 1.0).abs() < 1e-12);
        assert!((axes[0][0] - 0.5_f64.sqrt()).abs() < 1e-12);
        assert_eq!(
            principal_axes(vec![vec![1.0, 0.0], vec![0.0, 4.0]]).0,
            [4.0, 1.0]
        );
    }

    /// `upright` flips a vector so that its entry of largest absolute value comes out
    /// positive, and leaves a zero vector as it is.
    #[test]
    fn upright_flips_by_the_largest_absolute_entry() {
        let flipped = upright(&[0.2, -0.9, 0.1]);
        let want = [-0.2, 0.9, -0.1];
        for (i, (got, exp)) in flipped.iter().zip(want).enumerate() {
            assert!((got - exp).abs() < 1e-12, "entry {i}: {got} is not {exp}");
        }
        let zero = upright(&[0.0, 0.0]);
        assert!(
            zero.iter().all(|x| x.abs() < 1e-12),
            "zero vector became {zero:?}"
        );
    }

    #[test]
    fn holds_for_every_table_and_breaks_for_every_turn() {
        for scale in ["0", "1"] {
            for unit in ["1.00", "3.00", "10.00"] {
                for noise in ["0.10", "0.50", "2.00"] {
                    let spec = ["scale=", scale, "\nunit=", unit, "\nnoise=", noise].concat();
                    let f = frame(&spec);
                    assert!(f.assertion_ok, "{spec}: {}", f.assertion_msg);
                    for tilt in ["\ntilt=1", "\ntilt=45"] {
                        let turned = frame(&[&spec, tilt].concat());
                        assert!(!turned.assertion_ok, "{spec}{tilt}");
                        assert!(turned.assertion_msg.contains("vary together"));
                    }
                }
            }
        }
    }

    /// A variable in a bigger unit takes over the first axis until the columns are scaled.
    #[test]
    fn scaling_the_columns_makes_the_unit_irrelevant() {
        let plot = |s: &str| frame(s).plot.to_svg();
        assert_eq!(plot("scale=1\nunit=1.00"), plot("scale=1\nunit=10.00"));
        assert_ne!(plot("scale=0\nunit=1.00"), plot("scale=0\nunit=10.00"));
        let loud = frame("scale=0\nunit=10.00").table_rows[4][1].clone();
        assert_eq!(loud, "1.00", "V4 is PC1");
    }

    #[test]
    fn the_locked_hash_is_the_table() {
        let mut text = String::from("v1,v2,v3,v4,v5\n");
        for r in dataset(3.0, 0.5) {
            let cells: Vec<String> = r.iter().map(|&v| fmt_fixed4(v)).collect();
            text.push_str(&cells.join(","));
            text.push('\n');
        }
        assert_eq!(
            crate::crypto::sha256_hex(text.as_bytes()),
            "d2100e1675678efc231927fa8b9551e5f48f434a6bdc0bf76a26ed03b41ba47a"
        );
    }
}

#[cfg(test)]
mod ipw479_hand_derived_pca {
    use super::*;

    /// [[-2, -1], [-1, -2]] has eigenvalues -1 and -3. Largest first means -1 leads, and
    /// its axis sits at 45 degrees: both components have size 1/sqrt(2), not 0.70711.
    #[test]
    fn negative_matrix_orders_eigenvalues_largest_first() {
        let root = std::f64::consts::FRAC_1_SQRT_2;
        let (values, axes) = principal_axes(vec![vec![-2.0, -1.0], vec![-1.0, -2.0]]);
        assert!((values[0] + 1.0).abs() < 1e-9 && (values[1] + 3.0).abs() < 1e-9);
        assert!(axes[0].iter().all(|x| (x.abs() - root).abs() < 1e-9));
    }

    /// On a tie of absolute values, `upright` keeps the first entry (0.5), since a later
    /// entry must be strictly larger to take over. [0.5, -0.5] stays as it is.
    #[test]
    fn upright_tie_keeps_the_first_entry() {
        let f = upright(&[0.5, -0.5]);
        assert!((f[0] - 0.5).abs() < 1e-12 && (f[1] + 0.5).abs() < 1e-12);
    }
}
