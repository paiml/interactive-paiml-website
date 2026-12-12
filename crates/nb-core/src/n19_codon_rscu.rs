//! N19 (`codon-usage-rscu-bias`): relative synonymous codon usage (RSCU) and the effective
//! number of codons (Nc, Wright 1990) for a synthetic codon count table with a GC3 tilt.

use crate::dag::SelectionMask;
use crate::fmt::parse_f64_decimal;
use crate::nb_kit::{
    chosen, grid, join, line, number, panel, param, parse_params, plot, run, spec_string, Kernel,
    Param,
};
use crate::NotebookFrame;
use gg_core::{Layer, PanelSpec, PlotIr, ACCENT, BLUE, GREEN, TEXT_MUTED};

pub const SEED: u64 = 1990;
/// Sense codons: the 64 codons less the three stops.
pub const ROWS: usize = 61;

/// Standard genetic code, codons in TCAG order (index = 16 * first + 4 * second + third).
const CODE: &str = "FFLLSSSSYY**CC*WLLLLPPPPHHQQRRRRIIIMTTTTNNKKSSRRVVVVAAAADDEEGGGG";
const BASES: &[u8; 4] = b"TCAG";
/// Amino acids with at least one sense codon.
const AMINO: &str = "ACDEFGHIKLMNPQRSTVWY";
const DATA: &str = include_str!("../../../site/content/notebooks/data/synthetic_codon_counts_n19.csv");

const PARAMS: [Param; 1] = [param("gc3", 0.0, -1.0, 1.0, 2)];

/// Wright's Nc ceiling and floor for a standard code.
const NC_LOW: f64 = 20.0;
const NC_HIGH: f64 = 61.5;

/// Codon text for a TCAG index.
fn codon_name(i: usize) -> String {
    let b = |k: usize| BASES[k] as char;
    [b(i / 16), b((i / 4) % 4), b(i % 4)].iter().collect()
}

fn is_stop(i: usize) -> bool {
    CODE.as_bytes()[i] == b'*'
}

/// Synonymous sense codons (TCAG indices) for one amino acid.
fn synonyms(aa: char) -> Vec<usize> {
    (0..64)
        .filter(|&i| CODE.as_bytes()[i] == aa as u8)
        .collect()
}

/// Largest accepted count. With the GC3 tilt at most 1.5, every square, the 61-codon total and
/// the family sums stay below 1.8e308 (61 * (1.5e150)^2 is about 1.4e302), so no downstream
/// value can overflow to inf.
const MAX_COUNT: f64 = 1e150;
const HEADER: &str = "codon,count";

/// The codon of one `codon,count` row as (TCAG index, raw count text); stops and unknown codons
/// are errors. The count is checked later, after the duplicate-codon check.
fn parse_row(row: &str) -> Result<(usize, &str), String> {
    let (codon, n) = row.split_once(',').ok_or("row is not codon,count")?;
    let i = (0..64)
        .find(|&i| codon_name(i) == codon)
        .ok_or("unknown codon")?;
    if is_stop(i) {
        return Err("stop codon in table".into());
    }
    Ok((i, n))
}

/// A count must be a finite decimal in `[2, MAX_COUNT]`.
fn parse_count(n: &str) -> Result<f64, String> {
    let x = parse_f64_decimal(n).ok_or("count is not a number")?;
    if x < 2.0 {
        return Err("count below 2".into());
    }
    if x > MAX_COUNT {
        return Err("count above 1e150".into());
    }
    Ok(x)
}

/// Read `codon,count` rows over a zero table. The first line must be the `codon,count` header.
/// Stops, unknown codons, duplicate codon rows, counts under 2 and counts over `MAX_COUNT` are
/// errors.
fn parse_table(text: &str) -> Result<[f64; 64], String> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some(HEADER) {
        return Err(format!("first line must be the header {HEADER}"));
    }
    let mut counts = [0.0; 64];
    let mut seen = [false; 64];
    for row in lines {
        let (i, n) = parse_row(row)?;
        if seen[i] {
            return Err(format!("duplicate row for codon {}", codon_name(i)));
        }
        seen[i] = true;
        counts[i] = parse_count(n)?;
    }
    if (0..64).any(|i| !is_stop(i) && counts[i] < 2.0) {
        return Err("a sense codon is missing".into());
    }
    Ok(counts)
}

