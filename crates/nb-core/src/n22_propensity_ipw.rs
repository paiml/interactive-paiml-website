//! N22 (`propensity-score-ipw-balance`), slice 1: inverse-probability weights and weighted
//! group means. Bad input returns an [`IpwError`]; nothing panics.

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    Empty,
    LengthMismatch { expected: usize, found: usize },
    PropensityOutOfRange(f64),
    NegativeWeight(f64),
    NonFinite,
    EmptyGroup,
}

/// Inverse-probability weights: `1 / p` for treated units, `1 / (1 - p)` for controls.
pub fn ipw_weights(propensity: &[f64], treated: &[bool]) -> Result<Vec<f64>, IpwError> {
    check_len(treated.len(), propensity.len())?;
    propensity
        .iter()
        .zip(treated)
        .map(|(&p, &t)| {
            if p.is_nan() || p <= 0.0 || p >= 1.0 {
                return Err(IpwError::PropensityOutOfRange(p));
            }
            finite(if t { 1.0 / p } else { 1.0 / (1.0 - p) })
        })
        .collect()
}

/// Weighted means of `values` for the (treated, control) groups under `weights`.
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
    values.iter().try_for_each(|&x| finite(x).map(drop))?;
    for &w in weights {
        if finite(w)? < 0.0 {
            return Err(IpwError::NegativeWeight(w));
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

/// Mean with weights scaled so the largest is 1: sums stay in range, so `w * x` cannot
/// underflow to a silent zero.
fn weighted_mean(xs: &[f64], ws: &[f64]) -> Result<f64, IpwError> {
    let m = ws.iter().copied().fold(0.0, f64::max);
    if m <= 0.0 {
        return Err(IpwError::EmptyGroup);
    }
    let w: Vec<f64> = ws.iter().map(|&w| w / m).collect();
    let sw = finite(csum(w.iter().copied()))?;
    let swx = finite(csum(xs.iter().zip(&w).map(|(&x, &w)| w * x)))?;
    finite(swx / sw)
}

#[cfg(test)]
mod tests {
    use super::*;

    // Relative tolerance: an absolute one cannot tell 2e-170 from 0.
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
        assert_eq!(ipw_weights(&[5e-324], &[true]), Err(IpwError::NonFinite));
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
    fn tiny_and_huge_scales_stay_exact() {
        let t = [true, true, false, false];
        // w * x underflows unscaled (1e-170 * 1e-170); scaled weights keep the means.
        let (mt, mc) =
            weighted_group_means(&[1e-170, 3e-170, 2e-170, 4e-170], &t, &[1e-170; 4]).unwrap();
        assert!(close(mt, 2e-170) && close(mc, 3e-170));
        let (mt, mc) = weighted_group_means(&[f64::MAX, 0.0, 0.0, 1.0], &t, &[1.0; 4]).unwrap();
        assert!(close(mt, f64::MAX / 2.0) && close(mc, 0.5));
        // Sum of treated values overflows: refused, not wrapped.
        let big = [f64::MAX, f64::MAX, 1.0, 1.0];
        assert_eq!(
            weighted_group_means(&big, &t, &[1.0; 4]),
            Err(IpwError::NonFinite)
        );
        // Zero weight on every treated unit: the group is empty.
        assert_eq!(
            weighted_group_means(&[1.0, 2.0, 3.0, 4.0], &t, &[0.0, 0.0, 1.0, 1.0]),
            Err(IpwError::EmptyGroup)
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
            ([1.0, 2.0], [1.0, 0.0], IpwError::EmptyGroup),
        ];
        for (v, w, e) in cases {
            assert_eq!(weighted_group_means(&v, &t, &w), Err(e));
        }
    }
}
