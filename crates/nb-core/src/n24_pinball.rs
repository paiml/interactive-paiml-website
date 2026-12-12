//! N24 (`quantile-pinball-loss-regression`): pinball loss and linear quantile regression.
//! Refusals, first match wins, in this order (`pinball_loss` has the rows not marked `quantile_fit` only):
//!
//! | Input | Variant |
//! |-------|---------|
//! | x and y lengths differ | `LengthMismatch` |
//! | both empty | `Empty` |
//! | tau outside [1e-6, 1 - 1e-6], or NaN | `TauOutOfRange` |
//! | NaN or infinity in x or y | `NonFinite` |
//! | n > 512 (`quantile_fit` only) | `TooLarge` |
//! | a value in x or y not 0 and not 1e-50 <= abs(v) <= 1e50 | `OutOfRange` |
//! | all x equal (`quantile_fit` only) | `DegenerateX` |

pub const MAX_POINTS: usize = 512;

/// Input or numeric error for the pinball kernels.
#[rustfmt::skip]
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum PinballError {
    TauOutOfRange(f64),
    Empty,
    LengthMismatch { left: usize, right: usize },
    NonFinite,
    OutOfRange,
    DegenerateX,
    TooLarge(usize),
}

/// Mean pinball loss of `yhat` against `y` at `tau`; no MAX_POINTS bound. Refuses with rows 1-4 and 6 of the table: LengthMismatch, Empty, TauOutOfRange, NonFinite, OutOfRange.
#[rustfmt::skip]
pub fn pinball_loss(y: &[f64], yhat: &[f64], tau: f64) -> Result<f64, PinballError> {
    check_shapes(y.len(), yhat.len())?; check_tau(tau)?; check_finite(y, yhat)?; check_domain(y)?; check_domain(yhat)?;
    let total: f64 = y.iter().zip(yhat).map(|(&o, &f)| pinball_term(o - f, tau)).sum();
    Ok(total / y.len() as f64)
}

/// Fits `y ~ a + b * x` by minimising the mean pinball loss. Returns `(a, b)`.
///
/// Domain: tau in [1e-6, 1 - 1e-6], n <= MAX_POINTS, each x and y 0 or 1e-50 <= |v| <= 1e50.
/// Derivation: distinct values differ by >= 2^-219, so nonzero |dx|, |dy| lie in [1e-66, 2e50];
/// slope and t = dx_i / dx lie in [5e-117, 2e116]; |dy*t| <= 4e166, |slope*x0| <= 2e166; n <= 512
/// terms sum to at most 512 * 4e166 = 2.048e169 < f64::MAX.
/// Optimality (u = 2^-52, derived): loss(a, b) <= min over pairs + 32 n u (sum|y| + S_max), S_max the
/// largest over pairs of sum|fitted| + n|a|; the n|a| term covers intercept cancellation (a errs by <= 6u(2|y0|+|a|)).
/// Ties: first pair (j, k) in lexicographic order with minimal computed loss. Refusals: see the table above; quantile_fit returns all seven: TauOutOfRange, Empty, LengthMismatch, NonFinite, TooLarge, OutOfRange, DegenerateX (all x equal).
#[rustfmt::skip]
pub fn quantile_fit(x: &[f64], y: &[f64], tau: f64) -> Result<(f64, f64), PinballError> {
    check_input(x, y, tau)?; check_domain(x)?; check_domain(y)?; let (j, k) = best_pair(x, y, tau).ok_or(PinballError::DegenerateX)?; Ok(line_through(x[j], y[j], x[k], y[k]))
}

#[rustfmt::skip]
fn check_input(x: &[f64], y: &[f64], tau: f64) -> Result<(), PinballError> { check_shapes(x.len(), y.len())?; check_tau(tau)?; check_finite(x, y)?; if x.len() > MAX_POINTS { Err(PinballError::TooLarge(x.len())) } else { Ok(()) } }

#[rustfmt::skip]
fn best_pair(x: &[f64], y: &[f64], tau: f64) -> Option<(usize, usize)> {
    let mut best: Option<(f64, usize, usize)> = None;
    for j in 0..x.len() { for k in j + 1..x.len() {
        if x[j] == x[k] { continue; }
        let loss = pair_loss(x, y, j, k, tau);
        if best.is_none_or(|(current, _, _)| loss.total_cmp(&current).is_lt()) { best = Some((loss, j, k)); }
    } }
    best.map(|(_, j, k)| (j, k))
}

/// Mean loss of the line through points j, k: r_i = (y_i - y_j) - (y_k - y_j) t_i, t_i = (x_i - x_j)/(x_k - x_j).
#[rustfmt::skip]
fn pair_loss(x: &[f64], y: &[f64], j: usize, k: usize, tau: f64) -> f64 {
    let (dx, dy) = (x[k] - x[j], y[k] - y[j]);
    let total: f64 = x.iter().zip(y).map(|(&xi, &yi)| pinball_term((yi - y[j]) - dy * ((xi - x[j]) / dx), tau)).sum();
    total / x.len() as f64
}

