//! N20 (`needleman-wunsch-global-align`): global alignment of two residue sequences
//! with a substitution matrix and a linear gap penalty.
//!
//! Residues are the 20 standard amino acids in [`AA_ORDER`]; letters are
//! case-insensitive and anything else is rejected with [`AlignError`].
//!
//! Tie-break (contract): the traceback starts at `F[n][m]` and at each cell takes the
//! first predecessor that reproduces the cell's score, in this order: (1) diagonal
//! (`a[i]` with `b[j]`), (2) up (`a[i]` against a gap), (3) left (a gap against `b[j]`).

/// Standard amino-acid order used to index the substitution matrix.
pub const AA_ORDER: &[u8; 20] = b"ARNDCQEGHILKMFPSTWYV";

/// A 20x20 substitution matrix indexed by [`AA_ORDER`].
pub type SubstitutionMatrix = [[i32; 20]; 20];

/// PAM250 (Dayhoff) scores; rows and columns follow [`AA_ORDER`].
#[rustfmt::skip]
pub const PAM250: SubstitutionMatrix = [
    [ 2,-2, 0, 0,-2, 0, 0, 1,-1,-1,-2,-1,-1,-3, 1, 1, 1,-6,-3, 0],
    [-2, 6, 0,-1,-4, 1,-1,-3, 2,-2,-3, 3, 0,-4, 0, 0,-1, 2,-4,-2],
    [ 0, 0, 2, 2,-4, 1, 1, 0, 2,-2,-3, 1,-2,-3, 0, 1, 0,-4,-2,-2],
    [ 0,-1, 2, 4,-5, 2, 3, 1, 1,-2,-4, 0,-3,-6,-1, 0, 0,-7,-4,-2],
    [-2,-4,-4,-5,12,-5,-5,-3,-3,-2,-6,-5,-5,-4,-3, 0,-2,-8, 0,-2],
    [ 0, 1, 1, 2,-5, 4, 2,-1, 3,-2,-2, 1,-1,-5, 0,-1,-1,-5,-4,-2],
    [ 0,-1, 1, 3,-5, 2, 4, 0, 1,-2,-3, 0,-2,-5,-1, 0, 0,-7,-4,-2],
    [ 1,-3, 0, 1,-3,-1, 0, 5,-2,-3,-4,-2,-3,-5, 0, 1, 0,-7,-5,-1],
    [-1, 2, 2, 1,-3, 3, 1,-2, 6,-2,-2, 0,-2,-2, 0,-1,-1,-3, 0,-2],
    [-1,-2,-2,-2,-2,-2,-2,-3,-2, 5, 2,-2, 2, 1,-2,-1, 0,-5,-1, 4],
    [-2,-3,-3,-4,-6,-2,-3,-4,-2, 2, 6,-3, 4, 2,-3,-3,-2,-2,-1, 2],
    [-1, 3, 1, 0,-5, 1, 0,-2, 0,-2,-3, 5, 0,-5,-1, 0, 0,-3,-4,-2],
    [-1, 0,-2,-3,-5,-1,-2,-3,-2, 2, 4, 0, 6, 0,-2,-2,-1,-4,-2, 2],
    [-3,-4,-3,-6,-4,-5,-5,-5,-2, 1, 2,-5, 0, 9,-5,-3,-3, 0, 7,-1],
    [ 1, 0, 0,-1,-3, 0,-1, 0, 0,-2,-3,-1,-2,-5, 6, 1, 0,-6,-5,-1],
    [ 1, 0, 1, 0, 0,-1, 0, 1,-1,-1,-3, 0,-2,-3, 1, 2, 1,-2,-3,-1],
    [ 1,-1, 0, 0,-2,-1, 0, 0,-1, 0,-2, 0,-1,-3, 0, 1, 3,-5,-3, 0],
    [-6, 2,-4,-7,-8,-5,-7,-7,-3,-5,-2,-3,-4, 0,-6,-2,-5,17, 0,-6],
    [-3,-4,-2,-4, 0,-4,-4,-5, 0,-1,-1,-4,-2, 7,-5,-3,-3, 0,10,-2],
    [ 0,-2,-2,-2,-2,-2,-2,-1,-2, 4, 2,-2, 2,-1,-1,-1, 0,-6,-2, 4],
];

