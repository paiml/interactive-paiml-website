//! N12 (`kmeans-elbow-silhouette-drift`): Lloyd's k-means from k-means++ or naive starts,
//! with the inertia curve and mean silhouette for one to eight clusters.
//!
//! The contract is what "finished" means for k-means: every centre is the mean of its
//! points and every point belongs to its nearest centre. Moving a centre off breaks it.

use crate::crypto::ChaCha8Rng;
use crate::dag::SelectionMask;
use crate::fmt::{fmt_fixed2, fmt_fixed3};
use crate::n11_n14::{
    brushed_points, join, normal, parse_params, percent, plot_of, run_cells, spec_string, stream,
    whole, Cells, Param,
};
use crate::NotebookFrame;
use gg_core::{
    discrete_color, AxisScale, Domain, Layer, PanelSpec, PlotSpec, CORAL, GREEN, TEXT_MUTED,
    TEXT_PRIMARY,
};

/// Points in the synthetic table.
pub const ROWS: usize = 150;
const SEED: u64 = 1957;
const MAX_K: usize = 8;
const RESTARTS: usize = 5;
const BLOBS: [P; 3] = [(0.0, 0.0), (5.0, 0.5), (2.5, 4.0)];

const PARAMS: &[Param] = &[
    Param::whole("k", 3.0, 1.0, MAX_K as f64),
    Param::whole("init", 0.0, 0.0, 1.0),
    Param::real("spread", 0.8, 0.3, 2.0),
    Param::real("shift", 0.0, 0.0, 3.0),
];

type P = (f64, f64);

/// The synthetic points: fifty around each of three places, ordered left to right.
pub fn dataset(spread: f64) -> Vec<P> {
    let mut rng = stream(SEED, "n12-points");
    let mut points: Vec<P> = (0..ROWS)
        .map(|i| {
            let (x, y) = BLOBS[i % BLOBS.len()];
            (x + spread * normal(&mut rng), y + spread * normal(&mut rng))
        })
        .collect();
    points.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
    points
}

fn dist2(a: P, b: P) -> f64 {
    (a.0 - b.0) * (a.0 - b.0) + (a.1 - b.1) * (a.1 - b.1)
}

fn nearest(p: P, centres: &[P]) -> usize {
    let mut best = 0;
    for (i, &c) in centres.iter().enumerate() {
        if dist2(p, c) < dist2(p, centres[best]) {
            best = i;
        }
    }
    best
}

/// Choose starting centres the k-means++ way: each next one is a point drawn with
/// probability proportional to its squared distance from the centres so far.
fn plus_plus(points: &[P], k: usize, rng: &mut ChaCha8Rng) -> Vec<P> {
    let first = (rng.next_f64() * points.len() as f64) as usize;
    let mut centres = vec![points[first]];
    while centres.len() < k {
        let weights: Vec<f64> = points
            .iter()
            .map(|&p| dist2(p, centres[nearest(p, &centres)]))
            .collect();
        let mut left = rng.next_f64() * weights.iter().sum::<f64>();
        let hit = weights.iter().position(|w| {
            left -= w;
            left < 0.0
        });
        centres.push(points[hit.unwrap_or(0)]);
    }
    centres
}

/// The mean of the points carrying `label`, if there are any.
fn mean_of(points: &[P], labels: &[usize], label: usize) -> Option<P> {
    let (mut x, mut y, mut n) = (0.0, 0.0, 0.0);
    for (p, _) in points.iter().zip(labels).filter(|(_, &l)| l == label) {
        x += p.0;
        y += p.1;
        n += 1.0;
    }
    (n > 0.0).then(|| (x / n, y / n))
}

/// Centres, the centre each point belongs to, and the summed squared distances to them.
#[derive(Clone)]
struct Fit {
    centres: Vec<P>,
    labels: Vec<usize>,
}

impl Fit {
    /// Lloyd's algorithm: assign every point, move every centre, until nothing changes.
    fn lloyd(points: &[P], mut centres: Vec<P>) -> Self {
        let mut labels = Vec::new();
        for _ in 0..200 {
            let next: Vec<usize> = points.iter().map(|&p| nearest(p, &centres)).collect();
            if next == labels {
                break;
            }
            labels = next;
            for (i, c) in centres.iter_mut().enumerate() {
                *c = mean_of(points, &labels, i).unwrap_or(*c);
            }
        }
        Self { centres, labels }
    }

