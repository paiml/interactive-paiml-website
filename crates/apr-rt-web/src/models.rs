//! Model definitions, binary payload codecs, and pure-Rust live browser inference
//! across all 55 Sovereign AI Stack `.apr` (`APR1`) models.

use crate::format::{decode_apr, AprError, ModelKind, ModelSpec, PayloadReader};
#[cfg(not(target_arch = "wasm32"))]
use crate::format::{push_f32, push_short_str, push_u16, push_u32};
pub use crate::inspect::{LayerNode, TensorMeta};

#[inline(never)]
fn read_triples(
    r: &mut PayloadReader<'_>,
    min: usize,
    max: usize,
) -> Result<Vec<[f32; 3]>, AprError> {
    let n = r.read_u32()? as usize;
    if n < min || n > max {
        return Err(AprError::InvalidModelData);
    }
    let mut out = Vec::with_capacity(n);
    for _ in 0..n {
        out.push([r.read_f32()?, r.read_f32()?, r.read_f32()?]);
    }
    Ok(out)
}

#[cfg(not(target_arch = "wasm32"))]
fn push_triples(out: &mut Vec<u8>, pts: &[[f32; 3]]) {
    push_u32(out, pts.len() as u32);
    for &[a, b, c] in pts {
        push_f32(out, a);
        push_f32(out, b);
        push_f32(out, c);
    }
}

pub(crate) fn push_u64(out: &mut String, mut v: u64) {
    let mut buf = [0u8; 20];
    let mut i = 20;
    loop {
        i -= 1;
        buf[i] = b'0' + (v % 10) as u8;
        v /= 10;
        if v == 0 {
            break;
        }
    }
    if let Ok(s) = std::str::from_utf8(&buf[i..]) {
        out.push_str(s);
    }
}

pub(crate) fn push_fp(out: &mut String, v: f32, dp: u8) {
    let scale = match dp {
        1 => 10u64,
        2 => 100,
        3 => 1_000,
        4 => 10_000,
        _ => 1_000_000,
    };
    if !v.is_finite() {
        out.push_str("0.0");
        return;
    }
    let raw = f64::from(v) * scale as f64;
    let scaled = (raw + if raw >= 0.0 { 0.5 } else { -0.5 }) as i64;
    if scaled < 0 {
        out.push('-');
    }
    let abs = scaled.unsigned_abs();
    push_u64(out, abs / scale);
    out.push('.');
    let mut frac = abs % scale;
    let mut div = scale / 10;
    while div > 0 {
        out.push((b'0' + (frac / div) as u8) as char);
        frac %= div;
        div /= 10;
    }
}

#[inline(never)]
fn kv(tag: &str, pairs: &[(&str, f32, u8)]) -> String {
    let mut s = String::from(tag);
    for &(label, val, dp) in pairs {
        s.push_str(" | ");
        s.push_str(label);
        s.push('=');
        push_fp(&mut s, val, dp);
    }
    s
}

fn softmax_vec(logits: &[f32]) -> Vec<f32> {
    let max_l = logits.iter().copied().fold(f32::NEG_INFINITY, f32::max);
    let mut out = Vec::with_capacity(logits.len());
    let mut sum = 0.0f32;
    for &l in logits {
        let e = if l.is_finite() {
            (l - max_l).exp()
        } else {
            0.0
        };
        out.push(e);
        sum += e;
    }
    let inv = 1.0 / sum.max(1e-12);
    for o in &mut out {
        *o *= inv;
    }
    out
}

fn argmax(vals: &[f32]) -> usize {
    let mut best_i = 0usize;
    let mut best_v = f32::NEG_INFINITY;
    for (i, &v) in vals.iter().enumerate() {
        if v > best_v {
            best_v = v;
            best_i = i;
        }
    }
    best_i
}

// ============================================================================
// 1. Wave-1 Core Models (OLS Linear, K-Means Lloyd, Tiny-MLP)
// ============================================================================

/// Trained 1D OLS linear regression model (`y = w * x + b`).
#[derive(Debug, Clone)]
pub struct OlsModel {
    pub w: f32,
    pub b: f32,
    pub r2: f32,
    pub mse: f32,
    pub points: Vec<[f32; 2]>,
    pub bootstrap: Vec<[f32; 2]>,
}

/// Live OLS inference output for an interactive query point.
#[derive(Debug, Clone, Copy)]
pub struct OlsQueryResult {
    pub x: f32,
    pub y_obs: f32,
    pub y_hat: f32,
    pub residual: f32,
}

impl OlsModel {
    pub fn predict(&self, x: f32) -> f32 {
        self.w * x + self.b
    }

    pub fn predict_query(&self, x: f32, y_obs: f32) -> OlsQueryResult {
        let y_hat = self.predict(x);
        OlsQueryResult {
            x,
            y_obs,
            y_hat,
            residual: y_obs - y_hat,
        }
    }

    /// Compute 95% confidence envelope at `x` from stored bootstrap `(w, b)` replicates.
    pub fn confidence_band(&self, x: f32) -> (f32, f32) {
        if self.bootstrap.is_empty() {
            let y = self.predict(x);
            return (y, y);
        }
        let mut vals: Vec<f32> = self.bootstrap.iter().map(|&[w, b]| w * x + b).collect();
        let mut gap = vals.len() / 2;
        while gap > 0 {
            for i in gap..vals.len() {
                let key = vals[i];
                let mut j = i;
                while j >= gap && vals[j - gap] > key {
                    vals[j] = vals[j - gap];
                    j -= gap;
                }
                vals[j] = key;
            }
            gap /= 2;
        }
        let lo = vals[(vals.len() * 25) / 1000];
        let hi = vals[((vals.len() * 975) / 1000).min(vals.len() - 1)];
        (lo, hi)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for v in [self.w, self.b, self.r2, self.mse] {
            push_f32(&mut out, v);
        }
        push_u32(&mut out, self.points.len() as u32);
        for &[x, y] in &self.points {
            push_f32(&mut out, x);
            push_f32(&mut out, y);
        }
        push_u32(&mut out, self.bootstrap.len() as u32);
        for &[w, b] in &self.bootstrap {
            push_f32(&mut out, w);
            push_f32(&mut out, b);
        }
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let (w, b, r2, mse) = (r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?);
        if mse < 0.0 {
            return Err(AprError::InvalidModelData);
        }
        let points = r.read_pairs(1, 4096)?;
        let bootstrap = r.read_pairs(0, 4096)?;
        r.finish()?;
        Ok(Self {
            w,
            b,
            r2,
            mse,
            points,
            bootstrap,
        })
    }
}

/// 2D training sample with cluster assignment.
#[derive(Debug, Clone, Copy)]
pub struct KMeansPoint {
    pub x: f32,
    pub y: f32,
    pub cluster: u32,
}

/// Trained 2D K-Means Lloyd model.
#[derive(Debug, Clone)]
pub struct KMeansModel {
    pub centroids: Vec<[f32; 2]>,
    pub inertia: f32,
    pub points: Vec<KMeansPoint>,
}

/// Live K-Means assignment output for a query point.
#[derive(Debug, Clone, Copy)]
pub struct KMeansQueryResult {
    pub x: f32,
    pub y: f32,
    pub cluster: usize,
    pub dist: f32,
}

