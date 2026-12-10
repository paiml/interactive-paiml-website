//! F29: pay-as-you-go pension and reserve (`social-security-trust-fund`). Every number is an
//! illustrative input; none comes from a trustees report.

use crate::common::{check_tol, fmt_fixed2};
use crate::model::{sample, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f29",
    slug: "social-security-trust-fund",
    hud: "TRUST FUND MODEL, ILLUSTRATIVE (F29)",
    select_label: "Pension Preset",
    params: [
        ParamDef {
            key: "replacement_pct",
            label: "Benefit (% of wage)",
            lo: 10.0,
            hi: 80.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "workers_now",
            label: "Workers per Retiree, Now",
            lo: 1.5,
            hi: 6.0,
            step: 0.1,
            int: false,
        },
        ParamDef {
            key: "workers_later",
            label: "Workers per Retiree, Year 40",
            lo: 1.5,
            hi: 6.0,
            step: 0.1,
            int: false,
        },
        ParamDef {
            key: "payroll_pct",
            label: "Payroll Rate (% of wage)",
            lo: 1.0,
            hi: 30.0,
            step: 0.5,
            int: false,
        },
    ],
    regimes: [
        ("Aging workforce", [40.0, 3.0, 2.0, 14.0]),
        ("Pay-as-you-go balance", [40.0, 2.5, 2.5, 16.0]),
        ("Higher payroll rate", [40.0, 3.0, 2.0, 18.0]),
        ("Lower benefits", [30.0, 3.0, 2.0, 14.0]),
        ("More workers later", [40.0, 2.0, 3.0, 16.0]),
    ],
    falsify: [40.0, 3.0, 0.5, 60.0],
    solve,
    settle: |_| {},
    panels,
};

const HORIZON: usize = 60;
const SHIFT_YEARS: f64 = 40.0;
/// Opening reserve, percent of one year's payroll.
const START: f64 = 50.0;
/// Yearly growth of the reserve relative to payroll.
const GROWTH: f64 = 1.01;

/// Workers per retiree at year `t`: a straight-line shift, then flat.
pub fn workers(p: &Params, t: f64) -> f64 {
    p[1] + (p[2] - p[1]) * (t / SHIFT_YEARS).min(1.0)
}

/// Payroll rate that exactly pays this year's benefits: replacement rate x dependency ratio.
pub fn paygo_rate(p: &Params, t: f64) -> f64 {
    p[0] * (1.0 / workers(p, t))
}

/// Reserve at the start of each year for a yearly cash flow; `floor` stops it at zero.
fn roll(floor: f64, flow: impl Fn(f64) -> f64) -> Vec<f64> {
    let mut out = vec![START];
    for t in 0..HORIZON {
        let next = out[t] * GROWTH + flow(t as f64);
        out.push(next.max(floor));
    }
    out
}

pub fn reserve(p: &Params) -> Vec<f64> {
    roll(0.0, |t| p[3] - paygo_rate(p, t))
}

/// First year the reserve is gone, if it ever is.
pub fn empty_year(path: &[f64]) -> Option<usize> {
    path.iter().position(|a| *a <= 0.0)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-9 * (1.0 + b.abs())
}

/// `last` must equal the opening reserve and every flow, each compounded to the horizon.
fn check_path(last: f64, flow: impl Fn(f64) -> f64) -> Result<(), String> {
    let n = HORIZON as i32;
    let closed = (0..n).fold(START * GROWTH.powi(n), |acc, t| {
        acc + flow(f64::from(t)) * GROWTH.powi(n - 1 - t)
    });
    check_tol(near(last, closed), "reserve misses its closed form")
}

fn check_paygo(p: &Params) -> Result<(), String> {
    let end = roll(f64::NEG_INFINITY, |t| {
        paygo_rate(p, t) * workers(p, t) - p[0]
    });
    let want = START * GROWTH.powi(HORIZON as i32);
    check_tol(near(end[HORIZON], want), "pay-as-you-go rate leaves a gap")
}

