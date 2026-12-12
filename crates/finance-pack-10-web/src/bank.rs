//! F25: Diamond-Dybvig bank run and reserve coverage (`bank-run-diamond-dybvig`).
//! Each depositor puts in $1. The bank keeps some as cash and locks the rest in a long asset that
//! pays `LONG` if held, or a fire-sale price if sold early. Anyone may leave early for `c1`; those
//! who wait split what is left, `c2`. Waiting is sensible only while `c2 >= c1`.

use crate::common::{bisect, check_tol, fmt_fixed2};
use crate::model::{padded, sample, Ink, Line, Mark, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f25",
    slug: "bank-run-diamond-dybvig",
    hud: "DIAMOND-DYBVIG BANK RUN (F25)",
    select_label: "Bank Preset",
    params: [
        ParamDef {
            key: "early_pct",
            label: "Need Cash Early (%)",
            lo: 5.0,
            hi: 80.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "payout",
            label: "Early Payout per $1 ($)",
            lo: 1.0,
            hi: 1.3,
            step: 0.01,
            int: false,
        },
        ParamDef {
            key: "reserve_pct",
            label: "Cash Reserves (%)",
            lo: 0.0,
            hi: 100.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "sale_pct",
            label: "Fire-Sale Price (%)",
            lo: 10.0,
            hi: 100.0,
            step: 1.0,
            int: false,
        },
    ],
    regimes: [
        ("Sound bank, but a run can start", [25.0, 1.10, 20.0, 60.0]),
        ("Thick reserves", [25.0, 1.10, 60.0, 60.0]),
        ("No reserves, only the run", [25.0, 1.10, 0.0, 60.0]),
        ("Easy sales at full price", [25.0, 1.10, 20.0, 100.0]),
        ("Narrow bank, run-proof", [25.0, 1.0, 100.0, 60.0]),
    ],
    falsify: [25.0, 2.0, 120.0, 0.0],
    solve,
    settle: |_| {},
    panels,
};

/// What $1 in the long asset pays if it is held to the end.
const LONG: f64 = 1.5;

/// One bank: early payout, cash share and fire-sale price, per $1 deposited.
#[derive(Clone, Copy)]
pub struct Bank {
    pub pay: f64,
    pub cash: f64,
    pub sale: f64,
}

impl Bank {
    pub fn new(p: &Params) -> Self {
        Self {
            pay: p[1],
            cash: p[2] / 100.0,
            sale: p[3] / 100.0,
        }
    }

    /// Money left for everyone who waits once a share `f` has left; negative is a shortfall.
    fn pool(self, f: f64) -> f64 {
        let due = f * self.pay;
        let locked = 1.0 - self.cash;
        if due <= self.cash {
            LONG * locked + self.cash - due
        } else {
            LONG * (locked - (due - self.cash) / self.sale)
        }
    }

    /// Payoff `c2` for each depositor who waits.
    pub fn wait(self, f: f64) -> f64 {
        let f = f.min(0.999_999);
        self.pool(f).max(0.0) / (1.0 - f)
    }

    /// Average payoff for each depositor who leaves: `c1`, until the bank runs dry.
    pub fn leave(self, f: f64) -> f64 {
        let raised = self.cash + self.sale * (1.0 - self.cash);
        self.pay.min(raised / f.max(1e-9))
    }

    /// Waiting still pays at least the early payout.
    pub fn stays(self, f: f64) -> bool {
        self.pool(f) - self.pay * (1.0 - f) >= -1e-12
    }

    /// Run threshold `f_crit`: the largest share that can leave before waiting stops paying.
    pub fn tipping(self) -> f64 {
        let locked = 1.0 - self.cash;
        if LONG * locked + self.cash < self.pay - 1e-12 {
            return 0.0;
        }
        let spare = LONG * (locked + self.cash / self.sale) - self.pay;
        (spare / (self.pay * (LONG / self.sale - 1.0))).min(1.0)
    }

    /// The same threshold found by searching the payoffs instead of solving for it.
    fn searched(self) -> f64 {
        if self.stays(1.0) {
            1.0
        } else {
            bisect(0.0, 1.0, |f| self.stays(f))
        }
    }

