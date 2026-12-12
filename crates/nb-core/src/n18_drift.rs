//! N18 (`hardy-weinberg-wright-fisher-drift`): a Hardy-Weinberg test on Ford's published
//! scarlet tiger moth counts, beside a seeded Wright-Fisher simulation of genetic drift.

use crate::crypto::{derive_cell_seed, ChaCha8Rng};
use crate::dag::SelectionMask;
use crate::nb_kit::{
    chosen, count, dashed, dot, grid, join, line, number, panel, param, parse_params, plot, run,
    spec_string, Kernel, Param,
};
use crate::NotebookFrame;
use gg_core::{Color, Layer, PanelSpec, PlotIr, ACCENT, BLUE, CORAL, GREEN, TEXT_MUTED};

pub const SEED: u64 = 1908;
/// Simulated populations.
pub const POPULATIONS: usize = 24;
/// Scarlet tiger moths: white-spotted, intermediate, little spotting (Ford 1971).
pub const MOTHS: [f64; 3] = [1469.0, 138.0, 5.0];
/// 5% point of chi-square with one degree of freedom.
pub const LIMIT: f64 = 3.84;

const PARAMS: [Param; 5] = [
    param("middle", 138.0, 40.0, 260.0, 0),
    param("pop_size", 50.0, 5.0, 200.0, 0),
    param("generations", 40.0, 5.0, 80.0, 0),
    param("advantage", 0.0, 0.0, 0.3, 2),
    param("view", 0.0, 0.0, 1.0, 0),
];

/// Counts Hardy-Weinberg predicts from the allele shares in `seen`.
pub fn hardy_weinberg(seen: [f64; 3]) -> [f64; 3] {
    let n: f64 = seen.iter().sum();
    let p = (2.0 * seen[0] + seen[1]) / (2.0 * n);
    [
        n * p * p,
        2.0 * n * p * (1.0 - p),
        n * (1.0 - p) * (1.0 - p),
    ]
}

/// Chi-square distance between seen and predicted counts.
pub fn chi_square(seen: [f64; 3]) -> f64 {
    let want = hardy_weinberg(seen);
    seen.iter()
        .zip(want)
        .map(|(o, e)| (o - e) * (o - e) / e)
        .sum()
}

/// Heterozygosity drift alone predicts after `t` generations, from a half-and-half start.
pub fn drift_heterozygosity(pop_size: f64, t: f64) -> f64 {
    let keep: f64 = 1.0 - 0.5 / pop_size;
    0.5 * keep.powi(t as i32)
}

/// One population's allele share, generation by generation: each of the `2N` copies in the
/// next generation is a copy of allele A with chance `p`, nudged up by `advantage`.
pub fn wright_fisher(
    rng: &mut ChaCha8Rng,
    pop_size: usize,
    gens: usize,
    advantage: f64,
) -> Vec<f64> {
    let copies = 2 * pop_size;
    let mut p = 0.5;
    let mut out = vec![p];
    for _ in 0..gens {
        let chance = p * (1.0 + advantage) / (1.0 + p * advantage);
        let hits = (0..copies).filter(|_| rng.next_f64() < chance).count();
        p = hits as f64 / copies as f64;
        out.push(p);
    }
    out
}

fn mean(v: impl Iterator<Item = f64> + Clone) -> f64 {
    let n = v.clone().count() as f64;
    v.sum::<f64>() / n
}

/// Simulated runs and the two checks.
#[derive(Default)]
pub struct Model {
    seen: [f64; 3],
    chi: f64,
    runs: Vec<Vec<f64>>,
    /// Mean heterozygosity across populations, by generation.
    mixed: Vec<f64>,
    /// Heterozygosity drift predicts, by generation.
    theory: Vec<f64>,
    /// How far the last generation may miss before the claim fails.
    slack: f64,
}

struct Drift([Param; 5]);

