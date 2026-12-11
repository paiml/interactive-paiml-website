//! N22 (`propensity-score-ipw-balance`), slice 1: input domain and inverse-probability
//! weights. Bad input returns an [`IpwError`]; nothing panics.
//!
//! Input domain: every weight and every nonzero value has magnitude in `[1e-100, 1e100]`
//! (a value may also be exactly 0). Why: a product `w * x` then lies in `[1e-200, 1e200]`,
//! far above the smallest normal f64 (about 2.2e-308), so it cannot underflow; a sum of
//! `n <= 1e6` such terms is at most `1e206`, far below `f64::MAX` (about 1.8e308), so it
//! cannot overflow. Later slices enforce this domain on their inputs.

const LO: f64 = 1e-100;
const HI: f64 = 1e100;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum IpwError {
    Empty,
    LengthMismatch {
        expected: usize,
        found: usize,
    },
    PropensityOutOfRange(f64),
    /// A weight outside `[1e-100, 1e100]`.
    OutOfRange(f64),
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
            if (LO..=HI).contains(&w) {
                Ok(w)
            } else {
                Err(IpwError::OutOfRange(w))
            }
        })
        .collect()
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
        // 1 / 5e-324 overflows to infinity, which is outside the domain.
        assert!(matches!(
            ipw_weights(&[5e-324], &[true]),
            Err(IpwError::OutOfRange(_))
        ));
        // 1 / 1e-101 = 1e101 is just outside the domain.
        assert!(matches!(
            ipw_weights(&[1e-101], &[true]),
            Err(IpwError::OutOfRange(_))
        ));
    }
}
