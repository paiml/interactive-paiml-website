//! N21 (`difference-in-differences-causal`): two-group, two-period difference-in-differences
//! and a parallel-trends placebo verdict. Each cell needs two or more finite observations;
//! overflow is refused, never returned as infinity.

/// One of the four cells of the two-group, two-period design.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Cell {
    TreatedBefore,
    TreatedAfter,
    ControlBefore,
    ControlAfter,
}

/// Input error. Cells are checked in [`Cell`] order, so the first bad cell is reported.
/// A cell sum that overflows is refused even when its mean would be finite.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DidError {
    EmptyCell(Cell),
    TooFewObservations(Cell),
    NonFinite(Cell),
    Overflow,
    BadTolerance,
}

/// Placebo result: the pre-period estimate and whether `|estimate| <= tolerance`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placebo {
    pub estimate: f64,
    pub passed: bool,
}

/// Observations for the four cells. `*_before` is the earlier period.
#[derive(Debug, Clone, Copy)]
pub struct Panel<'a> {
    pub treated_before: &'a [f64],
    pub treated_after: &'a [f64],
    pub control_before: &'a [f64],
    pub control_after: &'a [f64],
}

fn check_size(cell: Cell, n: usize) -> Result<(), DidError> {
    match n {
        0 => Err(DidError::EmptyCell(cell)),
        1 => Err(DidError::TooFewObservations(cell)),
        _ => Ok(()),
    }
}

/// Neumaier compensated sum: keeps the low-order bits that naive summation loses.
fn neumaier_sum(xs: &[f64]) -> f64 {
    let (mut sum, mut comp) = (0.0_f64, 0.0_f64);
    for &x in xs {
        let t = sum + x;
        comp += if sum.abs() >= x.abs() {
            (sum - t) + x
        } else {
            (x - t) + sum
        };
        sum = t;
    }
    sum + comp
}

/// Mean of `xs`, or `None` when the sum overflows.
fn mean(xs: &[f64]) -> Option<f64> {
    let sum = neumaier_sum(xs);
    sum.is_finite().then(|| sum / xs.len() as f64)
}

fn cell_mean(cell: Cell, xs: &[f64]) -> Result<f64, DidError> {
    check_size(cell, xs.len())?;
    if xs.iter().any(|x| !x.is_finite()) {
        return Err(DidError::NonFinite(cell));
    }
    mean(xs).ok_or(DidError::Overflow)
}

/// Difference-in-differences effect of the treatment for the panel.
pub fn did(p: &Panel) -> Result<f64, DidError> {
    // Cell means: treated before, treated after, control before, control after.
    let [tb, ta, cb, ca] = [
        cell_mean(Cell::TreatedBefore, p.treated_before)?,
        cell_mean(Cell::TreatedAfter, p.treated_after)?,
        cell_mean(Cell::ControlBefore, p.control_before)?,
        cell_mean(Cell::ControlAfter, p.control_after)?,
    ];
    let effect = (ta - tb) - (ca - cb);
    effect
        .is_finite()
        .then_some(effect)
        .ok_or(DidError::Overflow)
}

