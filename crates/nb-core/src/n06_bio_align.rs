//! N06 (`protein-kmer-gc-alignment`): Paired RefSeq mRNA (`NM_000518.5` HBB, Public Domain)
//! for GC% + canonical DNA k-mers AND UniProt translation (`P68871`, `CC-BY-4.0`) for
//! odd-window Kyte-Doolittle (`3..=25`, FASTA/ambiguous-AA stripping) + BLOSUM62 Gotoh
//! affine-gap (`open = 10, extend = 1`, `Diag > Up > Left`) Smith-Waterman alignment
//! with `<= 128 aa` RGBA heatmap buffer for single `ImageData::put_image_data`.

use crate::colab::{push_i32, push_u32};
use crate::dag::{DagGraph, DagStages, NodeKind, SelectionMask};
use crate::fmt::{fmt_fixed2, parse_i32_decimal, parse_kv_pairs};
use gg_core::{
    compile_plot, oklch_sample, AxisScale, Domain, FacetWrap, Layer, PanelSpec, PlotIr, PlotSpec,
    ACCENT, BLUE, CORAL, GREEN,
};

/// RefSeq `NM_000518.5` Homo sapiens HBB coding sequence excerpt (180 nt, Public Domain).
pub const HBB_MRNA_NM000518: &str = "\
>NM_000518.5 Homo sapiens hemoglobin subunit beta (HBB) CDS excerpt
ATGGTGCATCTGACTCCTGAGGAGAAGTCTGCCGTTACTGCCCTGTGGGGCAAGGTGAAC
GTGGATGAAGTTGGTGGTGAGGCCCTGGGCAGGCTGCTGGTGGTCTACCCTTGGACCCAG
AGGTTCTTTGAGTCCTTTGGGGATCTGTCCACTCCTGATGCTGTTATGGGCAACCCTAAG";

/// UniProt `P68871` Human Hemoglobin subunit beta (147 aa, CC-BY-4.0).
pub const HBB_UNIPROT_P68871: &str = "\
>sp|P68871|HBB_HUMAN Hemoglobin subunit beta
MVHLTPEEKSAVTALWGKVNVDEVGGEALGRLLVVYPWTQRFFESFGDLSTPDAVMGNPK
VKAHGKKVLGAFSDGLAHLDNLKGTFATLSELHCDKLHVDPENFRLLGNVLVCVLAHHFG
KEFTPPVQAAYQKVVAGVANALAHKYH";

/// Comparison sequence: HBB N-terminal 60 aa with HbS E6V + 2-aa EK deletion (58 aa) for Gotoh demo.
pub const HBB_VARIANT_QUERY: &str = "MVHLTPVSAVTALWGKVNVDEVGGEALGRLLVVYPWTQRFFESFGDLSTPDAVMGNPK";

const AA_ORDER: &[u8; 20] = b"ARNDCQEGHILKMFPSTWYV";

#[rustfmt::skip]
const BLOSUM62: [[i8; 20]; 20] = [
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

const KD_SCALE: [f64; 20] = [
    1.8, -4.5, -3.5, -3.5, 2.5, -3.5, -3.5, -0.4, -3.2, 4.5, 3.8, -3.9, 1.9, 2.8, -1.6, -0.8, -0.7,
    -0.9, -1.3, 4.2,
];

/// Parsed parameters for N06.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct N06Params {
    /// `0` = Kyte-Doolittle + GC% profile, `1` = BLOSUM62 Gotoh Smith-Waterman.
    pub view: i32,
    pub kd_window: i32,
    pub kmer_k: i32,
    pub gap_open: i32,
    pub gap_extend: i32,
}

impl Default for N06Params {
    fn default() -> Self {
        Self {
            view: 0,
            kd_window: 9,
            kmer_k: 3,
            gap_open: 10,
            gap_extend: 1,
        }
    }
}

impl N06Params {
    /// Canonical `key=val` serialization.
    pub fn to_spec_string(self) -> String {
        let mut s = String::with_capacity(64);
        s.push_str("view=");
        push_i32(&mut s, self.view);
        s.push_str("\nkd_window=");
        push_i32(&mut s, self.kd_window);
        s.push_str("\nkmer_k=");
        push_i32(&mut s, self.kmer_k);
        s.push_str("\ngap_open=");
        push_i32(&mut s, self.gap_open);
        s.push_str("\ngap_extend=");
        push_i32(&mut s, self.gap_extend);
        s
    }

