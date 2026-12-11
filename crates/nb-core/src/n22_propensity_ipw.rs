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
    if is_constant(&tx) && is_constant(&cx) {
        return Err(IpwError::ZeroSpread);
    }
    // Deviations are measured in units of `scale`, so tiny-scale data keeps its spread.
    let scale = finite(max_dev(&tx, mt).max(max_dev(&cx, mc)))?;
    let var = weighted_var(&tx, &tw, mt, scale)? + weighted_var(&cx, &cw, mc, scale)?;
    let pooled = finite((var / 2.0).sqrt())?;
    if pooled <= 0.0 {
        return Err(IpwError::ZeroSpread);
    }
    finite(((mt - mc) / scale) / pooled)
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

/// True when every value equals the first one exactly; an empty group is not constant.
fn is_constant(xs: &[f64]) -> bool {
    xs.first().is_some_and(|&f| xs.iter().all(|&x| x == f))
}

/// Largest absolute deviation of any value from `mean`.
fn max_dev(xs: &[f64], mean: f64) -> f64 {
    xs.iter().map(|&x| (x - mean).abs()).fold(0.0, f64::max)
}

/// Weighted population variance `sum w * z^2 / sum w` of deviations `z = (x - m) / scale`.
fn weighted_var(xs: &[f64], ws: &[f64], mean: f64, scale: f64) -> Result<f64, IpwError> {
    let sw: f64 = ws.iter().sum();
    let ss = xs.iter().zip(ws).fold(0.0, |acc, (&x, &w)| {
        let z = (x - mean) / scale;
        acc + w * z * z
    });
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
    fn smd_keeps_tiny_scale_spread() {
        // Squared deviations of 1e-300 underflow; scaling by the max deviation keeps them.
        let v = [3e-300, 4e-300, 5e-300, 1e-300, 2e-300, 3e-300];
        let t = [true, true, true, false, false, false];
        assert!(close(smd(&v, &t, &[1.0; 6]).unwrap(), 6f64.sqrt()));
    }

    #[test]
    fn smd_refuses_constant_and_flat_spread() {
        let t = [true, true, true, false, false];
        // Rounding noise in the treated mean must not pass as spread.
        assert_eq!(smd(&[0.1; 5], &t, &[1.0; 5]), Err(IpwError::ZeroSpread));
        // Treated effective spread is zero (its only deviating point has weight 0).
        let v = [0.0, 1.0, 5.0, 5.0];
        assert_eq!(
            smd(&v, &[true, true, false, false], &[1.0, 0.0, 1.0, 1.0]),
            Err(IpwError::ZeroSpread)
        );
    }

    #[test]
    fn smd_refuses_bad_inputs() {
        let t = [true, false];
        assert_eq!(smd(&[], &[], &[]), Err(IpwError::Empty));
        assert!(matches!(
            smd(&[1.0], &t, &[1.0]),
            Err(IpwError::LengthMismatch { .. })
        ));
        let cases = [
            ([f64::NAN, 2.0], [1.0, 1.0], IpwError::NonFinite),
            ([f64::INFINITY, 2.0], [1.0, 1.0], IpwError::NonFinite),
            ([1.0, 2.0], [f64::NAN, 1.0], IpwError::NonFinite),
            ([1.0, 2.0], [-1.0, 1.0], IpwError::NegativeWeight(-1.0)),
            ([1.0, 2.0], [1.0, 0.0], IpwError::EmptyGroup),
            ([1.0, 1.0], [1.0, 1.0], IpwError::ZeroSpread),
        ];
        for (v, w, e) in cases {
            assert_eq!(smd(&v, &t, &w), Err(e));
        }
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
        // Deviations are scaled by the max deviation, so this stays finite: SMD is 1 - 1/max.
        assert!(close(
            smd(&[max, 0.0, 0.0, 1.0], &t, &[1.0; 4]).unwrap(),
            1.0
        ));
    }
}
