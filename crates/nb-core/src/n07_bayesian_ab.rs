//! N07 (`bayesian-ab-beta-binomial`): a Beta-Binomial A/B test on made-up visitors from the
//! seeded generator. The posterior of each rate is `Beta(a + buyers, b + non-buyers)`.

use crate::crypto::{derive_cell_seed, ChaCha8Rng};
use crate::dag::SelectionMask;
use crate::fmt::{fmt_fixed2, fmt_fixed3};
use crate::stat_lab::{int, keeps, parse, spec_of, Field};
use crate::stat_plot::{dash, frame, label, panel, plot, Draft};
use crate::NotebookFrame;
use gg_core::{Color, Layer, PanelSpec, PlotIr, ACCENT, BLUE, CORAL};

pub const DAYS: usize = 30;
pub const SEED: u64 = 2007;
/// Most visitors a version can get in a day.
const MAX_VISITORS: usize = 100;
/// The chance that B beats A has to reach this.
const CONFIDENT: f64 = 0.95;
/// Cells the 0-to-1 rate axis is cut into.
const GRID: usize = 1000;
/// Cells drawn: rates up to 0.30.
const DRAWN: usize = 300;

pub const FIELDS: [Field; 4] = [
    Field::fixed2("rate_a", 0.02, 0.25, 0.10),
    Field::fixed2("rate_b", 0.02, 0.25, 0.15),
    Field::whole("visitors", 10.0, MAX_VISITORS as f64, 40.0),
    Field::whole("prior", 0.0, 1.0, 0.0),
];

/// A Beta distribution on a grid: cell heights (peak 1) and the share below each cell edge.
pub struct Beta {
    height: Vec<f64>,
    below: Vec<f64>,
}

impl Beta {
    /// `Beta(a, b)`.
    pub fn new(a: f64, b: f64) -> Self {
        let log_height: Vec<f64> = (0..GRID)
            .map(|i| {
                let p = (i as f64 + 0.5) / GRID as f64;
                (a - 1.0) * p.ln() + (b - 1.0) * (1.0 - p).ln()
            })
            .collect();
        let top = log_height.iter().fold(f64::MIN, |m, &v| m.max(v));
        let height: Vec<f64> = log_height.iter().map(|v| (v - top).exp()).collect();
        let total: f64 = height.iter().sum();
        let mut below = vec![0.0];
        let mut sum = 0.0;
        for h in &height {
            sum += h / total;
            below.push(sum);
        }
        Self { height, below }
    }

    /// The rate with share `q` of the distribution below it.
    pub fn quantile(&self, q: f64) -> f64 {
        let i = self.below[1..GRID].iter().filter(|&&s| s < q).count();
        let (lo, hi) = (self.below[i], self.below[i + 1]);
        (i as f64 + (q - lo) / (hi - lo)) / GRID as f64
    }

    /// The chance that a draw from `self` is larger than a draw from `other`.
    pub fn beats(&self, other: &Self) -> f64 {
        (0..GRID)
            .map(|i| {
                let here = self.below[i + 1] - self.below[i];
                here * 0.5 * (other.below[i] + other.below[i + 1])
            })
            .sum()
    }
}

/// Buyers per day for one version: each visitor buys when their fixed draw is below the rate,
/// so moving a slider changes only the visitors it has to.
pub fn buyers(stream: &str, rate: f64, visitors: usize) -> Vec<u32> {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(SEED, "n07", stream));
    (0..DAYS)
        .map(|_| {
            (0..MAX_VISITORS)
                .filter(|&v| (rng.next_f64() < rate) & (v < visitors))
                .count() as u32
        })
        .collect()
}

/// One kept day: its number, buyers of A and B that day, and the chance B beats A so far.
struct Day {
    number: usize,
    bought: [u32; 2],
    chance: f64,
}

struct Test {
    days: Vec<Day>,
    posteriors: [Beta; 2],
}

fn posterior(prior: f64, bought: u32, seen: u32) -> Beta {
    let (a, b) = if prior > 0.5 {
        (20.0, 180.0)
    } else {
        (1.0, 1.0)
    };
    Beta::new(a + f64::from(bought), b + f64::from(seen - bought))
}

fn run(p: [f64; 4], sel: &SelectionMask) -> Test {
    let visitors = p[2] as usize;
    let a = buyers("a", p[0], visitors);
    let b = buyers("b", p[1], visitors);
    let (mut sum, mut seen, mut days) = ([0, 0], 0, Vec::new());
    for d in (0..DAYS).filter(|&d| keeps(sel, d)) {
        sum[0] += a[d];
        sum[1] += b[d];
        seen += visitors as u32;
        let chance = posterior(p[3], sum[1], seen).beats(&posterior(p[3], sum[0], seen));
        days.push(Day {
            number: d + 1,
            bought: [a[d], b[d]],
            chance,
        });
    }
    Test {
        days,
        posteriors: sum.map(|s| posterior(p[3], s, seen)),
    }
}

