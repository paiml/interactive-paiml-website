//! N22 (`propensity-score-ipw-balance`): inverse-probability weights, weighted group
//! means and the standardized mean difference (SMD) for a Love plot, before and after
//! weighting. Treated units weigh `1 / p`, controls `1 / (1 - p)`; propensities must lie
//! strictly inside (0, 1). Every value and intermediate must be finite, else an
//! [`IpwError`] is returned: never a panic.

/// Refusal reasons returned instead of panicking.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    Empty,
    LengthMismatch { expected: usize, found: usize },
    PropensityOutOfRange(f64),
    NegativeWeight(f64),
    NonFinite,
    EmptyGroup,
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
    let var = weighted_var(&tx, &tw, mt)? + weighted_var(&cx, &cw, mc)?;
    let pooled = finite((var / 2.0).sqrt())?;
    if pooled <= 0.0 {
        return Err(IpwError::ZeroSpread);
    }
    finite((mt - mc) / pooled)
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
        assert_eq!(ipw_weights(&[], &[]), Err(IpwError::Empty));
        for p in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            let e = ipw_weights(&[p], &[true]).err();
            assert!(matches!(e, Some(IpwError::PropensityOutOfRange(_))));
        }
        // 1 / 5e-324 overflows to infinity.
        assert_eq!(ipw_weights(&[5e-324], &[true]), Err(IpwError::NonFinite));
    }

    #[test]
    fn smd_matches_hand_values() {
        // Means 4 and 2, population variance 2/3 each: SMD = 2 / sqrt(2/3).
        let v = [3.0, 4.0, 5.0, 1.0, 2.0, 3.0];
        let t = [true, true, true, false, false, false];
        assert!(close(smd(&v, &t, &[1.0; 6]).unwrap(), 6f64.sqrt()));
        // Treated weights (1, 3): mean 3.75, variance 0.1875; control mean 1.5, variance 0.25.
        let (v, t) = ([3.0, 4.0, 1.0, 2.0], [true, true, false, false]);
        assert!(close(smd(&v, &t, &[1.0; 4]).unwrap(), 4.0));
        assert!(close(
            smd(&v, &t, &[1.0, 3.0, 1.0, 1.0]).unwrap(),
            2.25 / 0.21875f64.sqrt()
        ));
    }

    #[test]
    fn smd_refuses_bad_inputs() {
        let t = [true, false];
        assert_eq!(smd(&[], &[], &[]), Err(IpwError::Empty));
        assert!(matches!(
            smd(&[1.0], &t, &[1.0]),
            Err(IpwError::LengthMismatch { .. })
        ));
        for v in [f64::NAN, f64::INFINITY] {
            assert_eq!(smd(&[v, 2.0], &t, &[1.0; 2]), Err(IpwError::NonFinite));
        }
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
        let max = f64::MAX;
        assert_eq!(
            weighted_mean(&[1.0, 1.0], &[max, max]),
            Err(IpwError::NonFinite)
        );
        assert_eq!(
            weighted_mean(&[max, max], &[1.0, 1.0]),
            Err(IpwError::NonFinite)
        );
        let t = [true, true, false, false];
        assert_eq!(
            smd(&[max, 0.0, 0.0, 1.0], &t, &[1.0; 4]),
            Err(IpwError::NonFinite)
        );
    }
}