/// BLOSUM62 (Henikoff and Henikoff, 1992) scores; rows and columns follow [`AA_ORDER`].
#[rustfmt::skip]
pub const BLOSUM62: SubstitutionMatrix = [
    [ 4,-1,-2,-2, 0,-1,-1, 0,-2,-1,-1,-1,-1,-2,-1, 1, 0,-3,-2, 0],
    [-1, 5, 0,-2,-3, 1, 0,-2, 0,-3,-2, 2,-1,-3,-2,-1,-1,-3,-2,-3],
    [-2, 0, 6, 1,-3, 0, 0, 0, 1,-3,-3, 0,-2,-3,-2, 1, 0,-4,-2,-3],
    [-2,-2, 1, 6,-3, 0, 2,-1,-1,-3,-4,-1,-3,-3,-1, 0,-1,-4,-3,-3],
    [ 0,-3,-3,-3, 9,-3,-4,-3,-3,-1,-1,-3,-1,-2,-3,-1,-1,-2,-2,-1],
    [-1, 1, 0, 0,-3, 5, 2,-2, 0,-3,-2, 1, 0,-3,-1, 0,-1,-2,-1,-2],
    [-1, 0, 0, 2,-4, 2, 5,-2, 0,-3,-3, 1,-2,-3,-1, 0,-1,-3,-2,-2],
    [ 0,-2, 0,-1,-3,-2,-2, 6,-2,-4,-4,-2,-3,-3,-2, 0,-2,-2,-3,-3],
    [-2, 0, 1,-1,-3, 0, 0,-2, 8,-3,-3,-1,-2,-1,-2,-1,-2,-2, 2,-3],
    [-1,-3,-3,-3,-1,-3,-3,-4,-3, 4, 2,-3, 1, 0,-3,-2,-1,-3,-1, 3],
    [-1,-2,-3,-4,-1,-2,-3,-4,-3, 2, 4,-2, 2, 0,-3,-2,-1,-2,-1, 1],
    [-1, 2, 0,-1,-3, 1, 1,-2,-1,-3,-2, 5,-1,-3,-1, 0,-1,-3,-2,-2],
    [-1,-1,-2,-3,-1, 0,-2,-3,-2, 1, 2,-1, 5, 0,-2,-1,-1,-1,-1, 1],
    [-2,-3,-3,-3,-2,-3,-3,-3,-1, 0, 0,-3, 0, 6,-4,-2,-2, 1, 3,-1],
    [-1,-2,-2,-1,-3,-1,-1,-2,-2,-3,-3,-1,-2,-4, 7,-1,-1,-4,-3,-2],
    [ 1,-1, 1, 0,-1, 0, 0, 0,-1,-2,-2, 0,-1,-2,-1, 4, 1,-3,-2,-2],
    [ 0,-1, 0,-1,-1,-1,-1,-2,-2,-1,-1,-1,-1,-2,-1, 1, 5,-2,-2, 0],
    [-3,-3,-4,-4,-2,-2,-3,-2,-2,-3,-2,-3,-1, 1,-4,-3,-2,11, 2,-3],
    [-2,-2,-2,-3,-2,-1,-2,-3, 2,-1,-1,-2,-1, 3,-3,-2,-2, 2, 7,-1],
    [ 0,-3,-3,-3,-1,-2,-2,-3,-3, 3, 1,-2, 1,-1,-2,-2, 0,-3,-1, 4],
];

/// One optimal global alignment; gaps are `b'-'` and both rows have equal length.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Alignment {
    pub score: i32,
    pub aligned_a: Vec<u8>,
    pub aligned_b: Vec<u8>,
}

/// Input error: a residue outside the 20 standard amino acids, or a gap penalty whose
/// scores could overflow `i32`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AlignError {
    UnknownResidue(u8),
    GapOutOfRange(i32),
}

fn indices(seq: &[u8]) -> Result<Vec<usize>, AlignError> {
    seq.iter()
        .map(|&c| {
            AA_ORDER
                .iter()
                .position(|&x| x == c.to_ascii_uppercase())
                .ok_or(AlignError::UnknownResidue(c))
        })
        .collect()
}

/// Global alignment of `a` and `b` under `matrix`; `gap` (normally negative) is added
/// per gapped position. Ties are broken as described in the module docs.
pub fn needleman_wunsch(
    a: &[u8],
    b: &[u8],
    matrix: &SubstitutionMatrix,
    gap: i32,
) -> Result<Alignment, AlignError> {
    let (ia, ib) = (indices(a)?, indices(b)?);
    check_gap_range(ia.len(), ib.len(), gap)?;
    let f = fill_scores(&ia, &ib, matrix, gap);
    let (aligned_a, aligned_b) = traceback(&f, a, b, &ia, &ib, matrix, gap);
    Ok(Alignment {
        score: f[ia.len()][ib.len()],
        aligned_a,
        aligned_b,
    })
}

/// Refuses gap penalties whose scores could overflow `i32` for sequences of these lengths.
/// Every cell and every candidate sum is at most (n + m + 1) * max(17, |gap|) in
/// magnitude (17 is the largest |entry| in PAM250).
fn check_gap_range(n: usize, m: usize, gap: i32) -> Result<(), AlignError> {
    if (n + m + 1) as i64 * gap.unsigned_abs().max(17) as i64 > i32::MAX as i64 {
        return Err(AlignError::GapOutOfRange(gap));
    }
    Ok(())
}

