//! F18: Dollar-Cost Averaging vs Lump-Sum Investing (`dollar-cost-averaging-vs-lump-sum`).
//! The same cash goes into the market at once or in equal shares, one a month, while the
//! waiting cash earns interest. Returns are seeded and illustrative, not market history.

use crate::common::{check_tol, fmt_fixed2};
use crate::market::mirrored_rows;
use crate::model::{num, rank_bars, rank_range, real, Ink, Line, ModelDef, Panel, Params, Verdict};

/// Illustrative cash to invest, in thousands of dollars.
pub const START_K: f64 = 120.0;
/// Months from the first buy to the comparison date.
pub const HORIZON: usize = 36;
pub const PATHS: usize = 200;

pub const MODEL: ModelDef = ModelDef {
    id: "f18",
    slug: "dollar-cost-averaging-vs-lump-sum",
    hud: "DOLLAR-COST AVERAGING VS LUMP SUM (F18)",
    select_label: "Investing Plan Preset",
    params: [
        num("buys", "Monthly Buys", 1.0, 36.0, 1.0),
        real(
            "return_pct",
            "Average Stock Return (%/yr)",
            -20.0,
            20.0,
            0.5,
        ),
        real("vol_pct", "Stock Volatility (%/yr)", 0.0, 40.0, 1.0),
        real("cash_pct", "Cash Interest (%/yr)", 0.0, 8.0, 0.25),
        num("path", "Sample Path", 1.0, 20.0, 1.0),
    ],
    regimes: [
        ("12 monthly buys", [12.0, 7.0, 16.0, 3.0, 1.0]),
        ("6 monthly buys", [6.0, 7.0, 16.0, 3.0, 1.0]),
        ("36 monthly buys", [36.0, 7.0, 16.0, 3.0, 1.0]),
        ("Falling market", [12.0, -10.0, 25.0, 3.0, 2.0]),
        ("Cash beats stocks", [12.0, 3.0, 16.0, 5.0, 1.0]),
    ],
    falsify: [48.0, 7.0, 55.0, 12.0, 1.0],
    solve,
    panels,
};

/// Every dollar of one plan, month by month ($k).
pub struct Ledger {
    /// Stock plus waiting cash at each month, `0..=HORIZON`.
    pub wealth: Vec<f64>,
    pub bought: f64,
    pub interest: f64,
    pub cash_left: f64,
}

impl Ledger {
    fn end(&self) -> f64 {
        self.wealth[self.wealth.len() - 1]
    }
}

/// Spread the cash over `buys` monthly buys; each buy takes an equal share of what is left.
pub fn invest(logs: &[f64], buys: usize, cash_log: f64) -> Ledger {
    let (mut cash, mut stock) = (START_K, 0.0);
    let mut out = Ledger {
        wealth: Vec::with_capacity(logs.len() + 1),
        bought: 0.0,
        interest: 0.0,
        cash_left: 0.0,
    };
    for month in 0..=logs.len() {
        if month < buys {
            let buy = cash / (buys - month) as f64;
            cash -= buy;
            stock += buy;
            out.bought += buy;
        }
        out.wealth.push(stock + cash);
        if let Some(g) = logs.get(month) {
            let earned = cash * cash_log.exp_m1();
            out.interest += earned;
            cash += earned;
            stock *= g.exp();
        }
    }
    out.cash_left = cash;
    out
}

/// Cash in plus interest must equal cash spent on stock, with none left over.
pub fn conserved(ledger: &Ledger) -> bool {
    let tol = 1e-9 * START_K;
    ledger.cash_left.abs() <= tol
        && (START_K + ledger.interest - ledger.bought - ledger.cash_left).abs() <= tol
}

/// Final wealth when stock grows at a steady monthly log rate: buy `k` is `C c^k / n`.
pub fn steady_end(log: f64, buys: usize, cash_log: f64) -> f64 {
    (0..buys)
        .map(|k| (cash_log * k as f64 + log * (HORIZON - k) as f64).exp())
        .sum::<f64>()
        * START_K
        / buys as f64
}