    fn inertia(&self, points: &[P]) -> f64 {
        let pairs = points.iter().zip(&self.labels);
        pairs.map(|(&p, &l)| dist2(p, self.centres[l])).sum()
    }

    /// The best of several k-means++ starts, or the one naive start.
    fn best(points: &[P], k: usize, naive: bool) -> Self {
        if naive {
            return Self::lloyd(points, points[..k].to_vec());
        }
        let mut rng = stream(SEED, "n12-starts");
        let mut best = Self::lloyd(points, plus_plus(points, k, &mut rng));
        for _ in 1..RESTARTS {
            let next = Self::lloyd(points, plus_plus(points, k, &mut rng));
            if next.inertia(points) < best.inertia(points) {
                best = next;
            }
        }
        best
    }
}

/// Mean distance from point `i` to the other points carrying `label`.
fn mean_distance(points: &[P], labels: &[usize], i: usize, label: usize) -> Option<f64> {
    let (mut sum, mut n) = (0.0, 0.0);
    for j in (0..points.len()).filter(|&j| j != i && labels[j] == label) {
        sum += dist2(points[i], points[j]).sqrt();
        n += 1.0;
    }
    (n > 0.0).then_some(sum / n)
}

/// Rousseeuw's silhouette of point `i`; a point alone in its cluster scores 0.
fn silhouette_of(points: &[P], labels: &[usize], k: usize, i: usize) -> f64 {
    let own = mean_distance(points, labels, i, labels[i]);
    let other = (0..k)
        .filter(|&l| l != labels[i])
        .filter_map(|l| mean_distance(points, labels, i, l))
        .fold(f64::INFINITY, f64::min);
    own.map_or(0.0, |a| (other - a) / a.max(other))
}

/// Mean silhouette over all points. Needs at least two clusters.
fn silhouette(points: &[P], labels: &[usize], k: usize) -> f64 {
    let all = (0..points.len()).map(|i| silhouette_of(points, labels, k, i));
    all.sum::<f64>() / points.len() as f64
}

struct Kmeans {
    points: Vec<P>,
    k: usize,
    fit: Fit,
    /// Inertia and mean silhouette for one to eight clusters.
    sweep: Vec<P>,
    sel: SelectionMask,
}

impl Kmeans {
    fn new(p: &[f64], sel: &SelectionMask) -> Self {
        let points = dataset(p[2]);
        let k = p[0] as usize;
        let fits: Vec<Fit> = (1..=MAX_K)
            .map(|k| Fit::best(&points, k, p[1] > 0.0))
            .collect();
        let mut fit = fits[k - 1].clone();
        fit.centres[0].0 += p[3];
        let sweep = (1..=MAX_K)
            .map(|n| {
                let f = if n == k { &fit } else { &fits[n - 1] };
                let s = if n > 1 {
                    silhouette(&points, &f.labels, n)
                } else {
                    0.0
                };
                (f.inertia(&points), s)
            })
            .collect();
        Self {
            points,
            k,
            fit,
            sweep,
            sel: sel.clone(),
        }
    }

    fn inertia_share(&self, k: usize) -> f64 {
        self.sweep[k - 1].0 / self.sweep[0].0
    }

    /// How far the worst centre sits from the mean of its points.
    fn worst_offset(&self) -> f64 {
        let offs = self.fit.centres.iter().enumerate().filter_map(|(i, &c)| {
            mean_of(&self.points, &self.fit.labels, i).map(|m| dist2(m, c).sqrt())
        });
        offs.fold(0.0, f64::max)
    }

    fn clusters(&self) -> PanelSpec {
        let xs: Vec<f64> = self.points.iter().map(|p| p.0).collect();
        let ys: Vec<f64> = self.points.iter().map(|p| p.1).collect();
        let (xd, yd) = (
            Domain::from_values(&xs, 0.08),
            Domain::from_values(&ys, 0.08),
        );
        let dots = brushed_points(xs, ys, &self.sel, |i| discrete_color(self.fit.labels[i]));
        let mut centres = Layer::points(
            self.fit.centres.iter().map(|c| c.0).collect(),
            self.fit.centres.iter().map(|c| c.1).collect(),
            TEXT_PRIMARY,
        );
        centres.radius = 7.0;
        PanelSpec {
            title: "Points by cluster; large dots are centres".into(),
            x_domain: xd,
            y_domain: yd,
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![dots, centres],
        }
    }

