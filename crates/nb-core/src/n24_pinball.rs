//! N24 (`quantile-pinball-loss-regression`): pinball loss and linear quantile regression.
//!
//! Pairs are ranked from residuals; slope and intercept are range-checked, not used to rank.
//! Any value outside f64 range, or a nonzero input collapsing to zero or subnormal, refuses
//! the whole fit with `Overflow`.

/// Largest accepted number of points for [`quantile_fit`].
pub const MAX_POINTS: usize = 512;

/// Input or numeric error for the pinball kernels.
#[rustfmt::skip]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinballError {
    TauOutOfRange(f64),
    Empty,
    LengthMismatch { left: usize, right: usize },
    NonFinite,
    /// Out of f64 range: overflow, or a nonzero quantity collapsing to zero or subnormal.
    Overflow,
    /// No two distinct x: the minimiser is not unique, so no line is chosen.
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
        let u = keep(obs != fit, obs - fit)?;
        total += if u >= 0.0 { tau * u } else { (tau - 1.0) * u };
    }
    keep(total != 0.0, total / y.len() as f64)
}

/// Fits `y ~ a + b * x` by minimising the mean pinball loss. Returns `(a, b)`.
///
/// Contract: the minimiser over lines through two points with distinct x (first pair wins
/// ties). All x equal (incl. one point): `DegenerateX`, the minimiser is not unique.
/// Any value out of f64 range (`Overflow`) refuses the whole fit; tau outside
/// [1e-6, 1 - 1e-6] is `TauOutOfRange`.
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
            if best.map_or(true, |(current, _, _)| loss.total_cmp(&current).is_lt()) {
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
fn pair_loss(x: &[f64], y: &[f64], j: usize, k: usize, tau: f64) -> Result<f64, PinballError> {
    let dx = keep(true, x[k] - x[j])?;
    let dy = keep(y[k] != y[j], y[k] - y[j])?;
    keep(dy != 0.0, dy / dx)?;
    let mut total = 0.0;
    for (&xi, &yi) in x.iter().zip(y) {
        let t = keep(xi != x[j], (xi - x[j]) / dx)?;
        let a = keep(yi != y[j], yi - y[j])?;
        let r = keep(false, a - keep(dy != 0.0 && t != 0.0, dy * t)?)?;
        let term = keep(r != 0.0, if r >= 0.0 { tau * r } else { (tau - 1.0) * r })?;
        total = keep(false, total + term)?;
    }
    keep(total != 0.0, total / x.len() as f64)
}

/// Range check: `v` must be finite; when `nonzero`, it must also be neither zero nor subnormal.
fn keep(nonzero: bool, v: f64) -> Result<f64, PinballError> {
    if v.is_finite() && !(nonzero && (v == 0.0 || v.is_subnormal())) {
        Ok(v)
    } else {
        Err(PinballError::Overflow)
    }
}

/// Rejects tau outside [1e-6, 1 - 1e-6]; NaN is refused too.
fn check_tau(tau: f64) -> Result<(), PinballError> {
    if (1e-6..=1.0 - 1e-6).contains(&tau) {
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

/// `(intercept, slope)` through two points, range-checked like `pair_loss`.
fn line_through(x0: f64, y0: f64, x1: f64, y1: f64) -> Result<(f64, f64), PinballError> {
    let dx = keep(true, x1 - x0)?;
    let dy = keep(y1 != y0, y1 - y0)?;
    let slope = keep(dy != 0.0, dy / dx)?;
    let intercept = keep(false, y0 - keep(slope != 0.0 && x0 != 0.0, slope * x0)?)?;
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
        for tau in [0.0, 5e-324, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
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
    fn fit_refusals_and_overflow() {
        for tau in [0.0, 5e-324, 1e-7, 1.0 - 1e-7, 1.0, f64::NAN] {
            assert!(matches!(quantile_fit(&[0.0, 1.0, 3.0], &[0.0, 0.0, 1.0], tau), Err(TauOutOfRange(_))));
        }
        assert_eq!(quantile_fit(&[0.0, 1.0], &[0.0, 1.0], 1e-6), Ok((0.0, 1.0)));
        let x: Vec<f64> = (0..=MAX_POINTS).map(|i| i as f64).collect();
        assert_eq!(fit(&x[..MAX_POINTS], &x[..MAX_POINTS]), Ok((0.0, 1.0)));
        let cases: [(&[f64], &[f64], PinballError); 16] = [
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
            (&[0.0, 1e-300, 1.0], &[0.0, 1e10, 1.0], Overflow),
            (&[1e-300, 0.0, 1e-300], &[0.0, 0.0, 1e10], Overflow),
            (&[0.0, 1e300, 2e300], &[0.0, 1e-300, 2e-300], Overflow),
            (&x[..], &x[..], TooLarge(MAX_POINTS + 1)),
        ];
        for (xs, ys, err) in cases {
            assert_eq!(fit(xs, ys).err(), Some(err));
        }
    }
}
