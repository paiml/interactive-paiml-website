//! F20: Taxable vs Tax-Deferred vs Roth compounding (`tax-advantaged-compound-drag`).
//! The same pre-tax pay goes into three accounts. Traditional is taxed once at the end, Roth once
//! at the start, and the taxable account at the start and then on every year's gain. Multiplying
//! by `1 - tax` commutes with compounding, so equal rates make Traditional and Roth equal.

use crate::common::{check_tol, fmt_fixed2};
use crate::model::{padded, sample, Ink, Mark, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f20",
    slug: "tax-advantaged-compound-drag",
    hud: "TAXABLE vs TAX-DEFERRED vs ROTH (F20)",
    select_label: "Tax Rate Preset",
    params: [
        ParamDef {
            key: "return_pct",
            label: "Yearly Return (%)",
            lo: 0.0,
            hi: 12.0,
            step: 0.25,
            int: false,
        },
        ParamDef {
            key: "years",
            label: "Years Invested",
            lo: 1.0,
            hi: 50.0,
            step: 1.0,
            int: true,
        },
        ParamDef {
            key: "tax_now_pct",
            label: "Tax Rate Now (%)",
            lo: 0.0,
            hi: TAX_HI,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "tax_later_pct",
            label: "Tax Rate Later (%)",
            lo: 0.0,
            hi: TAX_HI,
            step: 1.0,
            int: false,
        },
    ],
    regimes: [
        ("Same tax rate now and later", [7.0, 30.0, 24.0, 24.0]),
        ("Lower rate in retirement", [7.0, 30.0, 32.0, 15.0]),
        ("Higher rate in retirement", [7.0, 30.0, 12.0, 28.0]),
        ("Short horizon", [5.0, 5.0, 24.0, 24.0]),
        ("No tax at all", [7.0, 30.0, 0.0, 0.0]),
    ],
    falsify: [7.0, 30.0, 24.0, 110.0],
    solve,
    settle: |_| {},
    panels,
};

const TAX_HI: f64 = 50.0;

/// Pre-tax pay put to work, in dollars.
const STAKE: f64 = 1000.0;

/// After-tax wealth in each account.
#[derive(Clone, Copy)]
pub struct Wealth {
    pub traditional: f64,
    pub roth: f64,
    pub taxable: f64,
}

/// One saver: yearly return and the tax rate at each end, as fractions.
#[derive(Clone, Copy)]
pub struct Plan {
    pub r: f64,
    pub now: f64,
    pub later: f64,
}

impl Plan {
    pub fn new(p: &Params) -> Self {
        Self {
            r: p[0] / 100.0,
            now: p[2] / 100.0,
            later: p[3] / 100.0,
        }
    }

    /// Closed-form wealth if everything is cashed in after `t` years.
    pub fn wealth(self, t: f64) -> Wealth {
        let seed = STAKE * (1.0 - self.now);
        Wealth {
            traditional: STAKE * (1.0 + self.r).powf(t) * (1.0 - self.later),
            roth: seed * (1.0 + self.r).powf(t),
            taxable: seed * (1.0 + self.r * (1.0 - self.now)).powf(t),
        }
    }

    /// The same wealth from a year-by-year ledger that pays each tax when it falls due.
    pub fn ledger(self, years: usize) -> Wealth {
        let seed = STAKE - STAKE * self.now;
        let (mut traditional, mut roth, mut taxable) = (STAKE, seed, seed);
        for _ in 0..years {
            traditional += traditional * self.r;
            roth += roth * self.r;
            let gain = taxable * self.r;
            taxable += gain - gain * self.now;
        }
        traditional -= traditional * self.later;
        Wealth {
            traditional,
            roth,
            taxable,
        }
    }
}

fn near(a: f64, b: f64, rel: f64) -> bool {
    (a - b).abs() <= rel * a.abs().max(b.abs())
}

fn agree(a: Wealth, b: Wealth) -> bool {
    near(a.traditional, b.traditional, 1e-9)
        && near(a.roth, b.roth, 1e-9)
        && near(a.taxable, b.taxable, 1e-9)
}

/// Equal rates tie; otherwise the account taxed at the lower rate wins.
fn ranked(plan: Plan, w: Wealth) -> bool {
    if plan.now == plan.later {
        near(w.traditional, w.roth, 1e-12)
    } else {
        (w.traditional > w.roth) == (plan.later < plan.now)
    }
}

fn money(v: f64) -> String {
    format!("${}", v.round() as i64)
}

