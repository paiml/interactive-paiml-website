//! N04 (`roc-pr-calibration-drift`): Disclosed deterministic synthetic drift generator;
//! equal-mass ECE (`clamp(0,1)` + skip empty bins, `0 <= ECE <= 1`),
//! reference-quantile PSI with Laplace smoothing (`alpha = 0.5`, `PSI >= 0`),
//! grouped-tie ROC/PR (`(0,1)` anchor, `P==0||N==0` guard).

use crate::crypto::{derive_cell_seed, sha256_hex, ChaCha8Rng};
use crate::dag::{DagGraph, DagStages, NodeKind, SelectionMask};
use crate::fmt::{
    cos_compact, fmt_fixed2, fmt_fixed4, parse_f64_decimal, parse_i32_decimal, parse_kv_pairs,
};
use gg_core::{
    clamp_f64, compile_plot, sort_f64_asc, AxisScale, Domain, FacetWrap, Layer, PanelSpec, PlotIr,
    PlotSpec, ACCENT, BLUE, CORAL, GREEN, TEXT_MUTED,
};

/// Parsed parameters for N04.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct N04Params {
    pub drift_shift: f64,
    pub temp_scale: f64,
    pub bins: i32,
    pub pos_rate: f64,
}

impl Default for N04Params {
    fn default() -> Self {
        Self {
            drift_shift: 0.45,
            temp_scale: 1.35,
            bins: 10,
            pos_rate: 0.35,
        }
    }
}

impl N04Params {
    /// Canonical `key=val` serialization.
    pub fn to_spec_string(self) -> String {
        format!(
            "drift_shift={}\ntemp_scale={}\nbins={}\npos_rate={}",
            fmt_fixed2(self.drift_shift),
            fmt_fixed2(self.temp_scale),
            self.bins,
            fmt_fixed2(self.pos_rate),
        )
    }