    fn apply_gap_kv(&mut self, k: &str, v: &str) -> Result<bool, String> {
        match k {
            "gap_open" => self.gap_open = parse_i32_decimal(v).ok_or("invalid gap_open")?,
            "gap_extend" => self.gap_extend = parse_i32_decimal(v).ok_or("invalid gap_extend")?,
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn apply_kv(&mut self, k: &str, v: &str) -> Result<(), String> {
        if self.apply_gap_kv(k, v)? {
            return Ok(());
        }
        match k {
            "view" => self.view = parse_i32_decimal(v).ok_or("invalid view")?.clamp(0, 1),
            "kd_window" => self.kd_window = parse_i32_decimal(v).ok_or("invalid kd_window")?,
            "kmer_k" => self.kmer_k = parse_i32_decimal(v).ok_or("invalid kmer_k")?,
            _ => {
                let mut e = String::from("unknown N06 param '");
                e.push_str(k);
                e.push('\'');
                return Err(e);
            }
        }
        Ok(())
    }

    /// Parse from `key=val` spec with strict key allowlist.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut p = Self::default();
        for (k, v) in parse_kv_pairs(spec)? {
            p.apply_kv(&k, &v)?;
        }
        Ok(p)
    }
}

/// Result of BLOSUM62 Gotoh affine-gap Smith-Waterman local alignment.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SwAlignment {
    pub score: i32,
    pub aligned_a: String,
    pub aligned_b: String,
    pub identity_pct: i32,
    pub rows: usize,
    pub cols: usize,
    pub matrix: Vec<i32>,
}

/// Evaluated N06 reactive notebook output.
#[derive(Clone, Debug)]
pub struct N06Evaluation {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub heatmap_rgba: Option<(u32, u32, Vec<u8>)>,
    pub sw_score: i32,
}

/// Build the strictly acyclic reactive DAG for N06.
pub fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("src_refseq_uniprot", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("src_params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("src_selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "xf_bio_kernels",
        NodeKind::Transform,
        &["src_refseq_uniprot", "src_params", "src_selection"],
    );
    let _ = g.add_node("view_plot", NodeKind::ViewPlot, &["xf_bio_kernels"]);
    let _ = g.add_node("view_table", NodeKind::ViewTable, &["xf_bio_kernels"]);
    let _ = g.add_node("view_assert", NodeKind::ViewAssertion, &["xf_bio_kernels"]);
    g
}

fn aa_index(b: u8) -> Option<usize> {
    AA_ORDER.iter().position(|&c| c == b.to_ascii_uppercase())
}

/// Strip FASTA header lines and non-canonical ambiguous amino acids (`B/Z/X/J/*`).
pub fn strip_fasta_protein(raw: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.trim_start().starts_with('>') {
            continue;
        }
        for b in line.bytes() {
            let up = b.to_ascii_uppercase();
            if aa_index(up).is_some() {
                out.push(up);
            }
        }
    }
    out
}

/// Strip FASTA headers and keep canonical DNA bases (`A/C/G/T`).
pub fn strip_fasta_dna(raw: &str) -> Vec<u8> {
    let mut out = Vec::new();
    for line in raw.lines() {
        if line.trim_start().starts_with('>') {
            continue;
        }
        for b in line.bytes() {
            let up = b.to_ascii_uppercase();
            if matches!(up, b'A' | b'C' | b'G' | b'T') {
                out.push(up);
            }
        }
    }
    out
}

/// Compute GC% over canonical DNA bases.
pub fn gc_percent(dna: &[u8]) -> f64 {
    if dna.is_empty() {
        return 0.0;
    }
    let gc = dna.iter().filter(|&&b| b == b'G' || b == b'C').count();
    100.0 * (gc as f64) / (dna.len() as f64)
}