fn simulate(sel: &SelectionMask, pop: usize, gens: usize, advantage: f64) -> Vec<Vec<f64>> {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(SEED, "populations", "v1"));
    let all: Vec<Vec<f64>> = (0..POPULATIONS)
        .map(|_| wright_fisher(&mut rng, pop, gens, advantage))
        .collect();
    chosen(sel, POPULATIONS, 4)
        .iter()
        .map(|&i| all[i].clone())
        .collect()
}

/// Three standard errors of the last generation's mean, and never under 0.03.
fn slack(runs: &[Vec<f64>], last: usize, centre: f64) -> f64 {
    let n = runs.len() as f64;
    let spread: f64 = runs
        .iter()
        .map(|r| 2.0 * r[last] * (1.0 - r[last]) - centre)
        .map(|d| d * d)
        .sum();
    (3.0 * (spread / (n - 1.0) / n).sqrt()).max(0.03)
}

fn moth_panel(m: &Model) -> PanelSpec {
    let xs = grid(40.0, 260.0, 60);
    let ys = xs
        .iter()
        .map(|&h| chi_square([MOTHS[0], h, MOTHS[2]]))
        .collect();
    panel(
        "Moths: distance from Hardy-Weinberg",
        (40.0, 260.0),
        (0.0, 40.0),
        vec![
            line((40.0, LIMIT), (260.0, LIMIT), CORAL),
            Layer::path(xs, ys, BLUE),
            dot(m.seen[1], m.chi, GREEN),
        ],
    )
}

const FAINT: Color = Color::rgba(BLUE.r, BLUE.g, BLUE.b, 140);

fn runs_panel(m: &Model) -> PanelSpec {
    let gens = m.theory.len() - 1;
    let xs = grid(0.0, gens as f64, gens);
    let mut layers: Vec<Layer> = m
        .runs
        .iter()
        .map(|r| {
            let mut l = Layer::path(xs.clone(), r.clone(), FAINT);
            l.stroke_width = 1.0;
            l
        })
        .collect();
    let middle = (0..=gens)
        .map(|t| mean(m.runs.iter().map(|r| r[t])))
        .collect();
    let mut avg = Layer::path(xs, middle, ACCENT);
    avg.stroke_width = 3.0;
    layers.push(avg);
    layers.push(line((0.0, 0.5), (gens as f64, 0.5), TEXT_MUTED));
    panel(
        "Drift: allele share, one line each",
        (0.0, gens as f64),
        (0.0, 1.0),
        layers,
    )
}

fn mixed_panel(m: &Model) -> PanelSpec {
    let gens = m.theory.len() - 1;
    let xs = grid(0.0, gens as f64, gens);
    let end = gens as f64;
    let bar = Layer::segments(
        vec![end * 0.995],
        vec![m.theory[gens] - m.slack],
        vec![end * 0.995],
        vec![m.theory[gens] + m.slack],
        GREEN,
        false,
    );
    panel(
        "Mixed share: coral run, green theory",
        (0.0, end),
        (0.0, 0.6),
        vec![
            Layer::path(xs.clone(), m.mixed.clone(), CORAL),
            dashed(Layer::path(xs, m.theory.clone(), GREEN)),
            bar,
        ],
    )
}

