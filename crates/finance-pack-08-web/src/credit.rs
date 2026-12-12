//! F17: Baa & Aaa Credit Spreads and Implied Default (`corporate-credit-spreads-baa`).
//! The credit triangle turns a spread into a hazard rate, `h = s / (1 - R)`, and a risk-neutral
//! default probability `1 - exp(-h T) <= h T`. Spreads are illustrative inputs, not market data.

use crate::common::{check_tol, fmt_fixed2};
use crate::model::{sample, Ink, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f17",
    slug: "corporate-credit-spreads-baa",
    hud: "CREDIT SPREADS & DEFAULT (F17)",
    select_label: "Credit Cycle Preset",
    params: [
        ParamDef {
            key: "aaa_bp",
            label: "Aaa Spread (bp)",
            lo: 0.0,
            hi: 300.0,
            step: 5.0,
            int: true,
        },
        ParamDef {
            key: "baa_bp",
            label: "Baa Spread (bp)",
            lo: 0.0,
            hi: 1000.0,
            step: 5.0,
            int: true,
        },
        ParamDef {
            key: "recovery_pct",
            label: "Recovery Rate (%)",
            lo: 0.0,
            hi: 80.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "years",
            label: "Horizon (yr)",
            lo: 1.0,
            hi: 30.0,
            step: 1.0,
            int: true,
        },
    ],
    regimes: [
        ("Typical (illustrative)", [80.0, 200.0, 40.0, 10.0]),
        ("Calm expansion (illustrative)", [50.0, 130.0, 40.0, 10.0]),
        ("Recession (illustrative)", [140.0, 350.0, 35.0, 10.0]),
        ("Crisis (illustrative)", [250.0, 600.0, 30.0, 10.0]),
        ("Equal spreads, no premium", [100.0, 100.0, 40.0, 10.0]),
    ],
    falsify: [250.0, 100.0, 40.0, 10.0],
    solve,
    settle,
    panels,
};

/// Length of the stylised spread cycle in years.
const CYCLE_YEARS: f64 = 8.0;

/// Yearly hazard rate from a spread in basis points.
pub fn hazard(bp: f64, recovery_pct: f64) -> f64 {
    bp / 10_000.0 / (1.0 - recovery_pct / 100.0)
}

/// Default probability by year `t` at constant hazard `h`.
pub fn default_probability(h: f64, t: f64) -> f64 {
    -(-h * t).exp_m1()
}

/// Stylised cycle multiplier: one full swing every `CYCLE_YEARS`, never below one half.
pub fn cycle(t: f64) -> f64 {
    1.0 + 0.5 * (2.0 * std::f64::consts::PI * t / CYCLE_YEARS).sin()
}

fn settle(p: &mut Params) {
    p[1] = p[1].max(p[0]);
}

fn pct(x: f64) -> String {
    format!("{}%", fmt_fixed2(x * 100.0))
}

