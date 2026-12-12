//! N15 (`decision-tree-gini-entropy-pruning`): a CART classification tree grown with Gini or
//! entropy splits on disclosed synthetic data, then cut back by weakest-link
//! (cost-complexity) pruning and scored on fresh rows.

use crate::crypto::{derive_cell_seed, ChaCha8Rng};
use crate::dag::SelectionMask;
use crate::nb_kit::{
    chosen, count, dot, join, number, panel, param, parse_params, plot, run, spec_string, tint,
    Kernel, Param,
};
use crate::NotebookFrame;
use gg_core::{Color, Layer, PlotIr, BLUE, CORAL, GREEN};

pub const SEED: u64 = 1984;
pub const TRAIN_ROWS: usize = 80;
pub const TEST_ROWS: usize = 400;

const PARAMS: [Param; 4] = [
    param("criterion", 0.0, 0.0, 1.0, 0),
    param("max_depth", 6.0, 1.0, 6.0, 0),
    param("alpha", 0.02, 0.0, 0.3, 3),
    param("flip", 0.15, 0.0, 0.4, 2),
];

/// One labelled point in the unit square.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub x: [f64; 2],
    pub label: usize,
}

/// Draw `n` points: class 1 is the L-shaped region, then a share `flip` of labels is reversed.
pub fn draw(cell: &str, n: usize, flip: f64) -> Vec<Point> {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(SEED, cell, "v1"));
    let mut pts: Vec<Point> = (0..n)
        .map(|_| {
            let x = [rng.next_f64(), rng.next_f64()];
            let truth = x[0] > 0.6 || (x[0] > 0.25 && x[1] > 0.55);
            let flipped = rng.next_f64() < flip;
            Point {
                x,
                label: usize::from(truth != flipped),
            }
        })
        .collect();
    pts.sort_by(|a, b| a.x[0].total_cmp(&b.x[0]));
    pts
}

/// Gini impurity (`entropy = false`) or entropy in bits of a two-class count.
pub fn impurity(counts: [f64; 2], entropy: bool) -> f64 {
    let n = counts[0] + counts[1];
    let mut total = if entropy { 0.0 } else { 1.0 };
    for c in counts {
        let p = c / n;
        if !entropy {
            total -= p * p;
        } else if p > 0.0 {
            total -= p * p.ln() / core::f64::consts::LN_2;
        }
    }
    total
}

/// Impurity of the whole minus the size-weighted impurity of its parts.
pub fn impurity_drop(parts: &[[f64; 2]], entropy: bool) -> f64 {
    let mut all = [0.0; 2];
    let mut inside = 0.0;
    for p in parts {
        all[0] += p[0];
        all[1] += p[1];
        inside += (p[0] + p[1]) * impurity(*p, entropy);
    }
    impurity(all, entropy) - inside / (all[0] + all[1])
}

/// One tree node; `kids` is `None` for a leaf.
#[derive(Clone, Debug)]
pub struct Node {
    pub axis: usize,
    pub cut: f64,
    pub kids: Option<(usize, usize)>,
    pub counts: [usize; 2],
}

impl Node {
    fn guess(&self) -> usize {
        usize::from(self.counts[1] > self.counts[0])
    }

    fn wrong(&self) -> usize {
        self.counts[0].min(self.counts[1])
    }
}

/// A classification tree; node 0 is the root.
#[derive(Clone, Debug, Default)]
pub struct Tree {
    pub nodes: Vec<Node>,
}

fn tally(pts: &[Point]) -> [usize; 2] {
    let ones = pts.iter().filter(|p| p.label == 1).count();
    [pts.len() - ones, ones]
}

fn as_f64(c: [usize; 2]) -> [f64; 2] {
    [c[0] as f64, c[1] as f64]
}