    fn elbow(&self) -> PanelSpec {
        let ks: Vec<f64> = (1..=MAX_K).map(|k| k as f64).collect();
        let shares: Vec<f64> = (1..=MAX_K).map(|k| self.inertia_share(k)).collect();
        let sils: Vec<f64> = self.sweep[1..].iter().map(|s| s.1).collect();
        let here = self.k as f64;
        PanelSpec {
            title: "Red: inertia share. Green: silhouette".into(),
            x_domain: Domain::new(0.0, 9.0),
            y_domain: Domain::new(0.0, 1.2),
            x_scale: AxisScale::Linear,
            y_scale: AxisScale::Linear,
            layers: vec![
                Layer::segments(
                    vec![here],
                    vec![0.0],
                    vec![here],
                    vec![1.2],
                    TEXT_MUTED,
                    true,
                ),
                Layer::path(ks.clone(), shares.clone(), CORAL),
                Layer::points(ks.clone(), shares, CORAL),
                Layer::path(ks[1..].to_vec(), sils.clone(), GREEN),
                Layer::points(ks[1..].to_vec(), sils, GREEN),
                Layer::text(
                    vec![here + 0.1],
                    vec![1.08],
                    vec![join(&["k=", &whole(here)])],
                    TEXT_PRIMARY,
                ),
            ],
        }
    }
}

impl Cells for Kmeans {
    fn plot(&self) -> PlotSpec {
        plot_of(
            "k-means clusters, elbow and silhouette",
            "x / clusters (k)",
            "y / share or score",
            vec![self.clusters(), self.elbow()],
        )
    }

    fn table(&self) -> (Vec<String>, Vec<Vec<String>>) {
        let heads = ["k", "Inertia", "Share", "Silhouette"];
        let rows = (1..=MAX_K)
            .map(|k| {
                let (inertia, sil) = self.sweep[k - 1];
                vec![
                    whole(k as f64),
                    fmt_fixed2(inertia),
                    percent(self.inertia_share(k)),
                    if k > 1 { fmt_fixed3(sil) } else { "n/a".into() },
                ]
            })
            .collect();
        (heads.map(String::from).to_vec(), rows)
    }

    fn verdict(&self) -> (bool, String) {
        let pairs = self.points.iter().zip(&self.fit.labels);
        let strays = pairs
            .filter(|(&p, &l)| nearest(p, &self.fit.centres) != l)
            .count();
        let off = self.worst_offset();
        let inertia = fmt_fixed2(self.sweep[self.k - 1].0);
        if strays == 0 && off < 1e-9 {
            return (
                true,
                join(&[
                    "every point is with its nearest centre and every centre is the mean of its points; inertia ",
                    &inertia,
                ]),
            );
        }
        (
            false,
            join(&[
                "a centre sits ",
                &fmt_fixed2(off),
                " from the mean of its points and ",
                &whole(strays as f64),
                " points are nearer another centre; inertia rose to ",
                &inertia,
            ]),
        )
    }
}

