//! N30a (`gsea-running-enrichment-score`, slice 1 of #173): the deterministic running enrichment
//! score; p-values are a later slice. Invalid input returns a [`GseaError`]; the kernel never panics.
//!
//! `R_i` adds `w_i / S` at a member and `-1 / M` at a non-member, with `w_i = |s_i|^p`, `S` the
//! member weight sum and `M` the non-member count. ES is the `R_i` of largest magnitude; ties go
//! to the FIRST such position (declared).
//! Declared domain: 2 to 20000 genes; each score is 0 or `1e-50 <= |score| <= 1e6`, sorted
//! non-increasing; at least one member and one non-member; `p` in `[0, 4]`; `0^0 = 1` (IEEE `powf`).
//!
//! Error precedence (ONE total order over all inputs; the first row that holds is reported):
//! | # | Variant | Holds when |
//! |---|---------|------------|
//! | 1 | `LengthMismatch` | `scores.len() != members.len()` |
//! | 2 | `Empty` | both slices are empty |
//! | 3 | `NonFinite` | first score that is NaN or infinite |
//! | 4 | `Size` | `n = 1` or `n > 20000` |
//! | 5 | `OutOfRange` | first nonzero score with `\|score\|` outside `[1e-50, 1e6]` |
//! | 6 | `Exponent` | `p` is NaN or outside `[0, 4]` |
//! | 7 | `NotSorted` | first score greater than its predecessor |
//! | 8 | `NoMembers` | no gene is a member |
//! | 9 | `NoNonMembers` | every gene is a member |
//! | 10 | `ZeroWeight` | member weight sum not `> 0` (computed; only after 1 to 9 pass) |
//!
//! Numerics: Neumaier summation for `S` and each running sum; `u = 2^-53`, `e` the relative error
//! of `powf` (libm, uncontrolled): `|R_i - exact| <= 2e + 9u + O(n u^2)`, from `S` error `e + 2u`,
//! member steps `2e + 4u`, miss steps `u / M`, Neumaier `4u`. Weights: `0^0 = 1`; for `p > 0` a zero
//! score gives 0; nonzero weights are in `[1e-200, 1e24]`; `S <= 2e28`, `|R_i| <= 1`; a nonzero
//! `w/S` is at least `5e-229`. `S = 0` (possible only for `p > 0`) returns `ZeroWeight`.

/// Failure of an enrichment score call. See the module doc for the check order.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GseaError {
    LengthMismatch(usize, usize),
    Empty,
    NonFinite { index: usize },
    Size { n: usize },
    OutOfRange { index: usize },
    Exponent,
    NotSorted { index: usize },
    NoMembers,
    NoNonMembers,
    ZeroWeight,
}

/// Neumaier compensated accumulator: keeps the low-order bits that naive summation loses.
#[derive(Default)]
struct Neumaier {
    sum: f64,
    comp: f64,
}

impl Neumaier {
    fn add(&mut self, x: f64) {
        let t = self.sum + x;
        self.comp += if self.sum.abs() >= x.abs() {
            (self.sum - t) + x
        } else {
            (x - t) + self.sum
        };
        self.sum = t;
    }
}

/// Input checks in the precedence order of the module doc, split in two for complexity.
fn check_shape(scores: &[f64], members: &[bool]) -> Result<(), GseaError> {
    let (n, m) = (scores.len(), members.len());
    if n != m {
        return Err(GseaError::LengthMismatch(n, m));
    }
    if n == 0 {
        return Err(GseaError::Empty);
    }
    if let Some(index) = scores.iter().position(|x| !x.is_finite()) {
        return Err(GseaError::NonFinite { index });
    }
    if n == 1 || n > 20_000 {
        return Err(GseaError::Size { n });
    }
    Ok(())
}

fn check_values(scores: &[f64], members: &[bool], p: f64) -> Result<(), GseaError> {
    let bad = |x: &f64| x.abs() > 0.0 && !(1e-50..=1e6).contains(&x.abs());
    if let Some(index) = scores.iter().position(bad) {
        return Err(GseaError::OutOfRange { index });
    }
    if !(0.0..=4.0).contains(&p) {
        return Err(GseaError::Exponent);
    }
    if let Some(j) = scores.windows(2).position(|w| w[1] > w[0]) {
        return Err(GseaError::NotSorted { index: j + 1 });
    }
    if !members.contains(&true) {
        return Err(GseaError::NoMembers);
    }
    if members.iter().all(|&g| g) {
        return Err(GseaError::NoNonMembers);
    }
    Ok(())
}

/// Returns `(ES, 0-based position)` of the ranked `scores` (descending) for the flagged `members`.
pub fn enrichment_score(scores: &[f64], set: &[bool], p: f64) -> Result<(f64, usize), GseaError> {
    check_shape(scores, set)?;
    check_values(scores, set, p)?;
    let mut hits = Neumaier::default();
    for (s, &g) in scores.iter().zip(set) {
        if g {
            hits.add(s.abs().powf(p));
        }
    }
    let total = hits.sum + hits.comp;
    if total <= 0.0 {
        return Err(GseaError::ZeroWeight);
    }
    let miss_step = -1.0 / set.iter().filter(|&&g| !g).count() as f64;
    let mut run = Neumaier::default();
    let (mut es, mut position, mut best_abs) = (0.0_f64, 0_usize, 0.0_f64);
    for (i, (s, &g)) in scores.iter().zip(set).enumerate() {
        let w = s.abs().powf(p);
        run.add(if g { w / total } else { miss_step });
        let r = run.sum + run.comp;
        if r.abs() > best_abs {
            (es, position, best_abs) = (r, i, r.abs());
        }
    }
    Ok((es, position))
}