fn rate_panel(posteriors: &[Beta; 2]) -> PanelSpec {
    let mut layers = Vec::new();
    for (beta, name, color, y) in [
        (&posteriors[0], "A", BLUE, 1.05),
        (&posteriors[1], "B", ACCENT, 1.14),
    ] {
        let xs = (0..DRAWN).map(|i| (i as f64 + 0.5) / GRID as f64).collect();
        layers.push(Layer::path(xs, beta.height[..DRAWN].to_vec(), color));
        layers.extend(interval(beta, name, color, y));
    }
    panel(
        "Buy rate: curve and 95% range",
        (0.0, 0.3),
        (0.0, 1.2),
        layers,
    )
}

fn interval(beta: &Beta, name: &str, color: Color, y: f64) -> [Layer; 2] {
    let (lo, hi) = (beta.quantile(0.025), beta.quantile(0.975));
    [
        Layer::segments(vec![lo], vec![y], vec![hi], vec![y], color, false),
        label(hi + 0.005, y - 0.02, name, color),
    ]
}

fn chance_panel(days: &[Day]) -> PanelSpec {
    let xs: Vec<f64> = days.iter().map(|d| d.number as f64).collect();
    let ys: Vec<f64> = days.iter().map(|d| d.chance).collect();
    let layers = vec![
        dash((0.0, CONFIDENT), (DAYS as f64, CONFIDENT), CORAL),
        label(0.5, 1.02, "0.95 line", CORAL),
        Layer::path(xs.clone(), ys.clone(), ACCENT),
        Layer::points(xs, ys, ACCENT),
    ];
    panel(
        "Chance B beats A, day by day",
        (0.0, DAYS as f64),
        (0.0, 1.2),
        layers,
    )
}

fn draw(t: &Test, size: (f64, f64)) -> PlotIr {
    plot(
        "Does version B sell more than A?",
        ("buy rate; day", "height; chance"),
        size,
        vec![rate_panel(&t.posteriors), chance_panel(&t.days)],
    )
}

fn claim(chance: f64, posteriors: &[Beta; 2]) -> (bool, String) {
    let ok = chance >= CONFIDENT;
    let verdict = if ok {
        " reaches 0.95"
    } else {
        " is below 0.95"
    };
    let [a, b] = posteriors.each_ref().map(|p| {
        let (lo, hi) = (p.quantile(0.025), p.quantile(0.975));
        [fmt_fixed3(lo), fmt_fixed3(hi)].join(" to ")
    });
    let parts = [
        "the chance that B beats A is ",
        &fmt_fixed3(chance),
        ", which",
        verdict,
        ". 95% range: A ",
        &a,
        ", B ",
        &b,
    ];
    (ok, parts.concat())
}