/// Evaluate N12.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse_params(PARAMS, spec)?;
    let compute = || Box::new(Kmeans::new(&p, sel)) as Box<dyn Cells>;
    Ok(run_cells("N12", spec_string(PARAMS, &p), (w, h), &compute))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn frame(spec: &str) -> NotebookFrame {
        eval(spec, &SelectionMask::all_selected(ROWS), 900.0, 380.0).unwrap()
    }

    const LINE: [P; 4] = [(0.0, 0.0), (1.0, 0.0), (10.0, 0.0), (11.0, 0.0)];

    /// Points at 0, 1, 10, 11 in two pairs, worked by hand from the definitions in
    /// Rousseeuw (1987): the point at 0 has a = 1, b = 10.5, so s = 9.5 / 10.5; the point
    /// at 1 has a = 1, b = 9.5, so s = 8.5 / 9.5; the other two mirror them. Each point is
    /// half a unit from its centre, so the inertia is 4 x 0.25 = 1.
    #[test]
    fn matches_a_hand_worked_silhouette_and_inertia() {
        let fit = Fit::lloyd(&LINE, vec![LINE[0], LINE[1]]);
        assert_eq!(fit.centres, [(0.5, 0.0), (10.5, 0.0)]);
        assert_eq!(fit.labels, [0, 0, 1, 1]);
        assert!((fit.inertia(&LINE) - 1.0).abs() < 1e-12);
        let s0 = silhouette_of(&LINE, &fit.labels, 2, 0);
        assert!((s0 - 9.5 / 10.5).abs() < 1e-12);
        let want = (9.5 / 10.5 + 8.5 / 9.5) / 2.0;
        assert!((silhouette(&LINE, &fit.labels, 2) - want).abs() < 1e-12);
        // A cluster of one scores 0, and an empty one is ignored.
        assert_eq!(silhouette_of(&LINE, &[0, 1, 1, 1], 3, 0), 0.0);
        assert_eq!(mean_of(&LINE, &fit.labels, 2), None);
    }

    /// A starting centre that attracts no points keeps its old place: the centre at 100
    /// stays at 100 rather than falling back to the origin. Hand-worked: the first
    /// assignment gives labels 0,1,1,1, the next passes settle on 0,0,1,1 with centres
    /// at 0.5 and 10.5, and the third centre never moves.
    #[test]
    fn an_empty_centre_keeps_its_old_position() {
        let fit = Fit::lloyd(&LINE, vec![LINE[0], LINE[1], (100.0, 0.0)]);
        assert_eq!(fit.labels, [0, 0, 1, 1]);
        assert_eq!(fit.centres, [(0.5, 0.0), (10.5, 0.0), (100.0, 0.0)]);
    }

    /// k-means++ never starts two centres on the same spot while another is left.
    #[test]
    fn plus_plus_spreads_its_starts() {
        let mut rng = stream(SEED, "test");
        for _ in 0..50 {
            let mut c = plus_plus(&LINE, 4, &mut rng);
            c.sort_unstable_by(|a, b| a.0.total_cmp(&b.0));
            assert_eq!(c, LINE);
        }
        // Nothing left to draw from: every weight is zero.
        assert_eq!(plus_plus(&[(1.0, 1.0)], 2, &mut rng).len(), 2);
    }

    #[test]
    fn holds_for_every_setting_and_breaks_when_a_centre_moves() {
        for k in 1..=MAX_K {
            for rest in [
                "init=0\nspread=0.30",
                "init=1\nspread=0.80",
                "init=0\nspread=2.00",
            ] {
                let spec = ["k=", &whole(k as f64), "\n", rest].concat();
                let f = frame(&spec);
                assert!(f.assertion_ok, "{spec}: {}", f.assertion_msg);
                let moved = frame(&[&spec, "\nshift=0.10"].concat());
                assert!(!moved.assertion_ok, "{spec}");
                assert!(moved.assertion_msg.contains("a centre sits 0.10 from"));
            }
        }
    }

    #[test]
    fn three_blobs_bend_the_elbow_and_peak_the_silhouette_at_three() {
        let points = dataset(0.8);
        let score = |k: usize| silhouette(&points, &Fit::best(&points, k, false).labels, k);
        let best = (2..=MAX_K).max_by(|&a, &b| score(a).total_cmp(&score(b)));
        assert_eq!(best, Some(3));
        let naive = Fit::best(&points, 5, true).inertia(&points);
        assert!(naive >= Fit::best(&points, 5, false).inertia(&points));
        let table = frame("").table_rows;
        assert_eq!(table[0][3], "n/a");
        assert_eq!(table[0][2], "100.0%");
    }

    #[test]
    fn the_starting_centres_matter() {
        assert_ne!(frame("init=0").plot, frame("init=1").plot);
    }

    #[test]
    fn the_locked_hash_is_the_table() {
        let mut text = String::from("x,y\n");
        for (x, y) in dataset(0.8) {
            let cells = [crate::fmt::fmt_fixed4(x), crate::fmt::fmt_fixed4(y)];
            text.push_str(&cells.join(","));
            text.push('\n');
        }
        assert_eq!(
            crate::crypto::sha256_hex(text.as_bytes()),
            "d241d886f73d66a4cf942ccad06eb88e246430c89fc2a44149c4c9c3e4dddf93"
        );
    }
}
