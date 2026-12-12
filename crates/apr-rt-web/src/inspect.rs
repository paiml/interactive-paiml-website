//! Live `.apr` binary artifact inspector, diagnostic metrics, gauge bars, and contract verifier.

use crate::models::{push_fp, push_u64, AprModel, NeuralNetModel};

/// Summary statistics for a decoded tensor inside an `APR1` artifact.
#[derive(Debug, Clone, PartialEq)]
pub struct TensorMeta {
    pub name: &'static str,
    pub shape: String,
    pub dtype: &'static str,
    pub bytes: usize,
    pub min: f32,
    pub max: f32,
    pub mean: f32,
    pub std: f32,
    pub zero_pct: f32,
}

/// Directed layer node in the model's inference graph.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LayerNode {
    pub name: &'static str,
    pub input_shape: String,
    pub op: &'static str,
    pub output_shape: String,
    pub params: usize,
    pub macs: usize,
}

fn parse_int_part(s: &[u8], i: &mut usize) -> (f64, u32) {
    let mut val = 0.0f64;
    let mut digits = 0u32;
    while *i < s.len() && s[*i].is_ascii_digit() {
        val = val * 10.0 + f64::from(s[*i] - b'0');
        digits += 1;
        *i += 1;
    }
    (val, digits)
}

fn parse_frac_part(s: &[u8], i: &mut usize) -> (f64, u32) {
    if *i >= s.len() || s[*i] != b'.' {
        return (0.0, 0);
    }
    *i += 1;
    let mut val = 0.0f64;
    let mut scale = 0.1f64;
    let mut digits = 0u32;
    while *i < s.len() && s[*i].is_ascii_digit() {
        val += f64::from(s[*i] - b'0') * scale;
        scale *= 0.1;
        digits += 1;
        *i += 1;
    }
    (val, digits)
}

/// Lightweight ASCII decimal `f32` parser (avoids `core::num::dec2flt` ~35 KB WASM tables).
#[inline(never)]
pub(crate) fn parse_f32(raw: &str) -> Option<f32> {
    let s = raw.trim().as_bytes();
    let &first = s.first()?;
    let (neg, mut i) = match first {
        b'-' => (true, 1usize),
        b'+' => (false, 1usize),
        _ => (false, 0usize),
    };
    let (int_v, int_d) = parse_int_part(s, &mut i);
    let (frac_v, frac_d) = parse_frac_part(s, &mut i);
    if int_d + frac_d == 0 || i != s.len() {
        return None;
    }
    let val = int_v + frac_v;
    let res = if neg { -val } else { val } as f32;
    res.is_finite().then_some(res)
}

/// Lightweight ASCII unsigned integer parser.
#[cfg(target_arch = "wasm32")]
#[inline(never)]
pub(crate) fn parse_usize(raw: &str) -> Option<usize> {
    let s = raw.trim().as_bytes();
    if s.is_empty() {
        return None;
    }
    let mut v = 0usize;
    for &b in s {
        if !b.is_ascii_digit() {
            return None;
        }
        v = v.checked_mul(10)?.checked_add(usize::from(b - b'0'))?;
    }
    Some(v)
}

#[inline(never)]
fn shape_1d(n: usize) -> String {
    let mut s = String::from("[");
    push_u64(&mut s, n as u64);
    s.push(']');
    s
}

#[inline(never)]
fn shape_2d(r: usize, c: usize) -> String {
    let mut s = String::from("[");
    push_u64(&mut s, r as u64);
    s.push(',');
    push_u64(&mut s, c as u64);
    s.push(']');
    s
}

#[inline(never)]
fn tensor_stats(
    name: &'static str,
    shape: String,
    dtype: &'static str,
    bytes: usize,
    vals: &[f32],
) -> TensorMeta {
    if vals.is_empty() {
        return TensorMeta {
            name,
            shape,
            dtype,
            bytes,
            min: 0.0,
            max: 0.0,
            mean: 0.0,
            std: 0.0,
            zero_pct: 100.0,
        };
    }
    let mut mn = f32::INFINITY;
    let mut mx = f32::NEG_INFINITY;
    let mut sum = 0.0f64;
    let mut zeros = 0usize;
    for &v in vals {
        mn = mn.min(v);
        mx = mx.max(v);
        sum += f64::from(v);
        if v.abs() <= 1e-6 {
            zeros += 1;
        }
    }
    let n = vals.len() as f64;
    let mean = sum / n;
    let mut var = 0.0f64;
    for &v in vals {
        let d = f64::from(v) - mean;
        var += d * d;
    }
    TensorMeta {
        name,
        shape,
        dtype,
        bytes,
        min: mn,
        max: mx,
        mean: mean as f32,
        std: (var / n).sqrt() as f32,
        zero_pct: (zeros as f32 * 100.0) / vals.len() as f32,
    }
}

#[inline(never)]
fn layer(
    name: &'static str,
    input_shape: String,
    op: &'static str,
    output_shape: String,
    params: usize,
    macs: usize,
) -> LayerNode {
    LayerNode {
        name,
        input_shape,
        op,
        output_shape,
        params,
        macs,
    }
}

/// Compute a 24-bin histogram over `vals`, returning `(counts, min, max)`.
#[inline(never)]
pub fn histogram_24(vals: &[f32]) -> ([u32; 24], f32, f32) {
    let mut bins = [0u32; 24];
    if vals.is_empty() {
        return (bins, 0.0, 1.0);
    }
    let mut mn = f32::INFINITY;
    let mut mx = f32::NEG_INFINITY;
    for &v in vals {
        mn = mn.min(v);
        mx = mx.max(v);
    }
    let span = (mx - mn).max(1e-6);
    for &v in vals {
        let idx = (((v - mn) / span) * 23.999).clamp(0.0, 23.0) as usize;
        bins[idx] += 1;
    }
    (bins, mn, mx)
}

