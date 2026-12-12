//! N28a and N28b (`position-weight-matrix-information-content`): the position weight matrix
//! (PWM) kernel of N28. Columns hold probabilities over the bases `A C G T` with uniform
//! background 0.25. It gives the information content of a column, the count-to-probability
//! step with a pseudocount, the log-odds of one cell and the window score of a scanned
//! sequence. Invalid input returns a [`PwmError`]; no input panics.
//!
//! Declared domain
//! - width 1 to 64 columns; a scanned window has the same width as the PWM.
//! - counts are `u32`; every column sums to the same `n >= 1`; pseudocount finite in `0.001..=100`.
//! - [`information_content`]: probabilities finite in `[0, 1]`, a zero contributes zero (the
//!   `0 log 0 = 0` convention, declared on the input); a column sums to 1 within `1e-9`.
//! - [`log_odds`]: probability finite in `(0, 1]`; [`scan`] scores one window of exactly PWM
//!   width, with each cell finite in `(0, 1]`; log of zero is refused.
//! - window letters are exactly `A`, `C`, `G`, `T`; lower case is refused.
//!
//! Error precedence, ONE table for all entry points (the first row that holds is reported):
//!
//! | entry point | checks, in order |
//! |---|---|
//! | `counts_to_pwm` | `Empty`, `TooWide`, `PseudocountNotFinite`, `PseudocountOutOfRange`, `ZeroTotal` (column 0 sums to 0), `RaggedTotals` (first column whose sum differs from column 0) |
//! | `information_content` | `NonFinite` (any value), `OutOfRange` (any value), `NotNormalized` |
//! | `log_odds` | `NonFinite`, `OutOfRange` |
//! | `scan` | `LengthMismatch`, `Empty`, `TooWide`, `NonFinite` (any cell), `OutOfRange` (any cell), `BadBase` (first bad position) |
//!
//! Error bounds, in bits, assuming `f64::log2` is within one ulp (relative error at most
//! `2^-52`); the tests do not check the platform libm.
//! - [`information_content`], a column summing to 1 exactly: each term `-q log2 q` has error
//!   at most `2^-51` times its size plus `2^-1075` (subnormal product rounding). The terms are
//!   nonnegative, so Neumaier summation of them to `H` has error at most `2^-52 H` plus
//!   second-order terms. With `H <= 2` and one rounding of `2 - H`, the total is at most
//!   `7 * 2^-52 + 2^-1073`, which is below `2^-49`.
//! - [`scan`]: each term `log2(4p)` has error at most `2^-52` times its size (`4p` is exact);
//!   Neumaier summation adds at most `2^-52` times the sum of the term sizes, so the score is
//!   within `2^-50` times that sum.
//!
//! Nothing overflows or takes log of zero inside the domain: each log argument is `p > 0`
//! ([`information_content`]) or `4p` with `p` in `(0, 1]` ([`log_odds`], [`scan`]), so it is
//! positive. `|log2 p| <= 1074` for every positive `p`, subnormal included, so each product
//! `p log2 p` is finite. Count numerators are positive and at most the denominator
//! `n + pseudocount`, which is at least `1.001`.

/// Failure of a PWM kernel. Each variant is produced only by the table row that names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PwmError {
    /// No columns (width 0).
    Empty,
    /// More than 64 columns.
    TooWide { width: usize },
    /// The window has `got` letters but the PWM has `want` columns.
    LengthMismatch { want: usize, got: usize },
    /// A probability is NaN or infinite.
    NonFinite,
    /// A probability is finite but outside its entry point's range, `[0, 1]` or `(0, 1]`.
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
    /// The window byte at `position` is not `A`, `C`, `G` or `T`.
    BadBase { position: usize },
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

