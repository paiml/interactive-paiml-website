//! N22 (`propensity-score-ipw-balance`), slice 1: inverse-probability weights and weighted
//! group means. Bad input returns an [`IpwError`]; nothing panics.
//!
//! Input domain: every weight and every nonzero value has magnitude in `[1e-100, 1e100]`
//! (a value may also be exactly 0), and there are at most `n = 1e6` units. Why this keeps
//! the arithmetic honest: each product `w * x` lies in `[1e-200, 1e200]`, far above the
//! smallest normal f64 (about 2.2e-308), so no product underflows; a sum of `n` such terms
//! is at most `1e206`, far below `f64::MAX` (about 1.8e308); a sum of weights lies in
//! `[1e-100, 1e106]`, so no group weight vanishes or overflows.

const LO: f64 = 1e-100;
const HI: f64 = 1e100;
const MAX_N: usize = 1_000_000;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    Empty,
    LengthMismatch {
        expected: usize,
        found: usize,
    },
    PropensityOutOfRange(f64),
    /// A weight or nonzero value outside `[1e-100, 1e100]`, or more than `1e6` units.
    OutOfRange(f64),
    NegativeWeight(f64),
    /// NaN or infinite input only.
    NonFinite,
    EmptyGroup,
}

/// Inverse-probability weights: `1 / p` for treated units, `1 / (1 - p)` for controls.
/// A weight outside `[1e-100, 1e100]` is refused with `OutOfRange`.
pub fn ipw_weights(propensity: &[f64], treated: &[bool]) -> Result<Vec<f64>, IpwError> {
    check_len(treated.len(), propensity.len())?;
    propensity
        .iter()
        .zip(treated)
        .map(|(&p, &t)| {
            if p.is_nan() || p <= 0.0 || p >= 1.0 {
                return Err(IpwError::PropensityOutOfRange(p));
            }
            let w = if t { 1.0 / p } else { 1.0 / (1.0 - p) };
            if in_domain(w) {
                Ok(w)
            } else {
                Err(IpwError::OutOfRange(w))
            }
        })
        .collect()
}

/// Weighted means of `values` for the (treated, control) groups under `weights`.
///
/// Error bound for each mean, with `u = 2^-53` and `n * u <= 1/4` (true for `n <= 1e6`):
/// `|result - true| <= 16 * n * u * sum(w * |x|) / sum(w)`. Sketch: each Neumaier sum has
/// absolute error at most about `3 n u` times its sum of absolute terms; the denominator is
/// at least half its exact value, and the final division adds `u` times the quotient.
pub fn weighted_group_means(
    values: &[f64],
    treated: &[bool],
    weights: &[f64],
) -> Result<(f64, f64), IpwError> {
    validate(values, treated, weights)?;
    let (mut tx, mut tw, mut cx, mut cw) = (vec![], vec![], vec![], vec![]);
    for ((&x, &t), &w) in values.iter().zip(treated).zip(weights) {
        let (xs, ws) = if t {
            (&mut tx, &mut tw)
        } else {
            (&mut cx, &mut cw)
        };
        xs.push(x);
        ws.push(w);
    }
    Ok((weighted_mean(&tx, &tw)?, weighted_mean(&cx, &cw)?))
}

fn in_domain(x: f64) -> bool {
    (LO..=HI).contains(&x)
}

fn finite(x: f64) -> Result<f64, IpwError> {
    x.is_finite().then_some(x).ok_or(IpwError::NonFinite)
}

fn check_len(found: usize, expected: usize) -> Result<(), IpwError> {
    if expected == 0 {
        Err(IpwError::Empty)
    } else if found != expected {
        Err(IpwError::LengthMismatch { expected, found })
    } else {
        Ok(())
    }
}

fn validate(values: &[f64], treated: &[bool], weights: &[f64]) -> Result<(), IpwError> {
    check_len(treated.len(), values.len())?;
    check_len(weights.len(), values.len())?;
    if values.len() > MAX_N {
        return Err(IpwError::OutOfRange(values.len() as f64));
    }
    for &x in values {
        finite(x)?;
        if x != 0.0 && !in_domain(x.abs()) {
            return Err(IpwError::OutOfRange(x));
        }
    }
    for &w in weights {
        if finite(w)? < 0.0 {
            return Err(IpwError::NegativeWeight(w));
        }
        if !in_domain(w) {
            return Err(IpwError::OutOfRange(w));
        }
    }
    Ok(())
}

/// Neumaier compensated sum, so long sums keep their low-order bits.
fn csum(terms: impl Iterator<Item = f64>) -> f64 {
    let (mut s, mut c) = (0.0, 0.0);
    for x in terms {
        let t = s + x;
        let (a, b) = if s.abs() >= x.abs() { (s, x) } else { (x, s) };
        c += (a - t) + b;
        s = t;
    }
    s + c
}