    fn apply_kv(&mut self, k: &str, v: &str) -> Result<(), String> {
        match k {
            "drift_shift" => {
                self.drift_shift = parse_f64_decimal(v).ok_or("invalid drift_shift")?
            }
            "temp_scale" => self.temp_scale = parse_f64_decimal(v).ok_or("invalid temp_scale")?,
            "bins" => self.bins = parse_i32_decimal(v).ok_or("invalid bins")?,
            "pos_rate" => self.pos_rate = parse_f64_decimal(v).ok_or("invalid pos_rate")?,
            _ => return Err(format!("unknown N04 param '{k}'")),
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

/// Calibration bin summary for reliability diagram.
#[derive(Clone, Copy, Debug)]
pub struct CalibBin {
    pub mean_pred: f64,
    pub mean_obs: f64,
    pub count: usize,
}

/// Evaluated N04 reactive notebook output.
#[derive(Clone, Debug)]
pub struct N04Evaluation {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub auroc: f64,
    pub auprc: f64,
    pub ece: f64,
    pub psi: f64,
}

/// Build the strictly acyclic reactive DAG for N04.
pub fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("src_drift_synth", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("src_params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("src_selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "xf_metrics",
        NodeKind::Transform,
        &["src_drift_synth", "src_params", "src_selection"],
    );
    let _ = g.add_node("view_plot", NodeKind::ViewPlot, &["xf_metrics"]);
    let _ = g.add_node("view_table", NodeKind::ViewTable, &["xf_metrics"]);
    let _ = g.add_node("view_assert", NodeKind::ViewAssertion, &["xf_metrics"]);
    g
}

fn sigmoid(z: f64) -> f64 {
    1.0 / (1.0 + (-clamp_f64(z, -30.0, 30.0)).exp())
}

fn next_normal(rng: &mut ChaCha8Rng) -> f64 {
    let u1 = clamp_f64(rng.next_f64(), 1e-12, 1.0 - 1e-12);
    let u2 = rng.next_f64();
    (-2.0 * u1.ln()).sqrt() * cos_compact(core::f64::consts::TAU * u2)
}

fn generate_cohorts(params: N04Params) -> (Vec<f64>, Vec<f64>, Vec<u8>) {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(2026, "n04-drift", "cohort-v1"));
    let n = 200usize;
    let pr = clamp_f64(params.pos_rate, 0.0, 1.0);
    let temp = params.temp_scale.max(0.05);
    let mut ref_scores = Vec::with_capacity(n);
    let mut cur_scores = Vec::with_capacity(n);
    let mut cur_labels = Vec::with_capacity(n);
    for _ in 0..n {
        let z_ref = next_normal(&mut rng);
        ref_scores.push(sigmoid(z_ref));

        let is_pos = rng.next_f64() < pr;
        let mean_z = if is_pos { 1.1 } else { -0.9 };
        let logit = mean_z + 0.85 * next_normal(&mut rng) + params.drift_shift;
        // Quantize lightly to exercise grouped-tie ROC/PR handling
        let p_raw = sigmoid(logit / temp);
        let p_q = (p_raw * 200.0).round() / 200.0;
        cur_scores.push(clamp_f64(p_q, 0.0, 1.0));
        cur_labels.push(u8::from(is_pos));
    }
    (ref_scores, cur_scores, cur_labels)
}

fn sort_indices_desc(scores: &[f64]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..scores.len()).collect();
    for i in 1..idx.len() {
        let key = idx[i];
        let kv = scores[key];
        let mut j = i;
        while j > 0 && scores[idx[j - 1]] < kv {
            idx[j] = idx[j - 1];
            j -= 1;
        }
        idx[j] = key;
    }
    idx
}

/// Grouped-tie ROC/PR curves and areas `(roc_pts, pr_pts, auroc, auprc)`.
pub type RocPrCurves = (Vec<(f64, f64)>, Vec<(f64, f64)>, f64, f64);

/// Compute grouped-tie ROC and PR curves with `(0, 1)` PR anchor and `P==0||N==0` guard.
pub fn compute_roc_pr(scores: &[f64], labels: &[u8]) -> RocPrCurves {
    let pos: usize = labels.iter().map(|&y| usize::from(y > 0)).sum();
    let neg = labels.len().saturating_sub(pos);
    if pos == 0 || neg == 0 {
        return (
            vec![(0.0, 0.0), (1.0, 1.0)],
            vec![(0.0, 1.0), (1.0, 0.0)],
            0.0,
            0.0,
        );
    }
    let order = sort_indices_desc(scores);
    let mut roc = vec![(0.0, 0.0)];
    let mut pr = vec![(0.0, 1.0)];
    let (mut tp, mut fp) = (0usize, 0usize);
    let mut i = 0;
    while i < order.len() {
        let s = scores[order[i]];
        while i < order.len() && (scores[order[i]] - s).abs() <= 1e-12 {
            if labels[order[i]] > 0 {
                tp += 1;
            } else {
                fp += 1;
            }
            i += 1;
        }
        let fpr = (fp as f64) / (neg as f64);
        let tpr = (tp as f64) / (pos as f64);
        let prec = (tp as f64) / ((tp + fp) as f64);
        roc.push((fpr, tpr));
        pr.push((tpr, prec));
    }
    let mut auroc = 0.0;
    for w in roc.windows(2) {
        auroc += (w[1].0 - w[0].0) * 0.5 * (w[0].1 + w[1].1);
    }
    let mut auprc = 0.0;
    for w in pr.windows(2) {
        auprc += (w[1].0 - w[0].0) * 0.5 * (w[0].1 + w[1].1);
    }
    (
        roc,
        pr,
        clamp_f64(auroc, 0.0, 1.0),
        clamp_f64(auprc, 0.0, 1.0),
    )
}

/// Equal-mass Expected Calibration Error (`clamp(0,1)`, skips empty bins, `0 <= ECE <= 1`).
pub fn compute_equal_mass_ece(scores: &[f64], labels: &[u8], bins: usize) -> (f64, Vec<CalibBin>) {
    let n = scores.len().min(labels.len());
    if n == 0 {
        return (0.0, Vec::new());
    }
    let b = bins.clamp(2, 20);
    let mut order = sort_indices_desc(scores);
    order.reverse();
    let mut ece = 0.0;
    let mut out = Vec::with_capacity(b);
    for k in 0..b {
        let lo = (k * n) / b;
        let hi = ((k + 1) * n) / b;
        if hi <= lo {
            continue;
        }
        let cnt = hi - lo;
        let mut sp = 0.0;
        let mut sy = 0.0;
        for &idx in &order[lo..hi] {
            sp += clamp_f64(scores[idx], 0.0, 1.0);
            sy += f64::from(labels[idx] > 0);
        }
        let mp = sp / (cnt as f64);
        let mo = sy / (cnt as f64);
        ece += ((cnt as f64) / (n as f64)) * (mp - mo).abs();
        out.push(CalibBin {
            mean_pred: mp,
            mean_obs: mo,
            count: cnt,
        });
    }
    (clamp_f64(ece, 0.0, 1.0), out)
}

fn quantile_edges(scores: &[f64], b: usize) -> Vec<f64> {
    let mut sorted = scores.to_vec();
    sort_f64_asc(&mut sorted);
    (1..b)
        .map(|k| sorted[((k * sorted.len()) / b).min(sorted.len() - 1)])
        .collect()
}

fn count_by_edges(scores: &[f64], edges: &[f64], b: usize) -> Vec<usize> {
    let mut counts = vec![0usize; b];
    for &v in scores {
        counts[edges.iter().take_while(|&&e| v > e).count()] += 1;
    }
    counts
}

/// Reference-quantile Population Stability Index with Laplace smoothing (`alpha = 0.5`, `PSI >= 0`).
pub fn compute_psi(ref_scores: &[f64], cur_scores: &[f64], bins: usize) -> f64 {
    if ref_scores.is_empty() || cur_scores.is_empty() {
        return 0.0;
    }
    let b = bins.clamp(2, 20);
    let edges = quantile_edges(ref_scores, b);
    let r_cnt = count_by_edges(ref_scores, &edges, b);
    let c_cnt = count_by_edges(cur_scores, &edges, b);
    let alpha = 0.5;
    let r_den = (ref_scores.len() as f64) + alpha * (b as f64);
    let c_den = (cur_scores.len() as f64) + alpha * (b as f64);
    let mut psi = 0.0;
    for i in 0..b {
        let p = ((r_cnt[i] as f64) + alpha) / r_den;
        let q = ((c_cnt[i] as f64) + alpha) / c_den;
        psi += (q - p) * (q / p).ln();
    }
    psi.max(0.0)
}

fn filter_cohort(
    cur_s_all: Vec<f64>,
    cur_y_all: Vec<u8>,
    selection: &SelectionMask,
) -> (Vec<f64>, Vec<u8>) {
    let mut cur_s = Vec::new();
    let mut cur_y = Vec::new();
    for i in 0..cur_s_all.len() {
        if selection.is_empty() || selection.is_selected(i) {
            cur_s.push(cur_s_all[i]);
            cur_y.push(cur_y_all[i]);
        }
    }
    if cur_s.len() < 10 {
        (cur_s_all, cur_y_all)
    } else {
        (cur_s, cur_y)
    }
}

fn n04_domain_ok(params: N04Params) -> bool {
    params.temp_scale > 0.0
        && params.pos_rate > 0.0
        && params.pos_rate < 1.0
        && (2..=20).contains(&params.bins)
}

fn n04_assertion(
    params: N04Params,
    pos: usize,
    neg: usize,
    auroc: f64,
    auprc: f64,
    ece: f64,
    psi: f64,
) -> (bool, String) {
    let domain_ok = n04_domain_ok(params);
    let ok = domain_ok
        && pos > 0
        && neg > 0
        && (0.0..=1.0).contains(&ece)
        && psi >= 0.0
        && (0.0..=1.0).contains(&auroc);
    let msg = if ok {
        format!(
            "OK: AUROC={} AUPRC={} ECE={} PSI={} (P={pos}, N={neg})",
            fmt_fixed4(auroc),
            fmt_fixed4(auprc),
            fmt_fixed4(ece),
            fmt_fixed4(psi),
        )
    } else {
        format!(
            "FALSIFIED: domain_ok={domain_ok} P={pos} N={neg} temp_scale={}",
            fmt_fixed2(params.temp_scale),
        )
    };
    (ok, msg)
}

struct N04Runner<'a> {
    params: N04Params,
    selection: &'a SelectionMask,
    width: f64,
    height: f64,
    bins: usize,
    roc: Vec<(f64, f64)>,
    pr: Vec<(f64, f64)>,
    calib: Vec<CalibBin>,
    auroc: f64,
    auprc: f64,
    ece: f64,
    psi: f64,
    pos: usize,
    neg: usize,
    plot: PlotIr,
    table_headers: Vec<String>,
    table_rows: Vec<Vec<String>>,
    assertion_ok: bool,
    assertion_msg: String,
}