/// Substitution score for aligning `a[i - 1]` with `b[j - 1]` (1-based DP indices).
fn pair_score(matrix: &SubstitutionMatrix, ia: &[usize], ib: &[usize], i: usize, j: usize) -> i32 {
    matrix[ia[i - 1]][ib[j - 1]]
}

/// Linear-gap boundary: `F[i][0] = i * gap` and `F[0][j] = j * gap`.
fn fill_boundary(f: &mut [Vec<i32>], gap: i32) {
    for (i, row) in f.iter_mut().enumerate() {
        row[0] = gap * i as i32;
    }
    for (j, cell) in f[0].iter_mut().enumerate() {
        *cell = gap * j as i32;
    }
}

/// Best score for cell `(i, j)` from its diagonal, up and left predecessors.
fn cell_score(
    f: &[Vec<i32>],
    matrix: &SubstitutionMatrix,
    ia: &[usize],
    ib: &[usize],
    gap: i32,
    i: usize,
    j: usize,
) -> i32 {
    (f[i - 1][j - 1] + pair_score(matrix, ia, ib, i, j))
        .max(f[i - 1][j] + gap)
        .max(f[i][j - 1] + gap)
}

/// The `(n + 1) x (m + 1)` Needleman-Wunsch score matrix.
fn fill_scores(ia: &[usize], ib: &[usize], matrix: &SubstitutionMatrix, gap: i32) -> Vec<Vec<i32>> {
    let mut f = vec![vec![0i32; ib.len() + 1]; ia.len() + 1];
    fill_boundary(&mut f, gap);
    for i in 1..=ia.len() {
        for j in 1..=ib.len() {
            f[i][j] = cell_score(&f, matrix, ia, ib, gap, i, j);
        }
    }
    f
}

/// Traceback step 1: the diagonal predecessor reproduces `F[i][j]`.
fn is_diagonal(
    f: &[Vec<i32>],
    matrix: &SubstitutionMatrix,
    ia: &[usize],
    ib: &[usize],
    i: usize,
    j: usize,
) -> bool {
    i > 0 && j > 0 && f[i][j] == f[i - 1][j - 1] + pair_score(matrix, ia, ib, i, j)
}

/// Traceback step 2: the up predecessor (`a[i]` against a gap) reproduces `F[i][j]`.
fn is_up(f: &[Vec<i32>], gap: i32, i: usize, j: usize) -> bool {
    i > 0 && f[i][j] == f[i - 1][j] + gap
}

