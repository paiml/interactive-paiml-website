//! N28a (`position-weight-matrix-information-content`): information content of one PWM
//! column. Invalid input returns a [`PwmError`]; no input panics.
//!
//! Declared domain: four probabilities, each finite in `[0, 1]`, summing to 1 within `1e-9`.
//! A zero probability contributes zero (the `0 log 0 = 0` convention, declared on the input).
//!
//! Error precedence, ONE table (the first row that holds is reported):
//!
//! | entry point | checks, in order |
//! |---|---|
//! | `information_content` | `NonFinite` (any value), `OutOfRange` (any value), `NotNormalized` |
//!
//! Error bound: for a column summing to 1 exactly, `information_content` is within `2^-49`
//! of `2 - H`, `H = -sum p log2 p` on the given probabilities. Each `log2` has relative error
//! at most `2^-52` and each product adds `2^-53`; `H <= 2`; Neumaier summation of the four
//! terms adds at most `2^-52 H` plus a term below `2^-100`.
//!
//! Normal range: each `p log2 p` is finite for `p` in `[0, 1]` because `|log2 p| <= 1074`;
//! for subnormal `p` it loses precision only below `2^-1022` absolute. The log argument is
//! only taken when `p > 0`.

/// Failure of an information content kernel. Each variant is produced only by the row
/// of the table that names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PwmError {
    /// A probability is NaN or infinite.
    NonFinite,
    /// A probability is finite but outside `[0, 1]`.
    OutOfRange,
    /// The four probabilities do not sum to 1 within `1e-9`.
    NotNormalized,
}

const SUM_TOL: f64 = 1e-9;

/// Neumaier compensated sum: keeps the low-order bits that naive summation loses.
fn neumaier(xs: &[f64]) -> f64 {
    let (mut sum, mut comp) = (0.0_f64, 0.0_f64);
    for &x in xs {
        let t = sum + x;
        comp += if sum.abs() >= x.abs() {
            (sum - t) + x
        } else {
            (x - t) + sum
        };
        sum = t;
    }
    sum + comp
}

/// Non-finite is checked over all values before the range check.
fn check_probs(ps: &[f64]) -> Result<(), PwmError> {
    if ps.iter().any(|p| !p.is_finite()) {
        return Err(PwmError::NonFinite);
    }
    if ps.iter().all(|p| (0.0..=1.0).contains(p)) {
        Ok(())
    } else {
        Err(PwmError::OutOfRange)
    }
}

/// Information content `2 - H` (bits) of one column, `H` the Shannon entropy of the four
/// probabilities. The result is clamped to `[0, 2]`: the exact value lies there for a column
/// summing to 1, so the clamp removes only rounding and the at most `1e-9` sum excess.
pub fn information_content(p: &[f64; 4]) -> Result<f64, PwmError> {
    check_probs(p)?;
    if (neumaier(p) - 1.0).abs() > SUM_TOL {
        return Err(PwmError::NotNormalized);
    }
    let terms: Vec<f64> = p
        .iter()
        .map(|&q| if q > 0.0 { -(q * q.log2()) } else { 0.0 })
        .collect();
    Ok((2.0 - neumaier(&terms)).clamp(0.0, 2.0))
}

#[cfg(test)]
mod tests {
    use super::*;
    use PwmError as E;

    #[test]
    fn information_content_hand_values() {
        // H = 0.5*1 + 0.25*2 + 0.125*3 + 0.125*3 = 1.75 bits, so IC = 0.25.
        assert_eq!(information_content(&[0.5, 0.25, 0.125, 0.125]), Ok(0.25));
        // Uniform column: H = 2, IC = 0.
        assert_eq!(information_content(&[0.25; 4]), Ok(0.0));
        // Certain base: H = 0, IC = 2.
        assert_eq!(information_content(&[1.0, 0.0, 0.0, 0.0]), Ok(2.0));
    }

    #[test]
    fn information_content_refusals() {
        assert_eq!(
            information_content(&[f64::NAN, 0.0, 0.5, 0.5]),
            Err(E::NonFinite)
        );
        // Non-finite is refused before the out-of-range -1.
        assert_eq!(
            information_content(&[f64::INFINITY, -1.0, 0.0, 0.0]),
            Err(E::NonFinite)
        );
        // Sums to 1, but 1.5 and -0.5 are outside [0, 1].
        assert_eq!(
            information_content(&[1.5, -0.5, 0.0, 0.0]),
            Err(E::OutOfRange)
        );
        assert_eq!(information_content(&[0.5; 4]), Err(E::NotNormalized));
    }
}