#[inline(never)]
fn dequant_vec(m: &NeuralNetModel) -> Vec<f32> {
    let n = m.w_a.len().min(64);
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let blk = i / 16;
        let wq = if m.variant == 3 {
            let d = m.w_b.get(blk * 2).copied().unwrap_or(1.0);
            let mv = m.w_b.get(blk * 2 + 1).copied().unwrap_or(0.0);
            let byte = m.q_bytes.get(i / 2).copied().unwrap_or(0);
            let nib = if i % 2 == 0 { byte & 0x0f } else { byte >> 4 };
            d * f32::from(nib) - mv
        } else {
            let s = m.w_b.get(blk).copied().unwrap_or(1.0);
            let qi = m.q_bytes.get(i).copied().unwrap_or(0) as i8;
            s * f32::from(qi)
        };
        out.push(wq);
    }
    out
}

/// Compute exact FP32 vs dequantized weight errors for `Q4_K` (v3) and `Q8_0` (v4).
#[inline(never)]
pub fn quant_errors(m: &NeuralNetModel) -> (Vec<f32>, f32, f32, f32) {
    let dq = dequant_vec(m);
    let n = dq.len();
    let mut errs = Vec::with_capacity(n);
    let (mut ab, mut n2_a, mut n2_b, mut mae, mut max_e) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for (&wf, &wq) in m.w_a.iter().zip(&dq) {
        let e = (wf - wq).abs();
        errs.push(e);
        mae += e;
        max_e = max_e.max(e);
        ab += wf * wq;
        n2_a += wf * wf;
        n2_b += wq * wq;
    }
    let cos = (ab / (n2_a.sqrt() * n2_b.sqrt()).max(1e-12)).clamp(-1.0, 1.0);
    (errs, cos, mae / n.max(1) as f32, max_e)
}

#[inline(never)]
fn push_kv_line(out: &mut String, key: &str, val: f32, dp: u8) {
    out.push_str(key);
    out.push('=');
    push_fp(out, val, dp);
    out.push('\n');
}

#[inline(never)]
fn format_ok_status(vals: [f32; 4]) -> String {
    let mut s = String::from("OK: x1=");
    push_fp(&mut s, vals[0], 2);
    s.push_str(" x2=");
    push_fp(&mut s, vals[1], 2);
    s.push_str(" thr=");
    push_fp(&mut s, vals[2], 2);
    s.push_str(" param=");
    push_fp(&mut s, vals[3], 2);
    s
}

fn push_idx_bar(out: &mut Vec<(String, f32)>, prefix: &str, idx: usize, v: f32) {
    let mut s = String::from(prefix);
    push_u64(&mut s, idx as u64);
    out.push((s, v.clamp(0.0, 1.0)));
}

type RawTensor = (&'static str, String, &'static str, usize, Vec<f32>);

fn push_f32_tensor(out: &mut Vec<RawTensor>, name: &'static str, shape: String, vals: Vec<f32>) {
    let bytes = vals.len() * 4;
    out.push((name, shape, "F32", bytes, vals));
}

fn push_tree_tensors(out: &mut Vec<RawTensor>, m: &crate::models::TreeEnsembleModel) {
    let (mut thrs, mut vals) = (Vec::new(), Vec::new());
    for t in &m.trees {
        for n in &t.nodes {
            if n.feature == 255 {
                vals.push(n.val);
            } else {
                thrs.push(n.threshold);
            }
        }
    }
    push_f32_tensor(out, "split_thresholds", shape_1d(thrs.len()), thrs);
    push_f32_tensor(out, "leaf_values", shape_1d(vals.len()), vals);
}

fn push_neural_tensors(out: &mut Vec<RawTensor>, m: &NeuralNetModel) {
    push_f32_tensor(out, "w_primary", shape_1d(m.w_a.len()), m.w_a.clone());
    if !m.w_b.is_empty() {
        push_f32_tensor(out, "w_secondary", shape_1d(m.w_b.len()), m.w_b.clone());
    }
    if !m.q_bytes.is_empty() {
        let dtype = if m.variant == 3 { "Q4_K" } else { "Q8_0" };
        let dq = dequant_vec(m);
        out.push(("q_blocks", shape_1d(dq.len()), dtype, m.q_bytes.len(), dq));
    }
}

fn push_labeled_bars(
    out: &mut Vec<(String, f32)>,
    labels: &[String],
    probs: impl IntoIterator<Item = f32>,
    fallback: &str,
) {
    for (i, p) in probs.into_iter().enumerate() {
        let lbl = labels.get(i).map_or(fallback, String::as_str);
        out.push((lbl.to_string(), p));
    }
}

fn neural_gauge_bars_low(m: &NeuralNetModel, q: [f32; 2], out: &mut Vec<(String, f32)>) {
    match m.variant {
        0 => {
            let d = ((q[0] + 2.0) * 0.9).clamp(0.0, 3.9) as usize;
            for (i, p) in m.cnn_classify(d).into_iter().enumerate() {
                push_idx_bar(out, "Digit ", i, p);
            }
        }
        1 => {
            let r = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
            push_labeled_bars(
                out,
                &m.labels,
                m.attention_row(r).into_iter().take(4),
                "tok",
            );
        }
        _ => {
            out.push(("Base P1".into(), m.lora_forward(q[0], q[1], false)[1]));
            out.push(("LoRA P1".into(), m.lora_forward(q[0], q[1], true)[1]));
        }
    }
}

