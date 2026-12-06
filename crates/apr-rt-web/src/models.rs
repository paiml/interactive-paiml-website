//! Model definitions, binary payload codecs, and pure-Rust live inference.

use crate::format::{decode_apr, push_f32, push_u32, AprError, ModelKind, PayloadReader};

#[cfg(not(target_arch = "wasm32"))]
use crate::format::encode_apr;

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
        vals.sort_by(|a, b| a.total_cmp(b));
        let lo = vals[(vals.len() * 25) / 1000];
        let hi = vals[((vals.len() * 975) / 1000).min(vals.len() - 1)];
        (lo, hi)
    }

    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        push_f32(&mut out, self.w);
        push_f32(&mut out, self.b);
        push_f32(&mut out, self.r2);
        push_f32(&mut out, self.mse);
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
        let w = r.read_f32()?;
        let b = r.read_f32()?;
        let r2 = r.read_f32()?;
        let mse = r.read_f32()?;
        if mse < 0.0 {
            return Err(AprError::InvalidModelData);
        }
        let n_points = r.read_u32()? as usize;
        if n_points == 0 || n_points > 4096 {
            return Err(AprError::InvalidModelData);
        }
        let mut points = Vec::with_capacity(n_points);
        for _ in 0..n_points {
            points.push([r.read_f32()?, r.read_f32()?]);
        }
        let n_boot = r.read_u32()? as usize;
        if n_boot > 4096 {
            return Err(AprError::InvalidModelData);
        }
        let mut bootstrap = Vec::with_capacity(n_boot);
        for _ in 0..n_boot {
            bootstrap.push([r.read_f32()?, r.read_f32()?]);
        }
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