/// Walks the matrix back from `F[n][m]` to `F[0][0]`, applying the tie-break order.
/// Returns the two aligned rows in forward order.
fn traceback(
    f: &[Vec<i32>],
    a: &[u8],
    b: &[u8],
    ia: &[usize],
    ib: &[usize],
    matrix: &SubstitutionMatrix,
    gap: i32,
) -> (Vec<u8>, Vec<u8>) {
    let (mut i, mut j) = (ia.len(), ib.len());
    let (mut row_a, mut row_b) = (Vec::new(), Vec::new());
    while i > 0 || j > 0 {
        if is_diagonal(f, matrix, ia, ib, i, j) {
            row_a.push(a[i - 1]);
            row_b.push(b[j - 1]);
            i -= 1;
            j -= 1;
        } else if is_up(f, gap, i, j) {
            row_a.push(a[i - 1]);
            row_b.push(b'-');
            i -= 1;
        } else {
            row_a.push(b'-');
            row_b.push(b[j - 1]);
            j -= 1;
        }
    }
    row_a.reverse();
    row_b.reverse();
    (row_a, row_b)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn score(a: &str, b: &str, gap: i32) -> i32 {
        needleman_wunsch(a.as_bytes(), b.as_bytes(), &PAM250, gap)
            .unwrap()
            .score
    }

    #[test]
    fn known_matrix_entries() {
        assert_eq!((PAM250[0][0], PAM250[17][17], PAM250[4][4]), (2, 17, 12));
    }

    #[test]
    fn matrix_is_symmetric() {
        for i in 0..20 {
            for j in 0..20 {
                assert_eq!(PAM250[i][j], PAM250[j][i]);
            }
        }
    }

    #[test]
    fn known_scores_for_small_pairs() {
        assert_eq!(score("AW", "AW", -5), 19);
        assert_eq!(score("aw", "AW", -5), 19);
        assert_eq!(score("AWC", "AC", -4), 10);
        assert_eq!(score("", "", -4), 0);
    }

    #[test]
    fn traceback_takes_gap_in_b_when_a_is_longer() {
        let r = needleman_wunsch(b"AWC", b"AC", &PAM250, -4).unwrap();
        assert_eq!(
            (r.aligned_a, r.aligned_b),
            (b"AWC".to_vec(), b"A-C".to_vec())
        );
    }

    #[test]
    fn traceback_takes_gap_in_a_when_b_is_longer() {
        let r = needleman_wunsch(b"AC", b"AWC", &PAM250, -4).unwrap();
        assert_eq!(
            (r.aligned_a, r.aligned_b),
            (b"A-C".to_vec(), b"AWC".to_vec())
        );
    }

    #[test]
    fn empty_sequences_hit_the_boundary_traceback() {
        let r = needleman_wunsch(b"", b"AC", &PAM250, -4).unwrap();
        assert_eq!(
            (r.score, r.aligned_a, r.aligned_b),
            (-8, b"--".to_vec(), b"AC".to_vec())
        );
        let r = needleman_wunsch(b"AC", b"", &PAM250, -4).unwrap();
        assert_eq!(
            (r.score, r.aligned_a, r.aligned_b),
            (-8, b"AC".to_vec(), b"--".to_vec())
        );
    }

    #[test]
    fn gap_overflowing_input_is_refused() {
        assert_eq!(
            needleman_wunsch(b"AAA", b"A", &PAM250, -1_000_000_000),
            Err(AlignError::GapOutOfRange(-1_000_000_000))
        );
    }

    #[test]
    fn positive_gap_is_added_per_gapped_position() {
        // F[1][1] = max(-6 mismatch, 0 + 1 + 1 gap) = 2: two gaps at +1 each.
        let r = needleman_wunsch(b"A", b"W", &PAM250, 1).unwrap();
        assert_eq!(
            (r.score, r.aligned_a, r.aligned_b),
            (2, b"-A".to_vec(), b"W-".to_vec())
        );
    }

    #[test]
    fn i32_min_gap_is_refused_without_overflow() {
        assert_eq!(
            needleman_wunsch(b"AAA", b"A", &PAM250, i32::MIN),
            Err(AlignError::GapOutOfRange(i32::MIN))
        );
    }

    #[test]
    fn largest_accepted_gap_scores_without_overflow() {
        // n + m + 1 = 5, so the largest accepted |gap| is i32::MAX / 5.
        let r = needleman_wunsch(b"AAA", b"A", &PAM250, -429_496_729).unwrap();
        assert_eq!(r.score, 2 - 2 * 429_496_729);
        assert_eq!(
            needleman_wunsch(b"AAA", b"A", &PAM250, -429_496_730),
            Err(AlignError::GapOutOfRange(-429_496_730))
        );
    }

    #[test]
    fn unknown_residue_is_rejected_in_either_sequence() {
        assert_eq!(
            needleman_wunsch(b"AX", b"A", &PAM250, -4),
            Err(AlignError::UnknownResidue(b'X'))
        );
        assert_eq!(
            needleman_wunsch(b"A", b"AZ", &PAM250, -4),
            Err(AlignError::UnknownResidue(b'Z'))
        );
    }

    #[test]
    fn blosum62_is_symmetric() {
        for i in 0..20 {
            for j in 0..20 {
                assert_eq!(BLOSUM62[i][j], BLOSUM62[j][i], "cell ({i}, {j})");
            }
        }
    }

    #[test]
    fn blosum62_known_diagonal_entries() {
        let idx = |c: u8| AA_ORDER.iter().position(|&x| x == c).unwrap();
        assert_eq!(BLOSUM62[idx(b'W')][idx(b'W')], 11);
        assert_eq!(BLOSUM62[idx(b'A')][idx(b'A')], 4);
        assert_eq!(BLOSUM62[idx(b'C')][idx(b'C')], 9);
    }

    #[test]
    fn blosum62_score_differs_from_pam250() {
        let blosum = needleman_wunsch(b"AW", b"AW", &BLOSUM62, -5).unwrap();
        let pam = needleman_wunsch(b"AW", b"AW", &PAM250, -5).unwrap();
        assert_eq!(blosum.score, 15);
        assert_eq!(pam.score, 19);
        assert_ne!(blosum.score, pam.score);
    }
}

#[cfg(test)]
mod check_gap_range_boundary_tests {
    use super::*;

    // Product (n + m + 1) * 17 with m = 0 and gap = 0; i32::MAX = 2_147_483_647.
    #[test]
    fn product_about_0_95_of_i32_max_is_accepted() {
        // 120_006_439 * 17 = 2_040_109_463.
        assert_eq!(check_gap_range(120_006_438, 0, 0), Ok(()));
    }

    #[test]
    fn product_about_1_05_of_i32_max_is_refused() {
        // 132_638_695 * 17 = 2_254_857_815.
        assert_eq!(
            check_gap_range(132_638_694, 0, 0),
            Err(AlignError::GapOutOfRange(0))
        );
    }
}
