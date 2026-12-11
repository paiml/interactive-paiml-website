//! N27 kernel (`nb-pack-27`, slice 1 of #170, ticket #283): UPGMA average-linkage clustering of
//! a row-major `n` by `n` distance matrix. [`validate_matrix`] accepts exactly the declared domain
//! below; [`upgma`] returns an [`UpgmaError`] for anything else. The kernel never panics.
//!
//! # Declared input domain
//! `2 <= n <= 32`, `matrix.len() == n * n`, every entry is either equal to `0` or lies in
//! `[1e-100, 1e6]` (so every entry is nonnegative, and no entry is subnormal), symmetric
//! (`matrix[i][j] == matrix[j][i]`), with a zero diagonal (`matrix[i][i] == 0`).
//!
//! # Error precedence (the first failing check decides the variant)
//! | # | Case | Variant |
//! |---|------|---------|
//! | 1 | `matrix.len() != n * n`, or `n * n` overflows | `LengthMismatch { n, got }` |
//! | 2 | `n == 0` (then `matrix` is empty) | `Empty` |
//! | 3 | `n == 1` or `n > 32` | `TaxaOutOfRange { n }` |
//! | 4 | some entry is NaN or infinite | `NonFinite { index }`, first such (row-major) |
//! | 5 | every entry finite, some entry is neither `0` nor in `[1e-100, 1e6]` | `OutOfRange { index }`, first such |
//! | 6 | every entry in domain, some `matrix[i][j] != matrix[j][i]` with `i < j` | `Asymmetric { i, j }`, first pair in row-major order |
//! | 7 | all of the above pass, some `matrix[i][i] != 0` | `NonZeroDiagonal { index }`, first such |
//!
//! # Output
//! `n - 1` merges. Leaves have cluster ids `0..n`; merge `t` (0-based) creates id `n + t`. Each
//! [`Merge`] lists `a < b` (cluster ids), `height = d(a, b) / 2` and the new cluster `size`.
//!
//! # Tie-break
//! Each step merges the active pair with the smallest distance. Ties go to the lexicographically
//! smallest `(a, b)` with `a < b` by cluster id.
//!
//! # Linkage
//! After merging `a` (size `sa`) and `b` (size `sb`): `d(new, k) = (sa d(a, k) + sb d(b, k)) / (sa + sb)`.
//!
//! # Normal range and error bound
//! Every nonzero entry is at least `1e-100`. A nonzero value built by `t` updates is at least
//! `1e-100 / 32^t`: an update takes `(sa x + sb y) / (sa + sb)` with `sa + sb <= 32`, and that is at
//! least `min(x, y) / 32` over the nonzero inputs. With `t <= 31` (at most `n - 1` merges), every
//! nonzero stored value is at least `1e-100 / 32^31`, about `2.2e-147`, which is normal. Each product
//! `sa x` (`sa >= 1`) is at least `x`, and each sum is at least its nonzero terms, so every
//! intermediate is zero or normal. Every product and sum is at most `2 * 32 * 1e6 = 6.4e7`, so none
//! overflows. Each update then satisfies `|q - M| <= 4u M` for `u = 2^-53` and the exact weighted
//! mean `M` of its stored inputs, since all terms are nonnegative and each of the four roundings is a
//! factor in `[1 - u, 1 + u]`. Over at most 31 nested updates a stored distance is within
//! `(1 + 4u)^31 - 1 <= 125u` of its exact value. Heights are exact halvings of normal values.
//! The kernel does not check this bound at run time.

/// Largest supported taxon count.
pub const MAX_TAXA: usize = 32;

/// Smallest admissible nonzero distance.
pub const MIN_DISTANCE: f64 = 1e-100;

/// Largest admissible distance.
pub const MAX_DISTANCE: f64 = 1e6;

/// Failure of a UPGMA input check. See the module doc for the check order.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UpgmaError {
    /// `matrix.len()` is not `n * n`, or `n * n` overflows. `got` is `matrix.len()`.
    LengthMismatch { n: usize, got: usize },
    /// `n == 0`; the matrix is empty.
    Empty,
    /// `n == 1` or `n > MAX_TAXA`.
    TaxaOutOfRange { n: usize },
    /// Some entry is NaN or infinite. `index` is the first such entry (row-major).
    NonFinite { index: usize },
    /// All entries are finite, and some entry is neither `0` nor in `[MIN_DISTANCE, MAX_DISTANCE]`.
    /// `index` is the first such entry.
    OutOfRange { index: usize },
    /// All entries are in domain, and `matrix[i][j] != matrix[j][i]` for the first pair `i < j`.
    Asymmetric { i: usize, j: usize },
    /// All entries are in domain and symmetric, and some diagonal entry is nonzero.
    /// `index` is the first such.
    NonZeroDiagonal { index: usize },
}