fn monthly_log(pct: f64) -> f64 {
    (pct / 100.0).ln_1p() / 12.0
}

/// Monthly log returns of every path; the drift keeps the average yearly return at `return_pct`.
pub fn market_paths(p: &Params) -> Vec<Vec<f64>> {
    let sigma = p[2] / 100.0 / 12.0_f64.sqrt();
    let drift = monthly_log(p[1]) - 0.5 * sigma * sigma;
    let mut rows = mirrored_rows(1979, PATHS, HORIZON);
    for z in rows.iter_mut().flatten() {
        *z = drift + sigma * *z;
    }
    rows
}

/// The lump-sum and monthly-buy ledgers on one path.
fn both(p: &Params, logs: &[f64]) -> [Ledger; 2] {
    let cash_log = monthly_log(p[3]);
    [
        invest(logs, 1, cash_log),
        invest(logs, p[0] as usize, cash_log),
    ]
}

/// Final wealth of both plans on every path.
fn ends(p: &Params) -> Vec<[f64; 2]> {
    market_paths(p)
        .iter()
        .map(|logs| both(p, logs).map(|l| l.end()))
        .collect()
}

/// Average and one-in-twenty low of one plan.
fn summary(mut xs: Vec<f64>) -> (f64, f64) {
    xs.sort_by(f64::total_cmp);
    (xs.iter().sum::<f64>() / xs.len() as f64, xs[xs.len() / 20])
}

