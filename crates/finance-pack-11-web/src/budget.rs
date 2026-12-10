//! F21: federal budget identity (`federal-budget-deficits`). Revenue, programme spending and
//! interest are illustrative inputs; approximate past primary balances (not the published series) are shown beside them.

use crate::common::{check_tol, fmt_fixed2};
use crate::data::primary_balance;
use crate::model::{padded, rule, Bar, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f21",
    slug: "federal-budget-deficits",
    hud: "FEDERAL BUDGET BALANCE (F21)",
    select_label: "Budget Preset",
    params: [
        ParamDef {
            key: "revenue_pct",
            label: "Revenue (% of GDP)",
            lo: 10.0,
            hi: 30.0,
            step: 0.5,
            int: false,
        },
        ParamDef {
            key: "program_pct",
            label: "Program Spending (% of GDP)",
            lo: 10.0,
            hi: 40.0,
            step: 0.5,
            int: false,
        },
        ParamDef {
            key: "rate_pct",
            label: "Interest Rate on Debt (%)",
            lo: 0.0,
            hi: 12.0,
            step: 0.2,
            int: false,
        },
        ParamDef {
            key: "debt_pct",
            label: "Debt (% of GDP)",
            lo: 0.0,
            hi: 250.0,
            step: 5.0,
            int: false,
        },
    ],
    regimes: [
        ("Deficit (illustrative)", [18.0, 20.0, 3.0, 100.0]),
        (
            "Programs balanced, total in deficit",
            [20.0, 20.0, 4.0, 100.0],
        ),
        ("Balanced after interest", [21.0, 18.0, 3.0, 100.0]),
        (
            "Interest rate shock (illustrative)",
            [18.0, 20.0, 8.0, 100.0],
        ),
        ("Surplus, low debt (illustrative)", [22.0, 18.0, 3.0, 50.0]),
    ],
    falsify: [18.0, 20.0, 15.0, 300.0],
    solve,
    settle: |_| {},
    panels,
};

/// One year's budget, every field in percent of GDP.
#[derive(Clone, Copy)]
pub struct Budget {
    pub revenue: f64,
    pub program: f64,
    pub interest: f64,
}

impl Budget {
    pub fn new(p: &Params) -> Self {
        Self {
            revenue: p[0],
            program: p[1],
            interest: p[2] * p[3] / 100.0,
        }
    }

    pub fn outlays(self) -> f64 {
        self.program + self.interest
    }

    /// Revenue minus all outlays; negative is a deficit.
    pub fn balance(self) -> f64 {
        self.revenue - self.outlays()
    }

    /// Revenue minus programme spending only.
    pub fn primary(self) -> f64 {
        self.revenue - self.program
    }

    pub fn interest_share(self) -> f64 {
        self.interest / self.outlays()
    }

    fn check(self, balance: f64, share: f64) -> Result<(), String> {
        let gap = balance - (self.primary() - self.interest);
        check_tol(gap.abs() <= 1e-9, "balance is not primary minus interest")?;
        let rest = self.program / self.outlays();
        check_tol((share + rest - 1.0).abs() <= 1e-9, "outlay shares miss 1")
    }
}

fn solve(p: &Params) -> Verdict {
    let b = Budget::new(p);
    let (balance, share) = (b.balance(), b.interest_share());
    b.check(balance, share)?;
    let inv = format!(
        "OK: {}% = revenue {}% - outlays {}% = primary {}% - interest {}%",
        fmt_fixed2(balance),
        fmt_fixed2(b.revenue),
        fmt_fixed2(b.outlays()),
        fmt_fixed2(b.primary()),
        fmt_fixed2(b.interest)
    );
    let met = format!(
        "{} | interest takes {}% of outlays | illustrative inputs",
        outcome(balance),
        fmt_fixed2(share * 100.0)
    );
    Ok((inv, met))
}

/// Deficit, surplus, or balanced when the figure shown would be 0.00.
fn outcome(balance: f64) -> String {
    let size = fmt_fixed2(balance.abs());
    if size == "0.00" {
        return "Balanced".into();
    }
    let side = if balance < 0.0 { "Deficit" } else { "Surplus" };
    format!("{side} {size}% of GDP")
}

fn sign_ink(v: f64) -> Ink {
    if v < 0.0 {
        Ink::Coral
    } else {
        Ink::Green
    }
}

fn column(ink: Ink, centre: f64, half: f64, y: f64) -> Bar {
    Bar {
        ink,
        x0: centre - half,
        x1: centre + half,
        y,
    }
}

