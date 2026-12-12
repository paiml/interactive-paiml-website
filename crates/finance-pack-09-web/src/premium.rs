//! F22: Equity Risk Premium Decomposition (`equity-risk-premium-decomposition`).
//! In logs a stock return splits exactly into dividends, real earnings growth, the change in
//! the P/E multiple and inflation. Inputs are illustrative, not market history.

use crate::common::{check_tol, fmt_fixed2};
use crate::model::{real, Bar, Ink, Line, ModelDef, Panel, Params, Verdict};

pub const YEARS: usize = 10;
/// P/E multiple on the first day.
pub const START_PE: f64 = 20.0;
const START: f64 = 1000.0;

pub const MODEL: ModelDef = ModelDef {
    id: "f22",
    slug: "equity-risk-premium-decomposition",
    hud: "EQUITY RISK PREMIUM (F22)",
    select_label: "Return Source Preset",
    params: [
        real("dividend_pct", "Dividend Yield (%)", 0.0, 8.0, 0.25),
        real("growth_pct", "Real Earnings Growth (%/yr)", -4.0, 8.0, 0.25),
        real(
            "end_pe",
            "P/E After 10 Years (starts at 20)",
            8.0,
            40.0,
            0.5,
        ),
        real("inflation_pct", "Inflation (%/yr)", -2.0, 10.0, 0.25),
        real("bond_pct", "Bond Yield (%)", 0.0, 12.0, 0.25),
    ],
    regimes: [
        ("Steady valuations", [2.0, 2.0, 20.0, 2.5, 4.0]),
        ("P/E rises to 30", [2.0, 2.0, 30.0, 2.5, 4.0]),
        ("P/E falls to 12", [2.0, 2.0, 12.0, 2.5, 4.0]),
        ("High inflation", [4.0, 1.0, 12.0, 8.0, 9.0]),
        ("Premium vanishes", [1.5, 1.0, 18.0, 2.5, 5.0]),
    ],
    falsify: [2.0, 2.0, 60.0, 2.5, 20.0],
    solve,
    panels,
};

fn log_rate(pct: f64) -> f64 {
    (pct / 100.0).ln_1p()
}

/// Yearly log contributions: dividends, real earnings growth, P/E change, inflation.
pub fn parts(p: &Params) -> [f64; 4] {
    [
        log_rate(p[0]),
        log_rate(p[1]),
        (p[2] / START_PE).ln() / YEARS as f64,
        log_rate(p[3]),
    ]
}

/// Year-end value of $1000 of stock with every dividend reinvested, built from share counts,
/// earnings and the P/E rather than from the parts.
pub fn stock_path(p: &Params) -> Vec<f64> {
    let (mut shares, mut earnings) = (START / START_PE, 1.0);
    let mut out = vec![START];
    for year in 1..=YEARS {
        earnings *= (1.0 + p[1] / 100.0) * (1.0 + p[3] / 100.0);
        let pe = START_PE * (p[2] / START_PE).powf(year as f64 / YEARS as f64);
        let price = earnings * pe;
        let dividends = shares * price * p[0] / 100.0;
        shares += dividends / price;
        out.push(shares * price);
    }
    out
}

pub fn bond_path(p: &Params) -> Vec<f64> {
    (0..=YEARS)
        .map(|t| START * (1.0 + p[4] / 100.0).powi(t as i32))
        .collect()
}

/// Yearly log return of a wealth path.
fn yearly_log(path: &[f64]) -> f64 {
    (path[YEARS] / path[0]).ln() / YEARS as f64
}

/// The four parts must add up to the return the path really earned.
pub fn adds_up(parts: &[f64; 4], path: &[f64]) -> bool {
    (parts.iter().sum::<f64>() - yearly_log(path)).abs() <= 1e-12
}

fn pct(x: f64) -> String {
    fmt_fixed2(100.0 * x)
}

fn solve(p: &Params) -> Verdict {
    let parts = parts(p);
    let path = stock_path(p);
    check_tol(adds_up(&parts, &path), "parts do not add up to the return")?;
    let (total, bond) = (yearly_log(&path), log_rate(p[4]));
    let inv = format!(
        "OK: four parts add up to {}%/yr | bonds {}%/yr | premium {}%/yr",
        pct(total),
        pct(bond),
        pct(total - bond)
    );
    let met = format!(
        "Log %/yr: dividends {} | growth {} | P/E change {} | inflation {}",
        pct(parts[0]),
        pct(parts[1]),
        pct(parts[2]),
        pct(parts[3])
    );
    Ok((inv, met))
}