/// Length and emptiness checks (precedence 1 and 2).
fn check_shape(n: usize, len: usize) -> Result<(), UpgmaError> {
    if n.checked_mul(n) != Some(len) {
        return Err(UpgmaError::LengthMismatch { n, got: len });
    }
    if n == 0 {
        return Err(UpgmaError::Empty);
    }
    Ok(())
}

/// Taxon-count check (precedence 3).
fn check_taxa(n: usize) -> Result<(), UpgmaError> {
    if (2..=MAX_TAXA).contains(&n) {
        Ok(())
    } else {
        Err(UpgmaError::TaxaOutOfRange { n })
    }
}

/// Entry checks: finiteness (precedence 4), then the domain (precedence 5).
fn check_entries(matrix: &[f64]) -> Result<(), UpgmaError> {
    if let Some(index) = matrix.iter().position(|v| !v.is_finite()) {
        return Err(UpgmaError::NonFinite { index });
    }
    let in_domain = |v: &f64| *v == 0.0 || (MIN_DISTANCE..=MAX_DISTANCE).contains(v);
    match matrix.iter().position(|v| !in_domain(v)) {
        Some(index) => Err(UpgmaError::OutOfRange { index }),
        None => Ok(()),
    }
}

/// Symmetry check (precedence 6).
fn check_symmetry(n: usize, matrix: &[f64]) -> Result<(), UpgmaError> {
    let asym = (0..n)
        .flat_map(|i| (i + 1..n).map(move |j| (i, j)))
        .find(|&(i, j)| matrix[i * n + j] != matrix[j * n + i]);
    match asym {
        Some((i, j)) => Err(UpgmaError::Asymmetric { i, j }),
        None => Ok(()),
    }
}

/// Zero-diagonal check (precedence 7).
fn check_diagonal(n: usize, matrix: &[f64]) -> Result<(), UpgmaError> {
    match (0..n).find(|&i| matrix[i * n + i] != 0.0) {
        Some(index) => Err(UpgmaError::NonZeroDiagonal { index }),
        None => Ok(()),
    }
}

/// Checks `matrix` against the declared domain, in the precedence order of the module doc.
pub fn validate_matrix(n: usize, matrix: &[f64]) -> Result<(), UpgmaError> {
    check_shape(n, matrix.len())?;
    check_taxa(n)?;
    check_entries(matrix)?;
    check_symmetry(n, matrix)?;
    check_diagonal(n, matrix)
}

/// One merge of the dendrogram. `a < b` are cluster ids; `height` is half the merge distance.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Merge {
    pub a: usize,
    pub b: usize,
    pub height: f64,
    pub size: usize,
}

/// Closest active pair as `(distance, a, b)` with `a < b`. Ties keep the first pair in scan order.
fn closest_pair(dist: &[Vec<f64>], active: &[usize]) -> (f64, usize, usize) {
    let mut best = (dist[active[0]][active[1]], active[0], active[1]);
    for (p, &x) in active.iter().enumerate() {
        for &y in &active[p + 1..] {
            if dist[x][y] < best.0 {
                best = (dist[x][y], x, y);
            }
        }
    }
    best
}

/// Size-weighted average-linkage update: fills row and column `c` for every other active `k`.
fn average_update(
    dist: &mut [Vec<f64>],
    size: &[usize],
    active: &[usize],
    (a, b, c): (usize, usize, usize),
) {
    let (sa, sb) = (size[a] as f64, size[b] as f64);
    for &k in active {
        if k != a && k != b {
            let dk = (sa * dist[a][k] + sb * dist[b][k]) / (sa + sb);
            dist[c][k] = dk;
            dist[k][c] = dk;
        }
    }
}

