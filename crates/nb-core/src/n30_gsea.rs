//! N30a (`gsea-running-enrichment-score`, slice 1 of #173): the deterministic running enrichment
//! score. N30b (slice 2) adds the seeded permutation p-value [`permutation_p`]. Invalid input returns
//! a [`GseaError`]; the kernel never panics.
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
//! | 10 | `ZeroWeight` | member weight sum not `> 0` (computed; after 1 to 9 pass; also per shuffle in `permutation_p`) |
//! | 11 | `Permutations` | `permutation_p` only: `B` outside `1..=10000` (checked after 1 to 10) |
//!
//! Numerics: Neumaier summation for `S` and each running sum; `u = 2^-53`, `e` the relative error
//! of `powf` (libm, uncontrolled): `|R_i - exact| <= 2e + 9u + O(n u^2)`, from `S` error `e + 2u`,
//! member steps `2e + 4u`, miss steps `u / M`, Neumaier `4u`. Weights: `0^0 = 1`; for `p > 0` a zero
//! score gives 0; nonzero weights are in `[1e-200, 1e24]`; `S <= 2e28`, `|R_i| <= 1`; a nonzero
//! `w/S` is at least `5e-229`. `S = 0` (possible only for `p > 0`) returns `ZeroWeight`.
//!
//! Permutation p (`permutation_p`): seed `u64`, `B` in `1..=10000`. Each shuffle starts from the
//! observed flags and runs Fisher-Yates (`i` from `n-1` down to 1, swap `i` with a draw in `0..=i`).
//! A draw in `0..r` takes SplitMix64 outputs `x`, rejects `x < 2^64 mod r`, returns `x % r` (uniform
//! only if the raw outputs are; SplitMix64 is not proven uniform). Count = shuffles with
//! `|ES| >= |ES_observed|` (ties: exact equality of computed f64s, no tolerance). A shuffle whose
//! member weight sum is 0 returns `ZeroWeight` (row 10). `p = (1 + count) / (1 + B)`, `p >= 1/10001`;
//! one correctly rounded division, error at most `2^-53 * p`.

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
    Permutations { b: usize },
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

/// SplitMix64 (Steele, Lea and Flood): the state advances by the golden gamma, then the output is mixed.
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
}

/// Uniform draw in `0..range` (`range >= 1`): a raw `x` below `2^64 mod range` is rejected, else `x % range`.
/// The accepted raw values are a multiple of `range` in count, so each residue is equally likely.
fn bounded(next: &mut impl FnMut() -> u64, range: u64) -> u64 {
    let threshold = range.wrapping_neg() % range;
    loop {
        let x = next();
        if x >= threshold {
            return x % range;
        }
    }
}

/// Fisher-Yates over the flags: for `i` from `n-1` down to 1, swap `i` with a draw in `0..=i`.
fn shuffle(flags: &mut [bool], next: &mut impl FnMut() -> u64) {
    for i in (1..flags.len()).rev() {
        let j = bounded(next, i as u64 + 1) as usize;
        flags.swap(i, j);
    }
}

/// Counts the shuffles (raw values from `next`) whose `|ES|` is at least `observed`.
fn count_at_least(
    scores: &[f64],
    set: &[bool],
    p: f64,
    observed: f64,
    b: usize,
    next: &mut impl FnMut() -> u64,
) -> Result<usize, GseaError> {
    let mut flags = set.to_vec();
    let mut count = 0;
    for _ in 0..b {
        flags.copy_from_slice(set);
        shuffle(&mut flags, next);
        let (es, _) = enrichment_score(scores, &flags, p)?;
        if es.abs() >= observed {
            count += 1;
        }
    }
    Ok(count)
}

/// `(1 + count) / (1 + B)`: two exact integers and one correctly rounded IEEE division.
fn p_value(count: usize, b: usize) -> f64 {
    count.saturating_add(1) as f64 / b.saturating_add(1) as f64
}