fn neural_gauge_bars_high(m: &NeuralNetModel, q: [f32; 2], out: &mut Vec<(String, f32)>) {
    match m.variant {
        3 | 4 => out.push((
            "Cosine".into(),
            m.quant_dot_compare(q[0], q[1]).2.clamp(0.0, 1.0),
        )),
        5 => {
            let f = ((q[0] + 2.0) * 6.0).clamp(0.0, 23.9) as usize;
            push_labeled_bars(out, &m.labels, m.whisper_frame_probs(f), "ph");
        }
        6 => {
            for (l, &w) in m.labels.iter().zip(&m.w_a).take(4) {
                out.push((l.clone(), w.clamp(0.0, 1.0)));
            }
        }
        _ => {
            let idx = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
            let (best, sim) = m.embed_cosine(idx);
            let lbl = m.labels.get(best).map_or("nn", String::as_str);
            out.push((lbl.to_string(), sim.clamp(0.0, 1.0)));
            out.push(("Norm".into(), m.metric.clamp(0.0, 1.0)));
        }
    }
}

fn neural_gauge_bars(m: &NeuralNetModel, q: [f32; 2], out: &mut Vec<(String, f32)>) {
    if m.variant <= 2 {
        neural_gauge_bars_low(m, q, out);
    } else {
        neural_gauge_bars_high(m, q, out);
    }
}

fn bayesian_arm_bars(m: &crate::models::BayesianModel, out: &mut Vec<(String, f32)>) {
    for (i, p) in m.points.iter().take(4).enumerate() {
        let v = if m.variant == 2 {
            p[0] / (p[0] + p[1]).max(1.0)
        } else {
            p[0].abs() / 10.0
        };
        push_idx_bar(out, "Arm ", i, v);
    }
}

fn bayesian_gauge_bars(
    m: &crate::models::BayesianModel,
    q: [f32; 2],
    out: &mut Vec<(String, f32)>,
) {
    match m.variant {
        0 => {
            for (i, p) in m.nb_posterior(q[0], q[1]).1.into_iter().enumerate() {
                push_idx_bar(out, "C", i, p);
            }
        }
        1 => {
            let (mu, sd) = m.gp_predict(q[0]);
            out.push(("mu/10".into(), (mu / 10.0).clamp(0.0, 1.0)));
            out.push(("sigma/2".into(), (sd / 2.0).clamp(0.0, 1.0)));
        }
        _ => bayesian_arm_bars(m, out),
    }
}

const CONTRACT_RULES: [(&str, usize, f32, f32, &str); 4] = [
    (
        "x1",
        0,
        -20.0,
        20.0,
        "FALSIFIED: x1 out of domain [-20, 20]",
    ),
    (
        "x2",
        1,
        -20.0,
        20.0,
        "FALSIFIED: x2 out of domain [-20, 20]",
    ),
    (
        "threshold",
        2,
        0.05,
        0.95,
        "FALSIFIED: threshold must lie in [0.05, 0.95]",
    ),
    (
        "param",
        3,
        0.05,
        10.0,
        "FALSIFIED: param must lie in [0.05, 10.0]",
    ),
];

fn apply_contract_kv(k: &str, num: f32, vals: &mut [f32; 4]) -> Result<(), String> {
    for &(key, idx, lo, hi, err_msg) in &CONTRACT_RULES {
        if k == key {
            if (lo..=hi).contains(&num) {
                vals[idx] = num;
                return Ok(());
            }
            return Err(err_msg.into());
        }
    }
    Err("FALSIFIED: unknown contract parameter key".into())
}

fn flatten_arrays<const N: usize>(rows: &[[f32; N]]) -> Vec<f32> {
    let mut out = Vec::with_capacity(rows.len() * N);
    for r in rows {
        out.extend_from_slice(r);
    }
    out
}

fn push_ols_tensors(out: &mut Vec<RawTensor>, m: &crate::models::OlsModel) {
    push_f32_tensor(out, "weights", shape_1d(2), vec![m.w, m.b]);
    push_f32_tensor(
        out,
        "bootstrap",
        shape_2d(m.bootstrap.len(), 2),
        flatten_arrays(&m.bootstrap),
    );
    push_f32_tensor(
        out,
        "points",
        shape_2d(m.points.len(), 2),
        flatten_arrays(&m.points),
    );
}

fn push_kmeans_tensors(out: &mut Vec<RawTensor>, m: &crate::models::KMeansModel) {
    push_f32_tensor(
        out,
        "centroids",
        shape_2d(m.centroids.len(), 2),
        flatten_arrays(&m.centroids),
    );
    let mut pts = Vec::with_capacity(m.points.len() * 2);
    for p in &m.points {
        pts.extend_from_slice(&[p.x, p.y]);
    }
    push_f32_tensor(out, "points", shape_2d(m.points.len(), 2), pts);
}

fn push_mlp_tensors(out: &mut Vec<RawTensor>, m: &crate::models::MlpModel) {
    push_f32_tensor(out, "w1", shape_2d(8, 2), m.w1.to_vec());
    push_f32_tensor(out, "b1", shape_1d(8), m.b1.to_vec());
    push_f32_tensor(out, "w2", shape_2d(2, 8), m.w2.to_vec());
    push_f32_tensor(out, "b2", shape_1d(2), m.b2.to_vec());
    let hist: Vec<f32> = m.history.iter().map(|h| h[0]).collect();
    push_f32_tensor(out, "loss_history", shape_1d(hist.len()), hist);
}

fn push_cluster_tensors(out: &mut Vec<RawTensor>, m: &crate::models::ClusterManifoldModel) {
    push_f32_tensor(
        out,
        "prototypes",
        shape_2d(m.protos.len(), 5),
        flatten_arrays(&m.protos),
    );
    let mut pts = Vec::with_capacity(m.points.len() * 2);
    for p in &m.points {
        pts.extend_from_slice(&[p[0], p[1]]);
    }
    push_f32_tensor(out, "points", shape_2d(m.points.len(), 2), pts);
}

