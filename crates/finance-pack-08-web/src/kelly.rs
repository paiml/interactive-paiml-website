//! F16: Kelly Criterion, Fractional Kelly & Ruin Probability (`kelly-criterion-log-growth`).
//! A repeated bet wins `b` per unit staked with probability `p` and loses `a` otherwise.
//! `f* = p/a - q/b` maximises `E[ln(1 + f X)]`. Inputs are illustrative.

use crate::common::{check_tol, fmt_fixed2};
use crate::model::{sample, Bar, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f16",
    slug: "kelly-criterion-log-growth",
    hud: "KELLY CRITERION & LOG GROWTH (F16)",
    select_label: "Betting Edge Preset",
    params: [
        ParamDef {
            key: "win_prob_pct",
            label: "Win Probability (%)",
            lo: 5.0,
            hi: 95.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "gain_pct",
            label: "Gain on a Win (%)",
            lo: 10.0,
            hi: 300.0,
            step: 5.0,
            int: false,
        },
        ParamDef {
            key: "loss_pct",
            label: "Loss on a Loss (%)",
            lo: 10.0,
            hi: 100.0,
            step: 5.0,
            int: false,
        },
        ParamDef {
            key: "kelly_mult",
            label: "Bet Size (x Kelly)",
            lo: 0.0,
            hi: 3.0,
            step: 0.05,
            int: false,
        },
    ],
    regimes: [
        ("Even-money 55% edge, full Kelly", [55.0, 100.0, 100.0, 1.0]),
        ("Half Kelly", [55.0, 100.0, 100.0, 0.5]),
        ("Overbet at 2.5x Kelly", [55.0, 100.0, 100.0, 2.5]),
        ("Long shot, 30% at 3-to-1", [30.0, 300.0, 100.0, 1.0]),
        ("No edge", [45.0, 100.0, 100.0, 1.0]),
    ],
    falsify: [100.0, 100.0, 0.0, 5.0],
    solve,
    settle: |_| {},
    panels,
};

/// One repeated bet: win probability, gain and loss per unit staked.
#[derive(Clone, Copy)]
pub struct Bet {
    pub p: f64,
    pub b: f64,
    pub a: f64,
}

impl Bet {
    pub fn new(params: &Params) -> Self {
        Self {
            p: params[0] / 100.0,
            b: params[1] / 100.0,
            a: params[2] / 100.0,
        }
    }

    /// Growth-optimal fraction; zero when there is no edge.
    pub fn kelly(self) -> f64 {
        (self.p / self.a - (1.0 - self.p) / self.b).max(0.0)
    }

    /// Expected log growth per bet at fraction `f`.
    pub fn growth(self, f: f64) -> f64 {
        if f * self.a >= 1.0 {
            return f64::NEG_INFINITY;
        }
        self.p * (f * self.b).ln_1p() + (1.0 - self.p) * (-f * self.a).ln_1p()
    }

    fn slope(self, f: f64) -> f64 {
        self.p * self.b / (1.0 + f * self.b) - (1.0 - self.p) * self.a / (1.0 - f * self.a)
    }

    /// Fraction above `f*` where growth falls back to zero (bisection); zero without an edge.
    pub fn break_even(self) -> f64 {
        let (mut lo, mut hi) = (self.kelly(), 1.0 / self.a);
        if lo <= 0.0 {
            return 0.0;
        }
        for _ in 0..100 {
            let mid = 0.5 * (lo + hi);
            if self.growth(mid) > 0.0 {
                lo = mid;
            } else {
                hi = mid;
            }
        }
        hi
    }
}

/// Chance of ever falling to half the bankroll at `mult` times Kelly (continuous-time limit).
pub fn halving_probability(mult: f64) -> f64 {
    if mult <= 0.0 {
        0.0
    } else if mult >= 2.0 {
        1.0
    } else {
        0.5_f64.powf(2.0 / mult - 1.0)
    }
}

fn pct(x: f64) -> String {
    if x.is_finite() {
        format!("{}%", fmt_fixed2(x * 100.0))
    } else {
        "-inf".into()
    }
}

fn doubling(growth: f64) -> String {
    if growth > 1e-9 {
        format!(
            "doubles in ~{} bets",
            (std::f64::consts::LN_2 / growth).ceil() as i64
        )
    } else {
        "never doubles".into()
    }
}