/// Seeded permutation p-value for the observed ES. Returns `(ES, p, count)`; see the module doc.
/// The part A checks run first (rows 1 to 10), then `B` (row 11).
pub fn permutation_p(
    scores: &[f64],
    set: &[bool],
    p: f64,
    seed: u64,
    b: usize,
) -> Result<(f64, f64, usize), GseaError> {
    let (es, _) = enrichment_score(scores, set, p)?;
    if !(1..=10_000).contains(&b) {
        return Err(GseaError::Permutations { b });
    }
    let mut rng = SplitMix64(seed);
    let count = count_at_least(scores, set, p, es.abs(), b, &mut || rng.next_u64())?;
    Ok((es, p_value(count, b), count))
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
            // Bounds are inclusive: 1e-50 and 1e6 are Ok (rows below). Just outside: 9e-51 < 1e-50 and
            // 1000001 > 1e6; a negative score is checked on |x| (-1e7 has |x| = 1e7 > 1e6).
            (&[1.0, 9e-51], &t, 1.0, Err(E::OutOfRange { index: 1 })),
            (&[1_000_001.0, 1.0], &t, 1.0, Err(E::OutOfRange { index: 0 })),
            (&[-1e7, -2e7], &t, 1.0, Err(E::OutOfRange { index: 0 })),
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

    fn draws(seq: &[u64]) -> impl FnMut() -> u64 + '_ {
        let mut i = 0;
        move || {
            i += 1;
            seq[i - 1]
        }
    }

    fn close(got: Result<(f64, f64, usize), E>, want: Result<(f64, f64, usize), E>) -> bool {
        let d = |x: f64, y: f64| (x - y).abs() <= 1e-12;
        match (got, want) {
            (Ok(g), Ok(w)) => d(g.0, w.0) && d(g.1, w.1) && g.2 == w.2,
            (g, w) => g == w,
        }
    }

    #[test]
    fn splitmix_seed_zero_first_output() {
        assert_eq!(SplitMix64(0).next_u64(), 0xE220_A839_7B1D_CDAF);
    }

    #[test]
    fn bounded_draws_by_hand() {
        // 2^64 mod 3 = 1. x0 = E220A8397B1DCDAF: mod 2 = 1, mod 4 = 3 (0xAF = 175), mod 3 = 1 (digit sum 130).
        // [0,5] range 3: 0 < 1 rejected, 5 % 3 = 2. [1,5]: 1 = threshold is accepted, 1 % 3 = 1.
        let x0 = 0xE220_A839_7B1D_CDAF;
        let cases: &[(&[u64], u64, u64)] = &[
            (&[0, 5], 3, 2),
            (&[1, 5], 3, 1),
            (&[x0], 3, 1),
            (&[x0], 2, 1),
            (&[x0], 4, 3),
            (&[0], 1, 0),
        ];
        for (seq, range, want) in cases {
            assert_eq!(bounded(&mut draws(seq), *range), *want, "seq {seq:?}");
        }
    }

    #[test]
    fn shuffle_by_hand() {
        // n = 4, flags [T,F,F,F], draws [3,0,3,0]: i=3 j=3 no-op; i=2 rejects 0, j=3%3=0 gives [F,F,T,F]; i=1 j=0 swaps falses.
        let mut flags = [true, false, false, false];
        shuffle(&mut flags, &mut draws(&[3, 0, 3, 0]));
        assert_eq!(flags, [false, false, true, false]);
    }

    #[test]
    fn count_by_hand() {
        // scores [3,2,1], p = 0 (weights 1), observed |ES| 1, miss step -1/2. Set [T,F,F]: draws [2,1] no-op,
        // |ES| 1, counted; [3,1] gives [F,F,T], |ES| 1, counted; [0,1,0] (0 rejected) gives [F,T,F], |ES| 1/2, not.
        let run = |set: &[bool], q: &[u64]| {
            count_at_least(&[3.0, 2.0, 1.0], set, 0.0, 1.0, 3, &mut draws(q))
        };
        let a = run(&[true, false, false], &[2, 1, 3, 1, 0, 1, 0]);
        // Set [F,F,T], ES -1: [1,1] gives [F,T,F] (not counted); [2,1], [2,0] keep [F,F,T] (counted by |ES|; a signed `es >= 1.0` compare would count 0).
        let b = run(&[false, false, true], &[1, 1, 2, 1, 2, 0]);
        assert_eq!((a, b), (Ok(2), Ok(2)));
    }

    #[test]
    fn p_value_table() {
        // (1 + count) / (1 + B): 3/4, 1/10001, 1.
        for (c, b, want) in [
            (2, 3, 0.75),
            (0, 10_000, 1.0 / 10_001.0),
            (10_000, 10_000, 1.0),
        ] {
            assert!((p_value(c, b) - want).abs() <= want * 1e-15, "{c} {b}");
        }
    }

    #[test]
    fn permutation_p_table() {
        type PCase<'a> = (
            &'a [f64],
            &'a [bool],
            f64,
            u64,
            usize,
            Result<(f64, f64, usize), E>,
        );
        // [2,1], set [T,F]: both arrangements have |ES| 1, so count = B, p = 1. Seed Z = 2^64 - gamma: x0 = 0,
        // j = 0 swaps to [F,T], member sum 0: ZeroWeight. Seed 0: x0 odd, j = 1, no-op, Ok.
        #[rustfmt::skip]
        let cases: &[PCase<'_>] = &[
            (&[2.0, 1.0], &[true, false], 1.0, 0, 3, Ok((1.0, 1.0, 3))),
            (&[2.0, 1.0], &[true, false], 1.0, 7, 1, Ok((1.0, 1.0, 1))),
            (&[2.0, 1.0], &[true, false], 1.0, u64::MAX, 10_000, Ok((1.0, 1.0, 10_000))),
            (&[2.0, 0.0], &[true, false], 1.0, 0, 1, Ok((1.0, 1.0, 1))),
            (&[2.0, 0.0], &[true, false], 1.0, 0x61C8_8646_80B5_83EB, 1, Err(E::ZeroWeight)),
            // Seed Z+1 (state 1): z2 = C1 = BF58476D1CE4E5B9; low 32 of z3 = 1CE4E5B9 ^ EB08EDA3 = F7EC081A;
            // low 32 of z4 = F7EC081A * 133111EB mod 2^32 = BD2F29DE; x0 = bit0 ^ bit31 = 0 ^ 1 = 1, odd.
            // j = 1 % 2 = 1, no swap, member weight 2, ES 1, count 1, p = 2/2 = 1. Seed Z gave x0 = 0 (swap).
            (&[2.0, 0.0], &[true, false], 1.0, 0x61C8_8646_80B5_83EC, 1, Ok((1.0, 1.0, 1))),
            (&[2.0, 1.0], &[true, false], 1.0, 0, 0, Err(E::Permutations { b: 0 })),
            (&[2.0, 1.0], &[true, false], 1.0, 0, 10_001, Err(E::Permutations { b: 10_001 })),
            (&[1.0, 2.0], &[true, false], 1.0, 0, 0, Err(E::NotSorted { index: 1 })),
            (&[0.0, 0.0], &[true, false], 1.0, 0, 0, Err(E::ZeroWeight)),
        ];
        for (i, (s, m, p, seed, b, want)) in cases.iter().enumerate() {
            assert!(close(permutation_p(s, m, *p, *seed, *b), *want), "case {i}");
        }
    }

    #[test]
    fn permutation_p_large_b_interval() {
        // Scores [3,2,1], set [F,F,T], p 1: R = -1/2, -1, 0, ES -1. Member at 0 or 2 gives |ES| 1, at 1 gives 1/2; each 1/3, so p ~ 2/3, sd sqrt(2/9)/sqrt(10000) = 0.0047 (0.5 and 0.8 are 35 and 28 sd away).
        // A signed-ES mutant counts every shuffle (ES >= -1), giving p = 10001/10001 = 1.0, outside (0.5, 0.8).
        let r = permutation_p(&[3.0, 2.0, 1.0], &[false, false, true], 1.0, 7, 10_000);
        assert!(matches!(r, Ok((_, p, _)) if p > 0.5 && p < 0.8), "{r:?}");
    }
}