/// UPGMA average-linkage dendrogram of the `n` taxa in the row-major matrix `matrix`.
pub fn upgma(n: usize, matrix: &[f64]) -> Result<Vec<Merge>, UpgmaError> {
    validate_matrix(n, matrix)?;
    // Validation guarantees n >= 2, so chunks_exact(n) is legal and 2 * n - 1 cannot underflow.
    let total = 2 * n - 1;
    let mut dist = vec![vec![0.0_f64; total]; total];
    for (row, src) in dist.iter_mut().zip(matrix.chunks_exact(n)) {
        row[..n].copy_from_slice(src);
    }
    let mut size = vec![1_usize; total];
    // `active` stays sorted by id, so scan order is lexicographic order of (a, b).
    let mut active: Vec<usize> = (0..n).collect();
    let mut merges = Vec::with_capacity(n - 1);
    for step in 0..n - 1 {
        let (dab, a, b) = closest_pair(&dist, &active);
        let c = n + step;
        average_update(&mut dist, &size, &active, (a, b, c));
        let sc = size[a] + size[b];
        size[c] = sc;
        active.retain(|&x| x != a && x != b);
        active.push(c);
        merges.push(Merge {
            a,
            b,
            height: dab / 2.0,
            size: sc,
        });
    }
    Ok(merges)
}

#[cfg(test)]
mod tests {
    use super::*;
    use UpgmaError as E;

    fn merge(a: usize, b: usize, height: f64, size: usize) -> Merge {
        Merge { a, b, height, size }
    }