#[rustfmt::skip]
fn pinball_term(u: f64, tau: f64) -> f64 { if u >= 0.0 { tau * u } else { (tau - 1.0) * u } }

/// Rejects tau outside [1e-6, 1 - 1e-6] or NaN with `TauOutOfRange`.
#[rustfmt::skip]
fn check_tau(tau: f64) -> Result<(), PinballError> {
    if (1e-6..=1.0 - 1e-6).contains(&tau) { Ok(()) } else { Err(PinballError::TauOutOfRange(tau)) }
}

#[rustfmt::skip]
fn check_shapes(left: usize, right: usize) -> Result<(), PinballError> {
    match (left, right) {
        (l, r) if l != r => Err(PinballError::LengthMismatch { left: l, right: r }),
        (0, _) => Err(PinballError::Empty),
        _ => Ok(()),
    }
}

/// NaN or infinity in either slice is `NonFinite`.
#[rustfmt::skip]
fn check_finite(a: &[f64], b: &[f64]) -> Result<(), PinballError> {
    if a.iter().chain(b).all(|v| v.is_finite()) { Ok(()) } else { Err(PinballError::NonFinite) }
}

/// A value that is not 0 and not 1e-50 <= |v| <= 1e50 is `OutOfRange`.
#[rustfmt::skip]
fn check_domain(values: &[f64]) -> Result<(), PinballError> {
    let inside = |v: &f64| *v == 0.0 || (1e-50..=1e50).contains(&v.abs());
    if values.iter().all(inside) { Ok(()) } else { Err(PinballError::OutOfRange) }
}

