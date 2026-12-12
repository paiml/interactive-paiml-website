//! F26: Cagan money demand and the seigniorage Laffer curve (`hyperinflation-cagan-money-demand`).
//! People hold less money as inflation rises, `m = k exp(-alpha pi)`, so revenue from printing it,
//! `S = pi m`, peaks at `pi* = 1 / alpha`. A smaller deficit can be funded at two inflation rates,
//! a larger one at none. Inflation is a continuous monthly rate and every input is illustrative.

use crate::common::{bisect, check_tol, fmt_fixed2};
use crate::model::{padded, sample, Ink, Mark, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f26",
    slug: "hyperinflation-cagan-money-demand",
    hud: "MONEY PRINTING & HYPERINFLATION (F26)",
    select_label: "Money Printing Preset",
    params: [
        ParamDef {
            key: "alpha",
            label: "Flight from Money (alpha)",
            lo: 1.0,
            hi: 10.0,
            step: 0.25,
            int: false,
        },
        ParamDef {
            key: "inflation_pct",
            label: "Inflation (% a month)",
            lo: 0.0,
            hi: 150.0,
            step: 1.0,
            int: false,
        },
        ParamDef {
            key: "money_pct",
            label: "Money Held at 0% (% of output)",
            lo: 20.0,
            hi: 200.0,
            step: 5.0,
            int: false,
        },
        ParamDef {
            key: "deficit_pct",
            label: "Deficit to Fund (% of output)",
            lo: 0.5,
            hi: 15.0,
            step: 0.25,
            int: false,
        },
    ],
    regimes: [
        ("Two ways to fund a deficit", [5.0, 10.0, 100.0, 5.0]),
        ("At the revenue peak", [5.0, 20.0, 100.0, 7.0]),
        ("Past the peak, more yields less", [5.0, 45.0, 100.0, 5.0]),
        ("A deficit nothing can fund", [5.0, 40.0, 100.0, 10.0]),
        ("People drop money fast", [10.0, 10.0, 100.0, 3.0]),
    ],
    falsify: [0.0, 10.0, 100.0, 5.0],
    solve,
    settle: |_| {},
    panels,
};

/// Money demand: sensitivity to inflation and holdings at zero inflation.
#[derive(Clone, Copy)]
pub struct Demand {
    pub alpha: f64,
    pub k: f64,
}

impl Demand {
    pub fn new(p: &Params) -> Self {
        Self {
            alpha: p[0],
            k: p[2],
        }
    }

    /// Real money held at inflation `x`.
    pub fn held(self, x: f64) -> f64 {
        self.k * (-self.alpha * x).exp()
    }

    /// Revenue from printing money at inflation `x`.
    pub fn revenue(self, x: f64) -> f64 {
        x * self.held(x)
    }

    /// Inflation with the most revenue.
    pub fn peak(self) -> f64 {
        1.0 / self.alpha
    }

    /// The peak found by ternary search on revenue alone.
    fn searched(self) -> f64 {
        let (mut lo, mut hi) = (0.0, 8.0 * self.peak());
        for _ in 0..120 {
            let third = (hi - lo) / 3.0;
            if self.revenue(lo + third) < self.revenue(hi - third) {
                lo += third;
            } else {
                hi -= third;
            }
        }
        0.5 * (lo + hi)
    }

    /// No other rate up to eight times `peak` raises as much.
    fn unique_peak(self, peak: f64) -> bool {
        let best = self.revenue(peak);
        (0..=400)
            .filter(|i| *i != 50)
            .all(|i| self.revenue(peak * f64::from(i) / 50.0) < best)
    }

    /// The low and high inflation rates that raise `deficit`; none above the peak revenue.
    pub fn funding(self, deficit: f64) -> Option<(f64, f64)> {
        let peak = self.peak();
        if deficit > self.revenue(peak) {
            return None;
        }
        let mut far = 2.0 * peak;
        while self.revenue(far) > deficit {
            far *= 2.0;
        }
        Some((
            bisect(0.0, peak, |x| self.revenue(x) < deficit),
            bisect(peak, far, |x| self.revenue(x) > deficit),
        ))
    }
}

