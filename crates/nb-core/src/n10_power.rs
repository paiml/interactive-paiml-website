//! N10 (`power-analysis-mde-curves`): power, sample size and minimum detectable effect for a
//! two-group z-test. Nothing is measured here: every number comes from the formula.

use crate::dag::SelectionMask;
use crate::fmt::fmt_fixed3;
use crate::stat_lab::{int, keeps, normal_cdf, normal_quantile, parse, spec_of, Field};
use crate::stat_plot::{dash, frame, label, panel, plot, Draft};
use crate::NotebookFrame;
use gg_core::{Layer, PanelSpec, PlotIr, ACCENT, BLUE, CORAL};

/// Group sizes in the table: 10, 20, ... 240.
pub const ROWS: usize = 24;
const MOST: f64 = 240.0;
/// The largest group size searched for.
const LIMIT: usize = 5000;

pub const FIELDS: [Field; 5] = [
    Field::fixed2("effect", 0.10, 1.00, 0.50),
    Field::whole("n", 10.0, MOST, 80.0),
    Field::fixed2("alpha", 0.01, 0.10, 0.05),
    Field::fixed2("target", 0.50, 0.95, 0.80),
    Field::whole("tails", 1.0, 2.0, 2.0),
];

/// The test being planned.
pub struct Plan {
    effect: f64,
    target: f64,
    two_sided: bool,
    z_alpha: f64,
    z_target: f64,
}

impl Plan {
    /// Build from parameter values in `FIELDS` order.
    pub fn new(p: [f64; 5]) -> Self {
        Self {
            effect: p[0],
            target: p[3],
            two_sided: p[4] > 1.5,
            z_alpha: normal_quantile(1.0 - p[2] / p[4]),
            z_target: normal_quantile(p[3]),
        }
    }

    /// The chance of finding the effect with `n` in each group.
    pub fn power(&self, n: f64) -> f64 {
        let z = self.effect * (n / 2.0).sqrt();
        let wrong_way = if self.two_sided {
            normal_cdf(-z - self.z_alpha)
        } else {
            0.0
        };
        normal_cdf(z - self.z_alpha) + wrong_way
    }

    /// The smallest effect found with the target power.
    pub fn smallest(&self, n: f64) -> f64 {
        (self.z_alpha + self.z_target) * (2.0 / n).sqrt()
    }

    /// The smallest group size that reaches the target power.
    pub fn needed(&self) -> usize {
        let enough = |n: &usize| self.power(*n as f64) >= self.target;
        (2..LIMIT).find(enough).unwrap_or(LIMIT)
    }
}

fn curve(f: impl Fn(f64) -> f64) -> Layer {
    let xs: Vec<f64> = (1..=120).map(|i| f64::from(i) * 2.0).collect();
    let ys = xs.iter().map(|&n| f(n)).collect();
    Layer::path(xs, ys, ACCENT)
}

/// The kept group sizes as small points, and the chosen size as a large one.
fn marks(f: impl Fn(f64) -> f64, kept: &[f64], n: f64) -> [Layer; 2] {
    let mut small = Layer::points(kept.to_vec(), kept.iter().map(|&k| f(k)).collect(), BLUE);
    small.radius = 2.5;
    let mut big = Layer::points(vec![n], vec![f(n)], CORAL);
    big.radius = 6.0;
    [small, big]
}

fn curve_panel(
    title: &str,
    top: f64,
    f: impl Fn(f64) -> f64,
    mark: (&[f64], f64),
    line: (f64, &str),
) -> PanelSpec {
    let mut layers = vec![
        dash((0.0, line.0), (MOST, line.0), CORAL),
        label(160.0, line.0 - top * 0.06, line.1, CORAL),
        curve(&f),
    ];
    layers.extend(marks(&f, mark.0, mark.1));
    panel(title, (0.0, MOST), (0.0, top), layers)
}

fn draw(plan: &Plan, kept: &[f64], n: f64, size: (f64, f64)) -> PlotIr {
    plot(
        "How many people does the test need?",
        ("people in each group", "power; effect size"),
        size,
        vec![
            curve_panel(
                "Chance of finding the effect",
                1.2,
                |n| plan.power(n),
                (kept, n),
                (plan.target, "target"),
            ),
            curve_panel(
                "Smallest effect you can find",
                1.5,
                |n| plan.smallest(n),
                (kept, n),
                (plan.effect, "your effect"),
            ),
        ],
    )
}

