//! N26 kernel (`multi-armed-bandit`, #169): the error type, cumulative pseudo-regret and `run`,
//! a seeded UCB1 play on Bernoulli arms. Invalid input returns a [`BanditError`]; the kernel never panics.
//!
//! # Declared input domain
//! `2 <= arms <= 16`; each mean is `0` or in `[1e-50, 1]`; pull counts sum to at most `100000`.
//! `run` takes `1 <= rounds <= 100000` and plays UCB1: unplayed arms first in index order, then
//! the arm maximising `wins/n + sqrt(2 ln t / n)`, `t` the rounds played plus one; ties to the LOWEST index.
//!
//! # Error precedence (the first failing row decides the variant)
//! | # | Check | Variant |
//! |---|-------|---------|
//! | 1 | `means.len()` outside `2..=16` | `ArmCount { got }` |
//! | 2 | `pulls.len() != means.len()` | `LengthMismatch { expected, got }` |
//! | 3 | every pull count is 0 | `Empty` |
//! | 4 | pull total over `100000` or overflowing `u64` | `Rounds` |
//! | 5 | some mean is NaN or infinite | `NonFinite { index }`, first |
//! | 6 | some nonzero mean outside `[1e-50, 1]` | `OutOfRange { index }`, first |
//!
//! `run` checks rows 1, 5 and 6, and refuses `rounds` outside `1..=100000` with `Rounds`.
//!
//! # Error bound
//! With `u = 2^-53`, each gap and product `n_i * gap_i` has relative error `<= u`; Neumaier adds
//! `2u + 2 m^2 u^2` for `m <= 16` terms. So `|R_hat - R| <= (4u + 512u^2) R`.
//!
//! # Normal range
//! A nonzero mean is `>= 1e-50 > 2^-167`, so a nonzero gap is `>= 2^-219`, and each product
//! `n_i * gap_i` (`n_i <= 1e5`) is `0` or `>= 2^-219`. Neumaier compensation terms are multiples
//! of `2^-271`, so every nonzero intermediate lies in `[2^-271, 1e5]`, inside the normal range.

const ARMS: std::ops::RangeInclusive<usize> = 2..=16;
pub const MAX_ROUNDS: u64 = 100_000;
const MIN_MEAN: f64 = 1e-50;

/// Failure of a bandit kernel call; see the module doc table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BanditError {
    /// Table row 1: `means.len()` outside `2..=16`.
    ArmCount { got: usize },
    /// Table row 2: `pulls.len() != means.len()`.
    LengthMismatch { expected: usize, got: usize },
    /// Table row 3: every pull count is 0.
    Empty,
    /// Table row 4: pull total over `100000`, or overflowing `u64`.
    Rounds,
    /// Table row 5: a mean is NaN or infinite.
    NonFinite { index: usize },
    /// Table row 6: a nonzero mean outside `[1e-50, 1]`.
    OutOfRange { index: usize },
}

/// SplitMix64 (published reference: seed 0 first gives `0xE220A8397B1DCDAF`).
struct SplitMix64(u64);