/// Best cut along one axis as `(drop, cut)`.
fn best_on_axis(pts: &mut [Point], axis: usize, entropy: bool) -> Option<(f64, f64)> {
    pts.sort_by(|a, b| a.x[axis].total_cmp(&b.x[axis]));
    let all = tally(pts);
    let mut left = [0usize; 2];
    let mut best: Option<(f64, f64)> = None;
    for pair in pts.windows(2) {
        left[pair[0].label] += 1;
        let right = [all[0] - left[0], all[1] - left[1]];
        let drop = impurity_drop(&[as_f64(left), as_f64(right)], entropy);
        let apart = pair[0].x[axis] < pair[1].x[axis];
        if apart && best.is_none_or(|b| drop > b.0 + 1e-12) {
            best = Some((drop, 0.5 * (pair[0].x[axis] + pair[1].x[axis])));
        }
    }
    best
}

impl Tree {
    /// Grow until a node is pure, too deep, or has no useful cut.
    pub fn grow(pts: &[Point], depth: usize, entropy: bool) -> Self {
        let mut t = Self::default();
        t.add(&mut pts.to_vec(), depth, entropy);
        t
    }

    fn add(&mut self, pts: &mut [Point], depth: usize, entropy: bool) -> usize {
        let counts = tally(pts);
        let id = self.nodes.len();
        let mut node = Node {
            axis: 0,
            cut: 0.0,
            kids: None,
            counts,
        };
        self.nodes.push(node.clone());
        if depth == 0 || counts[0] == 0 || counts[1] == 0 {
            return id;
        }
        let mut best = (1e-9, 0.0, 2);
        for axis in 0..2 {
            if let Some((drop, cut)) = best_on_axis(pts, axis, entropy) {
                if drop > best.0 {
                    best = (drop, cut, axis);
                }
            }
        }
        if best.2 < 2 {
            (node.cut, node.axis) = (best.1, best.2);
            pts.sort_by(|a, b| a.x[node.axis].total_cmp(&b.x[node.axis]));
            let mid = pts.partition_point(|p| p.x[node.axis] <= node.cut);
            let (l, r) = pts.split_at_mut(mid);
            node.kids = Some((
                self.add(l, depth - 1, entropy),
                self.add(r, depth - 1, entropy),
            ));
            self.nodes[id] = node;
        }
        id
    }

    /// Predicted class of a point.
    pub fn predict(&self, x: [f64; 2]) -> usize {
        let mut n = &self.nodes[0];
        while let Some((l, r)) = n.kids {
            n = &self.nodes[if x[n.axis] <= n.cut { l } else { r }];
        }
        n.guess()
    }

    /// Wrong answers on a set of points.
    pub fn errors(&self, pts: &[Point]) -> usize {
        pts.iter().filter(|p| self.predict(p.x) != p.label).count()
    }

    /// Leaves and training mistakes below a node.
    pub fn below(&self, id: usize) -> (usize, usize) {
        match self.nodes[id].kids {
            None => (1, self.nodes[id].wrong()),
            Some((l, r)) => {
                let (a, b) = (self.below(l), self.below(r));
                (a.0 + b.0, a.1 + b.1)
            }
        }
    }

    /// Visit each live node with its box `[x0, y0, x1, y1]`.
    fn walk(&self, id: usize, bx: [f64; 4], f: &mut dyn FnMut(usize, [f64; 4])) {
        f(id, bx);
        let n = &self.nodes[id];
        if let Some((l, r)) = n.kids {
            let (mut lo, mut hi) = (bx, bx);
            lo[n.axis + 2] = n.cut;
            hi[n.axis] = n.cut;
            self.walk(l, lo, f);
            self.walk(r, hi, f);
        }
    }

    /// The branch whose removal costs least training error per leaf saved.
    fn weakest(&self) -> Option<(f64, usize)> {
        let mut best: Option<(f64, usize)> = None;
        let total = (self.nodes[0].counts[0] + self.nodes[0].counts[1]) as f64;
        self.walk(0, [0.0, 0.0, 1.0, 1.0], &mut |id, _| {
            let (leaves, wrong) = self.below(id);
            if leaves > 1 {
                let g = (self.nodes[id].wrong() - wrong) as f64 / (total * (leaves - 1) as f64);
                if best.is_none_or(|b| g < b.0) {
                    best = Some((g, id));
                }
            }
        });
        best
    }
}

