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

/// Lightweight ASCII decimal `f32` parser (avoids `core::num::dec2flt` ~35 KB WASM tables).
#[inline(never)]
pub(crate) fn parse_f32(raw: &str) -> Option<f32> {
    let s = raw.trim().as_bytes();
    if s.is_empty() {
        return None;
    }
    let (neg, mut i) = match s[0] {
        b'-' => (true, 1usize),
        b'+' => (false, 1usize),
        _ => (false, 0usize),
    };
    let mut val = 0.0f64;
    let mut digits = 0u32;
    while i < s.len() && s[i].is_ascii_digit() {
        val = val * 10.0 + f64::from(s[i] - b'0');
        digits += 1;
        i += 1;
    }
    if i < s.len() && s[i] == b'.' {
        i += 1;
        let mut scale = 0.1f64;
        while i < s.len() && s[i].is_ascii_digit() {
            val += f64::from(s[i] - b'0') * scale;
            scale *= 0.1;
            digits += 1;
            i += 1;
        }
    }
    if digits == 0 || i != s.len() {
        return None;
    }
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

fn neural_gauge_bars(m: &NeuralNetModel, q: [f32; 2], out: &mut Vec<(String, f32)>) {
    match m.variant {
        0 => {
            let d = ((q[0] + 2.0) * 0.9).clamp(0.0, 3.9) as usize;
            for (i, p) in m.cnn_classify(d).into_iter().enumerate() {
                push_idx_bar(out, "Digit ", i, p);
            }
        }
        1 => {
            let r = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
            for (i, p) in m.attention_row(r).into_iter().take(4).enumerate() {
                let lbl = m.labels.get(i).map_or("tok", String::as_str);
                out.push((lbl.to_string(), p));
            }
        }
        2 => {
            out.push(("Base P1".into(), m.lora_forward(q[0], q[1], false)[1]));
            out.push(("LoRA P1".into(), m.lora_forward(q[0], q[1], true)[1]));
        }
        3 | 4 => out.push((
            "Cosine".into(),
            m.quant_dot_compare(q[0], q[1]).2.clamp(0.0, 1.0),
        )),
        5 => {
            let f = ((q[0] + 2.0) * 6.0).clamp(0.0, 23.9) as usize;
            for (i, p) in m.whisper_frame_probs(f).into_iter().enumerate() {
                let lbl = m.labels.get(i).map_or("ph", String::as_str);
                out.push((lbl.to_string(), p));
            }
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
        _ => {
            for (i, p) in m.points.iter().take(4).enumerate() {
                let v = if m.variant == 2 {
                    p[0] / (p[0] + p[1]).max(1.0)
                } else {
                    p[0].abs() / 10.0
                };
                push_idx_bar(out, "Arm ", i, v);
            }
        }
    }
}

fn apply_contract_kv(k: &str, num: f32, vals: &mut [f32; 4]) -> Result<(), String> {
    match k {
        "x1" if (-20.0..=20.0).contains(&num) => vals[0] = num,
        "x1" => return Err("FALSIFIED: x1 out of domain [-20, 20]".into()),
        "x2" if (-20.0..=20.0).contains(&num) => vals[1] = num,
        "x2" => return Err("FALSIFIED: x2 out of domain [-20, 20]".into()),
        "threshold" if (0.05..=0.95).contains(&num) => vals[2] = num,
        "threshold" => return Err("FALSIFIED: threshold must lie in [0.05, 0.95]".into()),
        "param" if (0.05..=10.0).contains(&num) => vals[3] = num,
        "param" => return Err("FALSIFIED: param must lie in [0.05, 10.0]".into()),
        _ => return Err("FALSIFIED: unknown contract parameter key".into()),
    }
    Ok(())
}

impl AprModel {
    #[inline(never)]
    fn raw_tensors(&self) -> Vec<RawTensor> {
        let mut out = Vec::new();
        match self {
            Self::Ols(m) => {
                push_f32_tensor(&mut out, "weights", shape_1d(2), vec![m.w, m.b]);
                let mut boot = Vec::with_capacity(m.bootstrap.len() * 2);
                for &[a, b] in &m.bootstrap {
                    boot.extend_from_slice(&[a, b]);
                }
                push_f32_tensor(&mut out, "bootstrap", shape_2d(m.bootstrap.len(), 2), boot);
                let mut pts = Vec::with_capacity(m.points.len() * 2);
                for &[x, y] in &m.points {
                    pts.extend_from_slice(&[x, y]);
                }
                push_f32_tensor(&mut out, "points", shape_2d(m.points.len(), 2), pts);
            }
            Self::KMeans(m) => {
                let mut cents = Vec::with_capacity(m.centroids.len() * 2);
                for c in &m.centroids {
                    cents.extend_from_slice(c);
                }
                push_f32_tensor(&mut out, "centroids", shape_2d(m.centroids.len(), 2), cents);
                let mut pts = Vec::with_capacity(m.points.len() * 2);
                for p in &m.points {
                    pts.extend_from_slice(&[p.x, p.y]);
                }
                push_f32_tensor(&mut out, "points", shape_2d(m.points.len(), 2), pts);
            }
            Self::Mlp(m) => {
                push_f32_tensor(&mut out, "w1", shape_2d(8, 2), m.w1.to_vec());
                push_f32_tensor(&mut out, "b1", shape_1d(8), m.b1.to_vec());
                push_f32_tensor(&mut out, "w2", shape_2d(2, 8), m.w2.to_vec());
                push_f32_tensor(&mut out, "b2", shape_1d(2), m.b2.to_vec());
                let mut hist = Vec::with_capacity(m.history.len());
                for h in &m.history {
                    hist.push(h[0]);
                }
                push_f32_tensor(&mut out, "loss_history", shape_1d(hist.len()), hist);
            }
            Self::Linear1D(m) => {
                push_f32_tensor(
                    &mut out,
                    "coef",
                    shape_1d(4),
                    vec![m.w, m.b, m.aux1, m.aux2],
                );
                let mut pts = Vec::with_capacity(m.points.len());
                for p in &m.points {
                    pts.push(p[1]);
                }
                push_f32_tensor(&mut out, "targets", shape_1d(pts.len()), pts);
            }
            Self::Linear2D(m) => {
                let mut w = Vec::with_capacity(m.classes.len() * 3);
                for c in &m.classes {
                    w.extend_from_slice(c);
                }
                push_f32_tensor(&mut out, "class_weights", shape_2d(m.classes.len(), 3), w);
            }
            Self::Tree(m) => push_tree_tensors(&mut out, m),
            Self::Cluster(m) => {
                let mut pr = Vec::with_capacity(m.protos.len() * 5);
                for row in &m.protos {
                    pr.extend_from_slice(row);
                }
                push_f32_tensor(&mut out, "prototypes", shape_2d(m.protos.len(), 5), pr);
                let mut pts = Vec::with_capacity(m.points.len() * 2);
                for p in &m.points {
                    pts.extend_from_slice(&[p[0], p[1]]);
                }
                push_f32_tensor(&mut out, "points", shape_2d(m.points.len(), 2), pts);
            }
            Self::Neural(m) => push_neural_tensors(&mut out, m),
            Self::TimeSeries(m) => {
                push_f32_tensor(&mut out, "params", shape_1d(6), m.params.to_vec());
                push_f32_tensor(
                    &mut out,
                    "series",
                    shape_1d(m.series.len()),
                    m.series.clone(),
                );
                push_f32_tensor(
                    &mut out,
                    "forecast",
                    shape_1d(m.secondary.len()),
                    m.secondary.clone(),
                );
            }
            Self::Bayesian(m) => {
                push_f32_tensor(
                    &mut out,
                    "params",
                    shape_1d(m.params.len()),
                    m.params.clone(),
                );
                let mut pts = Vec::with_capacity(m.points.len() * 3);
                for p in &m.points {
                    pts.extend_from_slice(p);
                }
                push_f32_tensor(&mut out, "samples", shape_2d(m.points.len(), 3), pts);
            }
            Self::Nlp(m) => {
                push_f32_tensor(
                    &mut out,
                    "weights",
                    shape_1d(m.weights.len()),
                    m.weights.clone(),
                );
                if !m.matrix.is_empty() {
                    push_f32_tensor(
                        &mut out,
                        "matrix",
                        shape_1d(m.matrix.len()),
                        m.matrix.clone(),
                    );
                }
            }
        }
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

    /// Return the directed inference graph (layers, shapes, parameter counts, MACs).
    #[inline(never)]
    pub fn graph_layers(&self) -> Vec<LayerNode> {
        match self {
            Self::Ols(m) => vec![
                layer("linear", shape_1d(1), "Affine", shape_1d(1), 2, 1),
                layer(
                    "bootstrap_ci",
                    shape_1d(1),
                    "Quantile95",
                    shape_1d(2),
                    m.bootstrap.len() * 2,
                    m.bootstrap.len(),
                ),
            ],
            Self::KMeans(m) => {
                let k = m.centroids.len();
                vec![
                    layer("l2_dist", shape_1d(2), "SqDist", shape_1d(k), k * 2, k * 2),
                    layer("assign", shape_1d(k), "ArgMin", shape_1d(1), 0, k),
                ]
            }
            Self::Mlp(_) => vec![
                layer("fc1", shape_1d(2), "Linear+Tanh", shape_1d(8), 24, 16),
                layer("fc2", shape_1d(8), "Linear+Softmax", shape_1d(2), 18, 16),
            ],
            Self::Linear1D(m) => {
                let op = if m.variant == 3 {
                    "ExpLink"
                } else {
                    "Linear1D"
                };
                vec![layer("estimator", shape_1d(1), op, shape_1d(1), 2, 1)]
            }
            Self::Linear2D(m) => {
                let k = m.classes.len().max(1);
                let op = if m.variant == 0 {
                    "MatMul+Sigmoid"
                } else {
                    "MatMul+Softmax"
                };
                vec![layer(
                    "linear_head",
                    shape_1d(2),
                    op,
                    shape_1d(k),
                    k * 3,
                    k * 2,
                )]
            }
            Self::Tree(m) => {
                let mut nodes = 0usize;
                for t in &m.trees {
                    nodes += t.nodes.len();
                }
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
            Self::Cluster(m) => {
                let k = m.protos.len().max(1);
                let op = match m.variant {
                    1 | 2 => "EpsRadius",
                    4 => "GaussMix",
                    6 | 7 => "OrthoProj",
                    _ => "NearestProto",
                };
                vec![layer(
                    "manifold",
                    shape_1d(2),
                    op,
                    shape_1d(k),
                    k * 5,
                    k * 4,
                )]
            }
            Self::Neural(m) => match m.variant {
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
                2 => vec![
                    layer("base_mlp", shape_1d(2), "FrozenMLP", shape_1d(6), 32, 24),
                    layer("lora_delta", shape_1d(6), "LowRankAdd", shape_1d(2), 13, 12),
                ],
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
            },
            Self::TimeSeries(m) => {
                let n = m.series.len();
                let op = match m.variant {
                    0 => "AR2Forecast",
                    1 => "HoltWintersETS",
                    2 => "KalmanGain",
                    3 => "RadixDFT",
                    4 => "BrownSynth",
                    _ => "WaveletSmooth",
                };
                vec![layer("signal_op", shape_1d(n), op, shape_1d(n), 6, n * 3)]
            }
            Self::Bayesian(m) => {
                let op = match m.variant {
                    0 => "LogGaussianNB",
                    1 => "RbfCholeskyGP",
                    2 => "BetaThompson",
                    3 => "UCB1Bound",
                    4 => "ViterbiDP",
                    _ => "MetropolisRW",
                };
                vec![layer(
                    "posterior",
                    shape_1d(2),
                    op,
                    shape_1d(m.points.len().min(8)),
                    m.params.len(),
                    m.params.len().max(8),
                )]
            }
            Self::Nlp(m) => vec![layer(
                "sparse_score",
                shape_1d(m.labels.len()),
                "SparseRank",
                shape_1d(m.labels.len()),
                m.weights.len() + m.matrix.len(),
                m.weights.len(),
            )],
        }
    }

    /// Compute labeled `[0, 1]` gauge bars for `[data-apr-bars]`.
    #[inline(never)]
    pub fn gauge_bars(&self, query: Option<[f32; 2]>, threshold: f32) -> Vec<(String, f32)> {
        let q = query.unwrap_or([0.0, 0.0]);
        let mut out = Vec::new();
        match self {
            Self::Ols(m) => {
                out.push(("R2".into(), m.r2.clamp(0.0, 1.0)));
                out.push(("y_hat/20".into(), (m.predict(q[0]) / 20.0).clamp(0.0, 1.0)));
            }
            Self::Linear1D(m) => {
                out.push(("R2".into(), m.r2.clamp(0.0, 1.0)));
                out.push(("y_hat/20".into(), (m.predict(q[0]) / 20.0).clamp(0.0, 1.0)));
            }
            Self::Linear2D(m) => {
                for (i, p) in m.predict_probs(q[0], q[1]).into_iter().enumerate() {
                    push_idx_bar(&mut out, "C", i, p);
                }
            }
            Self::Mlp(m) => {
                let p = m.forward(q[0], q[1]);
                out.push(("Class 0".into(), p[0]));
                out.push(("Class 1".into(), p[1]));
                out.push(("Threshold".into(), threshold.clamp(0.0, 1.0)));
            }
            Self::Tree(m) => {
                let (p, _, _) = m.predict_full(q[0], q[1]);
                if m.is_1d() {
                    out.push(("R2".into(), m.metric.clamp(0.0, 1.0)));
                    out.push(("y_hat/20".into(), (p / 20.0).clamp(0.0, 1.0)));
                } else {
                    out.push(("Score".into(), p.clamp(0.0, 1.0)));
                    out.push(("Threshold".into(), threshold.clamp(0.0, 1.0)));
                }
            }
            Self::KMeans(m) => {
                for (i, &[cx, cy]) in m.centroids.iter().enumerate() {
                    let d = ((q[0] - cx).powi(2) + (q[1] - cy).powi(2)).sqrt();
                    push_idx_bar(&mut out, "C", i, 1.0 / (1.0 + d * 0.4));
                }
            }
            Self::Cluster(m) => {
                let (c, a, _) = m.query_cluster(q[0], q[1]);
                out.push(("Metric".into(), m.scalar.abs().clamp(0.0, 1.0)));
                out.push((
                    if c < 0 { "Noise" } else { "Proximity" }.into(),
                    (1.0 / (1.0 + a.abs() * 0.4)).clamp(0.0, 1.0),
                ));
            }
            Self::Neural(m) => neural_gauge_bars(m, q, &mut out),
            Self::TimeSeries(m) => {
                let idx = ((q[0] / 10.0).clamp(0.0, 0.999) * m.series.len().max(1) as f32) as usize;
                let v0 = m.series.get(idx).copied().unwrap_or(0.0);
                let v1 = m.secondary.get(idx).copied().unwrap_or(0.0);
                let mut scale = 1.0f32;
                for &v in m.series.iter().chain(&m.secondary) {
                    scale = scale.max(v.abs());
                }
                out.push(("Obs".into(), (v0.abs() / scale).clamp(0.0, 1.0)));
                out.push(("Est".into(), (v1.abs() / scale).clamp(0.0, 1.0)));
            }
            Self::Bayesian(m) => bayesian_gauge_bars(m, q, &mut out),
            Self::Nlp(m) => {
                let mut mx = 0.5f32;
                for &v in &m.weights {
                    mx = mx.max(v.abs());
                }
                for (l, &w) in m.labels.iter().zip(&m.weights).take(4) {
                    out.push((l.clone(), (w.abs() / mx).clamp(0.0, 1.0)));
                }
            }
        }
        out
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

    #[test]
    fn inspector_covers_all_55_models_non_empty() {
        let blobs = train::generate_all_blobs();
        for (spec, (_, bytes)) in MODEL_CATALOG.iter().zip(&blobs) {
            let model = AprModel::from_bytes_spec(bytes, None, Some(*spec)).expect("decode");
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
            let bars = model.gauge_bars(Some([1.2, 2.3]), 0.5);
            assert!(!bars.is_empty(), "empty bars for {}", spec.slug);
            for (_, v) in bars {
                assert!((0.0..=1.0).contains(&v));
            }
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
}
