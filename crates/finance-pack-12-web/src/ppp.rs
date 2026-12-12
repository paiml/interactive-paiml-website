//! F19: Real Exchange Rates & Purchasing Power Parity (`purchasing-power-parity-fx`).
//! The real rate `q = e P* / P` compares prices in two countries. Its log drifts back to zero at
//! a set half-life, with optional shocks. Every series is synthetic, not market data.

use crate::common::{check_tol, fmt_fixed2, fmt_fixed4};
use crate::model::{upright, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f19",
    slug: "purchasing-power-parity-fx",
    hud: "PURCHASING POWER PARITY (F19)",
    select_label: "Exchange Rate Preset",
    params: [
        ParamDef {
            key: "gap_pct",
            label: "Starting Gap from PPP (%)",
            lo: -50.0,
            hi: 50.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "half_life_yr",
            label: "Half-Life of the Log Gap (yr)",
            lo: 0.5,
            hi: 10.0,
            step: 0.25,
            int: false,
        },
        ParamDef {
            key: "infl_diff_pct",
            label: "Home Minus Foreign Inflation (%)",
            lo: -5.0,
            hi: 5.0,
            step: 0.25,
            int: false,
        },
        ParamDef {
            key: "shock_pct",
            label: "Quarterly Shocks (%)",
            lo: 0.0,
            hi: 5.0,
            step: 0.25,
            int: false,
        },
    ],
    regimes: [
        ("25% gap, slow return", [25.0, 4.0, 1.0, 2.0]),
        ("No shocks, exact half-life", [25.0, 3.0, 1.0, 0.0]),
        ("High home inflation", [-20.0, 2.0, 4.0, 2.0]),
        ("Foreign goods cheap, fast return", [-30.0, 1.0, 0.0, 1.0]),
        ("No gap, shocks only", [0.0, 4.0, 1.0, 4.0]),
    ],
    falsify: [25.0, 0.0, 1.0, 2.0],
    solve,
    settle: |_| {},
    panels,
};

const YEARS: f64 = 30.0;
const QUARTERS: usize = 120;
/// Yearly inflation abroad.
const FOREIGN_INFLATION: f64 = 0.02;

/// Quarterly exchange rate (home money per unit of foreign money) and the two price levels.
pub struct Series {
    pub rate: Vec<f64>,
    pub home: Vec<f64>,
    pub foreign: Vec<f64>,
}

/// Real exchange rate `q = e P* / P`; one means the same basket costs the same in both places.
pub fn real_rate(e: f64, foreign: f64, home: f64) -> f64 {
    e * foreign / home
}

/// Share of a log gap that is left one quarter later.
pub fn quarterly_rho(half_life_yr: f64) -> f64 {
    0.5_f64.powf(0.25 / half_life_yr)
}

/// Half-life in years for a quarterly persistence; `None` when the gap does not fade smoothly.
pub fn half_life(rho: f64) -> Option<f64> {
    (rho > 0.0 && rho < 1.0).then(|| -0.25 * std::f64::consts::LN_2 / rho.ln())
}

/// Fixed pseudo-random shocks in about `[-1, 1]` with zero mean.
fn unit_shocks() -> Vec<f64> {
    let mut s = 1973_u32;
    let raw: Vec<f64> = (0..QUARTERS)
        .map(|_| {
            s ^= s << 13;
            s ^= s >> 17;
            s ^= s << 5;
            2.0 * f64::from(s) / f64::from(u32::MAX) - 1.0
        })
        .collect();
    let mean = raw.iter().sum::<f64>() / QUARTERS as f64;
    raw.iter().map(|x| x - mean).collect()
}

