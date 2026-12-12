//! N08 (`kaplan-meier-logrank-survival`): Kaplan-Meier curves and the log-rank test on the
//! 6-mercaptopurine leukaemia trial of Freireich et al. (1963) Blood 21(6):699-716.

use crate::dag::SelectionMask;
use crate::fmt::fmt_fixed2;
use crate::stat_lab::{int, keeps, normal_cdf, normal_quantile, p_text, parse, spec_of, Field};
use crate::stat_plot::{dash, frame, label, panel, plot, steps, Draft};
use crate::NotebookFrame;
use gg_core::{Layer, PanelSpec, PlotIr, ACCENT, BLUE, CORAL};

pub const ROWS: usize = 42;
const WEEKS: f64 = 35.0;

/// Weeks in remission on 6-MP, and whether the patient relapsed then (`false`: still in
/// remission when last seen).
#[rustfmt::skip]
pub const SIX_MP: [(u32, bool); 21] = [
    (6, true), (6, true), (6, true), (6, false), (7, true), (9, false), (10, true),
    (10, false), (11, false), (13, true), (16, true), (17, false), (19, false), (20, false),
    (22, true), (23, true), (25, false), (32, false), (32, false), (34, false), (35, false),
];
/// Weeks in remission on placebo; every patient relapsed.
#[rustfmt::skip]
pub const PLACEBO: [u32; 21] = [
    1, 1, 2, 2, 3, 4, 4, 5, 5, 8, 8, 8, 8, 11, 11, 12, 12, 15, 17, 22, 23,
];

pub const FIELDS: [Field; 3] = [
    Field::whole("horizon", 1.0, WEEKS, WEEKS),
    Field::fixed2("alpha", 0.01, 0.10, 0.05),
    Field::whole("weight", 0.0, 1.0, 0.0),
];

#[derive(Clone, Copy)]
struct Patient {
    arm: usize,
    weeks: u32,
    relapsed: bool,
}

/// The time axis the plot draws, in weeks: brush fractions are fractions of `0..AXIS_WEEKS`.
pub const AXIS_WEEKS: f64 = 36.0;

/// Row `i` as recorded, whatever the brush or horizon. Rows alternate 6-MP and placebo, so the
/// row order is not time order.
fn record(i: usize) -> Patient {
    if i.is_multiple_of(2) {
        let (weeks, relapsed) = SIX_MP[i / 2];
        Patient {
            arm: 0,
            weeks,
            relapsed,
        }
    } else {
        Patient {
            arm: 1,
            weeks: PLACEBO[i / 2],
            relapsed: true,
        }
    }
}

/// The kept patients, as they stood at week `horizon`.
fn patients(sel: &SelectionMask, horizon: u32) -> Vec<Patient> {
    (0..ROWS)
        .filter(|&i| keeps(sel, i))
        .map(|i| {
            let p = record(i);
            Patient {
                weeks: p.weeks.min(horizon),
                relapsed: p.relapsed && p.weeks <= horizon,
                ..p
            }
        })
        .collect()
}

/// Brush selection for N08: the rows whose patient's time in weeks lies in the brushed
/// fraction `lo..=hi` of the time axis. Selection is by time, never by row index.
pub fn brush_mask(total: usize, lo: f64, hi: f64) -> SelectionMask {
    let (from, to) = (lo * AXIS_WEEKS, hi * AXIS_WEEKS);
    let mut mask = SelectionMask::empty(total);
    for i in 0..total.min(ROWS) {
        let weeks = f64::from(record(i).weeks);
        if weeks >= from && weeks <= to {
            mask.select(i);
        }
    }
    mask
}

/// One week with a relapse: patients at risk and relapsing in each arm, the share of each arm
/// still in remission after it, and the test statistic so far.
pub struct Week {
    pub week: u32,
    pub at_risk: [f64; 2],
    pub relapses: [f64; 2],
    pub remission: [f64; 2],
    pub z: f64,
}

/// The log-rank test, or Gehan's version that weights each week by the patients at risk.
#[derive(Default)]
pub struct Score {
    gap: f64,
    variance: f64,
    pub expected: [f64; 2],
}

