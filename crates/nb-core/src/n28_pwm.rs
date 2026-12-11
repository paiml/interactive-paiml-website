//! N28a (`position-weight-matrix-information-content`): the position weight matrix (PWM)
//! kernel of N28. Columns hold probabilities over the bases `A C G T` (uniform background
//! 0.25): information content of a column, count-to-probability with a pseudocount, the
//! log-odds of one cell, and the window score of a scanned sequence. Invalid input returns a
//! [`PwmError`]; no input panics.
//!
//! Declared domain
//! - width 1 to 64 columns, for a PWM and for a scanned window of the same width.
//! - counts are `u32`; every column sums to the same `n >= 1`.
//! - pseudocount finite, in `0.001..=100`.
//! - [`information_content`] takes probabilities finite in `[0, 1]`: a zero probability
//!   contributes zero (the `0 log 0 = 0` convention, declared on the input).
//! - [`log_odds`] and [`scan`] take probabilities finite in `(0, 1]`: log of zero is refused.
//! - a column for [`information_content`] sums to 1 within `1e-9`.
//! - window letters are exactly `A`, `C`, `G`, `T`; lower case is refused.
//!
//! Error precedence, ONE table for all entry points (the first row that holds is reported):
//!
//! | entry point | checks, in order |
//! |---|---|
//! | `counts_to_pwm` | `Empty`, `TooWide`, `PseudocountNotFinite`, `PseudocountOutOfRange`, `ZeroTotal` (column 0 sums to 0), `RaggedTotals` (first column whose sum differs from column 0) |
//! | `information_content` | `NonFinite` (any value), `OutOfRange` (any value), `NotNormalized` |
//! | `log_odds` | `NonFinite`, `OutOfRange` |
//! | `scan` | `LengthMismatch` (window length vs width), `Empty`, `TooWide`, `NonFinite` (any cell), `OutOfRange` (any cell), `BadBase` (first bad position) |
//!
//! Error bounds (absolute, in bits). A column summing to 1 exactly: `information_content`
//! is within `2^-49` of `2 - H`, `H = -sum p log2 p` on the probabilities as given. Each
//! `log2` has relative error at most `2^-52` and each product adds `2^-53`, so every term is
//! within `2^-51` relative; `H <= 2`; Neumaier summation adds at most `2^-52 H` plus a
//! second-order term below `2^-100`. `scan` is within `2^-50 * sum_j |log2(p_j / 0.25)|` of
//! the exact score, by the same per-term bound.
//!
//! Why nothing overflows, underflows to a bad value or takes log of zero inside the domain:
//! a log argument is `p > 0` (information content) or `p / 0.25` with `p` in `(0, 1]`, so it
//! is positive and at most 4. Each product `p log2 p` is finite because `|log2 p| <= 1074`;
//! for subnormal `p` it loses precision only below `2^-1022` absolute. A sum has at most 4
//! terms of size at most 2 (information content) or at most `64 * 1076` (scan). Count
//! numerators are positive and at most the denominator `n + pseudocount >= 1.001`.

/// Failure of a PWM kernel. Each variant is produced only by the table row that names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PwmError {
    /// No columns (width 0).
    Empty,
    /// More than 64 columns.
    TooWide { width: usize },
    /// Window length `got` differs from the PWM width `want`.
    LengthMismatch { want: usize, got: usize },
    /// A probability is NaN or infinite.
    NonFinite,
    /// A probability is finite but outside the range of its entry point.
    OutOfRange,
    /// The pseudocount is NaN or infinite.
    PseudocountNotFinite,
    /// The pseudocount is finite but outside `0.001..=100`.
    PseudocountOutOfRange,
    /// Column 0 sums to zero, so `n` would be zero.
    ZeroTotal,
    /// Column `column` sums to a different `n` from column 0.
    RaggedTotals { column: usize },
    /// The four probabilities of a column do not sum to 1 within `1e-9`.
    NotNormalized,
    /// The window letter at `position` is not `A`, `C`, `G` or `T`.
    BadBase { position: usize },
}

