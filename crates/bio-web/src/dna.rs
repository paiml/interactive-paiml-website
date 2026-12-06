//! Local Smith-Waterman sequence alignment (Smith & Waterman 1981; Gotoh 1982),
//! 64-codon standard genetic code translation, and reverse complement.

/// Scoring scheme for local alignment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AlignScoring {
    pub match_score: i32,
    pub mismatch_penalty: i32,
    pub gap_penalty: i32,
}

impl Default for AlignScoring {
    fn default() -> Self {
        Self {
            match_score: 3,
            mismatch_penalty: -2,
            gap_penalty: -2,
        }
    }
}

/// Traceback step direction in the Smith-Waterman DP table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TraceDir {
    Stop,
    Diag,
    Up,
    Left,
}

/// Full result of a local Smith-Waterman alignment.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AlignmentResult {
    pub rows: usize,
    pub cols: usize,
    pub matrix: Vec<i32>,
    pub dirs: Vec<TraceDir>,
    pub max_score: i32,
    pub max_pos: (usize, usize),
    pub path: Vec<(usize, usize)>,
    pub aligned_a: Vec<u8>,
    pub aligned_b: Vec<u8>,
    pub trace_score: i32,
}

impl AlignmentResult {
    /// Safe matrix accessor with bounds guard.
    #[must_use]
    pub fn cell(&self, row: usize, col: usize) -> i32 {
        if row >= self.rows || col >= self.cols {
            return 0;
        }
        self.matrix.get(row * self.cols + col).copied().unwrap_or(0)
    }

    /// Verify core Smith-Waterman invariants: all `H[i,j] >= 0` and traceback score equals `max_score`.
    #[must_use]
    pub fn invariants_hold(&self) -> bool {
        let non_neg = self.matrix.iter().all(|&v| v >= 0);
        non_neg && self.trace_score == self.max_score
    }
}

/// Standard 64-codon genetic code table (DNA alphabet `A, C, G, T`).
/// `*` denotes a translation stop codon (`TAA`, `TAG`, `TGA`).
pub const CODON_TABLE: [([u8; 3], char); 64] = [
    (*b"AAA", 'K'),
    (*b"AAC", 'N'),
    (*b"AAG", 'K'),
    (*b"AAT", 'N'),
    (*b"ACA", 'T'),
    (*b"ACC", 'T'),
    (*b"ACG", 'T'),
    (*b"ACT", 'T'),
    (*b"AGA", 'R'),
    (*b"AGC", 'S'),
    (*b"AGG", 'R'),
    (*b"AGT", 'S'),
    (*b"ATA", 'I'),
    (*b"ATC", 'I'),
    (*b"ATG", 'M'),
    (*b"ATT", 'I'),
    (*b"CAA", 'Q'),
    (*b"CAC", 'H'),
    (*b"CAG", 'Q'),
    (*b"CAT", 'H'),
    (*b"CCA", 'P'),
    (*b"CCC", 'P'),
    (*b"CCG", 'P'),
    (*b"CCT", 'P'),
    (*b"CGA", 'R'),
    (*b"CGC", 'R'),
    (*b"CGG", 'R'),
    (*b"CGT", 'R'),
    (*b"CTA", 'L'),
    (*b"CTC", 'L'),
    (*b"CTG", 'L'),
    (*b"CTT", 'L'),
    (*b"GAA", 'E'),
    (*b"GAC", 'D'),
    (*b"GAG", 'E'),
    (*b"GAT", 'D'),
    (*b"GCA", 'A'),
    (*b"GCC", 'A'),
    (*b"GCG", 'A'),
    (*b"GCT", 'A'),
    (*b"GGA", 'G'),
    (*b"GGC", 'G'),
    (*b"GGG", 'G'),
    (*b"GGT", 'G'),
    (*b"GTA", 'V'),
    (*b"GTC", 'V'),
    (*b"GTG", 'V'),
    (*b"GTT", 'V'),
    (*b"TAA", '*'),
    (*b"TAC", 'Y'),
    (*b"TAG", '*'),
    (*b"TAT", 'Y'),
    (*b"TCA", 'S'),
    (*b"TCC", 'S'),
    (*b"TCG", 'S'),
    (*b"TCT", 'S'),
    (*b"TGA", '*'),
    (*b"TGC", 'C'),
    (*b"TGG", 'W'),
    (*b"TGT", 'C'),
    (*b"TTA", 'L'),
    (*b"TTC", 'F'),
    (*b"TTG", 'L'),
    (*b"TTT", 'F'),
];