fn level(ink: Ink, width: f64, x: (f64, f64), y: f64) -> Line {
    Line {
        ink,
        width,
        pts: vec![(x.0, y), (x.1, y)],
    }
}

fn history_panel(primary: f64, cursor: f64) -> Panel {
    let rows = primary_balance();
    let x = (1965.0, 2025.0);
    let y = padded(rows.iter().map(|r| r.1).chain([0.0, primary]));
    let at = x.0 + 0.5 + cursor * (x.1 - x.0 - 1.0);
    let now = rows[((at - x.0 - 0.5) as usize).min(rows.len() - 1)];
    Panel {
        title: format!(
            "APPROXIMATE PRIMARY BALANCE, % of GDP (not the published series) | {}: {}%",
            now.0 as i64,
            fmt_fixed2(now.1)
        ),
        legend: "Green: primary surplus | Coral: primary deficit | Amber: your primary balance",
        x,
        y,
        bars: rows
            .iter()
            .map(|&(year, v)| column(sign_ink(v), year, 0.35, v))
            .collect(),
        lines: vec![
            level(Ink::Muted, 1.0, x, 0.0),
            rule(Ink::Text, at, y),
            level(Ink::Accent, 2.0, x, primary),
        ],
        marks: Vec::new(),
    }
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let b = Budget::new(p);
    let bars = [
        (Ink::Green, b.revenue),
        (Ink::Blue, b.program),
        (Ink::Coral, b.interest),
        (Ink::Accent, b.primary()),
        (Ink::Text, b.balance()),
    ];
    let x = (0.0, 5.0);
    [
        history_panel(b.primary(), cursor),
        Panel {
            title: "YOUR BUDGET, % of GDP (illustrative inputs, not a published budget)".into(),
            legend: "Left to right: revenue, programs, interest, primary balance, total balance",
            x,
            y: padded(bars.iter().map(|(_, v)| *v).chain([0.0])),
            lines: vec![level(Ink::Muted, 1.0, x, 0.0)],
            bars: bars
                .iter()
                .enumerate()
                .map(|(i, &(ink, v))| column(ink, i as f64 + 0.5, 0.3, v))
                .collect(),
            marks: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deficit_identity_matches_by_hand() {
        // 18% revenue; 20% programs plus 3% of a 100% debt makes 23% outlays.
        let b = Budget::new(&MODEL.regimes[0].1);
        assert!((b.interest - 3.0).abs() < 1e-12);
        assert!((b.outlays() - 23.0).abs() < 1e-12);
        assert!((b.balance() + 5.0).abs() < 1e-12);
        assert!((b.primary() + 2.0).abs() < 1e-12);
        assert!((b.interest_share() - 3.0 / 23.0).abs() < 1e-12);
        assert!(b.check(-5.1, 3.0 / 23.0).is_err());
        assert!(b.check(-5.0, 0.2).is_err());
    }

    #[test]
    fn presets_tell_the_story_they_name() {
        let at = |i: usize| Budget::new(&MODEL.regimes[i].1);
        assert!(at(1).primary() == 0.0 && at(1).balance() < 0.0);
        assert!(MODEL.regimes[1].0.ends_with("total in deficit"));
        assert!(at(2).balance().abs() < 1e-12);
        assert!(at(3).balance() < at(0).balance());
        let (_, met) = solve(&MODEL.regimes[4].1).expect("surplus holds");
        assert!(met.starts_with("Surplus 2.50%"), "{met}");
    }

    #[test]
    fn a_balance_that_shows_as_zero_is_called_balanced() {
        let (_, met) = solve(&MODEL.regimes[2].1).expect("balanced preset holds");
        assert!(met.starts_with("Balanced | "), "{met}");
        for v in [0.0, -0.0, 0.004, -0.004] {
            assert_eq!(outcome(v), "Balanced");
        }
        assert_eq!(outcome(-0.006), "Deficit 0.01% of GDP");
        assert_eq!(outcome(0.006), "Surplus 0.01% of GDP");
        assert_eq!(outcome(-60.0), "Deficit 60.00% of GDP");
    }

    #[test]
    fn the_history_cursor_reads_the_approximate_year() {
        let title = history_panel(0.0, 0.0).title;
        assert!(title.contains("APPROXIMATE") && title.contains("not the published series"));
        assert!(history_panel(0.0, 0.0).title.ends_with("1966: 0.65%"));
        assert!(history_panel(0.0, 1.0).title.ends_with("2024: -3.10%"));
        let mid = history_panel(0.0, (2000.0 - 1966.0 + 0.5) / 59.0);
        assert!(mid.title.ends_with("2000: 4.51%"), "{}", mid.title);
    }
}
