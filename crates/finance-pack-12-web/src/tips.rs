//! F23: TIPS Real Yields & Breakeven Inflation (`tips-breakeven-inflation`).
//! The exact breakeven `(1 + n) / (1 + r) - 1` is the inflation at which a Treasury and an
//! inflation-protected Treasury pay the same. Yields are illustrative inputs, not market data.

use crate::common::{check_tol, fmt_fixed2};
use crate::model::{sample, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f23",
    slug: "tips-breakeven-inflation",
    hud: "TIPS & BREAKEVEN INFLATION (F23)",
    select_label: "Bond Yield Preset",
    params: [
        ParamDef {
            key: "nominal_pct",
            label: "Treasury Yield (%)",
            lo: 0.0,
            hi: 15.0,
            step: 0.05,
            int: false,
        },
        ParamDef {
            key: "real_pct",
            label: "TIPS Real Yield (%)",
            lo: -3.0,
            hi: 8.0,
            step: 0.05,
            int: false,
        },
        ParamDef {
            key: "inflation_pct",
            label: "Inflation That Happens (%)",
            lo: -2.0,
            hi: 15.0,
            step: 0.05,
            int: false,
        },
        ParamDef {
            key: "years",
            label: "Holding Period (yr)",
            lo: 1.0,
            hi: 30.0,
            step: 1.0,
            int: true,
        },
    ],
    regimes: [
        ("Mild inflation (illustrative)", [4.25, 1.9, 3.0, 10.0]),
        ("Inflation surprise (illustrative)", [4.0, 1.5, 6.0, 10.0]),
        ("Negative real yield (illustrative)", [1.5, -1.0, 2.0, 10.0]),
        ("Falling prices (illustrative)", [2.0, 1.5, -0.5, 10.0]),
        ("Dead heat at breakeven", [4.04, 2.0, 2.0, 10.0]),
    ],
    falsify: [4.25, -100.0, 3.0, 10.0],
    solve,
    settle: |_| {},
    panels,
};

/// Exact Fisher breakeven inflation.
pub fn breakeven(nominal: f64, real: f64) -> f64 {
    (1.0 + nominal) / (1.0 + real) - 1.0
}

/// The shortcut: subtract one yield from the other.
pub fn linear_spread(nominal: f64, real: f64) -> f64 {
    nominal - real
}

/// Yearly growth of a TIPS when prices rise by `inflation`.
pub fn tips_growth(real: f64, inflation: f64) -> f64 {
    (1.0 + real) * (1.0 + inflation) - 1.0
}

/// Value of $100 after `t` years at a yearly rate.
pub fn value(rate: f64, t: f64) -> f64 {
    100.0 * (1.0 + rate).powf(t)
}

fn pct(x: f64) -> String {
    format!("{}%", fmt_fixed2(x * 100.0))
}

/// A TIPS beats the Treasury exactly when inflation beats the breakeven.
fn winner_holds(nominal: f64, real: f64, inflation: f64) -> bool {
    let edge = tips_growth(real, inflation) - nominal;
    let over = inflation - breakeven(nominal, real);
    over.abs() <= 1e-12 || (edge > 0.0) == (over > 0.0)
}

fn winner(nominal: f64, real: f64, inflation: f64) -> &'static str {
    let edge = tips_growth(real, inflation) - nominal;
    if edge.abs() <= 1e-9 {
        "dead heat"
    } else if edge > 0.0 {
        "TIPS win"
    } else {
        "Treasury wins"
    }
}

fn unpack(p: &Params) -> [f64; 4] {
    [p[0] / 100.0, p[1] / 100.0, p[2] / 100.0, p[3]]
}

fn solve(p: &Params) -> Verdict {
    let [nominal, real, inflation, t] = unpack(p);
    let exact = breakeven(nominal, real);
    let linear = linear_spread(nominal, real);
    check_tol(
        (tips_growth(real, exact) - nominal).abs() <= 1e-12,
        "breakeven does not equalise the bonds",
    )?;
    check_tol(
        (linear - exact - exact * real).abs() <= 1e-12,
        "shortcut error is not breakeven x real yield",
    )?;
    check_tol(winner_holds(nominal, real, inflation), "wrong bond wins")?;
    let inv = format!(
        "OK: breakeven {} exact, {} by subtraction | {}",
        pct(exact),
        pct(linear),
        winner(nominal, real, inflation)
    );
    let met = format!(
        "$100 in {} yr: TIPS=${} Treasury=${} | shortcut error={} bp",
        t as i64,
        fmt_fixed2(value(tips_growth(real, inflation), t)),
        fmt_fixed2(value(nominal, t)),
        fmt_fixed2((linear - exact) * 10_000.0)
    );
    Ok((inv, met))
}