/// Waterfall steps `(label, ink, from, to)` from the first part to the premium over bonds.
pub fn waterfall(p: &Params) -> Vec<(&'static str, Ink, f64, f64)> {
    let mut out = Vec::new();
    let mut at = 0.0;
    for (name, v) in ["Divs", "Growth", "P/E", "Infl"].into_iter().zip(parts(p)) {
        let ink = if v < 0.0 { Ink::Coral } else { Ink::Green };
        out.push((name, ink, at, at + v));
        at += v;
    }
    let bond = log_rate(p[4]);
    out.push(("Total", Ink::Accent, 0.0, at));
    out.push(("Bonds", Ink::Blue, at, at - bond));
    out.push(("ERP", Ink::Accent, 0.0, at - bond));
    out
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let steps = waterfall(p);
    let ends = steps.iter().flat_map(|s| [s.2, s.3]);
    let (lo, hi) = ends.fold((0.0_f64, 0.001_f64), |(a, b), v| (a.min(v), b.max(v)));
    let pad = 0.06 * (hi - lo);
    let n = steps.len() as f64;
    let (stock, bond) = (stock_path(p), bond_path(p));
    let top = stock.iter().chain(&bond).fold(START, |m, v| m.max(*v));
    let lines = [(Ink::Blue, 3.6, &bond), (Ink::Green, 2.0, &stock)]
        .map(|(ink, width, path)| Line::steps(ink, width, path));
    let at = cursor * YEARS as f64;
    [
        Panel {
            title: "WHERE THE RETURN COMES FROM | log % a year, illustrative inputs".into(),
            legend:
                "Green adds, coral subtracts | Total less bonds (blue) leaves the premium (ERP)",
            x: (0.0, n),
            y: (lo - pad, hi + pad),
            marks: Vec::new(),
            lines: vec![Line::rule(0.0, n, 0.0)],
            labels: steps
                .iter()
                .enumerate()
                .map(|(i, s)| (i as f64 + 0.5, format!("{} {}", s.0, pct(s.3 - s.2))))
                .collect(),
            bars: steps
                .iter()
                .enumerate()
                .map(|(i, s)| Bar {
                    ink: s.1,
                    x0: i as f64 + 0.15,
                    x1: i as f64 + 0.85,
                    base: s.2,
                    y: s.3,
                })
                .collect(),
        },
        Panel {
            title: format!(
                "$1000 AFTER {YEARS} YEARS | stocks ${}, bonds ${}",
                stock[YEARS].round() as i64,
                bond[YEARS].round() as i64
            ),
            legend: "Green: stocks with dividends reinvested | Blue: bonds at the chosen yield",
            x: (0.0, YEARS as f64),
            y: (0.0, top * 1.05),
            marks: lines.iter().map(|l| (Ink::Text, at, l.at(at))).collect(),
            lines: lines.into(),
            bars: Vec::new(),
            labels: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_parts_match_by_hand() {
        // Only the P/E moves, 20 to 40: ten years at ln(2)/10 and $1000 becomes $2000.
        let p = [0.0, 0.0, 40.0, 0.0, 0.0];
        assert!((parts(&p)[2] - 2.0_f64.ln() / 10.0).abs() < 1e-15);
        assert!((stock_path(&p)[YEARS] - 2000.0).abs() < 1e-9);
        // Only a 5% dividend: 1.05^10.
        let d = [5.0, 0.0, 20.0, 0.0, 0.0];
        assert!((stock_path(&d)[YEARS] - 1000.0 * 1.05_f64.powi(10)).abs() < 1e-9);
        assert!((bond_path(&[0.0, 0.0, 20.0, 0.0, 5.0])[YEARS] - 1_628.894_626_777).abs() < 1e-6);
    }

    #[test]
    fn a_missing_part_breaks_the_identity() {
        for (_, p) in &MODEL.regimes {
            let path = stock_path(p);
            let good = parts(p);
            assert!(adds_up(&good, &path));
            for i in [0, 1, 3] {
                let mut bad = good;
                bad[i] = 0.0;
                assert!(!adds_up(&bad, &path));
            }
        }
        // Plain percentages instead of logs would not add up either.
        let p = MODEL.regimes[0].1;
        assert!(!adds_up(&[0.02, 0.02, 0.0, 0.025], &stock_path(&p)));
    }

    #[test]
    fn the_waterfall_ends_on_the_premium() {
        let p = MODEL.regimes[2].1;
        let steps = waterfall(&p);
        assert!(steps.windows(2).take(3).all(|w| w[0].3 == w[1].2));
        assert_eq!(steps[2].1, Ink::Coral, "a falling P/E subtracts");
        let premium = steps[6].3;
        let want = (stock_path(&p)[YEARS] / bond_path(&p)[YEARS]).ln() / YEARS as f64;
        assert!((premium - want).abs() < 1e-12);
    }

    #[test]
    fn inflation_moves_stocks_one_for_one_in_logs() {
        let [a, b] = [0.0, 6.0].map(|i| yearly_log(&stock_path(&[2.0, 2.0, 20.0, i, 4.0])));
        assert!((b - a - 1.06_f64.ln()).abs() < 1e-12);
    }
}

#[cfg(test)]
mod bond_path_full_yield {
    use super::*;

    #[test]
    fn a_hundred_percent_yield_doubles_each_year() {
        // bond_pct = 100 (p[4]): each year doubles, so the path is 1000 * 2^t for t in 0..=10.
        let p = [0.0, 0.0, 20.0, 0.0, 100.0];
        let path = bond_path(&p);
        assert_eq!(path.len(), 11);
        assert!((path[0] - 1000.0).abs() < 1e-9);
        assert!((path[1] - 2000.0).abs() < 1e-9);
        assert!((path[2] - 4000.0).abs() < 1e-9);
        assert!((path[3] - 8000.0).abs() < 1e-9);
        assert!((path[YEARS] - 1_024_000.0).abs() < 1e-9);
    }
}