pub fn simulate(p: &Params) -> Series {
    let home_growth = 1.0 + FOREIGN_INFLATION + p[2] / 100.0;
    let rho = quarterly_rho(p[1]);
    let mut gap = (p[0] / 100.0).ln_1p();
    let mut out = Series {
        rate: Vec::new(),
        home: Vec::new(),
        foreign: Vec::new(),
    };
    let shocks = unit_shocks();
    for q in 0..=QUARTERS {
        let t = q as f64 / 4.0;
        let (home, foreign) = (home_growth.powf(t), (1.0 + FOREIGN_INFLATION).powf(t));
        out.rate.push(gap.exp() * home / foreign);
        out.home.push(home);
        out.foreign.push(foreign);
        gap = rho * gap + p[3] / 100.0 * shocks.get(q).copied().unwrap_or(0.0);
    }
    out
}

/// Log deviation from PPP each quarter, read back from the three observed series.
pub fn log_gaps(s: &Series) -> Vec<f64> {
    (0..s.rate.len())
        .map(|i| real_rate(s.rate[i], s.foreign[i], s.home[i]).ln())
        .collect()
}

/// Least-squares persistence of `gap[t+1] = rho gap[t]`; `None` when there is no gap to fit.
pub fn estimate_rho(gaps: &[f64]) -> Option<f64> {
    let xx: f64 = gaps[..gaps.len() - 1].iter().map(|x| x * x).sum();
    let xy: f64 = gaps.windows(2).map(|w| w[0] * w[1]).sum();
    (xx > 1e-18).then(|| xy / xx)
}

fn last(v: &[f64]) -> f64 {
    v[v.len() - 1]
}

/// The rate moved by the change in the real gap plus the difference in inflation.
fn identity_holds(s: &Series, gaps: &[f64]) -> bool {
    let moved = (last(&s.rate) / s.rate[0]).ln();
    let prices = (last(&s.home) / last(&s.foreign)).ln();
    (moved - (last(gaps) - gaps[0]) - prices).abs() <= 1e-9
}

/// Smallest starting gap (%) worth fitting, and the smallest a four-decimal spec can hold.
const MIN_GAP_PCT: f64 = 1e-4;

/// There is something to fit: shocks, or a starting gap above rounding noise.
fn can_fit(p: &Params) -> bool {
    p[3] > 0.0 || p[0].abs() >= MIN_GAP_PCT
}

/// With no shocks and a gap to fit, the estimate must return the half-life that built the series.
/// Says whether that check ran; `None` when it ran and failed.
fn estimate_check(p: &Params, est: Option<f64>) -> Option<&'static str> {
    if p[3] > 0.0 {
        return Some("not checked: shocks on");
    }
    if !can_fit(p) {
        return Some("not checked: no gap");
    }
    est.filter(|years| (years - p[1]).abs() <= 1e-6 * p[1])
        .map(|_| "checked")
}

fn years_text(est: Option<f64>) -> String {
    est.map_or("none".into(), |y| format!("{} yr", fmt_fixed2(y)))
}

fn pct(log_gap: f64) -> f64 {
    log_gap.exp_m1() * 100.0
}

fn solve(p: &Params) -> Verdict {
    let s = simulate(p);
    let gaps = log_gaps(&s);
    check_tol(
        identity_holds(&s, &gaps),
        "rate does not match q and prices",
    )?;
    let rho = estimate_rho(&gaps).filter(|_| can_fit(p));
    let est = rho.and_then(half_life);
    let check = estimate_check(p, est).ok_or("half-life estimate is off")?;
    let inv = format!(
        "OK: q = e x P*/P | gap from PPP {}% at start, {}% after {} years",
        fmt_fixed2(pct(gaps[0])),
        fmt_fixed2(pct(last(&gaps))),
        YEARS as i64
    );
    let met = format!(
        "Half-life set={} fitted={} ({check}) | rho={} | final rate={}",
        years_text(Some(p[1])),
        years_text(est),
        rho.map_or("none".into(), fmt_fixed4),
        fmt_fixed4(last(&s.rate))
    );
    Ok((inv, met))
}

fn quarter_line(ink: Ink, width: f64, ys: impl Iterator<Item = f64>) -> Line {
    let pts = ys.enumerate().map(|(q, y)| (q as f64 / 4.0, y)).collect();
    Line { ink, width, pts }
}

