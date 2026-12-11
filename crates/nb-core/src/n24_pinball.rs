//! N24 (`quantile-pinball-loss-regression`): pinball loss and linear quantile regression.
//!
//! Pinball loss and quantile fit: the line through two points with the lowest mean loss.
//! Pairs are ranked from residuals (no slope materialised); any overflow refuses the fit.

/// Largest accepted number of points for [`quantile_fit`].
pub const MAX_POINTS: usize = 512;

/// Input or numeric error for the pinball kernels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinballError {
    TauOutOfRange(f64),
    Empty,
    LengthMismatch {
        left: usize,
        right: usize,
    },
    NonFinite,
    Overflow,
    /// Fewer than two distinct x: the slope is unidentifiable, the minimiser is not
    /// unique, so the kernel refuses instead of choosing a line.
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
///
/// Contract: the minimiser over lines through two points with distinct x (first pair wins
/// ties). If every x is equal (incl. one point) every slope gives the same loss, so the
/// minimiser is not unique: `DegenerateX`, not a chosen line. Overflow refuses the whole fit.
pub fn quantile_fit(x: &[f64], y: &[f64], tau: f64) -> Result<(f64, f64), PinballError> {
    check_tau(tau)?;
    check_shapes(x.len(), y.len())?;
    if x.len() > MAX_POINTS {
        return Err(PinballError::TooLarge(x.len()));
    }
    check_finite(x)?;
    check_finite(y)?;
    let mut best: Option<(f64, usize, usize)> = None;
    for j in 0..x.len() {
        for k in j + 1..x.len() {
            if x[j] == x[k] {
                continue;
            }
            let loss = pair_loss(x, y, j, k, tau)?;
            let better = match best {
                None => true,
                Some((current, _, _)) => loss.total_cmp(&current).is_lt(),
            };
            if better {
                best = Some((loss, j, k));
            }
        }
    }
    match best {
        None => Err(PinballError::DegenerateX),
        Some((_, j, k)) => line_through(x[j], y[j], x[k], y[k]),
    }
}

/// Mean pinball loss of the line through points `j` and `k`, from residuals
/// `r_i = (y_i - y_j) - (y_k - y_j) * t_i`, `t_i = (x_i - x_j) / (x_k - x_j)`.
/// Any non-finite intermediate is `Overflow`: the whole fit is refused, never ranked.
fn pair_loss(x: &[f64], y: &[f64], j: usize, k: usize, tau: f64) -> Result<f64, PinballError> {
    let dx = finite(x[k] - x[j])?;
    let dy = finite(y[k] - y[j])?;
    let mut total = 0.0;
    for (&xi, &yi) in x.iter().zip(y) {
        let t = finite((xi - x[j]) / dx)?;
        let r = finite(finite(yi - y[j])? - finite(dy * t)?)?;
        total = finite(total + if r >= 0.0 { tau * r } else { (tau - 1.0) * r })?;
    }
    Ok(total / x.len() as f64)
}

/// Rejects `tau` unless strictly inside (0, 1); NaN fails both comparisons.
fn check_tau(tau: f64) -> Result<(), PinballError> {
    if tau > 0.0 && tau < 1.0 {
        Ok(())
    } else {
        Err(PinballError::TauOutOfRange(tau))
    }
}

fn check_shapes(left: usize, right: usize) -> Result<(), PinballError> {
    match (left, right) {
        (0, _) => Err(PinballError::Empty),
        (l, r) if l != r => Err(PinballError::LengthMismatch { left: l, right: r }),
        _ => Ok(()),
    }
}

fn check_finite(values: &[f64]) -> Result<(), PinballError> {
    if values.iter().all(|v| v.is_finite()) {
        Ok(())
    } else {
        Err(PinballError::NonFinite)
    }
}

fn finite(value: f64) -> Result<f64, PinballError> {
    if value.is_finite() {
        Ok(value)
    } else {
        Err(PinballError::Overflow)
    }
}