#[cfg(test)]
mod tests {
    use super::*;
    use GseaError as E;
    type Case<'a> = (&'a [f64], &'a [bool], f64, Result<(f64, usize), E>);

    #[test]
    fn hand_computed_running_sum() {
        // Hits 4, 2 (sum 6), miss step 1/2: running 2/3, 1/6, 1/2, 0. ES 2/3 at 0.
        let r = enrichment_score(&[4.0, 3.0, 2.0, 1.0], &[true, false, true, false], 1.0).unwrap();
        assert!((r.0 - 2.0 / 3.0).abs() < 1e-15);
        assert_eq!(r.1, 0);
    }

    #[test]
    fn precedence_refusals_and_exact_cases() {
        // Each row triggers its variant. Where a row also breaks a later check, the earlier wins.
        let t = [true, false];
        let tiny = [3e-162, 1e-162, 0.0];
        let mut hit = [false; 20_000];
        hit[0] = true;
        #[rustfmt::skip]
        let cases: &[Case<'_>] = &[
            (&[1.0, 2.0], &[true], 1.0, Err(E::LengthMismatch(2, 1))),
            (&[], &[true], 1.0, Err(E::LengthMismatch(0, 1))),
            (&[], &[], 1.0, Err(E::Empty)),
            (&[f64::NAN], &[true], 1.0, Err(E::NonFinite { index: 0 })),
            (&[1.0, f64::NAN], &t, 1.0, Err(E::NonFinite { index: 1 })),
            (&[1e7, f64::NAN], &t, 1.0, Err(E::NonFinite { index: 1 })),
            (&[f64::INFINITY, 1.0], &t, 1.0, Err(E::NonFinite { index: 0 })),
            (&[f64::NAN, f64::NAN], &t, 1.0, Err(E::NonFinite { index: 0 })),
            (&[1e7], &[true], 1.0, Err(E::Size { n: 1 })),
            (&[1.0; 20_001], &[true; 20_001], 1.0, Err(E::Size { n: 20_001 })),
            (&[1.5e6, 1.0], &t, 1.0, Err(E::OutOfRange { index: 0 })),
            (&[1.0, 2e6], &t, 1.0, Err(E::OutOfRange { index: 1 })),
            (&tiny, &[true, true, false], 1.0, Err(E::OutOfRange { index: 0 })),
            (&[1e7, 1.0], &t, 5.0, Err(E::OutOfRange { index: 0 })),
            (&[1.0, 2.0], &t, 1.0, Err(E::NotSorted { index: 1 })),
            (&[1.0, 2.0, 3.0], &[true, false, true], 1.0, Err(E::NotSorted { index: 1 })),
            (&[1.0, 2.0], &[false, false], 1.0, Err(E::NotSorted { index: 1 })),
            (&[2.0, 1.0], &[false, false], 1.0, Err(E::NoMembers)),
            (&[2.0, 1.0], &[true, true], 1.0, Err(E::NoNonMembers)),
            (&[0.0, 0.0], &[true, true], 1.0, Err(E::NoNonMembers)),
            (&[1.0, 2.0], &t, -0.1, Err(E::Exponent)),
            (&[1.0, 2.0], &t, 4.5, Err(E::Exponent)),
            (&[1.0, 2.0], &t, f64::NAN, Err(E::Exponent)),
            (&[0.0, 0.0], &t, 1.0, Err(E::ZeroWeight)),
            (&[0.0, 0.0], &t, 0.0, Ok((1.0, 0))),
            (&[4.0, 3.0, 2.0, 1.0], &[false, false, true, true], 1.0, Ok((-1.0, 1))),
            (&[1.0; 4], &[true, false, true, false], 0.0, Ok((0.5, 0))),
            (&[4.0, 3.0, 2.0, 1.0], &[true, false, true, false], 4.0, Ok((16.0 / 17.0, 0))),
            (&[1e6, 1.0], &t, 1.0, Ok((1.0, 0))),
            (&[1.0, 1e-50], &t, 1.0, Ok((1.0, 0))),
            (&[-1.0, -2.0], &t, 1.0, Ok((1.0, 0))),
            (&[1.0; 20_000], &hit, 1.0, Ok((1.0, 0))),
        ];
        for (i, (s, m, p, want)) in cases.iter().enumerate() {
            assert_eq!(enrichment_score(s, m, *p), *want, "case {i}");
        }
    }

    #[test]
    fn compensated_sum_keeps_low_bits() {
        // S = 1 + 2^-52 exactly; R_0 = 1 / S rounds to 1 - EPSILON (naive S gives 1.0).
        let u = f64::EPSILON / 2.0;
        let r = enrichment_score(&[1.0, 1.0, u, u], &[true, false, true, true], 1.0);
        assert_eq!(r, Ok((1.0 - f64::EPSILON, 0)));
    }
}
