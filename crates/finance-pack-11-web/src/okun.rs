//! F27: Okun's law in output-gap form (`okuns-law-output-gap`), fitted by least squares to
//! recorded unemployment and an approximate output gap (not the published series):
//! `du = a - b * dgap`. The fit shows the method; its slope is not an empirical estimate.

use crate::common::{check_tol, fmt_fixed2};
use crate::data::{output_gap, unemployment};
use crate::model::{padded, rule, Ink, Line, ModelDef, Panel, ParamDef, Params, Verdict};

pub const MODEL: ModelDef = ModelDef {
    id: "f27",
    slug: "okuns-law-output-gap",
    hud: "OKUN'S LAW, APPROXIMATE GAP (F27)",
    select_label: "Sample Window Preset",
    params: [
        ParamDef {
            key: "from_year",
            label: "Fit From Year",
            lo: 1961.0,
            hi: 2014.0,
            step: 1.0,
            int: true,
        },
        ParamDef {
            key: "to_year",
            label: "Fit To Year",
            lo: 1971.0,
            hi: 2024.0,
            step: 1.0,
            int: true,
        },
        ParamDef {
            key: "gap_change_pct",
            label: "Your Output Gap Change (pts)",
            lo: -6.0,
            hi: 3.0,
            step: 0.25,
            int: false,
        },
        ParamDef {
            key: "u_start_pct",
            label: "Your Starting Unemployment (%)",
            lo: 3.0,
            hi: 12.0,
            step: 0.25,
            int: false,
        },
    ],
    regimes: [
        (
            "1961-2019, before the pandemic",
            [1961.0, 2019.0, -2.0, 4.0],
        ),
        ("1961-2024, with the pandemic", [1961.0, 2024.0, -2.0, 4.0]),
        ("1961-1984", [1961.0, 1984.0, -2.0, 4.0]),
        ("1985-2007", [1985.0, 2007.0, -2.0, 4.0]),
        ("Deep slump, what if", [1961.0, 2019.0, -5.0, 4.0]),
    ],
    falsify: [2010.0, 2015.0, -2.0, 4.0],
    solve,
    settle,
    panels,
};

/// Shortest window the fit accepts, in years.
const MIN_SPAN: f64 = 10.0;

fn settle(p: &mut Params) {
    p[1] = p[1].max(p[0] + MIN_SPAN);
}

/// One year: `(year, change in output gap, change in unemployment)`.
type Obs = (f64, f64, f64);

pub fn observations(from: f64, to: f64) -> Vec<Obs> {
    let (u, gap) = (unemployment(), output_gap());
    u.windows(2)
        .zip(gap.windows(2))
        .map(|(u, g)| (u[1].0, g[1].1 - g[0].1, u[1].1 - u[0].1))
        .filter(|o| o.0 >= from && o.0 <= to)
        .collect()
}

/// Least-squares fit of `du = a - b * dgap`.
#[derive(Clone, Copy)]
pub struct Fit {
    pub a: f64,
    pub b: f64,
    pub r2: f64,
}

impl Fit {
    pub fn new(obs: &[Obs]) -> Self {
        let n = obs.len() as f64;
        let mean = |f: fn(&Obs) -> f64| obs.iter().map(f).sum::<f64>() / n;
        let (mx, my) = (mean(|o| o.1), mean(|o| o.2));
        let mut s = [0.0; 3];
        for o in obs {
            let (dx, dy) = (o.1 - mx, o.2 - my);
            s[0] += dx * dx;
            s[1] += dx * dy;
            s[2] += dy * dy;
        }
        let b = -s[1] / s[0];
        Self {
            a: my + b * mx,
            b,
            r2: s[1] * s[1] / (s[0] * s[2]),
        }
    }

    /// Fitted change in unemployment for a change in the output gap.
    pub fn at(self, dgap: f64) -> f64 {
        self.a - self.b * dgap
    }