fn solve(p: &Params) -> Verdict {
    let plan = Plan::new(p);
    let w = plan.ledger(p[1] as usize);
    check_tol(agree(w, plan.wealth(p[1])), "ledger and formula disagree")?;
    check_tol(ranked(plan, w), "tax rates do not decide the winner")?;
    check_tol(
        w.taxable <= w.roth * (1.0 + 1e-12),
        "yearly tax beats tax-free growth",
    )?;
    let gap = w.traditional - w.roth;
    let inv = if plan.now == plan.later {
        format!(
            "OK: tax now = tax later, so Traditional = Roth = {}",
            money(w.roth)
        )
    } else if gap > 0.0 {
        format!(
            "OK: tax falls from {}% to {}%, so Traditional wins by {}",
            fmt_fixed2(p[2]),
            fmt_fixed2(p[3]),
            money(gap)
        )
    } else {
        format!(
            "OK: tax rises from {}% to {}%, so Roth wins by {}",
            fmt_fixed2(p[2]),
            fmt_fixed2(p[3]),
            money(-gap)
        )
    };
    let met = format!(
        "Roth {} | Traditional {} | taxed yearly {}, {}% behind Roth",
        money(w.roth),
        money(w.traditional),
        money(w.taxable),
        fmt_fixed2((1.0 - w.taxable / w.roth) * 100.0)
    );
    Ok((inv, met))
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let plan = Plan::new(p);
    let years = p[1];
    let end = plan.wealth(years);
    let top = end.traditional.max(end.roth);
    let grown = STAKE * (1.0 + plan.r).powf(years);
    let by_tax = move |x: f64| grown * (1.0 - x / 100.0);
    let (t, x) = (cursor * years, cursor * TAX_HI);
    let now = plan.wealth(t);
    // Widest line first, so lines that coincide stay visible inside one another.
    let trio = |hi: f64,
                roth: &dyn Fn(f64) -> f64,
                trad: &dyn Fn(f64) -> f64,
                tax: &dyn Fn(f64) -> f64| {
        vec![
            sample(Ink::Green, 6.0, 0.0, hi, roth),
            sample(Ink::Blue, 3.4, 0.0, hi, trad),
            sample(Ink::Coral, 1.4, 0.0, hi, tax),
        ]
    };
    [
        Panel {
            title: format!(
                "AFTER-TAX VALUE OF $1,000 OF PAY over {} years | best {}",
                years as i64,
                money(top)
            ),
            legend: "Green: Roth | Blue: Traditional | Coral: taxable, gains taxed every year",
            x: (0.0, years),
            y: padded(top),
            lines: trio(
                years,
                &|t| plan.wealth(t).roth,
                &|t| plan.wealth(t).traditional,
                &|t| plan.wealth(t).taxable,
            ),
            marks: vec![
                Mark::dot(t, now.roth),
                Mark::dot(t, now.traditional),
                Mark::dot(t, now.taxable),
            ],
        },
        Panel {
            title: format!(
                "ENDING VALUE BY TAX RATE LATER, 0..50% | yours is {}%",
                fmt_fixed2(p[3])
            ),
            legend: "Same colours | Green square: tax later = tax now, a tie | Amber ring: yours",
            x: (0.0, TAX_HI),
            y: padded(grown),
            lines: trio(TAX_HI, &|_| end.roth, &by_tax, &|_| end.taxable),
            marks: vec![
                Mark::dot(x, by_tax(x)),
                Mark::spot(Ink::Green, p[2], end.roth),
                Mark::ring(p[3], end.traditional),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn equal_rates_make_traditional_and_roth_identical() {
        for r in [0.0, 1.0, 7.0, 12.0] {
            for tax in [0.0, 10.0, 24.0, 37.0, 50.0] {
                for years in [1.0, 13.0, 50.0] {
                    let p = [r, years, tax, tax];
                    let w = Plan::new(&p).ledger(years as usize);
                    assert!(near(w.traditional, w.roth, 1e-12), "{p:?}");
                    assert!(solve(&p).expect("ties").0.contains("Traditional = Roth"));
                }
            }
        }
    }

    #[test]
    fn values_match_by_hand() {
        // Two years at 10%: 1210 pre-tax. 20% now leaves 800, or 968 in the Roth. Yearly tax cuts
        // growth to 8%: 800 * 1.08^2 = 933.12. 50% later leaves Traditional 605.
        let w = Plan::new(&[10.0, 2.0, 20.0, 50.0]).ledger(2);
        assert!((w.roth - 968.0).abs() < 1e-9);
        assert!((w.taxable - 933.12).abs() < 1e-9);
        assert!((w.traditional - 605.0).abs() < 1e-9);
    }

    #[test]
    fn the_lower_rate_wins_and_a_wrong_ranking_is_caught() {
        let (low, _) = solve(&MODEL.regimes[1].1).expect("lower later");
        assert!(low.contains("Traditional wins"), "{low}");
        let (high, _) = solve(&MODEL.regimes[2].1).expect("higher later");
        assert!(high.contains("Roth wins"), "{high}");
        let w = Plan::new(&MODEL.regimes[1].1).ledger(30);
        assert!(!ranked(Plan::new(&MODEL.regimes[2].1), w));
        assert!(!ranked(Plan::new(&MODEL.regimes[0].1), w));
        assert!(!agree(w, Plan::new(&MODEL.regimes[1].1).wealth(29.0)));
    }
}

#[cfg(test)]
mod table_edges {
    use super::*;

    #[test]
    fn return_pct_valid_from_0_to_12_in_quarter_steps() {
        let p = &MODEL.params[0];
        assert!(p.valid(0.0));
        assert!(!p.valid(-0.25));
        assert!(p.valid(0.25));
        assert!(p.valid(11.75));
        assert!(p.valid(12.0));
        assert!(!p.valid(12.25));
    }

    #[test]
    fn years_valid_whole_from_1_to_50() {
        let p = &MODEL.params[1];
        assert!(p.valid(1.0));
        assert!(!p.valid(0.0));
        assert!(p.valid(49.0));
        assert!(p.valid(50.0));
        assert!(!p.valid(51.0));
        assert!(!p.valid(20.5));
    }

    #[test]
    fn tax_now_pct_valid_from_0_to_50() {
        let p = &MODEL.params[2];
        assert!(p.valid(0.0));
        assert!(!p.valid(-1.0));
        assert!(p.valid(49.0));
        assert!(p.valid(50.0));
        assert!(!p.valid(51.0));
    }

    #[test]
    fn tax_later_pct_valid_from_0_to_50() {
        let p = &MODEL.params[3];
        assert!(p.valid(0.0));
        assert!(!p.valid(-1.0));
        assert!(p.valid(49.0));
        assert!(p.valid(50.0));
        assert!(!p.valid(51.0));
    }
}