/// Range of every line, padded so no curve touches the frame.
fn padded_range(lines: &[Line], floor: f64) -> (f64, f64) {
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for (_, y) in lines.iter().flat_map(|l| &l.pts) {
        lo = lo.min(*y);
        hi = hi.max(*y);
    }
    let pad = 0.08 * (hi - lo).max(floor);
    (lo - pad, hi + pad)
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let s = simulate(p);
    let gaps = log_gaps(&s);
    let rho = quarterly_rho(p[1]);
    let fair = (0..=QUARTERS).map(|i| s.home[i] / s.foreign[i]);
    let smooth = move |q: f64| pct(gaps[0] * rho.powf(q));
    let mut rates = vec![
        quarter_line(Ink::Green, 4.4, fair),
        quarter_line(Ink::Accent, 2.0, s.rate.iter().copied()),
    ];
    let real = log_gaps(&s);
    let mut fades = vec![
        quarter_line(Ink::Muted, 1.0, real.iter().map(|_| 0.0)),
        quarter_line(Ink::Blue, 4.4, (0..=QUARTERS).map(|q| smooth(q as f64))),
        quarter_line(Ink::Coral, 2.0, real.iter().map(|g| pct(*g))),
    ];
    let half = (Ink::Blue, p[1], smooth(4.0 * p[1]));
    let year = cursor * YEARS;
    let (rates_y, fades_y) = (padded_range(&rates, 0.2), padded_range(&fades, 2.0));
    rates.insert(0, upright(Ink::Text, 0.8, year, rates_y));
    fades.insert(1, upright(Ink::Text, 0.8, year, fades_y));
    [
        Panel {
            title: format!(
                "EXCHANGE RATE over {} years | home money per unit of foreign money",
                YEARS as i64
            ),
            legend: "Amber: the rate | Green: the PPP rate, home / foreign prices (synthetic)",
            x: (0.0, YEARS),
            y: rates_y,
            marks: Vec::new(),
            lines: rates,
            bars: Vec::new(),
        },
        Panel {
            title: format!(
                "GAP FROM PPP (%) | starts at {}% | half-life of the log gap {} yr",
                fmt_fixed2(p[0]),
                fmt_fixed2(p[1])
            ),
            legend: "Coral: gap with your shocks | Blue: gap without them, square at one half-life",
            x: (0.0, YEARS),
            y: fades_y,
            marks: vec![half],
            lines: fades,
            bars: Vec::new(),
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn real_rate_matches_by_hand() {
        // 1.20 home per foreign, a basket at 110 abroad and 120 at home: q = 1.1.
        assert!((real_rate(1.2, 110.0, 120.0) - 1.1).abs() < 1e-12);
        // Parity: the rate equals the price ratio.
        assert!((real_rate(120.0 / 110.0, 110.0, 120.0) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn half_of_the_gap_is_left_after_one_half_life() {
        for years in [0.5, 1.0, 4.0, 10.0] {
            let quarters = (4.0 * years) as usize;
            let gaps = log_gaps(&simulate(&[30.0, years, 2.0, 0.0]));
            assert!((gaps[quarters] - 0.5 * gaps[0]).abs() < 1e-12, "{years}");
            let back = half_life(quarterly_rho(years)).expect("fades");
            assert!((back - years).abs() < 1e-12);
        }
        assert_eq!(half_life(1.0), None);
        assert_eq!(half_life(-0.2), None);
    }

    #[test]
    fn the_estimate_recovers_the_half_life_from_the_three_series() {
        for gap in [-50.0, -1.0, 7.0, 50.0] {
            for years in [0.5, 3.0, 10.0] {
                let gaps = log_gaps(&simulate(&[gap, years, -3.0, 0.0]));
                let est = estimate_rho(&gaps).and_then(half_life).expect("fits");
                assert!((est - years).abs() < 1e-9 * years, "{gap}/{years}: {est}");
            }
        }
        // Hand-worked fit: (1*0.5 + 0.5*0.4) / (1 + 0.25) = 0.56.
        assert!((estimate_rho(&[1.0, 0.5, 0.4]).unwrap() - 0.56).abs() < 1e-12);
        assert_eq!(estimate_rho(&[0.0, 0.0]), None);
    }

    #[test]
    fn shocks_have_zero_mean_and_wrong_answers_are_caught() {
        let shocks = unit_shocks();
        assert!(shocks.iter().sum::<f64>().abs() < 1e-9);
        assert!(shocks.iter().any(|x| x.abs() > 0.5));
        let p = MODEL.regimes[1].1;
        assert_eq!(estimate_check(&p, Some(3.0)), Some("checked"));
        assert_eq!(estimate_check(&p, Some(3.1)), None);
        assert_eq!(estimate_check(&p, None), None);
        let (_, met) = solve(&MODEL.regimes[0].1).expect("shocks");
        assert!(met.contains("(not checked: shocks on)"), "{met}");
        let mut s = simulate(&p);
        let gaps = log_gaps(&s);
        assert!(identity_holds(&s, &gaps));
        s.rate[0] *= 1.01;
        assert!(!identity_holds(&s, &gaps));
    }

    #[test]
    fn a_tiny_gap_counts_as_no_gap_and_the_smallest_real_one_is_checked() {
        for half_life in [0.5, 3.0, 10.0] {
            for infl in [-5.0, 0.0, 5.0] {
                for gap in [0.0, 1e-15, 1e-9, 5e-8, 1e-7, 1e-5, 0.000_099] {
                    for gap in [gap, -gap] {
                        let (_, met) = solve(&[gap, half_life, infl, 0.0]).expect("in range");
                        assert!(met.contains("fitted=none (not checked: no gap)"), "{met}");
                    }
                }
                for gap in [MIN_GAP_PCT, -MIN_GAP_PCT] {
                    let (_, met) = solve(&[gap, half_life, infl, 0.0]).expect("in range");
                    assert!(met.contains("(checked)"), "{met}");
                }
            }
        }
    }

    #[test]
    fn a_25_percent_gap_is_11_8_percent_after_one_half_life() {
        let gaps = log_gaps(&simulate(&[25.0, 4.0, 1.0, 0.0]));
        assert!((pct(gaps[16]) - 11.8034).abs() < 1e-4);
    }
}

#[cfg(test)]
mod padded_range_pins {
    use super::*;

    fn line_through(ys: &[f64]) -> Line {
        let pts = ys
            .iter()
            .enumerate()
            .map(|(i, y)| (i as f64 / 4.0, *y))
            .collect();
        Line {
            ink: Ink::Blue,
            width: 1.0,
            pts,
        }
    }

    fn assert_pair(got: (f64, f64), want: (f64, f64)) {
        assert!((got.0 - want.0).abs() < 1e-9, "{got:?} vs {want:?}");
        assert!((got.1 - want.1).abs() < 1e-9, "{got:?} vs {want:?}");
    }

    #[test]
    fn pad_is_eight_percent_of_the_larger_of_span_and_floor() {
        // Span 2.0 beats floor 0.2: pad 0.16.
        assert_pair(
            padded_range(&[line_through(&[1.0, 3.0])], 0.2),
            (0.84, 3.16),
        );
        // Span 0.1 loses to floor 0.5: pad 0.04.
        assert_pair(
            padded_range(&[line_through(&[1.0, 1.1])], 0.5),
            (0.96, 1.14),
        );
        // Span 6.0 beats floor 0.2 across zero: pad 0.48.
        assert_pair(
            padded_range(&[line_through(&[-2.0, 4.0])], 0.2),
            (-2.48, 4.48),
        );
    }

    #[test]
    fn range_spans_every_line_not_just_the_first() {
        let lines = [line_through(&[0.5, 1.5]), line_through(&[-3.0, 2.0])];
        // Lo -3.0, hi 2.0: span 5.0, pad 0.4.
        assert_pair(padded_range(&lines, 0.2), (-3.4, 2.4));
    }
}