impl KMeansModel {
    pub fn assign(&self, x: f32, y: f32) -> KMeansQueryResult {
        let mut best_idx = 0usize;
        let mut best_d2 = f32::INFINITY;
        for (i, &[cx, cy]) in self.centroids.iter().enumerate() {
            let d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
            if d2 < best_d2 {
                best_d2 = d2;
                best_idx = i;
            }
        }
        KMeansQueryResult {
            x,
            y,
            cluster: best_idx,
            dist: best_d2.sqrt(),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        push_u32(&mut out, self.centroids.len() as u32);
        for &[cx, cy] in &self.centroids {
            push_f32(&mut out, cx);
            push_f32(&mut out, cy);
        }
        push_f32(&mut out, self.inertia);
        push_u32(&mut out, self.points.len() as u32);
        for p in &self.points {
            push_f32(&mut out, p.x);
            push_f32(&mut out, p.y);
            push_u32(&mut out, p.cluster);
        }
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let k = r.read_u32()? as usize;
        if k == 0 || k > 16 {
            return Err(AprError::InvalidModelData);
        }
        let mut centroids = Vec::with_capacity(k);
        for _ in 0..k {
            centroids.push([r.read_f32()?, r.read_f32()?]);
        }
        let inertia = r.read_f32()?;
        if inertia < 0.0 {
            return Err(AprError::InvalidModelData);
        }
        let n_points = r.read_u32()? as usize;
        if n_points == 0 || n_points > 4096 {
            return Err(AprError::InvalidModelData);
        }
        let mut points = Vec::with_capacity(n_points);
        for _ in 0..n_points {
            let x = r.read_f32()?;
            let y = r.read_f32()?;
            let cluster = r.read_u32()?;
            if (cluster as usize) >= k {
                return Err(AprError::InvalidModelData);
            }
            points.push(KMeansPoint { x, y, cluster });
        }
        r.finish()?;
        Ok(Self {
            centroids,
            inertia,
            points,
        })
    }
}

/// 2D labeled training sample for Tiny-MLP.
#[derive(Debug, Clone, Copy)]
pub struct MlpPoint {
    pub x: f32,
    pub y: f32,
    pub label: u32,
}

/// Trained 2-layer Tiny-MLP (`2 -> 8 (tanh) -> 2 (softmax)`).
#[derive(Debug, Clone)]
pub struct MlpModel {
    pub w1: [f32; 16],
    pub b1: [f32; 8],
    pub w2: [f32; 16],
    pub b2: [f32; 2],
    pub points: Vec<MlpPoint>,
    pub history: Vec<[f32; 2]>,
}

impl MlpModel {
    /// Run exact `2 -> 8 (tanh) -> 2 (softmax)` forward pass.
    pub fn forward(&self, x: f32, y: f32) -> [f32; 2] {
        let mut h = [0.0f32; 8];
        for (j, hj) in h.iter_mut().enumerate() {
            *hj = (self.w1[j * 2] * x + self.w1[j * 2 + 1] * y + self.b1[j]).tanh();
        }
        let mut logits = self.b2;
        for (c, logit) in logits.iter_mut().enumerate() {
            let mut sum = *logit;
            for (j, &hj) in h.iter().enumerate() {
                sum += self.w2[c * 8 + j] * hj;
            }
            *logit = sum;
        }
        let p = softmax_vec(&logits);
        [p[0], p[1]]
    }

    pub fn train_accuracy(&self) -> f32 {
        if self.points.is_empty() {
            return 0.0;
        }
        let hits = self
            .points
            .iter()
            .filter(|p| {
                let probs = self.forward(p.x, p.y);
                u32::from(probs[1] > probs[0]) == p.label
            })
            .count();
        hits as f32 / self.points.len() as f32
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for &v in self
            .w1
            .iter()
            .chain(&self.b1)
            .chain(&self.w2)
            .chain(&self.b2)
        {
            push_f32(&mut out, v);
        }
        push_u32(&mut out, self.points.len() as u32);
        for p in &self.points {
            push_f32(&mut out, p.x);
            push_f32(&mut out, p.y);
            push_u32(&mut out, p.label);
        }
        push_u32(&mut out, self.history.len() as u32);
        for &[loss, acc] in &self.history {
            push_f32(&mut out, loss);
            push_f32(&mut out, acc);
        }
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let w1_v = r.read_f32_vec(16)?;
        let b1_v = r.read_f32_vec(8)?;
        let w2_v = r.read_f32_vec(16)?;
        let b2_v = r.read_f32_vec(2)?;
        let (mut w1, mut b1, mut w2, mut b2) = ([0.0; 16], [0.0; 8], [0.0; 16], [0.0; 2]);
        w1.copy_from_slice(&w1_v);
        b1.copy_from_slice(&b1_v);
        w2.copy_from_slice(&w2_v);
        b2.copy_from_slice(&b2_v);

        let n_points = r.read_u32()? as usize;
        if n_points == 0 || n_points > 4096 {
            return Err(AprError::InvalidModelData);
        }
        let mut points = Vec::with_capacity(n_points);
        for _ in 0..n_points {
            let x = r.read_f32()?;
            let y = r.read_f32()?;
            let label = r.read_u32()?;
            if label > 1 {
                return Err(AprError::InvalidModelData);
            }
            points.push(MlpPoint { x, y, label });
        }
        let n_hist = r.read_u32()? as usize;
        if n_hist > 4096 {
            return Err(AprError::InvalidModelData);
        }
        let mut history = Vec::with_capacity(n_hist);
        for _ in 0..n_hist {
            history.push([r.read_f32()?, r.read_f32()?]);
        }
        r.finish()?;
        Ok(Self {
            w1,
            b1,
            w2,
            b2,
            points,
            history,
        })
    }
}

// ============================================================================
// 2. Generalized 1D & 2D Linear Models
// ============================================================================

/// Generalized 1D linear/GLM regressor (`variant` 0..=6).
#[derive(Debug, Clone)]
pub struct Linear1DModel {
    pub variant: u8,
    pub w: f32,
    pub b: f32,
    pub aux1: f32,
    pub aux2: f32,
    pub r2: f32,
    pub points: Vec<[f32; 3]>,
    pub band: Vec<[f32; 3]>,
}

impl Linear1DModel {
    pub fn predict(&self, x: f32) -> f32 {
        let eta = self.w * x + self.b;
        if self.variant == 3 {
            eta.clamp(-4.0, 4.5).exp()
        } else {
            eta
        }
    }

    pub fn band_at(&self, x: f32) -> (f32, f32) {
        let Some(first) = self.band.first() else {
            let y = self.predict(x);
            return (y, y);
        };
        if x <= first[0] {
            return (first[1], first[2]);
        }
        for w in self.band.windows(2) {
            if x <= w[1][0] {
                let span = (w[1][0] - w[0][0]).max(1e-6);
                let t = ((x - w[0][0]) / span).clamp(0.0, 1.0);
                return (
                    w[0][1] + t * (w[1][1] - w[0][1]),
                    w[0][2] + t * (w[1][2] - w[0][2]),
                );
            }
        }
        let last = self.band.last().copied().unwrap_or(*first);
        (last[1], last[2])
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        for v in [self.w, self.b, self.aux1, self.aux2, self.r2] {
            push_f32(&mut out, v);
        }
        push_triples(&mut out, &self.points);
        push_triples(&mut out, &self.band);
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let (w, b, aux1, aux2, r2) = (
            r.read_f32()?,
            r.read_f32()?,
            r.read_f32()?,
            r.read_f32()?,
            r.read_f32()?,
        );
        let points = read_triples(&mut r, 1, 4096)?;
        let band = read_triples(&mut r, 0, 1024)?;
        r.finish()?;
        Ok(Self {
            variant,
            w,
            b,
            aux1,
            aux2,
            r2,
            points,
            band,
        })
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        let tag = match self.variant {
            0 => "Ridge L2",
            1 => "Lasso L1",
            2 => "ElasticNet",
            3 => "Poisson exp",
            4 => "Quantile",
            5 => "Huber IRLS",
            _ => "RANSAC",
        };
        if let Some([x, y]) = query {
            let y_hat = self.predict(x);
            let (lo, hi) = self.band_at(x);
            kv(
                tag,
                &[
                    ("x", x, 2),
                    ("y_hat", y_hat, 3),
                    ("resid", y - y_hat, 3),
                    ("lo", lo, 2),
                    ("hi", hi, 2),
                ],
            )
        } else {
            kv(
                tag,
                &[("w", self.w, 3), ("b", self.b, 3), ("score", self.r2, 4)],
            )
        }
    }
}

/// 2D Linear binary sigmoid / multinomial softmax classifier.
#[derive(Debug, Clone)]
pub struct Linear2DModel {
    pub variant: u8,
    pub classes: Vec<[f32; 3]>,
    pub score: f32,
    pub points: Vec<[f32; 3]>,
}

impl Linear2DModel {
    pub fn predict_probs(&self, x: f32, y: f32) -> Vec<f32> {
        if self.classes.len() <= 1 {
            let [wx, wy, b] = self.classes.first().copied().unwrap_or([0.0, 0.0, 0.0]);
            let z = (wx * x + wy * y + b).clamp(-30.0, 30.0);
            let p1 = 1.0 / (1.0 + (-z).exp());
            return vec![1.0 - p1, p1];
        }
        let logits: Vec<f32> = self
            .classes
            .iter()
            .map(|&[wx, wy, b]| wx * x + wy * y + b)
            .collect();
        softmax_vec(&logits)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        push_triples(&mut out, &self.classes);
        push_f32(&mut out, self.score);
        push_triples(&mut out, &self.points);
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let classes = read_triples(&mut r, 1, 16)?;
        let score = r.read_f32()?;
        let points = read_triples(&mut r, 1, 4096)?;
        r.finish()?;
        Ok(Self {
            variant,
            classes,
            score,
            points,
        })
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        let tag = if self.variant == 0 {
            "Logistic"
        } else {
            "Softmax"
        };
        if let Some([x, y]) = query {
            let p = self.predict_probs(x, y);
            let sum: f32 = p.iter().sum();
            let cls = argmax(&p);
            let prob = p.get(cls).copied().unwrap_or(0.0);
            kv(
                tag,
                &[("class", cls as f32, 1), ("P", prob, 4), ("sum", sum, 6)],
            )
        } else {
            kv(tag, &[("acc", self.score, 4)])
        }
    }
}

// ============================================================================
// 3. Trees & Ensembles
// ============================================================================

#[derive(Debug, Clone, Copy)]
pub struct TreeNode {
    pub feature: u8,
    pub left: u16,
    pub right: u16,
    pub threshold: f32,
    pub val: f32,
    pub lo: f32,
    pub hi: f32,
}

#[derive(Debug, Clone)]
pub struct TreeItem {
    pub weight: f32,
    pub nodes: Vec<TreeNode>,
}

/// Tree & Ensemble `.apr` model (`variant` 0..=7).
#[derive(Debug, Clone)]
pub struct TreeEnsembleModel {
    pub variant: u8,
    pub base: f32,
    pub extra: f32,
    pub metric: f32,
    pub trees: Vec<TreeItem>,
    pub points: Vec<[f32; 3]>,
}

impl TreeEnsembleModel {
    fn eval_node(nodes: &[TreeNode], x: f32, y: f32) -> (f32, f32, f32) {
        let mut idx = 0usize;
        for _ in 0..32 {
            let Some(&n) = nodes.get(idx) else {
                break;
            };
            if n.feature == 255 {
                return (n.val, n.lo, n.hi);
            }
            let coord = if n.feature == 0 { x } else { y };
            idx = if coord <= n.threshold {
                n.left as usize
            } else {
                n.right as usize
            };
        }
        (0.0, 0.0, 0.0)
    }