impl Kernel for Drift {
    type Model = Model;
    const CODE: &'static str = "N18";
    const HEADERS: &'static [&'static str] = &["Quantity", "Seen", "Predicted", "Difference"];

    fn solve(&self, sel: &SelectionMask) -> Model {
        let [middle, pop, gens, advantage, _] = self.0.map(|p| p.value);
        let seen = [MOTHS[0], middle, MOTHS[2]];
        let last = gens as usize;
        let runs = simulate(sel, pop as usize, last, advantage);
        let mixed: Vec<f64> = (0..=last)
            .map(|t| mean(runs.iter().map(|r| 2.0 * r[t] * (1.0 - r[t]))))
            .collect();
        Model {
            seen,
            chi: chi_square(seen),
            slack: slack(&runs, last, mixed[last]),
            theory: (0..=last)
                .map(|t| drift_heterozygosity(pop, t as f64))
                .collect(),
            runs,
            mixed,
        }
    }

    fn plot(&self, m: &Model, size: (f64, f64)) -> PlotIr {
        let right = if self.0[4].value > 0.5 {
            mixed_panel(m)
        } else {
            runs_panel(m)
        };
        plot(
            "Hardy-Weinberg and genetic drift",
            ("middle count, generation", "distance, share"),
            size,
            vec![moth_panel(m), right],
        )
    }

    fn rows(&self, m: &Model) -> Vec<Vec<String>> {
        let want = hardy_weinberg(m.seen);
        let last = m.theory.len() - 1;
        let row = |name: &str, a: f64, b: f64, d: u8| {
            vec![name.into(), number(a, d), number(b, d), number(a - b, d)]
        };
        let mut rows: Vec<Vec<String>> = ["White-spotted", "Middle", "Little spotting"]
            .iter()
            .zip(m.seen.iter().zip(want))
            .map(|(name, (&o, e))| row(name, o, e, 2))
            .collect();
        rows.push(row("Chi-square (limit 3.84)", m.chi, LIMIT, 2));
        rows.push(row(
            "Mixed share, last generation",
            m.mixed[last],
            m.theory[last],
            3,
        ));
        rows
    }

    fn verdict(&self, m: &Model) -> (bool, String) {
        let last = m.theory.len() - 1;
        let moths = m.chi < LIMIT;
        let drift = (m.mixed[last] - m.theory[last]).abs() <= m.slack;
        let msg = join(&[
            "moths chi-square ",
            &number(m.chi, 2),
            if moths {
                " is under 3.84"
            } else {
                " is over 3.84"
            },
            "; mixed share after ",
            &count(last),
            " generations is ",
            &number(m.mixed[last], 3),
            ", drift alone predicts ",
            &number(m.theory[last], 3),
            " give or take ",
            &number(m.slack, 3),
        ]);
        (moths && drift, msg)
    }

    fn spec(&self) -> String {
        spec_string(&self.0)
    }
}

