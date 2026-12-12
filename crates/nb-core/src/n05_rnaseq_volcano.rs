//! N05 (`rnaseq-volcano-differential-expr`): Curated open-access Bioconductor `airway`
//! (`GSE52778`, Bioconductor 3.19 / DESeq2 v1.44.0 precomputed GLM) top-40 variance-ranked
//! subset; exact `bh_fdr` (`f64::total_cmp` sort + backward cumulative min spanning ties),
//! `-log10(q.max(1e-300))`, independent-filtering mask, composed `gg_core::volcano_spec`,
//! and brush-filtered gene table.

use crate::crypto::sha256_hex;
use crate::dag::{DagGraph, DagStages, NodeKind, SelectionMask};
use crate::fmt::{fmt_fixed2, fmt_fixed4, parse_f64_decimal, parse_kv_pairs};
use gg_core::{clamp_f64, compile_plot, volcano_spec, PlotIr};

include!(concat!(env!("OUT_DIR"), "/airway_data.rs"));

/// Parsed parameters for N05.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct N05Params {
    pub lfc_thresh: f64,
    pub fdr_alpha: f64,
    pub min_base_mean: f64,
}

impl Default for N05Params {
    fn default() -> Self {
        Self {
            lfc_thresh: 1.0,
            fdr_alpha: 0.05,
            min_base_mean: 10.0,
        }
    }
}

impl N05Params {
    /// Canonical `key=val` serialization.
    pub fn to_spec_string(self) -> String {
        format!(
            "lfc_thresh={}\nfdr_alpha={}\nmin_base_mean={}",
            fmt_fixed2(self.lfc_thresh),
            fmt_fixed4(self.fdr_alpha),
            fmt_fixed2(self.min_base_mean),
        )
    }

    /// Parse from `key=val` spec with strict key allowlist.
    pub fn parse(spec: &str) -> Result<Self, String> {
        let mut p = Self::default();
        for (k, v) in parse_kv_pairs(spec)? {
            match k.as_str() {
                "lfc_thresh" => p.lfc_thresh = parse_f64_decimal(&v).ok_or("invalid lfc_thresh")?,
                "fdr_alpha" => p.fdr_alpha = parse_f64_decimal(&v).ok_or("invalid fdr_alpha")?,
                "min_base_mean" => {
                    p.min_base_mean = parse_f64_decimal(&v).ok_or("invalid min_base_mean")?
                }
                _ => return Err(format!("unknown N05 param '{k}'")),
            }
        }
        Ok(p)
    }
}

/// Evaluated N05 reactive notebook output.
#[derive(Clone, Debug)]
pub struct N05Evaluation {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub sig_count: usize,
    pub passed_count: usize,
}

/// Build the strictly acyclic reactive DAG for N05.
pub fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("src_airway", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("src_params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("src_selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "xf_bh_fdr",
        NodeKind::Transform,
        &["src_airway", "src_params", "src_selection"],
    );
    let _ = g.add_node("view_plot", NodeKind::ViewPlot, &["xf_bh_fdr"]);
    let _ = g.add_node("view_table", NodeKind::ViewTable, &["xf_bh_fdr"]);
    let _ = g.add_node("view_assert", NodeKind::ViewAssertion, &["xf_bh_fdr"]);
    g
}

fn sort_indices_total_cmp(pvals: &[f64], active: &[usize]) -> Vec<usize> {
    let mut order = active.to_vec();
    for i in 1..order.len() {
        let key = order[i];
        let mut j = i;
        while j > 0 && pvals[order[j - 1]].total_cmp(&pvals[key]).is_gt() {
            order[j] = order[j - 1];
            j -= 1;
        }
        order[j] = key;
    }
    order
}

/// Exact Benjamini-Hochberg FDR adjustment with independent-filtering mask.
/// Uses `f64::total_cmp` ordering + backward cumulative minimum spanning ties -> monotonic `q`.
pub fn bh_fdr(pvals: &[f64], mask: &[bool]) -> Vec<Option<f64>> {
    let n = pvals.len().min(mask.len());
    let mut out = vec![None; n];
    let active: Vec<usize> = (0..n)
        .filter(|&i| mask[i] && pvals[i].is_finite() && pvals[i] >= 0.0)
        .collect();
    let m = active.len();
    if m == 0 {
        return out;
    }
    let order = sort_indices_total_cmp(pvals, &active);
    let mf = m as f64;
    let mut q_sorted = vec![1.0; m];
    let mut run_min = 1.0_f64;
    for rev in 0..m {
        let rank = m - rev;
        let idx = order[rank - 1];
        let raw_q = clamp_f64(pvals[idx] * mf / (rank as f64), 0.0, 1.0);
        run_min = run_min.min(raw_q);
        q_sorted[rank - 1] = run_min;
    }
    for (pos, &orig_idx) in order.iter().enumerate() {
        out[orig_idx] = Some(q_sorted[pos]);
    }
    out
}