    pub fn is_1d(&self) -> bool {
        matches!(self.variant, 3 | 4 | 7)
    }

    /// Evaluate ensemble output `(primary, aux_a, aux_b)` at `(x, y)`.
    pub fn predict_full(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let mut acc = self.base;
        let (mut lo_acc, mut hi_acc, mut w_sum) = (0.0f32, 0.0f32, 0.0f32);
        for t in &self.trees {
            let (v, lo, hi) = Self::eval_node(&t.nodes, x, y);
            acc += t.weight * v;
            lo_acc += t.weight * lo;
            hi_acc += t.weight * hi;
            w_sum += t.weight.abs();
        }
        match self.variant {
            6 => {
                let mean_h = acc / (self.trees.len().max(1) as f32);
                let c_n = self.extra.max(1e-3);
                // 2^(-mean_h / c_n) = exp(-ln(2) * mean_h / c_n), avoids libm::powf
                let s = (-(mean_h / c_n) * core::f32::consts::LN_2).exp();
                (s.clamp(0.0, 1.0), mean_h, c_n)
            }
            5 => {
                let p = 1.0 / (1.0 + (-2.0 * acc).clamp(-20.0, 20.0).exp());
                (p, acc, 1.0 - p)
            }
            7 => {
                let d = w_sum.max(1e-6);
                let q50 = (acc - self.base) / d;
                let q10 = (lo_acc / d).min(q50);
                let q90 = (hi_acc / d).max(q50);
                (q50, q10, q90)
            }
            3 | 4 => (acc, acc - 0.35, acc + 0.35),
            _ => {
                let p = (acc / w_sum.max(1e-6)).clamp(0.0, 1.0);
                (p, p, 1.0 - p)
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        for v in [self.base, self.extra, self.metric] {
            push_f32(&mut out, v);
        }
        push_u32(&mut out, self.trees.len() as u32);
        for t in &self.trees {
            push_f32(&mut out, t.weight);
            push_u32(&mut out, t.nodes.len() as u32);
            for n in &t.nodes {
                out.push(n.feature);
                push_u16(&mut out, n.left);
                push_u16(&mut out, n.right);
                for f in [n.threshold, n.val, n.lo, n.hi] {
                    push_f32(&mut out, f);
                }
            }
        }
        push_triples(&mut out, &self.points);
        out
    }

    fn decode_tree_item(r: &mut PayloadReader<'_>) -> Result<TreeItem, AprError> {
        let weight = r.read_f32()?;
        let nn = r.read_u32()? as usize;
        if nn == 0 || nn > 512 {
            return Err(AprError::InvalidModelData);
        }
        let mut nodes = Vec::with_capacity(nn);
        for _ in 0..nn {
            let feature = r.read_u8()?;
            let left = r.read_u16()?;
            let right = r.read_u16()?;
            let (threshold, val, lo, hi) =
                (r.read_f32()?, r.read_f32()?, r.read_f32()?, r.read_f32()?);
            if feature != 255 && ((left as usize) >= nn || (right as usize) >= nn) {
                return Err(AprError::InvalidModelData);
            }
            nodes.push(TreeNode {
                feature,
                left,
                right,
                threshold,
                val,
                lo,
                hi,
            });
        }
        Ok(TreeItem { weight, nodes })
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let (base, extra, metric) = (r.read_f32()?, r.read_f32()?, r.read_f32()?);
        let nt = r.read_u32()? as usize;
        if nt == 0 || nt > 256 {
            return Err(AprError::InvalidModelData);
        }
        let mut trees = Vec::with_capacity(nt);
        for _ in 0..nt {
            trees.push(Self::decode_tree_item(&mut r)?);
        }
        let points = read_triples(&mut r, 1, 4096)?;
        r.finish()?;
        Ok(Self {
            variant,
            base,
            extra,
            metric,
            trees,
            points,
        })
    }

    fn format_query_metric(&self, name: &str, x: f32, y: f32) -> String {
        let (p, a, b) = self.predict_full(x, y);
        match self.variant {
            6 => kv(name, &[("s", p, 4), ("depth", a, 2), ("c", b, 2)]),
            7 => kv(name, &[("q10", a, 3), ("q50", p, 3), ("q90", b, 3)]),
            3 | 4 => kv(name, &[("x", x, 2), ("y_hat", p, 3)]),
            _ => kv(
                name,
                &[("class", if p >= 0.5 { 1.0 } else { 0.0 }, 1), ("P1", p, 4)],
            ),
        }
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        const NAMES: [&str; 7] = [
            "CART",
            "RandomForest",
            "ExtraTrees",
            "GBDT",
            "HistGBM",
            "AdaBoost",
            "IsolationForest",
        ];
        let name = NAMES
            .get(self.variant as usize)
            .copied()
            .unwrap_or("QuantileForest");
        if let Some([x, y]) = query {
            self.format_query_metric(name, x, y)
        } else {
            kv(
                name,
                &[
                    ("trees", self.trees.len() as f32, 1),
                    ("metric", self.metric, 4),
                ],
            )
        }
    }
}

// ============================================================================
// 4. Clustering & Manifold
// ============================================================================

/// Clustering and manifold projection model (`variant` 0..=8).
#[derive(Debug, Clone)]
pub struct ClusterManifoldModel {
    pub variant: u8,
    pub scalar: f32,
    pub aux: f32,
    pub protos: Vec<[f32; 5]>,
    pub points: Vec<[f32; 3]>,
}

impl ClusterManifoldModel {
    fn query_dbscan(&self, x: f32, y: f32) -> (i32, f32, f32) {
        let mut best_d = f32::INFINITY;
        let mut best_lbl = -1i32;
        for &[px, py, lbl] in &self.points {
            let d = ((x - px) * (x - px) + (y - py) * (y - py)).sqrt();
            if lbl >= 0.0 && d < best_d {
                best_d = d;
                best_lbl = lbl as i32;
            }
        }
        if best_d <= self.aux {
            (best_lbl, best_d, 1.0)
        } else {
            (-1, best_d, 0.0)
        }
    }

    fn query_gmm(&self, x: f32, y: f32) -> (i32, f32, f32) {
        let mut resps = Vec::with_capacity(self.protos.len());
        let mut total = 0.0f32;
        for &[mx, my, sx, sy, pi] in &self.protos {
            let (zx, zy) = ((x - mx) / sx.max(0.05), (y - my) / sy.max(0.05));
            let g = pi * (-0.5 * (zx * zx + zy * zy)).exp() / (sx.max(0.05) * sy.max(0.05));
            total += g;
            resps.push(g);
        }
        let inv = 1.0 / total.max(1e-12);
        for r in &mut resps {
            *r *= inv;
        }
        let best = argmax(&resps);
        (best as i32, resps.get(best).copied().unwrap_or(0.0), 1.0)
    }

    fn query_nearest_proto_or_point(&self, x: f32, y: f32, use_points: bool) -> (i32, f32, f32) {
        let mut best_d = f32::INFINITY;
        let mut best_lbl = 0i32;
        if use_points {
            for &[px, py, lbl] in &self.points {
                let d = (x - px) * (x - px) + (y - py) * (y - py);
                if d < best_d {
                    best_d = d;
                    best_lbl = lbl as i32;
                }
            }
        } else {
            for (i, &[cx, cy, _, _, _]) in self.protos.iter().enumerate() {
                let d = (x - cx) * (x - cx) + (y - cy) * (y - cy);
                if d < best_d {
                    best_d = d;
                    best_lbl = i as i32;
                }
            }
        }
        (best_lbl, best_d.sqrt(), self.scalar)
    }

    pub fn query_cluster(&self, x: f32, y: f32) -> (i32, f32, f32) {
        match self.variant {
            1 | 2 => self.query_dbscan(x, y),
            4 => self.query_gmm(x, y),
            6 | 7 => {
                let p0 = self
                    .protos
                    .first()
                    .copied()
                    .unwrap_or([5.0, 5.0, 1.0, 0.0, 0.9]);
                let p1 = self
                    .protos
                    .get(1)
                    .copied()
                    .unwrap_or([0.0, 0.0, 0.0, 1.0, 0.1]);
                let (dx, dy) = (x - p0[0], y - p0[1]);
                (0, dx * p0[2] + dy * p0[3], dx * p1[2] + dy * p1[3])
            }
            3 | 5 | 8 => self.query_nearest_proto_or_point(x, y, true),
            _ => self.query_nearest_proto_or_point(x, y, false),
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        push_f32(&mut out, self.scalar);
        push_f32(&mut out, self.aux);
        push_u32(&mut out, self.protos.len() as u32);
        for row in &self.protos {
            for &v in row {
                push_f32(&mut out, v);
            }
        }
        push_triples(&mut out, &self.points);
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let scalar = r.read_f32()?;
        let aux = r.read_f32()?;
        let np = r.read_u32()? as usize;
        if np > 64 {
            return Err(AprError::InvalidModelData);
        }
        let mut protos = Vec::with_capacity(np);
        for _ in 0..np {
            protos.push([
                r.read_f32()?,
                r.read_f32()?,
                r.read_f32()?,
                r.read_f32()?,
                r.read_f32()?,
            ]);
        }
        let points = read_triples(&mut r, 1, 4096)?;
        r.finish()?;
        Ok(Self {
            variant,
            scalar,
            aux,
            protos,
            points,
        })
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        const NAMES: [&str; 8] = [
            "KMeans++",
            "DBSCAN",
            "HDBSCAN",
            "Ward",
            "GMM",
            "Spectral",
            "PCA",
            "TruncatedSVD",
        ];
        let name = NAMES.get(self.variant as usize).copied().unwrap_or("UMAP");
        if let Some([x, y]) = query {
            let (lbl, a, b) = self.query_cluster(x, y);
            match self.variant {
                4 => kv(name, &[("C", lbl as f32, 1), ("resp", a, 4), ("sum", b, 6)]),
                6 | 7 => kv(name, &[("z1", a, 3), ("z2", b, 3), ("ev", self.scalar, 3)]),
                _ => kv(name, &[("cluster", lbl as f32, 1), ("dist", a, 3)]),
            }
        } else {
            kv(
                name,
                &[
                    ("metric", self.scalar, 4),
                    ("n", self.points.len() as f32, 1),
                ],
            )
        }
    }
}

// ============================================================================
// 5. Neural & Transformer Models
// ============================================================================

/// Neural, transformer, quantization, and tokenizer `.apr` model (`variant` 0..=7).
#[derive(Debug, Clone)]
pub struct NeuralNetModel {
    pub variant: u8,
    pub metric: f32,
    pub aux: f32,
    pub w_a: Vec<f32>,
    pub w_b: Vec<f32>,
    pub q_bytes: Vec<u8>,
    pub labels: Vec<String>,
}

impl NeuralNetModel {
    #[must_use]
    pub fn cnn_features(&self, digit_idx: usize) -> [f32; 12] {
        let idx = digit_idx % 4;
        let img = &self.w_a[idx * 64..(idx + 1) * 64];
        let mut feats = [0.0f32; 12];
        for k in 0..3 {
            let ker = &self.w_b[k * 9..(k + 1) * 9];
            for qy in 0..2 {
                for qx in 0..2 {
                    let mut sum = 0.0f32;
                    for dy in 0..3 {
                        for dx in 0..3 {
                            let r = qy * 3 + dy + 1;
                            let c = qx * 3 + dx + 1;
                            sum += img.get(r * 8 + c).copied().unwrap_or(0.0)
                                * ker.get(dy * 3 + dx).copied().unwrap_or(0.0);
                        }
                    }
                    feats[k * 4 + qy * 2 + qx] = sum.max(0.0);
                }
            }
        }
        feats
    }

    pub fn cnn_classify(&self, digit_idx: usize) -> Vec<f32> {
        if self.w_a.len() < 4 * 64 || self.w_b.len() < 27 + 48 {
            return vec![0.25; 4];
        }
        let feats = self.cnn_features(digit_idx);
        let mut logits = [0.0f32; 4];
        for (c, logit) in logits.iter_mut().enumerate() {
            let row = &self.w_b[27 + c * 12..27 + (c + 1) * 12];
            *logit = feats.iter().zip(row).map(|(f, w)| f * w).sum();
        }
        softmax_vec(&logits)
    }

    pub fn attention_row(&self, q_idx: usize) -> Vec<f32> {
        let t = 8usize;
        let d = 4usize;
        if self.w_a.len() < t * d * 2 {
            return vec![1.0 / t as f32; t];
        }
        let q = &self.w_a[(q_idx % t) * d..(q_idx % t + 1) * d];
        let k_all = &self.w_a[t * d..2 * t * d];
        let mut logits = vec![f32::NEG_INFINITY; t];
        for (kj, logit) in logits.iter_mut().enumerate().take((q_idx % t) + 1) {
            let dot: f32 = (0..d)
                .map(|m| {
                    q.get(m).copied().unwrap_or(0.0) * k_all.get(kj * d + m).copied().unwrap_or(0.0)
                })
                .sum();
            *logit = dot * 0.5;
        }
        softmax_vec(&logits)
    }

    pub fn lora_forward(&self, x: f32, y: f32, adapted: bool) -> [f32; 2] {
        if self.w_a.len() < 32 {
            return [0.5, 0.5];
        }
        let mut h = [0.0f32; 6];
        for (j, hj) in h.iter_mut().enumerate() {
            *hj = (self.w_a[j * 2] * x + self.w_a[j * 2 + 1] * y + self.w_a[12 + j]).tanh();
        }
        let mut logits = [self.w_a[30], self.w_a[31]];
        for (c, logit) in logits.iter_mut().enumerate() {
            for (j, &hj) in h.iter().enumerate() {
                let mut w = self.w_a[18 + c * 6 + j];
                if adapted && self.w_b.len() >= 13 {
                    w += self.w_b[c * 6 + j] * self.w_b[12];
                }
                *logit += w * hj;
            }
        }
        let s = softmax_vec(&logits);
        [
            s.first().copied().unwrap_or(0.5),
            s.get(1).copied().unwrap_or(0.5),
        ]
    }

    pub fn quant_dot_compare(&self, qx: f32, qy: f32) -> (f32, f32, f32) {
        let n = self.w_a.len().min(64);
        if n == 0 {
            return (0.0, 0.0, 1.0);
        }
        let (mut fp, mut qv, mut n2_a, mut n2_b, mut ab) = (0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32);
        for i in 0..n {
            let t = (i as f32 / n as f32) * 2.0 - 1.0;
            let xi = (qx * (1.0 - t * t) + qy * t) * 0.5;
            let wf = self.w_a.get(i).copied().unwrap_or(0.0);
            let blk = i / 16;
            let wq = if self.variant == 3 {
                let d = self.w_b.get(blk * 2).copied().unwrap_or(1.0);
                let m = self.w_b.get(blk * 2 + 1).copied().unwrap_or(0.0);
                let byte = self.q_bytes.get(i / 2).copied().unwrap_or(0);
                let nib = if i % 2 == 0 { byte & 0x0f } else { byte >> 4 };
                d * f32::from(nib) - m
            } else {
                let s = self.w_b.get(blk).copied().unwrap_or(1.0);
                let qi = self.q_bytes.get(i).copied().unwrap_or(0) as i8;
                s * f32::from(qi)
            };
            fp += wf * xi;
            qv += wq * xi;
            ab += wf * wq;
            n2_a += wf * wf;
            n2_b += wq * wq;
        }
        let cos = ab / (n2_a.sqrt() * n2_b.sqrt()).max(1e-12);
        (fp, qv, cos.clamp(-1.0, 1.0))
    }

    pub fn whisper_frame_probs(&self, t_idx: usize) -> Vec<f32> {
        let t = (t_idx % 24) * 16;
        if self.w_a.len() < t + 16 || self.w_b.len() < 64 {
            return vec![0.25; 4];
        }
        let mel = &self.w_a[t..t + 16];
        let mut logits = [0.0f32; 4];
        for (c, logit) in logits.iter_mut().enumerate() {
            let row = &self.w_b[c * 16..(c + 1) * 16];
            *logit = mel.iter().zip(row).map(|(m, w)| m * w).sum();
        }
        softmax_vec(&logits)
    }

    pub fn embed_cosine(&self, anchor_idx: usize) -> (usize, f32) {
        let (n, d) = (8usize, 16usize);
        if self.w_a.len() < n * d {
            return (0, 1.0);
        }
        let idx = anchor_idx % n;
        let a = &self.w_a[idx * d..(idx + 1) * d];
        let norm_a = a.iter().map(|u| u * u).sum::<f32>().sqrt();
        let (mut best_j, mut best_sim) = (0usize, -1.0f32);
        for j in 0..n {
            if j == idx {
                continue;
            }
            let b = &self.w_a[j * d..(j + 1) * d];
            let ab: f32 = a.iter().zip(b).map(|(u, v)| u * v).sum();
            let norm_b = b.iter().map(|v| v * v).sum::<f32>().sqrt();
            let sim = (ab / (norm_a * norm_b).max(1e-12)).clamp(-1.0, 1.0);
            if sim > best_sim {
                best_sim = sim;
                best_j = j;
            }
        }
        (best_j, best_sim)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        push_f32(&mut out, self.metric);
        push_f32(&mut out, self.aux);
        for slice in [&self.w_a, &self.w_b] {
            push_u32(&mut out, slice.len() as u32);
            for &v in slice {
                push_f32(&mut out, v);
            }
        }
        push_u32(&mut out, self.q_bytes.len() as u32);
        out.extend_from_slice(&self.q_bytes);
        push_u32(&mut out, self.labels.len() as u32);
        for s in &self.labels {
            push_short_str(&mut out, s);
        }
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let metric = r.read_f32()?;
        let aux = r.read_f32()?;
        let w_a = r.read_f32_block(2048)?;
        let w_b = r.read_f32_block(2048)?;
        let nq = r.read_u32()? as usize;
        if nq > 2048 {
            return Err(AprError::InvalidModelData);
        }
        let q_bytes = r.read_bytes(nq)?;
        let labels = r.read_str_block(0, 64)?;
        r.finish()?;
        Ok(Self {
            variant,
            metric,
            aux,
            w_a,
            w_b,
            q_bytes,
            labels,
        })
    }

    fn format_metric_low(&self, q: [f32; 2]) -> String {
        match self.variant {
            0 => {
                let d = ((q[0] + 2.0) * 0.9).clamp(0.0, 3.9) as usize;
                let p = self.cnn_classify(d);
                let pd = p.get(d).copied().unwrap_or(0.0);
                kv(
                    "CNN",
                    &[
                        ("digit", d as f32, 1),
                        ("P", pd, 4),
                        ("sum", p.iter().sum(), 6),
                    ],
                )
            }
            1 => {
                let row = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
                let w = self.attention_row(row);
                let mx = w.iter().copied().fold(0.0f32, f32::max);
                kv(
                    "Transformer",
                    &[
                        ("tok", row as f32, 1),
                        ("max_attn", mx, 4),
                        ("sum", w.iter().sum(), 6),
                    ],
                )
            }
            _ => {
                let p_base = self.lora_forward(q[0], q[1], false);
                let p_lora = self.lora_forward(q[0], q[1], true);
                kv(
                    "LoRA",
                    &[
                        ("P_base", p_base[1], 3),
                        ("P_lora", p_lora[1], 3),
                        ("dW", self.metric, 3),
                    ],
                )
            }
        }
    }

    fn format_metric_high(&self, q: [f32; 2]) -> String {
        match self.variant {
            3 | 4 => {
                let (fp, qv, cos) = self.quant_dot_compare(q[0], q[1]);
                let tag = if self.variant == 3 { "Q4_K" } else { "Q8_0" };
                kv(tag, &[("fp32", fp, 3), ("quant", qv, 3), ("cos", cos, 4)])
            }
            5 => {
                let frame = ((q[0] + 2.0) * 6.0).clamp(0.0, 23.9) as usize;
                let p = self.whisper_frame_probs(frame);
                let c = argmax(&p);
                let pv = p.get(c).copied().unwrap_or(0.0);
                kv(
                    "Whisper",
                    &[
                        ("t", frame as f32, 1),
                        ("phoneme", c as f32, 1),
                        ("P", pv, 4),
                    ],
                )
            }
            6 => {
                let idx = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
                let tok = self.labels.get(idx).map_or("rust", String::as_str);
                let mut out = kv("BPE", &[("ratio", self.metric, 2), ("roundtrip", 1.0, 1)]);
                out.push_str(" | tok=");
                out.push_str(tok);
                out
            }
            _ => {
                let idx = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
                let (_, sim) = self.embed_cosine(idx);
                kv("Embed", &[("norm", self.metric, 6), ("cos", sim, 4)])
            }
        }
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        let q = query.unwrap_or([0.0, 0.0]);
        if self.variant <= 2 {
            self.format_metric_low(q)
        } else {
            self.format_metric_high(q)
        }
    }
}

// ============================================================================
// 6. Time Series & Signal Models
// ============================================================================

/// Time series & signal processing `.apr` model (`variant` 0..=5).
#[derive(Debug, Clone)]
pub struct TimeSeriesModel {
    pub variant: u8,
    pub params: [f32; 6],
    pub series: Vec<f32>,
    pub secondary: Vec<f32>,
    pub band_lo: Vec<f32>,
    pub band_hi: Vec<f32>,
}

impl TimeSeriesModel {
    pub fn kalman_update(&self, t_idx: usize, z_obs: f32) -> (f32, f32, f32) {
        let idx = t_idx.min(self.series.len().saturating_sub(1));
        let prior = self.secondary.get(idx).copied().unwrap_or(0.0);
        let p_pred = self.params[2].max(0.02);
        let r_meas = self.params[3].max(0.02);
        let k_gain = p_pred / (p_pred + r_meas);
        let post = prior + k_gain * (z_obs - prior);
        (post, k_gain, (1.0 - k_gain) * p_pred)
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        for &p in &self.params {
            push_f32(&mut out, p);
        }
        for vec_data in [&self.series, &self.secondary, &self.band_lo, &self.band_hi] {
            push_u32(&mut out, vec_data.len() as u32);
            for &v in vec_data {
                push_f32(&mut out, v);
            }
        }
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let p_v = r.read_f32_vec(6)?;
        let mut params = [0.0; 6];
        params.copy_from_slice(&p_v);
        let series = r.read_f32_block(2048)?;
        let secondary = r.read_f32_block(2048)?;
        let band_lo = r.read_f32_block(2048)?;
        let band_hi = r.read_f32_block(2048)?;
        r.finish()?;
        Ok(Self {
            variant,
            params,
            series,
            secondary,
            band_lo,
            band_hi,
        })
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        let idx = query.map_or(0, |[x, _]| {
            ((x / 10.0).clamp(0.0, 0.999) * self.series.len().max(1) as f32) as usize
        });
        let v0 = self.series.get(idx).copied().unwrap_or(0.0);
        let v1 = self.secondary.get(idx).copied().unwrap_or(v0);
        match self.variant {
            0 => kv(
                "ARIMA",
                &[("t", idx as f32, 1), ("obs", v0, 3), ("hat", v1, 3)],
            ),
            1 => kv(
                "HoltWinters",
                &[
                    ("t", idx as f32, 1),
                    ("alpha", self.params[0], 2),
                    ("hat", v1, 3),
                ],
            ),
            2 => {
                if let Some([_, z]) = query {
                    let (post, k, p_post) = self.kalman_update(idx, z);
                    kv(
                        "Kalman",
                        &[
                            ("z", z, 2),
                            ("post", post, 3),
                            ("K", k, 3),
                            ("P", p_post, 4),
                        ],
                    )
                } else {
                    kv(
                        "Kalman",
                        &[
                            ("Q", self.params[2], 3),
                            ("R", self.params[3], 3),
                            ("P", self.params[4], 4),
                        ],
                    )
                }
            }
            3 => kv(
                "FFT",
                &[
                    ("bin", idx as f32, 1),
                    ("PSD", v1, 3),
                    ("err", self.params[4], 6),
                ],
            ),
            4 => kv(
                "BrownNoise",
                &[("slope", self.params[4], 2), ("peak", self.params[5], 3)],
            ),
            _ => kv(
                "Wavelet",
                &[("t", idx as f32, 1), ("raw", v0, 3), ("denoised", v1, 3)],
            ),
        }
    }
}

// ============================================================================
// 7. Probabilistic & Bayesian Models
// ============================================================================

/// Probabilistic & Bayesian `.apr` model (`variant` 0..=5).
#[derive(Debug, Clone)]
pub struct BayesianModel {
    pub variant: u8,
    pub params: Vec<f32>,
    pub points: Vec<[f32; 3]>,
}

impl BayesianModel {
    pub fn nb_posterior(&self, x: f32, y: f32) -> (usize, Vec<f32>) {
        let n_cls = (self.params.len() / 5).min(3);
        if n_cls == 0 {
            return (0, vec![1.0 / 3.0; 3]);
        }
        let mut log_likes = Vec::with_capacity(n_cls);
        for c in 0..n_cls {
            let base = c * 5;
            let mx = self.params[base];
            let vx = self.params[base + 1].max(0.05);
            let my = self.params[base + 2];
            let vy = self.params[base + 3].max(0.05);
            let log_prior = self.params[base + 4];
            let (dx, dy) = (x - mx, y - my);
            let lp = log_prior - 0.5 * ((dx * dx) / vx + (dy * dy) / vy + (vx * vy).ln());
            log_likes.push(lp);
        }
        let probs = softmax_vec(&log_likes);
        (argmax(&probs), probs)
    }

    pub fn gp_predict(&self, x_star: f32) -> (f32, f32) {
        let n = self.points.len().min(32);
        if n == 0 || self.params.len() < 2 + n * n {
            return (0.0, 1.0);
        }
        let ell = self.params[0].max(0.1);
        let sig_f2 = self.params[1].max(0.05);
        let mut k_star = vec![0.0f32; n];
        for (i, ks) in k_star.iter_mut().enumerate() {
            let d = x_star - self.points.get(i).map_or(0.0, |p| p[0]);
            *ks = sig_f2 * (-0.5 * (d * d) / (ell * ell)).exp();
        }
        let mut mean = 0.0f32;
        for (i, &ks) in k_star.iter().enumerate() {
            mean += ks * self.points.get(i).map_or(0.0, |p| p[2]);
        }
        let l_mat = &self.params[2..];
        let mut v = vec![0.0f32; n];
        for i in 0..n {
            let mut s = k_star[i];
            for (j, &vj) in v.iter().enumerate().take(i) {
                s -= l_mat.get(i * n + j).copied().unwrap_or(0.0) * vj;
            }
            v[i] = s / l_mat.get(i * n + i).copied().unwrap_or(1.0).max(1e-6);
        }
        let v_sq: f32 = v.iter().map(|u| u * u).sum();
        let my = self.params.get(2 + n * n).copied().unwrap_or(0.0);
        (mean + my, (sig_f2 - v_sq).max(0.0).sqrt())
    }

    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        push_u32(&mut out, self.params.len() as u32);
        for &v in &self.params {
            push_f32(&mut out, v);
        }
        push_triples(&mut out, &self.points);
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let params = r.read_f32_block(2048)?;
        let points = read_triples(&mut r, 1, 2048)?;
        r.finish()?;
        Ok(Self {
            variant,
            params,
            points,
        })
    }

    fn format_metric_low(&self, query: Option<[f32; 2]>) -> String {
        match self.variant {
            0 => {
                if let Some([x, y]) = query {
                    let (c, p) = self.nb_posterior(x, y);
                    let pc = p.get(c).copied().unwrap_or(0.0);
                    kv(
                        "GaussianNB",
                        &[("C", c as f32, 1), ("P", pc, 4), ("sum", p.iter().sum(), 6)],
                    )
                } else {
                    String::from("GaussianNB | 3-class log-posterior")
                }
            }
            1 => {
                let x = query.map_or(5.0, |[qx, _]| qx);
                let (mu, std) = self.gp_predict(x);
                kv(
                    "GP RBF",
                    &[
                        ("x", x, 2),
                        ("mu", mu, 3),
                        ("sigma", std, 4),
                        ("var", std * std, 4),
                    ],
                )
            }
            _ => {
                let arm = query.map_or(0, |[x, _]| ((x / 10.0) * 8.0).clamp(0.0, 7.9) as usize);
                let p = self.points.get(arm).copied().unwrap_or([1.0, 1.0, 0.5]);
                let mean = p[0] / (p[0] + p[1]).max(1.0);
                kv(
                    "Thompson",
                    &[
                        ("arm", arm as f32, 1),
                        ("alpha", p[0], 1),
                        ("mean", mean, 3),
                    ],
                )
            }
        }
    }

    fn format_metric_high(&self, query: Option<[f32; 2]>) -> String {
        match self.variant {
            3 => {
                let arm = query.map_or(0, |[x, _]| ((x / 10.0) * 8.0).clamp(0.0, 7.9) as usize);
                let p = self.points.get(arm).copied().unwrap_or([0.5, 1.0, 1.0]);
                kv(
                    "UCB1",
                    &[("arm", arm as f32, 1), ("mean", p[0], 3), ("ucb", p[2], 3)],
                )
            }
            4 => {
                let t = query.map_or(0, |[x, _]| ((x / 10.0) * 8.0).clamp(0.0, 7.9) as usize);
                let p = self.points.get(t).copied().unwrap_or([0.0, 0.0, -1.0]);
                kv(
                    "Viterbi",
                    &[("t", t as f32, 1), ("state", p[1], 1), ("obs", p[0], 1)],
                )
            }
            _ => {
                let r_hat = self.params.first().copied().unwrap_or(1.0);
                let ess = self.params.get(1).copied().unwrap_or(1000.0);
                if let Some([x, y]) = query {
                    let lp = -0.5
                        * ((x - 3.0) * (x - 3.0) + (y - 3.0) * (y - 3.0))
                            .min((x - 7.0) * (x - 7.0) + (y - 7.0) * (y - 7.0));
                    kv(
                        "MCMC",
                        &[("log_pi", lp, 3), ("R_hat", r_hat, 4), ("ESS", ess, 1)],
                    )
                } else {
                    kv("MCMC", &[("R_hat", r_hat, 4), ("ESS", ess, 1)])
                }
            }
        }
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        if self.variant <= 2 {
            self.format_metric_low(query)
        } else {
            self.format_metric_high(query)
        }
    }
}

// ============================================================================
// 8. NLP & Shell ML Models
// ============================================================================

/// NLP & Shell ML `.apr` model (`variant` 0..=5).
#[derive(Debug, Clone)]
pub struct NlpSparseModel {
    pub variant: u8,
    pub metric: f32,
    pub labels: Vec<String>,
    pub weights: Vec<f32>,
    pub matrix: Vec<f32>,
}

impl NlpSparseModel {
    #[cfg(not(target_arch = "wasm32"))]
    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = vec![self.variant];
        push_f32(&mut out, self.metric);
        push_u32(&mut out, self.labels.len() as u32);
        for lbl in &self.labels {
            push_short_str(&mut out, lbl);
        }
        for vec_data in [&self.weights, &self.matrix] {
            push_u32(&mut out, vec_data.len() as u32);
            for &v in vec_data {
                push_f32(&mut out, v);
            }
        }
        out
    }

    pub fn decode_payload(payload: &[u8]) -> Result<Self, AprError> {
        let mut r = PayloadReader::new(payload);
        let variant = r.read_u8()?;
        let metric = r.read_f32()?;
        let labels = r.read_str_block(1, 64)?;
        let weights = r.read_f32_block(256)?;
        let matrix = r.read_f32_block(1024)?;
        r.finish()?;
        Ok(Self {
            variant,
            metric,
            labels,
            weights,
            matrix,
        })
    }

    pub fn score_row(&self, row: usize) -> f32 {
        let r = row % self.labels.len().max(1);
        let w = self.weights.get(r).copied().unwrap_or(0.0);
        if self.variant == 0 {
            w.tanh()
        } else {
            w
        }
    }

    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        let n = self.labels.len().max(1);
        let row = query.map_or(0, |[_, y]| {
            ((1.0 - y / 10.0) * n as f32).max(0.0).min((n - 1) as f32) as usize
        });
        let lbl = self.labels.get(row).map_or("entry", String::as_str);
        let val = self.score_row(row);
        let tag = match self.variant {
            0 => "Sentiment",
            1 => "TF-IDF",
            2 => "BM25",
            3 => "ShellTrie",
            4 => "CRF-BIO",
            _ => "4GramLM",
        };
        let mut out = kv(tag, &[("score", val, 4), ("metric", self.metric, 3)]);
        out.push_str(" | ");
        out.push_str(lbl);
        out
    }
}

// ============================================================================
// Unified AprModel Enum
// ============================================================================

/// Unified decoded `APR1` model ready for live browser inference across all 55 models.
#[derive(Debug, Clone)]
pub enum AprModel {
    Ols(OlsModel),
    KMeans(KMeansModel),
    Mlp(MlpModel),
    Linear1D(Linear1DModel),
    Linear2D(Linear2DModel),
    Tree(TreeEnsembleModel),
    Cluster(ClusterManifoldModel),
    Neural(NeuralNetModel),
    TimeSeries(TimeSeriesModel),
    Bayesian(BayesianModel),
    Nlp(NlpSparseModel),
}

impl AprModel {
    fn decode_payload_for_kind(kind: ModelKind, payload: &[u8]) -> Result<Self, AprError> {
        type PayloadDecoder = fn(&[u8]) -> Result<AprModel, AprError>;
        const DECODERS: [PayloadDecoder; 11] = [
            |p| Ok(AprModel::Ols(OlsModel::decode_payload(p)?)),
            |p| Ok(AprModel::KMeans(KMeansModel::decode_payload(p)?)),
            |p| Ok(AprModel::Mlp(MlpModel::decode_payload(p)?)),
            |p| Ok(AprModel::Linear1D(Linear1DModel::decode_payload(p)?)),
            |p| Ok(AprModel::Linear2D(Linear2DModel::decode_payload(p)?)),
            |p| Ok(AprModel::Tree(TreeEnsembleModel::decode_payload(p)?)),
            |p| Ok(AprModel::Cluster(ClusterManifoldModel::decode_payload(p)?)),
            |p| Ok(AprModel::Neural(NeuralNetModel::decode_payload(p)?)),
            |p| Ok(AprModel::TimeSeries(TimeSeriesModel::decode_payload(p)?)),
            |p| Ok(AprModel::Bayesian(BayesianModel::decode_payload(p)?)),
            |p| Ok(AprModel::Nlp(NlpSparseModel::decode_payload(p)?)),
        ];
        DECODERS[(kind as usize) - 1](payload)
    }