/// `(intercept, slope)` through two points; `Overflow` if either is not representable.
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

    fn fit(x: &[f64], y: &[f64]) -> Result<(f64, f64), PinballError> { quantile_fit(x, y, 0.5) }

    #[test]
    fn pinball_loss_values_and_refusals() {
        assert!(close(pinball_loss(&[1.0, 2.0, 3.0], &[2.0, 2.0, 1.0], 0.5).unwrap(), 0.5));
        assert!(close(pinball_loss(&[1.0], &[0.0], 0.9).unwrap(), 0.9));
        assert!(close(pinball_loss(&[0.0], &[1.0], 0.9).unwrap(), 0.1));
        assert_eq!(pinball_loss(&[4.0, -2.0], &[4.0, -2.0], 0.3), Ok(0.0));
        for tau in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(pinball_loss(&[1.0], &[1.0], tau), Err(TauOutOfRange(_))));
        }
        assert_eq!(pinball_loss(&[], &[], 0.5).err(), Some(Empty));
        assert_eq!(pinball_loss(&[1.0, 2.0], &[1.0], 0.5).err(), Some(LengthMismatch { left: 2, right: 1 }));
        assert_eq!(pinball_loss(&[f64::NAN], &[1.0], 0.5).err(), Some(NonFinite));
        assert_eq!(pinball_loss(&[MAX], &[-MAX], 0.5).err(), Some(Overflow));
        assert_eq!(pinball_loss(&[MAX, MAX], &[0.0, 0.0], 0.9).err(), Some(Overflow));
    }

    #[test]
    fn exact_and_robust_fits() {
        assert_eq!(fit(&[0.0, 1.0, 2.0, 3.0], &[2.0, 5.0, 8.0, 11.0]), Ok((2.0, 3.0)));
        assert_eq!(quantile_fit(&[0.0, 1.0], &[0.0, 10.0], 0.9), Ok((0.0, 10.0)));
        let (a, b) = fit(&[0.0, 0.0, 1.0], &[0.0, 5.0, 1.0]).unwrap();
        assert!(close(a, 0.0) && close(b, 1.0));
        let (a, b) = fit(&[0.0, 1.0, 2.0, 3.0, 4.0], &[0.0, 1.0, 2.0, 3.0, 100.0]).unwrap();
        assert!(close(a, 0.0) && close(b, 1.0));
    }

    #[test]
    fn overflowing_candidate_refuses_the_whole_fit() {
        // Pair (0,1) has residual 1e310 at i = 2: refused, never ranked last.
        assert_eq!(fit(&[0.0, 1e-300, 1.0], &[0.0, 1e10, 1.0]).err(), Some(Overflow));
    }

    #[test]
    fn fit_refusals_and_overflow() {
        for tau in [0.0, 1.0, f64::NAN] {
            assert!(matches!(quantile_fit(&[0.0, 1.0], &[0.0, 1.0], tau), Err(TauOutOfRange(_))));
        }
        let x: Vec<f64> = (0..=MAX_POINTS).map(|i| i as f64).collect();
        let cases: [(&[f64], &[f64], PinballError); 13] = [
            (&[], &[], Empty),
            (&[0.0], &[0.0, 1.0], LengthMismatch { left: 1, right: 2 }),
            (&[f64::NEG_INFINITY, 0.0], &[0.0, 1.0], NonFinite),
            (&[0.0, 1.0], &[0.0, f64::NAN], NonFinite),
            (&[2.0, 2.0], &[1.0, 3.0], DegenerateX),
            (&[1.0], &[1.0], DegenerateX),
            (&[-MAX, MAX], &[0.0, 0.0], Overflow),
            (&[0.0, 1.0], &[-MAX, MAX], Overflow),
            (&[MAX, MAX / 2.0], &[0.0, MAX], Overflow),
            (&[1.0, 2.0], &[-MAX / 2.0, MAX / 2.0], Overflow),
            (&[0.0, 1e-300, 2e-300], &[0.0, MAX, -MAX], Overflow),
            (&[0.0, 1e-300, 2e-300], &[0.0, 1e10, 1e10], Overflow),
            (&x[..], &x[..], TooLarge(MAX_POINTS + 1)),
        ];
        for (xs, ys, err) in cases {
            assert_eq!(fit(xs, ys).err(), Some(err));
        }
    }
}