    #[test]
    fn upgma_table() {
        type Case<'a> = (usize, &'a [f64], Result<Vec<Merge>, UpgmaError>);
        // Mutant notes (PR 302 survivors):
        // Killed by the n = 4 size-weighted row: it reads dist[4][3] at step 2.
        // Equivalent: the k == a and k == b guard only writes dead rows and columns of a and b.
        // Equivalent: a full ordered-pair scan (x != y) finds the same lexicographic minimum.
        // Each row: (n, matrix, expected). Derivations are given per row.
        let cases: [Case<'_>; 12] = [
            // Step 1: (0,1) at 2 -> height 1, cluster 3 size 2, d(3,2) = (6 + 6) / 2 = 6.
            // Step 2: (2,3) at 6 -> height 3.
            (
                3,
                &[0.0, 2.0, 6.0, 2.0, 0.0, 6.0, 6.0, 6.0, 0.0],
                Ok(vec![merge(0, 1, 1.0, 2), merge(2, 3, 3.0, 3)]),
            ),
            // One merge at distance 3 -> height 1.5.
            (2, &[0.0, 3.0, 3.0, 0.0], Ok(vec![merge(0, 1, 1.5, 2)])),
            // All distances 1. (0,1) first; then d(4,2) = d(4,3) = 1, so (2,3) before (4,5).
            (
                4,
                &[
                    0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 0.0,
                ],
                Ok(vec![
                    merge(0, 1, 0.5, 2),
                    merge(2, 3, 0.5, 2),
                    merge(4, 5, 0.5, 4),
                ]),
            ),
            // Step 1: (0,1) at 1 -> cluster 4 size 2; d(4,2) = (4 + 7) / 2 = 5.5, d(4,3) = 9.
            // Step 2: (2,4) at 5.5 -> cluster 5 size 3; d(5,3) = (1 * 12 + 2 * 9) / 3 = 10
            // (an unweighted mean would give 10.5). Step 3: (3,5) at 10 -> height 5.
            (
                4,
                &[
                    0.0, 1.0, 4.0, 9.0, 1.0, 0.0, 7.0, 9.0, 4.0, 7.0, 0.0, 12.0, 9.0, 9.0, 12.0,
                    0.0,
                ],
                Ok(vec![
                    merge(0, 1, 0.5, 2),
                    merge(2, 4, 2.75, 3),
                    merge(3, 5, 5.0, 4),
                ]),
            ),
            // Clusters {0,1} at height 1 and {2,3} at height 2; the groups join at height 4.
            (
                4,
                &[
                    0.0, 2.0, 8.0, 8.0, 2.0, 0.0, 8.0, 8.0, 8.0, 8.0, 0.0, 4.0, 8.0, 8.0, 4.0, 0.0,
                ],
                Ok(vec![
                    merge(0, 1, 1.0, 2),
                    merge(2, 3, 2.0, 2),
                    merge(4, 5, 4.0, 4),
                ]),
            ),
            // n = 1 is refused by validation (TaxaOutOfRange) before any merge.
            (1, &[0.0], Err(E::TaxaOutOfRange { n: 1 })),
            // Length 3 is not n * n = 4: LengthMismatch { n: 2, got: 3 }.
            (2, &[0.0, 1.0, 1.0], Err(E::LengthMismatch { n: 2, got: 3 })),
            // Length 0 = 0 * 0 passes the shape check, then n == 0: Empty.
            (0, &[], Err(E::Empty)),
            // Entry 1 is NaN, the first non-finite entry (row-major): NonFinite { index: 1 }.
            (
                2,
                &[0.0, f64::NAN, 1.0, 0.0],
                Err(E::NonFinite { index: 1 }),
            ),
            // Entry 1 is -1, finite but outside {0} and [1e-100, 1e6]: OutOfRange { index: 1 }.
            (2, &[0.0, -1.0, -1.0, 0.0], Err(E::OutOfRange { index: 1 })),
            // Pair (0,1): 1 != 2 = matrix[1][0]: Asymmetric { i: 0, j: 1 }.
            (2, &[0.0, 1.0, 2.0, 0.0], Err(E::Asymmetric { i: 0, j: 1 })),
            // Symmetric, but diagonal entry 0 is 1, not 0: NonZeroDiagonal { index: 0 }.
            (
                2,
                &[1.0, 1.0, 1.0, 0.0],
                Err(E::NonZeroDiagonal { index: 0 }),
            ),
        ];
        for (n, d, want) in cases {
            assert_eq!(upgma(n, d), want, "n={n}");
        }
    }

    #[test]
    fn in_domain_matrices_are_accepted() {
        assert_eq!(validate_matrix(2, &[0.0, 1.0, 1.0, 0.0]), Ok(()));
        // Smallest nonzero and largest admissible entries are inclusive bounds.
        assert_eq!(validate_matrix(2, &[0.0, 1e-100, 1e-100, 0.0]), Ok(()));
        assert_eq!(validate_matrix(2, &[0.0, 1e6, 1e6, 0.0]), Ok(()));
        // A zero diagonal of either sign is zero.
        assert_eq!(validate_matrix(2, &[-0.0, 1.0, 1.0, 0.0]), Ok(()));
        assert_eq!(validate_matrix(32, &vec![0.0; 32 * 32]), Ok(()));
    }

    #[test]
    fn upgma_at_max_taxa() {
        // n = 32 (MAX_TAXA), all distances 1, so every height is 0.5. Ties go to the smallest pair:
        // level k merges pairs of size 2^k, the last merge is (60, 61) of size 32, cluster 62.
        let n = MAX_TAXA;
        let matrix: Vec<f64> = (0..n * n).map(|k| f64::from(k / n != k % n)).collect();
        let merges = upgma(n, &matrix).expect("n = 32 is in domain");
        assert_eq!(merges.len(), n - 1);
        assert_eq!(merges[0], merge(0, 1, 0.5, 2));
        assert_eq!(merges[n - 2], merge(60, 61, 0.5, 32));
        assert!(merges.iter().all(|m| m.height == 0.5));
    }

    #[test]
    fn invalid_input_table() {
        let nan = f64::NAN;
        let inf = f64::INFINITY;
        let cases: Vec<(usize, Vec<f64>, E)> = vec![
            (0, vec![0.0], E::LengthMismatch { n: 0, got: 1 }),
            (
                usize::MAX,
                vec![],
                E::LengthMismatch {
                    n: usize::MAX,
                    got: 0,
                },
            ),
            (2, vec![0.0; 3], E::LengthMismatch { n: 2, got: 3 }),
            (0, vec![], E::Empty),
            (1, vec![0.0], E::TaxaOutOfRange { n: 1 }),
            (33, vec![nan; 33 * 33], E::TaxaOutOfRange { n: 33 }),
            (2, vec![0.0, nan, 1.0, 0.0], E::NonFinite { index: 1 }),
            (2, vec![0.0, inf, 2.0, 0.0], E::NonFinite { index: 1 }),
            (2, vec![0.0, -1.0, -1.0, 0.0], E::OutOfRange { index: 1 }),
            (2, vec![0.0, 2e6, 1.0, 0.0], E::OutOfRange { index: 1 }),
            (
                2,
                vec![0.0, 5e-324, 5e-324, 0.0],
                E::OutOfRange { index: 1 },
            ),
            (
                2,
                vec![0.0, 1e-101, 1e-101, 0.0],
                E::OutOfRange { index: 1 },
            ),
            (2, vec![0.0, 1.0, 2.0, 0.0], E::Asymmetric { i: 0, j: 1 }),
            (2, vec![1.0, 1.0, 2.0, 0.0], E::Asymmetric { i: 0, j: 1 }),
            (2, vec![1.0, 1.0, 1.0, 0.0], E::NonZeroDiagonal { index: 0 }),
            (2, vec![0.0, 1.0, 1.0, 0.5], E::NonZeroDiagonal { index: 1 }),
        ];
        for (n, m, want) in cases {
            assert_eq!(validate_matrix(n, &m), Err(want), "n={n}, m={m:?}");
        }
    }
}
