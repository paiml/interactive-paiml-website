//! N09 (`bootstrap-permutation-ci`): a percentile bootstrap interval and a permutation test for
//! the gap between two groups of made-up waiting times from the seeded generator.

use crate::crypto::{derive_cell_seed, ChaCha8Rng};
use crate::dag::SelectionMask;
use crate::fmt::{fmt_fixed2, fmt_fixed4};
use crate::stat_lab::{keeps, parse, spec_of, Field};
use crate::stat_plot::{bars, dash, frame, label, panel, plot, Draft};
use crate::NotebookFrame;
use gg_core::{Layer, PanelSpec, PlotIr, ACCENT, BLUE, CORAL};

pub const ROWS: usize = 60;
pub const SEED: u64 = 2009;
/// The smallest group the brush may leave; below it every row is used.
const FEWEST: usize = 4;
const AXIS: (f64, f64) = (-6.0, 9.0);
const BAR: f64 = 0.5;
const TALLEST: f64 = 0.45;

pub const FIELDS: [Field; 4] = [
    Field::fixed2("shift", 0.0, 6.0, 3.0),
    Field::whole("reps", 200.0, 4000.0, 1000.0),
    Field::fixed2("level", 0.80, 0.99, 0.95),
    Field::whole("stat", 0.0, 1.0, 0.0),
];

/// Made-up waits in minutes: 4 plus an exponential wait averaging 4. Even rows are group A,
/// odd rows group B, before B's extra minutes are added.
pub fn waits() -> Vec<f64> {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(SEED, "n09", "waits"));
    (0..ROWS)
        .map(|_| ((4.0 - 4.0 * (1.0 - rng.next_f64()).ln()) * 10.0).round() / 10.0)
        .collect()
}

type Stat = fn(&mut [f64]) -> f64;

fn mean(v: &mut [f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

fn median(v: &mut [f64]) -> f64 {
    v.sort_unstable_by(f64::total_cmp);
    let n = v.len();
    0.5 * (v[(n - 1) / 2] + v[n / 2])
}

/// A whole number below `n`.
fn below(rng: &mut ChaCha8Rng, n: usize) -> usize {
    ((u64::from(rng.next_u32()) * n as u64) >> 32) as usize
}

/// Draw each group again with replacement, `reps` times; the sorted gaps `B - A`.
fn bootstrap(a: &[f64], b: &[f64], reps: usize, stat: Stat) -> Vec<f64> {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(SEED, "n09", "bootstrap"));
    let mut again = |g: &[f64]| {
        let mut v: Vec<f64> = (0..g.len()).map(|_| g[below(&mut rng, g.len())]).collect();
        stat(&mut v)
    };
    let mut gaps: Vec<f64> = (0..reps).map(|_| again(b) - again(a)).collect();
    gaps.sort_unstable_by(f64::total_cmp);
    gaps
}

/// Shuffle the group labels `reps` times; the gaps `B - A` that luck alone gives.
fn permute(a: &[f64], b: &[f64], reps: usize, stat: Stat) -> Vec<f64> {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(SEED, "n09", "permute"));
    let mut pool = [a, b].concat();
    (0..reps)
        .map(|_| {
            for i in (1..pool.len()).rev() {
                pool.swap(i, below(&mut rng, i + 1));
            }
            let mut mixed = pool.clone();
            let (left, right) = mixed.split_at_mut(a.len());
            stat(right) - stat(left)
        })
        .collect()
}

/// The value with share `q` of the sorted `v` below it.
fn quantile(v: &[f64], q: f64) -> f64 {
    let at = q * (v.len() - 1) as f64;
    let i = at as usize;
    let next = v[(i + 1).min(v.len() - 1)];
    v[i] + (next - v[i]) * (at - i as f64)
}

/// The share of shuffles with a gap at least as large as `gap`, counting the real one.
fn p_value(shuffled: &[f64], gap: f64) -> f64 {
    let as_far = shuffled
        .iter()
        .filter(|g| g.abs() >= gap.abs() - 1e-9)
        .count();
    (1 + as_far) as f64 / (1 + shuffled.len()) as f64
}

fn groups(sel: &SelectionMask, shift: f64) -> (Vec<f64>, Vec<f64>) {
    let all = waits();
    let pick = |brushed: bool, arm: usize| -> Vec<f64> {
        (0..ROWS)
            .filter(|&i| i % 2 == arm && (!brushed || keeps(sel, i)))
            .map(|i| all[i] + shift * arm as f64)
            .collect()
    };
    let (a, b) = (pick(true, 0), pick(true, 1));
    if a.len().min(b.len()) < FEWEST {
        (pick(false, 0), pick(false, 1))
    } else {
        (a, b)
    }
}