fn check_bh_monotonic(pvals: &[f64], qvals: &[Option<f64>]) -> bool {
    let active: Vec<usize> = (0..pvals.len()).filter(|&i| qvals[i].is_some()).collect();
    let order = sort_indices_total_cmp(pvals, &active);
    for w in order.windows(2) {
        let q0 = qvals[w[0]].unwrap_or(1.0);
        let q1 = qvals[w[1]].unwrap_or(1.0);
        if q0 > q1 + 1e-12 {
            return false;
        }
    }
    true
}

#[derive(Default)]
struct VolcanoPoints {
    lfcs: Vec<f64>,
    ys: Vec<f64>,
    labels: Vec<String>,
    rows: Vec<Vec<String>>,
    sig_count: usize,
    passed_count: usize,
}

fn collect_volcano_points(
    params: N05Params,
    qvals: &[Option<f64>],
    selection: &SelectionMask,
) -> VolcanoPoints {
    let mut vp = VolcanoPoints {
        lfcs: Vec::new(),
        ys: Vec::new(),
        labels: Vec::new(),
        rows: Vec::new(),
        sig_count: 0,
        passed_count: 0,
    };
    for (i, &(sym, _ens, bm, lfc, _pv)) in AIRWAY_GENES.iter().enumerate() {
        let Some(q) = qvals[i] else {
            continue;
        };
        vp.passed_count += 1;
        let y = -q.max(1e-300).log10();
        let is_sig = lfc.abs() >= params.lfc_thresh && q <= params.fdr_alpha;
        vp.sig_count += usize::from(is_sig);
        vp.lfcs.push(lfc);
        vp.ys.push(y);
        vp.labels.push(if i < 6 && is_sig {
            sym.to_string()
        } else {
            String::new()
        });
        if (selection.is_empty() || selection.is_selected(i)) && vp.rows.len() < 8 {
            vp.rows.push(vec![
                sym.to_string(),
                fmt_fixed2(bm),
                fmt_fixed2(lfc),
                fmt_fixed2(y),
            ]);
        }
    }
    vp
}

fn n05_assertion(params: N05Params, monotonic: bool, vp: &VolcanoPoints) -> (bool, String) {
    let domain_ok = params.fdr_alpha > 0.0
        && params.fdr_alpha <= 1.0
        && params.lfc_thresh >= 0.0
        && params.min_base_mean >= 0.0;
    let ok = domain_ok && monotonic && vp.passed_count >= 1;
    let msg = if ok {
        format!(
            "OK: BH-FDR monotonic ({}/{} passed filter, {} DEGs at |LFC|>={}, q<={})",
            vp.passed_count,
            AIRWAY_GENES.len(),
            vp.sig_count,
            fmt_fixed2(params.lfc_thresh),
            fmt_fixed4(params.fdr_alpha),
        )
    } else {
        format!(
            "FALSIFIED: domain_ok={domain_ok} monotonic={monotonic} passed={}",
            vp.passed_count,
        )
    };
    (ok, msg)
}

struct N05Runner<'a> {
    params: N05Params,
    selection: &'a SelectionMask,
    width: f64,
    height: f64,
    monotonic: bool,
    vp: VolcanoPoints,
    plot: PlotIr,
    table_headers: Vec<String>,
    table_rows: Vec<Vec<String>>,
    assertion_ok: bool,
    assertion_msg: String,
}

impl DagStages for N05Runner<'_> {
    fn transform(&mut self) {
        let pvals: Vec<f64> = AIRWAY_GENES.iter().map(|g| g.4).collect();
        let mask: Vec<bool> = AIRWAY_GENES
            .iter()
            .map(|g| g.2 >= self.params.min_base_mean)
            .collect();
        let qvals = bh_fdr(&pvals, &mask);
        self.monotonic = check_bh_monotonic(&pvals, &qvals);
        self.vp = collect_volcano_points(self.params, &qvals, self.selection);
    }

    fn view_plot(&mut self) {
        self.plot = compile_plot(&volcano_spec(
            "Bioconductor airway (GSE52778) DESeq2 Volcano Plot",
            &self.vp.lfcs,
            &self.vp.ys,
            &self.vp.labels,
            (
                self.params.lfc_thresh,
                -self.params.fdr_alpha.max(1e-300).log10(),
            ),
            self.width,
            self.height,
        ));
    }

    fn view_table(&mut self) {
        self.table_headers = vec![
            "Gene".into(),
            "BaseMean".into(),
            "log2FC".into(),
            "-log10(q)".into(),
        ];
        self.table_rows = self.vp.rows.clone();
    }

    fn view_assertion(&mut self) {
        (self.assertion_ok, self.assertion_msg) =
            n05_assertion(self.params, self.monotonic, &self.vp);
    }
}