/// Map a DNA base (`A, C, G, T`, case-insensitive; `U` treated as `T`) to `0..4`.
#[must_use]
fn base_index(base: u8) -> Option<usize> {
    match base.to_ascii_uppercase() {
        b'A' => Some(0),
        b'C' => Some(1),
        b'G' => Some(2),
        b'T' | b'U' => Some(3),
        _ => None,
    }
}

/// Translate a single 3-base DNA/RNA codon into its 1-letter amino acid code (`*` for stop).
#[must_use]
pub fn translate_codon(codon: [u8; 3]) -> Option<char> {
    let i0 = base_index(codon[0])?;
    let i1 = base_index(codon[1])?;
    let i2 = base_index(codon[2])?;
    let idx = i0 * 16 + i1 * 4 + i2;
    CODON_TABLE.get(idx).map(|&(_, aa)| aa)
}

/// Translate a DNA sequence in frame 0 (complete triplets only).
#[must_use]
pub fn translate_dna(seq: &[u8]) -> String {
    let mut out = String::with_capacity(seq.len() / 3);
    for &chunk in seq.as_chunks::<3>().0 {
        let aa = translate_codon(chunk).unwrap_or('?');
        out.push(aa);
    }
    out
}

/// 3-letter label for common HBB teaching amino acids.
#[must_use]
pub fn amino_acid_3letter(aa: char) -> &'static str {
    match aa {
        'A' => "Ala",
        'C' => "Cys",
        'D' => "Asp",
        'E' => "Glu",
        'F' => "Phe",
        'G' => "Gly",
        'H' => "His",
        'I' => "Ile",
        'K' => "Lys",
        'L' => "Leu",
        'M' => "Met",
        'N' => "Asn",
        'P' => "Pro",
        'Q' => "Gln",
        'R' => "Arg",
        'S' => "Ser",
        'T' => "Thr",
        'V' => "Val",
        'W' => "Trp",
        'Y' => "Tyr",
        '*' => "Ter",
        _ => "Unk",
    }
}

/// Watson-Crick complement of a single DNA base.
#[must_use]
fn complement_base(base: u8) -> u8 {
    match base {
        b'A' => b'T',
        b'T' => b'A',
        b'C' => b'G',
        b'G' => b'C',
        b'a' => b't',
        b't' => b'a',
        b'c' => b'g',
        b'g' => b'c',
        other => other,
    }
}

/// Reverse complement of a DNA sequence (`revcomp(revcomp(s)) == s`).
#[must_use]
pub fn reverse_complement(seq: &[u8]) -> Vec<u8> {
    seq.iter().rev().map(|&b| complement_base(b)).collect()
}

