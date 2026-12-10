//! F28: Progressive Tax & Transfer Redistribution (`gini-tax-transfer-redistribution`).
//! Five equal groups pay a tax and share a transfer. The after-tax Lorenz curve lies above the
//! before-tax one for every income mix exactly when the net tax rate never falls as income rises
//! (Jakobsson-Fellman). Incomes and rates are illustrative, not survey data.

use crate::common::{check_tol, fmt_fixed2, fmt_fixed4};
use crate::model::{Bar, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f28",
    slug: "gini-tax-transfer-redistribution",
    hud: "TAX, TRANSFER & GINI (F28)",
    select_label: "Tax and Transfer Preset",
    params: [
        ParamDef {
            key: "bottom_rate_pct",
            label: "Tax Rate, Poorest Fifth (%)",
            lo: 0.0,
            hi: 60.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "top_rate_pct",
            label: "Tax Rate, Richest Fifth (%)",
            lo: 0.0,
            hi: 60.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "transfer_pct",
            label: "Tax Paid Back Equally (%)",
            lo: 0.0,
            hi: 100.0,
            step: 5.0,
            int: false,
        },
        ParamDef {
            key: "top_share_pct",
            label: "Richest Fifth's Income Share (%)",
            lo: 36.0,
            hi: 65.0,
            step: 1.0,
            int: false,
        },
    ],
    regimes: [
        ("Progressive tax and transfer", [10.0, 35.0, 50.0, 52.0]),
        ("Flat tax, nothing paid back", [20.0, 20.0, 0.0, 52.0]),
        ("Flat tax, all paid back", [20.0, 20.0, 100.0, 52.0]),
        ("Regressive tax", [30.0, 10.0, 0.0, 52.0]),
        ("Regressive tax plus transfer", [40.0, 10.0, 60.0, 52.0]),
    ],
    falsify: [10.0, 120.0, 50.0, 52.0],
    solve,
    settle: |_| {},
    panels,
};

pub type Fifths = [f64; 5];

/// Income shares of five groups, each a fixed multiple of the one below, so that the richest
/// holds `top_share` (bisection on the multiple).
pub fn incomes(top_share: f64) -> Fifths {
    let shares = |ratio: f64| {
        let raw: Fifths = std::array::from_fn(|i| ratio.powi(i as i32));
        let total: f64 = raw.iter().sum();
        raw.map(|x| x / total)
    };
    let (mut lo, mut hi) = (1.0, 20.0);
    for _ in 0..80 {
        let mid = 0.5 * (lo + hi);
        if shares(mid)[4] < top_share {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    shares(hi)
}

/// One tax and transfer system applied to five groups.
pub struct Outcome {
    pub before: Fifths,
    pub after: Fifths,
    /// Net tax rate after the transfer; negative for a group that gains.
    pub net_rate: Fifths,
    pub revenue: f64,
}

pub fn apply(p: &Params) -> Outcome {
    let before = incomes(p[3] / 100.0);
    let rate: Fifths = std::array::from_fn(|i| (p[0] + (p[1] - p[0]) * i as f64 / 4.0) / 100.0);
    let revenue: f64 = (0..5).map(|i| rate[i] * before[i]).sum();
    let transfer = revenue * p[2] / 100.0 / 5.0;
    let after: Fifths = std::array::from_fn(|i| before[i] * (1.0 - rate[i]) + transfer);
    Outcome {
        before,
        after,
        net_rate: std::array::from_fn(|i| 1.0 - after[i] / before[i]),
        revenue,
    }
}

/// Lorenz curve at 0%, 20%, ..., 100% of people, for groups listed poorest first.
pub fn lorenz(income: &Fifths) -> [f64; 6] {
    let total: f64 = income.iter().sum();
    let mut out = [0.0; 6];
    for i in 0..5 {
        out[i + 1] = out[i] + income[i] / total;
    }
    out
}

/// Gini coefficient of a five-group Lorenz curve (trapezoids).
pub fn gini(curve: &[f64; 6]) -> f64 {
    1.0 - curve.windows(2).map(|w| 0.2 * (w[0] + w[1])).sum::<f64>()
}

/// Musgrave-Thin index: above one when the system makes incomes more equal.
pub fn musgrave_thin(gini_before: f64, gini_after: f64) -> f64 {
    (1.0 - gini_after) / (1.0 - gini_before)
}

/// Change in the poorer group's share of income in a world of just two groups.
pub fn pair_gain(before: [f64; 2], after: [f64; 2]) -> f64 {
    after[0] / (after[0] + after[1]) - before[0] / (before[0] + before[1])
}

/// How the net rate moves with income.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Flat,
    Progressive,
    Regressive,
    Mixed,
}

pub fn shape(net_rate: &Fifths) -> Shape {
    let rises = net_rate.windows(2).any(|w| w[1] - w[0] > 1e-9);
    let falls = net_rate.windows(2).any(|w| w[1] - w[0] < -1e-9);
    match (rises, falls) {
        (true, true) => Shape::Mixed,
        (true, false) => Shape::Progressive,
        (false, true) => Shape::Regressive,
        (false, false) => Shape::Flat,
    }
}

/// Every point of `upper` is on or above `lower`.
pub fn dominates(upper: &[f64; 6], lower: &[f64; 6]) -> bool {
    upper.iter().zip(lower).all(|(u, l)| *u >= *l - 1e-9)
}

/// A net rate that never falls lifts the whole curve, and one that never rises lowers it.
fn curves_hold(kind: Shape, before: &[f64; 6], after: &[f64; 6]) -> bool {
    let up = dominates(after, before);
    let down = dominates(before, after);
    match kind {
        Shape::Flat => up && down,
        Shape::Progressive => up,
        Shape::Regressive => down,
        Shape::Mixed => true,
    }
}

/// Wherever the net rate falls from one group to the next, a world of those two groups alone
/// becomes less equal; that counterexample is the "only if" half of the theorem.
fn pairs_hold(o: &Outcome) -> bool {
    (0..4).all(|i| {
        let step = o.net_rate[i + 1] - o.net_rate[i];
        let gain = pair_gain([o.before[i], o.before[i + 1]], [o.after[i], o.after[i + 1]]);
        step.abs() <= 1e-9 || (step > 0.0) == (gain > 0.0)
    })
}

fn verdict_text(kind: Shape) -> &'static str {
    match kind {
        Shape::Flat => "OK: every group pays the same net rate, so the Lorenz curve stays put",
        Shape::Progressive => "OK: net tax rate rises with income, so the Lorenz curve moves up",
        Shape::Regressive => "OK: net tax rate falls with income, so the Lorenz curve moves down",
        Shape::Mixed => "OK: net tax rate rises and falls, so the gain depends on the income mix",
    }
}