/// Trained 2D 3-cluster K-Means Lloyd model.
#[derive(Debug, Clone)]
pub struct KMeansModel {
    pub centroids: Vec<[f32; 2]>,
    pub inertia: f32,
    pub points: Vec<KMeansPoint>,
    pub grid_dim: u32,
    pub margin_grid: Vec<f32>,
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
            let dx = x - cx;
            let dy = y - cy;
            let d2 = dx * dx + dy * dy;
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
        push_u32(&mut out, self.grid_dim);
        for &m in &self.margin_grid {
            push_f32(&mut out, m);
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
        let grid_dim = r.read_u32()?;
        if grid_dim == 0 || grid_dim > 128 {
            return Err(AprError::InvalidModelData);
        }
        let grid_len = (grid_dim as usize) * (grid_dim as usize);
        let margin_grid = r.read_f32_vec(grid_len)?;
        r.finish()?;
        Ok(Self {
            centroids,
            inertia,
            points,
            grid_dim,
            margin_grid,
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
            let z = self.w1[j * 2] * x + self.w1[j * 2 + 1] * y + self.b1[j];
            *hj = z.tanh();
        }
        let mut logits = self.b2;
        for (c, logit) in logits.iter_mut().enumerate() {
            let mut sum = *logit;
            for (j, &hj) in h.iter().enumerate() {
                sum += self.w2[c * 8 + j] * hj;
            }
            *logit = sum;
        }
        let max_l = logits[0].max(logits[1]);
        let e0 = (logits[0] - max_l).exp();
        let e1 = (logits[1] - max_l).exp();
        let denom = e0 + e1;
        [e0 / denom, e1 / denom]
    }

    /// Compute accuracy across stored training points.
    pub fn train_accuracy(&self) -> f32 {
        if self.points.is_empty() {
            return 0.0;
        }
        let correct = self
            .points
            .iter()
            .filter(|p| {
                let probs = self.forward(p.x, p.y);
                let pred = if probs[1] > probs[0] { 1 } else { 0 };
                pred == p.label
            })
            .count();
        correct as f32 / self.points.len() as f32
    }

    pub fn encode_payload(&self) -> Vec<u8> {
        let mut out = Vec::new();
        for &v in &self.w1 {
            push_f32(&mut out, v);
        }
        for &v in &self.b1 {
            push_f32(&mut out, v);
        }
        for &v in &self.w2 {
            push_f32(&mut out, v);
        }
        for &v in &self.b2 {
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

        let mut w1 = [0.0f32; 16];
        let mut b1 = [0.0f32; 8];
        let mut w2 = [0.0f32; 16];
        let mut b2 = [0.0f32; 2];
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

/// Unified decoded `APR1` model ready for live browser inference.
#[derive(Debug, Clone)]
pub enum AprModel {
    Ols(OlsModel),
    KMeans(KMeansModel),
    Mlp(MlpModel),
}

impl AprModel {
    /// Verify SHA-256 integrity and decode an `.apr` byte buffer.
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
        match header.model_kind {
            ModelKind::OlsLinear => Ok(Self::Ols(OlsModel::decode_payload(payload)?)),
            ModelKind::KMeansLloyd => Ok(Self::KMeans(KMeansModel::decode_payload(payload)?)),
            ModelKind::TinyMlp => Ok(Self::Mlp(MlpModel::decode_payload(payload)?)),
        }
    }

    /// Format live inference readout for `[data-apr-metric]`.
    pub fn format_metric(&self, query: Option<[f32; 2]>) -> String {
        match (self, query) {
            (Self::Ols(m), None) => format!(
                "y = {:.3}x + {:.3} | R2 = {:.4} | MSE = {:.4} | click canvas to predict",
                m.w, m.b, m.r2, m.mse
            ),
            (Self::Ols(m), Some([x, y])) => {
                let q = m.predict_query(x, y);
                format!(
                    "x={:.2} y_hat={:.3} resid={:+.3} | R2={:.4} MSE={:.4}",
                    q.x, q.y_hat, q.residual, m.r2, m.mse
                )
            }
            (Self::KMeans(m), None) => format!(
                "K={} | inertia = {:.2} | n = {} | click canvas to classify",
                m.centroids.len(),
                m.inertia,
                m.points.len()
            ),
            (Self::KMeans(m), Some([x, y])) => {
                let q = m.assign(x, y);
                format!(
                    "query=({:.2}, {:.2}) -> C{} (d={:.3}) | inertia={:.2}",
                    q.x, q.y, q.cluster, q.dist, m.inertia
                )
            }
            (Self::Mlp(m), None) => format!(
                "2->8(tanh)->2(softmax) | acc = {:.1}% | click canvas to score",
                m.train_accuracy() * 100.0
            ),
            (Self::Mlp(m), Some([x, y])) => {
                let p = m.forward(x, y);
                let sum = p[0] + p[1];
                let cls = if p[1] > p[0] { 1 } else { 0 };
                format!(
                    "({:.2}, {:.2}) -> class {} | P0={:.6} P1={:.6} sum={:.6}",
                    x, y, cls, p[0], p[1], sum
                )
            }
        }
    }
}

// ============================================================================
// Deterministic model training & `.apr` generation (native only, excluded from WASM)
// ============================================================================

#[cfg(not(target_arch = "wasm32"))]
pub mod train {
    use super::*;

    struct XorShift64(u64);

    impl XorShift64 {
        fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            self.0 = x;
            x
        }

        fn next_f32(&mut self) -> f32 {
            (self.next_u64() >> 40) as f32 / (1u32 << 24) as f32
        }

        /// Approximate zero-mean unit-variance Gaussian via Irwin-Hall (sum of 12 uniforms - 6).
        fn next_normal(&mut self) -> f32 {
            let mut s = 0.0f32;
            for _ in 0..12 {
                s += self.next_f32();
            }
            s - 6.0
        }
    }

    fn fit_ols_slice(pts: &[[f32; 2]]) -> (f32, f32) {
        let n = pts.len() as f32;
        let mx = pts.iter().map(|p| p[0]).sum::<f32>() / n;
        let my = pts.iter().map(|p| p[1]).sum::<f32>() / n;
        let mut num = 0.0f32;
        let mut den = 0.0f32;
        for &[x, y] in pts {
            let dx = x - mx;
            num += dx * (y - my);
            den += dx * dx;
        }
        let w = if den.abs() > 1e-9 { num / den } else { 0.0 };
        let b = my - w * mx;
        (w, b)
    }

    pub fn build_ols_model() -> OlsModel {
        let mut rng = XorShift64(0x5EED_0150_A1B2_C3D4);
        let mut points = Vec::with_capacity(40);
        for i in 0..40 {
            let x = 0.6 + (i as f32) * (8.8 / 39.0);
            let y = 1.65 * x + 1.35 + rng.next_normal() * 1.15;
            points.push([x, y]);
        }

        let (w, b) = fit_ols_slice(&points);
        let mean_y = points.iter().map(|p| p[1]).sum::<f32>() / points.len() as f32;
        let mut ss_res = 0.0f32;
        let mut ss_tot = 0.0f32;
        for &[x, y] in &points {
            let e = y - (w * x + b);
            ss_res += e * e;
            let d = y - mean_y;
            ss_tot += d * d;
        }
        let mse = ss_res / points.len() as f32;
        let r2 = 1.0 - (ss_res / ss_tot);

        let mut bootstrap = Vec::with_capacity(640);
        let mut sample = Vec::with_capacity(points.len());
        for _ in 0..640 {
            sample.clear();
            for _ in 0..points.len() {
                let idx = (rng.next_u64() as usize) % points.len();
                sample.push(points[idx]);
            }
            let (bw, bb) = fit_ols_slice(&sample);
            bootstrap.push([bw, bb]);
        }

        OlsModel {
            w,
            b,
            r2,
            mse,
            points,
            bootstrap,
        }
    }

    fn nearest_centroid(x: f32, y: f32, centroids: &[[f32; 2]]) -> (usize, f32) {
        let mut best = 0usize;
        let mut best_d2 = f32::INFINITY;
        for (i, &[cx, cy]) in centroids.iter().enumerate() {
            let d2 = (x - cx) * (x - cx) + (y - cy) * (y - cy);
            if d2 < best_d2 {
                best_d2 = d2;
                best = i;
            }
        }
        (best, best_d2)
    }

    pub fn build_kmeans_model() -> KMeansModel {
        let mut rng = XorShift64(0x5EED_4EAA_1107_D00D);
        let true_centers = [[2.4f32, 2.7], [7.5, 2.9], [5.0, 7.6]];
        let mut raw = Vec::with_capacity(60);
        for (c_idx, &[cx, cy]) in true_centers.iter().enumerate() {
            for _ in 0..20 {
                let x = (cx + rng.next_normal() * 0.85).clamp(0.4, 9.6);
                let y = (cy + rng.next_normal() * 0.85).clamp(0.4, 9.6);
                raw.push((x, y, c_idx as u32));
            }
        }

        let mut centroids = vec![[1.5f32, 1.5], [8.5, 2.0], [5.0, 8.5]];
        let mut assigns = vec![0usize; raw.len()];

        for _ in 0..30 {
            for (i, &(x, y, _)) in raw.iter().enumerate() {
                assigns[i] = nearest_centroid(x, y, &centroids).0;
            }
            let mut sums = [[0.0f32; 2]; 3];
            let mut counts = [0u32; 3];
            for (&(x, y, _), &a) in raw.iter().zip(&assigns) {
                sums[a][0] += x;
                sums[a][1] += y;
                counts[a] += 1;
            }
            for c in 0..3 {
                if counts[c] > 0 {
                    centroids[c] = [sums[c][0] / counts[c] as f32, sums[c][1] / counts[c] as f32];
                }
            }
        }

        let mut inertia = 0.0f32;
        let mut points = Vec::with_capacity(raw.len());
        for &(x, y, _) in &raw {
            let (c, d2) = nearest_centroid(x, y, &centroids);
            inertia += d2;
            points.push(KMeansPoint {
                x,
                y,
                cluster: c as u32,
            });
        }

        let grid_dim = 36u32;
        let mut margin_grid = Vec::with_capacity((grid_dim * grid_dim) as usize);
        for gy in 0..grid_dim {
            let y = (gy as f32 + 0.5) * (10.0 / grid_dim as f32);
            for gx in 0..grid_dim {
                let x = (gx as f32 + 0.5) * (10.0 / grid_dim as f32);
                let mut dists: Vec<f32> = centroids
                    .iter()
                    .map(|&[cx, cy]| ((x - cx).powi(2) + (y - cy).powi(2)).sqrt())
                    .collect();
                dists.sort_by(|a, b| a.total_cmp(b));
                margin_grid.push(dists[1] - dists[0]);
            }
        }

        KMeansModel {
            centroids,
            inertia,
            points,
            grid_dim,
            margin_grid,
        }
    }

    struct MlpGrads {
        gw1: [f32; 16],
        gb1: [f32; 8],
        gw2: [f32; 16],
        gb2: [f32; 2],
    }

    fn mlp_accum_sample(model: &MlpModel, p: &MlpPoint, g: &mut MlpGrads) -> (f32, u32) {
        let mut h = [0.0f32; 8];
        for (j, hj) in h.iter_mut().enumerate() {
            let z = model.w1[j * 2] * p.x + model.w1[j * 2 + 1] * p.y + model.b1[j];
            *hj = z.tanh();
        }
        let probs = model.forward(p.x, p.y);
        let pred = u32::from(probs[1] > probs[0]);
        let hit = u32::from(pred == p.label);
        let loss = -(probs[p.label as usize].max(1e-7)).ln();

        let dz2 = [
            probs[0] - if p.label == 0 { 1.0 } else { 0.0 },
            probs[1] - if p.label == 1 { 1.0 } else { 0.0 },
        ];
        g.gb2[0] += dz2[0];
        g.gb2[1] += dz2[1];

        for (j, &hj) in h.iter().enumerate() {
            g.gw2[j] += dz2[0] * hj;
            g.gw2[8 + j] += dz2[1] * hj;
            let dh = dz2[0] * model.w2[j] + dz2[1] * model.w2[8 + j];
            let dz1 = dh * (1.0 - hj * hj);
            g.gb1[j] += dz1;
            g.gw1[j * 2] += dz1 * p.x;
            g.gw1[j * 2 + 1] += dz1 * p.y;
        }
        (loss, hit)
    }

    fn mlp_train_epoch(model: &mut MlpModel, points: &[MlpPoint], lr: f32) -> [f32; 2] {
        let mut g = MlpGrads {
            gw1: [0.0; 16],
            gb1: [0.0; 8],
            gw2: [0.0; 16],
            gb2: [0.0; 2],
        };
        let mut loss = 0.0f32;
        let mut correct = 0u32;
        for p in points {
            let (l, hit) = mlp_accum_sample(model, p, &mut g);
            loss += l;
            correct += hit;
        }
        let step = lr / points.len() as f32;
        for i in 0..16 {
            model.w1[i] -= step * g.gw1[i];
            model.w2[i] -= step * g.gw2[i];
        }
        for (b, &gb) in model.b1.iter_mut().zip(&g.gb1) {
            *b -= step * gb;
        }
        for (b, &gb) in model.b2.iter_mut().zip(&g.gb2) {
            *b -= step * gb;
        }
        let inv_n = 1.0 / points.len() as f32;
        [loss * inv_n, correct as f32 * inv_n]
    }

    pub fn build_mlp_model() -> MlpModel {
        let mut rng = XorShift64(0x5EED_A1F0_2026_CAFE);
        let centers = [
            (-1.05f32, -1.05f32, 0u32),
            (1.05, 1.05, 0),
            (-1.05, 1.05, 1),
            (1.05, -1.05, 1),
        ];
        let mut points = Vec::with_capacity(80);
        for &(cx, cy, label) in &centers {
            for _ in 0..20 {
                let x = (cx + rng.next_normal() * 0.36).clamp(-1.95, 1.95);
                let y = (cy + rng.next_normal() * 0.36).clamp(-1.95, 1.95);
                points.push(MlpPoint { x, y, label });
            }
        }

        let mut model = MlpModel {
            w1: [0.0; 16],
            b1: [0.0; 8],
            w2: [0.0; 16],
            b2: [0.0; 2],
            points: points.clone(),
            history: Vec::with_capacity(600),
        };
        for w in &mut model.w1 {
            *w = rng.next_normal() * 0.7;
        }
        for b in &mut model.b1 {
            *b = rng.next_normal() * 0.2;
        }
        for w in &mut model.w2 {
            *w = rng.next_normal() * 0.5;
        }

        for _ in 0..600 {
            let stats = mlp_train_epoch(&mut model, &points, 0.12);
            model.history.push(stats);
        }

        model
    }

    pub fn generate_all_blobs() -> [(&'static str, Vec<u8>); 3] {
        let ols = build_ols_model();
        let kmeans = build_kmeans_model();
        let mlp = build_mlp_model();
        [
            (
                "ols-regression.apr",
                encode_apr(ModelKind::OlsLinear, &ols.encode_payload()),
            ),
            (
                "kmeans-lloyd.apr",
                encode_apr(ModelKind::KMeansLloyd, &kmeans.encode_payload()),
            ),
            (
                "mlp-classifier.apr",
                encode_apr(ModelKind::TinyMlp, &mlp.encode_payload()),
            ),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sha256::{hex_encode, sha256};

    #[test]
    fn ols_roundtrip_and_inference() {
        let model = train::build_ols_model();
        assert!(
            model.r2 > 0.90,
            "expected strong OLS fit, got R2={}",
            model.r2
        );
        let blob = crate::format::encode_apr(ModelKind::OlsLinear, &model.encode_payload());
        assert!(
            (5_000..=20_000).contains(&blob.len()),
            "OLS blob size {} outside 5-20 KB",
            blob.len()
        );
        let hash = hex_encode(&sha256(&blob));
        let decoded = AprModel::from_bytes(&blob, Some(&hash), Some(ModelKind::OlsLinear))
            .expect("decode OLS");
        match decoded {
            AprModel::Ols(m) => {
                assert_eq!(m.points.len(), 40);
                let q = m.predict_query(5.0, 10.0);
                assert!((q.y_hat - (m.w * 5.0 + m.b)).abs() < 1e-5);
                let (lo, hi) = m.confidence_band(5.0);
                assert!(lo <= hi);
            }
            _ => panic!("expected Ols"),
        }
    }

    #[test]
    fn kmeans_roundtrip_and_assignment() {
        let model = train::build_kmeans_model();
        assert_eq!(model.centroids.len(), 3);
        assert_eq!(model.points.len(), 60);
        let blob = crate::format::encode_apr(ModelKind::KMeansLloyd, &model.encode_payload());
        assert!(
            (5_000..=20_000).contains(&blob.len()),
            "KMeans blob size {} outside 5-20 KB",
            blob.len()
        );
        let hash = hex_encode(&sha256(&blob));
        let decoded = AprModel::from_bytes(&blob, Some(&hash), Some(ModelKind::KMeansLloyd))
            .expect("decode KMeans");
        match decoded {
            AprModel::KMeans(m) => {
                let q = m.assign(m.centroids[1][0], m.centroids[1][1]);
                assert_eq!(q.cluster, 1);
                assert!(q.dist < 1e-5);
            }
            _ => panic!("expected KMeans"),
        }
    }

    #[test]
    fn mlp_roundtrip_and_softmax_sums_to_one() {
        let model = train::build_mlp_model();
        let acc = model.train_accuracy();
        assert!(acc >= 0.92, "expected MLP XOR accuracy >= 92%, got {acc}");
        let blob = crate::format::encode_apr(ModelKind::TinyMlp, &model.encode_payload());
        assert!(
            (5_000..=20_000).contains(&blob.len()),
            "MLP blob size {} outside 5-20 KB",
            blob.len()
        );
        let hash = hex_encode(&sha256(&blob));
        let decoded =
            AprModel::from_bytes(&blob, Some(&hash), Some(ModelKind::TinyMlp)).expect("decode MLP");
        match decoded {
            AprModel::Mlp(m) => {
                for &(x, y) in &[
                    (-1.0, -1.0),
                    (1.0, 1.0),
                    (-1.0, 1.0),
                    (1.0, -1.0),
                    (0.0, 0.0),
                ] {
                    let p = m.forward(x, y);
                    let sum = p[0] + p[1];
                    assert!((sum - 1.0).abs() < 1e-6, "softmax sum={sum}");
                }
                let metric = AprModel::Mlp(m).format_metric(Some([1.0, -1.0]));
                assert!(metric.contains("sum=1.000000"), "metric was: {metric}");
            }
            _ => panic!("expected Mlp"),
        }
    }

    #[test]
    fn rejects_trailing_bytes_and_invalid_invariants() {
        let mut ols = train::build_ols_model();
        let mut payload = ols.encode_payload();
        payload.push(0xAA);
        assert_eq!(
            OlsModel::decode_payload(&payload).err(),
            Some(AprError::TrailingBytes)
        );

        ols.mse = -0.1;
        assert_eq!(
            OlsModel::decode_payload(&ols.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        let mut km = train::build_kmeans_model();
        let mut km_payload = km.encode_payload();
        km_payload.push(0xBB);
        assert_eq!(
            KMeansModel::decode_payload(&km_payload).err(),
            Some(AprError::TrailingBytes)
        );

        km.inertia = -1.0;
        assert_eq!(
            KMeansModel::decode_payload(&km.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        km.inertia = 1.0;
        km.grid_dim = 0;
        km.margin_grid.clear();
        assert_eq!(
            KMeansModel::decode_payload(&km.encode_payload()).err(),
            Some(AprError::InvalidModelData)
        );

        let mlp = train::build_mlp_model();
        let mut mlp_payload = mlp.encode_payload();
        mlp_payload.push(0xCC);
        assert_eq!(
            MlpModel::decode_payload(&mlp_payload).err(),
            Some(AprError::TrailingBytes)
        );
    }
}