fn upright(ink: Ink, width: f64, x: f64, y: (f64, f64)) -> Line {
    Line {
        ink,
        width,
        pts: vec![(x, y.0), (x, y.1)],
    }
}

/// TIPS lead over the Treasury (% a year) against the inflation that happens.
fn lead_panel(p: &Params, cursor: f64) -> Panel {
    let [nominal, real, inflation, _] = unpack(p);
    let lead = move |x: f64| (tips_growth(real, x / 100.0) - nominal) * 100.0;
    let (exact, linear) = (
        breakeven(nominal, real) * 100.0,
        linear_spread(nominal, real) * 100.0,
    );
    let yours = inflation * 100.0;
    let x = (
        exact.min(linear).min(yours) - 2.0,
        exact.max(linear).max(yours) + 2.0,
    );
    let y = (lead(x.0) * 1.1, lead(x.1) * 1.1);
    let dot = x.0 + cursor * (x.1 - x.0);
    Panel {
        title: format!(
            "TIPS LEAD (% a year) at {}..{} inflation",
            pct(x.0 / 100.0),
            pct(x.1 / 100.0)
        ),
        legend: "Blue: exact breakeven | Coral: subtraction shortcut | Amber: your inflation",
        x,
        y,
        marks: vec![
            (Ink::Text, dot, lead(dot)),
            (Ink::Accent, yours, lead(yours)),
        ],
        lines: vec![
            Line {
                ink: Ink::Muted,
                width: 1.0,
                pts: vec![(x.0, 0.0), (x.1, 0.0)],
            },
            upright(Ink::Coral, 1.6, linear, y),
            upright(Ink::Blue, 1.6, exact, y),
            sample(Ink::Green, 2.4, x.0, x.1, lead),
        ],
        bars: Vec::new(),
    }
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let [nominal, real, inflation, t] = unpack(p);
    let tips = move |x: f64| value(tips_growth(real, inflation), x);
    let treasury = move |x: f64| value(nominal, x);
    let top = tips(t).max(treasury(t)).max(100.0);
    let low = tips(t).min(treasury(t)).min(100.0);
    let pad = 0.1 * (top - low).max(1.0);
    let dot = cursor * t;
    [
        Panel {
            title: format!(
                "$100 after {} years: TIPS ${} | Treasury ${}",
                t as i64,
                fmt_fixed2(tips(t)),
                fmt_fixed2(treasury(t))
            ),
            legend: "Green: TIPS, growing with your inflation | Blue: Treasury (illustrative)",
            x: (0.0, t),
            y: (low - pad, top + pad),
            marks: vec![(Ink::Text, dot, tips(dot)), (Ink::Text, dot, treasury(dot))],
            lines: vec![
                sample(Ink::Muted, 1.0, 0.0, t, |_| 100.0),
                sample(Ink::Blue, 2.4, 0.0, t, treasury),
                sample(Ink::Green, 2.4, 0.0, t, tips),
            ],
            bars: Vec::new(),
        },
        lead_panel(p, cursor),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn breakeven_matches_by_hand() {
        // 1.0404 / 1.02 = 1.02 exactly; subtraction says 2.04%.
        assert!((breakeven(0.0404, 0.02) - 0.02).abs() < 1e-12);
        assert!((linear_spread(0.0404, 0.02) - 0.0204).abs() < 1e-12);
        // With a zero real yield the shortcut is exact; with a negative one it runs low.
        assert!((breakeven(0.03, 0.0) - linear_spread(0.03, 0.0)).abs() < 1e-12);
        assert!((breakeven(0.0, -0.5) - 1.0).abs() < 1e-12, "1 / 0.5 - 1");
        assert!(linear_spread(0.015, -0.01) < breakeven(0.015, -0.01));
        assert!(linear_spread(0.0425, 0.019) > breakeven(0.0425, 0.019));
    }

    #[test]
    fn at_breakeven_both_bonds_end_level_and_either_side_one_wins() {
        for (n, r) in [(0.0425, 0.019), (0.015, -0.01), (0.15, 0.08), (0.0, 0.05)] {
            let be = breakeven(n, r);
            let gap = value(tips_growth(r, be), 30.0) - value(n, 30.0);
            assert!(gap.abs() < 1e-8, "{n}/{r}: {gap}");
            assert_eq!(winner(n, r, be), "dead heat");
            assert_eq!(winner(n, r, be + 0.01), "TIPS win");
            assert_eq!(winner(n, r, be - 0.01), "Treasury wins");
            assert!(winner_holds(n, r, be + 0.01) && winner_holds(n, r, be - 0.01));
        }
    }
}
