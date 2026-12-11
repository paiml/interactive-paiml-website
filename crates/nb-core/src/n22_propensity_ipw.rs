//! N22 (`propensity-score-ipw-balance`): inverse-probability weights from propensity
//! scores, weighted group means and the standardized mean difference (SMD) behind a
//! Love plot, computed before and after weighting.
//!
//! Treated units get weight `1 / p`, control units `1 / (1 - p)`. A propensity must lie
//! strictly inside (0, 1). Every input and intermediate value must be finite; any other
//! input returns an [`IpwError`] and never panics.
//!
//! SMD = (mean_t - mean_c) / sqrt((var_t + var_c) / 2), where each group mean and
//! variance is weighted (`sum w * (x - m)^2 / sum w`). For the "before" row pass
//! all-ones weights.

/// Refusal reasons; every public function returns one of these instead of panicking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    /// No units were supplied.
    Empty,
    /// Parallel inputs disagree in length (`found` is the length actually supplied).
    LengthMismatch { expected: usize, found: usize },
    /// A propensity is NaN or not strictly between 0 and 1.
    PropensityOutOfRange(f64),
    /// A weight is negative.
    NegativeWeight(f64),
    /// A value, weight or derived sum or ratio is NaN or infinite.
    NonFinite,
    /// A group has no positive total weight, so its mean is undefined.
    EmptyGroup,
    /// The pooled spread is zero, so the SMD is undefined.
    ZeroSpread,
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

/// Standardized mean difference of `values` between treated and control units under
/// `weights` (all ones for the unweighted "before" row).
pub fn smd(values: &[f64], treated: &[bool], weights: &[f64]) -> Result<f64, IpwError> {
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
    let (mt, mc) = (weighted_mean(&tx, &tw)?, weighted_mean(&cx, &cw)?);
    let pooled =
        finite(((weighted_var(&tx, &tw, mt)? + weighted_var(&cx, &cw, mc)?) / 2.0).sqrt())?;
    if pooled <= 0.0 {
        return Err(IpwError::ZeroSpread);
    }
    finite((mt - mc) / pooled)
}

fn finite(x: f64) -> Result<f64, IpwError> {
    if x.is_finite() {
        Ok(x)
    } else {
        Err(IpwError::NonFinite)
    }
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
    for &x in values {
        finite(x)?;
    }
    for &w in weights {
        finite(w)?;
        if w < 0.0 {
            return Err(IpwError::NegativeWeight(w));
        }
    }
    Ok(())
}

/// Weighted mean `sum w * x / sum w`; a group with no positive total weight is refused.
fn weighted_mean(xs: &[f64], ws: &[f64]) -> Result<f64, IpwError> {
    let (mut sw, mut swx) = (0.0, 0.0);
    for (&x, &w) in xs.iter().zip(ws) {
        sw += w;
        swx += w * x;
    }
    let (sw, swx) = (finite(sw)?, finite(swx)?);
    if sw <= 0.0 {
        return Err(IpwError::EmptyGroup);
    }
    finite(swx / sw)
}

