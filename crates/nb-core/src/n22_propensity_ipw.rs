//! N22 (`propensity-score-ipw-balance`), slice 1: input domain and inverse-probability
//! weights. Bad input returns an [`IpwError`]; nothing panics.
//!
//! Input domain: a treated propensity must be at least `1e-100` (checked on `p` itself), so
//! its weight `1/p` is at most `1e100 * (1 + 2^-52)`, i.e. `1e100` up to one rounding.
//! Control weights `1/(1-p)` lie in `[1, 2^53]` for every accepted `p`, because the f64
//! `1.0 - p` is at least `2^-53` for every `p < 1`. Why the bound: with weights and values in
//! `[1e-100, 1e100]`, a product `w * x` stays far above the smallest normal f64 (about
//! 2.2e-308), so it cannot underflow. Later slices enforce the value domain.

const LO: f64 = 1e-100;

/// Errors. Checks run in this order; the first failing check wins:
/// 1. Lengths differ: `LengthMismatch`, with `expected` = propensity length and `found` =
///    treated length.
/// 2. Both slices empty: `Empty`.
/// 3. Then each propensity in slice order, stopping at the first failure. A propensity that is
///    NaN, infinite, or not strictly inside (0, 1) (so 0 and 1 too) gives
///    `PropensityOutOfRange`. A valid treated propensity below `1e-100` (weight `1/p` above
///    `1e100`) gives `OutOfRange`. Control propensities never reach `OutOfRange`: for every
///    f64 `p` in (0, 1), `1 - p >= 2^-53`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    /// Both slices are empty.
    Empty,
    /// The propensity and treated slices differ in length (`expected` = propensity length,
    /// `found` = treated length).
    LengthMismatch { expected: usize, found: usize },
    /// Some propensity is NaN, infinite, or not strictly inside (0, 1).
    PropensityOutOfRange(f64),
    /// Some valid treated propensity is below `1e-100`; its weight would leave the domain.
    OutOfRange(f64),
}

/// Inverse-probability weights: `1 / p` for treated units, `1 / (1 - p)` for controls.
/// Errors are documented on [`IpwError`].
pub fn ipw_weights(propensity: &[f64], treated: &[bool]) -> Result<Vec<f64>, IpwError> {
    check_len(propensity, treated)?;
    propensity
        .iter()
        .zip(treated)
        .map(|(&p, &t)| {
            if p.is_nan() || p <= 0.0 || p >= 1.0 {
                return Err(IpwError::PropensityOutOfRange(p));
            }
            if t && p < LO {
                return Err(IpwError::OutOfRange(p));
            }
            Ok(if t { 1.0 / p } else { 1.0 / (1.0 - p) })
        })
        .collect()
}

fn check_len(propensity: &[f64], treated: &[bool]) -> Result<(), IpwError> {
    if propensity.len() != treated.len() {
        Err(IpwError::LengthMismatch {
            expected: propensity.len(),
            found: treated.len(),
        })
    } else if propensity.is_empty() {
        Err(IpwError::Empty)
    } else {
        Ok(())
    }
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
    }

    #[test]
    fn bad_inputs_are_refused() {
        assert_eq!(ipw_weights(&[], &[]), Err(IpwError::Empty));
        // expected = propensity length, found = treated length.
        assert_eq!(
            ipw_weights(&[], &[true]),
            Err(IpwError::LengthMismatch {
                expected: 0,
                found: 1
            })
        );
        assert_eq!(
            ipw_weights(&[0.5], &[]),
            Err(IpwError::LengthMismatch {
                expected: 1,
                found: 0
            })
        );
        assert_eq!(
            ipw_weights(&[0.5], &[true, false]),
            Err(IpwError::LengthMismatch {
                expected: 1,
                found: 2
            })
        );
        // Not strictly inside (0, 1): PropensityOutOfRange, on either side.
        for p in [0.0, 1.0, -0.1, 1.5, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                ipw_weights(&[p], &[true]),
                Err(IpwError::PropensityOutOfRange(_))
            ));
            assert!(matches!(
                ipw_weights(&[p], &[false]),
                Err(IpwError::PropensityOutOfRange(_))
            ));
        }
        // Valid but treated p below 1e-100: OutOfRange (9.999999999999999e-101 is the f64
        // just below 1e-100).
        for p in [5e-324, 1e-101, 9.999999999999999e-101] {
            assert!(matches!(
                ipw_weights(&[p], &[true]),
                Err(IpwError::OutOfRange(_))
            ));
        }
    }

    #[test]
    fn domain_edges_on_both_sides() {
        // Treated: p = 1e-100 is accepted; 1/p is 1e100 up to one rounding.
        let t = ipw_weights(&[1e-100], &[true]).unwrap();
        assert!(close(t[0], 1e100));
        // Control: the closest accepted p to 1 is 1 - 2^-53. Then 1 - p = 2^-53 exactly
        // (Sterbenz), so the weight is 2^53 = 9007199254740992. No control p is refused.
        let c = ipw_weights(&[1.0 - f64::EPSILON / 2.0], &[false]).unwrap();
        assert!(close(c[0], 9_007_199_254_740_992.0));
        // Control p = 1e-101 is valid; 1 / (1 - 1e-101) rounds to 1.
        let small = ipw_weights(&[1e-101], &[false]).unwrap();
        assert!(close(small[0], 1.0));
    }
}
