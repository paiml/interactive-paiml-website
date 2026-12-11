//! N22 (`propensity-score-ipw-balance`): IPW weights, weighted means and the standardized
//! mean difference (SMD) for a Love plot. Bad input returns an [`IpwError`]; nothing panics.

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

/// SMD of `values` between treated and control under `weights` (all ones = "before" row).
pub fn smd(values: &[f64], treated: &[bool], weights: &[f64]) -> Result<f64, IpwError> {
    validate(values, treated, weights)?;
    let (mut tx, mut tw, mut cx, mut cw) = (vec![], vec![], vec![], vec![]);
    for ((&x, &t), &w) in values.iter().zip(treated).zip(weights) {
        if w <= 0.0 {
            continue;
        }
        let (xs, ws) = if t {
            (&mut tx, &mut tw)
        } else {
            (&mut cx, &mut cw)
        };
        xs.push(x);
        ws.push(w);
    }
    let (tw, cw) = (normalise(&tw), normalise(&cw));
    let (mt, mc) = (weighted_mean(&tx, &tw)?, weighted_mean(&cx, &cw)?);
    if is_constant(&tx) && is_constant(&cx) {
        return Err(IpwError::ZeroSpread);
    }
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
    values.iter().try_for_each(|&x| finite(x).map(drop))?;
    for &w in weights {
        if finite(w)? < 0.0 {
            return Err(IpwError::NegativeWeight(w));
        }
    }
    Ok(())
}

fn normalise(ws: &[f64]) -> Vec<f64> {
    let m = ws.iter().copied().fold(0.0, f64::max);
    ws.iter().map(|&w| w / m).collect()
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

fn weighted_mean(xs: &[f64], ws: &[f64]) -> Result<f64, IpwError> {
    let sw = finite(csum(ws.iter().copied()))?;
    let swx = finite(csum(xs.iter().zip(ws).map(|(&x, &w)| w * x)))?;
    if sw <= 0.0 {
        return Err(IpwError::EmptyGroup);
    }
    finite(swx / sw)
}

fn is_constant(xs: &[f64]) -> bool {
    xs.first().is_some_and(|&f| xs.iter().all(|&x| x == f))
}

fn max_dev(xs: &[f64], mean: f64) -> f64 {
    xs.iter().map(|&x| (x - mean).abs()).fold(0.0, f64::max)
}

fn weighted_var(xs: &[f64], ws: &[f64], mean: f64, scale: f64) -> Result<f64, IpwError> {
    let z = |x: f64| (x - mean) / scale;
    let terms = xs.iter().zip(ws).map(|(&x, &w)| w * z(x).powi(2));
    finite(csum(terms) / csum(ws.iter().copied()))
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
        for p in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                ipw_weights(&[p], &[true]),
                Err(IpwError::PropensityOutOfRange(_))
            ));
        }
        assert_eq!(ipw_weights(&[5e-324], &[true]), Err(IpwError::NonFinite));
    }

    #[test]
    fn smd_matches_hand_values_and_tiny_scales() {
        let v = [3.0, 4.0, 5.0, 1.0, 2.0, 3.0];
        let t = [true, true, true, false, false, false];
        assert!(close(smd(&v, &t, &[1.0; 6]).unwrap(), 6f64.sqrt()));
        // Weights (1, 3) on treated: means 3.75 and 1.5, variances 0.1875 and 0.25.
        let (v, t) = ([3.0, 4.0, 1.0, 2.0], [true, true, false, false]);
        let w = smd(&v, &t, &[1.0, 3.0, 1.0, 1.0]).unwrap();
        assert!(close(w, 2.25 / 0.21875f64.sqrt()));
        let u = [1e-170, 3e-170, 2e-170, 4e-170];
        assert!(close(smd(&u, &t, &[1e-170; 4]).unwrap(), -1.0));
    }

    #[test]
    fn smd_refuses_constant_and_flat_spread() {
        let t = [true, true, true, false, false];
        assert_eq!(smd(&[0.1; 5], &t, &[1.0; 5]), Err(IpwError::ZeroSpread));
        let t2 = [true, true, false, false];
        let (z, w) = ([0.0, 1.0, 5.0, 5.0], [1.0, 0.0, 1.0, 1.0]);
        assert_eq!(smd(&z, &t2, &w), Err(IpwError::ZeroSpread));
        let (z, w) = ([0.0, 1.0, 0.0, 1e-170], [5e-324, 1e300, 1.0, 1.0]);
        assert_eq!(smd(&z, &t2, &w), Err(IpwError::ZeroSpread));
    }

    #[test]
    fn smd_refuses_bad_inputs() {
        let t = [true, false];
        assert_eq!(smd(&[], &[], &[]), Err(IpwError::Empty));
        let e = smd(&[1.0], &t, &[1.0]).err();
        assert!(matches!(e, Some(IpwError::LengthMismatch { .. })));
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
    fn near_max_inputs_refuse_or_stay_finite() {
        let max = f64::MAX;
        let (v, w) = ([max, max], [1.0, 1.0]);
        assert_eq!(weighted_mean(&v, &w), Err(IpwError::NonFinite));
        let t = [true, true, false, false];
        let s = smd(&[max, 0.0, 0.0, 1.0], &t, &[1.0; 4]).unwrap();
        assert!(close(s, 2f64.sqrt()));
    }
}