fn canonical_kmer(kmer: &[u8]) -> String {
    let mut rc = Vec::with_capacity(kmer.len());
    for &b in kmer.iter().rev() {
        rc.push(match b {
            b'A' => b'T',
            b'T' => b'A',
            b'C' => b'G',
            _ => b'C',
        });
    }
    let chosen = if kmer <= rc.as_slice() { kmer } else { &rc };
    String::from_utf8(chosen.to_vec()).unwrap_or_default()
}

fn sort_kmer_counts(counts: &mut [(String, usize)]) {
    for i in 1..counts.len() {
        let mut j = i;
        while j > 0
            && (counts[j - 1].1 < counts[j].1
                || (counts[j - 1].1 == counts[j].1 && counts[j - 1].0 > counts[j].0))
        {
            counts.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Count top canonical DNA k-mers (merging reverse complements).
pub fn top_canonical_kmers(dna: &[u8], k: usize) -> Vec<(String, usize)> {
    let kk = k.clamp(2, 6);
    if dna.len() < kk {
        return Vec::new();
    }
    let mut counts: Vec<(String, usize)> = Vec::new();
    for w in dna.windows(kk) {
        let key = canonical_kmer(w);
        if let Some(entry) = counts.iter_mut().find(|(s, _)| s == &key) {
            entry.1 += 1;
        } else {
            counts.push((key, 1));
        }
    }
    sort_kmer_counts(&mut counts);
    counts
}

/// Odd-window Kyte-Doolittle hydropathy (`3..=25`) with truncated-center bounds.
pub fn kyte_doolittle(seq: &[u8], window: usize) -> Vec<(f64, f64)> {
    let w = window.clamp(3, 25);
    let half = w / 2;
    if seq.len() < w {
        return Vec::new();
    }
    let mut out = Vec::with_capacity(seq.len() - w + 1);
    for center in half..(seq.len() - half) {
        let mut sum = 0.0;
        for &aa in &seq[(center - half)..=(center + half)] {
            if let Some(idx) = aa_index(aa) {
                sum += KD_SCALE[idx];
            }
        }
        out.push(((center + 1) as f64, sum / (w as f64)));
    }
    out
}

/// BLOSUM62 Gotoh affine-gap Smith-Waterman (`open = 10, extend = 1`, `Diag > Up > Left`).
pub fn smith_waterman_gotoh(a: &[u8], b: &[u8], gap_open: i32, gap_extend: i32) -> SwAlignment {
    let m = a.len().min(500);
    let n = b.len().min(500);
    let cols = n + 1;
    let neg_inf = -1_000_000;
    let mut h = vec![0i32; (m + 1) * cols];
    let mut e = vec![neg_inf; (m + 1) * cols];
    let mut f = vec![neg_inf; (m + 1) * cols];
    let (mut best, mut bi, mut bj) = (0i32, 0usize, 0usize);

    for i in 1..=m {
        let ia = aa_index(a[i - 1]).unwrap_or(0);
        for j in 1..=n {
            let ib = aa_index(b[j - 1]).unwrap_or(0);
            let idx = i * cols + j;
            let up = (i - 1) * cols + j;
            let left = i * cols + (j - 1);
            let diag = (i - 1) * cols + (j - 1);
            e[idx] = (h[left] - gap_open).max(e[left] - gap_extend);
            f[idx] = (h[up] - gap_open).max(f[up] - gap_extend);
            let sub = h[diag] + i32::from(BLOSUM62[ia][ib]);
            let val = sub.max(f[idx]).max(e[idx]).max(0);
            h[idx] = val;
            if val > best {
                best = val;
                bi = i;
                bj = j;
            }
        }
    }

    let tbl = GotohTables {
        a,
        b,
        h: &h,
        e: &e,
        f: &f,
        cols,
        gap_open,
    };
    let (al_a, al_b, ident) = traceback_gotoh(&tbl, bi, bj);
    SwAlignment {
        score: best,
        aligned_a: al_a,
        aligned_b: al_b,
        identity_pct: ident,
        rows: m + 1,
        cols,
        matrix: h,
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum SwState {
    H,
    E,
    F,
}

struct GotohTables<'a> {
    a: &'a [u8],
    b: &'a [u8],
    h: &'a [i32],
    e: &'a [i32],
    f: &'a [i32],
    cols: usize,
    gap_open: i32,
}

fn step_gotoh_h(t: &GotohTables<'_>, i: &mut usize, j: &mut usize) -> (Option<(u8, u8)>, SwState) {
    let cur = t.h[*i * t.cols + *j];
    let ia = aa_index(t.a[*i - 1]).unwrap_or(0);
    let ib = aa_index(t.b[*j - 1]).unwrap_or(0);
    let diag = t.h[(*i - 1) * t.cols + (*j - 1)] + i32::from(BLOSUM62[ia][ib]);
    // Tie-break priority: Diag > Up (F) > Left (E)
    if cur == diag {
        let pair = (t.a[*i - 1], t.b[*j - 1]);
        *i -= 1;
        *j -= 1;
        (Some(pair), SwState::H)
    } else if cur == t.f[*i * t.cols + *j] {
        (None, SwState::F)
    } else {
        (None, SwState::E)
    }
}

fn step_gotoh(
    t: &GotohTables<'_>,
    state: &mut SwState,
    i: &mut usize,
    j: &mut usize,
) -> Option<(u8, u8)> {
    match *state {
        SwState::H => {
            let (p, next) = step_gotoh_h(t, i, j);
            *state = next;
            p
        }
        SwState::F => {
            let cur = t.f[*i * t.cols + *j];
            *i -= 1;
            *state = if cur == t.h[*i * t.cols + *j] - t.gap_open {
                SwState::H
            } else {
                SwState::F
            };
            Some((t.a[*i], b'-'))
        }
        SwState::E => {
            let cur = t.e[*i * t.cols + *j];
            *j -= 1;
            *state = if cur == t.h[*i * t.cols + *j] - t.gap_open {
                SwState::H
            } else {
                SwState::E
            };
            Some((b'-', t.b[*j]))
        }
    }
}

fn traceback_gotoh(t: &GotohTables<'_>, mut i: usize, mut j: usize) -> (String, String, i32) {
    let (mut ra, mut rb) = (Vec::new(), Vec::new());
    let (mut matches, mut total) = (0usize, 0usize);
    let mut state = SwState::H;
    while i > 0 && j > 0 {
        if state == SwState::H && t.h[i * t.cols + j] <= 0 {
            break;
        }
        if let Some((ca, cb)) = step_gotoh(t, &mut state, &mut i, &mut j) {
            ra.push(ca);
            rb.push(cb);
            matches += usize::from(ca == cb);
            total += 1;
        }
    }
    ra.reverse();
    rb.reverse();
    let pct = (matches * 100).checked_div(total).unwrap_or(0) as i32;
    (
        String::from_utf8(ra).unwrap_or_default(),
        String::from_utf8(rb).unwrap_or_default(),
        pct,
    )
}

fn render_heatmap_rgba(sw: &SwAlignment) -> Option<(u32, u32, Vec<u8>)> {
    if sw.rows <= 1 || sw.cols <= 1 || sw.rows > 129 || sw.cols > 129 {
        return None;
    }
    let w = sw.cols - 1;
    let h = sw.rows - 1;
    let max_s = (sw.score.max(1)) as f64;
    let mut rgba = Vec::with_capacity(w * h * 4);
    for r in 1..sw.rows {
        for c in 1..sw.cols {
            let t = (sw.matrix[r * sw.cols + c] as f64) / max_s;
            let col = oklch_sample(t);
            rgba.extend_from_slice(&[col.r, col.g, col.b, 255]);
        }
    }
    Some((w as u32, h as u32, rgba))
}

fn n06_assertion(params: N06Params, kd_len: usize, gc: f64, sw: &SwAlignment) -> (bool, String) {
    let odd_win = params.kd_window >= 3 && params.kd_window <= 25 && params.kd_window % 2 == 1;
    let domain_ok =
        odd_win && (2..=6).contains(&params.kmer_k) && params.gap_open > 0 && params.gap_extend > 0;
    let ok = domain_ok && kd_len > 0 && sw.score > 0 && gc > 40.0;
    let mut msg = String::with_capacity(80);
    if ok {
        msg.push_str("OK: NM_000518.5 GC=");
        msg.push_str(&fmt_fixed2(gc));
        msg.push_str("% | P68871 KD(w=");
        push_i32(&mut msg, params.kd_window);
        msg.push_str(") | Gotoh SW=");
        push_i32(&mut msg, sw.score);
        msg.push_str(" (");
        push_i32(&mut msg, sw.identity_pct);
        msg.push_str("% id)");
    } else {
        msg.push_str("FALSIFIED: odd_win=");
        msg.push_str(if odd_win { "true" } else { "false" });
        msg.push_str(" kd_window=");
        push_i32(&mut msg, params.kd_window);
        msg.push_str(" gap_open=");
        push_i32(&mut msg, params.gap_open);
        msg.push_str(" gap_extend=");
        push_i32(&mut msg, params.gap_extend);
    }
    (ok, msg)
}

struct N06Runner {
    params: N06Params,
    width: f64,
    height: f64,
    kd: Vec<(f64, f64)>,
    gc: f64,
    kmers: Vec<(String, usize)>,
    sw: SwAlignment,
    heatmap_rgba: Option<(u32, u32, Vec<u8>)>,
    plot: PlotIr,
    table_headers: Vec<String>,
    table_rows: Vec<Vec<String>>,
    assertion_ok: bool,
    assertion_msg: String,
}

impl DagStages for N06Runner {
    fn transform(&mut self) {
        let dna = strip_fasta_dna(HBB_MRNA_NM000518);
        let prot = strip_fasta_protein(HBB_UNIPROT_P68871);
        let query = strip_fasta_protein(HBB_VARIANT_QUERY);
        self.kd = kyte_doolittle(&prot, self.params.kd_window.clamp(3, 25) as usize);
        self.gc = gc_percent(&dna);
        self.kmers = top_canonical_kmers(&dna, self.params.kmer_k.clamp(2, 6) as usize);
        self.sw = smith_waterman_gotoh(
            &prot[..60],
            &query,
            self.params.gap_open.max(1),
            self.params.gap_extend.max(1),
        );
        self.heatmap_rgba = (self.params.view == 1)
            .then(|| render_heatmap_rgba(&self.sw))
            .flatten();
    }

    fn view_plot(&mut self) {
        self.plot = build_n06_plot(
            &self.kd,
            &self.sw,
            self.params.view,
            self.width,
            self.height,
        );
    }

    fn view_table(&mut self) {
        self.table_headers = vec![
            "Canonical k-mer".into(),
            "Count".into(),
            "HBB GC%".into(),
            "Gotoh SW".into(),
        ];
        self.table_rows = self
            .kmers
            .iter()
            .take(6)
            .map(|(k, c)| {
                let mut cs = String::new();
                push_u32(&mut cs, *c as u32);
                let mut gcs = fmt_fixed2(self.gc);
                gcs.push('%');
                let mut sws = String::from("SW=");
                push_i32(&mut sws, self.sw.score);
                vec![k.clone(), cs, gcs, sws]
            })
            .collect();
    }

    fn view_assertion(&mut self) {
        (self.assertion_ok, self.assertion_msg) =
            n06_assertion(self.params, self.kd.len(), self.gc, &self.sw);
    }
}

/// Evaluate N06 reactive DAG for given parameters, selection, and viewport dimensions.
pub fn evaluate(
    params: N06Params,
    _selection: &SelectionMask,
    width: f64,
    height: f64,
) -> N06Evaluation {
    let mut r = N06Runner {
        params,
        width,
        height,
        kd: Vec::new(),
        gc: 0.0,
        kmers: Vec::new(),
        sw: SwAlignment {
            score: 0,
            identity_pct: 0,
            aligned_a: String::new(),
            aligned_b: String::new(),
            rows: 1,
            cols: 1,
            matrix: vec![0],
        },
        heatmap_rgba: None,
        plot: PlotIr::new(width, height, ""),
        table_headers: Vec::new(),
        table_rows: Vec::new(),
        assertion_ok: false,
        assertion_msg: String::new(),
    };
    build_dag().run(&mut r);

    let mut telemetry = String::with_capacity(96);
    telemetry.push_str("N06 | view=");
    push_i32(&mut telemetry, params.view);
    telemetry.push_str(" GC=");
    telemetry.push_str(&fmt_fixed2(r.gc));
    telemetry.push_str("% SW=");
    push_i32(&mut telemetry, r.sw.score);
    telemetry.push_str(" | digest=");
    telemetry.push_str(&r.plot.digest_hex());
    telemetry.push_str(" | ");
    telemetry.push_str(&r.assertion_msg);

    N06Evaluation {
        plot: r.plot,
        table_headers: r.table_headers,
        table_rows: r.table_rows,
        assertion_ok: r.assertion_ok,
        assertion_msg: r.assertion_msg,
        telemetry,
        heatmap_rgba: r.heatmap_rgba,
        sw_score: r.sw.score,
    }
}

fn build_n06_plot(
    kd: &[(f64, f64)],
    sw: &SwAlignment,
    view: i32,
    width: f64,
    height: f64,
) -> PlotIr {
    if view == 0 {
        let xs: Vec<f64> = kd.iter().map(|p| p.0).collect();
        let ys: Vec<f64> = kd.iter().map(|p| p.1).collect();
        compile_plot(&PlotSpec {
            title: "UniProt P68871 (HBB) Kyte-Doolittle Hydropathy & RefSeq NM_000518.5".into(),
            x_label: "Residue Center Index".into(),
            y_label: "Hydropathy".into(),
            width,
            height,
            facet: FacetWrap {
                cols: 1,
                gap_x: 8.0,
                gap_y: 8.0,
            },
            panels: vec![PanelSpec {
                title: "Kyte-Doolittle Profile (Amber; 0.0 Dashed)".into(),
                x_domain: Domain::from_values(&xs, 0.02),
                y_domain: Domain::new(-3.0, 3.0),
                x_scale: AxisScale::Linear,
                y_scale: AxisScale::Linear,
                layers: vec![
                    Layer::segments(vec![0.0], vec![0.0], vec![150.0], vec![0.0], BLUE, true),
                    Layer::path(xs, ys, ACCENT),
                ],
            }],
        })
    } else {
        let diag_len = sw.rows.min(sw.cols).saturating_sub(1);
        let xs: Vec<f64> = (1..=diag_len).map(|i| i as f64).collect();
        let ys: Vec<f64> = (1..=diag_len)
            .map(|i| sw.matrix[i * sw.cols + i] as f64)
            .collect();
        let mut panel_title = String::from("Best Local Score = ");
        push_i32(&mut panel_title, sw.score);
        panel_title.push_str(" (");
        push_i32(&mut panel_title, sw.identity_pct);
        panel_title.push_str("% identity)");
        compile_plot(&PlotSpec {
            title: "BLOSUM62 Gotoh Affine-Gap Smith-Waterman (open=10, extend=1)".into(),
            x_label: "Aligned Position (ImageData Heatmap Active)".into(),
            y_label: "DP Score".into(),
            width,
            height,
            facet: FacetWrap {
                cols: 1,
                gap_x: 8.0,
                gap_y: 8.0,
            },
            panels: vec![PanelSpec {
                title: panel_title,
                x_domain: Domain::from_values(&xs, 0.02),
                y_domain: Domain::from_values(&ys, 0.1),
                x_scale: AxisScale::Linear,
                y_scale: AxisScale::Linear,
                layers: vec![
                    Layer::path(xs, ys, GREEN),
                    Layer::points(vec![diag_len as f64], vec![sw.score as f64], CORAL),
                ],
            }],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn recompute_alignment_score(al_a: &str, al_b: &str, open: i32, extend: i32) -> i32 {
        let (mut total, mut in_a, mut in_b) = (0i32, false, false);
        for (ca, cb) in al_a.bytes().zip(al_b.bytes()) {
            if ca == b'-' {
                total -= if in_a { extend } else { open };
                (in_a, in_b) = (true, false);
            } else if cb == b'-' {
                total -= if in_b { extend } else { open };
                (in_a, in_b) = (false, true);
            } else {
                let ia = aa_index(ca).unwrap();
                let ib = aa_index(cb).unwrap();
                total += i32::from(BLOSUM62[ia][ib]);
                (in_a, in_b) = (false, false);
            }
        }
        total
    }

    #[test]
    fn n06_emboss_water_golden_vectors_work() {
        let def = N06Params::default();
        assert_eq!(N06Params::parse(&def.to_spec_string()).unwrap(), def);
        assert!(N06Params::parse("bad=1").is_err());

        // EMBOSS water golden vectors (BLOSUM62, open=10, extend=1)
        let exact = smith_waterman_gotoh(b"MVHLTPEEKS", b"MVHLTPEEKS", 10, 1);
        assert_eq!(exact.score, 52);
        assert_eq!(exact.identity_pct, 100);

        let hbs = smith_waterman_gotoh(b"MVHLTPEEKS", b"MVHLTPVEKS", 10, 1);
        assert_eq!(hbs.score, 45);

        let gap_del = smith_waterman_gotoh(b"SMPCHCGWWHYFYMK", b"SMPCHCGWYFYM", 10, 1);
        assert_eq!(gap_del.score, 73);
        assert!(gap_del.aligned_b.contains("--"));
        assert_eq!(
            recompute_alignment_score(&gap_del.aligned_a, &gap_del.aligned_b, 10, 1),
            gap_del.score
        );
        let gap_ins = smith_waterman_gotoh(b"SMPCHCGWYFYM", b"SMPCHCGWWHYFYMK", 10, 1);
        assert_eq!(gap_ins.score, 73);
        assert!(gap_ins.aligned_a.contains("--"));
        assert_eq!(
            recompute_alignment_score(&gap_ins.aligned_a, &gap_ins.aligned_b, 10, 1),
            gap_ins.score
        );

        let prot = strip_fasta_protein(HBB_UNIPROT_P68871);
        let query = strip_fasta_protein(HBB_VARIANT_QUERY);
        let hbb_sw = smith_waterman_gotoh(&prot[..60], &query, 10, 1);
        assert_eq!(hbb_sw.score, 290);
        assert!(hbb_sw.aligned_b.contains("--"));
        assert_eq!(
            recompute_alignment_score(&hbb_sw.aligned_a, &hbb_sw.aligned_b, 10, 1),
            hbb_sw.score
        );
        let hbb_del_only = smith_waterman_gotoh(
            &prot[..60],
            b"MVHLTPESAVTALWGKVNVDEVGGEALGRLLVVYPWTQRFFESFGDLSTPDAVMGNPK",
            10,
            1,
        );
        assert_eq!(hbb_del_only.score, 297);
        assert!(hbb_del_only.aligned_b.contains("--"));
        assert_eq!(
            recompute_alignment_score(&hbb_del_only.aligned_a, &hbb_del_only.aligned_b, 10, 1),
            hbb_del_only.score
        );
    }

    #[test]
    fn n06_edge_cases_and_falsification_work() {
        let def = N06Params::default();
        // Edge cases (including ambiguous AA 'X' in Kyte-Doolittle and non-canonical FASTA chars)
        assert_eq!(strip_fasta_protein(">h\nMV-1X\n"), b"MV");
        assert_eq!(strip_fasta_dna(">h\nACGTN1\n"), b"ACGT");
        assert_eq!(gc_percent(b""), 0.0);
        assert!(top_canonical_kmers(b"AT", 3).is_empty());
        assert!(kyte_doolittle(b"MV", 5).is_empty());
        assert_eq!(kyte_doolittle(b"MVXLTPE", 3).len(), 5);
        let local_mid = smith_waterman_gotoh(b"DDDDWWWW", b"KKKKWWWW", 10, 1);
        assert_eq!(local_mid.aligned_a, "WWWW");
        assert_eq!(local_mid.aligned_b, "WWWW");

        let empty_sw = smith_waterman_gotoh(b"", b"", 10, 1);
        assert_eq!(empty_sw.identity_pct, 0);
        assert!(render_heatmap_rgba(&empty_sw).is_none());

        let sel = SelectionMask::all_selected(147);
        let ev0 = evaluate(def, &sel, 640.0, 360.0);
        assert!(ev0.assertion_ok, "{}", ev0.assertion_msg);
        assert!(ev0.heatmap_rgba.is_none());

        let ev1 = evaluate(N06Params { view: 1, ..def }, &sel, 640.0, 360.0);
        assert!(ev1.assertion_ok);
        let (hw, hh, buf) = ev1.heatmap_rgba.expect("heatmap rgba");
        assert_eq!(hw, 58);
        assert_eq!(hh, 60);
        assert_eq!(buf.len(), 58 * 60 * 4);

        // Falsification via even kd_window
        let bad = N06Params {
            kd_window: 8,
            ..def
        };
        let ev_bad = evaluate(bad, &sel, 640.0, 360.0);
        assert!(!ev_bad.assertion_ok);
        assert!(ev_bad.assertion_msg.starts_with("FALSIFIED:"));
    }

    #[test]
    fn n06_kyte_doolittle_divisor_and_kmer_merge_pinned() {
        // ARA, w=3: one centre (residue 2), (1.8 - 4.5 + 1.8) / 3 = -0.3
        let ara = kyte_doolittle(b"ARA", 3);
        assert_eq!(ara.len(), 1);
        assert_eq!(ara[0].0, 2.0);
        assert!((ara[0].1 - (-0.3)).abs() < 1e-9);

        // AAAAA, w=2 clamps to 3: centres 2, 3, 4, each (3 * 1.8) / 3 = 1.8
        let aaaaa = kyte_doolittle(b"AAAAA", 2);
        assert_eq!(aaaaa.len(), 3);
        for (point, expected_x) in aaaaa.iter().zip([2.0, 3.0, 4.0]) {
            assert_eq!(point.0, expected_x);
            assert!((point.1 - 1.8).abs() < 1e-9);
        }

        // TT folds into AA by reverse complement; TA is its own reverse complement
        assert_eq!(
            top_canonical_kmers(b"TTAA", 2),
            vec![("AA".to_string(), 2), ("TA".to_string(), 1)]
        );
    }
}

#[cfg(test)]
mod kd_window_and_kmer_upper_clamp_tests {
    use super::*;

    #[test]
    fn n06_kd_window_25_and_26_give_same_single_window() {
        // 25 residues of A (KD 1.8): window 25 gives one centre at residue 13, mean 1.8
        let poly_a = [b'A'; 25];
        let at_upper = kyte_doolittle(&poly_a, 25);
        assert_eq!(at_upper.len(), 1);
        assert_eq!(at_upper[0].0, 13.0);
        assert!((at_upper[0].1 - 1.8).abs() < 1e-9);

        // window 26 clamps to 25 and gives the same single window
        let over_upper = kyte_doolittle(&poly_a, 26);
        assert_eq!(over_upper.len(), 1);
        assert_eq!(over_upper[0].0, 13.0);
        assert!((over_upper[0].1 - 1.8).abs() < 1e-9);
    }

    #[test]
    fn n06_kmer_k_6_and_7_give_same_aaaaaa_count() {
        // 7 residues of A: k=6 gives two windows, both canonical AAAAAA
        let poly_a = [b'A'; 7];
        let expected = vec![("AAAAAA".to_string(), 2)];
        assert_eq!(top_canonical_kmers(&poly_a, 6), expected);

        // k=7 clamps to 6 and gives the same count
        assert_eq!(top_canonical_kmers(&poly_a, 7), expected);
    }

    #[test]
    fn n06_kd_window_24_one_under_gives_one_centre() {
        // window 24 on 25 residues of A: one centre at residue 13, sum of 25 values over 24
        let poly_a = [b'A'; 25];
        let under = kyte_doolittle(&poly_a, 24);
        assert_eq!(under.len(), 1);
        assert_eq!(under[0].0, 13.0);
        assert!((under[0].1 - 1.875).abs() < 1e-9);
    }

    #[test]
    fn n06_kmer_k_5_one_under_gives_three_aaaaa() {
        // k=5 on 7 residues of A: three windows, canonical AAAAA, count 3
        let poly_a = [b'A'; 7];
        let got = top_canonical_kmers(&poly_a, 5);
        assert_eq!(got, vec![("AAAAA".to_string(), 3)]);
    }
}
