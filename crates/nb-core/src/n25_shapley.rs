//! N25 kernel (`shapley-additive-feature-attribution`, slice 1 of #168): exact Shapley values of
//! a cooperative game given as its value table. Player `i` is bit `i` of a coalition mask, so
//! `values[mask]` is `v(S)` for the coalition `S` of set bits. Invalid input returns a
//! [`ShapleyError`]; the kernel never panics.
//!
//! `phi_i = sum over S not containing i of w(|S|) * (v(S + i) - v(S))`, `w(k) = k! (n-k-1)! / n!`.
//!
//! # Declared input domain
//! `1 <= n <= MAX_PLAYERS` (10), `values.len() == 2^n`, every `v(S)` is `0.0` or has magnitude
//! in `[1e-50, 1e50]`.
//!
//! # Error precedence (the first failing check decides the variant)
//! | # | Case | Variant |
//! |---|------|---------|
//! | 1 | `n > 10` | `TooManyPlayers { n }` |
//! | 2 | table non-empty and length `!= 2^n` | `LengthMismatch { expected, got }` |
//! | 3 | length `== 0`, or `n == 0` | `Empty` |
//! | 4 | some entry is NaN or infinite | `NonFinite { index }`, first such |
//! | 5 | some nonzero entry has magnitude outside `[1e-50, 1e50]` | `OutOfRange { index }`, first such |
//!
//! Adjacent pairs: `(0, [1.0, 2.0])` is row 2, not row 3; `(0, [NaN])` is row 3, not row 4;
//! `(1, [1e60, NaN])` is row 4, not row 5.
//!
//! # Error bound and efficiency
//! With `u = 2^-53` and `A_i = sum over S not containing i of w(|S|) |v(S + i) - v(S)|` (exact),
//! each computed `phi_i` satisfies `|phi_i - phi_i_exact| <= 4u |phi_i_exact| + 8u A_i`. Each term
//! has three roundings (difference, weight, product); Neumaier summation adds `2u |sum|` plus
//! `O(512^2 u^2)` terms. Efficiency: `|sum_i phi_i - (v(all) - v(empty))| <= 16u sum_i A_i`
//! (12u from the per-player bounds, since `|phi_i| <= A_i`, and 2u from the final sum).
//! The kernel does not check this at run time.
//!
//! # Normal range
//! A nonzero difference is a multiple of `2^-219` (every float of magnitude at least `2^-167`
//! is), so `2^-219 <= |d| <= 2e50`. Weights lie in `[1/1260, 1]`, so each nonzero product lies in
//! `[1e-70, 2e50]`. A sum has at most `2^9 = 512` terms, so partial sums stay below `1e54`.
//! The exact product `w(k) d` is not dyadic in general (`w(0) = 1/3` for `n = 3`), so it is not a
//! multiple of `2^-282`. The computed product is: `1/1260 > 2^-11` and `|d| >= 2^-219` give a
//! computed product at least `2^-230`, a float whose ulp is at least `2^-282`. By induction, every
//! computed partial sum and Neumaier error term is `0` or a multiple of `2^-282` of magnitude at
//! least `2^-282` (about 1e-85): a multiple of `2^-282` below `2^-230` is exact, and one above
//! rounds to a multiple of its own ulp. All nonzero intermediates lie in the normal range.

/// Largest supported player count; the table then has `2^10 = 1024` entries.
pub const MAX_PLAYERS: usize = 10;

/// Magnitude bounds of a nonzero table entry (the domain's `[1e-50, 1e50]`).
const MIN_MAGNITUDE: f64 = 1e-50;
const MAX_MAGNITUDE: f64 = 1e50;