/// One step of the pruning path.
#[derive(Clone, Debug)]
pub struct Step {
    pub alpha: f64,
    pub tree: Tree,
    pub leaves: usize,
    pub train_wrong: usize,
    pub test_wrong: usize,
}

/// Weakest-link pruning path, from the full tree to the root alone.
pub fn prune_path(full: Tree, test: &[Point]) -> Vec<Step> {
    let mut out = Vec::new();
    let mut alpha: f64 = 0.0;
    let mut tree = full;
    loop {
        let (leaves, train_wrong) = tree.below(0);
        out.push(Step {
            alpha,
            leaves,
            train_wrong,
            test_wrong: tree.errors(test),
            tree: tree.clone(),
        });
        let Some((g, id)) = tree.weakest() else {
            return out;
        };
        alpha = alpha.max(g);
        tree.nodes[id].kids = None;
    }
}

/// Training rows, pruning path and the step the reader's alpha picks.
#[derive(Default)]
pub struct Model {
    train: Vec<Point>,
    path: Vec<Step>,
    pick: usize,
}

struct Cart([Param; 4]);

const ZERO_TINT: Color = Color::rgba(BLUE.r, BLUE.g, BLUE.b, 46);
const ONE_TINT: Color = Color::rgba(CORAL.r, CORAL.g, CORAL.b, 46);

fn map_layers(m: &Model) -> Vec<Layer> {
    let tree = &m.path[m.pick].tree;
    let mut layers = Vec::new();
    tree.walk(0, [0.0, 0.0, 1.0, 1.0], &mut |id, b| {
        let n = &tree.nodes[id];
        if n.kids.is_none() {
            let color = [ZERO_TINT, ONE_TINT][n.guess()];
            layers.push(tint((b[0], b[1]), (b[2], b[3]), color));
        }
    });
    let mut pts = Layer::points(
        m.train.iter().map(|p| p.x[0]).collect(),
        m.train.iter().map(|p| p.x[1]).collect(),
        BLUE,
    );
    pts.colors = m.train.iter().map(|p| [BLUE, CORAL][p.label]).collect();
    layers.push(pts);
    layers
}

fn share(wrong: usize, n: usize) -> f64 {
    wrong as f64 / n as f64
}

fn error_layers(m: &Model) -> Vec<Layer> {
    let xs: Vec<f64> = m.path.iter().map(|s| s.leaves as f64).collect();
    let train: Vec<f64> = m
        .path
        .iter()
        .map(|s| share(s.train_wrong, m.train.len()))
        .collect();
    let test: Vec<f64> = m
        .path
        .iter()
        .map(|s| share(s.test_wrong, TEST_ROWS))
        .collect();
    let picked = dot(xs[m.pick], test[m.pick], GREEN);
    vec![
        Layer::path(xs.clone(), train, BLUE),
        Layer::path(xs.clone(), test.clone(), CORAL),
        Layer::points(xs, test, CORAL),
        picked,
    ]
}

