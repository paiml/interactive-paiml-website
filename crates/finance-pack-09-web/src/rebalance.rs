//! F24: Portfolio Rebalancing Drift & Volatility Harvesting (`portfolio-rebalancing-bonus`).
//! A stock and bond mix is traded back to its target every year, or left to drift. Returns are
//! seeded and illustrative, not market history.

use crate::common::{check_tol, fmt_fixed2};
use crate::market::mirrored_rows;
use crate::model::{num, rank_bars, rank_range, real, Ink, Line, ModelDef, Panel, Params, Verdict};

pub const YEARS: usize = 30;
pub const PATHS: usize = 200;
/// Illustrative bond growth and volatility, in log points a year.
const BOND_GROWTH: f64 = 0.03;
const BOND_VOL: f64 = 0.06;

pub const MODEL: ModelDef = ModelDef {
    id: "f24",
    slug: "portfolio-rebalancing-bonus",
    hud: "PORTFOLIO REBALANCING BONUS (F24)",
    select_label: "Portfolio Preset",
    params: [
        num("stock_pct", "Target Stock Share (%)", 0.0, 100.0, 5.0),
        real(
            "edge_pct",
            "Stock Growth Over Bonds (%/yr)",
            -2.0,
            8.0,
            0.25,
        ),
        real("vol_pct", "Stock Volatility (%/yr)", 0.0, 40.0, 1.0),
        real("corr", "Stock-Bond Correlation", -0.9, 0.9, 0.05),
        num("cost_bp", "Trading Cost (bp of trades)", 0.0, 100.0, 5.0),
    ],
    regimes: [
        ("60/40 portfolio", [60.0, 3.0, 16.0, 0.0, 10.0]),
        ("Stocks and bonds grow alike", [60.0, 0.0, 16.0, 0.0, 10.0]),
        ("Strong stock market", [60.0, 6.0, 16.0, 0.2, 10.0]),
        ("Wild opposite swings", [50.0, 0.0, 35.0, -0.5, 10.0]),
        ("Costly trading", [60.0, 0.0, 16.0, 0.0, 100.0]),
    ],
    falsify: [130.0, 3.0, 16.0, 1.5, 10.0],
    solve,
    panels,
};

/// One year of the rebalanced account, starting from $1.
pub struct Year {
    /// Value before the yearly trade.
    pub before: f64,
    /// Stock share before the yearly trade.
    pub drifted: f64,
    /// Dollars bought plus dollars sold.
    pub traded: f64,
    /// Stock and bond dollars after the trade and its cost.
    pub held: [f64; 2],
    /// Stock share of the account that is never rebalanced.
    pub untouched: f64,
}

impl Year {
    fn after(&self) -> f64 {
        self.held[0] + self.held[1]
    }
}

pub struct Run {
    pub years: Vec<Year>,
    pub untouched_end: f64,
}

impl Run {
    fn end(&self) -> f64 {
        self.years[self.years.len() - 1].after()
    }

    /// Yearly log growth gained by rebalancing, in basis points.
    pub fn bonus_bp(&self) -> f64 {
        (self.end() / self.untouched_end).ln() / self.years.len() as f64 * 10_000.0
    }
}

/// Run both accounts over yearly `[stock, bond]` log returns.
pub fn run(target: f64, cost: f64, logs: &[[f64; 2]]) -> Run {
    let weights = [target, 1.0 - target];
    let (mut held, mut idle) = (weights, weights);
    let mut years = Vec::with_capacity(logs.len());
    for g in logs {
        for i in 0..2 {
            held[i] *= g[i].exp();
            idle[i] *= g[i].exp();
        }
        let before = held[0] + held[1];
        let drifted = held[0] / before;
        let traded = 2.0 * (held[0] - target * before).abs();
        held = weights.map(|w| w * (before - cost * traded));
        years.push(Year {
            before,
            drifted,
            traded,
            held,
            untouched: idle[0] / (idle[0] + idle[1]),
        });
    }
    Run {
        years,
        untouched_end: idle[0] + idle[1],
    }
}