/// Failure of a Shapley kernel call. See the module doc for the check order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ShapleyError {
    /// `n > MAX_PLAYERS`. Checked first, so no table is read.
    TooManyPlayers { n: usize },
    /// The table is non-empty and its length is not `2^n`. `expected` is `2^n`, `got` the length.
    LengthMismatch { expected: usize, got: usize },
    /// The table has length 0, or `n == 0` (no players).
    Empty,
    /// Some entry is NaN or infinite. `index` is the first such entry.
    NonFinite { index: usize },
    /// Every entry is finite, and some nonzero entry has magnitude outside `[1e-50, 1e50]`.
    /// `index` is the first such entry.
    OutOfRange { index: usize },
}

fn factorial(k: usize) -> f64 {
    (1..=k).map(|j| j as f64).product()
}

/// `w(k) = k! (n - k - 1)! / n!`, for `k <= n - 1`. Each factorial is exact for n <= 10.
fn weight(k: usize, n: usize) -> f64 {
    factorial(k) * factorial(n - k - 1) / factorial(n)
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

/// Exact Shapley value of player `i`, summing its marginal contributions in mask order.
fn player_value(i: usize, n: usize, v: &[f64]) -> f64 {
    let bit = 1_usize << i;
    let terms: Vec<f64> = (0..v.len())
        .filter(|s| (s & bit) == 0)
        .map(|s| weight(s.count_ones() as usize, n) * (v[s | bit] - v[s]))
        .collect();
    neumaier_sum(&terms)
}

/// Exact Shapley values `phi_0..phi_{n-1}` of the `n`-player game with value table `v`.
pub fn shapley(n: usize, v: &[f64]) -> Result<Vec<f64>, ShapleyError> {
    if n > MAX_PLAYERS {
        return Err(ShapleyError::TooManyPlayers { n });
    }
    let expected = 1_usize << n;
    if !v.is_empty() && v.len() != expected {
        return Err(ShapleyError::LengthMismatch {
            expected,
            got: v.len(),
        });
    }
    if v.is_empty() || n == 0 {
        return Err(ShapleyError::Empty);
    }
    if let Some(index) = v.iter().position(|x| !x.is_finite()) {
        return Err(ShapleyError::NonFinite { index });
    }
    let range = |x: &f64| *x != 0.0 && !(MIN_MAGNITUDE..=MAX_MAGNITUDE).contains(&x.abs());
    if let Some(index) = v.iter().position(range) {
        return Err(ShapleyError::OutOfRange { index });
    }
    Ok((0..n).map(|i| player_value(i, n, v)).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ShapleyError as E;

    const U: f64 = f64::EPSILON / 2.0;

    /// Checks each `got[i]` against `want[i]` within the documented bound `4u|want| + 8u A`.
    fn within(got: &[f64], want: &[f64], big_a: &[f64]) {
        for ((g, w), a) in got.iter().zip(want).zip(big_a) {
            let tol = 4.0 * U * w.abs() + 8.0 * U * a;
            assert!((g - w).abs() <= tol, "got {got:?}, want {want:?}");
        }
    }

    #[test]
    fn two_player_game_is_exact() {
        // Weights are 1/2. phi_0 = (1 + 2) / 2 = 1.5; phi_1 = (2 + 3) / 2 = 2.5.
        assert_eq!(shapley(2, &[0.0, 1.0, 2.0, 4.0]), Ok(vec![1.5, 2.5]));
    }

    #[test]
    fn glove_game_matches_textbook() {
        // v(S) = 1 iff S holds player 0 and one of players 1, 2. Textbook: (2/3, 1/6, 1/6).
        // Differences are 0 or 1, so A_i sums the weights where d = 1: A_0 = 2/3, A_1 = A_2 = 1/6.
        let v = [0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 1.0];
        let phi = shapley(3, &v).unwrap();
        let want = [2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0];
        within(&phi, &want, &[2.0 / 3.0, 1.0 / 6.0, 1.0 / 6.0]);
        // Efficiency: v(N) - v(empty) = 1 and sum A = 1, so the tolerance is 16u.
        assert!((neumaier_sum(&phi) - 1.0).abs() <= 16.0 * U);
    }

    #[test]
    fn symmetric_square_game() {
        // v(S) = |S|^2. Symmetry gives phi = (3, 3, 3); every d > 0, so A_i = 3.
        let phi = shapley(3, &[0.0, 1.0, 1.0, 4.0, 1.0, 4.0, 4.0, 9.0]).unwrap();
        within(&phi, &[3.0; 3], &[3.0; 3]);
        assert!((neumaier_sum(&phi) - 9.0).abs() <= 16.0 * U * 9.0);
    }

    #[test]
    fn additive_game_n5_pins_every_weight() {
        // v(S) = sum of a_i over S, a = [1, 2, 4, 8, 16], so bit i of the mask is player i and
        // every marginal contribution is d = a_i. For player i, the coalitions S without i have
        // |S| = k with C(4, k) of each k. C(4, k) w(k) = 4! / 5! = 1/5, so the weights sum to
        // 5 * 1/5 = 1 and phi_i = a_i. Kernel bound: A_i = a_i, so tol = 12u a_i <= 2.2e-14 < 1e-12.
        let a = [1.0, 2.0, 4.0, 8.0, 16.0];
        let v: Vec<f64> = (0..32_usize)
            .map(|s| {
                (0..5_usize)
                    .filter(|&i| (s >> i) & 1 == 1)
                    .map(|i| a[i])
                    .sum::<f64>()
            })
            .collect();
        let phi = shapley(5, &v).unwrap();
        for (i, (g, w)) in phi.iter().zip(a).enumerate() {
            assert!((g - w).abs() <= 1e-12, "phi_{i} = {g}, want {w}");
        }
    }

    #[test]
    fn max_players_boundary_runs() {
        // n = MAX_PLAYERS = 10 is inclusive. Every d = 0, so phi = 0.
        assert_eq!(shapley(10, &[0.0; 1024]), Ok(vec![0.0; 10]));
        // Additive v(S) = |S|: every d = 1 and C(9, k) w(k) = 1/10, summed over k = 0..9, gives 1.
        let v: Vec<f64> = (0..1024_usize).map(|s| s.count_ones() as f64).collect();
        let phi = shapley(10, &v).unwrap();
        assert!(
            phi.iter().all(|g| (g - 1.0).abs() <= 1e-12),
            "phi = {phi:?}"
        );
    }

    #[test]
    fn one_player_game_is_exact_at_the_range_edges() {
        // n = 1 has weight 1, so phi_0 = v(1) - v(0) exactly.
        assert_eq!(shapley(1, &[0.0, 1e50]), Ok(vec![1e50]));
        assert_eq!(shapley(1, &[-1e50, 0.0]), Ok(vec![1e50]));
        assert_eq!(shapley(1, &[1e-50, 0.0]), Ok(vec![-1e-50]));
    }

    #[test]
    fn error_precedence_table() {
        let len4 = E::LengthMismatch {
            expected: 4,
            got: 3,
        };
        let len1 = E::LengthMismatch {
            expected: 1,
            got: 2,
        };
        let cases: Vec<(usize, Vec<f64>, E)> = vec![
            (11, vec![0.0; 2], E::TooManyPlayers { n: 11 }),
            (usize::MAX, vec![], E::TooManyPlayers { n: usize::MAX }),
            (2, vec![1.0, 2.0, 3.0], len4),
            (0, vec![1.0, 2.0], len1),
            (1, vec![], E::Empty),
            (0, vec![f64::NAN], E::Empty),
            (2, vec![0.0, 1.0, f64::NAN, 3.0], E::NonFinite { index: 2 }),
            (1, vec![1e60, f64::NAN], E::NonFinite { index: 1 }),
            (1, vec![f64::NEG_INFINITY, 1.0], E::NonFinite { index: 0 }),
            (1, vec![1e51, 1.0], E::OutOfRange { index: 0 }),
            (1, vec![1.0, 1e-51], E::OutOfRange { index: 1 }),
            (1, vec![-1e51, 0.0], E::OutOfRange { index: 0 }),
        ];
        for (n, v, want) in cases {
            assert_eq!(shapley(n, &v), Err(want));
        }
    }
}