    /// Normal equations, and R^2 recomputed from the residuals.
    fn check(self, obs: &[Obs]) -> Result<(), String> {
        let my = obs.iter().map(|o| o.2).sum::<f64>() / obs.len() as f64;
        let (mut sum, mut dot, mut sse, mut sst) = (0.0, 0.0, 0.0, 0.0);
        for o in obs {
            let r = o.2 - self.at(o.1);
            sum += r;
            dot += r * o.1;
            sse += r * r;
            sst += (o.2 - my) * (o.2 - my);
        }
        check_tol(f64::abs(sum) <= 1e-9, "residuals do not sum to zero")?;
        check_tol(f64::abs(dot) <= 1e-9, "residuals lean on the output gap")?;
        check_tol(
            (self.r2 - (1.0 - sse / sst)).abs() <= 1e-9,
            "R2 disagrees with the residuals",
        )
    }
}

fn solve(p: &Params) -> Verdict {
    let [from, to, dgap, u0] = *p;
    check_tol(
        to - from >= MIN_SPAN,
        "fit window must span 10 years or more",
    )?;
    let obs = observations(from, to);
    let fit = Fit::new(&obs);
    fit.check(&obs)?;
    let inv = format!(
        "OK: least squares holds | illustrative fit du = {} - {} x dgap | R2 = {}",
        fmt_fixed2(fit.a),
        fmt_fixed2(fit.b),
        fmt_fixed2(fit.r2)
    );
    let met = format!(
        "{} years | gap change {} pts -> unemployment {}% to {}% | illustrative, approximate gap",
        obs.len(),
        fmt_fixed2(dgap),
        fmt_fixed2(u0),
        fmt_fixed2(u0 + fit.at(dgap))
    );
    Ok((inv, met))
}

fn scatter(obs: &[Obs], fit: Fit, dgap: f64, now: &Obs) -> Panel {
    let x = padded(obs.iter().map(|o| o.1).chain([dgap]));
    let line = [(x.0, fit.at(x.0)), (x.1, fit.at(x.1))];
    let y = padded(obs.iter().map(|o| o.2).chain(line.iter().map(|q| q.1)));
    let mut marks: Vec<_> = obs.iter().map(|o| (Ink::Muted, o.1, o.2, 2.0)).collect();
    marks.push((Ink::Green, dgap, fit.at(dgap), 5.0));
    marks.push((Ink::Accent, now.1, now.2, 3.0));
    Panel {
        title: format!(
            "UNEMPLOYMENT CHANGE (up) vs APPROXIMATE OUTPUT GAP CHANGE (across) | {}: {} vs {}",
            now.0 as i64,
            fmt_fixed2(now.2),
            fmt_fixed2(now.1)
        ),
        legend:
            "Gray: one year each | Blue: illustrative fit | Green: your what-if | Amber: year shown",
        x,
        y,
        lines: vec![Line {
            ink: Ink::Blue,
            width: 2.4,
            pts: line.to_vec(),
        }],
        bars: Vec::new(),
        marks,
    }
}

fn timeline(obs: &[Obs], fit: Fit, at: f64, x: (f64, f64)) -> Panel {
    let series =
        |f: &dyn Fn(&Obs) -> f64| -> Vec<(f64, f64)> { obs.iter().map(|o| (o.0, f(o))).collect() };
    let actual = series(&|o| o.2);
    let fitted = series(&|o| fit.at(o.1));
    let y = padded(actual.iter().chain(&fitted).map(|q| q.1));
    Panel {
        title: format!(
            "CHANGE IN UNEMPLOYMENT BY YEAR, {}-{} (pts)",
            x.0 as i64, x.1 as i64
        ),
        legend:
            "Coral: recorded | Blue: illustrative fit (approximate gap, not the published series)",
        x: (x.0 - 0.5, x.1 + 0.5),
        y,
        lines: vec![
            rule(Ink::Text, at, y),
            Line {
                ink: Ink::Blue,
                width: 2.0,
                pts: fitted,
            },
            Line {
                ink: Ink::Coral,
                width: 2.0,
                pts: actual,
            },
        ],
        bars: Vec::new(),
        marks: Vec::new(),
    }
}