/// Weighted population variance `sum w * (x - m)^2 / sum w` about the given mean.
fn weighted_var(xs: &[f64], ws: &[f64], mean: f64) -> Result<f64, IpwError> {
    let sw: f64 = ws.iter().sum();
    let ss = xs
        .iter()
        .zip(ws)
        .fold(0.0, |acc, (&x, &w)| acc + w * (x - mean) * (x - mean));
    finite(ss / sw)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-12
    }

    #[test]
    fn weights_are_inverse_probabilities() {
        let w = ipw_weights(&[0.5, 0.25, 0.8], &[true, false, true]).unwrap();
        assert!(close(w[0], 2.0) && close(w[1], 4.0 / 3.0) && close(w[2], 1.25));
    }

    #[test]
    fn weighted_mean_uses_weights() {
        let m = weighted_mean(&[1.0, 2.0, 3.0], &[1.0, 1.0, 2.0]).unwrap();
        assert!(close(m, 2.25));
    }

    #[test]
    fn unweighted_smd_matches_hand_value() {
        // Means 4 and 2, population variance 2/3 in each group: SMD = 2 / sqrt(2/3).
        let v = [3.0, 4.0, 5.0, 1.0, 2.0, 3.0];
        let t = [true, true, true, false, false, false];
        assert!(close(smd(&v, &t, &[1.0; 6]).unwrap(), 6f64.sqrt()));
    }

    #[test]
    fn weighting_moves_the_smd() {
        // Before: means 3.5 and 1.5, pooled sd 0.5, SMD 4.
        // After weights (1, 3) on the treated: mean 3.75, variance 0.1875.
        let v = [3.0, 4.0, 1.0, 2.0];
        let t = [true, true, false, false];
        assert!(close(smd(&v, &t, &[1.0; 4]).unwrap(), 4.0));
        let after = smd(&v, &t, &[1.0, 3.0, 1.0, 1.0]).unwrap();
        assert!(close(after, 2.25 / 0.21875f64.sqrt()));
    }

    #[test]
    fn weights_refuse_bad_propensities_and_lengths() {
        assert_eq!(ipw_weights(&[], &[]), Err(IpwError::Empty));
        assert_eq!(
            ipw_weights(&[0.5], &[true, false]),
            Err(IpwError::LengthMismatch {
                expected: 1,
                found: 2
            })
        );
        for p in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                ipw_weights(&[p], &[true]),
                Err(IpwError::PropensityOutOfRange(_))
            ));
        }
        // 1 / 5e-324 overflows to infinity.
        assert_eq!(ipw_weights(&[5e-324], &[true]), Err(IpwError::NonFinite));
    }

    #[test]
    fn smd_refuses_bad_shapes_values_and_weights() {
        let t = [true, false];
        assert_eq!(smd(&[], &[], &[]), Err(IpwError::Empty));
        assert_eq!(
            smd(&[1.0], &t, &[1.0]),
            Err(IpwError::LengthMismatch {
                expected: 1,
                found: 2
            })
        );
        assert_eq!(
            smd(&[1.0, 2.0], &t, &[1.0]),
            Err(IpwError::LengthMismatch {
                expected: 2,
                found: 1
            })
        );
        assert_eq!(
            smd(&[f64::NAN, 2.0], &t, &[1.0; 2]),
            Err(IpwError::NonFinite)
        );
        assert_eq!(
            smd(&[f64::INFINITY, 2.0], &t, &[1.0; 2]),
            Err(IpwError::NonFinite)
        );
        assert_eq!(
            smd(&[1.0, 2.0], &t, &[f64::NAN, 1.0]),
            Err(IpwError::NonFinite)
        );
        assert!(matches!(
            smd(&[1.0, 2.0], &t, &[-1.0, 1.0]),
            Err(IpwError::NegativeWeight(_))
        ));
    }

    #[test]
    fn smd_refuses_empty_or_flat_groups() {
        let t = [true, false];
        assert_eq!(
            smd(&[1.0, 2.0], &[true, true], &[1.0; 2]),
            Err(IpwError::EmptyGroup)
        );
        assert_eq!(smd(&[1.0, 2.0], &t, &[1.0, 0.0]), Err(IpwError::EmptyGroup));
        assert_eq!(smd(&[1.0, 1.0], &t, &[1.0; 2]), Err(IpwError::ZeroSpread));
    }

    #[test]
    fn near_max_inputs_refuse_instead_of_overflowing() {
        assert_eq!(
            weighted_mean(&[1.0, 1.0], &[f64::MAX, f64::MAX]),
            Err(IpwError::NonFinite)
        );
        assert_eq!(
            weighted_mean(&[f64::MAX, f64::MAX], &[1.0, 1.0]),
            Err(IpwError::NonFinite)
        );
        let v = [f64::MAX, 0.0, 0.0, 1.0];
        let t = [true, true, false, false];
        assert_eq!(smd(&v, &t, &[1.0; 4]), Err(IpwError::NonFinite));
    }
}
