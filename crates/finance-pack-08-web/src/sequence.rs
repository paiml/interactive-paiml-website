//! F15: Sequence-of-Returns Risk in Retirement Drawdowns (`sequence-of-returns-risk`).
//! A stylised return path and the same path reversed share one geometric mean, yet end at
//! different wealth once money is withdrawn each year. Inputs are illustrative, not market data.

use crate::common::{check_tol, fmt_fixed2};
use crate::model::{Bar, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

/// Illustrative starting portfolio in thousands of dollars.
pub const START_K: f64 = 1000.0;

pub const MODEL: ModelDef = ModelDef {
    id: "f15",
    slug: "sequence-of-returns-risk",
    hud: "SEQUENCE-OF-RETURNS RISK (F15)",
    select_label: "Retirement Drawdown Preset",
    params: [
        ParamDef {
            key: "withdraw_pct",
            label: "Yearly Withdrawal (% of start)",
            lo: 0.0,
            hi: 10.0,
            step: 0.25,
            int: false,
        },
        ParamDef {
            key: "mean_pct",
            label: "Geometric Mean Return (%)",
            lo: 0.0,
            hi: 10.0,
            step: 0.25,
            int: false,
        },
        ParamDef {
            key: "spread_pct",
            label: "Return Spread (%)",
            lo: 0.0,
            hi: 20.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "years",
            label: "Retirement (yr)",
            lo: 10.0,
            hi: 40.0,
            step: 1.0,
            int: true,
        },
    ],
    regimes: [
        ("4% withdrawal, 30 years", [4.0, 5.0, 12.0, 30.0]),
        ("5.5% withdrawal, 30 years", [5.5, 5.0, 12.0, 30.0]),
        ("No withdrawals", [0.0, 5.0, 12.0, 30.0]),
        ("Calm markets", [4.0, 5.0, 3.0, 30.0]),
        ("Early retiree, 40 years", [3.5, 5.0, 15.0, 40.0]),
    ],
    falsify: [14.0, 5.0, 35.0, 60.0],
    solve,
    settle: |_| {},
    panels,
};

/// Yearly log returns, worst years first. The shape is antisymmetric, so it sums to zero and the
/// geometric mean is exactly `mean_pct`. The sine wave is not monotone, so the years are sorted.
pub fn log_returns(p: &Params) -> Vec<f64> {
    let n = p[3] as usize;
    let mean = (p[1] / 100.0).ln_1p();
    let mut logs: Vec<f64> = (0..n)
        .map(|i| 2.0 * (i as f64) / ((n - 1) as f64) - 1.0)
        .map(|u| u + 0.35 * (3.0 * std::f64::consts::PI * u).sin())
        .map(|shape| mean + p[2] / 100.0 * shape)
        .collect();
    logs.sort_by(f64::total_cmp);
    logs
}

/// Year-end wealth ($k), starting at `START_K` and withdrawing `draw_k` each year until empty.
pub fn wealth_path(logs: &[f64], draw_k: f64) -> Vec<f64> {
    let mut wealth = START_K;
    let mut out = vec![wealth];
    for g in logs {
        wealth = (wealth * g.exp() - draw_k).max(0.0);
        out.push(wealth);
    }
    out
}

/// Early-loss and early-gain wealth paths.
pub fn both_paths(p: &Params, draw_k: f64) -> [Vec<f64>; 2] {
    let mut logs = log_returns(p);
    let early_loss = wealth_path(&logs, draw_k);
    logs.reverse();
    [early_loss, wealth_path(&logs, draw_k)]
}

fn draw_k(p: &Params) -> f64 {
    START_K * p[0] / 100.0
}

fn last(path: &[f64]) -> f64 {
    path[path.len() - 1]
}

fn outcome(path: &[f64]) -> String {
    match path.iter().position(|w| *w <= 0.0) {
        Some(year) => format!("empty in year {year}"),
        None => format!("${}k", last(path).round() as i64),
    }
}

/// Order must matter exactly when money is withdrawn from uneven returns.
fn order_holds(p: &Params, loss_end: f64, gain_end: f64) -> bool {
    if p[0] > 0.0 && p[2] > 0.0 && gain_end > 0.0 {
        loss_end < gain_end
    } else {
        (loss_end - gain_end).abs() <= 1e-6 * gain_end.max(1.0)
    }
}

fn solve(p: &Params) -> Verdict {
    let [loss_only, gain_only] = both_paths(p, 0.0);
    let (a, b) = (last(&loss_only), last(&gain_only));
    check_tol((a - b).abs() <= 1e-9 * b, "reversed growth differs")?;
    let [loss, gain] = both_paths(p, draw_k(p));
    let (lo, hi) = (last(&loss), last(&gain));
    check_tol(order_holds(p, lo, hi), "order effect missing")?;
    let inv = format!(
        "OK: same {}% mean | losses first: {} | gains first: {}",
        fmt_fixed2(p[1]),
        outcome(&loss),
        outcome(&gain)
    );
    let met = format!(
        "Gap=${}k | Withdraw=${}k/yr | Untouched=${}k either way",
        (hi - lo).round() as i64,
        fmt_fixed2(draw_k(p)),
        a.round() as i64
    );
    Ok((inv, met))
}

fn year_line(ink: Ink, path: &[f64]) -> Line {
    let pts = path
        .iter()
        .enumerate()
        .map(|(i, w)| (i as f64, *w))
        .collect();
    Line {
        ink,
        width: 2.4,
        pts,
    }
}

fn return_bars(logs: &[f64]) -> Vec<Bar> {
    let n = logs.len();
    let mut out = Vec::new();
    for i in 0..n {
        for (ink, off, g) in [
            (Ink::Coral, 0.1, logs[i]),
            (Ink::Green, 0.5, logs[n - 1 - i]),
        ] {
            let x0 = i as f64 + off;
            out.push(Bar {
                ink,
                x0,
                x1: x0 + 0.36,
                y: g.exp_m1(),
            });
        }
    }
    out
}

/// Wealth at a fractional year, along the drawn line between year-ends.
fn wealth_at(path: &[f64], at: f64) -> f64 {
    let year = (at as usize).min(path.len() - 2);
    let part = at - year as f64;
    path[year] * (1.0 - part) + path[year + 1] * part
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let [loss, gain] = both_paths(p, draw_k(p));
    let logs = log_returns(p);
    let years = p[3];
    let top_y = loss.iter().chain(&gain).fold(START_K, |m, w| m.max(*w)) * 1.05;
    let peak = logs.iter().fold(0.01_f64, |m, g| m.max(g.exp_m1().abs())) * 1.1;
    let at = cursor * years;
    let zero = vec![(0.0, 0.0), (years, 0.0)];
    [
        Panel {
            title: format!(
                "PORTFOLIO ($0..${}k) over {} years",
                top_y as i64, years as i64
            ),
            legend: "Coral: worst years first | Green: the same years reversed (illustrative)",
            x: (0.0, years),
            y: (0.0, top_y),
            marks: [&loss, &gain]
                .map(|path| (Ink::Text, at, wealth_at(path, at)))
                .to_vec(),
            lines: vec![year_line(Ink::Coral, &loss), year_line(Ink::Green, &gain)],
            bars: Vec::new(),
        },
        Panel {
            title: format!(
                "YEARLY RETURNS | geometric mean {}% both ways",
                fmt_fixed2(p[1])
            ),
            legend: "Coral and green hold the same returns in opposite order",
            x: (0.0, years),
            y: (-peak, peak),
            marks: Vec::new(),
            lines: vec![Line {
                ink: Ink::Muted,
                width: 1.0,
                pts: zero,
            }],
            bars: return_bars(&logs),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_hand_worked_path_matches() {
        // 1000 -> *0.5 - 100 = 400 -> *2 - 100 = 700; reversed: 1900 -> 850.
        let logs = [0.5_f64.ln(), 2.0_f64.ln()];
        let path = wealth_path(&logs, 100.0);
        assert!((path[1] - 400.0).abs() < 1e-9 && (path[2] - 700.0).abs() < 1e-9);
        let back = wealth_path(&[logs[1], logs[0]], 100.0);
        assert!((back[2] - 850.0).abs() < 1e-9);
    }

    #[test]
    fn the_worst_years_come_first_at_every_setting() {
        for years in 10..=40 {
            for spread in 0..=20 {
                let logs = log_returns(&[4.0, 5.0, f64::from(spread), f64::from(years)]);
                assert!(logs.windows(2).all(|w| w[0] <= w[1]), "{years}/{spread}");
            }
        }
    }

    #[test]
    fn geometric_mean_is_the_input_and_withdrawals_make_order_matter() {
        let p = MODEL.regimes[0].1;
        let logs = log_returns(&p);
        let mean = (logs.iter().sum::<f64>() / logs.len() as f64).exp_m1();
        assert!((mean - 0.05).abs() < 1e-12);
        let [loss, gain] = both_paths(&p, draw_k(&p));
        assert!(last(&loss) < last(&gain));
        assert!(!order_holds(&p, 2.0, 1.0));
        assert!(!order_holds(&MODEL.regimes[2].1, 2.0, 1.0));
        assert_eq!(outcome(&[5.0, 0.0]), "empty in year 1");
        assert_eq!(wealth_at(&[10.0, 20.0, 0.0], 0.5), 15.0);
        assert_eq!(wealth_at(&[10.0, 20.0, 0.0], 2.0), 0.0);
        assert!(check_tol(false, "x").is_err());
    }
}

#[cfg(test)]
mod table_edges {
    use super::*;

    #[test]
    fn withdraw_upper_bound_is_at_ten() {
        let p = &MODEL.params[0];
        assert!(p.valid(10.0));
        assert!(!p.valid(10.5));
        assert!(p.valid(9.5));
    }

    #[test]
    fn mean_upper_bound_is_at_ten() {
        let p = &MODEL.params[1];
        assert!(p.valid(10.0));
        assert!(!p.valid(10.5));
        assert!(p.valid(9.5));
    }

    #[test]
    fn spread_upper_bound_is_at_twenty() {
        let p = &MODEL.params[2];
        assert!(p.valid(20.0));
        assert!(!p.valid(21.0));
        assert!(p.valid(19.0));
    }
}