impl SplitMix64 {
    fn next_u64(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let z = (self.0 ^ (self.0 >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        let z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }

    /// Uniform in `[0, 1)`: the top 53 bits over 2^53.
    fn next_unit(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 / 9_007_199_254_740_992.0
    }
}

/// Neumaier compensated sum: keeps the low-order bits that naive summation loses.
fn neumaier_sum(xs: &[f64]) -> f64 {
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

/// UCB1 pick from per-arm pulls and wins (rewards 0 or 1, so exact). Ties keep the lowest arm.
fn ucb_choose(pulls: &[u64], wins: &[u64], rounds: u64) -> usize {
    if let Some(arm) = pulls.iter().position(|&n| n == 0) {
        return arm;
    }
    let ln_t = ((rounds + 1) as f64).ln();
    let index = |arm: usize| {
        let n = pulls[arm] as f64;
        wins[arm] as f64 / n + (2.0 * ln_t / n).sqrt()
    };
    let better = |best: usize, arm: usize| if index(arm) > index(best) { arm } else { best };
    (1..pulls.len()).fold(0, better)
}

fn check_means(means: &[f64]) -> Result<(), BanditError> {
    if let Some(index) = means.iter().position(|m| !m.is_finite()) {
        return Err(BanditError::NonFinite { index });
    }
    let bad = |m: &f64| *m != 0.0 && !(MIN_MEAN..=1.0).contains(m);
    match means.iter().position(bad) {
        Some(index) => Err(BanditError::OutOfRange { index }),
        None => Ok(()),
    }
}

/// `sum_i pulls_i * (best - mean_i)`, compensated.
fn regret_of(means: &[f64], pulls: &[u64]) -> f64 {
    let best = means.iter().copied().fold(f64::NEG_INFINITY, f64::max);
    let terms: Vec<f64> = means
        .iter()
        .zip(pulls)
        .map(|(&m, &n)| n as f64 * (best - m))
        .collect();
    neumaier_sum(&terms)
}

/// Cumulative pseudo-regret for the pull counts `pulls` against arm means `means`.
pub fn pseudo_regret(means: &[f64], pulls: &[u64]) -> Result<f64, BanditError> {
    if !ARMS.contains(&means.len()) {
        return Err(BanditError::ArmCount { got: means.len() });
    }
    if pulls.len() != means.len() {
        let (expected, got) = (means.len(), pulls.len());
        return Err(BanditError::LengthMismatch { expected, got });
    }
    if pulls.iter().all(|&n| n == 0) {
        return Err(BanditError::Empty);
    }
    let total = pulls.iter().try_fold(0_u64, |acc, &n| acc.checked_add(n));
    if total.is_none_or(|t| t > MAX_ROUNDS) {
        return Err(BanditError::Rounds);
    }
    check_means(means)?;
    Ok(regret_of(means, pulls))
}

/// Plays UCB1 for `rounds` rounds on Bernoulli arms `means` from seed `seed`; returns the pull
/// count per arm and the cumulative pseudo-regret of those pulls.
pub fn run(means: &[f64], rounds: u64, seed: u64) -> Result<(Vec<u64>, f64), BanditError> {
    if !ARMS.contains(&means.len()) {
        return Err(BanditError::ArmCount { got: means.len() });
    }
    if !(1..=MAX_ROUNDS).contains(&rounds) {
        return Err(BanditError::Rounds);
    }
    check_means(means)?;
    let mut rng = SplitMix64(seed);
    let mut pulls = vec![0_u64; means.len()];
    let mut wins = vec![0_u64; means.len()];
    for t in 0..rounds {
        let arm = ucb_choose(&pulls, &wins, t);
        let reward = rng.next_unit() < means[arm];
        pulls[arm] += 1;
        wins[arm] += u64::from(reward);
    }
    let regret = regret_of(means, &pulls);
    Ok((pulls, regret))
}

#[cfg(test)]
mod tests {
    use super::*;
    use BanditError as E;

    type Case<'a> = (&'a [f64], u64, u64, Result<(Vec<u64>, f64), BanditError>);
    type UcbCase<'a> = (&'a [u64], &'a [u64], u64, usize);

    // Seed 0 first draw: (0xE220A8397B1DCDAF >> 11) = X = 0x1C4415072F63B9, so u = X / 2^53.
    const SEED0_FIRST_DRAW: f64 = 0x001C_4415_072F_63B9_u64 as f64 / 9_007_199_254_740_992.0;

    #[test]
    fn splitmix_and_ucb_by_hand() {
        assert_eq!(SplitMix64(0).next_u64(), 0xE220_A839_7B1D_CDAF);
        let mut pulls = [0_u64; 3];
        let wins = [0_u64; 3];
        for t in 0..3 {
            assert_eq!(ucb_choose(&pulls, &wins, t), t as usize);
            pulls[t as usize] += 1;
        }
        // Every arm has index 1 + b (one win in one pull each): a tie, the lowest arm wins.
        assert_eq!(ucb_choose(&[1, 1, 1], &[1, 1, 1], 3), 0);
        // Arm 2 has 1 win in 1 pull, the others none: index 1 + b beats b.
        assert_eq!(ucb_choose(&[1, 1, 1], &[0, 0, 1], 3), 2);
        // Arm 0: 4 pulls, 2 wins; arm 1: 1 pull, 0 wins; t = 6. b = sqrt(2 ln 6) > 1, so
        // 0.5 + b/2 < b and arm 1 wins.
        assert_eq!(ucb_choose(&[4, 1], &[2, 0], 5), 1);
    }

    #[test]
    fn run_table() {
        // Means 1.0 and 0.0 are deterministic for any seed: next_unit is in [0, 1), so it is
        // always below 1.0 and never below 0.0. Rounds 1-2 play the unplayed arms in order:
        // arm 0 wins, arm 1 loses, so pulls [1, 1] and regret 1 * (1 - 0) = 1. Round 3 (t = 2):
        // arm 0 has index 1 + b, arm 1 has 0 + b, so arm 0 is pulled: pulls [2, 1], regret 1.
        let cases: &[Case<'_>] = &[
            (&[1.0, 0.0], 1, 7, Ok((vec![1, 0], 0.0))),
            (&[1.0, 0.0], 2, 7, Ok((vec![1, 1], 1.0))),
            (&[1.0, 0.0], 3, 7, Ok((vec![2, 1], 1.0))),
            (&[1.0, 0.0], 0, 7, Err(E::Rounds)),
            (&[1.0, 0.0], 100_001, 7, Err(E::Rounds)),
            (&[0.5], 1, 7, Err(E::ArmCount { got: 1 })),
            (&[1.0, f64::NAN], 1, 7, Err(E::NonFinite { index: 1 })),
            (&[1.0, 2.0], 1, 7, Err(E::OutOfRange { index: 1 })),
            // Stochastic, seed 0. Draws (SplitMix64 outputs, computed with 64-bit integer
            // arithmetic in bash): X1 = (out1 >> 11) = 7956156453446585, u1 = X1 / 2^53 = 0.883;
            // X2 = 3886858653415212, u2 = 0.432. Round 1 plays arm 0 (mean 0.75): u1 >= 0.75, so
            // reward 0. Round 2 plays arm 1 (mean 0.5): u2 < 0.5, reward 1. Round 3 (t = 2): both
            // arms have one pull, arm 1 has the win, so arm 1 is played: pulls [1, 2], regret
            // 2 * (0.75 - 0.5) = 0.5.
            (&[0.75, 0.5], 3, 0, Ok((vec![1, 2], 0.5))),
            // Seed 7: X1 = 3511274219185729 (u1 = 0.390 < 0.75, reward 1); X2 = 151215513962380
            // (u2 = 0.017 < 0.5, reward 1). Tie on wins: arm 0 is played, pulls [2, 1], regret
            // 1 * (0.75 - 0.5) = 0.25.
            (&[0.75, 0.5], 3, 7, Ok((vec![2, 1], 0.25))),
            // Seed u64::MAX: the first state wraps, so wrapping_add is exercised. X1 =
            // 8051922005355685 (u1 = 0.894 >= 0.75, reward 0); X2 = 8219944852094672 (u2 = 0.913
            // < 0.9375, reward 1). Arm 1 is played in round 3: pulls [1, 2], regret
            // 1 * (0.9375 - 0.75) = 0.1875.
            (&[0.75, 0.9375], 3, u64::MAX, Ok((vec![1, 2], 0.1875))),
            // Arm 0 unplayed at round 1 (t = 0) is played first, so pulls [1, 0] and regret
            // 1 * (0.5 - 1e-50) = 0.5 (1e-50 is far below the ulp of 0.5). A rightmost-unplayed
            // rule would give [0, 1].
            (&[1e-50, 0.5], 1, 7, Ok((vec![1, 0], 0.5))),
            // Reward draw equal to the mean: u = SEED0_FIRST_DRAW, reward is u < u = false, so
            // arm 0 gets 0 wins (a `<=` comparison gives 1). Round 2 plays arm 1 (mean 1.0,
            // always a win). Round 3 (t = 2): index 0 + sqrt(2 ln 3) against 1 + sqrt(2 ln 3),
            // so arm 1: pulls [1, 2]. With `<=`, a tie goes to arm 0: pulls [2, 1].
            // Regret 1 * (1 - u) + 2 * 0 = 1 - u, exact: 2^53 - X = 0x3BBEAF8D09C47.
            (
                &[SEED0_FIRST_DRAW, 1.0],
                3,
                0,
                Ok((vec![1, 2], 1.0 - SEED0_FIRST_DRAW)),
            ),
        ];
        for (means, rounds, seed, want) in cases {
            assert_eq!(run(means, *rounds, *seed), *want);
        }
    }

    #[test]
    fn run_full_horizon_counts_every_round() {
        // Equal means: regret is 0 whatever the arms, and each round pulls exactly one arm.
        let (pulls, regret) = run(&[1.0, 1.0], MAX_ROUNDS, 7).unwrap();
        assert_eq!(pulls.iter().sum::<u64>(), MAX_ROUNDS);
        assert_eq!(regret, 0.0);
    }

    #[test]
    fn ucb_index_terms_decide_alone() {
        // L = ln(rounds + 1). Index = wins/n + sqrt(2 L / n).
        let cases: &[UcbCase<'_>] = &[
            // Rounds 1: L = ln 2 = 0.6931. Arm 0: 0 + sqrt(1.3863) = 1.1774. Arm 1: 0.5 +
            // sqrt(0.3466) = 1.0887, so arm 0 wins. Coefficient 1 (sqrt(L / n)) gives arm 0
            // 0.8326 and arm 1 0.5 + 0.4163 = 0.9163: arm 1 wins. ln t (= 0 at rounds 1) drops
            // both exploration terms to 0 and gives arm 1 (0.5 > 0), so it is killed here too.
            (&[1, 4], &[0, 2], 1, 0),
            // Rounds 1, L = ln 2: arm 1 is 0.75 + sqrt(1.3863 / 4) = 1.3387 and beats arm 0's
            // 1.1774, so arm 1 wins. With sqrt(2L) / n instead, arm 1 is 0.75 + 0.2944 = 1.0444
            // and arm 0 wins.
            (&[1, 4], &[0, 3], 1, 1),
            // Rounds 0: L = 0, exploration is 0 for all arms. Arm 0: 1/1 = 1 beats arm 1's 3/4.
            // With wins / (n + 1), arm 0 is 0.5 and arm 1 is 3/5 = 0.6, so arm 1 wins.
            (&[1, 4], &[1, 3], 0, 0),
            // Rounds 2: L = ln 3 = 1.0986. Arm 0: sqrt(L) = 1.0481. Arm 1: sqrt(2L) = 1.4823.
            // Arm 1 wins on exploration alone; with no exploration term the tie goes to arm 0.
            (&[2, 1], &[0, 0], 2, 1),
            // Coefficient c (real c = 2) multiplies L inside the sqrt. Rounds 1: L = ln 2.
            // Row A, arm 0 = (n 1, w 0), arm 1 = (n 5, w 3). Gap = arm0 - arm1 = sqrt(cL) -
            // (0.6 + sqrt(cL/5)). c = 2: 1.1774 - (0.6 + 0.5266) = +0.0509, arm 0 (real, 0).
            // c = 1.5: 1.0197 - (0.6 + 0.4560) = -0.0363, arm 1 (mutant c = 1.5 gives 1).
            (&[1, 5], &[0, 3], 1, 0),
            // Row B, arm 0 = (n 6, w 5), arm 1 = (n 1, w 0). Gap = (5/6 + sqrt(cL/6)) - sqrt(cL).
            // c = 2: (0.8333 + 0.4807) - 1.1774 = +0.1366, arm 0 (real, 0).
            // c = 3: (0.8333 + 0.5887) - 1.4420 = -0.0200, arm 1 (mutant c = 3 gives 1).
            (&[6, 1], &[5, 0], 1, 0),
            // Rounds 3: L = ln 4, T = sqrt(c L), index_i = w_i / n_i + T / sqrt(n_i). Arms:
            // 0 = (n 16, w 11): 11/16 + T/4; 1 = (n 9, w 5): 5/9 + T/3; 2 = (n 4, w 1): 1/4 + T/2.
            // Arm 1 beats arm 0 iff T > 19/12; arm 2 beats arm 1 iff T > 11/6.
            // c = 1.5: T^2 = 2.0794 < 2.5069, so arm 0. c = 2: T^2 = 2.7726 (between 2.5069 and
            // 3.3611), so arm 1. c = 3: T^2 = 4.1589 > 3.3611, so arm 2.
            (&[16, 9, 4], &[11, 5, 1], 3, 1),
        ];
        for (pulls, wins, rounds, want) in cases {
            assert_eq!(ucb_choose(pulls, wins, *rounds), *want);
        }
    }

    #[test]
    fn regret_hand_values() {
        assert_eq!(pseudo_regret(&[1.0, 0.25], &[5, 0]), Ok(0.0));
        assert_eq!(pseudo_regret(&[0.5, 0.5], &[1, 1]), Ok(0.0));
        assert_eq!(pseudo_regret(&[1.0, 0.25], &[0, 8]), Ok(6.0));
        // Gaps 0, 0.5, 0.75 with pulls 2, 4, 1: 4 * 0.5 + 0.75 = 2.75.
        assert_eq!(pseudo_regret(&[1.0, 0.5, 0.25], &[2, 4, 1]), Ok(2.75));
        // Each 25000 * 2^-53 is 0.38 ulp of 50000, kept in comp; the two sum to 0.76 ulp.
        let m = 1.0 - f64::EPSILON / 2.0;
        let xs = [1.0, 0.0, m, m];
        assert_eq!(
            pseudo_regret(&xs, &[0, 50_000, 25_000, 25_000]),
            Ok(50_000.0 + 2f64.powi(-37))
        );
    }

    #[test]
    fn refusals_follow_the_table() {
        assert_eq!(pseudo_regret(&[0.5], &[1]), Err(E::ArmCount { got: 1 }));
        assert_eq!(pseudo_regret(&[0.5], &[1, 1]), Err(E::ArmCount { got: 1 }));
        let short = E::LengthMismatch {
            expected: 2,
            got: 0,
        };
        assert_eq!(pseudo_regret(&[1.0, 0.5], &[]), Err(short));
        let long = E::LengthMismatch {
            expected: 2,
            got: 3,
        };
        assert_eq!(pseudo_regret(&[1.0, 0.5], &[0, 1, 1]), Err(long));
        assert_eq!(pseudo_regret(&[1.0, 0.5], &[u64::MAX, 1, 1]), Err(long));
        let neg = pseudo_regret(&[-0.5, 0.5], &[1, 1]);
        assert_eq!(neg, Err(E::OutOfRange { index: 0 }));
        assert_eq!(pseudo_regret(&[0.5, 0.5], &[0, 0]), Err(E::Empty));
        assert_eq!(pseudo_regret(&[1.0, 0.5], &[u64::MAX, 1]), Err(E::Rounds));
        let nan = pseudo_regret(&[1e-60, f64::NAN], &[1, 1]);
        assert_eq!(nan, Err(E::NonFinite { index: 1 }));
        let tiny = pseudo_regret(&[0.5, 1e-60], &[1, 1]);
        assert_eq!(tiny, Err(E::OutOfRange { index: 1 }));
        // Zero-pull arms are validated too: a bad mean on an unplayed arm is still refused.
        let unplayed_nan = pseudo_regret(&[0.5, f64::NAN], &[1, 0]);
        assert_eq!(unplayed_nan, Err(E::NonFinite { index: 1 }));
        let unplayed_tiny = pseudo_regret(&[0.5, 1e-60], &[1, 0]);
        assert_eq!(unplayed_tiny, Err(E::OutOfRange { index: 1 }));
        // Infinity is NonFinite (row 5), not OutOfRange.
        let inf = [0.5, f64::INFINITY];
        assert_eq!(pseudo_regret(&inf, &[1, 1]), Err(E::NonFinite { index: 1 }));
        // Arm bound 2..=16: seventeen arms are out.
        assert_eq!(
            pseudo_regret(&[0.5; 17], &[1; 17]),
            Err(E::ArmCount { got: 17 })
        );
        let nan_inf = [f64::NAN, f64::INFINITY];
        assert_eq!(
            pseudo_regret(&nan_inf, &[1, 1]),
            Err(E::NonFinite { index: 0 })
        );
        let tiny_pair = pseudo_regret(&[1e-60, 1e-61], &[1, 1]);
        assert_eq!(tiny_pair, Err(E::OutOfRange { index: 0 }));
        // Floor 1e-50 and ceiling 1 are inclusive: 1e-51 is below the floor, 1 + eps above the top.
        let below = pseudo_regret(&[1e-51, 1.0], &[1, 1]);
        assert_eq!(below, Err(E::OutOfRange { index: 0 }));
        let above = pseudo_regret(&[0.5, 1.0 + f64::EPSILON], &[1, 1]);
        assert_eq!(above, Err(E::OutOfRange { index: 1 }));
    }

    #[test]
    fn rounds_boundary_zero_mean_and_pins() {
        // Total 100001 is over MAX_ROUNDS; total 100000 is exactly on it.
        assert_eq!(pseudo_regret(&[1.0, 0.5], &[0, 100_001]), Err(E::Rounds));
        assert_eq!(pseudo_regret(&[1.0, 0.5], &[0, 100_000]), Ok(50_000.0));
        // A zero mean is exempt from the floor: gaps 0.5 and 0 with 1 pull each = 0.5.
        assert_eq!(pseudo_regret(&[0.0, 0.5], &[1, 1]), Ok(0.5));
        // Precedence pins: row 4 before row 5, and row 3 before row 5.
        let nan_first = [f64::NAN, 0.5];
        assert_eq!(pseudo_regret(&nan_first, &[u64::MAX, 1]), Err(E::Rounds));
        assert_eq!(pseudo_regret(&nan_first, &[0, 0]), Err(E::Empty));
        // Domain edges in: the floor 1e-50 and mean 1 are allowed. The gap 1 - 1e-50 rounds to
        // 1.0, so 100000 pulls give 100000. Mean 0.5 pulled once against unplayed mean 1: gap 0.5.
        assert_eq!(pseudo_regret(&[1e-50, 1.0], &[100_000, 0]), Ok(100_000.0));
        assert_eq!(pseudo_regret(&[0.5, 1.0], &[1, 0]), Ok(0.5));
        assert_eq!(pseudo_regret(&[0.5; 16], &[1; 16]), Ok(0.0));
        // The 100000 bound is on the total across arms: 50000 + 50001 is over it.
        let split = pseudo_regret(&[1.0, 0.5], &[50_000, 50_001]);
        assert_eq!(split, Err(E::Rounds));
        // Row 6 comes after rows 3 and 4.
        let low = [1e-60, 0.5];
        assert_eq!(pseudo_regret(&low, &[u64::MAX, 1]), Err(E::Rounds));
        assert_eq!(pseudo_regret(&low, &[0, 0]), Err(E::Empty));
    }
}

#[cfg(test)]
mod floor_margin_pins {
    use super::{pseudo_regret, BanditError as E};

    #[test]
    fn floor_five_percent_below_refused_and_above_accepted() {
        // 9.5e-51 is 5 percent below MIN_MEAN 1e-50: OutOfRange at index 0.
        assert_eq!(
            pseudo_regret(&[9.5e-51, 1.0], &[1, 0]),
            Err(E::OutOfRange { index: 0 })
        );
        // 1.05e-50 is 5 percent above the floor: accepted. Gap 1.0 - 1.05e-50 rounds to 1.0 in f64.
        assert_eq!(pseudo_regret(&[1.05e-50, 1.0], &[1, 0]), Ok(1.0));
    }
}