fn line_through(x0: f64, y0: f64, x1: f64, y1: f64) -> (f64, f64) {
    let slope = (y1 - y0) / (x1 - x0);
    (y0 - slope * x0, slope)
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
        assert!(close(pinball_loss(&[1.0], &[0.0], 1.0 - 1e-6).unwrap(), 1.0 - 1e-6));
        assert_eq!(pinball_loss(&[4.0, -2.0], &[4.0, -2.0], 0.3), Ok(0.0));
        for tau in [0.0, 5e-324, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(pinball_loss(&[1.0], &[1.0], tau), Err(TauOutOfRange(_))));
        }
        assert_eq!(pinball_loss(&[], &[], 0.5).err(), Some(Empty));
        assert_eq!(pinball_loss(&[1.0], &[], 0.5).err(), Some(LengthMismatch { left: 1, right: 0 }));
        assert_eq!(pinball_loss(&[], &[], 1e-7).err(), Some(Empty));
        assert_eq!(pinball_loss(&[f64::NAN], &[0.0], 1e-7).err(), Some(TauOutOfRange(1e-7)));
        assert_eq!(pinball_loss(&[1.0, 2.0], &[1.0], 0.5).err(), Some(LengthMismatch { left: 2, right: 1 }));
        assert_eq!(pinball_loss(&[f64::NAN], &[1.0], 0.5).err(), Some(NonFinite));
        assert_eq!(pinball_loss(&[1e60], &[f64::NAN], 0.5).err(), Some(NonFinite));
        assert_eq!(pinball_loss(&[MAX], &[-MAX], 0.5).err(), Some(OutOfRange));
        assert_eq!(pinball_loss(&[MAX, MAX], &[0.0, 0.0], 0.9).err(), Some(OutOfRange));
        assert_eq!(pinball_loss(&[1.0], &[1e60], 0.5).err(), Some(OutOfRange));
    }

    #[test]
    fn exact_and_robust_fits() {
        assert_eq!(fit(&[0.0, 1.0, 2.0, 3.0], &[2.0, 5.0, 8.0, 11.0]), Ok((2.0, 3.0)));
        assert_eq!(quantile_fit(&[0.0, 1.0], &[0.0, 10.0], 0.9), Ok((0.0, 10.0)));
        let (a, b) = fit(&[0.0, 0.0, 1.0], &[0.0, 5.0, 1.0]).unwrap();
        assert!(close(a, 0.0) && close(b, 1.0));
        let (a, b) = fit(&[0.0, 1.0, 2.0, 3.0, 4.0], &[0.0, 1.0, 2.0, 3.0, 100.0]).unwrap();
        assert!(close(a, 0.0) && close(b, 1.0));
        // In-domain extremes: exact dyadic scalings of 1e50 and 1e-50, so the fit is exact.
        assert_eq!(fit(&[5e49, 1e50], &[2.5e49, 5e49]), Ok((0.0, 0.5)));
        assert_eq!(fit(&[2e-50, 4e-50], &[1e-50, 2e-50]), Ok((0.0, 0.5)));
        // Intercept cancellation: exact minimiser a = 0, b = 5/79 (79 * 239694875057440 = 5 * x0).
        // Bound 32 * 2 * u * (sum|y| + S_max), sum|y| = 479389750114890 and S_max ~ sum|y|.
        let (x, y) = ([3787179025907552.0, 3787179025907710.0], [239694875057440.0, 239694875057450.0]);
        let (a, b) = fit(&x, &y).unwrap();
        let yhat: Vec<f64> = x.iter().map(|&v| a + b * v).collect();
        let bound = 32.0 * 2.0 * f64::EPSILON * (479389750114890.0 + 479389750114890.0);
        assert!(close(b, 5.0 / 79.0) && pinball_loss(&y, &yhat, 0.5).unwrap() <= bound);
    }

    #[test]
    fn fit_refusals_and_bounds() {
        for tau in [0.0, 5e-324, 1e-7, 1.0 - 1e-7, 1.0, f64::NAN] {
            assert!(matches!(quantile_fit(&[0.0, 1.0, 3.0], &[0.0, 0.0, 1.0], tau), Err(TauOutOfRange(_))));
        }
        assert_eq!(quantile_fit(&[0.0, 1.0], &[0.0, 1.0], 1e-6), Ok((0.0, 1.0)));
        assert_eq!(quantile_fit(&[], &[], 1e-7).err(), Some(Empty));
        assert_eq!(quantile_fit(&[f64::NAN], &[0.0], 1e-7).err(), Some(TauOutOfRange(1e-7)));
        // 512 points, 511 of them at x = 0 (cheap): every pair line is y = x, first pair wins.
        let mut x512 = vec![0.0; MAX_POINTS - 1];
        x512.push(1.0);
        assert_eq!(fit(&x512, &x512), Ok((0.0, 1.0)));
        let x: Vec<f64> = (0..=MAX_POINTS).map(|i| i as f64 * 1e60).collect();
        let nan: Vec<f64> = (0..=MAX_POINTS).map(|i| if i == 0 { f64::NAN } else { i as f64 * 1e60 }).collect();
        let cases: [(&[f64], &[f64], PinballError); 19] = [
            (&[], &[], Empty),
            (&[1.0], &[], LengthMismatch { left: 1, right: 0 }),
            (&[0.0], &[0.0, 1.0], LengthMismatch { left: 1, right: 2 }),
            (&[f64::NEG_INFINITY, 0.0], &[0.0, 1.0], NonFinite),
            (&[0.0, 1.0], &[0.0, f64::NAN], NonFinite),
            (&[1e60, 0.0], &[0.0, f64::NAN], NonFinite),
            (&nan[..], &x[..], NonFinite),
            (&[2.0, 2.0], &[1.0, 3.0], DegenerateX),
            (&[1.0], &[1.0], DegenerateX),
            (&[2.0, 2.0], &[1e60, 0.0], OutOfRange),
            (&[-MAX, MAX], &[0.0, 0.0], OutOfRange),
            (&[0.0, 1.0], &[-MAX, MAX], OutOfRange),
            (&[MAX, MAX / 2.0], &[0.0, MAX], OutOfRange),
            (&[1.0, 2.0], &[-MAX / 2.0, MAX / 2.0], OutOfRange),
            (&[0.0, 1e300, 2e300], &[0.0, 1e-300, 2e-300], OutOfRange),
            (&[0.0, 1e-300, 1.0], &[0.0, 1e10, 1.0], OutOfRange),
            (&[1e-300, 0.0, 1e-300], &[0.0, 0.0, 1e10], OutOfRange),
            (&[0.0, 1e-300, 2e-300], &[0.0, 1e10, 1e10], OutOfRange),
            (&x[..], &x[..], TooLarge(MAX_POINTS + 1)),
        ];
        for (xs, ys, err) in cases { assert_eq!(fit(xs, ys).err(), Some(err)); }
    }
}

#[cfg(test)]
mod domain_edges {
    use super::*;

    #[test]
    fn domain_bounds_1e_minus_50_and_1e50_on_both_sides() {
        // Lower bound is inclusive: 1e-50 gives loss tau * 1e-50 = 0.5e-50 exactly.
        assert_eq!(pinball_loss(&[1e-50], &[0.0], 0.5), Ok(0.5 * 1e-50));
        assert_eq!(
            pinball_loss(&[0.99e-50], &[0.0], 0.5),
            Err(PinballError::OutOfRange)
        );
        // Upper bound is inclusive on both the observation and the prediction side.
        assert!(pinball_loss(&[1e50], &[0.0], 0.5).is_ok());
        assert!(pinball_loss(&[0.0], &[1e50], 0.5).is_ok());
        assert_eq!(
            pinball_loss(&[1.01e50], &[0.0], 0.5),
            Err(PinballError::OutOfRange)
        );
        assert_eq!(
            pinball_loss(&[0.0], &[1.01e50], 0.5),
            Err(PinballError::OutOfRange)
        );
    }
}