/// The share of `gaps` in each bar of the axis.
fn histogram(gaps: &[f64]) -> Vec<f64> {
    let mut out = vec![0.0; ((AXIS.1 - AXIS.0) / BAR) as usize];
    for g in gaps.iter().filter(|&&g| g >= AXIS.0) {
        if let Some(bar) = out.get_mut(((g - AXIS.0) / BAR) as usize) {
            *bar += 1.0 / gaps.len() as f64;
        }
    }
    out
}

struct Answer {
    gap: f64,
    range: (f64, f64),
    p: f64,
    boot: Vec<f64>,
    null: Vec<f64>,
}

fn answer(a: &mut [f64], b: &mut [f64], p: [f64; 4]) -> Answer {
    let stat: Stat = if p[3] > 0.5 { median } else { mean };
    let reps = p[1] as usize;
    let boot = bootstrap(a, b, reps, stat);
    let null = permute(a, b, reps, stat);
    let gap = stat(b) - stat(a);
    let q = (1.0 - p[2]) / 2.0;
    Answer {
        gap,
        range: (quantile(&boot, q), quantile(&boot, 1.0 - q)),
        p: p_value(&null, gap),
        boot: histogram(&boot),
        null: histogram(&null),
    }
}

fn bar_panel(title: &str, heights: &[f64], color: gg_core::Color, lines: Vec<Layer>) -> PanelSpec {
    let mut layers = vec![bars(AXIS.0, BAR, heights, color)];
    layers.extend(lines);
    panel(title, AXIS, (0.0, TALLEST), layers)
}

fn draw(ans: &Answer, size: (f64, f64)) -> PlotIr {
    let up = |x: f64, color| dash((x, 0.0), (x, TALLEST), color);
    let range = vec![
        up(ans.range.0, CORAL),
        up(ans.range.1, CORAL),
        up(0.0, gg_core::TEXT_MUTED),
        label(-5.8, 0.40, "coral: range", CORAL),
        label(-5.8, 0.36, "grey: no gap", gg_core::TEXT_MUTED),
    ];
    let observed = vec![
        up(ans.gap, CORAL),
        label(-5.8, 0.40, "coral: real gap", CORAL),
    ];
    plot(
        "Is group B really slower than A?",
        ("B minus A, minutes", "share of repeats"),
        size,
        vec![
            bar_panel("Bootstrap: draw again", &ans.boot, ACCENT, range),
            bar_panel("Permutation: shuffle labels", &ans.null, BLUE, observed),
        ],
    )
}

fn claim(ans: &Answer, level: f64) -> (bool, String) {
    let clear_of_zero = ans.range.0 > 0.0 || ans.range.1 < 0.0;
    let ok = clear_of_zero && ans.p <= 1.0 - level + 1e-9;
    let verdict = if ok {
        "both methods find a gap: "
    } else {
        "the methods do not both find a gap: "
    };
    let parts = [
        verdict,
        &fmt_fixed2(ans.gap),
        " min, range ",
        &fmt_fixed2(ans.range.0),
        " to ",
        &fmt_fixed2(ans.range.1),
        ", p = ",
        &fmt_fixed4(ans.p),
    ];
    (ok, parts.concat())
}

fn rows(a: &[f64], b: &[f64]) -> Vec<Vec<String>> {
    let n = a.len().max(b.len());
    let cell = |g: &[f64], i: usize| g.get(i).map_or(String::new(), |v| fmt_fixed2(*v));
    (0..n)
        .map(|i| vec![(i + 1).to_string(), cell(a, i), cell(b, i)])
        .collect()
}