fn claim(plan: &Plan, n: f64) -> (bool, String) {
    let power = plan.power(n);
    let ok = power >= plan.target;
    let verdict = if ok { " reaches " } else { " misses " };
    let needed = plan.needed();
    let more = if needed == LIMIT { " or more" } else { "" };
    let parts = [
        &int(n),
        " in each group gives power ",
        &fmt_fixed3(power),
        ", which",
        verdict,
        &fmt_fixed3(plan.target),
        ". It takes ",
        &int(needed as f64),
        more,
        " in each group",
    ];
    (ok, parts.concat())
}

/// Evaluate the notebook; brushed group sizes are the ones listed and marked.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse(spec, &FIELDS)?;
    let plan = Plan::new(p);
    let kept: Vec<f64> = (0..ROWS)
        .filter(|&i| keeps(sel, i))
        .map(|i| 10.0 * (i + 1) as f64)
        .collect();
    let (ok, claim) = claim(&plan, p[1]);
    let row = |&n: &f64| {
        let power = plan.power(n);
        let reaches = if power >= plan.target { "yes" } else { "no" };
        vec![
            int(n),
            fmt_fixed3(power),
            fmt_fixed3(plan.smallest(n)),
            reaches.into(),
        ]
    };
    Ok(frame(Draft {
        code: "N10",
        spec: spec_of(&p, &FIELDS),
        plot: draw(&plan, &kept, p[1], (w, h)),
        headers: &[
            "In each group",
            "Power",
            "Smallest effect",
            "Reaches target",
        ],
        rows: kept.iter().map(row).collect(),
        ok,
        claim,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = include_str!("../../../site/content/notebooks/data/power_table.csv");

    fn defaults() -> [f64; 5] {
        FIELDS.map(|f| f.default)
    }

    /// Worked by hand: n = 2 ((1.95996 + 0.84162) / 0.5)^2 = 62.79, so 63 in each group.
    /// Lehr's rule of thumb, 16 / d^2, gives 64.
    #[test]
    fn sample_size_matches_hand_work() {
        let plan = Plan::new(defaults());
        assert_eq!(plan.needed(), 63);
        assert!((plan.power(62.79) - 0.80).abs() < 1e-4);
        assert!((plan.smallest(62.79) - 0.50).abs() < 1e-4);
        assert!(((16.0 / 0.25) - plan.needed() as f64).abs() <= 1.0);
    }

    /// Worked by hand: with no effect the power is the false-alarm rate, alpha.
    #[test]
    fn no_effect_gives_alpha() {
        for tails in [1.0, 2.0] {
            let plan = Plan::new([0.0, 80.0, 0.05, 0.80, tails]);
            assert!((plan.power(80.0) - 0.05).abs() < 1e-6);
            assert_eq!(plan.needed(), LIMIT);
        }
        let plan = Plan::new([0.0, 80.0, 0.05, 0.80, 2.0]);
        assert!(claim(&plan, 80.0).1.ends_with("5000 or more in each group"));
    }

    /// One-sided, n = 2 ((1.64485 + 0.84162) / 0.5)^2 = 49.46, so 50.
    #[test]
    fn one_sided_needs_fewer() {
        let mut p = defaults();
        p[4] = 1.0;
        assert_eq!(Plan::new(p).needed(), 50);
    }

    #[test]
    fn the_published_table_is_what_the_notebook_draws() {
        let plan = Plan::new(defaults());
        let mut csv = String::from("n_per_group,power,smallest_effect\n");
        for i in 1..=ROWS {
            let n = 10.0 * i as f64;
            csv += &format!("{n},{:.3},{:.3}\n", plan.power(n), plan.smallest(n));
        }
        assert_eq!(csv, CSV);
    }

    #[test]
    fn too_few_people_is_falsified_and_every_control_works() {
        crate::stat_lab::bench::check("N10", &FIELDS);
    }

    /// Worked by hand: with the defaults, 10 in each group gives power about 0.20, which
    /// misses 0.80, and the text says it takes 63. At 80 in each group power is about 0.89,
    /// which reaches 0.80.
    #[test]
    fn claim_verdict_flips_across_target() {
        let plan = Plan::new(defaults());
        let (ok_small, text_small) = claim(&plan, 10.0);
        assert!(!ok_small);
        assert!(text_small.contains(" misses "));
        assert!(text_small.ends_with("It takes 63 in each group"));
        let (ok_large, text_large) = claim(&plan, 80.0);
        assert!(ok_large);
        assert!(text_large.contains(" reaches "));
    }
}