impl DagStages for N04Runner<'_> {
    fn transform(&mut self) {
        let (ref_s, cur_s_all, cur_y_all) = generate_cohorts(self.params);
        let (cur_s, cur_y) = filter_cohort(cur_s_all, cur_y_all, self.selection);
        (self.roc, self.pr, self.auroc, self.auprc) = compute_roc_pr(&cur_s, &cur_y);
        (self.ece, self.calib) = compute_equal_mass_ece(&cur_s, &cur_y, self.bins);
        self.psi = compute_psi(&ref_s, &cur_s, self.bins);
        self.pos = cur_y.iter().map(|&y| usize::from(y > 0)).sum();
        self.neg = cur_y.len().saturating_sub(self.pos);
    }

    fn view_plot(&mut self) {
        self.plot = build_n04_plot(&self.roc, &self.pr, &self.calib, self.width, self.height);
    }

    fn view_table(&mut self) {
        self.table_headers = vec![
            "Bin".into(),
            "Mean Pred".into(),
            "Obs Rate".into(),
            "Count".into(),
        ];
        self.table_rows = self
            .calib
            .iter()
            .enumerate()
            .take(6)
            .map(|(i, b)| {
                vec![
                    format!("Bin {}", i + 1),
                    fmt_fixed4(b.mean_pred),
                    fmt_fixed4(b.mean_obs),
                    format!("{}", b.count),
                ]
            })
            .collect();
    }

    fn view_assertion(&mut self) {
        (self.assertion_ok, self.assertion_msg) = n04_assertion(
            self.params,
            self.pos,
            self.neg,
            self.auroc,
            self.auprc,
            self.ece,
            self.psi,
        );
    }
}