fn solve(p: &Params) -> Verdict {
    let (buys, cash_log, log) = (p[0] as usize, monthly_log(p[3]), monthly_log(p[1]));
    let steady = vec![log; HORIZON];
    for n in [1, buys] {
        let ledger = invest(&steady, n, cash_log);
        check_tol(conserved(&ledger), "cash flows do not add up")?;
        let want = steady_end(log, n, cash_log);
        check_tol(
            (ledger.end() - want).abs() <= 1e-9 * want,
            "ledger differs from the closed form",
        )?;
    }
    let plan = invest(&steady, buys, cash_log);
    let all = ends(p);
    let ahead = all.iter().filter(|e| e[0] > e[1] + 1e-9).count();
    let inv = format!(
        "OK: ${}k + ${}k interest = ${}k bought | lump sum ahead on {}% of paths",
        START_K as i64,
        fmt_fixed2(plan.interest),
        fmt_fixed2(plan.bought),
        fmt_fixed2(100.0 * ahead as f64 / PATHS as f64)
    );
    let (lump, lump_low) = summary(all.iter().map(|e| e[0]).collect());
    let (dca, dca_low) = summary(all.iter().map(|e| e[1]).collect());
    let met = format!(
        "Average end: lump ${}k, buys ${}k | 1-in-20 low: lump ${}k, buys ${}k",
        fmt_fixed2(lump),
        fmt_fixed2(dca),
        fmt_fixed2(lump_low),
        fmt_fixed2(dca_low)
    );
    Ok((inv, met))
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let rows = market_paths(p);
    let [lump, plan] = both(p, &rows[p[4] as usize - 1]);
    let all = lump.wealth.iter().chain(&plan.wealth);
    let (lo, hi) = all.fold((START_K, START_K), |(a, b), w| (a.min(*w), b.max(*w)));
    let lines = [(Ink::Accent, 4.0, &lump), (Ink::Blue, 2.0, &plan)]
        .map(|(ink, width, l)| Line::steps(ink, width, &l.wealth));
    let at = cursor * HORIZON as f64;
    let mut gaps: Vec<f64> = ends(p).iter().map(|e| e[0] - e[1]).collect();
    gaps.sort_by(f64::total_cmp);
    let (low, high) = (gaps[0], gaps[PATHS - 1]);
    [
        Panel {
            title: format!(
                "SAMPLE PATH {} | $120k becomes ${}k at once, ${}k in {} buys",
                p[4] as i64,
                fmt_fixed2(lump.end()),
                fmt_fixed2(plan.end()),
                p[0] as i64
            ),
            legend: "36 months | Amber: all at once | Blue: monthly buys plus waiting cash (illustrative)",
            x: (0.0, HORIZON as f64),
            y: (lo * 0.97, hi * 1.03),
            marks: lines.iter().map(|l| (Ink::Text, at, l.at(at))).collect(),
            lines: lines.into(),
            bars: Vec::new(),
            labels: Vec::new(),
        },
        Panel {
            title: format!(
                "LUMP SUM MINUS MONTHLY BUYS | {PATHS} paths, from {}k to {}k dollars",
                fmt_fixed2(low),
                fmt_fixed2(high)
            ),
            legend: "One bar per path, worst to best for the lump sum | Green: ahead | Coral: behind",
            x: (0.0, PATHS as f64),
            y: rank_range(&gaps, 0.1),
            marks: Vec::new(),
            lines: vec![Line::rule(0.0, PATHS as f64, 0.0)],
            bars: rank_bars(&gaps),
            labels: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn share_ahead(p: &Params) -> f64 {
        let all = ends(p);
        all.iter().filter(|e| e[0] > e[1]).count() as f64 / all.len() as f64
    }

    #[test]
    fn a_hand_worked_plan_matches() {
        // Two buys, no interest: 60 bought, doubles to 120, 60 more bought = 180, halves to 90.
        let logs = [2.0_f64.ln(), 0.5_f64.ln()];
        let plan = invest(&logs, 2, 0.0);
        for (got, want) in plan.wealth.iter().zip([120.0, 180.0, 90.0]) {
            assert!((got - want).abs() < 1e-9, "{got} {want}");
        }
        let lump = invest(&logs, 1, 0.0);
        assert!((lump.end() - 120.0).abs() < 1e-9);
        // 10% interest a month on the waiting 60: 66 is bought, not 60.
        let paid = invest(&logs, 2, 1.1_f64.ln());
        assert!((paid.bought - 126.0).abs() < 1e-9 && (paid.interest - 6.0).abs() < 1e-9);
    }

    #[test]
    fn every_schedule_conserves_cash_and_a_broken_one_does_not() {
        for buys in 1..=HORIZON {
            for cash in [0.0, 3.0, 8.0] {
                let ledger = invest(&[0.01; HORIZON], buys, monthly_log(cash));
                assert!(conserved(&ledger), "{buys} at {cash}");
            }
        }
        let unfinished = invest(&[0.01; 5], 12, 0.0);
        assert!(!conserved(&unfinished), "cash is still waiting");
        let mut lost = invest(&[0.01; HORIZON], 12, 0.0);
        lost.bought -= 0.001;
        assert!(!conserved(&lost));
    }

    #[test]
    fn one_buy_is_the_lump_sum_exactly() {
        let mut p = MODEL.regimes[0].1;
        p[0] = 1.0;
        assert!(ends(&p).iter().all(|e| e[0] == e[1]));
        assert!(solve(&p).expect("holds").0.contains("ahead on 0.00%"));
    }

    #[test]
    fn the_market_decides_who_wins_and_spreading_cuts_risk() {
        let up = MODEL.regimes[0].1;
        assert!(share_ahead(&up) > 0.5);
        assert!(share_ahead(&MODEL.regimes[3].1) < 0.5);
        let all = ends(&up);
        let spread = |i: usize| {
            let xs: Vec<f64> = all.iter().map(|e| e[i]).collect();
            let mean = xs.iter().sum::<f64>() / xs.len() as f64;
            xs.iter().map(|x| (x - mean).powi(2)).sum::<f64>()
        };
        assert!(spread(0) > spread(1));
    }

    #[test]
    fn calm_paths_follow_the_chosen_return() {
        let rows = market_paths(&[12.0, 7.0, 0.0, 3.0, 1.0]);
        let year: f64 = rows[5][..12].iter().sum();
        assert!((year.exp() - 1.07).abs() < 1e-12);
    }
}