fn solve(p: &Params) -> Verdict {
    let flow = |t: f64| p[3] - paygo_rate(p, t);
    check_path(roll(f64::NEG_INFINITY, flow)[HORIZON], flow)?;
    check_paygo(p)?;
    let (now, later) = (paygo_rate(p, 0.0), paygo_rate(p, SHIFT_YEARS));
    let path = reserve(p);
    let inv = format!(
        "OK: balanced rate = {}% / {} workers = {}%, later {}%",
        fmt_fixed2(p[0]),
        fmt_fixed2(p[1]),
        fmt_fixed2(now),
        fmt_fixed2(later)
    );
    let met = match empty_year(&path) {
        Some(y) => format!(
            "Reserve first empty in year {y} | in year {HORIZON} payroll covers {}% of benefits",
            fmt_fixed2((p[3] / later).min(1.0) * 100.0)
        ),
        None => format!(
            "Reserve lasts all {HORIZON} years and ends at {}% of a year's payroll",
            fmt_fixed2(path[HORIZON])
        ),
    };
    Ok((inv, met))
}

/// Reserve between whole years, by straight line.
fn reserve_at(path: &[f64], t: f64) -> f64 {
    let i = (t as usize).min(HORIZON - 1);
    path[i] + (path[i + 1] - path[i]) * (t - i as f64)
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let path = reserve(p);
    let top = path.iter().fold(START, |m, v| m.max(*v)) * 1.12;
    let span = HORIZON as f64;
    let t = cursor * span;
    let (rate, p) = (p[3], *p);
    let cost_top = paygo_rate(&p, 0.0)
        .max(paygo_rate(&p, SHIFT_YEARS))
        .max(rate);
    let fate =
        empty_year(&path).map_or("never empty".into(), |y| format!("first empty in year {y}"));
    [
        Panel {
            title: format!(
                "RESERVE over {HORIZON} years, 0..{}% of a year's payroll | {fate}",
                top as i64
            ),
            legend: "Amber: reserve (illustrative model, no SSA figures)",
            x: (0.0, span),
            y: (-top * 0.05, top),
            lines: vec![
                sample(Ink::Muted, 1.0, 0.0, span, |_| 0.0),
                Line {
                    ink: Ink::Accent,
                    width: 2.4,
                    pts: path
                        .iter()
                        .enumerate()
                        .map(|(i, v)| (i as f64, *v))
                        .collect(),
                },
            ],
            bars: Vec::new(),
            marks: vec![(Ink::Text, t, reserve_at(&path, t), 3.5)],
        },
        Panel {
            title: format!(
                "PAYROLL RATE NEEDED vs CHARGED, 0..{}% | year {}: {}% needed",
                (cost_top * 1.15) as i64,
                t as i64,
                fmt_fixed2(paygo_rate(&p, t))
            ),
            legend: "Coral: needed to pay benefits that year | Green: your payroll rate",
            x: (0.0, span),
            y: (0.0, cost_top * 1.15),
            lines: vec![
                sample(Ink::Coral, 4.0, 0.0, span, move |x| paygo_rate(&p, x)),
                sample(Ink::Green, 2.0, 0.0, span, move |_| rate),
            ],
            bars: Vec::new(),
            marks: vec![(Ink::Text, t, paygo_rate(&p, t), 3.5)],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pay_as_you_go_rate_and_first_years_match_by_hand() {
        let p = MODEL.regimes[0].1;
        // 40% of a wage shared by 3 workers, then by 2.
        assert!((paygo_rate(&p, 0.0) - 40.0 / 3.0).abs() < 1e-12);
        assert!((paygo_rate(&p, 60.0) - 20.0).abs() < 1e-12);
        assert!((workers(&p, 20.0) - 2.5).abs() < 1e-12);
        let path = reserve(&p);
        assert!((path[1] - (50.5 + 14.0 - 40.0 / 3.0)).abs() < 1e-12);
        let y = empty_year(&path).expect("an aging workforce drains the reserve");
        assert!(path[y - 1] > 0.0 && path[HORIZON] == 0.0);
        assert!((reserve_at(&path, 0.5) - (50.0 + path[1]) / 2.0).abs() < 1e-12);
    }

    #[test]
    fn a_balanced_rate_only_grows_the_reserve() {
        let path = reserve(&MODEL.regimes[1].1);
        assert_eq!(empty_year(&path), None);
        assert!((path[HORIZON] - 50.0 * 1.01_f64.powi(60)).abs() < 1e-9);
    }

    #[test]
    fn a_wrong_reserve_path_is_caught() {
        let flow = |_: f64| 1.0;
        let good = roll(f64::NEG_INFINITY, flow)[HORIZON];
        assert!(check_path(good, flow).is_ok());
        assert!(check_path(good + 0.01, flow).is_err());
    }
}