fn pct(x: f64) -> String {
    format!("{}%", fmt_fixed2(x * 100.0))
}

fn solve(p: &Params) -> Verdict {
    let o = apply(p);
    check_tol(
        o.after.windows(2).all(|w| w[0] <= w[1]),
        "tax reorders the groups",
    )?;
    let (before, after) = (lorenz(&o.before), lorenz(&o.after));
    let kind = shape(&o.net_rate);
    check_tol(curves_hold(kind, &before, &after), "Lorenz curve is wrong")?;
    check_tol(pairs_hold(&o), "two-group test is wrong")?;
    let (g0, g1) = (gini(&before), gini(&after));
    let met = format!(
        "Gini {} -> {} | Musgrave-Thin={} | tax={} of income",
        fmt_fixed4(g0),
        fmt_fixed4(g1),
        fmt_fixed4(musgrave_thin(g0, g1)),
        pct(o.revenue)
    );
    Ok((verdict_text(kind).into(), met))
}

fn curve_line(ink: Ink, width: f64, curve: &[f64; 6]) -> Line {
    let pts = curve
        .iter()
        .enumerate()
        .map(|(i, y)| (i as f64 * 20.0, y * 100.0))
        .collect();
    Line { ink, width, pts }
}

/// Curve height at a share of people in `[0, 1]`, in percent.
fn height(curve: &[f64; 6], at: f64) -> f64 {
    let i = ((at * 5.0) as usize).min(4);
    let part = at * 5.0 - i as f64;
    100.0 * (curve[i] * (1.0 - part) + curve[i + 1] * part)
}