fn peak_holds(bet: Bet, f: f64) -> bool {
    let best = bet.growth(f);
    (0..=200).all(|i| bet.growth(f64::from(i) / 200.0 / bet.a) <= best + 1e-12)
}

fn solve(params: &Params) -> Verdict {
    let bet = Bet::new(params);
    let f = bet.kelly();
    let slope = bet.slope(f);
    let stationary = slope <= 1e-9 && (f <= 0.0 || slope >= -1e-9);
    check_tol(stationary, "f* not stationary")?;
    check_tol(peak_holds(bet, f), "f* does not maximise growth")?;
    let zero = bet.break_even();
    check_tol(
        bet.growth(zero * 1.001 + 1e-6) < 0.0,
        "overbetting still grows",
    )?;
    let inv = if f > 0.0 {
        format!(
            "OK: f*={} grows most | above {} growth is negative",
            pct(f),
            pct(zero)
        )
    } else {
        "OK: no edge, so f*=0 and any bet shrinks the bankroll".into()
    };
    let stake = f * params[3];
    let growth = bet.growth(stake);
    let risk = if f > 0.0 {
        halving_probability(params[3])
    } else {
        0.0
    };
    let met = format!(
        "Bet={} | growth={}/bet | {} | P(ever halve)~{}",
        pct(stake),
        pct(growth),
        doubling(growth),
        pct(risk)
    );
    Ok((inv, met))
}

fn sign_ink(growth: f64) -> Ink {
    if growth >= 0.0 {
        Ink::Green
    } else {
        Ink::Coral
    }
}

fn growth_bars(bet: Bet, f: f64, mult: f64) -> Vec<Bar> {
    [0.25, 0.5, 1.0, 1.5, 2.0, 2.5, mult]
        .iter()
        .enumerate()
        .map(|(i, m)| {
            let y = bet.growth(f * m);
            let ink = if i == 6 { Ink::Accent } else { sign_ink(y) };
            let x0 = i as f64 + 0.2;
            Bar {
                ink,
                x0,
                x1: x0 + 0.6,
                y,
            }
        })
        .collect()
}

fn zero_rule(hi: f64) -> Line {
    Line {
        ink: Ink::Muted,
        width: 1.0,
        pts: vec![(0.0, 0.0), (hi, 0.0)],
    }
}