/// Parallel-trends placebo on pre-period data (`*_before` first, `*_after` second).
pub fn placebo(p: &Panel, tolerance: f64) -> Result<Placebo, DidError> {
    if !(tolerance.is_finite() && tolerance >= 0.0) {
        return Err(DidError::BadTolerance);
    }
    let estimate = did(p)?;
    Ok(Placebo {
        estimate,
        passed: estimate.abs() <= tolerance,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn panel<'a>(t: [&'a [f64]; 2], c: [&'a [f64]; 2]) -> Panel<'a> {
        Panel {
            treated_before: t[0],
            treated_after: t[1],
            control_before: c[0],
            control_after: c[1],
        }
    }

    #[test]
    fn hand_computed_did_matches() {
        // Means: treated 3 -> 9 (change 6), control 2 -> 4 (change 2). Effect 6 - 2 = 4.
        let p = panel([&[2.0, 4.0], &[8.0, 10.0]], [&[1.0, 3.0], &[3.0, 5.0]]);
        assert_eq!(did(&p), Ok(4.0));
    }

    #[test]
    fn mean_survives_catastrophic_cancellation() {
        assert_eq!(mean(&[1e16, 1.0, -1e16]), Some(1.0 / 3.0));
    }

    #[test]
    fn placebo_passes_under_parallel_trends() {
        // Pre-period changes: treated +1, control +1. Placebo 0, within 0.5.
        let p = panel([&[2.0, 4.0], &[3.0, 5.0]], [&[1.0, 3.0], &[2.0, 4.0]]);
        let r = placebo(&p, 0.5).unwrap();
        assert_eq!((r.estimate, r.passed), (0.0, true));
    }

    #[test]
    fn placebo_passes_at_exact_tolerance() {
        // Pre-period: treated +1 (3 -> 4), control +0.5 (2 -> 2.5). Placebo 1 - 0.5 = 0.5 = tolerance.
        let p = panel([&[2.0, 4.0], &[3.0, 5.0]], [&[1.0, 3.0], &[2.0, 3.0]]);
        let r = placebo(&p, 0.5).unwrap();
        assert_eq!((r.estimate, r.passed), (0.5, true));
    }

    #[test]
    fn placebo_zero_estimate_passes_zero_tolerance() {
        // Pre-period: treated +1, control +1. Placebo 0 passes tolerance 0.0 (0 <= 0).
        let p = panel([&[2.0, 4.0], &[3.0, 5.0]], [&[1.0, 3.0], &[2.0, 4.0]]);
        let r = placebo(&p, 0.0).unwrap();
        assert_eq!((r.estimate, r.passed), (0.0, true));
    }

    #[test]
    fn placebo_fails_when_trends_diverge() {
        // Treated +1, control +3. Placebo 1 - 3 = -2, outside tolerance 0.5.
        let p = panel([&[2.0, 4.0], &[3.0, 5.0]], [&[1.0, 3.0], &[4.0, 6.0]]);
        let r = placebo(&p, 0.5).unwrap();
        assert_eq!((r.estimate, r.passed), (-2.0, false));
    }

    #[test]
    fn bad_tolerance_is_refused() {
        let p = panel([&[2.0, 4.0], &[3.0, 5.0]], [&[1.0, 3.0], &[2.0, 4.0]]);
        for tol in [-0.5, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            assert_eq!(placebo(&p, tol), Err(DidError::BadTolerance));
        }
    }

    #[test]
    fn empty_cell_is_refused() {
        let p = panel([&[1.0, 2.0], &[]], [&[1.0, 2.0], &[1.0, 2.0]]);
        assert_eq!(did(&p), Err(DidError::EmptyCell(Cell::TreatedAfter)));
    }

    #[test]
    fn one_observation_per_cell_is_refused() {
        let p = panel([&[1.0, 2.0], &[1.0, 2.0]], [&[1.0, 2.0], &[5.0]]);
        assert_eq!(
            did(&p),
            Err(DidError::TooFewObservations(Cell::ControlAfter))
        );
    }

    #[test]
    fn non_finite_values_are_refused() {
        let nan = [f64::NAN, 1.0];
        let inf = [1.0, f64::INFINITY];
        let neg = [f64::NEG_INFINITY, 1.0];
        let ok = [1.0, 2.0];
        let p = panel([&nan, &ok], [&ok, &ok]);
        assert_eq!(did(&p), Err(DidError::NonFinite(Cell::TreatedBefore)));
        let p = panel([&ok, &ok], [&ok, &inf]);
        assert_eq!(did(&p), Err(DidError::NonFinite(Cell::ControlAfter)));
        let p = panel([&ok, &neg], [&ok, &ok]);
        assert_eq!(did(&p), Err(DidError::NonFinite(Cell::TreatedAfter)));
    }

    #[test]
    fn cell_sum_overflow_is_refused() {
        let ok = [1.0, 2.0];
        let p = panel([&[f64::MAX, f64::MAX], &ok], [&ok, &ok]);
        assert_eq!(did(&p), Err(DidError::Overflow));
    }

    #[test]
    fn effect_overflow_is_refused() {
        // Means +-MAX/2 (finite sums); MAX - (-MAX) overflows.
        let hi = [f64::MAX / 2.0, f64::MAX / 2.0];
        let lo = [-f64::MAX / 2.0, -f64::MAX / 2.0];
        let p = panel([&lo, &hi], [&hi, &lo]);
        assert_eq!(did(&p), Err(DidError::Overflow));
    }
}

#[cfg(test)]
mod placebo_band_edges {
    use super::*;

    // Pre-period treated change is +1 (2,4 to 3,5); control before mean is 2.
    fn pre_panel<'a>(control_after: &'a [f64]) -> Panel<'a> {
        Panel {
            treated_before: &[2.0, 4.0],
            treated_after: &[3.0, 5.0],
            control_before: &[1.0, 3.0],
            control_after,
        }
    }

    #[test]
    fn positive_estimate_just_above_tolerance_fails() {
        // Control after mean 2.375: effect 1 - 0.375 = 0.625, one 1/8 step above tolerance 0.5.
        let r = placebo(&pre_panel(&[2.0, 2.75]), 0.5).unwrap();
        assert_eq!((r.estimate, r.passed), (0.625, false));
    }

    #[test]
    fn negative_estimates_inside_at_and_outside_tolerance() {
        // Control after means 3.375, 3.5, 3.625 give effects -0.375, -0.5, -0.625 at tolerance 0.5.
        let inside = placebo(&pre_panel(&[3.0, 3.75]), 0.5).unwrap();
        let at = placebo(&pre_panel(&[3.0, 4.0]), 0.5).unwrap();
        let outside = placebo(&pre_panel(&[3.0, 4.25]), 0.5).unwrap();
        assert_eq!((inside.estimate, inside.passed), (-0.375, true));
        assert_eq!((at.estimate, at.passed), (-0.5, true));
        assert_eq!((outside.estimate, outside.passed), (-0.625, false));
    }
}