/// Re-check every year: weights sum to one and sit on target, growth is the weighted return, and
/// the cost paid is exactly the rate times the dollars traded.
pub fn audit(target: f64, cost: f64, logs: &[[f64; 2]], run: &Run) -> Result<(), String> {
    let near = |a: f64, b: f64| (a - b).abs() <= 1e-12 * b.abs().max(1.0);
    let (mut value, mut gains, mut costs) = (1.0, 0.0, 0.0);
    for (year, g) in run.years.iter().zip(logs) {
        let after = year.after();
        let [w, b] = year.held.map(|x| x / after);
        check_tol(
            near(w + b, 1.0) && near(w, target),
            "weights are off target",
        )?;
        let growth = target * g[0].exp() + (1.0 - target) * g[1].exp();
        check_tol(
            near(year.before, value * growth),
            "growth does not reconcile",
        )?;
        let moved = 2.0 * value * target * (g[0].exp() - growth).abs();
        check_tol(near(year.traded, moved), "turnover does not reconcile")?;
        gains += year.before - value;
        costs += cost * moved;
        value = after;
    }
    check_tol(near(value, 1.0 + gains - costs), "costs do not reconcile")
}

/// Yearly `[stock, bond]` log returns of every path.
pub fn market_paths(p: &Params) -> Vec<Vec<[f64; 2]>> {
    let (stock_growth, vol, corr) = (BOND_GROWTH + p[1] / 100.0, p[2] / 100.0, p[3]);
    let rest = (1.0 - corr * corr).sqrt();
    mirrored_rows(1992, PATHS, 2 * YEARS)
        .iter()
        .map(|row| {
            row.chunks(2)
                .map(|z| {
                    [
                        stock_growth + vol * z[0],
                        BOND_GROWTH + BOND_VOL * (corr * z[0] + rest * z[1]),
                    ]
                })
                .collect()
        })
        .collect()
}

fn runs(p: &Params) -> Vec<Run> {
    market_paths(p)
        .iter()
        .map(|logs| run(p[0] / 100.0, p[4] / 10_000.0, logs))
        .collect()
}

fn average(xs: impl Iterator<Item = f64>) -> f64 {
    let (sum, n) = xs.fold((0.0, 0.0), |(s, n), x| (s + x, n + 1.0));
    sum / n
}

fn solve(p: &Params) -> Verdict {
    let all = runs(p);
    for (one, logs) in all.iter().zip(market_paths(p)) {
        audit(p[0] / 100.0, p[4] / 10_000.0, &logs, one)?;
    }
    let ahead = all.iter().filter(|r| r.bonus_bp() > 1e-9).count();
    let inv = format!(
        "OK: weights sum to 1 and costs reconcile | rebalancing ahead on {}% of paths",
        fmt_fixed2(100.0 * ahead as f64 / PATHS as f64)
    );
    let drift = average(all.iter().map(|r| r.years[YEARS - 1].untouched));
    let years = all.iter().flat_map(|r| &r.years);
    let met = format!(
        "Average bonus {} bp/yr | untouched stocks {}% -> {}% | trades {}%/yr",
        fmt_fixed2(average(all.iter().map(Run::bonus_bp))),
        p[0] as i64,
        fmt_fixed2(100.0 * drift),
        fmt_fixed2(100.0 * average(years.map(|y| y.traded / y.before)))
    );
    Ok((inv, met))
}