/// Compute local Smith-Waterman alignment and traceback.
#[must_use]
pub fn smith_waterman(seq_a: &[u8], seq_b: &[u8], scoring: AlignScoring) -> AlignmentResult {
    let rows = seq_a.len() + 1;
    let cols = seq_b.len() + 1;
    let mut matrix = vec![0_i32; rows * cols];
    let mut dirs = vec![TraceDir::Stop; rows * cols];
    let mut max_score = 0_i32;
    let mut max_pos = (0_usize, 0_usize);

    for (i, &ba) in seq_a.iter().enumerate() {
        let r = i + 1;
        for (j, &bb) in seq_b.iter().enumerate() {
            let c = j + 1;
            let sub = if ba.eq_ignore_ascii_case(&bb) {
                scoring.match_score
            } else {
                scoring.mismatch_penalty
            };
            let diag = matrix[(r - 1) * cols + (c - 1)] + sub;
            let up = matrix[(r - 1) * cols + c] + scoring.gap_penalty;
            let left = matrix[r * cols + (c - 1)] + scoring.gap_penalty;

            let (best, dir) = choose_best_step(diag, up, left);
            matrix[r * cols + c] = best;
            dirs[r * cols + c] = dir;

            if best > max_score {
                max_score = best;
                max_pos = (r, c);
            }
        }
    }

    let trace = traceback(seq_a, seq_b, &matrix, &dirs, cols, max_pos, scoring);

    AlignmentResult {
        rows,
        cols,
        matrix,
        dirs,
        max_score,
        max_pos,
        path: trace.path,
        aligned_a: trace.aligned_a,
        aligned_b: trace.aligned_b,
        trace_score: trace.trace_score,
    }
}

fn choose_best_step(diag: i32, up: i32, left: i32) -> (i32, TraceDir) {
    let (mut best, mut dir) = if diag > 0 {
        (diag, TraceDir::Diag)
    } else {
        (0, TraceDir::Stop)
    };
    if up > best {
        best = up;
        dir = TraceDir::Up;
    }
    if left > best {
        best = left;
        dir = TraceDir::Left;
    }
    (best, dir)
}

struct TraceOutput {
    path: Vec<(usize, usize)>,
    aligned_a: Vec<u8>,
    aligned_b: Vec<u8>,
    trace_score: i32,
}

fn traceback(
    seq_a: &[u8],
    seq_b: &[u8],
    matrix: &[i32],
    dirs: &[TraceDir],
    cols: usize,
    start: (usize, usize),
    scoring: AlignScoring,
) -> TraceOutput {
    let mut path = Vec::new();
    let mut aligned_a = Vec::new();
    let mut aligned_b = Vec::new();
    let mut trace_score = 0_i32;

    let (mut r, mut c) = start;
    while r > 0 && c > 0 {
        let idx = r * cols + c;
        let score = matrix.get(idx).copied().unwrap_or(0);
        if score <= 0 {
            break;
        }
        path.push((r, c));
        match dirs.get(idx).copied().unwrap_or(TraceDir::Stop) {
            TraceDir::Diag => {
                let ba = seq_a.get(r - 1).copied().unwrap_or(b'N');
                let bb = seq_b.get(c - 1).copied().unwrap_or(b'N');
                aligned_a.push(ba);
                aligned_b.push(bb);
                trace_score += if ba.eq_ignore_ascii_case(&bb) {
                    scoring.match_score
                } else {
                    scoring.mismatch_penalty
                };
                r -= 1;
                c -= 1;
            }
            TraceDir::Up => {
                aligned_a.push(seq_a.get(r - 1).copied().unwrap_or(b'N'));
                aligned_b.push(b'-');
                trace_score += scoring.gap_penalty;
                r -= 1;
            }
            TraceDir::Left => {
                aligned_a.push(b'-');
                aligned_b.push(seq_b.get(c - 1).copied().unwrap_or(b'N'));
                trace_score += scoring.gap_penalty;
                c -= 1;
            }
            TraceDir::Stop => break,
        }
    }

    path.reverse();
    aligned_a.reverse();
    aligned_b.reverse();
    TraceOutput {
        path,
        aligned_a,
        aligned_b,
        trace_score,
    }
}

/// Public-domain human HBB (beta-globin) exon 1 teaching scenarios.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DnaScenario {
    /// Sickle-cell missense SNP: `GAG -> GTG` (Glu -> Val at codon 6).
    HbbSickleSnp,
    /// Wild-type exact match: `GAG = GAG` (Glu -> Glu).
    HbbWildType,
    /// Single-base deletion inducing a gap in traceback and downstream frameshift.
    HbbIndelFrameshift,
}

