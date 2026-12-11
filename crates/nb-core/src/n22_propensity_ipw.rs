//! N22 (`propensity-score-ipw-balance`), part 1: inverse-probability weights. Bad input
//! returns an [`IpwError`]; nothing panics.
//!
//! Domain: a propensity is in (0, 1). A treated propensity is at least `1e-100`, so its
//! weight `1/p` is at most `1e100 (1 + 2^-52)`. Control weights `1/(1-p)` lie in `[1, 2^53]`.
//!
//! Precedence, first match wins:
//!
//! | # | check | error |
//! |---|-------|-------|
//! | 1 | the two slices differ in length | `LengthMismatch` |
//! | 2 | the slices are empty | `Empty` |
//! | 3 | a propensity is NaN or not in (0, 1); first in order | `PropensityOutOfRange` |
//! | 4 | a treated propensity is below `1e-100`; first in order | `OutOfRange` |

const LO: f64 = 1e-100;

/// Errors; see the precedence table in the module doc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    /// The slices are empty.
    Empty,
    /// The slices differ in length; `expected` is the propensity length.
    LengthMismatch { expected: usize, found: usize },
    /// A propensity that is NaN or not in (0, 1).
    PropensityOutOfRange(f64),
    /// A treated propensity below `1e-100`.
    OutOfRange(f64),
}

/// Inverse-probability weights: `1 / p` for treated units, `1 / (1 - p)` for controls.
pub fn ipw_weights(propensity: &[f64], treated: &[bool]) -> Result<Vec<f64>, IpwError> {
    check_len(propensity.len(), treated.len())?;
    if propensity.is_empty() {
        return Err(IpwError::Empty);
    }
    if let Some(&p) = propensity.iter().find(|&&p| !is_prob(p)) {
        return Err(IpwError::PropensityOutOfRange(p));
    }
    if let Some((&p, _)) = propensity.iter().zip(treated).find(|&(&p, &t)| t && p < LO) {
        return Err(IpwError::OutOfRange(p));
    }
    let inv = |p: f64, t: bool| if t { 1.0 / p } else { 1.0 / (1.0 - p) };
    Ok(propensity
        .iter()
        .zip(treated)
        .map(|(&p, &t)| inv(p, t))
        .collect())
}

fn is_prob(p: f64) -> bool {
    p > 0.0 && p < 1.0
}

fn check_len(expected: usize, found: usize) -> Result<(), IpwError> {
    if expected == found {
        Ok(())
    } else {
        Err(IpwError::LengthMismatch { expected, found })
    }
}

#[cfg(test)]
mod tests {
    use super::IpwError::*;
    use super::*;

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() <= 1e-12 * b.abs() // relative: an absolute tolerance cannot tell 1e-100 from 0
    }

    #[test]
    fn weights_and_propensity_refusals() {
        let w = ipw_weights(&[0.5, 0.25, 0.8], &[true, false, true]).unwrap();
        assert!(close(w[0], 2.0) && close(w[1], 4.0 / 3.0) && close(w[2], 1.25));
        let lm = |expected, found| Err(LengthMismatch { expected, found });
        assert_eq!(ipw_weights(&[], &[]), Err(Empty));
        assert_eq!(ipw_weights(&[], &[true]), lm(0, 1));
        assert_eq!(ipw_weights(&[0.5], &[true, false]), lm(1, 2));
        for p in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                ipw_weights(&[p], &[false]),
                Err(PropensityOutOfRange(_))
            ));
        }
        // 9.999999999999999e-101 is the f64 just below 1e-100.
        for p in [5e-324, 1e-101, 9.999999999999999e-101] {
            assert!(matches!(ipw_weights(&[p], &[true]), Err(OutOfRange(_))));
        }
        // Row 3 beats row 4: 1.5 is refused after a tiny treated p.
        assert_eq!(
            ipw_weights(&[1e-101, 1.5], &[true, true]),
            Err(PropensityOutOfRange(1.5))
        );
        // Treated 1e-100 gives 1e100; control 1 - 2^-53 gives 2^53 (1 - p is exact); 1e-101 gives 1.
        assert!(close(ipw_weights(&[1e-100], &[true]).unwrap()[0], 1e100));
        let c = ipw_weights(&[1.0 - f64::EPSILON / 2.0, 1e-101], &[false, false]).unwrap();
        assert!(close(c[0], 9_007_199_254_740_992.0) && close(c[1], 1.0));
    }
}