/// Wright's homozygosity `F = (n * sum p^2 - 1) / (n - 1)`, for counts with `n >= 2`.
fn family_f(counts: &[f64]) -> f64 {
    let n: f64 = counts.iter().sum();
    let sumsq: f64 = counts.iter().map(|c| c * c).sum();
    (sumsq / n - 1.0) / (n - 1.0)
}

/// Expected Nc when GC3 is `s` and only mutation and drift act (Wright 1990).
pub fn expected_nc(s: f64) -> f64 {
    2.0 + s + 29.0 / (s * s + (1.0 - s) * (1.0 - s))
}

/// Counts with the GC3 tilt: codons ending in G or C gain `gc3 / 2`, the others lose it.
fn weighted(counts: &[f64; 64], gc3: f64) -> [f64; 64] {
    let mut w = [0.0; 64];
    for (i, (slot, c)) in w.iter_mut().zip(counts).enumerate() {
        let tilt = if matches!(i % 4, 1 | 3) {
            1.0 + 0.5 * gc3
        } else {
            1.0 - 0.5 * gc3
        };
        *slot = c * tilt;
    }
    w
}

/// RSCU, Nc and the checks for one tilted table.
#[derive(Default)]
pub struct Model {
    /// Sense-codon positions the reader brushed (all of them when fewer than four).
    shown: Vec<usize>,
    /// RSCU for each of the 61 sense codons, in TCAG order.
    rscu: Vec<f64>,
    gc3: f64,
    nc: f64,
    nc_expected: f64,
    /// Largest gap between an amino acid's RSCU sum and its family size.
    worst: f64,
}

struct Codons {
    params: [Param; 1],
    counts: [f64; 64],
}

fn stems(m: &Model) -> PanelSpec {
    let xs: Vec<f64> = m.shown.iter().map(|&k| k as f64).collect();
    let heights: Vec<f64> = m.shown.iter().map(|&k| m.rscu[k]).collect();
    let zeros = vec![0.0; xs.len()];
    panel(
        "RSCU by sense codon: bar above 1 is over-used",
        (0.0, ROWS as f64),
        (0.0, 6.0),
        vec![
            Layer::segments(xs.clone(), zeros, xs, heights, ACCENT, false),
            line((0.0, 1.0), (ROWS as f64, 1.0), TEXT_MUTED),
        ],
    )
}

fn curve(m: &Model) -> PanelSpec {
    let xs = grid(0.0, 1.0, 50);
    let ys = xs.iter().map(|&s| expected_nc(s)).collect();
    panel(
        "Nc against GC3: Wright's curve",
        (0.0, 1.0),
        (20.0, 62.0),
        vec![
            Layer::path(xs, ys, BLUE),
            crate::nb_kit::dot(m.gc3, m.nc, GREEN),
        ],
    )
}

/// `F` per family size, summed over amino acids of that size (2, 3, 4 or 6 codons).
#[derive(Clone, Copy, Default)]
struct Class {
    sum: f64,
    n: usize,
}

impl Class {
    fn mean(self) -> f64 {
        self.sum / self.n as f64
    }
}