/// Mean of `xs` under `ws`. Inside the domain both sums are finite and `sum(w) >= 1e-100`.
fn weighted_mean(xs: &[f64], ws: &[f64]) -> Result<f64, IpwError> {
    if xs.is_empty() {
        return Err(IpwError::EmptyGroup);
    }
    let sw = csum(ws.iter().copied());
    Ok(csum(xs.iter().zip(ws).map(|(&x, &w)| w * x)) / sw)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Relative tolerance: an absolute one cannot tell 1e-100 from 0.
    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * b.abs()
    }

    #[test]
    fn weights_are_inverse_probabilities() {
        let w = ipw_weights(&[0.5, 0.25, 0.8], &[true, false, true]).unwrap();
        assert!(close(w[0], 2.0) && close(w[1], 4.0 / 3.0) && close(w[2], 1.25));
        assert_eq!(ipw_weights(&[], &[]), Err(IpwError::Empty));
        for p in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                ipw_weights(&[p], &[true]),
                Err(IpwError::PropensityOutOfRange(_))
            ));
        }
        // 1 / 5e-324 overflows to infinity, which is outside the domain.
        assert!(matches!(
            ipw_weights(&[5e-324], &[true]),
            Err(IpwError::OutOfRange(_))
        ));
    }

    #[test]
    fn group_means_hand_values() {
        let (v, t) = ([3.0, 4.0, 1.0, 2.0], [true, true, false, false]);
        let (mt, mc) = weighted_group_means(&v, &t, &[1.0; 4]).unwrap();
        assert!(close(mt, 3.5) && close(mc, 1.5));
        // Treated weights (1, 3): (3 + 3 * 4) / 4 = 3.75.
        let (mt, mc) = weighted_group_means(&v, &t, &[1.0, 3.0, 1.0, 1.0]).unwrap();
        assert!(close(mt, 3.75) && close(mc, 1.5));
        assert!(close(csum([1e16, 1.0, -1e16].into_iter()), 1.0));
    }

    #[test]
    fn extremes_inside_the_domain_stay_exact() {
        let t = [true, true, false, false];
        // Treated: (1e-100 * 2e100 + 3e-100 * 4e100) / (4e-100) = 14 / 4e-100 = 3.5e100.
        // Control: (1e-100 * 1e100 * 2) / (2e-100) = 2 / 2e-100 = 1e100.
        let w = [1e-100, 3e-100, 1e-100, 1e-100];
        let (mt, mc) = weighted_group_means(&[2e100, 4e100, 1e100, 1e100], &t, &w).unwrap();
        assert!(close(mt, 3.5e100) && close(mc, 1e100));
        // Treated: (1e100 + 0) / 2 = 5e99. Control: (0 + 1) / 2 = 0.5.
        let (mt, mc) = weighted_group_means(&[1e100, 0.0, 0.0, 1.0], &t, &[1.0; 4]).unwrap();
        assert!(close(mt, 5e99) && close(mc, 0.5));
    }

    #[test]
    fn outside_the_domain_is_refused() {
        let t = [true, true, false, false];
        // Former underflow inputs (weights 1e-300, values 1e300): refused, not Ok((0, 1)).
        let r5 = weighted_group_means(
            &[0.0, 1e300, 1.0],
            &[true, true, false],
            &[1e300, 1e-300, 1.0],
        );
        assert!(matches!(r5, Err(IpwError::OutOfRange(_))));
        let tiny = [1e-170, 3e-170, 2e-170, 4e-170];
        assert!(matches!(
            weighted_group_means(&tiny, &t, &[1e-170; 4]),
            Err(IpwError::OutOfRange(_))
        ));
        // Former MAX input: the true treated mean is MAX, but the value is outside the domain.
        let big = [f64::MAX, f64::MAX, 1.0, 1.0];
        assert_eq!(
            weighted_group_means(&big, &t, &[1.0; 4]),
            Err(IpwError::OutOfRange(f64::MAX))
        );
        assert_eq!(
            weighted_group_means(&[1.0, 2.0, 3.0, 4.0], &t, &[0.0, 0.0, 1.0, 1.0]),
            Err(IpwError::OutOfRange(0.0))
        );
        // A group with no units is empty.
        assert_eq!(
            weighted_group_means(&[1.0, 2.0], &[false, false], &[1.0, 1.0]),
            Err(IpwError::EmptyGroup)
        );
        // More than 1e6 units is refused before any sum.
        let n = MAX_N + 1;
        let (v, t, w) = (vec![1.0; n], vec![true; n], vec![1.0; n]);
        assert_eq!(
            weighted_group_means(&v, &t, &w),
            Err(IpwError::OutOfRange(n as f64))
        );
    }

    #[test]
    fn group_means_refuse_bad_inputs() {
        let t = [true, false];
        assert_eq!(weighted_group_means(&[], &[], &[]), Err(IpwError::Empty));
        assert!(matches!(
            weighted_group_means(&[1.0], &t, &[1.0]),
            Err(IpwError::LengthMismatch { .. })
        ));
        let cases = [
            ([f64::NAN, 2.0], [1.0, 1.0], IpwError::NonFinite),
            ([f64::INFINITY, 2.0], [1.0, 1.0], IpwError::NonFinite),
            ([1.0, 2.0], [f64::NAN, 1.0], IpwError::NonFinite),
            ([1.0, 2.0], [-1.0, 1.0], IpwError::NegativeWeight(-1.0)),
            ([5e-101, 2.0], [1.0, 1.0], IpwError::OutOfRange(5e-101)),
            ([1.0, 2.0], [1e101, 1.0], IpwError::OutOfRange(1e101)),
        ];
        for (v, w, e) in cases {
            assert_eq!(weighted_group_means(&v, &t, &w), Err(e));
        }
    }
}