    /// Waiting pays below `tip` and stops paying above it, across the whole range.
    fn splits_at(self, tip: f64) -> bool {
        (0..=200)
            .map(|i| f64::from(i) / 200.0)
            .filter(|f| (f - tip).abs() > 1e-6)
            .all(|f| self.stays(f) == (f < tip))
    }
}

fn pct(x: f64) -> String {
    format!("{}%", fmt_fixed2(x * 100.0))
}

fn usd(x: f64) -> String {
    format!("${}", fmt_fixed2(x))
}

fn solve(p: &Params) -> Verdict {
    let bank = Bank::new(p);
    let tip = bank.tipping();
    check_tol(
        (bank.searched() - tip).abs() <= 1e-9,
        "tipping point does not match the payoffs",
    )?;
    check_tol(bank.splits_at(tip), "waiting pays past the tipping point")?;
    let early = p[0] / 100.0;
    let inv = if early > tip {
        format!(
            "OK: {} leave early, past the tipping point {}, so everyone runs",
            pct(early),
            pct(tip)
        )
    } else if tip >= 1.0 {
        "OK: run-proof, waiting never pays less than leaving".into()
    } else {
        format!(
            "OK: c2={} >= c1={} | a run starts past f_crit={} leaving",
            usd(bank.wait(early)),
            usd(bank.pay),
            pct(tip)
        )
    };
    let met = format!(
        "Per $1: leave {} | wait {} | if everyone runs {} on average",
        usd(bank.leave(early)),
        usd(bank.wait(early)),
        usd(bank.leave(1.0))
    );
    Ok((inv, met))
}