/// Uniform background probability of each base.
pub const BACKGROUND: f64 = 0.25;
/// Widest PWM or window accepted.
pub const MAX_WIDTH: usize = 64;
const PSEUDO_MIN: f64 = 0.001;
const PSEUDO_MAX: f64 = 100.0;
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

fn check_width(width: usize) -> Result<(), PwmError> {
    match width {
        0 => Err(PwmError::Empty),
        1..=MAX_WIDTH => Ok(()),
        _ => Err(PwmError::TooWide { width }),
    }
}

/// Non-finite is checked over all values before any range check.
fn check_probs(ps: &[f64], zero_ok: bool) -> Result<(), PwmError> {
    if ps.iter().any(|p| !p.is_finite()) {
        return Err(PwmError::NonFinite);
    }
    let ok = |p: f64| {
        if zero_ok {
            (0.0..=1.0).contains(&p)
        } else {
            p > 0.0 && (..=1.0).contains(&p)
        }
    };
    if ps.iter().all(|&p| ok(p)) {
        Ok(())
    } else {
        Err(PwmError::OutOfRange)
    }
}

fn base_index(c: u8) -> Option<usize> {
    match c {
        b'A' => Some(0),
        b'C' => Some(1),
        b'G' => Some(2),
        b'T' => Some(3),
        _ => None,
    }
}