fn push_nlp_tensors(out: &mut Vec<RawTensor>, m: &crate::models::NlpSparseModel) {
    push_f32_tensor(out, "weights", shape_1d(m.weights.len()), m.weights.clone());
    if !m.matrix.is_empty() {
        push_f32_tensor(out, "matrix", shape_1d(m.matrix.len()), m.matrix.clone());
    }
}

fn neural_graph_layers_low(m: &NeuralNetModel) -> Vec<LayerNode> {
    match m.variant {
        0 => vec![
            layer(
                "conv2d",
                shape_2d(8, 8),
                "Conv3x3+ReLU",
                shape_1d(12),
                27,
                108,
            ),
            layer(
                "fc_head",
                shape_1d(12),
                "Linear+Softmax",
                shape_1d(4),
                48,
                48,
            ),
        ],
        1 => vec![
            layer(
                "qk_dot",
                shape_2d(8, 4),
                "ScaledDotAttn",
                shape_2d(8, 8),
                64,
                256,
            ),
            layer(
                "causal_sm",
                shape_2d(8, 8),
                "CausalSoftmax",
                shape_2d(8, 8),
                0,
                64,
            ),
        ],
        _ => vec![
            layer("base_mlp", shape_1d(2), "FrozenMLP", shape_1d(6), 32, 24),
            layer("lora_delta", shape_1d(6), "LowRankAdd", shape_1d(2), 13, 12),
        ],
    }
}

fn neural_graph_layers_high(m: &NeuralNetModel) -> Vec<LayerNode> {
    match m.variant {
        3 | 4 => {
            let op = if m.variant == 3 {
                "DequantQ4K+Dot"
            } else {
                "DequantQ8+Dot"
            };
            vec![layer("quant_gemv", shape_1d(64), op, shape_1d(1), 64, 64)]
        }
        5 => vec![
            layer(
                "mel_proj",
                shape_1d(16),
                "LogMelLinear",
                shape_1d(4),
                64,
                64,
            ),
            layer("phoneme", shape_1d(4), "Softmax", shape_1d(4), 0, 4),
        ],
        6 => vec![layer(
            "bpe_merge",
            shape_1d(8),
            "BytePairMerge",
            shape_1d(8),
            m.w_a.len(),
            m.w_a.len(),
        )],
        _ => vec![layer(
            "cos_sim",
            shape_1d(16),
            "L2NormDot",
            shape_1d(8),
            128,
            128,
        )],
    }
}

fn neural_graph_layers(m: &NeuralNetModel) -> Vec<LayerNode> {
    if m.variant <= 2 {
        neural_graph_layers_low(m)
    } else {
        neural_graph_layers_high(m)
    }
}

fn cluster_graph_layer(m: &crate::models::ClusterManifoldModel) -> LayerNode {
    const OPS: [&str; 8] = [
        "NearestProto",
        "EpsRadius",
        "EpsRadius",
        "NearestProto",
        "GaussMix",
        "NearestProto",
        "OrthoProj",
        "OrthoProj",
    ];
    let k = m.protos.len().max(1);
    let op = OPS
        .get(m.variant as usize)
        .copied()
        .unwrap_or("NearestProto");
    layer("manifold", shape_1d(2), op, shape_1d(k), k * 5, k * 4)
}

fn timeseries_graph_layer(m: &crate::models::TimeSeriesModel) -> LayerNode {
    const OPS: [&str; 5] = [
        "AR2Forecast",
        "HoltWintersETS",
        "KalmanGain",
        "RadixDFT",
        "BrownSynth",
    ];
    let n = m.series.len();
    let op = OPS
        .get(m.variant as usize)
        .copied()
        .unwrap_or("WaveletSmooth");
    layer("signal_op", shape_1d(n), op, shape_1d(n), 6, n * 3)
}

fn bayesian_graph_layer(m: &crate::models::BayesianModel) -> LayerNode {
    const OPS: [&str; 5] = [
        "LogGaussianNB",
        "RbfCholeskyGP",
        "BetaThompson",
        "UCB1Bound",
        "ViterbiDP",
    ];
    let op = OPS
        .get(m.variant as usize)
        .copied()
        .unwrap_or("MetropolisRW");
    layer(
        "posterior",
        shape_1d(2),
        op,
        shape_1d(m.points.len().min(8)),
        m.params.len(),
        m.params.len().max(8),
    )
}

fn tree_graph_layers(m: &crate::models::TreeEnsembleModel) -> Vec<LayerNode> {
    let nodes: usize = m.trees.iter().map(|t| t.nodes.len()).sum();
    vec![
        layer(
            "forest_traverse",
            shape_1d(2),
            "TreeWalk",
            shape_1d(m.trees.len()),
            nodes * 4,
            m.trees.len() * 4,
        ),
        layer(
            "aggregate",
            shape_1d(m.trees.len()),
            "WeightedSum",
            shape_1d(1),
            m.trees.len(),
            m.trees.len(),
        ),
    ]
}

fn timeseries_gauge_bars(
    m: &crate::models::TimeSeriesModel,
    q: [f32; 2],
    out: &mut Vec<(String, f32)>,
) {
    let idx = ((q[0] / 10.0).clamp(0.0, 0.999) * m.series.len().max(1) as f32) as usize;
    let v0 = m.series.get(idx).copied().unwrap_or(0.0);
    let v1 = m.secondary.get(idx).copied().unwrap_or(0.0);
    let scale = m
        .series
        .iter()
        .chain(&m.secondary)
        .fold(1.0f32, |acc, &v| acc.max(v.abs()));
    out.push(("Obs".into(), (v0.abs() / scale).clamp(0.0, 1.0)));
    out.push(("Est".into(), (v1.abs() / scale).clamp(0.0, 1.0)));
}