/// Tipping point against cash reserves, falling to zero once the cash cannot fund the promise.
fn reserve_line(bank: Bank) -> Line {
    let most = ((LONG - bank.pay) / (LONG - 1.0)).min(1.0);
    let mut line = sample(Ink::Blue, 2.4, 0.0, most, |cash| {
        Bank { cash, ..bank }.tipping()
    });
    if most < 1.0 {
        line.pts.extend([(most, 0.0), (1.0, 0.0)]);
    }
    line
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let bank = Bank::new(p);
    let early = p[0] / 100.0;
    let tip = bank.tipping();
    let rule = |x0: f64, y0: f64, x1: f64, y1: f64| Line {
        ink: Ink::Muted,
        width: 1.0,
        pts: vec![(x0, y0), (x1, y1)],
    };
    [
        Panel {
            title: "PAYOFF PER $1 BY SHARE LEAVING EARLY, 0..100% | long asset pays $1.50".into(),
            legend:
                "Green: wait | Coral: leave | Blue: tipping point | Amber ring, grey line: yours",
            x: (0.0, 1.0),
            y: padded(LONG),
            lines: vec![
                rule(early, 0.0, early, LONG),
                sample(Ink::Green, 4.5, 0.0, 1.0, |f| bank.wait(f)),
                sample(Ink::Coral, 2.0, 0.0, 1.0, |f| bank.leave(f)),
            ],
            marks: vec![
                Mark::dot(cursor, bank.wait(cursor)),
                Mark::spot(Ink::Blue, tip, bank.pay),
                Mark::ring(early, bank.wait(early)),
            ],
        },
        Panel {
            title: "TIPPING POINT BY CASH RESERVES, 0..100% | too much cash cannot fund the payout"
                .into(),
            legend: "Blue: share that starts a run | Grey: share needing cash | Amber ring: yours",
            x: (0.0, 1.0),
            y: padded(1.0),
            lines: vec![rule(0.0, early, 1.0, early), reserve_line(bank)],
            marks: vec![
                Mark::dot(
                    cursor,
                    Bank {
                        cash: cursor,
                        ..bank
                    }
                    .tipping(),
                ),
                Mark::ring(bank.cash, tip),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bank(pay: f64, cash: f64, sale: f64) -> Bank {
        Bank { pay, cash, sale }
    }

    #[test]
    fn classic_bank_matches_by_hand() {
        // No cash, no fire-sale loss: waiting pays 1.5(1 - 1.2f)/(1 - f), which is 1.2 at f = 1/2.
        let classic = bank(1.2, 0.0, 1.0);
        assert!((classic.tipping() - 0.5).abs() < 1e-12);
        assert!((classic.wait(0.5) - 1.2).abs() < 1e-12);
        assert!((classic.wait(0.0) - 1.5).abs() < 1e-12);
        // Everyone runs: $1 raised for $1.20 promised.
        assert!((classic.leave(1.0) - 1.0).abs() < 1e-12);
        // 20% cash, 60% fire sale: (1.5 * (0.8 + 1/3) - 1.1) / (1.1 * 1.5) = 4/11.
        assert!((bank(1.1, 0.2, 0.6).tipping() - 4.0 / 11.0).abs() < 1e-12);
    }

    #[test]
    fn reserves_help_until_they_cannot_fund_the_promise() {
        let at = |cash| bank(1.1, cash, 0.6).tipping();
        assert!(at(0.0) < at(0.2) && at(0.2) < at(0.8));
        assert_eq!(at(0.81), 0.0, "0.19 * 1.5 + 0.81 is below 1.1");
        assert_eq!(bank(1.0, 1.0, 0.6).tipping(), 1.0);
        assert_eq!(bank(1.0, 1.0, 0.6).searched(), 1.0);
        assert!(bank(1.1, 0.0, 0.6).wait(0.9).abs() < 1e-12);
    }

    #[test]
    fn every_outcome_is_named_and_a_wrong_threshold_is_caught() {
        let say = |i: usize| solve(&MODEL.regimes[i].1).expect("holds").0;
        assert!(say(0).contains("a run starts past f_crit=36.36%"));
        assert!(say(2).contains("everyone runs"));
        assert!(say(4).contains("run-proof"));
        let b = bank(1.1, 0.2, 0.6);
        assert!(b.splits_at(b.tipping()));
        assert!(!b.splits_at(b.tipping() + 0.02));
        assert!(!b.splits_at(b.tipping() - 0.02));
    }

    #[test]
    fn pool_and_leave_branch_points_at_five_percent() {
        // Branch point: due = 1.1 f meets cash 0.2 at f = 0.2 / 1.1 = 0.181818; 0.1730 and 0.1908 sit 5% either side.
        let b = bank(1.1, 0.2, 0.6);
        // Branch 1 (due 0.1903 <= 0.2): 1.5 * 0.8 + 0.2 - 0.1903 = 1.2097; wait = 1.2097 / 0.827.
        assert!((b.pool(0.1730) - 1.2097).abs() < 1e-9);
        assert!((b.wait(0.1730) - 1.462_757).abs() < 1e-6);
        // Branch 2 (due 0.20988 > 0.2): 1.5 * (0.8 - 0.00988 / 0.6) = 1.1753; wait = 1.1753 / 0.8092.
        assert!((b.pool(0.1908) - 1.1753).abs() < 1e-9);
        assert!((b.wait(0.1908) - 1.452_422).abs() < 1e-6);
        // raised / f meets pay at f = 0.68 / 1.1 = 0.618182; 0.5873 is inside and takes the pay arm.
        assert!((b.leave(0.5873) - 1.1).abs() < 1e-9);
        // 0.6490 is inside the 5% band above the crossover; 0.68 / 0.6490 = 1.047766.
        assert!((b.leave(0.6490) - 1.0478).abs() < 1e-4);
    }
}

#[cfg(test)]
mod table_edges {
    use super::*;

    #[test]
    fn early_pct_accepts_5_to_80_only() {
        let p = &MODEL.params[0];
        assert!(p.valid(5.0) && p.valid(6.0) && p.valid(79.0) && p.valid(80.0));
        assert!(!p.valid(4.0) && !p.valid(4.9) && !p.valid(81.0));
    }

    #[test]
    fn payout_accepts_1_to_1_3_only() {
        let p = &MODEL.params[1];
        assert!(p.valid(1.0) && p.valid(1.01) && p.valid(1.29) && p.valid(1.3) && p.valid(1.15));
        assert!(!p.valid(0.99) && !p.valid(1.31));
    }

    #[test]
    fn reserve_pct_accepts_0_to_100_only() {
        let p = &MODEL.params[2];
        assert!(p.valid(0.0) && p.valid(1.0) && p.valid(99.0) && p.valid(100.0));
        assert!(!p.valid(-1.0) && !p.valid(101.0));
    }

    #[test]
    fn sale_pct_accepts_10_to_100_only() {
        let p = &MODEL.params[3];
        assert!(p.valid(10.0) && p.valid(11.0) && p.valid(99.0) && p.valid(100.0));
        assert!(!p.valid(9.0) && !p.valid(9.6) && !p.valid(101.0));
    }
}