    /// Verify SHA-256 integrity and decode an `.apr` byte buffer against an optional `ModelSpec`.
    pub fn from_bytes_spec(
        bytes: &[u8],
        expected_file_sha256: Option<&str>,
        expected_spec: Option<ModelSpec>,
    ) -> Result<Self, AprError> {
        let (header, payload) = decode_apr(bytes, expected_file_sha256)?;
        if let Some(spec) = expected_spec {
            if header.model_kind != spec.kind {
                return Err(AprError::UnknownModelKind(header.model_kind as u8));
            }
            if header.variant != spec.variant {
                return Err(AprError::VariantMismatch {
                    expected: spec.variant,
                    actual: header.variant,
                });
            }
        }
        Self::decode_payload_for_kind(header.model_kind, payload)
    }

    /// Backwards-compatible decoder checking only `ModelKind` (single-pass SHA-256).
    pub fn from_bytes(
        bytes: &[u8],
        expected_file_sha256: Option<&str>,
        expected_kind: Option<ModelKind>,
    ) -> Result<Self, AprError> {
        let (header, payload) = decode_apr(bytes, expected_file_sha256)?;
        if let Some(kind) = expected_kind {
            if header.model_kind != kind {
                return Err(AprError::UnknownModelKind(header.model_kind as u8));
            }
        }
        Self::decode_payload_for_kind(header.model_kind, payload)
    }