fn panels(p: &Params, cursor: f64) -> [Panel; 2] {
    let obs = observations(p[0], p[1]);
    let fit = Fit::new(&obs);
    let at = p[0] + cursor * (p[1] - p[0]);
    let now = &obs[(at - p[0]).round() as usize];
    [
        scatter(&obs, fit, p[2], now),
        timeline(&obs, fit, at, (p[0], p[1])),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_line_is_recovered_and_a_wrong_fit_is_caught() {
        let obs: Vec<Obs> = [-2.0, -1.0, 0.0, 3.0]
            .iter()
            .map(|g| (2000.0, *g, 0.25 - 0.5 * g))
            .collect();
        let fit = Fit::new(&obs);
        assert!((fit.a - 0.25).abs() < 1e-12 && (fit.b - 0.5).abs() < 1e-12);
        assert!((fit.r2 - 1.0).abs() < 1e-12);
        assert!(Fit { a: 0.3, ..fit }.check(&obs).is_err());
        let tilted = Fit { b: 0.6, ..fit };
        assert!(
            tilted.check(&obs).is_err(),
            "the sum is zero, the slope is not"
        );
        assert!(Fit { r2: 0.9, ..fit }.check(&obs).is_err());
    }

    #[test]
    fn noisy_points_match_the_fit_by_hand() {
        // x = 0,1,2 and y = 1,0,-2: slope -1.5, intercept 7/6, R2 = 27/28.
        let obs = [(1.0, 0.0, 1.0), (2.0, 1.0, 0.0), (3.0, 2.0, -2.0)];
        let fit = Fit::new(&obs);
        assert!((fit.b - 1.5).abs() < 1e-12 && (fit.a - 7.0 / 6.0).abs() < 1e-12);
        assert!((fit.r2 - 27.0 / 28.0).abs() < 1e-12);
    }

    #[test]
    fn the_approximate_gap_is_labelled_on_every_readout() {
        let [top, bottom] = panels(&MODEL.regimes[0].1, 0.0);
        assert!(top.title.contains("APPROXIMATE OUTPUT GAP"));
        assert!(bottom.legend.contains("illustrative fit"));
        assert!(bottom.legend.contains("not the published series"));
        let (inv, met) = solve(&MODEL.regimes[0].1).expect("default holds");
        assert!(inv.contains("illustrative fit") && met.ends_with("approximate gap"));
    }

    /// Pins the arithmetic on the bundled file. The gap is approximate: these are not findings.
    #[test]
    fn bundled_file_fit_regression_check() {
        let obs = observations(1961.0, 2019.0);
        assert_eq!(obs.len(), 59);
        let (year, dgap, du) = obs[0];
        assert!(year == 1961.0 && (dgap + 1.30).abs() < 1e-9 && (du - 1.15).abs() < 1e-9);
        let fit = Fit::new(&obs);
        let got = [fit.a, fit.b, fit.r2];
        for (v, want) in got
            .into_iter()
            .zip([-0.018_313_657, 0.493_433_889, 0.753_115_335])
        {
            assert!((v - want).abs() < 1e-8, "{got:?}");
        }
    }

    /// Every slider window gives a readout that makes sense: no minus-minus and no negative rate.
    #[test]
    fn every_window_reads_sensibly_at_the_slider_ends() {
        for from in 1961..=2014 {
            for to in (from + 10)..=2024 {
                let fit = Fit::new(&observations(f64::from(from), f64::from(to)));
                assert!(fit.b > 0.0, "{from}-{to}");
                for dgap in [-6.0, 3.0] {
                    assert!(3.0 + fit.at(dgap) > 0.0, "{from}-{to}");
                }
            }
        }
    }

    #[test]
    fn short_windows_are_refused_and_settled() {
        let mut p = MODEL.falsify;
        assert!(solve(&p).expect_err("short").contains("10 years"));
        settle(&mut p);
        assert_eq!(p[1], 2020.0);
        assert!(solve(&p).is_ok());
    }
}

#[cfg(test)]
mod from_year_edges_1961_2014 {
    use super::*;

    #[test]
    fn from_year_is_whole_and_inside_1961_to_2014() {
        let from = &MODEL.params[0];
        assert!(!from.valid(1960.0));
        assert!(from.valid(1961.0));
        assert!(from.valid(2014.0));
        assert!(!from.valid(2015.0));
        assert!(!from.valid(1961.5));
    }
}
