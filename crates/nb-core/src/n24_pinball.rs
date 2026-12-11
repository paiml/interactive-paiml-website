//! N24 (`quantile-pinball-loss-regression`): pinball loss and linear quantile regression.
//!
//! Pinball loss of `u = y - yhat` at `tau` in (0, 1): `tau * u` if `u >= 0`, else
//! `(tau - 1) * u`; at `tau = 0.5` it is half the absolute error. Fit (contract): the line
//! through two data points (distinct `x`) with the lowest mean loss; the first strict
//! minimum in index order wins; pairs whose line overflows are skipped. Cost O(n^3).

/// Largest accepted number of points for [`quantile_fit`].
pub const MAX_POINTS: usize = 512;

/// Input or numeric error for the pinball kernels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinballError {
    TauOutOfRange(f64),
    Empty,
    LengthMismatch { left: usize, right: usize },
    NonFinite,
    Overflow,
    DegenerateX,
    TooLarge(usize),
}

/// Mean pinball loss of predictions `yhat` against observations `y` at level `tau`.
pub fn pinball_loss(y: &[f64], yhat: &[f64], tau: f64) -> Result<f64, PinballError> {
    check_tau(tau)?;
    check_shapes(y.len(), yhat.len())?;
    check_finite(y)?;
    check_finite(yhat)?;
    let mut total = 0.0;
    for (&obs, &fit) in y.iter().zip(yhat) {
        let u = finite(obs - fit)?;
        total += if u >= 0.0 { tau * u } else { (tau - 1.0) * u };
    }
    finite(total / y.len() as f64)
}

/// Fits `y ~ a + b * x` by minimising the mean pinball loss. Returns `(a, b)`.
pub fn quantile_fit(x: &[f64], y: &[f64], tau: f64) -> Result<(f64, f64), PinballError> {
    check_tau(tau)?;
    check_shapes(x.len(), y.len())?;
    if x.len() > MAX_POINTS {
        return Err(PinballError::TooLarge(x.len()));
    }
    check_finite(x)?;
    check_finite(y)?;
    let mut best: Option<(f64, f64, f64)> = None;
    let mut overflowed = false;
    for (i, (&xi, &yi)) in x.iter().zip(y).enumerate() {
        for (&xj, &yj) in x.iter().zip(y).skip(i + 1) {
            if xi == xj {
                continue;
            }
            // A pair whose line is not representable is not a candidate.
            match candidate(x, y, [xi, yi, xj, yj], tau) {
                Ok((loss, a, b)) => {
                    if best.map_or(true, |(current, _, _)| loss < current) {
                        best = Some((loss, a, b));
                    }
                }
                Err(_) => overflowed = true,
            }
        }
    }
    match best {
        Some((_, a, b)) => Ok((a, b)),
        None if overflowed => Err(PinballError::Overflow),
        None => Err(PinballError::DegenerateX),
    }
}

type Candidate = Result<(f64, f64, f64), PinballError>;

/// `(loss, a, b)` of the line through `p = [x0, y0, x1, y1]`; `Overflow` if unrepresentable.
fn candidate(x: &[f64], y: &[f64], p: [f64; 4], tau: f64) -> Candidate {
    let (a, b) = line_through(p[0], p[1], p[2], p[3])?;
    let fitted = x
        .iter()
        .map(|&v| finite(a + finite(b * v)?))
        .collect::<Result<Vec<f64>, _>>()?;
    Ok((pinball_loss(y, &fitted, tau)?, a, b))
}

/// Rejects `tau` unless strictly inside (0, 1); NaN fails both comparisons.
fn check_tau(tau: f64) -> Result<(), PinballError> {
    if tau > 0.0 && tau < 1.0 {
        Ok(())
    } else {
        Err(PinballError::TauOutOfRange(tau))
    }
}

/// Rejects empty input and mismatched lengths.
fn check_shapes(left: usize, right: usize) -> Result<(), PinballError> {
    match (left, right) {
        (0, _) => Err(PinballError::Empty),
        (l, r) if l != r => Err(PinballError::LengthMismatch { left: l, right: r }),
        _ => Ok(()),
    }
}

/// Rejects any NaN or infinite value.
fn check_finite(values: &[f64]) -> Result<(), PinballError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(PinballError::NonFinite)
    }
}

/// Passes a finite intermediate through; anything else means overflow.
fn finite(value: f64) -> Result<f64, PinballError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(PinballError::Overflow)
    }
}