/// Stock share through time: drifting within each year, then back to target at the trade.
fn sawtooth(target: f64, run: &Run) -> Line {
    let mut pts = vec![(0.0, target)];
    for (i, year) in run.years.iter().enumerate() {
        let x = (i + 1) as f64;
        pts.extend([(x, year.drifted), (x, target)]);
    }
    Line {
        ink: Ink::Green,
        width: 1.8,
        pts,
    }
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let target = p[0] / 100.0;
    let all = runs(p);
    let mut shares = vec![target];
    shares.extend(all[1].years.iter().map(|y| y.untouched));
    let lines = vec![
        Line::steps(Ink::Coral, 3.0, &shares),
        sawtooth(target, &all[1]),
    ];
    let at = cursor * YEARS as f64;
    let mut bonus: Vec<f64> = all.iter().map(Run::bonus_bp).collect();
    bonus.sort_by(f64::total_cmp);
    [
        Panel {
            title: format!("STOCK SHARE, 0 TO 100% | one sample path over {YEARS} years"),
            legend: "Green: traded back to target every year | Coral: left alone (illustrative)",
            x: (0.0, YEARS as f64),
            y: (0.0, 1.0),
            marks: lines.iter().map(|l| (Ink::Text, at, l.at(at))).collect(),
            lines,
            bars: Vec::new(),
            labels: Vec::new(),
        },
        Panel {
            title: format!(
                "REBALANCING BONUS | {PATHS} paths, from {} to {} bp a year",
                fmt_fixed2(bonus[0]),
                fmt_fixed2(bonus[PATHS - 1])
            ),
            legend: "One bar per path, worst to best | Green: rebalancing ahead | Coral: behind",
            x: (0.0, PATHS as f64),
            y: rank_range(&bonus, 1.0),
            marks: Vec::new(),
            lines: vec![Line::rule(0.0, PATHS as f64, 0.0)],
            bars: rank_bars(&bonus),
            labels: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn average_bonus(p: &Params) -> f64 {
        average(runs(p).iter().map(Run::bonus_bp))
    }

    #[test]
    fn a_hand_worked_year_matches() {
        // $0.50 + $0.50; stocks double: $1.00 + $0.50 = $1.50, sell $0.25, buy $0.25.
        let one = run(0.5, 0.01, &[[2.0_f64.ln(), 0.0]]);
        let y = &one.years[0];
        assert!((y.before - 1.5).abs() < 1e-12 && (y.traded - 0.5).abs() < 1e-12);
        assert!((y.drifted - 2.0 / 3.0).abs() < 1e-12);
        assert!((one.end() - 1.495).abs() < 1e-12, "1% of 50 cents");
        assert!((one.untouched_end - 1.5).abs() < 1e-12);
        // Doubling then halving: untouched is back at $1, rebalanced made 0.75 * 1.5 = $1.125.
        let up_down = [[2.0_f64.ln(), 0.0], [0.5_f64.ln(), 0.0]];
        let two = run(0.5, 0.0, &up_down);
        assert!((two.untouched_end - 1.0).abs() < 1e-12);
        assert!((two.end() - 1.125).abs() < 1e-12);
        assert!((two.bonus_bp() - 1.125_f64.ln() / 2.0 * 1e4).abs() < 1e-6);
    }

    #[test]
    fn the_audit_catches_every_kind_of_wrong_book() {
        let logs = [[0.2, 0.0], [-0.1, 0.05]];
        let good = run(0.6, 0.01, &logs);
        assert_eq!(audit(0.6, 0.01, &logs, &good), Ok(()));
        let refused = |edit: fn(&mut Year), cost: f64| {
            let mut bad = run(0.6, 0.01, &logs);
            edit(&mut bad.years[1]);
            audit(0.6, cost, &logs, &bad).expect_err("wrong book")
        };
        assert!(refused(|y| y.held[0] *= 1.001, 0.01).contains("weights"));
        assert!(refused(|y| y.before *= 1.001, 0.01).contains("growth"));
        assert!(refused(|y| y.traded *= 1.001, 0.01).contains("turnover"));
        assert!(refused(|_| {}, 0.02).contains("costs"), "unpaid cost");
        let skimmed = refused(|y| y.held = y.held.map(|x| x * 0.999), 0.01);
        assert!(skimmed.contains("costs"));
    }

    #[test]
    fn the_bonus_needs_swings_and_shrinks_with_a_strong_market_and_costs() {
        let alike = MODEL.regimes[1].1;
        assert!(average_bonus(&alike) > 0.0);
        assert!(average_bonus(&MODEL.regimes[3].1) > average_bonus(&alike));
        assert!(average_bonus(&MODEL.regimes[2].1) < 0.0);
        assert!(average_bonus(&MODEL.regimes[4].1) < average_bonus(&alike));
        for alone in [0.0, 100.0] {
            assert_eq!(average_bonus(&[alone, 3.0, 16.0, 0.0, 100.0]), 0.0);
        }
    }

    #[test]
    fn the_paths_have_the_requested_growth_and_correlation() {
        let all = market_paths(&[60.0, 3.0, 20.0, 0.5, 0.0]);
        let flat: Vec<[f64; 2]> = all.into_iter().flatten().collect();
        let mean = |i: usize| average(flat.iter().map(|g| g[i]));
        assert!((mean(0) - 0.06).abs() < 1e-12 && (mean(1) - 0.03).abs() < 1e-12);
        let cov =
            |i: usize, j: usize| average(flat.iter().map(|g| (g[i] - mean(i)) * (g[j] - mean(j))));
        let corr = cov(0, 1) / (cov(0, 0) * cov(1, 1)).sqrt();
        assert!((corr - 0.5).abs() < 0.04, "{corr}");
        assert!((cov(0, 0).sqrt() - 0.20).abs() < 0.01);
    }

    #[test]
    fn the_sawtooth_returns_to_target_each_year() {
        let one = run(0.5, 0.0, &[[2.0_f64.ln(), 0.0]]);
        let line = sawtooth(0.5, &one);
        assert_eq!(line.pts.len(), 3);
        assert!((line.at(0.5) - (0.5 + 2.0 / 3.0) / 2.0).abs() < 1e-12);
        assert_eq!(line.pts[2], (1.0, 0.5));
    }
}