/// Evaluate the notebook; brushed rows are the only ones used.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse(spec, &FIELDS)?;
    let (mut a, mut b) = groups(sel, p[0]);
    let table = rows(&a, &b);
    let ans = answer(&mut a, &mut b, p);
    let (ok, claim) = claim(&ans, p[2]);
    Ok(frame(Draft {
        code: "N09",
        spec: spec_of(&p, &FIELDS),
        plot: draw(&ans, (w, h)),
        headers: &["Row", "A minutes", "B minutes"],
        rows: table,
        ok,
        claim,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::colab::NotebookController;
    use crate::NotebookId;

    const CSV: &str = include_str!("../../../site/content/notebooks/data/wait_times_synthetic.csv");

    /// Worked by hand: of the 20 ways to split 1..6 into threes, only {1,2,3} | {4,5,6} and its
    /// mirror have a gap of 3, so the shuffle p-value settles at 2/20 = 0.10.
    #[test]
    fn shuffles_match_the_hand_counted_splits() {
        let (a, b) = ([1.0, 2.0, 3.0], [4.0, 5.0, 6.0]);
        let p = p_value(&permute(&a, &b, 20_000, mean), 3.0);
        assert!((p - 0.10).abs() < 0.01, "{p}");
    }

    /// Worked by hand: {1,2,3,4} has variance 5/4, so the mean of four draws from it has
    /// variance 5/16, and the gap between two such means has standard error sqrt(5/8) = 0.7906.
    #[test]
    fn bootstrap_spread_matches_hand_work() {
        let v = [1.0, 2.0, 3.0, 4.0];
        let gaps = bootstrap(&v, &v, 20_000, mean);
        let se = (gaps.iter().map(|g| g * g).sum::<f64>() / gaps.len() as f64).sqrt();
        assert!((se - 0.7906).abs() < 0.02, "{se}");
    }

    #[test]
    fn medians_and_quantiles_match_hand_work() {
        assert_eq!(median(&mut [9.0, 1.0, 4.0]), 4.0);
        assert_eq!(median(&mut [9.0, 1.0, 4.0, 2.0]), 3.0);
        let v = [0.0, 10.0, 20.0];
        assert_eq!(quantile(&v, 0.25), 5.0);
        assert_eq!(quantile(&v, 1.0), 20.0);
        assert_eq!(p_value(&[0.0, 2.0, -3.0], 3.0), 0.5);
    }

    #[test]
    fn a_brush_that_leaves_too_few_rows_uses_them_all() {
        let mut one = SelectionMask::empty(ROWS);
        one.select(0);
        assert_eq!(groups(&one, 0.0).0.len(), ROWS / 2);
        assert_eq!(rows(&[1.0], &[])[0][2], "");
        // A gap outside the axis is not drawn.
        assert_eq!(histogram(&[99.0, -99.0]).iter().sum::<f64>(), 0.0);
    }

    #[test]
    fn the_published_data_file_is_what_the_notebook_draws() {
        let mut csv = String::from("group,minutes\n");
        for (i, v) in waits().into_iter().enumerate() {
            if i % 2 == 0 {
                csv += &format!("A,{v:.1}\n");
            } else {
                csv += &format!("B,{:.1}\n", v + FIELDS[0].default);
            }
        }
        assert_eq!(csv, CSV);
    }

    /// Every button and control of N09 does something the reader can see.
    #[test]
    fn no_shift_is_falsified_and_every_control_works() {
        let id = NotebookId::from_attr("N09").unwrap();
        let defaults: [f64; 4] = core::array::from_fn(|i| FIELDS[i].default);
        assert_eq!(id.default_spec(), spec_of(&defaults, &FIELDS));
        let open =
            |w: f64, h: f64| NotebookController::new(id, w, h, "d".into(), "w".into(), "g".into());
        let mut c = open(640.0, 380.0);
        assert!(c.frame.assertion_ok, "{}", c.frame.assertion_msg);
        let first = c.frame.plot.clone();
        c.cycle_scenario();
        assert!(c.frame.assertion_ok, "{}", c.frame.assertion_msg);
        assert_ne!(c.frame.plot, first);
        c.cycle_scenario();
        assert_eq!(c.frame.plot, first);
        c.commit_brush(100.0, 20.0, 300.0, 140.0);
        assert_ne!(c.frame.plot, first, "brushing changed nothing");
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
        let mut wide = open(900.0, 380.0);
        wide.resize(343.0, 460.0);
        assert_eq!(wide.frame.plot, open(343.0, 460.0).frame.plot);
        for f in &FIELDS {
            let mut c = open(640.0, 380.0);
            let first = c.frame.plot.clone();
            let moved = [f.lo, f.hi].iter().any(|v| {
                c.set_param_value(f.key, &f.show(*v), 1.0).unwrap();
                c.frame.plot != first
            });
            assert!(moved, "{}: changes nothing", f.key);
        }
    }
}

/// The p-value tolerance is 1e-9 around the gap: a shuffle 0.95e-9 short of it still counts
/// (kills a 1e-10 tolerance), one 1.05e-9 short does not (kills a 1e-8 tolerance).
#[cfg(test)]
mod p_value_tolerance_pins {
    use super::p_value;

    #[test]
    fn a_shuffle_within_one_part_in_a_billion_of_the_gap_counts() {
        let just_inside = [0.999_999_999_05, 0.0];
        assert_eq!(p_value(&just_inside, 1.0), 2.0 / 3.0);
    }

    #[test]
    fn a_shuffle_just_outside_the_tolerance_does_not_count() {
        let just_outside = [0.999_999_998_95, 0.0];
        assert_eq!(p_value(&just_outside, 1.0), 1.0 / 3.0);
    }
}