/// Evaluate N04 reactive DAG for given parameters, selection, and viewport dimensions.
pub fn evaluate(
    params: N04Params,
    selection: &SelectionMask,
    width: f64,
    height: f64,
) -> N04Evaluation {
    let _param_hash = sha256_hex(params.to_spec_string().as_bytes());
    let mut r = N04Runner {
        params,
        selection,
        width,
        height,
        bins: params.bins.clamp(2, 20) as usize,
        roc: Vec::new(),
        pr: Vec::new(),
        calib: Vec::new(),
        auroc: 0.0,
        auprc: 0.0,
        ece: 0.0,
        psi: 0.0,
        pos: 0,
        neg: 0,
        plot: PlotIr::new(width, height, ""),
        table_headers: Vec::new(),
        table_rows: Vec::new(),
        assertion_ok: false,
        assertion_msg: String::new(),
    };
    build_dag().run(&mut r);

    let telemetry = format!(
        "N04 | AUROC={} ECE={} PSI={} | digest={} | {}",
        fmt_fixed4(r.auroc),
        fmt_fixed4(r.ece),
        fmt_fixed4(r.psi),
        r.plot.digest_hex(),
        r.assertion_msg,
    );

    N04Evaluation {
        plot: r.plot,
        table_headers: r.table_headers,
        table_rows: r.table_rows,
        assertion_ok: r.assertion_ok,
        assertion_msg: r.assertion_msg,
        telemetry,
        auroc: r.auroc,
        auprc: r.auprc,
        ece: r.ece,
        psi: r.psi,
    }
}