/// Evaluate the notebook; brushed days are the only ones counted.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse(spec, &FIELDS)?;
    let t = run(p, sel);
    let chance = t.posteriors[1].beats(&t.posteriors[0]);
    let (ok, claim) = claim(chance, &t.posteriors);
    let visitors = int(p[2]);
    let row = |d: &Day| {
        vec![
            int(d.number as f64),
            visitors.clone(),
            int(f64::from(d.bought[0])),
            int(f64::from(d.bought[1])),
            fmt_fixed2(d.chance),
        ]
    };
    Ok(frame(Draft {
        code: "N07",
        spec: spec_of(&p, &FIELDS),
        plot: draw(&t, (w, h)),
        headers: &[
            "Day",
            "Visitors each",
            "A buyers",
            "B buyers",
            "Chance B > A",
        ],
        rows: t.days.iter().map(row).collect(),
        ok,
        claim,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = include_str!("../../../site/content/notebooks/data/ab_test_synthetic.csv");

    /// Worked by hand. B ~ Beta(2,1) has density 2x, so against A ~ Beta(1,1) the chance B wins
    /// is the mean of B, 2/3. Against A ~ Beta(1,2), P(A < x) = 2x - x^2 and the integral of
    /// 2x(2x - x^2) from 0 to 1 is 4/3 - 1/2 = 5/6.
    #[test]
    fn chance_matches_hand_worked_integrals() {
        let (flat, up, down) = (
            Beta::new(1.0, 1.0),
            Beta::new(2.0, 1.0),
            Beta::new(1.0, 2.0),
        );
        assert!((flat.beats(&flat) - 0.5).abs() < 1e-9);
        assert!((up.beats(&flat) - 2.0 / 3.0).abs() < 1e-5);
        assert!((up.beats(&down) - 5.0 / 6.0).abs() < 1e-5);
    }

    /// Worked by hand: Beta(1,1) is uniform; Beta(2,1) has P(p < x) = x^2.
    #[test]
    fn ranges_match_hand_worked_quantiles() {
        let (flat, up) = (Beta::new(1.0, 1.0), Beta::new(2.0, 1.0));
        for q in [0.025, 0.5, 0.975] {
            assert!((flat.quantile(q) - q).abs() < 1e-9);
            assert!((up.quantile(q) - q.sqrt()).abs() < 1e-4);
        }
    }

    #[test]
    fn the_published_data_file_is_what_the_notebook_draws() {
        let [ra, rb, v, _] = FIELDS.map(|f| f.default);
        let (a, b) = (buyers("a", ra, v as usize), buyers("b", rb, v as usize));
        let mut csv = String::from("day,visitors_each,buyers_a,buyers_b\n");
        for d in 0..DAYS {
            csv += &format!("{},{v},{},{}\n", d + 1, a[d], b[d]);
        }
        assert_eq!(csv, CSV);
    }

    #[test]
    fn a_tie_is_falsified_and_every_control_works() {
        bench::check("N07", &FIELDS);
    }

    /// Button and control checks, run on the same controller the page uses.
    mod bench {
        use super::*;
        use crate::colab::NotebookController;
        use crate::NotebookId;

        fn open(id: NotebookId, w: f64, h: f64) -> NotebookController {
            NotebookController::new(id, w, h, "d".into(), "w".into(), "g".into())
        }

        fn check_buttons(id: NotebookId) {
            let mut c = open(id, 640.0, 380.0);
            assert!(c.frame.assertion_ok, "{}", c.frame.assertion_msg);
            let first = c.frame.plot.clone();
            c.cycle_scenario();
            assert!(c.frame.assertion_ok, "{}", c.frame.assertion_msg);
            assert_ne!(c.frame.plot, first);
            c.cycle_scenario();
            assert_eq!(c.frame.plot, first);

            c.commit_brush(100.0, 20.0, 300.0, 140.0);
            assert_ne!(c.frame.plot, first, "{id:?}: brushing changed nothing");
            c.falsify();
            assert!(c.frame.assertion_msg.starts_with("FALSIFIED: "));
            c.repair();
            assert!(c.frame.assertion_ok);
            c.falsify();
            assert!(!c.frame.assertion_ok, "{}", c.frame.assertion_msg);
            assert_ne!(c.frame.plot, first);
            c.repair();
            assert_eq!(c.frame.plot, first);
            assert!(c.apply_spec("no_equals_sign").is_err());

            let mut wide = open(id, 900.0, 380.0);
            wide.resize(343.0, 460.0);
            assert_eq!(wide.frame.plot, open(id, 343.0, 460.0).frame.plot);
        }

        fn check_controls(id: NotebookId, fields: &[Field]) {
            for f in fields {
                let mut c = open(id, 640.0, 380.0);
                let first = c.frame.plot.clone();
                let moved = [f.lo, f.hi].iter().any(|v| {
                    c.set_param_value(f.key, &f.show(*v), 1.0).unwrap();
                    c.frame.plot != first
                });
                assert!(moved, "{id:?}: {} changes nothing", f.key);
            }
        }

        /// Every button and control of notebook `code` does something the reader can see.
        pub(super) fn check<const N: usize>(code: &str, fields: &[Field; N]) {
            let id = NotebookId::from_attr(code).unwrap();
            let defaults = core::array::from_fn(|i| fields[i].default);
            assert_eq!(id.default_spec(), spec_of(&defaults, fields));
            check_buttons(id);
            check_controls(id, fields);
        }
    }
}

#[cfg(test)]
mod prior_threshold_tests {
    use super::*;

    /// Worked by hand. A prior above 0.5 selects Beta(20, 180); otherwise Beta(1, 1). At 0.4875
    /// (2.5 percent under 0.5) and exactly at 0.5 the posterior is Beta(1, 1), so every log height
    /// is 0 and every cell height is exp(0) = 1. At 0.5125 (2.5 percent over) it is Beta(20, 180),
    /// whose mode 19/198 = 0.09596 sits nearest cell 95 (centre 0.0955, distance 0.00046), not
    /// cell 96 (centre 0.0965, distance 0.00054). Kills a threshold at 0.4 (Case A gets
    /// Beta(20, 180)), a greater-or-equal test at 0.5 (the at-threshold case gets Beta(20, 180))
    /// and a threshold at 0.6 (Case B gets Beta(1, 1)).
    #[test]
    fn prior_threshold_selects_flat_or_informed_posterior() {
        let flat = posterior(0.4875, 0, 0);
        assert!(flat.height.iter().all(|&h| (h - 1.0).abs() < 1e-12));

        let at_threshold = posterior(0.5, 0, 0);
        assert!(at_threshold.height.iter().all(|&h| (h - 1.0).abs() < 1e-12));

        let informed = posterior(0.5125, 0, 0);
        let peak = informed
            .height
            .iter()
            .enumerate()
            .max_by(|x, y| x.1.total_cmp(y.1))
            .map(|(index, _)| index);
        assert_eq!(peak, Some(95));
    }
}
