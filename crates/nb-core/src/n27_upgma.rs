//! N27 kernel (`nb-pack-27`, slice 1 of #170, ticket #283): input validation for a row-major
//! `n` by `n` distance matrix. [`validate_matrix`] accepts exactly the declared domain below and
//! returns an [`UpgmaError`] for anything else; it never panics.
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

#[cfg(test)]
mod tests {
    use super::*;
    use UpgmaError as E;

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