fn build_n04_plot(
    roc: &[(f64, f64)],
    pr: &[(f64, f64)],
    calib: &[CalibBin],
    width: f64,
    height: f64,
) -> PlotIr {
    let p1 = PanelSpec {
        title: "Grouped-Tie ROC (Blue) & PR (Green)".into(),
        x_domain: Domain::new(0.0, 1.0),
        y_domain: Domain::new(0.0, 1.0),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers: vec![
            Layer::segments(vec![0.0], vec![0.0], vec![1.0], vec![1.0], TEXT_MUTED, true),
            Layer::path(
                roc.iter().map(|p| p.0).collect(),
                roc.iter().map(|p| p.1).collect(),
                BLUE,
            ),
            Layer::path(
                pr.iter().map(|p| p.0).collect(),
                pr.iter().map(|p| p.1).collect(),
                GREEN,
            ),
        ],
    };
    let cx: Vec<f64> = calib.iter().map(|b| b.mean_pred).collect();
    let cy: Vec<f64> = calib.iter().map(|b| b.mean_obs).collect();
    let p2 = PanelSpec {
        title: "Equal-Mass Reliability Diagram (Amber vs Ideal)".into(),
        x_domain: Domain::new(0.0, 1.0),
        y_domain: Domain::new(0.0, 1.0),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers: vec![
            Layer::segments(vec![0.0], vec![0.0], vec![1.0], vec![1.0], TEXT_MUTED, true),
            Layer::path(cx.clone(), cy.clone(), ACCENT),
            Layer::points(cx, cy, CORAL),
        ],
    };
    compile_plot(&PlotSpec {
        title: "ROC/PR, Equal-Mass Calibration (ECE) & Quantile Drift (PSI)".into(),
        x_label: "FPR / Recall / Pred Prob".into(),
        y_label: "TPR / Precision / Obs Rate".into(),
        width,
        height,
        facet: FacetWrap {
            cols: 2,
            gap_x: 10.0,
            gap_y: 10.0,
        },
        panels: vec![p1, p2],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn n04_roc_pr_ece_psi_and_falsification_work() {
        let def = N04Params::default();
        assert_eq!(N04Params::parse(&def.to_spec_string()).unwrap(), def);
        assert!(N04Params::parse("bad=1").is_err());

        let sel = SelectionMask::all_selected(200);
        let ev = evaluate(def, &sel, 640.0, 360.0);
        assert!(ev.assertion_ok, "{}", ev.assertion_msg);
        assert!(ev.auroc > 0.65 && ev.auroc <= 1.0);
        assert!((0.0..=1.0).contains(&ev.ece));
        assert!(ev.psi >= 0.0);

        // Empty selection fallback
        let empty = SelectionMask::empty(200);
        assert!(evaluate(def, &empty, 375.0, 480.0).assertion_ok);

        // Falsification via P==0 (pos_rate=0.0)
        let bad = N04Params {
            pos_rate: 0.0,
            ..def
        };
        let ev_bad = evaluate(bad, &sel, 640.0, 360.0);
        assert!(!ev_bad.assertion_ok);
        assert!(ev_bad.assertion_msg.starts_with("FALSIFIED:"));

        // Edge guards
        assert_eq!(compute_equal_mass_ece(&[], &[], 5).0, 0.0);
        assert_eq!(compute_equal_mass_ece(&[0.5], &[1], 10).1.len(), 1);
        assert_eq!(compute_psi(&[], &[0.5], 5), 0.0);
    }

    #[test]
    fn n04_compute_roc_pr_pins_tied_values() {
        // Scores 0.8 tie (one positive, one negative): grouped as a single step.
        let scores = [0.9, 0.8, 0.8, 0.3];
        let labels = [1u8, 1, 0, 0];
        let (roc, pr, auroc, auprc) = compute_roc_pr(&scores, &labels);
        let expect_roc = [(0.0, 0.0), (0.0, 0.5), (0.5, 1.0), (1.0, 1.0)];
        let expect_pr = [(0.0, 1.0), (0.5, 1.0), (1.0, 2.0 / 3.0), (1.0, 0.5)];
        assert_eq!(roc.len(), expect_roc.len());
        assert_eq!(pr.len(), expect_pr.len());
        for (got, want) in roc.iter().zip(expect_roc.iter()) {
            assert!((got.0 - want.0).abs() < 1e-12, "roc {got:?} vs {want:?}");
            assert!((got.1 - want.1).abs() < 1e-12, "roc {got:?} vs {want:?}");
        }
        for (got, want) in pr.iter().zip(expect_pr.iter()) {
            assert!((got.0 - want.0).abs() < 1e-12, "pr {got:?} vs {want:?}");
            assert!((got.1 - want.1).abs() < 1e-12, "pr {got:?} vs {want:?}");
        }
        assert!((auroc - 0.875).abs() < 1e-12, "auroc={auroc}");
        assert!((auprc - 11.0 / 12.0).abs() < 1e-12, "auprc={auprc}");
    }
}

#[cfg(test)]
mod ece_bins_clamp_tests {
    use super::*;

    #[test]
    fn n04_equal_mass_ece_bins_clamp_to_two_through_twenty() {
        // 40 scores i/40 with all labels positive: every equal-mass bin is non-empty.
        let scores: Vec<f64> = (0..40).map(|i| f64::from(i) / 40.0).collect();
        let labels = vec![1u8; 40];
        let (_, bins_19) = compute_equal_mass_ece(&scores, &labels, 19);
        assert_eq!(bins_19.len(), 19);
        let (_, bins_21) = compute_equal_mass_ece(&scores, &labels, 21);
        assert_eq!(bins_21.len(), 20);
    }
}