fn panels(params: &Params, cursor: f64) -> [Panel; 2] {
    let bet = Bet::new(params);
    let f = bet.kelly();
    let stake = f * params[3];
    let edge_x = 0.98 / bet.a;
    let x_hi = if f > 0.0 {
        (bet.break_even() * 1.3).max(stake).max(0.02).min(edge_x)
    } else {
        0.5 / bet.a
    };
    let best = bet.growth(f).max(0.002);
    let y = (-best, best * 1.25);
    let growth = move |x: f64| bet.growth(x).max(-best * 9.0);
    let dot = x_hi * cursor;
    [
        Panel {
            title: format!(
                "LOG GROWTH PER BET | fraction staked 0..{} | peak {}",
                pct(x_hi),
                pct(f)
            ),
            legend: "Green: Kelly f* | Amber: your bet | Blue: growth falls below zero",
            x: (0.0, x_hi),
            y,
            marks: vec![
                (Ink::Text, dot, growth(dot)),
                (Ink::Blue, bet.break_even(), 0.0),
                (Ink::Green, f, growth(f)),
                (Ink::Accent, stake, growth(stake)),
            ],
            lines: vec![zero_rule(x_hi), sample(Ink::Accent, 2.4, 0.0, x_hi, growth)],
            bars: Vec::new(),
        },
        Panel {
            title: format!(
                "GROWTH BY BET SIZE | yours is {}x Kelly",
                fmt_fixed2(params[3])
            ),
            legend: "0.25x, 0.5x, 1x, 1.5x, 2x, 2.5x Kelly, then yours in amber",
            x: (0.0, 7.0),
            y,
            marks: Vec::new(),
            lines: vec![zero_rule(7.0)],
            bars: growth_bars(bet, f, params[3]),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn even_money_coin_matches_the_textbook() {
        let bet = Bet::new(&MODEL.regimes[0].1);
        assert!((bet.kelly() - 0.10).abs() < 1e-12);
        // ln 2 + p ln p + q ln q
        let want = 2.0_f64.ln() + 0.55 * 0.55_f64.ln() + 0.45 * 0.45_f64.ln();
        assert!((bet.growth(0.10) - want).abs() < 1e-12);
        let zero = bet.break_even();
        assert!(
            (0.19..0.20).contains(&zero),
            "break-even sits just under 2f*"
        );
        assert_eq!(bet.growth(1.0), f64::NEG_INFINITY);
    }

    #[test]
    fn fractional_kelly_risk_and_labels() {
        assert_eq!(halving_probability(0.0), 0.0);
        assert!((halving_probability(1.0) - 0.5).abs() < 1e-12);
        assert!((halving_probability(0.5) - 0.125).abs() < 1e-12);
        assert_eq!(halving_probability(2.0), 1.0);
        assert_eq!(pct(f64::NEG_INFINITY), "-inf");
        assert_eq!(doubling(0.0), "never doubles");
        assert!(doubling(0.005).contains("139 bets"));
        assert!(!peak_holds(Bet::new(&MODEL.regimes[0].1), 0.2));
        let (inv, met) = solve(&MODEL.regimes[4].1).expect("no edge still holds");
        assert!(inv.contains("no edge") && met.contains("P(ever halve)~0.00%"));
        assert_eq!(sign_ink(-1.0), Ink::Coral);
    }
}

#[cfg(test)]
mod kelly_pins_690 {
    use super::*;

    #[test]
    fn asymmetric_payoff_kelly_and_zero_floor() {
        // p/a - (1-p)/b = 0.5/0.5 - 0.5/2.0 = 1.0 - 0.25
        let winner = Bet {
            p: 0.5,
            b: 2.0,
            a: 0.5,
        };
        assert!((winner.kelly() - 0.75).abs() < 1e-12);
        // p/a - (1-p)/b = 0.15 - 1.4 = -1.25, floored to exactly 0
        let loser = Bet {
            p: 0.3,
            b: 0.5,
            a: 2.0,
        };
        assert_eq!(loser.kelly(), 0.0);
    }

    #[test]
    fn halving_probability_either_side_of_the_two_times_clamp() {
        // 0.5^(2/0.8 - 1) = 0.5^1.5 = 2^-1.5
        assert!((halving_probability(0.8) - 0.353_553_39).abs() < 1e-6);
        // 0.5^(2/1.95 - 1) = 0.5^0.025641
        assert!((halving_probability(1.95) - 0.982_384).abs() < 1e-6);
        // 2.05 is at or past the 2.0 clamp
        assert_eq!(halving_probability(2.05), 1.0);
    }
}

#[cfg(test)]
mod doubling_floor_pins_800 {
    use super::*;

    #[test]
    fn doubling_floor_one_step_either_side() {
        // floor 1e-9: 0.95e-9 is 5% below it, 1.05e-9 is 5% above it
        assert_eq!(doubling(0.95e-9), "never doubles");
        // exactly at the floor: strict greater-than gives never doubles
        assert_eq!(doubling(1e-9), "never doubles");
        // ceil(LN_2 / 1.05e-9) = ceil(660140171.96) = 660140172
        assert_eq!(doubling(1.05e-9), "doubles in ~660140172 bets");
    }
}

#[cfg(test)]
mod param_edges {
    use super::*;

    #[test]
    fn win_prob_bounds_are_5_and_95() {
        let p = &MODEL.params[0];
        assert!(p.valid(5.0));
        assert!(!p.valid(4.0));
        assert!(p.valid(94.0));
        assert!(p.valid(95.0));
        assert!(!p.valid(96.0));
    }

    #[test]
    fn gain_bounds_are_10_and_300() {
        let p = &MODEL.params[1];
        assert!(p.valid(10.0));
        assert!(!p.valid(5.0));
        assert!(p.valid(295.0));
        assert!(p.valid(300.0));
        assert!(!p.valid(305.0));
    }

    #[test]
    fn loss_bounds_are_10_and_100() {
        let p = &MODEL.params[2];
        assert!(p.valid(10.0));
        assert!(!p.valid(5.0));
        assert!(p.valid(95.0));
        assert!(p.valid(100.0));
        assert!(!p.valid(105.0));
    }

    #[test]
    fn kelly_mult_bounds_are_0_and_3() {
        let p = &MODEL.params[3];
        assert!(p.valid(0.0));
        assert!(!p.valid(-0.05));
        assert!(p.valid(0.5));
        assert!(p.valid(2.95));
        assert!(p.valid(3.0));
        assert!(!p.valid(3.05));
    }
}