/// The line `(intercept, slope)` through two points with distinct `x`.
fn line_through(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<(f64, f64), PinballError> {
    let slope = finite(finite(y1 - y0)? / finite(x1 - x0)?)?;
    let intercept = finite(y0 - finite(slope * x0)?)?;
    Ok((intercept, slope))
}

#[cfg(test)]
#[rustfmt::skip]
mod tests {
    use super::PinballError::*;
    use super::*;

    const MAX: f64 = f64::MAX;

    fn close(a: f64, b: f64) -> bool { (a - b).abs() < 1e-9 }

    #[test]
    fn pinball_loss_values() {
        // Absolute errors 1, 0, 2 have mean 1; half of it is 0.5.
        assert!(close(pinball_loss(&[1.0, 2.0, 3.0], &[2.0, 2.0, 1.0], 0.5).unwrap(), 0.5));
        assert!(close(pinball_loss(&[1.0], &[0.0], 0.9).unwrap(), 0.9));
        assert!(close(pinball_loss(&[0.0], &[1.0], 0.9).unwrap(), 0.1));
        assert_eq!(pinball_loss(&[4.0, -2.0], &[4.0, -2.0], 0.3), Ok(0.0));
    }

    #[test]
    fn pinball_loss_refusals() {
        for tau in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(pinball_loss(&[1.0], &[1.0], tau), Err(TauOutOfRange(_))));
        }
        assert_eq!(pinball_loss(&[], &[], 0.5).err(), Some(Empty));
        assert_eq!(pinball_loss(&[1.0, 2.0], &[1.0], 0.5).err(), Some(LengthMismatch { left: 2, right: 1 }));
        assert_eq!(pinball_loss(&[f64::NAN], &[1.0], 0.5).err(), Some(NonFinite));
        assert_eq!(pinball_loss(&[1.0], &[f64::INFINITY], 0.5).err(), Some(NonFinite));
        assert_eq!(pinball_loss(&[MAX], &[-MAX], 0.5).err(), Some(Overflow));
        assert_eq!(pinball_loss(&[MAX, MAX], &[0.0, 0.0], 0.9).err(), Some(Overflow));
    }

    #[test]
    fn exact_and_robust_fits() {
        let fit = |x: &[f64], y: &[f64], tau| quantile_fit(x, y, tau).unwrap();
        assert_eq!(fit(&[0.0, 1.0, 2.0, 3.0], &[2.0, 5.0, 8.0, 11.0], 0.5), (2.0, 3.0));
        assert_eq!(fit(&[0.0, 1.0], &[0.0, 10.0], 0.9), (0.0, 10.0));
        // Duplicate x is skipped; the outlier at x = 4 is ignored.
        let (a, b) = fit(&[0.0, 0.0, 1.0], &[0.0, 5.0, 1.0], 0.5);
        assert!(close(a, 0.0) && close(b, 1.0));
        let (a, b) = fit(&[0.0, 1.0, 2.0, 3.0, 4.0], &[0.0, 1.0, 2.0, 3.0, 100.0], 0.5);
        assert!(close(a, 0.0) && close(b, 1.0));
    }

    #[test]
    fn fit_refusals() {
        for tau in [0.0, 1.0, f64::NAN] {
            assert!(matches!(quantile_fit(&[0.0, 1.0], &[0.0, 1.0], tau), Err(TauOutOfRange(_))));
        }
        assert_eq!(quantile_fit(&[], &[], 0.5).err(), Some(Empty));
        assert_eq!(quantile_fit(&[0.0], &[0.0, 1.0], 0.5).err(), Some(LengthMismatch { left: 1, right: 2 }));
        assert_eq!(quantile_fit(&[f64::NEG_INFINITY, 0.0], &[0.0, 1.0], 0.5).err(), Some(NonFinite));
        assert_eq!(quantile_fit(&[0.0, 1.0], &[0.0, f64::NAN], 0.5).err(), Some(NonFinite));
        assert_eq!(quantile_fit(&[2.0, 2.0], &[1.0, 3.0], 0.5).err(), Some(DegenerateX));
        assert_eq!(quantile_fit(&[1.0], &[1.0], 0.5).err(), Some(DegenerateX));
        let x: Vec<f64> = (0..=MAX_POINTS).map(|i| i as f64).collect();
        assert_eq!(quantile_fit(&x, &x, 0.5).err(), Some(TooLarge(MAX_POINTS + 1)));
    }

    #[test]
    fn fit_overflow_is_refused() {
        assert_eq!(quantile_fit(&[-MAX, MAX], &[0.0, 0.0], 0.5).err(), Some(Overflow));
        assert_eq!(quantile_fit(&[0.0, 1.0], &[-MAX, MAX], 0.5).err(), Some(Overflow));
        assert_eq!(quantile_fit(&[MAX, MAX / 2.0], &[0.0, MAX], 0.5).err(), Some(Overflow));
        assert_eq!(quantile_fit(&[1.0, 2.0], &[-MAX / 2.0, MAX / 2.0], 0.5).err(), Some(Overflow));
        assert_eq!(quantile_fit(&[0.0, 1e-300, 2e-300], &[0.0, MAX, -MAX], 0.5).err(), Some(Overflow));
    }

    #[test]
    fn overflowing_pair_is_skipped_not_fatal() {
        let (a, b) = quantile_fit(&[0.0, 1e-300, 1.0], &[0.0, 1e10, 1.0], 0.5).unwrap();
        assert!(close(a, 0.0) && close(b, 1.0));
    }
}