fn analyse(counts: &[f64; 64], gc3: f64) -> Model {
    let w = weighted(counts, gc3);
    let mut rscu = [0.0; 64];
    let mut classes = [Class::default(); 7];
    let mut worst: f64 = 0.0;
    for aa in AMINO.chars() {
        let syn = synonyms(aa);
        if syn.len() < 2 {
            // Met and Trp have one codon: its RSCU is 1 by convention.
            rscu[syn[0]] = 1.0;
            continue;
        }
        let picks: Vec<f64> = syn.iter().map(|&i| w[i]).collect();
        let total: f64 = picks.iter().sum();
        let n = syn.len() as f64;
        let mut sum = 0.0;
        for (&i, &c) in syn.iter().zip(&picks) {
            rscu[i] = c * n / total;
            sum += rscu[i];
        }
        worst = worst.max((sum - n).abs());
        let class = &mut classes[syn.len()];
        class.sum += family_f(&picks);
        class.n += 1;
    }
    let nc = 2.0
        + 9.0 / classes[2].mean()
        + 1.0 / classes[3].mean()
        + 5.0 / classes[4].mean()
        + 3.0 / classes[6].mean();
    let total: f64 = w.iter().sum();
    let gc: f64 = (0..64).filter(|&i| matches!(i % 4, 1 | 3)).map(|i| w[i]).sum();
    let share = gc / total;
    Model {
        shown: Vec::new(),
        rscu: (0..64)
            .filter(|&i| !is_stop(i))
            .map(|i| rscu[i])
            .collect(),
        gc3: share,
        nc,
        nc_expected: expected_nc(share),
        worst,
    }
}

impl Kernel for Codons {
    type Model = Model;
    const CODE: &'static str = "N19";
    const HEADERS: &'static [&'static str] = &["Quantity", "Observed", "Expected", "Difference"];

    fn solve(&self, sel: &SelectionMask) -> Model {
        let mut m = analyse(&self.counts, self.params[0].value);
        m.shown = chosen(sel, ROWS, 4);
        m
    }

    fn plot(&self, m: &Model, size: (f64, f64)) -> PlotIr {
        plot(
            "Codon usage: RSCU and effective number",
            ("sense codon, TCAG order", "RSCU, or Nc"),
            size,
            vec![stems(m), curve(m)],
        )
    }

    fn rows(&self, m: &Model) -> Vec<Vec<String>> {
        vec![
            vec![
                "Nc, Wright 1990".into(),
                number(m.nc, 2),
                number(m.nc_expected, 2),
                number(m.nc - m.nc_expected, 2),
            ],
            vec![
                "Worst RSCU family error".into(),
                number(m.worst, 3),
                number(0.0, 3),
                number(m.worst, 3),
            ],
        ]
    }

    fn verdict(&self, m: &Model) -> (bool, String) {
        let ok = m.worst < 1e-9 && (NC_LOW..=NC_HIGH).contains(&m.nc);
        let msg = join(&[
            "Nc ",
            &number(m.nc, 2),
            " against ",
            &number(m.nc_expected, 2),
            " expected from GC3 ",
            &number(m.gc3, 3),
            "; worst RSCU family error ",
            &number(m.worst, 3),
        ]);
        (ok, msg)
    }

    fn spec(&self) -> String {
        spec_string(&self.params)
    }
}