impl Kernel for Cart {
    type Model = Model;
    const CODE: &'static str = "N15";
    const HEADERS: &'static [&'static str] = &[
        "Step",
        "Starts at alpha",
        "Leaves",
        "Training error",
        "Fresh-data error",
    ];

    fn solve(&self, sel: &SelectionMask) -> Model {
        let [criterion, depth, alpha, flip] = self.0.map(|p| p.value);
        let all = draw("train", TRAIN_ROWS, flip);
        let train: Vec<Point> = chosen(sel, TRAIN_ROWS, 8).iter().map(|&i| all[i]).collect();
        let full = Tree::grow(&train, depth as usize, criterion > 0.5);
        let path = prune_path(full, &draw("test", TEST_ROWS, flip));
        let pick = path.iter().rposition(|s| s.alpha <= alpha + 1e-12);
        Model {
            train,
            pick: pick.unwrap_or(0),
            path,
        }
    }

    fn plot(&self, m: &Model, size: (f64, f64)) -> PlotIr {
        let step = &m.path[m.pick];
        let name = ["Gini tree: ", "Entropy tree: "][usize::from(self.0[0].value > 0.5)];
        let left = join(&[name, &count(step.leaves), " leaves"]);
        let widest = m.path[0].leaves as f64 + 1.0;
        plot(
            "Grow a tree, then prune it",
            ("x1, leaves", "x2, error"),
            size,
            vec![
                panel(&left, (0.0, 1.0), (0.0, 1.0), map_layers(m)),
                panel(
                    "Error: blue trained, coral fresh",
                    (0.0, widest),
                    (0.0, 0.6),
                    error_layers(m),
                ),
            ],
        )
    }

    fn rows(&self, m: &Model) -> Vec<Vec<String>> {
        m.path
            .iter()
            .enumerate()
            .map(|(i, s)| {
                vec![
                    join(&[&count(i), if i == m.pick { " (shown)" } else { "" }]),
                    number(s.alpha, 3),
                    count(s.leaves),
                    number(share(s.train_wrong, m.train.len()), 3),
                    number(share(s.test_wrong, TEST_ROWS), 3),
                ]
            })
            .collect()
    }

    fn verdict(&self, m: &Model) -> (bool, String) {
        let (full, cut) = (&m.path[0], &m.path[m.pick]);
        let msg = join(&[
            "on 400 fresh points the pruned tree (",
            &count(cut.leaves),
            " leaves) gets ",
            &count(cut.test_wrong),
            " wrong; the full tree (",
            &count(full.leaves),
            " leaves) gets ",
            &count(full.test_wrong),
            " wrong",
        ]);
        (cut.test_wrong <= full.test_wrong, msg)
    }

    fn spec(&self) -> String {
        spec_string(&self.0)
    }
}