/// Evaluate N05 reactive DAG for given parameters, brush selection, and viewport dimensions.
pub fn evaluate(
    params: N05Params,
    selection: &SelectionMask,
    width: f64,
    height: f64,
) -> N05Evaluation {
    let _param_hash = sha256_hex(params.to_spec_string().as_bytes());
    let mut r = N05Runner {
        params,
        selection,
        width,
        height,
        monotonic: false,
        vp: VolcanoPoints::default(),
        plot: PlotIr::new(width, height, ""),
        table_headers: Vec::new(),
        table_rows: Vec::new(),
        assertion_ok: false,
        assertion_msg: String::new(),
    };
    build_dag().run(&mut r);

    let telemetry = format!(
        "N05 | passed={} sig={} | digest={} | {}",
        r.vp.passed_count,
        r.vp.sig_count,
        r.plot.digest_hex(),
        r.assertion_msg,
    );

    N05Evaluation {
        plot: r.plot,
        table_headers: r.table_headers,
        table_rows: r.table_rows,
        assertion_ok: r.assertion_ok,
        assertion_msg: r.assertion_msg,
        telemetry,
        sig_count: r.vp.sig_count,
        passed_count: r.vp.passed_count,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n05_bh_fdr_monotonicity_and_falsification_work() {
        let def = N05Params::default();
        assert_eq!(N05Params::parse(&def.to_spec_string()).unwrap(), def);
        assert!(N05Params::parse("bad=1").is_err());

        // Tie-spanning BH-FDR check
        let q = bh_fdr(&[0.04, 0.01, 0.04, 0.50], &[true, true, true, false]);
        assert!(q[3].is_none());
        assert!((q[1].unwrap() - 0.03).abs() < 1e-9);
        assert!((q[0].unwrap() - q[2].unwrap()).abs() < 1e-9);
        assert!(bh_fdr(&[0.1], &[false])[0].is_none());
        assert!(!check_bh_monotonic(&[0.01, 0.05], &[Some(0.2), Some(0.1)]));

        let sel = SelectionMask::all_selected(AIRWAY_GENES.len());
        let ev = evaluate(def, &sel, 640.0, 360.0);
        assert!(ev.assertion_ok, "{}", ev.assertion_msg);
        assert_eq!(ev.passed_count, 38);
        assert!(ev.sig_count >= 20);

        // Either threshold redraws the plot.
        for moved in [
            N05Params {
                lfc_thresh: def.lfc_thresh + 1.0,
                ..def
            },
            N05Params {
                fdr_alpha: def.fdr_alpha / 10.0,
                ..def
            },
        ] {
            let ev_moved = evaluate(moved, &sel, 640.0, 360.0);
            assert_ne!(
                ev_moved.plot.digest_hex(),
                ev.plot.digest_hex(),
                "{moved:?}"
            );
        }

        // Falsification via alpha <= 0
        let bad = N05Params {
            fdr_alpha: 0.0,
            ..def
        };
        let ev_bad = evaluate(bad, &sel, 640.0, 360.0);
        assert!(!ev_bad.assertion_ok);
        assert!(ev_bad.assertion_msg.starts_with("FALSIFIED:"));
    }

    #[test]
    fn n05_parse_single_override_and_error_arms() {
        // Single override: fdr_alpha changes, lfc_thresh keeps its default of 1.0.
        let p = N05Params::parse("fdr_alpha=0.1").unwrap();
        assert!((p.fdr_alpha - 0.1).abs() < 1e-12);
        assert!((p.lfc_thresh - N05Params::default().lfc_thresh).abs() < 1e-12);
        // Error arms: non-numeric value, two decimal points, and an empty value.
        assert!(N05Params::parse("lfc_thresh=abc").is_err());
        assert!(N05Params::parse("fdr_alpha=1.2.3").is_err());
        assert!(N05Params::parse("min_base_mean=").is_err());
    }
}