/// Evaluate N19 from its `key=val` spec.
pub fn eval(spec: &str, sel: &SelectionMask, w: f64, h: f64) -> Result<NotebookFrame, String> {
    let counts = parse_table(DATA)?;
    let params = parse_params(PARAMS, spec)?;
    Ok(run(&Codons { params, counts }, sel, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    fn full() -> SelectionMask {
        SelectionMask::all_selected(ROWS)
    }

    fn uniform(c: f64) -> [f64; 64] {
        let mut counts = [0.0; 64];
        for (i, slot) in counts.iter_mut().enumerate() {
            if !is_stop(i) {
                *slot = c;
            }
        }
        counts
    }

    #[test]
    fn standard_code_has_61_sense_codons_and_three_stops() {
        assert_eq!(CODE.len(), 64);
        assert_eq!((0..64).filter(|&i| !is_stop(i)).count(), ROWS);
        assert_eq!(codon_name(14), "TGA");
        assert!(is_stop(14));
        assert_eq!(codon_name(42), "AAA");
        assert_eq!(CODE.as_bytes()[42] as char, 'K');
        assert_eq!(CODE.as_bytes()[35] as char, 'M');
        assert_eq!(CODE.as_bytes()[15] as char, 'W');
        assert_eq!(synonyms('M'), vec![35]);
        assert_eq!(synonyms('L').len(), 6);
    }

    /// Wright's F by hand: Phe TTT 3, TTC 1 gives p = (0.75, 0.25) and F = (4 * 0.625 - 1) / 3.
    #[test]
    fn family_f_matches_hand_worked_cases() {
        assert!((family_f(&[3.0, 1.0]) - 0.5).abs() < 1e-12);
        assert!((family_f(&[5.0, 5.0]) - 4.0 / 9.0).abs() < 1e-12);
        assert!((family_f(&[4.0, 0.0]) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn expected_nc_is_wright_curve() {
        assert!((expected_nc(0.0) - 31.0).abs() < 1e-12);
        assert!((expected_nc(0.5) - 60.5).abs() < 1e-12);
        assert!((expected_nc(1.0) - 32.0).abs() < 1e-12);
    }

    /// Equal counts `c` everywhere: each F is `(c - 1) / (k c - 1)` for a k-fold family.
    #[test]
    fn uniform_usage_gives_the_closed_form_nc() {
        let c = 100.0;
        let f = |k: f64| (c - 1.0) / (k * c - 1.0);
        let want = 2.0 + 9.0 / f(2.0) + 1.0 / f(3.0) + 5.0 / f(4.0) + 3.0 / f(6.0);
        let m = analyse(&uniform(c), 0.0);
        assert!((m.nc - want).abs() < 1e-9, "{} vs {want}", m.nc);
        assert!(m.worst < 1e-9);
        assert_eq!(m.rscu.len(), ROWS);
        assert!(m.rscu.iter().all(|r| (r - 1.0).abs() < 1e-9));
    }

    const TWO: &[&[&str]] = &[
        &["TTT", "TTC"],
        &["TAT", "TAC"],
        &["CAT", "CAC"],
        &["CAA", "CAG"],
        &["AAT", "AAC"],
        &["AAA", "AAG"],
        &["GAT", "GAC"],
        &["GAA", "GAG"],
        &["TGT", "TGC"],
    ];
    const THREE: &[&[&str]] = &[&["ATT", "ATC", "ATA"]];
    const FOUR: &[&[&str]] = &[
        &["GTT", "GTC", "GTA", "GTG"],
        &["CCT", "CCC", "CCA", "CCG"],
        &["ACT", "ACC", "ACA", "ACG"],
        &["GCT", "GCC", "GCA", "GCG"],
        &["GGT", "GGC", "GGA", "GGG"],
    ];
    const SIX: &[&[&str]] = &[
        &["TTA", "TTG", "CTT", "CTC", "CTA", "CTG"],
        &["TCT", "TCC", "TCA", "TCG", "AGT", "AGC"],
        &["CGT", "CGC", "CGA", "CGG", "AGA", "AGG"],
    ];

    /// Independent check: family lists written out by hand, counts read from the locked CSV
    /// and tilted here, not in the kernel.
    fn lists_nc(map: &HashMap<String, f64>) -> f64 {
        let mean = |fams: &[&[&str]]| {
            let fs: Vec<f64> = fams
                .iter()
                .map(|fam| {
                    let v: Vec<f64> = fam.iter().map(|c| map[*c]).collect();
                    family_f(&v)
                })
                .collect();
            fs.iter().sum::<f64>() / fs.len() as f64
        };
        2.0 + 9.0 / mean(TWO) + 1.0 / mean(THREE) + 5.0 / mean(FOUR) + 3.0 / mean(SIX)
    }

    #[test]
    fn locked_table_recomputes_by_hand_lists() {
        let counts = parse_table(DATA).unwrap();
        for gc3 in [-0.7, 0.0, 0.4, 1.0] {
            let mut map = HashMap::new();
            for i in (0..64).filter(|&i| !is_stop(i)) {
                let tilt = if codon_name(i).ends_with(['G', 'C']) {
                    1.0 + 0.5 * gc3
                } else {
                    1.0 - 0.5 * gc3
                };
                map.insert(codon_name(i), counts[i] * tilt);
            }
            let m = analyse(&counts, gc3);
            assert!((m.nc - lists_nc(&map)).abs() < 1e-9, "gc3 {gc3}");
            let gc: f64 = map
                .iter()
                .filter(|(k, _)| k.ends_with(['G', 'C']))
                .map(|(_, v)| v)
                .sum();
            let all: f64 = map.values().sum();
            assert!((m.gc3 - gc / all).abs() < 1e-12);
        }
    }

    /// Every RSCU bar recomputed here from the locked counts: tilted count over the family's
    /// mean tilted count, for all 2-, 4- and 6-fold families at gc3 = -1, 0 and +1.
    #[test]
    fn rscu_bars_recompute_from_tilted_counts() {
        let counts = parse_table(DATA).unwrap();
        let idx_of = |name: &str| (0..64).find(|&i| codon_name(i) == name).unwrap();
        let sense: Vec<usize> = (0..64).filter(|&i| !is_stop(i)).collect();
        for gc3 in [-1.0, 0.0, 1.0] {
            let m = analyse(&counts, gc3);
            for fam in TWO.iter().chain(FOUR).chain(SIX) {
                let tilted: Vec<f64> = fam
                    .iter()
                    .map(|c| {
                        let tilt = if c.ends_with(['G', 'C']) {
                            1.0 + 0.5 * gc3
                        } else {
                            1.0 - 0.5 * gc3
                        };
                        counts[idx_of(c)] * tilt
                    })
                    .collect();
                let mean = tilted.iter().sum::<f64>() / tilted.len() as f64;
                for (c, t) in fam.iter().zip(&tilted) {
                    let at = sense.iter().position(|&i| i == idx_of(c)).unwrap();
                    let want = t / mean;
                    assert!((m.rscu[at] - want).abs() < 1e-9, "{c} at gc3 {gc3}: {} vs {want}", m.rscu[at]);
                }
            }
        }
    }

    #[test]
    fn default_table_passes_and_reports_two_rows() {
        let f = eval("", &full(), 640.0, 380.0).unwrap();
        assert!(f.assertion_ok, "{}", f.assertion_msg);
        assert_eq!(f.canonical_spec, "gc3=0.00");
        assert_eq!(f.table_rows.len(), 2);
        assert_eq!(f.table_headers.len(), 4);
    }

    #[test]
    fn gc3_tilt_moves_the_observed_share_and_nc() {
        let low = eval("gc3=-1.00", &full(), 640.0, 380.0).unwrap();
        let high = eval("gc3=1.00", &full(), 640.0, 380.0).unwrap();
        assert_ne!(low.table_rows[0][1], high.table_rows[0][1]);
        assert!(low.assertion_ok && high.assertion_ok);
        assert!(eval("gc3=1.5", &full(), 640.0, 380.0).is_err());
        assert!(eval("view=1", &full(), 640.0, 380.0).is_err());
    }

    #[test]
    fn brushing_keeps_only_those_codons() {
        let mut sel = SelectionMask::empty(ROWS);
        (0..6).for_each(|i| sel.select(i));
        let some = eval("", &sel, 375.0, 460.0).unwrap();
        let all = eval("", &full(), 375.0, 460.0).unwrap();
        assert_ne!(some.plot.digest_hex(), all.plot.digest_hex());
        let mut tiny = SelectionMask::empty(ROWS);
        tiny.select(0);
        let fallback = eval("", &tiny, 375.0, 460.0).unwrap();
        assert_eq!(fallback.plot.digest_hex(), all.plot.digest_hex());
    }

    #[test]
    fn table_must_be_clean_and_complete() {
        assert!(parse_table("codon,count\nTGA,40\n").is_err());
        assert!(parse_table("codon,count\nTGX,40\n").is_err());
        assert!(parse_table("codon,count\nTTT 40\n").is_err());
        assert!(parse_table("codon,count\nTTT,1\n").is_err());
        assert!(parse_table("codon,count\nTTT,zz\n").is_err());
        assert!(parse_table("codon,count\nTTT,40\n").is_err());
    }

    #[test]
    fn duplicate_codon_row_is_refused() {
        let err = parse_table(&format!("{}\nTTT,7\n", DATA.trim_end())).unwrap_err();
        assert!(err.contains("duplicate row for codon TTT"), "{err}");
        // A duplicate with a count under 2 must still report the duplicate, not the count.
        let err = parse_table(&format!("{}\nTTT,1\n", DATA.trim_end())).unwrap_err();
        assert_eq!(err, "duplicate row for codon TTT");
        // The shipped table itself has no duplicate rows.
        assert!(parse_table(DATA).is_ok());
    }

    /// The shipped table with its `TTT` count replaced by `value`.
    fn with_ttt(value: &str) -> String {
        DATA.replacen("TTT,30", &format!("TTT,{value}"), 1)
    }

    #[test]
    fn counts_that_would_overflow_downstream_are_refused() {
        // 1e308: the worst family error would be inf and print NaN.
        let huge = format!("1{}", "0".repeat(308));
        assert!(parse_table(&with_ttt(&huge)).is_err());
        // 1e155: c * c overflows, so the Nc term would silently become 0.
        let square = format!("1{}", "0".repeat(155));
        assert!(parse_table(&with_ttt(&square)).is_err());
        // 1.5e308: a GC3 tilt of 1.5 overflows the tilted count.
        let tilted = format!("15{}", "0".repeat(307));
        assert!(parse_table(&with_ttt(&tilted)).is_err());
    }

    #[test]
    fn largest_accepted_count_stays_finite_at_every_tilt() {
        let big = format!("1{}", "0".repeat(149));
        let counts = parse_table(&with_ttt(&big)).unwrap();
        for gc3 in [-1.0, 0.0, 1.0] {
            let m = analyse(&counts, gc3);
            assert!(m.nc.is_finite(), "nc at gc3 {gc3}");
            assert!(m.worst.is_finite(), "worst at gc3 {gc3}");
            assert!(m.nc_expected.is_finite() && m.gc3.is_finite());
            assert!(m.rscu.iter().all(|r| r.is_finite()), "rscu at gc3 {gc3}");
        }
    }

    /// MAX_COUNT is inclusive: exactly 1e150 (1 then 150 zeros) is accepted, 1e151 is refused.
    #[test]
    fn count_at_max_count_is_accepted_and_one_past_is_refused() {
        let at_max = format!("1{}", "0".repeat(150));
        assert_eq!(parse_count(&at_max), Ok(1e150));
        let counts = parse_table(&with_ttt(&at_max)).unwrap();
        assert_eq!(counts[idx_of_ttt()], 1e150);
        let past_max = format!("1{}", "0".repeat(151));
        assert_eq!(parse_count(&past_max), Err("count above 1e150".to_string()));
        assert!(parse_table(&with_ttt(&past_max)).is_err());
    }

    /// The count floor (the 2.0 check in parse_count, not MAX_COUNT) is inclusive: the text 2
    /// parses to 2.0 and is accepted. The text 1 is below it and is refused with "count below 2".
    #[test]
    fn count_at_lower_limit_is_accepted() {
        assert_eq!(parse_f64_decimal("2"), Some(2.0));
        assert_eq!(parse_count("2"), Ok(2.0));
        assert_eq!(parse_count("1"), Err("count below 2".to_string()));
    }

    fn idx_of_ttt() -> usize {
        (0..64).find(|&i| codon_name(i) == "TTT").unwrap()
    }

    #[test]
    fn headerless_file_is_refused() {
        // The first codon row must not be swallowed as a header.
        let body: Vec<&str> = DATA.lines().skip(2).collect();
        let headerless = format!("TTT,30\nTTT,99\n{}\n", body.join("\n"));
        let err = parse_table(&headerless).unwrap_err();
        assert!(err.contains("header"), "{err}");
        assert!(parse_table(&DATA.replacen("codon,count", "codon,n", 1)).is_err());
        assert!(parse_table("").is_err());
        assert!(parse_table(DATA).is_ok());
    }

    #[test]
    fn table_file_is_locked() {
        let file = include_str!("../../../site/content/notebooks/data/synthetic_codon_counts_n19.csv");
        assert_eq!(file, DATA);
        crate::nb_kit::assert_locked("synth-codon-counts-n19", file.as_bytes());
    }
}