fn nlp_gauge_bars(m: &crate::models::NlpSparseModel, out: &mut Vec<(String, f32)>) {
    let mx = m.weights.iter().fold(0.5f32, |acc, &v| acc.max(v.abs()));
    for (l, &w) in m.labels.iter().zip(&m.weights).take(4) {
        out.push((l.clone(), (w.abs() / mx).clamp(0.0, 1.0)));
    }
}

fn tree_gauge_bars(
    m: &crate::models::TreeEnsembleModel,
    q: [f32; 2],
    threshold: f32,
    out: &mut Vec<(String, f32)>,
) {
    let (p, _, _) = m.predict_full(q[0], q[1]);
    if m.is_1d() {
        out.push(("R2".into(), m.metric.clamp(0.0, 1.0)));
        out.push(("y_hat/20".into(), (p / 20.0).clamp(0.0, 1.0)));
    } else {
        out.push(("Score".into(), p.clamp(0.0, 1.0)));
        out.push(("Threshold".into(), threshold.clamp(0.0, 1.0)));
    }
}

fn linear1d_graph_layer(m: &crate::models::Linear1DModel) -> LayerNode {
    let op = if m.variant == 3 {
        "ExpLink"
    } else {
        "Linear1D"
    };
    layer("estimator", shape_1d(1), op, shape_1d(1), 2, 1)
}

fn linear2d_graph_layer(m: &crate::models::Linear2DModel) -> LayerNode {
    let k = m.classes.len().max(1);
    let op = if m.variant == 0 {
        "MatMul+Sigmoid"
    } else {
        "MatMul+Softmax"
    };
    layer("linear_head", shape_1d(2), op, shape_1d(k), k * 3, k * 2)
}

fn linear2d_gauge_bars(
    m: &crate::models::Linear2DModel,
    q: [f32; 2],
    out: &mut Vec<(String, f32)>,
) {
    for (i, p) in m.predict_probs(q[0], q[1]).into_iter().enumerate() {
        push_idx_bar(out, "C", i, p);
    }
}

fn cluster_gauge_bars(
    m: &crate::models::ClusterManifoldModel,
    q: [f32; 2],
    out: &mut Vec<(String, f32)>,
) {
    let (c, a, _) = m.query_cluster(q[0], q[1]);
    out.push(("Metric".into(), m.scalar.abs().clamp(0.0, 1.0)));
    out.push((
        if c < 0 { "Noise" } else { "Proximity" }.into(),
        (1.0 / (1.0 + a.abs() * 0.4)).clamp(0.0, 1.0),
    ));
}

fn kmeans_gauge_bars(m: &crate::models::KMeansModel, q: [f32; 2], out: &mut Vec<(String, f32)>) {
    for (i, &[cx, cy]) in m.centroids.iter().enumerate() {
        let d = ((q[0] - cx).powi(2) + (q[1] - cy).powi(2)).sqrt();
        push_idx_bar(out, "C", i, 1.0 / (1.0 + d * 0.4));
    }
}

impl AprModel {
    fn raw_tensors_group_a(&self, out: &mut Vec<RawTensor>) {
        match self {
            Self::Ols(m) => push_ols_tensors(out, m),
            Self::KMeans(m) => push_kmeans_tensors(out, m),
            Self::Mlp(m) => push_mlp_tensors(out, m),
            Self::Linear1D(m) => {
                push_f32_tensor(out, "coef", shape_1d(4), vec![m.w, m.b, m.aux1, m.aux2]);
                let pts: Vec<f32> = m.points.iter().map(|p| p[1]).collect();
                push_f32_tensor(out, "targets", shape_1d(pts.len()), pts);
            }
            _ => {}
        }
    }

    fn raw_tensors_group_b(&self, out: &mut Vec<RawTensor>) {
        match self {
            Self::Linear2D(m) => push_f32_tensor(
                out,
                "class_weights",
                shape_2d(m.classes.len(), 3),
                flatten_arrays(&m.classes),
            ),
            Self::Tree(m) => push_tree_tensors(out, m),
            Self::Cluster(m) => push_cluster_tensors(out, m),
            Self::Neural(m) => push_neural_tensors(out, m),
            _ => {}
        }
    }

    fn raw_tensors_group_c(&self, out: &mut Vec<RawTensor>) {
        match self {
            Self::TimeSeries(m) => {
                push_f32_tensor(out, "params", shape_1d(6), m.params.to_vec());
                push_f32_tensor(out, "series", shape_1d(m.series.len()), m.series.clone());
                push_f32_tensor(
                    out,
                    "forecast",
                    shape_1d(m.secondary.len()),
                    m.secondary.clone(),
                );
            }
            Self::Bayesian(m) => {
                push_f32_tensor(out, "params", shape_1d(m.params.len()), m.params.clone());
                push_f32_tensor(
                    out,
                    "samples",
                    shape_2d(m.points.len(), 3),
                    flatten_arrays(&m.points),
                );
            }
            Self::Nlp(m) => push_nlp_tensors(out, m),
            _ => {}
        }
    }

    #[inline(never)]
    fn raw_tensors(&self) -> Vec<RawTensor> {
        let mut out = Vec::new();
        self.raw_tensors_group_a(&mut out);
        self.raw_tensors_group_b(&mut out);
        self.raw_tensors_group_c(&mut out);
        out
    }

    /// Inspect all decoded tensors and buffers inside this `.apr` artifact.
    #[inline(never)]
    pub fn tensor_inventory(&self) -> Vec<TensorMeta> {
        let raw = self.raw_tensors();
        let mut out = Vec::with_capacity(raw.len());
        for (name, shape, dtype, bytes, vals) in raw {
            out.push(tensor_stats(name, shape, dtype, bytes, &vals));
        }
        out
    }