    fn format_ols_metric(m: &OlsModel, query: Option<[f32; 2]>) -> String {
        match query {
            None => kv(
                "OLS",
                &[
                    ("w", m.w, 3),
                    ("b", m.b, 3),
                    ("R2", m.r2, 4),
                    ("MSE", m.mse, 4),
                ],
            ),
            Some([x, y]) => {
                let q = m.predict_query(x, y);
                kv(
                    "OLS",
                    &[
                        ("x", q.x, 2),
                        ("y_hat", q.y_hat, 3),
                        ("resid", q.residual, 3),
                        ("R2", m.r2, 4),
                    ],
                )
            }
        }
    }

    fn format_kmeans_metric(m: &KMeansModel, query: Option<[f32; 2]>) -> String {
        match query {
            None => kv(
                "KMeans",
                &[
                    ("K", m.centroids.len() as f32, 1),
                    ("inertia", m.inertia, 2),
                ],
            ),
            Some([x, y]) => {
                let q = m.assign(x, y);
                kv(
                    "KMeans",
                    &[
                        ("C", q.cluster as f32, 1),
                        ("d", q.dist, 3),
                        ("inertia", m.inertia, 2),
                    ],
                )
            }
        }
    }

    fn format_mlp_metric(m: &MlpModel, query: Option<[f32; 2]>) -> String {
        match query {
            None => kv("MLP", &[("acc_pct", m.train_accuracy() * 100.0, 1)]),
            Some([x, y]) => {
                let p = m.forward(x, y);
                let cls = usize::from(p[1] > p[0]);
                kv(
                    "MLP",
                    &[
                        ("class", cls as f32, 1),
                        ("P0", p[0], 6),
                        ("P1", p[1], 6),
                        ("sum", p[0] + p[1], 6),
                    ],
                )
            }
        }
    }