impl DnaScenario {
    /// Reference sequence (HBB codons 3-7: `CTG ACT CCT GAG GAG` -> `L T P E E`).
    #[must_use]
    pub const fn reference(self) -> &'static [u8] {
        b"CTGACTCCTGAGGAG"
    }

    /// Query sequence for the scenario.
    #[must_use]
    pub const fn query(self) -> &'static [u8] {
        match self {
            Self::HbbSickleSnp => b"CTGACTCCTGTGGAG",
            Self::HbbWildType => b"CTGACTCCTGAGGAG",
            Self::HbbIndelFrameshift => b"CTGACTCCTGGGAG",
        }
    }

    /// Concise scenario label for UI and canvas header.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::HbbSickleSnp => "HBB HbS SNP (GAG->GTG, Glu->Val)",
            Self::HbbWildType => "HBB Wild-Type (GAG=GAG, Glu->Glu)",
            Self::HbbIndelFrameshift => "HBB 1-bp Deletion (Frameshift)",
        }
    }

    /// Cycle to the next scenario.
    #[must_use]
    pub const fn next(self) -> Self {
        match self {
            Self::HbbSickleSnp => Self::HbbWildType,
            Self::HbbWildType => Self::HbbIndelFrameshift,
            Self::HbbIndelFrameshift => Self::HbbSickleSnp,
        }
    }
}

/// Stateful animated Smith-Waterman simulation.
#[derive(Debug, Clone)]
pub struct DnaSim {
    pub scenario: DnaScenario,
    pub scoring: AlignScoring,
    pub result: AlignmentResult,
    pub anim_time: f64,
    pub steps: u64,
}

impl Default for DnaSim {
    fn default() -> Self {
        Self::new(DnaScenario::HbbSickleSnp)
    }
}

impl DnaSim {
    /// Construct a new DNA alignment simulation for a teaching scenario.
    #[must_use]
    pub fn new(scenario: DnaScenario) -> Self {
        let scoring = AlignScoring::default();
        let result = smith_waterman(scenario.reference(), scenario.query(), scoring);
        Self {
            scenario,
            scoring,
            result,
            anim_time: 0.0,
            steps: 0,
        }
    }

    /// Reset animation progress for the current scenario.
    pub fn reset(&mut self) {
        self.anim_time = 0.0;
        self.steps = 0;
    }

    /// Switch to the next teaching scenario and recompute DP + traceback.
    pub fn next_scenario(&mut self) {
        self.scenario = self.scenario.next();
        self.result = smith_waterman(
            self.scenario.reference(),
            self.scenario.query(),
            self.scoring,
        );
        self.reset();
    }

    /// Advance animation clock.
    pub fn step(&mut self, dt_sec: f64) {
        if !dt_sec.is_finite() || dt_sec <= 0.0 {
            return;
        }
        let cycle = self.cycle_duration();
        self.anim_time = (self.anim_time + dt_sec) % cycle;
        self.steps = self.steps.saturating_add(1);
    }

    /// Total duration (seconds) for one wavefront + traceback + hold cycle.
    #[must_use]
    pub fn cycle_duration(&self) -> f64 {
        let diag_count = (self.result.rows + self.result.cols).saturating_sub(2) as f64;
        let fill_sec = (diag_count * 0.14).max(2.0);
        let trace_sec = 1.6;
        let hold_sec = 2.4;
        fill_sec + trace_sec + hold_sec
    }

    /// Current anti-diagonal wavefront index (`0 .. rows + cols`).
    #[must_use]
    pub fn visible_diagonal(&self) -> usize {
        let max_diag = self.result.rows + self.result.cols;
        let fill_sec = ((max_diag.saturating_sub(2)) as f64 * 0.14).max(2.0);
        let frac = (self.anim_time / fill_sec).clamp(0.0, 1.0);
        (frac * max_diag as f64).ceil() as usize
    }

    /// Number of traceback cells currently highlighted (from max score back toward start).
    #[must_use]
    pub fn visible_trace_len(&self) -> usize {
        let max_diag = self.result.rows + self.result.cols;
        let fill_sec = ((max_diag.saturating_sub(2)) as f64 * 0.14).max(2.0);
        if self.anim_time < fill_sec {
            return 0;
        }
        let trace_frac = ((self.anim_time - fill_sec) / 1.6).clamp(0.0, 1.0);
        let len = self.result.path.len();
        ((trace_frac * len as f64).ceil() as usize).min(len)
    }

