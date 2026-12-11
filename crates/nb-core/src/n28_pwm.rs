//! N28a (`position-weight-matrix-information-content`): information content of a PWM column
//! and the count-to-probability step (bases `A C G T`, pseudocount). Invalid input returns a
//! [`PwmError`]; no input panics.
//!
//! Domain: probabilities finite in `[0, 1]` summing to 1 within `1e-9` (zero contributes
//! zero, the `0 log 0 = 0` convention, declared on the input); counts `u32`, every column
//! summing to the same `n >= 1`; width 1 to 64; pseudocount finite in `0.001..=100`.
//!
//! Error precedence, ONE table (first row that holds is reported):
//!
//! | entry point | checks, in order |
//! |---|---|
//! | `counts_to_pwm` | `Empty`, `TooWide`, `PseudocountNotFinite`, `PseudocountOutOfRange`, `ZeroTotal` (column 0), `RaggedTotals` (first column differing from column 0) |
//! | `information_content` | `NonFinite`, `OutOfRange`, `NotNormalized` |
//!
//! Bound: for a column summing to 1, `information_content` is within `2^-49` of `2 - H`
//! (`H = -sum p log2 p`). Subnormal `p` is accepted: each term is within `2^-51 |term| + 2^-1075`
//! (`|log2 p| <= 1074`, so the product is finite), `H <= 2`, and Neumaier summation adds
//! `2^-52 H` plus second-order terms.
//! Count numerators are positive and at most `n + pseudocount`, which is at least `1.001`.

/// Failure of a PWM kernel. Each variant is produced only by the table row that names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PwmError {
    /// No columns (width 0).
    Empty,
    /// More than 64 columns.
    TooWide { width: usize },
    /// A probability is NaN or infinite.
    NonFinite,
    /// A probability is finite but outside `[0, 1]`.
    OutOfRange,
    /// The pseudocount is NaN or infinite.
    PseudocountNotFinite,
    /// The pseudocount is finite but outside `0.001..=100`.
    PseudocountOutOfRange,
    /// Column 0 sums to zero, so `n` would be zero.
    ZeroTotal,
    /// Column `column` sums to a different `n` from column 0.
    RaggedTotals { column: usize },
    /// The four probabilities do not sum to 1 within `1e-9`.
    NotNormalized,
}

pub const MAX_WIDTH: usize = 64;
const PSEUDO_MIN: f64 = 0.001;
const PSEUDO_MAX: f64 = 100.0;
const SUM_TOL: f64 = 1e-9;
const BACKGROUND: f64 = 0.25;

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

fn check_width(width: usize) -> Result<(), PwmError> {
    match width {
        0 => Err(PwmError::Empty),
        1..=MAX_WIDTH => Ok(()),
        _ => Err(PwmError::TooWide { width }),
    }
}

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

/// Information content `2 - H` (bits) of one column, floored at 0. `H >= 0` caps it at 2; an
/// in-tolerance sum can make it about -5.3e-10 (`[0.25 + 2.4e-10; 4]`), which the floor removes.
pub fn information_content(p: &[f64; 4]) -> Result<f64, PwmError> {
    check_probs(p)?;
    if (neumaier(p) - 1.0).abs() > SUM_TOL {
        return Err(PwmError::NotNormalized);
    }
    let terms: Vec<f64> = p
        .iter()
        .map(|&q| if q > 0.0 { -(q * q.log2()) } else { 0.0 })
        .collect();
    Ok((2.0 - neumaier(&terms)).max(0.0))
}