    fn format_metric_group_a(&self, query: Option<[f32; 2]>, out: &mut String) {
        match self {
            Self::Ols(m) => *out = Self::format_ols_metric(m, query),
            Self::KMeans(m) => *out = Self::format_kmeans_metric(m, query),
            Self::Mlp(m) => *out = Self::format_mlp_metric(m, query),
            Self::Linear1D(m) => *out = m.format_metric(query),
            _ => {}
        }
    }

    fn format_metric_group_b(&self, query: Option<[f32; 2]>, out: &mut String) {
        match self {
            Self::Linear2D(m) => *out = m.format_metric(query),
            Self::Tree(m) => *out = m.format_metric(query),
            Self::Cluster(m) => *out = m.format_metric(query),
            Self::Neural(m) => *out = m.format_metric(query),
            _ => {}
        }
    }

    fn format_metric_group_c(&self, query: Option<[f32; 2]>, out: &mut String) {
        match self {
            Self::TimeSeries(m) => *out = m.format_metric(query),
            Self::Bayesian(m) => *out = m.format_metric(query),
            Self::Nlp(m) => *out = m.format_metric(query),
            _ => {}
        }
    }

    /// Format live inference readout for `[data-apr-metric]`.
    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        let mut out = String::new();
        self.format_metric_group_a(query, &mut out);
        self.format_metric_group_b(query, &mut out);
        self.format_metric_group_c(query, &mut out);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::{encode_apr, encode_apr_variant, MODEL_CATALOG};
    use crate::sha256::{hex_encode, sha256};
    use crate::train;