fn pct(x: f64) -> String {
    format!("{}%", fmt_fixed2(x))
}

fn solve(p: &Params) -> Verdict {
    let demand = Demand::new(p);
    let (peak, deficit) = (demand.peak(), p[3]);
    check_tol(
        (demand.searched() - peak).abs() <= 1e-6 * peak,
        "revenue does not peak at 1/alpha",
    )?;
    check_tol(demand.unique_peak(peak), "revenue peak is not unique")?;
    let roots = demand.funding(deficit);
    let funded = roots.is_none_or(|(a, b)| {
        a <= peak
            && peak <= b
            && [a, b]
                .iter()
                .all(|x| (demand.revenue(*x) - deficit).abs() <= 1e-9)
    });
    check_tol(funded, "inflation does not fund the deficit")?;
    let need = roots.map_or_else(
        || format!("nothing funds {}", pct(deficit)),
        |(a, b)| {
            format!(
                "{} deficit needs {} or {}",
                pct(deficit),
                pct(a * 100.0),
                pct(b * 100.0)
            )
        },
    );
    let inv = format!(
        "OK: revenue peaks at 1/alpha={} a month | {need}",
        pct(peak * 100.0)
    );
    let x = p[1] / 100.0;
    let met = format!(
        "At {} a month: revenue {} of output, money held {} | best revenue {}",
        pct(p[1]),
        pct(demand.revenue(x)),
        pct(demand.held(x)),
        pct(demand.revenue(peak))
    );
    Ok((inv, met))
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let demand = Demand::new(p);
    let (x, deficit, peak) = (p[1] / 100.0, p[3], demand.peak());
    let best = demand.revenue(peak);
    let x_hi = (4.0 * peak).max(x * 1.05);
    let dot = cursor * x_hi;
    let mut lines = vec![sample(Ink::Accent, 2.4, 0.0, x_hi, |v| demand.revenue(v))];
    // A deficit far above the peak would flatten the curve, so it leaves the chart instead.
    let shown = deficit <= best * 1.6;
    if shown {
        lines.push(sample(Ink::Coral, 1.6, 0.0, x_hi, |_| deficit));
    }
    let mut marks = vec![Mark::dot(dot, demand.revenue(dot))];
    let roots = demand.funding(deficit);
    marks.extend(
        roots
            .into_iter()
            .flat_map(|(a, b)| [a, b])
            .filter(|v| *v <= x_hi)
            .map(|v| Mark::spot(Ink::Blue, v, deficit)),
    );
    marks.push(Mark::pip(Ink::Green, peak, best));
    marks.push(Mark::ring(x, demand.revenue(x)));
    let note = if shown { "" } else { " | deficit off the top" };
    [
        Panel {
            title: format!(
                "REVENUE FROM PRINTING vs INFLATION 0..{} a month | peak {}{note}",
                pct(x_hi * 100.0),
                pct(best)
            ),
            legend: "Amber: revenue | Coral: deficit | Blue: rates that fund it | Green: peak | Ring: yours",
            x: (0.0, x_hi),
            y: padded(if shown { best.max(deficit) } else { best }),
            lines,
            marks,
        },
        Panel {
            title: "REAL MONEY PEOPLE HOLD vs INFLATION (same scale)".into(),
            legend: "Blue: money held, falling as prices run | Green: at the peak | Amber ring: yours",
            x: (0.0, x_hi),
            y: padded(demand.k),
            lines: vec![sample(Ink::Blue, 2.4, 0.0, x_hi, |v| demand.held(v))],
            marks: vec![
                Mark::dot(dot, demand.held(dot)),
                Mark::spot(Ink::Green, peak, demand.held(peak)),
                Mark::ring(x, demand.held(x)),
            ],
        },
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn revenue_peaks_once_at_one_over_alpha() {
        for alpha in [1.0, 2.5, 5.0, 10.0] {
            let d = Demand { alpha, k: 100.0 };
            assert!((d.searched() * alpha - 1.0).abs() < 1e-6);
            assert!(d.unique_peak(1.0 / alpha));
            assert!(!d.unique_peak(1.1 / alpha));
            // S* = k / (alpha e)
            let want = 100.0 / (alpha * std::f64::consts::E);
            assert!((d.revenue(d.peak()) - want).abs() < 1e-12 * want);
        }
    }

    #[test]
    fn a_small_deficit_has_two_rates_and_a_large_one_none() {
        // x exp(-5x) = ln(2)/10 * 2^(-1/2) at x = ln(2)/10.
        let d = Demand { alpha: 5.0, k: 1.0 };
        let x = std::f64::consts::LN_2 / 10.0;
        let (low, high) = d.funding(x * 0.5_f64.sqrt()).expect("fundable");
        assert!((low - x).abs() < 1e-12);
        assert!(high > d.peak() && (d.revenue(high) - d.revenue(low)).abs() < 1e-12);
        assert!(d.funding(0.08).is_none(), "peak revenue is 1/(5e) = 0.0736");
        assert!(solve(&MODEL.regimes[3].1)
            .expect("holds")
            .0
            .contains("nothing funds 10.00%"));
    }

    #[test]
    fn an_unfundable_deficit_leaves_the_chart() {
        let [far, _] = panels(&[10.0, 10.0, 20.0, 15.0], 0.5);
        assert_eq!(far.lines.len(), 1);
        assert!(far.title.ends_with("off the top"));
        let [near, _] = panels(&MODEL.regimes[0].1, 0.5);
        assert_eq!(near.lines.len(), 2);
        assert_eq!(near.marks.len(), 5, "dot, two rates, peak and yours");
    }
}

#[cfg(test)]
mod funding_deficit_versus_peak_pin {
    use super::*;

    #[test]
    fn deficit_funds_below_peak_revenue_and_not_above() {
        // Peak revenue = 100 * (1/5) * e^-1 = 20/e = 7.357589.
        let demand = Demand {
            alpha: 5.0,
            k: 100.0,
        };
        let peak_revenue = demand.revenue(demand.peak());
        assert!((peak_revenue - 7.357_589).abs() < 1e-6);
        // 7.0 is 4.86 percent below peak revenue.
        assert!(demand.funding(7.0).is_some());
        // 7.7 is 4.65 percent above peak revenue.
        assert!(demand.funding(7.7).is_none());
    }
}

#[cfg(test)]
mod table_edges {
    use super::*;

    #[test]
    fn alpha_range_is_one_to_ten() {
        let p = &MODEL.params[0];
        assert!(p.valid(1.0));
        assert!(!p.valid(0.75));
        assert!(p.valid(1.25));
        assert!(p.valid(9.75));
        assert!(p.valid(10.0));
        assert!(!p.valid(10.25));
    }

    #[test]
    fn inflation_range_is_zero_to_150() {
        let p = &MODEL.params[1];
        assert!(p.valid(0.0));
        assert!(!p.valid(-1.0));
        assert!(p.valid(0.5));
        assert!(p.valid(149.0));
        assert!(p.valid(150.0));
        assert!(!p.valid(151.0));
    }

    #[test]
    fn money_range_is_twenty_to_200() {
        let p = &MODEL.params[2];
        assert!(p.valid(20.0));
        assert!(!p.valid(15.0));
        assert!(p.valid(22.5));
        assert!(p.valid(195.0));
        assert!(p.valid(200.0));
        assert!(!p.valid(205.0));
    }

    #[test]
    fn deficit_range_is_half_to_fifteen() {
        let p = &MODEL.params[3];
        assert!(p.valid(0.5));
        assert!(!p.valid(0.25));
        assert!(p.valid(14.75));
        assert!(p.valid(15.0));
        assert!(!p.valid(15.25));
    }
}