impl Score {
    fn add(&mut self, at_risk: [f64; 2], relapses: [f64; 2], gehan: bool) {
        let n = at_risk[0] + at_risk[1];
        let d = relapses[0] + relapses[1];
        let weight = if gehan { n } else { 1.0 };
        let share = at_risk.map(|r| r / n);
        for arm in 0..2 {
            self.expected[arm] += d * share[arm];
        }
        self.gap += weight * (relapses[0] - d * share[0]);
        if n > 1.0 {
            let spread = d * share[0] * share[1] * (n - d) / (n - 1.0);
            self.variance += weight * weight * spread;
        }
    }

    /// How many standard errors apart the arms are.
    pub fn z(&self) -> f64 {
        if self.variance > 0.0 {
            self.gap.abs() / self.variance.sqrt()
        } else {
            0.0
        }
    }
}

fn count(who: &[Patient], f: impl Fn(&Patient) -> bool) -> [f64; 2] {
    [0, 1].map(|arm| who.iter().filter(|p| p.arm == arm && f(p)).count() as f64)
}

/// Every week with a relapse, in order, and the final score.
fn follow(who: &[Patient], gehan: bool) -> (Vec<Week>, Score) {
    let mut score = Score::default();
    let mut remission = [1.0, 1.0];
    let mut out = Vec::new();
    for week in 1..=WEEKS as u32 {
        let relapses = count(who, |p| p.relapsed && p.weeks == week);
        if relapses == [0.0, 0.0] {
            continue;
        }
        let at_risk = count(who, |p| p.weeks >= week);
        for arm in 0..2 {
            remission[arm] *= 1.0 - relapses[arm] / at_risk[arm].max(1.0);
        }
        score.add(at_risk, relapses, gehan);
        out.push(Week {
            week,
            at_risk,
            relapses,
            remission,
            z: score.z(),
        });
    }
    (out, score)
}

/// The first week with half of the arm or less still in remission.
fn median(weeks: &[Week], arm: usize) -> String {
    let hit = weeks.iter().find(|w| w.remission[arm] <= 0.5);
    hit.map_or("not reached".into(), |w| int(f64::from(w.week)))
}

fn curves(who: &[Patient], weeks: &[Week]) -> PanelSpec {
    let mut layers = Vec::new();
    for (arm, color) in [(0, ACCENT), (1, BLUE)] {
        let seen = who.iter().filter(|p| p.arm == arm);
        let end = f64::from(seen.clone().map(|p| p.weeks).max().unwrap_or(0));
        let mut pts = vec![(0.0, 1.0)];
        let mine = weeks.iter().filter(|w| f64::from(w.week) <= end);
        pts.extend(mine.map(|w| (f64::from(w.week), w.remission[arm])));
        layers.push(steps(&pts, end, color));
        let level = |week: u32| {
            let past = weeks.iter().rev().find(|w| w.week <= week);
            past.map_or(1.0, |w| w.remission[arm])
        };
        let ticks: Vec<u32> = seen.filter(|p| !p.relapsed).map(|p| p.weeks).collect();
        let xs: Vec<f64> = ticks.iter().map(|&t| f64::from(t)).collect();
        let lo = ticks.iter().map(|&t| level(t) - 0.02).collect();
        let hi = ticks.iter().map(|&t| level(t) + 0.02).collect();
        layers.push(Layer::segments(xs.clone(), lo, xs, hi, color, false));
    }
    layers.push(label(27.0, 0.84, "6-MP", ACCENT));
    layers.push(label(27.0, 0.74, "placebo", BLUE));
    panel("Share in remission", (0.0, 36.0), (0.0, 1.05), layers)
}

fn evidence(weeks: &[Week], cutoff: f64) -> PanelSpec {
    let mut pts = vec![(0.0, 0.0)];
    pts.extend(weeks.iter().map(|w| (f64::from(w.week), w.z)));
    let end = pts[pts.len() - 1].0;
    let layers = vec![
        dash((0.0, cutoff), (36.0, cutoff), CORAL),
        label(27.0, cutoff + 0.15, "cutoff", CORAL),
        steps(&pts, end, ACCENT),
    ];
    panel("Gap in standard errors", (0.0, 36.0), (0.0, 6.0), layers)
}