/// Non-finite is checked over all values before any range check. `zero_ok` admits 0.
fn check_probs(ps: &[f64], zero_ok: bool) -> Result<(), PwmError> {
    if ps.iter().any(|p| !p.is_finite()) {
        return Err(PwmError::NonFinite);
    }
    let in_range = |p: f64| {
        if zero_ok {
            (0.0..=1.0).contains(&p)
        } else {
            p > 0.0 && p <= 1.0
        }
    };
    if ps.iter().all(|&p| in_range(p)) {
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
/// probabilities. Floored at 0: an exact column never has `2 - H < 0`, but rounding (a uniform
/// column) and the sum excess up to `1e-9` can push it slightly below zero.
pub fn information_content(p: &[f64; 4]) -> Result<f64, PwmError> {
    check_probs(p, true)?;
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

/// Log-odds of one cell, `p` already checked to lie in `(0, 1]`. `p / 0.25` is exact.
fn cell_log_odds(p: f64) -> f64 {
    (p / BACKGROUND).log2()
}

/// Log-odds `log2(p / 0.25)` of one cell. `p` must be finite in `(0, 1]`.
pub fn log_odds(p: f64) -> Result<f64, PwmError> {
    check_probs(&[p], false)?;
    Ok(cell_log_odds(p))
}

/// Maps each window byte to its column index, after the PWM and window checks of the table.
fn window_indices(pwm: &[[f64; 4]], window: &[u8]) -> Result<Vec<usize>, PwmError> {
    if window.len() != pwm.len() {
        return Err(PwmError::LengthMismatch {
            want: pwm.len(),
            got: window.len(),
        });
    }
    check_width(pwm.len())?;
    let cells: Vec<f64> = pwm.iter().flatten().copied().collect();
    check_probs(&cells, false)?;
    window
        .iter()
        .enumerate()
        .map(|(position, &c)| base_index(c).ok_or(PwmError::BadBase { position }))
        .collect()
}

/// Window score: the Neumaier sum over columns of the log-odds of the base at each position.
/// `window` must be exactly as long as the PWM and hold only `A C G T`.
pub fn scan(pwm: &[[f64; 4]], window: &[u8]) -> Result<f64, PwmError> {
    let idx = window_indices(pwm, window)?;
    // Each index is 0..=3 (from `base_index`) and `idx` has one entry per column.
    let terms: Vec<f64> = pwm
        .iter()
        .zip(idx)
        .map(|(col, b)| cell_log_odds(col[b]))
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
    fn information_content_floor_removes_sum_excess() {
        // Sum is 1 + 9.6e-10, inside the 1e-9 tolerance. dH/dp per cell is
        // -(log2 p + 1/ln 2) = 0.557 at p = 0.25, so H = 2 + 4 * 2.4e-10 * 0.557 = 2 + 5.3e-10.
        // 2 - H is about -5.3e-10 before the floor, and the floor gives 0.
        assert_eq!(information_content(&[0.25 + 2.4e-10; 4]), Ok(0.0));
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
        // Upper pseudocount limit (inclusive): n = 16, denominator 116, (4 + 100*0.25)/116 = 29/116 = 0.25.
        assert_eq!(counts_to_pwm(&[[4; 4]], 100.0), Ok(vec![[0.25; 4]]));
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
    fn log_odds_and_scan_hand_values() {
        // log2(0.5 / 0.25) = 1, log2(1) = 0, log2(0.125 / 0.25) = -1, log2(1 / 0.25) = 2.
        assert_eq!(log_odds(0.5), Ok(1.0));
        assert_eq!(log_odds(0.25), Ok(0.0));
        assert_eq!(log_odds(0.125), Ok(-1.0));
        assert_eq!(log_odds(1.0), Ok(2.0));
        // One column (0.5, 0.25, 0.125, 0.125): A scores 1, C 0, G -1, T -1.
        let col = [0.5, 0.25, 0.125, 0.125];
        assert_eq!(scan(&[col], b"A"), Ok(1.0));
        assert_eq!(scan(&[col], b"C"), Ok(0.0));
        assert_eq!(scan(&[col], b"G"), Ok(-1.0));
        assert_eq!(scan(&[col], b"T"), Ok(-1.0));
        // "AG" over (col, uniform): 1 + 0. "TA": -1 + 0. Uniform columns score 0.
        assert_eq!(scan(&[col, [0.25; 4]], b"AG"), Ok(1.0));
        assert_eq!(scan(&[col, [0.25; 4]], b"TA"), Ok(-1.0));
        assert_eq!(scan(&[[0.25; 4]; 3], b"ACG"), Ok(0.0));
        // Asymmetric column (A, C, G, T) = (0.5, 0.125, 0.25, 0.0625), no sum check in scan.
        // log2(0.5/0.25) = 1, log2(0.125/0.25) = -1, log2(0.25/0.25) = 0, log2(0.0625/0.25) = -2.
        // The four values are distinct, so swapping any two base indices changes a score.
        let asym = [0.5, 0.125, 0.25, 0.0625];
        for (letter, want) in [(b'A', 1.0), (b'C', -1.0), (b'G', 0.0), (b'T', -2.0)] {
            assert_eq!(scan(&[asym], &[letter]), Ok(want));
        }
    }

    /// One refusal case: a label naming the leg under test, the expected error and the call's outcome.
    type Case<'a> = (&'a str, Result<(), E>, Result<(), E>);

    #[test]
    fn log_odds_and_scan_refusals_follow_the_table() {
        let col = [0.5, 0.25, 0.125, 0.125];
        #[rustfmt::skip]
        let cases: [Case<'_>; 15] = [
            ("log_odds 0 is out of (0,1]", Err(E::OutOfRange), log_odds(0.0).map(|_| ())),
            ("log_odds -0.5 is out of (0,1]", Err(E::OutOfRange), log_odds(-0.5).map(|_| ())),
            ("log_odds 1.5 is out of (0,1]", Err(E::OutOfRange), log_odds(1.5).map(|_| ())),
            ("log_odds NaN is non-finite", Err(E::NonFinite), log_odds(f64::NAN).map(|_| ())),
            ("length mismatch before empty", Err(E::LengthMismatch { want: 0, got: 1 }), scan(&[], b"A").map(|_| ())),
            ("empty", Err(E::Empty), scan(&[], b"").map(|_| ())),
            ("length mismatch before too wide", Err(E::LengthMismatch { want: 65, got: 64 }), scan(&[[0.25; 4]; 65], &[b'A'; 64]).map(|_| ())),
            ("too wide", Err(E::TooWide { width: 65 }), scan(&[[0.25; 4]; 65], &[b'A'; 65]).map(|_| ())),
            ("non-finite cell", Err(E::NonFinite), scan(&[[f64::NAN, 0.0, 0.0, 0.0]], b"A").map(|_| ())),
            ("non-finite later cell before out-of-range earlier cell", Err(E::NonFinite), scan(&[[0.0; 4], [f64::NAN, 0.0, 0.0, 0.0]], b"AA").map(|_| ())),
            ("zero cell is out of (0,1]", Err(E::OutOfRange), scan(&[[0.0, 0.5, 0.25, 0.25]], b"A").map(|_| ())),
            ("bad cell before bad letter", Err(E::OutOfRange), scan(&[[0.0, 0.5, 0.25, 0.25]], b"x").map(|_| ())),
            ("lower-case letter", Err(E::BadBase { position: 0 }), scan(&[col], b"a").map(|_| ())),
            ("first bad letter position", Err(E::BadBase { position: 1 }), scan(&[col, col], b"AN").map(|_| ())),
            ("first bad letter is position 0", Err(E::BadBase { position: 0 }), scan(&[col, col], b"xN").map(|_| ())),
        ];
        for (label, want, got) in cases {
            assert_eq!(got, want, "{label}");
        }
    }

    /// One sum row: a label, the terms and the exact hand-derived Neumaier sum.
    type Sum<'a> = (&'a str, &'a [f64], f64);

    #[test]
    fn neumaier_differs_from_naive_on_cancellation() {
        #[rustfmt::skip]
        let rows: [Sum<'_>; 1] = [
            // 1e16 is exact and its ulp is 2, so naive 1e16 + 1 rounds back to 1e16 (tie to even)
            // four times, then + (-1e16) gives naive 0. Neumaier keeps the four 1s in its
            // compensation: 0 + 4 = 4 exactly.
            ("large, four small, negated large", &[1e16, 1.0, 1.0, 1.0, 1.0, -1e16], 4.0),
        ];
        for (label, xs, want) in rows {
            assert_eq!(neumaier(xs), want, "{label}");
            // Naive left-to-right sum is 0, exactly 4 away from the compensated value.
            let naive = xs.iter().fold(0.0_f64, |s, &x| s + x);
            assert_eq!(naive, 0.0, "{label}: naive");
            assert_ne!(naive, want, "{label}: naive must differ");
        }
    }

    #[test]
    fn log_odds_error_bound_on_irrational_log() {
        // p = 0.3 is not a power of two, so log_odds(0.3) = log2(1.2), irrational.
        // 1.2^4 = 2.0736 > 2 gives log2(1.2) > 1/4; 1.2^3 = 1.728 < 2 gives log2(1.2) < 1/3.
        let v = log_odds(0.3).unwrap();
        assert!(v > 0.25 && v < 1.0 / 3.0, "log2(1.2) in (1/4, 1/3)");
        // 0.6 stored is exactly 2 * 0.3 stored, so log_odds(0.6) = log2(2.4) = 1 + log2(1.2)
        // exactly. Each log2 is within 2^-52 relative (at most 2.8e-16 and 6e-17 here) and the
        // subtraction rounds by at most 2^-53 (1.1e-16), so the gap is within 2^-50 of 1.
        let gap = log_odds(0.6).unwrap() - v;
        assert!((gap - 1.0).abs() <= 2f64.powi(-50), "gap within 2^-50 of 1");
    }
}