    /// Return raw `f32` values for the `idx`-th tensor in `tensor_inventory()`.
    #[inline(never)]
    pub fn tensor_values(&self, idx: usize) -> Vec<f32> {
        let mut raw = self.raw_tensors();
        if idx < raw.len() {
            raw.swap_remove(idx).4
        } else {
            raw.swap_remove(0).4
        }
    }

    fn graph_layers_group_a(&self, out: &mut Vec<LayerNode>) {
        match self {
            Self::Ols(m) => {
                out.push(layer("linear", shape_1d(1), "Affine", shape_1d(1), 2, 1));
                out.push(layer(
                    "bootstrap_ci",
                    shape_1d(1),
                    "Quantile95",
                    shape_1d(2),
                    m.bootstrap.len() * 2,
                    m.bootstrap.len(),
                ));
            }
            Self::KMeans(m) => {
                let k = m.centroids.len();
                out.push(layer(
                    "l2_dist",
                    shape_1d(2),
                    "SqDist",
                    shape_1d(k),
                    k * 2,
                    k * 2,
                ));
                out.push(layer("assign", shape_1d(k), "ArgMin", shape_1d(1), 0, k));
            }
            Self::Mlp(_) => {
                out.push(layer(
                    "fc1",
                    shape_1d(2),
                    "Linear+Tanh",
                    shape_1d(8),
                    24,
                    16,
                ));
                out.push(layer(
                    "fc2",
                    shape_1d(8),
                    "Linear+Softmax",
                    shape_1d(2),
                    18,
                    16,
                ));
            }
            Self::Linear1D(m) => out.push(linear1d_graph_layer(m)),
            _ => {}
        }
    }

    fn graph_layers_group_b(&self, out: &mut Vec<LayerNode>) {
        match self {
            Self::Linear2D(m) => out.push(linear2d_graph_layer(m)),
            Self::Tree(m) => out.extend(tree_graph_layers(m)),
            Self::Cluster(m) => out.push(cluster_graph_layer(m)),
            Self::Neural(m) => out.extend(neural_graph_layers(m)),
            _ => {}
        }
    }

    fn graph_layers_group_c(&self, out: &mut Vec<LayerNode>) {
        match self {
            Self::TimeSeries(m) => out.push(timeseries_graph_layer(m)),
            Self::Bayesian(m) => out.push(bayesian_graph_layer(m)),
            Self::Nlp(m) => out.push(layer(
                "sparse_score",
                shape_1d(m.labels.len()),
                "SparseRank",
                shape_1d(m.labels.len()),
                m.weights.len() + m.matrix.len(),
                m.weights.len(),
            )),
            _ => {}
        }
    }

    /// Return the directed inference graph (layers, shapes, parameter counts, MACs).
    #[inline(never)]
    pub fn graph_layers(&self) -> Vec<LayerNode> {
        let mut out = Vec::new();
        self.graph_layers_group_a(&mut out);
        self.graph_layers_group_b(&mut out);
        self.graph_layers_group_c(&mut out);
        out
    }

    fn gauge_bars_group_a(&self, q: [f32; 2], threshold: f32, out: &mut Vec<(String, f32)>) {
        match self {
            Self::Ols(m) => {
                out.push(("R2".into(), m.r2.clamp(0.0, 1.0)));
                out.push(("y_hat/20".into(), (m.predict(q[0]) / 20.0).clamp(0.0, 1.0)));
            }
            Self::Linear1D(m) => {
                out.push(("R2".into(), m.r2.clamp(0.0, 1.0)));
                out.push(("y_hat/20".into(), (m.predict(q[0]) / 20.0).clamp(0.0, 1.0)));
            }
            Self::Mlp(m) => {
                let p = m.forward(q[0], q[1]);
                out.push(("Class 0".into(), p[0]));
                out.push(("Class 1".into(), p[1]));
                out.push(("Threshold".into(), threshold.clamp(0.0, 1.0)));
            }
            Self::Tree(m) => tree_gauge_bars(m, q, threshold, out),
            _ => {}
        }
    }

    fn gauge_bars_group_b(&self, q: [f32; 2], out: &mut Vec<(String, f32)>) {
        match self {
            Self::Linear2D(m) => linear2d_gauge_bars(m, q, out),
            Self::KMeans(m) => kmeans_gauge_bars(m, q, out),
            Self::Cluster(m) => cluster_gauge_bars(m, q, out),
            Self::Neural(m) => neural_gauge_bars(m, q, out),
            _ => {}
        }
    }

    fn gauge_bars_group_c(&self, q: [f32; 2], out: &mut Vec<(String, f32)>) {
        match self {
            Self::TimeSeries(m) => timeseries_gauge_bars(m, q, out),
            Self::Bayesian(m) => bayesian_gauge_bars(m, q, out),
            Self::Nlp(m) => nlp_gauge_bars(m, out),
            _ => {}
        }
    }

    /// Compute labeled `[0, 1]` gauge bars for `[data-apr-bars]` modulated by `param` (temperature/scale).
    #[inline(never)]
    pub fn gauge_bars(
        &self,
        query: Option<[f32; 2]>,
        threshold: f32,
        param: f32,
    ) -> Vec<(String, f32)> {
        let q = query.unwrap_or([0.0, 0.0]);
        let mut out = Vec::new();
        self.gauge_bars_group_a(q, threshold, &mut out);
        self.gauge_bars_group_b(q, &mut out);
        self.gauge_bars_group_c(q, &mut out);
        let scale = param.clamp(0.05, 10.0);
        for (lbl, v) in &mut out {
            if lbl != "Threshold" {
                *v = (0.5 + (*v - 0.5) / scale).clamp(0.0, 1.0);
            }
        }
        out.push(("Scale".into(), (scale / 10.0).clamp(0.0, 1.0)));
        out
    }