    /// Invariant readout string.
    #[must_use]
    pub fn invariant_text(&self) -> String {
        if self.result.invariants_hold() {
            format!(
                "H>=0 OK · trace={} == max={}",
                self.result.trace_score, self.result.max_score
            )
        } else {
            "INVARIANT VIOLATION".to_string()
        }
    }

    /// Metric readout string.
    #[must_use]
    pub fn metric_text(&self) -> String {
        let ref_aa = translate_dna(self.scenario.reference());
        let qry_aa = translate_dna(self.scenario.query());
        format!("score {} · {} vs {}", self.result.max_score, ref_aa, qry_aa)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hbb_scenarios_satisfy_non_negativity_and_traceback_equality() {
        let scoring = AlignScoring::default();
        for scenario in [
            DnaScenario::HbbSickleSnp,
            DnaScenario::HbbWildType,
            DnaScenario::HbbIndelFrameshift,
        ] {
            let res = smith_waterman(scenario.reference(), scenario.query(), scoring);
            assert!(res.matrix.iter().all(|&v| v >= 0), "H[i,j] must be >= 0");
            assert_eq!(res.trace_score, res.max_score, "traceback score == max H");
            assert!(res.invariants_hold());
            assert!(res.max_score > 0);
        }
    }

    #[test]
    fn smith_waterman_is_symmetric() {
        let scoring = AlignScoring::default();
        let pairs: [(&[u8], &[u8]); 4] = [
            (b"CTGACTCCTGAGGAG", b"CTGACTCCTGTGGAG"),
            (b"CTGACTCCTGAGGAG", b"CTGACTCCTGGGAG"),
            (b"GATTACA", b"GCATGCU"),
            (b"ACGTACGT", b"TTTTACGTAAAA"),
        ];
        for (a, b) in pairs {
            let ab = smith_waterman(a, b, scoring);
            let ba = smith_waterman(b, a, scoring);
            assert_eq!(ab.max_score, ba.max_score, "S(A,B) must equal S(B,A)");
            assert!(ab.invariants_hold());
            assert!(ba.invariants_hold());
        }
    }

    #[test]
    fn reverse_complement_is_involution() {
        let seqs: [&[u8]; 4] = [
            b"CTGACTCCTGAGGAG",
            b"ATGGTGCACCTGACTCCTGTGGAGAAG",
            b"AACCGGTT",
            b"",
        ];
        for seq in seqs {
            let rc = reverse_complement(seq);
            let rrc = reverse_complement(&rc);
            assert_eq!(rrc.as_slice(), seq, "revcomp(revcomp(s)) == s");
        }
        assert_eq!(reverse_complement(b"GAG"), b"CTC");
        assert_eq!(reverse_complement(b"GTG"), b"CAC");
    }

    #[test]
    fn codon_table_is_total_over_all_64_triplets() {
        let bases = *b"ACGT";
        let mut count = 0_usize;
        for &b0 in &bases {
            for &b1 in &bases {
                for &b2 in &bases {
                    let aa = translate_codon([b0, b1, b2]);
                    assert!(aa.is_some(), "codon must translate");
                    let ch = aa.unwrap();
                    assert!(ch.is_ascii_uppercase() || ch == '*');
                    count += 1;
                }
            }
        }
        assert_eq!(count, 64);
        // Sickle-cell HBB codon 6: GAG (Glu) -> GTG (Val)
        assert_eq!(translate_codon(*b"GAG"), Some('E'));
        assert_eq!(translate_codon(*b"GTG"), Some('V'));
        assert_eq!(translate_dna(b"CTGACTCCTGAGGAG"), "LTPEE");
        assert_eq!(translate_dna(b"CTGACTCCTGTGGAG"), "LTPVE");
    }
}