fn share_bars(before: &[f64; 6], after: &[f64; 6]) -> Vec<Bar> {
    let mut out = Vec::new();
    for i in 0..5 {
        for (ink, off, c) in [(Ink::Coral, 0.1, before), (Ink::Green, 0.52, after)] {
            let x0 = i as f64 + off;
            out.push(Bar {
                ink,
                x0,
                x1: x0 + 0.38,
                y: 100.0 * (c[i + 1] - c[i]),
            });
        }
    }
    out
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let o = apply(p);
    let (before, after) = (lorenz(&o.before), lorenz(&o.after));
    let bars = share_bars(&before, &after);
    let top = bars.iter().fold(0.0_f64, |m, b| m.max(b.y));
    [
        Panel {
            title: format!(
                "LORENZ CURVE | Gini {} before, {} after",
                fmt_fixed4(gini(&before)),
                fmt_fixed4(gini(&after))
            ),
            legend: "Coral: before tax | Green: after tax and transfer | Muted: all equal",
            x: (0.0, 100.0),
            y: (0.0, 100.0),
            marks: [&before, &after]
                .map(|c| (Ink::Text, 100.0 * cursor, height(c, cursor)))
                .to_vec(),
            lines: vec![
                Line {
                    ink: Ink::Muted,
                    width: 1.0,
                    pts: vec![(0.0, 0.0), (100.0, 100.0)],
                },
                curve_line(Ink::Coral, 2.4, &before),
                curve_line(Ink::Green, 2.4, &after),
            ],
            bars: Vec::new(),
        },
        Panel {
            title: format!(
                "INCOME SHARE BY FIFTH | net tax rate {} poorest, {} richest",
                pct(o.net_rate[0]),
                pct(o.net_rate[4])
            ),
            legend: "Poorest fifth on the left | Coral: before | Green: after (illustrative)",
            x: (0.0, 5.0),
            y: (0.0, top * 1.08),
            marks: Vec::new(),
            lines: Vec::new(),
            bars,
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_worked_gini_matches() {
        let even = lorenz(&[1.0; 5]);
        assert!(gini(&even).abs() < 1e-12);
        // Shares 10, 15, 20, 25, 30%: curve 0, .1, .25, .45, .7, 1 gives 1 - 0.4 * 2.0 = 0.2.
        let curve = lorenz(&[10.0, 15.0, 20.0, 25.0, 30.0]);
        assert!((gini(&curve) - 0.2).abs() < 1e-12);
        assert!((musgrave_thin(0.2, 0.1) - 1.125).abs() < 1e-12);
        assert!((incomes(0.52)[4] - 0.52).abs() < 1e-12);
        assert!((incomes(0.52).iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert_eq!(height(&even, 1.0), 100.0);
    }

    #[test]
    fn a_full_payback_keeps_all_the_income() {
        let o = apply(&MODEL.regimes[2].1);
        assert!((o.after.iter().sum::<f64>() - 1.0).abs() < 1e-12);
        assert!((o.revenue - 0.2).abs() < 1e-12);
        assert!((o.after[0] - (o.before[0] * 0.8 + 0.04)).abs() < 1e-12);
        // A 20% tax paid back equally cuts the Gini by exactly 20%.
        let (g0, g1) = (gini(&lorenz(&o.before)), gini(&lorenz(&o.after)));
        assert!((g1 - 0.8 * g0).abs() < 1e-12);
    }

    /// Lorenz curve for groups of unequal size, as (people, income) corners.
    fn weighted(income: &Fifths, people: &Fifths) -> Vec<f64> {
        let total: f64 = (0..5).map(|i| income[i] * people[i]).sum();
        let mut run = 0.0;
        (0..5)
            .map(|i| {
                run += income[i] * people[i] / total;
                run
            })
            .collect()
    }

    fn lifted(o: &Outcome, people: &Fifths) -> bool {
        let (b, a) = (weighted(&o.before, people), weighted(&o.after, people));
        b.iter().zip(&a).all(|(b, a)| *a >= *b - 1e-9)
    }

    fn grid() -> Vec<Outcome> {
        let mut out = Vec::new();
        for bottom in (0..=60).step_by(10) {
            for top in (0..=60).step_by(10) {
                for back in (0..=100).step_by(25) {
                    for share in [36, 45, 52, 65] {
                        out.push(apply(&[bottom, top, back, share].map(f64::from)));
                    }
                }
            }
        }
        out
    }

    #[test]
    fn the_curve_rises_for_every_mix_of_people_iff_the_net_rate_never_falls() {
        let mixes: Vec<Fifths> = (1..40)
            .map(|k| std::array::from_fn(|i| f64::from(1 + (k * (7 * i as i32 + 3)) % 13)))
            .collect();
        for o in grid() {
            let never_falls = o.net_rate.windows(2).all(|w| w[1] >= w[0] - 1e-9);
            if never_falls {
                assert!(mixes.iter().all(|m| lifted(&o, m)), "{:?}", o.net_rate);
                continue;
            }
            let witness = (0..4).any(|i| {
                let mut pair = [0.0; 5];
                pair[i] = 1.0;
                pair[i + 1] = 1.0;
                !lifted(&o, &pair)
            });
            assert!(witness, "no counterexample for {:?}", o.net_rate);
        }
    }

    #[test]
    fn presets_cover_every_shape_and_wrong_curves_are_caught() {
        let shapes = MODEL
            .regimes
            .each_ref()
            .map(|r| shape(&apply(&r.1).net_rate));
        assert_eq!(
            shapes,
            [
                Shape::Progressive,
                Shape::Flat,
                Shape::Progressive,
                Shape::Regressive,
                Shape::Mixed
            ]
        );
        let mut o = apply(&MODEL.regimes[0].1);
        let (b, a) = (lorenz(&o.before), lorenz(&o.after));
        assert!(curves_hold(Shape::Progressive, &b, &a));
        for kind in [Shape::Flat, Shape::Regressive] {
            assert!(!curves_hold(kind, &b, &a), "{kind:?}");
        }
        assert!(pairs_hold(&o));
        o.net_rate.reverse();
        assert!(!pairs_hold(&o));
        assert!(gini(&a) < gini(&b));
    }
}