    /// Format live inference metric with `param` scale suffix when `param != 1.0`.
    #[inline(never)]
    pub fn format_metric_with_param(&self, query: Option<[f32; 2]>, param: f32) -> String {
        let mut s = self.format_metric(query);
        let scale = param.clamp(0.05, 10.0);
        if (scale - 1.0).abs() > 1e-3 {
            s.push_str(" | scale=");
            push_fp(&mut s, scale, 2);
        }
        s
    }

    /// Format default editable contract spec for `.apr-editor` `textarea[data-apr-spec]`.
    #[inline(never)]
    pub fn default_spec(query: [f32; 2], threshold: f32, param: f32) -> String {
        let mut s = String::new();
        push_kv_line(&mut s, "x1", query[0], 2);
        push_kv_line(&mut s, "x2", query[1], 2);
        push_kv_line(&mut s, "threshold", threshold, 2);
        push_kv_line(&mut s, "param", param, 2);
        s
    }

    /// Parse & validate `.apr-editor` contract spec, returning strictly-ASCII `OK:` or `FALSIFIED:`.
    #[inline(never)]
    pub fn eval_contract(&self, spec: &str) -> Result<([f32; 4], String), String> {
        let mut vals = [0.0f32, 0.0, 0.5, 1.0];
        let mut saw_any = false;
        for raw in spec.lines() {
            let line = raw.trim();
            if line.is_empty() || line.starts_with('#') {
                continue;
            }
            let Some((k, v)) = line.split_once('=') else {
                return Err("FALSIFIED: expected key=value syntax".into());
            };
            let Some(num) = parse_f32(v) else {
                return Err("FALSIFIED: non-numeric parameter value".into());
            };
            saw_any = true;
            apply_contract_kv(k.trim(), num, &mut vals)?;
        }
        if !saw_any {
            return Err("FALSIFIED: empty contract specification".into());
        }
        Ok((vals, format_ok_status(vals)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::MODEL_CATALOG;
    use crate::train;

    fn assert_model_inspectable(spec: crate::format::ModelSpec, bytes: &[u8]) {
        let model = AprModel::from_bytes_spec(bytes, None, Some(spec)).expect("decode");
        let inv = model.tensor_inventory();
        let graph = model.graph_layers();
        assert!(!inv.is_empty(), "empty tensors for {}", spec.slug);
        assert!(!graph.is_empty(), "empty graph for {}", spec.slug);
        for (idx, t) in inv.iter().enumerate() {
            assert!(t.min.is_finite() && t.max.is_finite() && t.std >= 0.0);
            let vals = model.tensor_values(idx);
            let (bins, mn, mx) = histogram_24(&vals);
            assert!(mn <= mx);
            assert_eq!(bins.iter().sum::<u32>() as usize, vals.len());
        }
        let bars = model.gauge_bars(Some([1.2, 2.3]), 0.5, 1.0);
        assert!(!bars.is_empty(), "empty bars for {}", spec.slug);
        for (_, v) in bars {
            assert!((0.0..=1.0).contains(&v));
        }
    }

    #[test]
    fn inspector_covers_all_55_models_non_empty() {
        let blobs = train::generate_all_blobs();
        for (spec, (_, bytes)) in MODEL_CATALOG.iter().zip(&blobs) {
            assert_model_inspectable(*spec, bytes);
        }
        let empty = tensor_stats("empty", shape_1d(0), "F32", 0, &[]);
        assert_eq!(empty.zero_pct, 100.0);
        let (ebins, emn, emx) = histogram_24(&[]);
        assert_eq!(ebins, [0; 24]);
        assert!((emn - 0.0).abs() < 1e-6 && (emx - 1.0).abs() < 1e-6);

        for v in [3u8, 4u8] {
            let qm = train::build_neural_net(v);
            let (errs, cos, mae, max_e) = quant_errors(&qm);
            assert_eq!(errs.len(), 64);
            assert!(cos >= 0.995, "variant {v} cos={cos}");
            assert!(mae >= 0.0 && max_e >= mae);
        }
        let bpe = AprModel::Neural(train::build_neural_net(6));
        assert!(!bpe.tensor_values(99).is_empty());
    }

    #[test]
    fn contract_parser_validates_ok_and_falsified_paths() {
        let ols = AprModel::Ols(train::build_ols_model());
        let def = AprModel::default_spec([2.5, -4.0], 0.5, 1.0);
        let (vals, msg) = ols.eval_contract(&def).expect("valid spec");
        assert!(msg.starts_with("OK:"));
        assert!((vals[0] - 2.5).abs() < 1e-4);
        assert!((vals[1] + 4.0).abs() < 1e-4);
        assert!(ols.eval_contract("# comment\nx1=+1.0\n").is_ok());

        for bad in [
            "",
            "badline",
            "x1=",
            "x1=abc",
            "x1=NaN",
            "x1=99.0",
            "x2=-99.0",
            "threshold=0.01",
            "param=50.0",
            "unknown=1.0",
        ] {
            let err = ols.eval_contract(bad).expect_err(bad);
            assert!(err.starts_with("FALSIFIED:"), "{bad} -> {err}");
        }
    }

    #[test]
    fn param_modulates_gauge_bars_and_metric_telemetry() {
        let ols = AprModel::Ols(train::build_ols_model());
        let b_low = ols.gauge_bars(Some([2.0, 5.0]), 0.5, 0.25);
        let b_mid = ols.gauge_bars(Some([2.0, 5.0]), 0.5, 1.0);
        let b_hi = ols.gauge_bars(Some([2.0, 5.0]), 0.5, 4.0);
        assert_ne!(b_low, b_mid);
        assert_ne!(b_mid, b_hi);
        let m_unit = ols.format_metric_with_param(Some([2.0, 5.0]), 1.0);
        let m_scaled = ols.format_metric_with_param(Some([2.0, 5.0]), 2.5);
        assert!(!m_unit.contains("scale="));
        assert!(m_scaled.contains("scale=2.50"));
    }
}

#[cfg(test)]
mod contract_threshold_edge_pins {
    use super::*;
    use crate::train;

    const THRESHOLD_FALSIFIED: &str = "FALSIFIED: threshold must lie in [0.05, 0.95]";

    fn threshold_spec(value: &str) -> String {
        format!("threshold={value}\n")
    }

    #[test]
    fn threshold_bounds_are_0_05_and_0_95_inclusive() {
        let ols = AprModel::Ols(train::build_ols_model());
        let below_low = ols.eval_contract(&threshold_spec("0.0475"));
        assert_eq!(
            below_low.expect_err("0.0475 is below 0.05"),
            THRESHOLD_FALSIFIED
        );
        let inside_low = ols
            .eval_contract(&threshold_spec("0.0525"))
            .expect("0.0525 is inside");
        assert!((inside_low.0[2] - 0.0525).abs() < 1e-6);
        assert!(ols.eval_contract(&threshold_spec("0.05")).is_ok());
        assert!(ols.eval_contract(&threshold_spec("0.95")).is_ok());
        let above_high = ols.eval_contract(&threshold_spec("0.9525"));
        assert_eq!(
            above_high.expect_err("0.9525 is above 0.95"),
            THRESHOLD_FALSIFIED
        );
    }
}

#[cfg(test)]
mod contract_param_and_domain_bounds_pinned {
    use super::*;
    use crate::train;

    const PARAM_FALSIFIED: &str = "FALSIFIED: param must lie in [0.05, 10.0]";
    const X1_FALSIFIED: &str = "FALSIFIED: x1 out of domain [-20, 20]";
    const X2_FALSIFIED: &str = "FALSIFIED: x2 out of domain [-20, 20]";

    fn one_line(key: &str, value: &str) -> String {
        format!("{key}={value}\n")
    }

    #[test]
    fn contract_param_and_domain_bounds_pinned() {
        let ols = AprModel::Ols(train::build_ols_model());
        let below_low = ols.eval_contract(&one_line("param", "0.0475"));
        assert_eq!(
            below_low.expect_err("0.0475 is below 0.05"),
            PARAM_FALSIFIED
        );
        let at_low = ols
            .eval_contract(&one_line("param", "0.05"))
            .expect("0.05 is inside");
        assert_eq!(at_low.0[3], 0.05_f32);
        let inside_low = ols
            .eval_contract(&one_line("param", "0.0525"))
            .expect("0.0525 is inside");
        assert!((inside_low.0[3] - 0.0525).abs() < 1e-6);
        let at_high = ols
            .eval_contract(&one_line("param", "10.0"))
            .expect("10.0 is inside");
        assert_eq!(at_high.0[3], 10.0);
        let above_high = ols.eval_contract(&one_line("param", "10.2"));
        assert_eq!(above_high.expect_err("10.2 is above 10.0"), PARAM_FALSIFIED);
        let inside_high = ols
            .eval_contract(&one_line("param", "9.8"))
            .expect("9.8 is inside");
        assert!((inside_high.0[3] - 9.8).abs() < 1e-5);

        let x1_edge = ols
            .eval_contract(&one_line("x1", "20.0"))
            .expect("20.0 is inside");
        assert_eq!(x1_edge.0[0], 20.0);
        let x1_neg_edge = ols
            .eval_contract(&one_line("x1", "-20.0"))
            .expect("-20.0 is inside");
        assert_eq!(x1_neg_edge.0[0], -20.0);
        let x1_over = ols.eval_contract(&one_line("x1", "21.0"));
        assert_eq!(x1_over.expect_err("21.0 is outside"), X1_FALSIFIED);
        let x1_under = ols.eval_contract(&one_line("x1", "-21.0"));
        assert_eq!(x1_under.expect_err("-21.0 is outside"), X1_FALSIFIED);
        let x2_inside = ols
            .eval_contract(&one_line("x2", "19.0"))
            .expect("19.0 is inside");
        assert_eq!(x2_inside.0[1], 19.0);
        let x2_edge = ols
            .eval_contract(&one_line("x2", "20.0"))
            .expect("20.0 is inside");
        assert_eq!(x2_edge.0[1], 20.0);
        let x2_over = ols.eval_contract(&one_line("x2", "21.0"));
        assert_eq!(x2_over.expect_err("21.0 is outside"), X2_FALSIFIED);
        let x2_neg_edge = ols
            .eval_contract(&one_line("x2", "-20.0"))
            .expect("-20.0 is inside");
        assert_eq!(x2_neg_edge.0[1], -20.0);
        let x2_under = ols.eval_contract(&one_line("x2", "-21.0"));
        assert_eq!(x2_under.expect_err("-21.0 is outside"), X2_FALSIFIED);
    }
}

#[cfg(test)]
mod metric_scale_suffix_tolerance_straddle {
    use super::*;
    use crate::train;

    fn metric_at(param: f32) -> String {
        let ols = AprModel::Ols(train::build_ols_model());
        ols.format_metric_with_param(Some([2.0, 5.0]), param)
    }

    #[test]
    fn scale_suffix_tolerance_is_0_001_on_both_sides_of_1_0() {
        assert!(!metric_at(1.000_95).contains("scale="));
        assert!(!metric_at(1.000_975).contains("scale="));
        assert!(metric_at(1.001_025).contains("scale=1.00"));
        assert!(metric_at(1.001_05).contains("scale=1.00"));
        assert!(!metric_at(0.999_05).contains("scale="));
        assert!(metric_at(0.998_95).contains("scale="));
    }
}