fn solve(p: &Params) -> Verdict {
    let [aaa, baa, rec, t] = *p;
    check_tol(baa >= aaa, "Baa spread is below Aaa spread")?;
    let h = hazard(baa, rec);
    let (pd_baa, pd_aaa) = (
        default_probability(h, t),
        default_probability(hazard(aaa, rec), t),
    );
    check_tol(pd_aaa <= pd_baa, "Aaa defaults more than Baa")?;
    check_tol(
        pd_baa <= (h * t).min(1.0) + 1e-12,
        "default exceeds hazard bound",
    )?;
    let inv = format!(
        "OK: Baa {}bp >= Aaa {}bp >= 0 | default {} <= bound {}",
        baa as i64,
        aaa as i64,
        pct(pd_baa),
        pct((h * t).min(1.0))
    );
    let met = format!(
        "Hazard={}/yr | {}yr default: Baa {}, Aaa {} | Baa loss={}",
        pct(h),
        t as i64,
        pct(pd_baa),
        pct(pd_aaa),
        pct(pd_baa * (1.0 - rec / 100.0))
    );
    Ok((inv, met))
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let [aaa, baa, rec, t] = *p;
    let (h_aaa, h_baa) = (hazard(aaa, rec), hazard(baa, rec));
    let pd_aaa = move |x: f64| default_probability(h_aaa, x);
    let pd_baa = move |x: f64| default_probability(h_baa, x);
    let top_y = ((h_baa * t).min(1.0) * 1.05).max(0.001);
    let span = 2.0 * CYCLE_YEARS;
    let (dot, dot_c) = (cursor * t, cursor * span);
    [
        Panel {
            title: format!(
                "IMPLIED DEFAULT over {} years (0..{}) | recovery {}%",
                t as i64,
                pct(top_y),
                fmt_fixed2(rec)
            ),
            legend: "Coral: Baa | Green: Aaa | Blue: hazard bound (risk-neutral, illustrative)",
            x: (0.0, t),
            y: (0.0, top_y),
            marks: vec![(Ink::Text, dot, pd_baa(dot)), (Ink::Text, dot, pd_aaa(dot))],
            lines: vec![
                sample(Ink::Blue, 1.2, 0.0, t, |x| h_baa * x),
                sample(Ink::Green, 2.4, 0.0, t, pd_aaa),
                sample(Ink::Coral, 2.4, 0.0, t, pd_baa),
            ],
            bars: Vec::new(),
        },
        Panel {
            title: format!(
                "STYLISED SPREAD CYCLE | {}-year swing, not market data",
                CYCLE_YEARS as i64
            ),
            legend: "Coral: Baa spread | Green: Aaa spread | Muted: your Baa input",
            x: (0.0, span),
            y: (0.0, (baa * 1.6).max(1.0)),
            marks: vec![(Ink::Text, dot_c, baa * cycle(dot_c))],
            lines: vec![
                sample(Ink::Muted, 1.0, 0.0, span, |_| baa),
                sample(Ink::Green, 2.0, 0.0, span, |x| aaa * cycle(x)),
                sample(Ink::Coral, 2.0, 0.0, span, |x| baa * cycle(x)),
            ],
            bars: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn credit_triangle_matches_by_hand() {
        // 120 bp at 40% recovery is a 2% hazard; ten years gives 1 - e^-0.2.
        let h = hazard(120.0, 40.0);
        assert!((h - 0.02).abs() < 1e-12);
        let pd = default_probability(h, 10.0);
        assert!((pd - (1.0 - (-0.2_f64).exp())).abs() < 1e-12);
        assert!(pd <= h * 10.0);
        assert!((cycle(2.0) - 1.5).abs() < 1e-12 && (cycle(6.0) - 0.5).abs() < 1e-12);
    }

    #[test]
    fn inverted_spreads_are_refused_and_settled() {
        let mut p = MODEL.falsify;
        assert_eq!(solve(&p), Err("Baa spread is below Aaa spread".to_string()));
        settle(&mut p);
        assert_eq!(p[1], 250.0);
        assert!(solve(&p).is_ok());
    }
}

#[cfg(test)]
mod hazard_default_pins {
    use super::*;

    #[test]
    fn hazard_divides_by_recovery_loss_and_default_is_one_minus_exp() {
        // 300 bp at 60% recovery: 0.03 / (1 - 0.6) = 0.075 per year.
        let hazard_300 = hazard(300.0, 60.0);
        assert!((hazard_300 - 0.075).abs() < 1e-12);
        // Hazard 0.5 over 2 years: 1 - e^-1.
        let pd_half = default_probability(0.5, 2.0);
        assert!((pd_half - (1.0 - (-1.0_f64).exp())).abs() < 1e-12);
        assert!(pd_half <= 0.5 * 2.0);
    }
}

#[cfg(test)]
mod table_edge_validity {
    use super::*;

    #[test]
    fn aaa_bp_table_edges_at_0_and_300() {
        let p = &MODEL.params[0];
        assert!(p.valid(0.0));
        assert!(!p.valid(-1.0));
        assert!(p.valid(299.0));
        assert!(p.valid(300.0));
        assert!(!p.valid(301.0));
        assert!(!p.valid(120.5));
    }

    #[test]
    fn baa_bp_table_edges_at_0_and_1000() {
        let p = &MODEL.params[1];
        assert!(p.valid(0.0));
        assert!(!p.valid(-1.0));
        assert!(p.valid(999.0));
        assert!(p.valid(1000.0));
        assert!(!p.valid(1001.0));
    }

    #[test]
    fn recovery_pct_table_edges_at_0_and_80() {
        let p = &MODEL.params[2];
        assert!(p.valid(0.0));
        assert!(!p.valid(-1.0));
        assert!(p.valid(79.0));
        assert!(p.valid(80.0));
        assert!(!p.valid(81.0));
        assert!(p.valid(40.5));
    }

    #[test]
    fn years_table_edges_at_1_and_30() {
        let p = &MODEL.params[3];
        assert!(p.valid(1.0));
        assert!(!p.valid(0.0));
        assert!(p.valid(29.0));
        assert!(p.valid(30.0));
        assert!(!p.valid(31.0));
    }
}