/// Evaluate N18 from its `key=val` spec.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    Ok(run(&Drift(parse_params(PARAMS, spec)?), sel, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn full() -> SelectionMask {
        SelectionMask::all_selected(POPULATIONS)
    }

    /// E. B. Ford's scarlet tiger moths, worked through on Wikipedia's "Hardy-Weinberg
    /// principle": predicted 1467.4, 141.2 and 3.4, chi-square 0.83 from rounded counts.
    #[test]
    fn ford_scarlet_tiger_moths() {
        let want = hardy_weinberg(MOTHS);
        for (got, printed) in want.iter().zip([1467.4, 141.2, 3.4]) {
            assert!((got - printed).abs() < 0.06, "{got} vs {printed}");
        }
        assert!(
            (chi_square(MOTHS) - 0.83).abs() < 0.01,
            "{}",
            chi_square(MOTHS)
        );
        // A population already in Hardy-Weinberg proportions is at distance zero.
        assert!(chi_square([25.0, 50.0, 25.0]).abs() < 1e-12);
    }

    /// By hand: one individual is two copies, so one generation of drift halves the
    /// heterozygosity, 0.5 to 0.25; and many one-individual runs agree.
    #[test]
    fn one_individual_halves_heterozygosity() {
        assert!((drift_heterozygosity(1.0, 1.0) - 0.25).abs() < 1e-12);
        let mut rng = ChaCha8Rng::from_seed(7);
        let h = mean(
            (0..4000)
                .map(|_| wright_fisher(&mut rng, 1, 1, 0.0)[1])
                .map(|p| 2.0 * p * (1.0 - p))
                .collect::<Vec<_>>()
                .into_iter(),
        );
        assert!((h - 0.25).abs() < 0.02, "{h}");
    }

    /// By hand: half-and-half at generation 0 is 0.5 at any size; at size 2 one generation
    /// keeps 1 - 0.5/2 = 0.75 of it, so 0.375.
    #[test]
    fn drift_heterozygosity_edges() {
        assert!((drift_heterozygosity(50.0, 0.0) - 0.5).abs() < 1e-12);
        assert!((drift_heterozygosity(2.0, 1.0) - 0.375).abs() < 1e-12);
    }

    /// By hand: both runs sit at 0.5 with centre 0.5, so every deviation is 0 and the
    /// spread is 0; the slack is the 0.03 floor.
    #[test]
    fn slack_never_under_floor() {
        let runs = vec![vec![0.5], vec![0.5]];
        assert!((slack(&runs, 0, 0.5) - 0.03).abs() < 1e-12);
    }

    /// The page's contract, and the two ways to break it.
    #[test]
    fn neutral_drift_matches_theory_and_selection_does_not() {
        for spec in [
            "",
            "pop_size=20",
            "pop_size=200",
            "generations=80",
            "generations=5",
        ] {
            let f = eval(spec, &full(), 640.0, 380.0).unwrap();
            assert!(f.assertion_ok, "{spec}: {}", f.assertion_msg);
        }
        for spec in ["advantage=0.20", "middle=60"] {
            let f = eval(spec, &full(), 640.0, 380.0).unwrap();
            assert!(!f.assertion_ok, "{spec}: {}", f.assertion_msg);
        }
        assert!(eval("pop_size=1", &full(), 640.0, 380.0).is_err());
    }

    #[test]
    fn brushing_keeps_only_those_populations() {
        let mut sel = SelectionMask::empty(POPULATIONS);
        (0..6).for_each(|i| sel.select(i));
        assert_eq!(Drift(PARAMS).solve(&sel).runs.len(), 6);
        let some = eval("view=1", &sel, 375.0, 460.0).unwrap();
        let all = eval("view=1", &full(), 375.0, 460.0).unwrap();
        assert_ne!(some.plot.digest_hex(), all.plot.digest_hex());
    }

    #[test]
    fn table_file_holds_these_counts() {
        let file =
            include_str!("../../../site/content/notebooks/data/scarlet_tiger_moth_ford_1971.csv");
        let mut csv = String::from("phenotype,moths\n");
        for (name, n) in ["white_spotted", "intermediate", "little_spotting"]
            .iter()
            .zip(MOTHS)
        {
            csv.push_str(&join(&[name, ",", &number(n, 0), "\n"]));
        }
        assert_eq!(csv, file);
        crate::nb_kit::assert_locked("ford-scarlet-tiger-moth", file.as_bytes());
    }
}

#[cfg(test)]
mod slack_bounds {
    use super::*;

    /// By hand: three runs at 0.0075 with centre 0.0 give 3 sqrt(2) r (1 - r) = 0.031581,
    /// about 5 percent above the 0.03 floor, so the three-standard-error branch is returned.
    #[test]
    fn slack_above_floor_is_three_standard_errors() {
        let runs = vec![vec![0.007_5]; 3];
        assert!((slack(&runs, 0, 0.0) - 0.031_581).abs() < 1e-6);
    }

    /// By hand: three runs at 0.0066 give about 0.027817, about 7 percent under the floor,
    /// so the floor 0.03 is returned.
    #[test]
    fn slack_below_floor_returns_floor() {
        let runs = vec![vec![0.006_6]; 3];
        assert!((slack(&runs, 0, 0.0) - 0.03).abs() < 1e-9);
    }

    /// By hand: runs at 0.5 with centre 0.25 give deviation 0.5 - 0.25 = 0.25, so slack is
    /// 3 * 0.25 / sqrt(2) = 0.530330; dropping the centre term would give a different value.
    #[test]
    fn slack_subtracts_centre_from_each_run() {
        let runs = vec![vec![0.5]; 3];
        assert!((slack(&runs, 0, 0.25) - 0.530_330).abs() < 1e-6);
    }
}