/// Count matrix to probabilities: `p = (count + pseudocount * 0.25) / (n + pseudocount)`.
pub fn counts_to_pwm(columns: &[[u32; 4]], pseudocount: f64) -> Result<Vec<[f64; 4]>, PwmError> {
    check_width(columns.len())?;
    if !pseudocount.is_finite() {
        return Err(PwmError::PseudocountNotFinite);
    }
    if !(PSEUDO_MIN..=PSEUDO_MAX).contains(&pseudocount) {
        return Err(PwmError::PseudocountOutOfRange);
    }
    let totals: Vec<u64> = columns
        .iter()
        .map(|c| c.iter().map(|&k| u64::from(k)).sum::<u64>())
        .collect();
    let n = totals.first().copied().unwrap_or_default();
    if n == 0 {
        return Err(PwmError::ZeroTotal);
    }
    if let Some(column) = totals.iter().position(|&t| t != n) {
        return Err(PwmError::RaggedTotals { column });
    }
    let denom = n as f64 + pseudocount;
    Ok(columns
        .iter()
        .map(|&c| c.map(|k| (f64::from(k) + pseudocount * BACKGROUND) / denom))
        .collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use PwmError as E;

    #[test]
    fn information_content_hand_values() {
        // H = 0.5*1 + 0.25*2 + 0.125*3 + 0.125*3 = 1.75 bits, so IC = 0.25.
        assert_eq!(information_content(&[0.5, 0.25, 0.125, 0.125]), Ok(0.25));
        // Uniform column: H = 2, IC = 0. Certain base: H = 0, IC = 2.
        assert_eq!(information_content(&[0.25; 4]), Ok(0.0));
        assert_eq!(information_content(&[1.0, 0.0, 0.0, 0.0]), Ok(2.0));
        // In-tolerance sum 1 + 9.6e-10: H ~ 2 + 4 * 2.4e-10 * (2 - 1/ln 2) = 2 + 5.3e-10.
        // So 2 - H ~ -5.3e-10 and the floor gives 0.
        assert_eq!(information_content(&[0.25 + 2.4e-10; 4]), Ok(0.0));
    }

    #[test]
    fn information_content_refusals() {
        assert_eq!(
            information_content(&[f64::NAN, 0.0, 0.5, 0.5]),
            Err(E::NonFinite)
        );
        let inf = [f64::INFINITY, -1.0, 0.0, 0.0];
        assert_eq!(information_content(&inf), Err(E::NonFinite));
        // Sums to 1, but 1.5 and -0.5 are outside [0, 1].
        assert_eq!(
            information_content(&[1.5, -0.5, 0.0, 0.0]),
            Err(E::OutOfRange)
        );
        assert_eq!(information_content(&[0.5; 4]), Err(E::NotNormalized));
    }

    #[test]
    fn counts_to_pwm_hand_values() {
        // (4,4,4,4), n = 16, pseudocount 4: (4 + 1) / (16 + 4) = 0.25 in every cell.
        assert_eq!(counts_to_pwm(&[[4, 4, 4, 4]], 4.0), Ok(vec![[0.25; 4]]));
        // (8,2,1,1), n = 12, denominator 16: 9/16, 3/16, 2/16, 2/16.
        let want = Ok(vec![[0.5625, 0.1875, 0.125, 0.125]]);
        assert_eq!(counts_to_pwm(&[[8, 2, 1, 1]], 4.0), want);
        assert!(counts_to_pwm(&[[4, 4, 4, 4]; 64], 4.0).is_ok());
    }

    #[test]
    fn counts_to_pwm_refusals_and_precedence() {
        assert_eq!(
            counts_to_pwm(&[[4; 4]; 65], 4.0),
            Err(E::TooWide { width: 65 })
        );
        assert_eq!(counts_to_pwm(&[], 4.0), Err(E::Empty));
        assert_eq!(
            counts_to_pwm(&[[4; 4]], f64::NAN),
            Err(E::PseudocountNotFinite)
        );
        assert_eq!(
            counts_to_pwm(&[[4; 4]], 0.0005),
            Err(E::PseudocountOutOfRange)
        );
        assert_eq!(
            counts_to_pwm(&[[4; 4]], 100.5),
            Err(E::PseudocountOutOfRange)
        );
        assert_eq!(counts_to_pwm(&[[0; 4]], 4.0), Err(E::ZeroTotal));
        let ragged = [[4, 4, 4, 4], [1, 1, 1, 0]];
        assert_eq!(
            counts_to_pwm(&ragged, 4.0),
            Err(E::RaggedTotals { column: 1 })
        );
        // Empty before a bad pseudocount; zero total before ragged.
        assert_eq!(counts_to_pwm(&[], f64::NAN), Err(E::Empty));
        let zero_first = [[0; 4], [1, 0, 0, 0]];
        assert_eq!(counts_to_pwm(&zero_first, 4.0), Err(E::ZeroTotal));
    }
}