/// Information content `2 - H` (bits) of one column, `H` the Shannon entropy of the four
/// probabilities. The result is clamped to `[0, 2]`: the exact value lies there for a column
/// summing to 1, so the clamp removes only rounding (and the at most `1e-9` sum excess).
pub fn information_content(p: &[f64; 4]) -> Result<f64, PwmError> {
    check_probs(p, true)?;
    if (neumaier(p) - 1.0).abs() > SUM_TOL {
        return Err(PwmError::NotNormalized);
    }
    let terms: Vec<f64> = p
        .iter()
        .map(|&q| if q > 0.0 { -(q * q.log2()) } else { 0.0 })
        .collect();
    Ok((2.0 - neumaier(&terms)).clamp(0.0, 2.0))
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

/// Log-odds `log2(p / 0.25)` of one cell; `p` must be in `(0, 1]`.
pub fn log_odds(p: f64) -> Result<f64, PwmError> {
    check_probs(&[p], false)?;
    Ok((p / BACKGROUND).log2())
}

/// Window score: the Neumaier sum over columns of the log-odds of the base at each position.
/// `window` must be exactly as long as the PWM and hold only `A C G T`.
pub fn scan(pwm: &[[f64; 4]], window: &[u8]) -> Result<f64, PwmError> {
    if window.len() != pwm.len() {
        return Err(PwmError::LengthMismatch {
            want: pwm.len(),
            got: window.len(),
        });
    }
    check_width(pwm.len())?;
    let cells: Vec<f64> = pwm.iter().flatten().copied().collect();
    check_probs(&cells, false)?;
    let idx = window
        .iter()
        .enumerate()
        .map(|(position, &c)| base_index(c).ok_or(PwmError::BadBase { position }))
        .collect::<Result<Vec<usize>, _>>()?;
    let terms: Vec<f64> = pwm
        .iter()
        .zip(&idx)
        .map(|(col, &b)| (col[b] / BACKGROUND).log2())
        .collect();
    Ok(neumaier(&terms))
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

    #[test]
    fn counts_to_pwm_hand_values() {
        // (4,4,4,4), n = 16, pseudocount 4: (4 + 1) / (16 + 4) = 0.25 in every cell.
        assert_eq!(counts_to_pwm(&[[4, 4, 4, 4]], 4.0), Ok(vec![[0.25; 4]]));
        // (8,2,1,1), n = 12, pseudocount 4, denominator 16: (8+1)/16, (2+1)/16, (1+1)/16 twice.
        assert_eq!(
            counts_to_pwm(&[[8, 2, 1, 1]], 4.0),
            Ok(vec![[0.5625, 0.1875, 0.125, 0.125]])
        );
        assert!(counts_to_pwm(&[[1, 0, 0, 0]], 0.001).is_ok());
        assert!(counts_to_pwm(&[[4, 4, 4, 4]; 64], 4.0).is_ok());
    }

    #[test]
    fn counts_to_pwm_refusals_and_precedence() {
        assert_eq!(
            counts_to_pwm(&[[4, 4, 4, 4]; 65], 4.0),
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
        assert_eq!(
            counts_to_pwm(&[[4, 4, 4, 4], [1, 1, 1, 0]], 4.0),
            Err(E::RaggedTotals { column: 1 })
        );
        // Empty before a bad pseudocount; zero total before ragged.
        assert_eq!(counts_to_pwm(&[], f64::NAN), Err(E::Empty));
        assert_eq!(
            counts_to_pwm(&[[0; 4], [1, 0, 0, 0]], 4.0),
            Err(E::ZeroTotal)
        );
    }

    #[test]
    fn log_odds_hand_values_and_refusals() {
        // log2(0.5 / 0.25) = 1, log2(1) = 0, log2(0.125 / 0.25) = -1, log2(4) = 2.
        assert_eq!(log_odds(0.5), Ok(1.0));
        assert_eq!(log_odds(0.25), Ok(0.0));
        assert_eq!(log_odds(0.125), Ok(-1.0));
        assert_eq!(log_odds(1.0), Ok(2.0));
        assert_eq!(log_odds(0.0), Err(E::OutOfRange));
        assert_eq!(log_odds(-0.5), Err(E::OutOfRange));
        assert_eq!(log_odds(f64::NAN), Err(E::NonFinite));
    }

    #[test]
    fn scan_hand_values() {
        // One column: A = 0.5 -> 1, C = 0.25 -> 0, G = 0.125 -> -1, T = 0.125 -> -1.
        let col = [0.5, 0.25, 0.125, 0.125];
        assert_eq!(scan(&[col], b"A"), Ok(1.0));
        assert_eq!(scan(&[col], b"C"), Ok(0.0));
        assert_eq!(scan(&[col], b"G"), Ok(-1.0));
        assert_eq!(scan(&[col], b"T"), Ok(-1.0));
        // "AG": 1 + 0 = 1 ; "TA": -1 + 0 = -1 (the second column is uniform).
        assert_eq!(scan(&[col, [0.25; 4]], b"AG"), Ok(1.0));
        assert_eq!(scan(&[col, [0.25; 4]], b"TA"), Ok(-1.0));
        // Uniform columns score 0 on any window.
        assert_eq!(scan(&[[0.25; 4]; 3], b"ACG"), Ok(0.0));
    }

    #[test]
    fn scan_refusals_and_precedence() {
        let col = [0.5, 0.25, 0.125, 0.125];
        assert_eq!(
            scan(&[col], b""),
            Err(E::LengthMismatch { want: 1, got: 0 })
        );
        // Length mismatch before empty.
        assert_eq!(scan(&[], b"A"), Err(E::LengthMismatch { want: 0, got: 1 }));
        assert_eq!(scan(&[], b""), Err(E::Empty));
        assert_eq!(
            scan(&[[0.25; 4]; 65], &[b'A'; 65]),
            Err(E::TooWide { width: 65 })
        );
        assert_eq!(scan(&[[f64::NAN, 0.0, 0.0, 0.0]], b"A"), Err(E::NonFinite));
        assert_eq!(scan(&[[0.0, 0.5, 0.25, 0.25]], b"A"), Err(E::OutOfRange));
        assert_eq!(scan(&[col], b"a"), Err(E::BadBase { position: 0 }));
        assert_eq!(scan(&[col, col], b"AN"), Err(E::BadBase { position: 1 }));
        // A bad cell is refused before a bad letter.
        assert_eq!(scan(&[[0.0, 0.5, 0.25, 0.25]], b"x"), Err(E::OutOfRange));
        // NonFinite in a later cell is refused before OutOfRange in an earlier one.
        assert_eq!(
            scan(&[[0.0; 4], [f64::NAN, 0.0, 0.0, 0.0]], b"AA"),
            Err(E::NonFinite)
        );
    }
}