fn draw(who: &[Patient], weeks: &[Week], cutoff: f64, size: (f64, f64)) -> PlotIr {
    plot(
        "Does 6-MP keep leukaemia away longer?",
        ("weeks in the trial", "share; standard errors"),
        size,
        vec![curves(who, weeks), evidence(weeks, cutoff)],
    )
}

fn row(w: &Week) -> Vec<String> {
    let mut cells = vec![int(f64::from(w.week))];
    for arm in 0..2 {
        cells.push(int(w.at_risk[arm]));
        cells.push(int(w.relapses[arm]));
    }
    cells
}

fn claim(weeks: &[Week], z: f64, alpha: f64) -> (bool, String) {
    let p = 2.0 * (1.0 - normal_cdf(z));
    let ok = p < alpha;
    let verdict = if ok {
        ", so the curves differ at "
    } else {
        ", not enough to say the curves differ at "
    };
    let parts = [
        &p_text(p),
        verdict,
        &fmt_fixed2(alpha),
        ". Half relapsed by week: 6-MP ",
        &median(weeks, 0),
        ", placebo ",
        &median(weeks, 1),
    ];
    (ok, parts.concat())
}

/// Evaluate the notebook; brushed patients are the only ones counted.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let p = parse(spec, &FIELDS)?;
    let who = patients(sel, p[0] as u32);
    let (weeks, score) = follow(&who, p[2] > 0.5);
    let cutoff = normal_quantile(1.0 - p[1] / 2.0);
    let (ok, claim) = claim(&weeks, score.z(), p[1]);
    Ok(frame(Draft {
        code: "N08",
        spec: spec_of(&p, &FIELDS),
        plot: draw(&who, &weeks, cutoff, (w, h)),
        headers: &[
            "Week",
            "6-MP at risk",
            "6-MP relapses",
            "Placebo at risk",
            "Placebo relapses",
        ],
        rows: weeks.iter().map(row).collect(),
        ok,
        claim,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str =
        include_str!("../../../site/content/notebooks/data/freireich_1963_remission.csv");

    fn all(gehan: bool) -> (Vec<Week>, Score) {
        follow(&patients(&SelectionMask::empty(ROWS), 35), gehan)
    }

    /// Kleinbaum & Klein, Survival Analysis, chapter 2: log-rank 16.79 with 19.25 and 10.75
    /// expected relapses; Wilcoxon (Gehan) 13.46.
    #[test]
    fn log_rank_matches_the_textbook() {
        let (_, plain) = all(false);
        assert!((plain.z().powi(2) - 16.79).abs() < 0.005);
        assert!((plain.expected[0] - 19.25).abs() < 0.005);
        assert!((plain.expected[1] - 10.75).abs() < 0.005);
        assert!((all(true).1.z().powi(2) - 13.46).abs() < 0.005);
    }

    /// Kleinbaum & Klein, Table 2.1: Kaplan-Meier estimates for 6-MP, and the medians.
    #[test]
    fn kaplan_meier_matches_the_textbook() {
        let (weeks, _) = all(false);
        for (week, share) in [
            (6, 0.8571),
            (7, 0.8067),
            (10, 0.7529),
            (13, 0.6902),
            (16, 0.6275),
            (22, 0.5378),
            (23, 0.4482),
        ] {
            let w = weeks.iter().find(|w| w.week == week).unwrap();
            assert!((w.remission[0] - share).abs() < 5e-5, "week {week}");
        }
        assert_eq!(
            (median(&weeks, 0), median(&weeks, 1)),
            ("23".into(), "8".into())
        );
        assert_eq!(median(&weeks[..3], 0), "not reached");
    }

    /// After week 1: 42 at risk, 2 placebo relapses. Expected on 6-MP 1, variance
    /// 2 x 1/4 x 40/41, so z = 1 / sqrt(20/41) = 1.4318.
    #[test]
    fn one_week_matches_hand_work() {
        let (_, score) = follow(&patients(&SelectionMask::empty(ROWS), 1), false);
        assert!((score.z() - 1.4318).abs() < 5e-5);
    }

    #[test]
    fn one_arm_or_one_patient_left_gives_no_evidence() {
        let last = Patient {
            arm: 1,
            weeks: 23,
            relapsed: true,
        };
        let (weeks, score) = follow(&[last], false);
        assert_eq!(score.z(), 0.0);
        let _ = draw(&[last], &weeks, 1.96, (640.0, 380.0));
    }

    #[test]
    fn no_patients_gives_no_evidence_and_no_medians() {
        let (weeks, score) = follow(&[], false);
        assert!(weeks.is_empty());
        assert_eq!(score.z(), 0.0);
        let (ok, text) = claim(&weeks, score.z(), 0.05);
        assert!(!ok);
        assert!(text.contains("not enough"));
        assert!(text.ends_with("week: 6-MP not reached, placebo not reached"));
        let _ = draw(&[], &weeks, 1.96, (640.0, 380.0));
    }

    /// Brushing the right 30% of the time axis (weeks 25.2 to 36) selects by time: only the
    /// 6-MP patients at 32, 32, 34 and 35 weeks. The placebo relapses at 11, 11, 12, 12, 15 and 17
    /// weeks (rows 27 to 37, odd, so placebo) lie outside it and must stay unselected.
    #[test]
    fn brush_on_the_time_axis_selects_by_weeks_not_rows() {
        let mask = brush_mask(ROWS, 0.7, 1.0);
        for i in 0..ROWS {
            let weeks = f64::from(record(i).weeks);
            let inside = (0.7 * AXIS_WEEKS..=AXIS_WEEKS).contains(&weeks);
            assert_eq!(keeps(&mask, i), inside, "row {i}");
        }
        let who = patients(&mask, 35);
        let times: Vec<u32> = who.iter().map(|p| p.weeks).collect();
        assert_eq!(times, vec![32, 32, 34, 35]);
        assert!(who.iter().all(|p| p.arm == 0));
        for row in [27, 29, 31, 33, 35, 37] {
            assert!(!keeps(&mask, row), "placebo row {row}");
        }
    }

    #[test]
    fn the_published_data_file_is_what_the_notebook_draws() {
        let mut csv = String::from("arm,weeks,relapsed\n");
        for (weeks, relapsed) in SIX_MP {
            csv += &format!("6-MP,{weeks},{}\n", u8::from(relapsed));
        }
        for weeks in PLACEBO {
            csv += &format!("placebo,{weeks},1\n");
        }
        assert_eq!(csv, CSV);
    }

    #[test]
    fn stopping_after_week_one_is_falsified_and_every_control_works() {
        crate::stat_lab::bench::check("N08", &FIELDS);
    }
}

#[cfg(test)]
mod median_cut_tests {
    use super::*;

    /// One week (week 5) with one patient at risk per arm and no relapse; only the 6-MP
    /// remission share varies.
    fn week_five_with_remission(share: f64) -> Vec<Week> {
        vec![Week {
            week: 5,
            at_risk: [1.0, 1.0],
            relapses: [0.0, 0.0],
            remission: [share, 1.0],
            z: 0.0,
        }]
    }

    /// Remission 0.525 is 5 percent over the 0.5 cut, so the median is not reached.
    #[test]
    fn median_five_percent_over_the_cut_is_not_reached() {
        assert_eq!(median(&week_five_with_remission(0.525), 0), "not reached");
    }

    /// Remission 0.475 is 5 percent under the 0.5 cut, so the median is week 5.
    #[test]
    fn median_five_percent_under_the_cut_is_week_five() {
        assert_eq!(median(&week_five_with_remission(0.475), 0), "5");
    }

    /// Remission exactly 0.5 sits on the cut and the comparison is inclusive, so week 5.
    #[test]
    fn median_exactly_at_the_cut_is_week_five() {
        assert_eq!(median(&week_five_with_remission(0.5), 0), "5");
    }
}