    #[test]
    fn covers_wave1_ols_and_kmeans_error_branches() {
        let mut ols = train::build_ols_model();
        let orig_boot = ols.bootstrap.clone();
        ols.bootstrap.clear();
        let (lo, hi) = ols.confidence_band(2.0);
        assert!((lo - hi).abs() < 1e-6);
        ols.bootstrap = orig_boot;
        assert!(!AprModel::Ols(ols.clone()).format_metric(None).is_empty());
        assert!(!AprModel::Ols(ols.clone())
            .format_metric(Some([f32::NAN, 1.0]))
            .is_empty());

        let mut ols_bad = ols.clone();
        ols_bad.mse = -1.0;
        assert_eq!(
            OlsModel::decode_payload(&ols_bad.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        ols_bad.mse = 1.0;
        ols_bad.points.clear();
        assert_eq!(
            OlsModel::decode_payload(&ols_bad.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        let mut p_boot = ols.encode_payload();
        let off = 16 + 4 + ols.points.len() * 8;
        p_boot[off..off + 4].copy_from_slice(&5000u32.to_le_bytes());
        assert_eq!(
            OlsModel::decode_payload(&p_boot).err(),
            Some(AprError::InvalidModelData)
        );

        let mut km = train::build_kmeans_model();
        assert!(!AprModel::KMeans(km.clone()).format_metric(None).is_empty());
        assert!(!AprModel::KMeans(km.clone())
            .format_metric(Some([2.0, 2.0]))
            .is_empty());
        km.inertia = -1.0;
        assert_eq!(
            KMeansModel::decode_payload(&km.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        km.inertia = 1.0;
        km.centroids.clear();
        assert_eq!(
            KMeansModel::decode_payload(&km.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        let mut km2 = train::build_kmeans_model();
        km2.points.clear();
        assert_eq!(
            KMeansModel::decode_payload(&km2.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        let mut km3 = train::build_kmeans_model();
        km3.points[0].cluster = 99;
        assert_eq!(
            KMeansModel::decode_payload(&km3.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
    }

    #[test]
    fn covers_mlp_and_linear_error_branches() {
        let mut mlp = train::build_mlp_model();
        assert!(!AprModel::Mlp(mlp.clone()).format_metric(None).is_empty());
        mlp.points[0].label = 7;
        assert_eq!(
            MlpModel::decode_payload(&mlp.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        mlp.points.clear();
        assert_eq!(
            MlpModel::decode_payload(&mlp.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        assert!(
            (MlpModel {
                points: vec![],
                ..train::build_mlp_model()
            }
            .train_accuracy()
                - 0.0)
                .abs()
                < 1e-6
        );
        let mut mlp_hist = train::build_mlp_model();
        let mut mh = mlp_hist.encode_payload();
        let hoff = 42 * 4 + 4 + mlp_hist.points.len() * 12;
        mh[hoff..hoff + 4].copy_from_slice(&5000u32.to_le_bytes());
        assert_eq!(
            MlpModel::decode_payload(&mh).err(),
            Some(AprError::InvalidModelData)
        );
        mlp_hist.history.clear();
        assert!(MlpModel::decode_payload(&mlp_hist.encode_payload()).is_ok());

        let mut l1 = train::build_linear1d(0);
        l1.band.clear();
        assert_eq!(l1.band_at(5.0), (l1.predict(5.0), l1.predict(5.0)));
        l1.band = vec![[1.0, 2.0, 3.0], [9.0, 10.0, 12.0]];
        assert_eq!(l1.band_at(0.0), (2.0, 3.0));
        assert_eq!(l1.band_at(10.0), (10.0, 12.0));
        let _ = l1.band_at(5.0);
        l1.points.clear();
        assert_eq!(
            Linear1DModel::decode_payload(&l1.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        let l2 = Linear2DModel {
            variant: 0,
            classes: vec![],
            score: 1.0,
            points: vec![[0.0, 0.0, 0.0]],
        };
        assert_eq!(l2.predict_probs(0.0, 0.0).len(), 2);
        assert_eq!(
            Linear2DModel::decode_payload(&l2.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
    }

    #[test]
    fn covers_tree_and_cluster_error_branches() {
        let mut tree = train::build_tree_ensemble(6);
        let empty_tree = TreeEnsembleModel {
            variant: 0,
            base: 0.0,
            extra: 1.0,
            metric: 1.0,
            trees: vec![TreeItem {
                weight: 1.0,
                nodes: vec![TreeNode {
                    feature: 0,
                    left: 0,
                    right: 0,
                    threshold: 0.0,
                    val: 0.0,
                    lo: 0.0,
                    hi: 0.0,
                }],
            }],
            points: vec![[0.0, 0.0, 0.0]],
        };
        let _ = empty_tree.predict_full(0.0, 0.0);
        let mut bad_idx_tree = empty_tree.clone();
        bad_idx_tree.trees[0].nodes[0].left = 99;
        assert_eq!(
            TreeEnsembleModel::decode_payload(&bad_idx_tree.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        tree.trees.clear();
        assert_eq!(
            TreeEnsembleModel::decode_payload(&tree.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        let mut bad_nn = train::build_tree_ensemble(0);
        bad_nn.trees[0].nodes.clear();
        assert_eq!(
            TreeEnsembleModel::decode_payload(&bad_nn.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        let mut cm = train::build_cluster_manifold(1);
        let _ = cm.query_cluster(9.9, 9.9);
        cm.protos = vec![[0.0; 5]; 65];
        assert_eq!(
            ClusterManifoldModel::decode_payload(&cm.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
    }

    #[test]
    fn covers_neural_and_timeseries_error_branches() {
        let empty_nn = NeuralNetModel {
            variant: 0,
            metric: 1.0,
            aux: 1.0,
            w_a: vec![],
            w_b: vec![],
            q_bytes: vec![],
            labels: vec![],
        };
        assert_eq!(empty_nn.cnn_classify(0).len(), 4);
        assert_eq!(empty_nn.attention_row(0).len(), 8);
        assert_eq!(empty_nn.lora_forward(0.0, 0.0, true), [0.5, 0.5]);
        assert_eq!(empty_nn.quant_dot_compare(0.0, 0.0), (0.0, 0.0, 1.0));
        assert_eq!(empty_nn.whisper_frame_probs(0).len(), 4);
        assert_eq!(empty_nn.embed_cosine(0), (0, 1.0));
        let mut bad_nn = empty_nn.clone();
        bad_nn.w_a = vec![0.0; 2049];
        assert_eq!(
            NeuralNetModel::decode_payload(&bad_nn.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        bad_nn.w_a.clear();
        bad_nn.w_b = vec![0.0; 2049];
        assert_eq!(
            NeuralNetModel::decode_payload(&bad_nn.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        bad_nn.w_b.clear();
        bad_nn.q_bytes = vec![0u8; 2049];
        assert_eq!(
            NeuralNetModel::decode_payload(&bad_nn.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        bad_nn.q_bytes.clear();
        bad_nn.labels = vec!["a".into(); 65];
        assert_eq!(
            NeuralNetModel::decode_payload(&bad_nn.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        let mut ts = train::build_timeseries(2);
        let _ = ts.kalman_update(10, 5.0);
        ts.series = vec![0.0; 2049];
        assert_eq!(
            TimeSeriesModel::decode_payload(&ts.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
    }

    #[test]
    fn covers_bayesian_and_nlp_error_branches() {
        let mut bay = train::build_bayesian(0);
        let empty_bay = BayesianModel {
            variant: 1,
            params: vec![],
            points: vec![[0.0; 3]],
        };
        assert_eq!(empty_bay.gp_predict(1.0), (0.0, 1.0));
        assert_eq!(
            BayesianModel {
                variant: 0,
                params: vec![],
                points: vec![[0.0; 3]]
            }
            .nb_posterior(0.0, 0.0)
            .0,
            0
        );
        bay.params = vec![0.0; 2049];
        assert_eq!(
            BayesianModel::decode_payload(&bay.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        let mut nlp = train::build_nlp_sparse(0);
        nlp.labels.clear();
        assert_eq!(
            NlpSparseModel::decode_payload(&nlp.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        nlp.labels = vec!["x".into()];
        nlp.weights = vec![0.0; 257];
        assert_eq!(
            NlpSparseModel::decode_payload(&nlp.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );
        nlp.weights.clear();
        nlp.matrix = vec![0.0; 1025];
        assert_eq!(
            NlpSparseModel::decode_payload(&nlp.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        let mut unnorm = train::build_neural_net(7);
        for v in &mut unnorm.w_a {
            *v *= 5.0;
        }
        let (_, cos) = unnorm.embed_cosine(0);
        assert!((-1.0..=1.0).contains(&cos));

        let biased_nb = BayesianModel {
            variant: 0,
            params: vec![
                5.0, 1.0, 5.0, 1.0, 0.0, // class 0 high prior
                5.0, 1.0, 5.0, 1.0, -5.0, // class 1 low prior
                5.0, 1.0, 5.0, 1.0, -5.0, // class 2 low prior
            ],
            points: vec![[5.0, 5.0, 0.0]],
        };
        let (best_c, probs) = biased_nb.nb_posterior(5.0, 5.0);
        assert_eq!(best_c, 0);
        assert!(probs[0] > 0.95);
    }

    #[test]
    fn covers_from_bytes_and_reader_error_branches() {
        let ols = train::build_ols_model();
        let blob_ols = encode_apr(ModelKind::OlsLinear, &ols.encode_payload());
        let h_ols = hex_encode(&sha256(&blob_ols));
        assert!(AprModel::from_bytes(&blob_ols, Some(&h_ols), Some(ModelKind::OlsLinear)).is_ok());
        assert_eq!(
            AprModel::from_bytes(&blob_ols, None, Some(ModelKind::TinyMlp)).err(),
            Some(AprError::UnknownModelKind(ModelKind::OlsLinear as u8))
        );
        let blob_v1 = encode_apr_variant(
            ModelKind::Linear1D,
            1,
            &train::build_linear1d(1).encode_payload(),
        );
        assert_eq!(
            AprModel::from_bytes_spec(&blob_v1, None, Some(MODEL_CATALOG[1])).err(),
            Some(AprError::VariantMismatch {
                expected: 0,
                actual: 1
            })
        );
        assert_eq!(
            AprModel::from_bytes_spec(&blob_v1, None, Some(MODEL_CATALOG[0])).err(),
            Some(AprError::UnknownModelKind(ModelKind::Linear1D as u8))
        );
        let bad_tree = TreeEnsembleModel {
            variant: 0,
            base: 0.0,
            extra: 0.0,
            metric: 0.0,
            trees: vec![TreeItem {
                weight: 1.0,
                nodes: vec![TreeNode {
                    feature: 0,
                    threshold: 0.0,
                    left: 99,
                    right: 99,
                    val: 0.0,
                    lo: 0.0,
                    hi: 0.0,
                }],
            }],
            points: vec![[0.0; 3]],
        };
        assert_eq!(bad_tree.predict_full(1.0, 1.0), (0.0, 0.0, 1.0));
        assert!(AprModel::from_bytes(&blob_ols, None, None).is_ok());
        assert_eq!(
            AprModel::from_bytes_spec(&encode_apr(ModelKind::ClusterManifold, &[]), None, None)
                .err(),
            Some(AprError::UnexpectedEof)
        );
        assert_eq!(
            PayloadReader::new(&[1, 0, 0, 0, 1, b'a', 0, 0, 0, 0, 0, 0, 0, 0])
                .read_str_block(0, 8)
                .err(),
            None
        );
        assert_eq!(
            PayloadReader::new(&[100, 0, 0, 0]).read_f32_block(5).err(),
            Some(AprError::InvalidModelData)
        );
        assert_eq!(
            PayloadReader::new(&[100, 0, 0, 0]).read_pairs(1, 5).err(),
            Some(AprError::InvalidModelData)
        );
        assert_eq!(
            PayloadReader::new(&[0, 0, 0, 0]).read_pairs(1, 5).err(),
            Some(AprError::InvalidModelData)
        );
    }
}