/// Evaluate N15 from its `key=val` spec.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    Ok(run(&Cart(parse_params(PARAMS, spec)?), sel, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> SelectionMask {
        SelectionMask::all_selected(TRAIN_ROWS)
    }

    fn model(spec: &str) -> Model {
        Cart(parse_params(PARAMS, spec).unwrap()).solve(&full())
    }

    /// Quinlan (1986), "Induction of Decision Trees", Machine Learning 1:81-106, worked
    /// example: 14 Saturday mornings, 9 P and 5 N. The gains he prints are outlook 0.246,
    /// temperature 0.029, humidity 0.151 and windy 0.048 bits.
    #[test]
    fn quinlan_1986_saturday_mornings() {
        assert!((impurity([5.0, 9.0], true) - 0.940).abs() < 5e-4);
        let outlook = impurity_drop(&[[3.0, 2.0], [0.0, 4.0], [2.0, 3.0]], true);
        let temperature = impurity_drop(&[[2.0, 2.0], [2.0, 4.0], [1.0, 3.0]], true);
        let humidity = impurity_drop(&[[4.0, 3.0], [1.0, 6.0]], true);
        let windy = impurity_drop(&[[3.0, 3.0], [2.0, 6.0]], true);
        for (got, printed) in [
            (outlook, 0.246),
            (temperature, 0.029),
            (humidity, 0.151),
            (windy, 0.048),
        ] {
            assert!((got - printed).abs() < 1.1e-3, "{got} vs {printed}");
        }
        // By hand: 1 - (5/14)^2 - (9/14)^2 = 90/196.
        assert!((impurity([5.0, 9.0], false) - 90.0 / 196.0).abs() < 1e-12);
    }

    /// Three points on a line, by hand: one cut separates them, and the tree learns it.
    #[test]
    fn tiny_tree_by_hand() {
        let p = |x: f64, label| Point { x: [x, 0.5], label };
        let t = Tree::grow(&[p(0.1, 0), p(0.2, 0), p(0.8, 1)], 3, false);
        assert_eq!(t.nodes.len(), 3);
        assert!((t.nodes[0].cut - 0.5).abs() < 1e-12);
        assert_eq!((t.predict([0.3, 0.5]), t.predict([0.9, 0.5])), (0, 1));
        // Two points in the same place with different labels: no cut helps.
        assert_eq!(Tree::grow(&[p(0.5, 0), p(0.5, 1)], 3, true).nodes.len(), 1);
    }

    /// The page's contract: pruning keeps the training cost + alpha x leaves minimal along
    /// the path, and at the defaults the pruned tree does no worse on fresh points.
    #[test]
    fn pruned_tree_is_cheapest_and_no_worse_on_fresh_points() {
        for alpha in ["0.000", "0.010", "0.020", "0.050", "0.200"] {
            let m = model(&join(&["alpha=", alpha]));
            let a = crate::fmt::parse_f64_decimal(alpha).unwrap();
            let cost = |s: &Step| s.train_wrong as f64 / TRAIN_ROWS as f64 + a * s.leaves as f64;
            for s in &m.path {
                assert!(cost(&m.path[m.pick]) <= cost(s) + 1e-12);
            }
            for w in m.path.windows(2) {
                assert!(w[1].leaves < w[0].leaves && w[1].alpha >= w[0].alpha);
            }
        }
        let m = model("");
        assert!(m.path[m.pick].test_wrong < m.path[0].test_wrong);
        assert!(m.path[m.pick].leaves > 1);
    }

    #[test]
    fn too_much_pruning_is_falsified_by_the_counts() {
        let ok = eval("", &full(), 640.0, 380.0).unwrap();
        assert!(ok.assertion_ok, "{}", ok.assertion_msg);
        let bad = eval("alpha=0.300", &full(), 640.0, 380.0).unwrap();
        assert!(!bad.assertion_ok, "{}", bad.assertion_msg);
        assert!(bad.assertion_msg.starts_with("FALSIFIED: "));
        assert!(eval("alpha=-0.1", &full(), 640.0, 380.0).is_err());
        assert_ne!(
            ok.plot.digest_hex(),
            eval("criterion=1", &full(), 640.0, 380.0)
                .unwrap()
                .plot
                .digest_hex()
        );
    }

    /// Pins the generated training table the dataset lock records.
    #[test]
    fn training_table_hash_matches_the_lock() {
        let mut csv = String::from("x1,x2,label\n");
        for p in draw("train", TRAIN_ROWS, 0.15) {
            csv.push_str(&join(&[
                &crate::fmt::fmt_fixed4(p.x[0]),
                ",",
                &crate::fmt::fmt_fixed4(p.x[1]),
                ",",
                &count(p.label),
                "\n",
            ]));
        }
        crate::nb_kit::assert_locked("synth-cart-l-shape", csv.as_bytes());
    }
}

#[cfg(test)]
mod depth_boundary {
    use super::*;

    fn three_points() -> [Point; 3] {
        let p = |x: f64, label| Point { x: [x, 0.5], label };
        [p(0.1, 0), p(0.2, 0), p(0.8, 1)]
    }

    /// Depth 0 (AT the bound): the root is the only node and it is a leaf.
    #[test]
    fn depth_zero_keeps_a_single_root_leaf() {
        let t = Tree::grow(&three_points(), 0, false);
        assert_eq!(t.nodes.len(), 1);
        assert_eq!(t.nodes[0].kids, None);
    }

    /// Depth 1 (one over): one cut at 0.5 gives two pure leaves.
    #[test]
    fn depth_one_splits_once_into_two_pure_leaves() {
        let t = Tree::grow(&three_points(), 1, false);
        assert_eq!(t.nodes.len(), 3);
        assert!((t.nodes[0].cut - 0.5).abs() < 1e-12);
        assert_eq!(t.nodes[0].kids, Some((1, 2)));
        assert_eq!(t.nodes[1].counts, [2, 0]);
        assert_eq!(t.nodes[2].counts, [0, 1]);
    }
}
