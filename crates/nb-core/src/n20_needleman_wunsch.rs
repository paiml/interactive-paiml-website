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
    let (n, m) = (ia.len(), ib.len());
    // Every cell and every candidate sum is at most (n + m + 1) * max(17, |gap|) in
    // magnitude (17 is the largest |entry| in PAM250); refuse gaps that could overflow.
    if (n + m + 1) as i64 * gap.unsigned_abs().max(17) as i64 > i32::MAX as i64 {
        return Err(AlignError::GapOutOfRange(gap));
    }
    let sub = |i: usize, j: usize| matrix[ia[i - 1]][ib[j - 1]];

    let mut f = vec![vec![0i32; m + 1]; n + 1];
    for (i, row) in f.iter_mut().enumerate() {
        row[0] = gap * i as i32;
    }
    for (j, cell) in f[0].iter_mut().enumerate() {
        *cell = gap * j as i32;
    }
    for i in 1..=n {
        for j in 1..=m {
            f[i][j] = (f[i - 1][j - 1] + sub(i, j))
                .max(f[i - 1][j] + gap)
                .max(f[i][j - 1] + gap);
        }
    }

    let (mut i, mut j) = (n, m);
    let (mut row_a, mut row_b) = (Vec::new(), Vec::new());
    while i > 0 || j > 0 {
        if i > 0 && j > 0 && f[i][j] == f[i - 1][j - 1] + sub(i, j) {
            row_a.push(a[i - 1]);
            row_b.push(b[j - 1]);
            i -= 1;
            j -= 1;
        } else if i > 0 && f[i][j] == f[i - 1][j] + gap {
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
    Ok(Alignment {
        score: f[n][m],
        aligned_a: row_a,
        aligned_b: row_b,
    })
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
}
