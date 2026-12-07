//! Deterministic model training and `APR1` blob synthesis for all 55 models.
//! Compiled only on native hosts (`cfg(not(target_arch = "wasm32"))`).

use crate::format::{encode_apr_variant, ModelKind, MODEL_CATALOG};
use crate::models::{
    BayesianModel, ClusterManifoldModel, KMeansModel, KMeansPoint, Linear1DModel, Linear2DModel,
    MlpModel, MlpPoint, NeuralNetModel, NlpSparseModel, OlsModel, TimeSeriesModel,
    TreeEnsembleModel, TreeItem, TreeNode,
};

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
    let (mut num, mut den) = (0.0f32, 0.0f32);
    for &[x, y] in pts {
        let dx = x - mx;
        num += dx * (y - my);
        den += dx * dx;
    }
    let w = if den.abs() > 1e-9 { num / den } else { 0.0 };
    (w, my - w * mx)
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
    let (mut ss_res, mut ss_tot) = (0.0f32, 0.0f32);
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
    KMeansModel {
        centroids,
        inertia,
        points,
    }
}

fn roc_auc_binary(pairs: &[(f32, bool)]) -> f32 {
    let mut pos = Vec::new();
    let mut neg = Vec::new();
    for &(s, is_pos) in pairs {
        if is_pos {
            pos.push(s);
        } else {
            neg.push(s);
        }
    }
    let total = pos.len() * neg.len();
    if total == 0 {
        return 0.5;
    }
    let mut concordant = 0.0f32;
    for &p in &pos {
        for &n in &neg {
            if p > n {
                concordant += 1.0;
            } else if (p - n).abs() <= 1e-7 {
                concordant += 0.5;
            }
        }
    }
    concordant / total as f32
}

fn point_silhouette(i: usize, valid: &[[f32; 3]]) -> Option<f32> {
    let [xi, yi, li] = valid[i];
    let (mut same_sum, mut same_cnt) = (0.0f32, 0usize);
    let (mut other_sums, mut other_cnts) = ([0.0f32; 8], [0usize; 8]);
    let ci = (li as usize).min(7);
    for (j, &[xj, yj, lj]) in valid.iter().enumerate() {
        if i == j {
            continue;
        }
        let d = ((xi - xj).powi(2) + (yi - yj).powi(2)).sqrt();
        let cj = (lj as usize).min(7);
        if cj == ci {
            same_sum += d;
            same_cnt += 1;
        } else {
            other_sums[cj] += d;
            other_cnts[cj] += 1;
        }
    }
    let a = if same_cnt > 0 {
        same_sum / same_cnt as f32
    } else {
        0.0
    };
    let mut b = f32::INFINITY;
    for c in 0..8 {
        if other_cnts[c] > 0 {
            b = b.min(other_sums[c] / other_cnts[c] as f32);
        }
    }
    b.is_finite().then(|| (b - a) / a.max(b).max(1e-6))
}

fn silhouette_score(pts: &[[f32; 3]]) -> f32 {
    let valid: Vec<[f32; 3]> = pts.iter().copied().filter(|p| p[2] >= 0.0).collect();
    if valid.len() < 2 {
        return 0.0;
    }
    let (mut sum, mut used) = (0.0f32, 0usize);
    for i in 0..valid.len() {
        if let Some(s) = point_silhouette(i, &valid) {
            sum += s;
            used += 1;
        }
    }
    if used == 0 {
        0.0
    } else {
        sum / used as f32
    }
}

fn series_r2(obs: &[f32], pred: &[f32]) -> f32 {
    let n = obs.len().min(pred.len());
    if n == 0 {
        return 0.0;
    }
    let mean = obs[..n].iter().sum::<f32>() / n as f32;
    let mut sr = 0.0f32;
    let mut st = 0.0f32;
    for i in 0..n {
        let r = obs[i] - pred[i];
        let d = obs[i] - mean;
        sr += r * r;
        st += d * d;
    }
    1.0 - sr / st.max(1e-6)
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
        *hj = (model.w1[j * 2] * p.x + model.w1[j * 2 + 1] * p.y + model.b1[j]).tanh();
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
    let (mut loss, mut correct) = (0.0f32, 0u32);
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

fn r2_score(points: &[[f32; 3]], pred: impl Fn(f32) -> f32) -> f32 {
    let n = points.len().max(1) as f32;
    let my = points.iter().map(|p| p[1]).sum::<f32>() / n;
    let (mut sr, mut st) = (0.0f32, 0.0f32);
    for &[x, y, _] in points {
        let r = y - pred(x);
        sr += r * r;
        let d = y - my;
        st += d * d;
    }
    1.0 - sr / st.max(1e-6)
}

fn make_band(w: f32, b: f32, spread: f32, is_exp: bool) -> Vec<[f32; 3]> {
    (0..=16)
        .map(|i| {
            let x = i as f32 * (10.0 / 16.0);
            let eta = w * x + b;
            let yhat = if is_exp {
                eta.clamp(-4.0, 4.5).exp()
            } else {
                eta
            };
            let half = if is_exp {
                yhat.sqrt() * 1.2
            } else {
                spread * (1.0 + 0.04 * (x - 5.0).powi(2))
            };
            [x, (yhat - half).max(0.0), yhat + half]
        })
        .collect()
}

fn fit_ridge_lasso_1d(points: &[[f32; 3]], variant: u8) -> (f32, f32, f32, f32) {
    let n = points.len() as f32;
    let mx = points.iter().map(|p| p[0]).sum::<f32>() / n;
    let my = points.iter().map(|p| p[1]).sum::<f32>() / n;
    let (l1, l2) = match variant {
        0 => (0.0f32, 2.5f32),
        1 => (0.45f32, 0.0f32),
        _ => (0.25f32, 1.2f32),
    };
    let (mut num, mut den) = (0.0f32, l2);
    for &[x, y, _] in points {
        let dx = x - mx;
        num += dx * (y - my);
        den += dx * dx;
    }
    let w = if variant == 0 {
        num / den
    } else {
        (num.abs() - n * l1 * 0.5).max(0.0) * num.signum() / den
    };
    (
        w,
        my - w * mx,
        if variant == 0 { l2 } else { l1 },
        if variant == 0 { 0.0 } else { l2 },
    )
}

fn fit_poisson_irls(points: &[[f32; 3]]) -> (f32, f32, f32, f32) {
    let (mut w, mut b) = (0.20f32, 0.70f32);
    for _ in 0..12 {
        let (mut g0, mut g1, mut h00, mut h01, mut h11) = (0.0, 0.0, 1e-4, 0.0, 1e-4);
        for &[x, y, _] in points {
            let lam = (w * x + b).clamp(-3.0, 4.0).exp();
            g0 += y - lam;
            g1 += (y - lam) * x;
            h00 += lam;
            h01 += lam * x;
            h11 += lam * x * x;
        }
        let det = (h00 * h11 - h01 * h01).max(1e-6);
        b += (h11 * g0 - h01 * g1) / det * 0.6;
        w += (-h01 * g0 + h00 * g1) / det * 0.6;
    }
    (w, b, 1.0, 0.0)
}

fn fit_quantile_pinball(points: &[[f32; 3]]) -> (f32, f32, f32, f32) {
    let (raw_w, raw_b) = fit_ols_slice(&points.iter().map(|&p| [p[0], p[1]]).collect::<Vec<_>>());
    let (mut w, mut b) = (raw_w, raw_b);
    for _ in 0..180 {
        let (mut gw, mut gb) = (0.0f32, 0.0f32);
        for &[x, y, _] in points {
            let g = if y >= w * x + b { -0.85 } else { 0.15 };
            gw += g * x;
            gb += g;
        }
        w -= 0.0012 * gw;
        b -= 0.004 * gb;
    }
    (w, b, 0.85, raw_b)
}

fn fit_huber_irls(points: &mut [[f32; 3]]) -> (f32, f32, f32, f32) {
    let delta = 1.35f32;
    let (mut w, mut b) = (1.0f32, 2.0f32);
    for _ in 0..15 {
        let (mut sw, mut swx, mut swy) = (0.0f32, 0.0f32, 0.0f32);
        for p in points.iter_mut() {
            let r = (p[1] - (w * p[0] + b)).abs();
            let wt = if r <= delta { 1.0 } else { delta / r };
            p[2] = wt;
            sw += wt;
            swx += wt * p[0];
            swy += wt * p[1];
        }
        let (mx, my) = (swx / sw, swy / sw);
        let (mut num, mut den) = (0.0f32, 1e-6f32);
        for &[x, y, wt] in points.iter() {
            num += wt * (x - mx) * (y - my);
            den += wt * (x - mx) * (x - mx);
        }
        w = num / den;
        b = my - w * mx;
    }
    (w, b, delta, 0.0)
}

fn fit_ransac_1d(points: &mut [[f32; 3]]) -> (f32, f32, f32, f32) {
    let mut best_inliers = 0usize;
    let (mut best_w, mut best_b) = (1.5f32, 1.5f32);
    for iter in 0..48 {
        let i0 = (iter * 7) % points.len();
        let i1 = (i0 + 5 + (iter % 11)) % points.len();
        let raw_dx = points[i1][0] - points[i0][0];
        let dx = if raw_dx >= 0.0 {
            raw_dx.max(0.1)
        } else {
            raw_dx.min(-0.1)
        };
        let cw = (points[i1][1] - points[i0][1]) / dx;
        let cb = points[i0][1] - cw * points[i0][0];
        let count = points
            .iter()
            .filter(|p| (p[1] - (cw * p[0] + cb)).abs() <= 2.2)
            .count();
        if count > best_inliers {
            best_inliers = count;
            best_w = cw;
            best_b = cb;
        }
    }
    let inliers: Vec<[f32; 2]> = points
        .iter()
        .filter(|p| (p[1] - (best_w * p[0] + best_b)).abs() <= 2.2)
        .map(|p| [p[0], p[1]])
        .collect();
    let (w, b) = fit_ols_slice(&inliers);
    for p in points.iter_mut() {
        p[2] = if (p[1] - (w * p[0] + b)).abs() <= 2.2 {
            1.0
        } else {
            0.1
        };
    }
    (w, b, best_inliers as f32 / points.len() as f32, 2.2)
}

pub fn build_linear1d(variant: u8) -> Linear1DModel {
    let mut rng = XorShift64(0x5EED_1100 + u64::from(variant) * 97);
    let mut points = Vec::with_capacity(42);
    for i in 0..42 {
        let x = 0.5 + (i as f32) * (9.0 / 41.0);
        let y = match variant {
            3 => (0.21 * x + 0.65).exp() + rng.next_normal() * 0.85,
            5 | 6 if i % 7 == 0 => 1.45 * x + 1.8 + 8.5 * if i % 2 == 0 { 1.0 } else { -1.0 },
            _ => 1.55 * x + 1.4 + rng.next_normal() * 1.1,
        };
        let clamp_max = if variant == 3 { 19.5 } else { 19.6 };
        let clamp_min = if variant == 3 { 0.4 } else { 0.3 };
        points.push([x, y.clamp(clamp_min, clamp_max), 1.0]);
    }
    let (w, b, aux1, aux2) = match variant {
        0..=2 => fit_ridge_lasso_1d(&points, variant),
        3 => fit_poisson_irls(&points),
        4 => fit_quantile_pinball(&points),
        5 => fit_huber_irls(&mut points),
        _ => fit_ransac_1d(&mut points),
    };
    let r2 = r2_score(&points, |x| {
        if variant == 3 {
            (w * x + b).clamp(-4.0, 4.5).exp()
        } else {
            w * x + b
        }
    });
    let band = make_band(w, b, 1.4, variant == 3);
    Linear1DModel {
        variant,
        w,
        b,
        aux1,
        aux2,
        r2,
        points,
        band,
    }
}

fn step_softmax_2d(points: &[[f32; 3]], classes: &mut [[f32; 3]]) {
    let mut grads = vec![[0.0f32; 3]; classes.len()];
    for &[x, y, lbl] in points {
        let mut logits = [0.0f32; 3];
        for c in 0..3 {
            logits[c] = classes[c][0] * x + classes[c][1] * y + classes[c][2];
        }
        let mx = logits[0].max(logits[1]).max(logits[2]);
        let ex = [
            (logits[0] - mx).exp(),
            (logits[1] - mx).exp(),
            (logits[2] - mx).exp(),
        ];
        let s = ex[0] + ex[1] + ex[2];
        for c in 0..3 {
            let d = ex[c] / s - if lbl as usize == c { 1.0 } else { 0.0 };
            grads[c][0] += d * x;
            grads[c][1] += d * y;
            grads[c][2] += d;
        }
    }
    let lr = 0.12 / points.len() as f32;
    for (cls, g) in classes.iter_mut().zip(&grads) {
        cls[0] -= lr * g[0];
        cls[1] -= lr * g[1];
        cls[2] -= lr * g[2];
    }
}

pub fn build_linear2d(variant: u8) -> Linear2DModel {
    let mut rng = XorShift64(0x5EED_2D00 + u64::from(variant) * 31);
    let centers: &[(f32, f32, usize)] = if variant == 0 {
        &[(-0.9, -0.8, 0), (0.9, 0.85, 1)]
    } else {
        &[(-1.1, -0.9, 0), (1.1, -0.8, 1), (0.0, 1.15, 2)]
    };
    let n_cls = if variant == 0 { 2 } else { 3 };
    let mut points = Vec::new();
    for &(cx, cy, cls) in centers {
        for _ in 0..24 {
            let x = (cx + rng.next_normal() * 0.42).clamp(-1.95, 1.95);
            let y = (cy + rng.next_normal() * 0.42).clamp(-1.95, 1.95);
            points.push([x, y, cls as f32]);
        }
    }
    let mut classes = if variant == 0 {
        vec![[0.1, 0.1, 0.0]]
    } else {
        vec![[0.0, 0.0, 0.0]; n_cls]
    };
    for _ in 0..220 {
        if variant == 0 {
            let (mut gx, mut gy, mut gb) = (0.0f32, 0.0f32, 0.0f32);
            for &[x, y, lbl] in &points {
                let z = (classes[0][0] * x + classes[0][1] * y + classes[0][2]).clamp(-20.0, 20.0);
                let err = 1.0 / (1.0 + (-z).exp()) - lbl;
                gx += err * x;
                gy += err * y;
                gb += err;
            }
            let lr = 0.08 / points.len() as f32;
            classes[0][0] -= lr * gx;
            classes[0][1] -= lr * gy;
            classes[0][2] -= lr * gb;
        } else {
            step_softmax_2d(&points, &mut classes);
        }
    }
    let tmp = Linear2DModel {
        variant,
        classes: classes.clone(),
        score: 0.0,
        points: points.clone(),
    };
    let acc = points
        .iter()
        .filter(|&&[x, y, lbl]| {
            let probs = tmp.predict_probs(x, y);
            let pred = probs
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(0, |(i, _)| i);
            pred == lbl as usize
        })
        .count() as f32
        / points.len() as f32;
    Linear2DModel {
        variant,
        classes,
        score: acc,
        points,
    }
}

fn leaf(val: f32, lo: f32, hi: f32) -> TreeNode {
    TreeNode {
        feature: 255,
        left: 0,
        right: 0,
        threshold: 0.0,
        val,
        lo,
        hi,
    }
}

fn split(feature: u8, threshold: f32, left: u16, right: u16) -> TreeNode {
    TreeNode {
        feature,
        left,
        right,
        threshold,
        val: 0.0,
        lo: 0.0,
        hi: 0.0,
    }
}

fn eval_split_sse(pts: &[[f32; 3]], feat: usize, thr: f32) -> f32 {
    let (mut ls, mut lc, mut rs, mut rc) = (0.0f32, 0.0f32, 0.0f32, 0.0f32);
    for p in pts {
        if p[feat] <= thr {
            ls += p[2];
            lc += 1.0;
        } else {
            rs += p[2];
            rc += 1.0;
        }
    }
    if lc < 2.0 || rc < 2.0 {
        return f32::INFINITY;
    }
    let (lm, rm) = (ls / lc, rs / rc);
    pts.iter()
        .map(|p| {
            let d = p[2] - if p[feat] <= thr { lm } else { rm };
            d * d
        })
        .sum()
}

fn build_cart_recursive(
    pts: &[[f32; 3]],
    depth: usize,
    max_depth: usize,
    rng: &mut XorShift64,
    random_thresh: bool,
    nodes: &mut Vec<TreeNode>,
) -> u16 {
    let idx = nodes.len() as u16;
    let mean_y = pts.iter().map(|p| p[2]).sum::<f32>() / pts.len().max(1) as f32;
    let mut sorted_y: Vec<f32> = pts.iter().map(|p| p[2]).collect();
    sorted_y.sort_by(|a, b| a.total_cmp(b));
    let q10 = sorted_y.get(sorted_y.len() / 10).copied().unwrap_or(mean_y);
    let q90 = sorted_y
        .get((sorted_y.len() * 9) / 10)
        .copied()
        .unwrap_or(mean_y);

    if depth >= max_depth || pts.len() < 6 {
        nodes.push(leaf(mean_y, q10, q90));
        return idx;
    }

    let (mut best_feat, mut best_thr, mut best_score) = (0u8, 0.0f32, f32::INFINITY);
    for feat in [0u8, 1u8] {
        for trial in 0..8 {
            let thr = if random_thresh {
                -1.8 + rng.next_f32() * 3.6
            } else {
                -1.6 + (trial as f32) * (3.2 / 7.0)
            };
            let sse = eval_split_sse(pts, feat as usize, thr);
            if sse < best_score {
                best_score = sse;
                best_feat = feat;
                best_thr = thr;
            }
        }
    }

    if !best_score.is_finite() {
        nodes.push(leaf(mean_y, q10, q90));
        return idx;
    }

    let (left_pts, right_pts): (Vec<[f32; 3]>, Vec<[f32; 3]>) = pts
        .iter()
        .copied()
        .partition(|p| p[best_feat as usize] <= best_thr);
    nodes.push(leaf(mean_y, q10, q90));
    let l_id = build_cart_recursive(&left_pts, depth + 1, max_depth, rng, random_thresh, nodes);
    let r_id = build_cart_recursive(&right_pts, depth + 1, max_depth, rng, random_thresh, nodes);
    nodes[idx as usize] = split(best_feat, best_thr, l_id, r_id);
    idx
}

fn build_tree_1d(variant: u8, rng: &mut XorShift64) -> TreeEnsembleModel {
    let pts: Vec<[f32; 3]> = (0..48)
        .map(|i| {
            let x = 0.4 + (i as f32) * (9.2 / 47.0);
            let y = 7.5 + 3.2 * (x * 0.85).sin() + 0.55 * x + rng.next_normal() * 1.1;
            [x, 0.0, y.clamp(1.0, 18.5)]
        })
        .collect();
    let base = if variant == 7 {
        0.0
    } else {
        pts.iter().map(|p| p[2]).sum::<f32>() / pts.len() as f32
    };
    let mut resid: Vec<[f32; 3]> = pts.iter().map(|p| [p[0], 0.0, p[2] - base]).collect();
    let (n_trees, eta) = if variant == 7 {
        (10usize, 1.0f32)
    } else {
        (12usize, 0.35f32)
    };
    let mut trees = Vec::with_capacity(n_trees);
    for t in 0..n_trees {
        let sample: Vec<[f32; 3]> = if variant == 7 {
            (0..pts.len())
                .map(|_| pts[(rng.next_u64() as usize) % pts.len()])
                .collect()
        } else {
            resid.clone()
        };
        let thr = 1.5 + ((t * 3 + 1) % 8) as f32 * 0.95;
        let (mut l_vals, mut r_vals) = (Vec::new(), Vec::new());
        for p in &sample {
            if p[0] <= thr {
                l_vals.push(p[2]);
            } else {
                r_vals.push(p[2]);
            }
        }
        l_vals.sort_by(|a, b| a.total_cmp(b));
        r_vals.sort_by(|a, b| a.total_cmp(b));
        let lv = l_vals.iter().sum::<f32>() / l_vals.len().max(1) as f32;
        let rv = r_vals.iter().sum::<f32>() / r_vals.len().max(1) as f32;
        let l_lo = l_vals.get(l_vals.len() / 10).copied().unwrap_or(lv - 1.2);
        let l_hi = l_vals
            .get((l_vals.len() * 9) / 10)
            .copied()
            .unwrap_or(lv + 1.2);
        let r_lo = r_vals.get(r_vals.len() / 10).copied().unwrap_or(rv - 1.2);
        let r_hi = r_vals
            .get((r_vals.len() * 9) / 10)
            .copied()
            .unwrap_or(rv + 1.2);
        let nodes = vec![
            split(0, thr, 1, 2),
            leaf(lv, l_lo, l_hi),
            leaf(rv, r_lo, r_hi),
        ];
        if variant != 7 {
            for p in &mut resid {
                p[2] -= eta * if p[0] <= thr { lv } else { rv };
            }
        }
        trees.push(TreeItem { weight: eta, nodes });
    }
    let mut model = TreeEnsembleModel {
        variant,
        base,
        extra: eta,
        metric: 0.0,
        trees,
        points: pts,
    };
    let obs: Vec<f32> = model.points.iter().map(|p| p[2]).collect();
    let pred: Vec<f32> = model
        .points
        .iter()
        .map(|p| model.predict_full(p[0], 0.0).0)
        .collect();
    model.metric = series_r2(&obs, &pred);
    model
}

fn build_isoforest(variant: u8, rng: &mut XorShift64) -> TreeEnsembleModel {
    let mut pts = Vec::with_capacity(64);
    for i in 0..64 {
        let (x, y, out) = if i < 58 {
            (rng.next_normal() * 0.55, rng.next_normal() * 0.55, 0.0)
        } else {
            let ang = (i - 58) as f32 * 1.15;
            (1.65 * ang.cos(), 1.65 * ang.sin(), 1.0)
        };
        pts.push([x.clamp(-1.95, 1.95), y.clamp(-1.95, 1.95), out]);
    }
    let mut trees = Vec::with_capacity(18);
    for _ in 0..18 {
        let mut nodes = Vec::new();
        build_itree(&pts, 0, 5, rng, &mut nodes);
        trees.push(TreeItem { weight: 1.0, nodes });
    }
    let n = pts.len() as f32;
    let c_n = 2.0 * ((n - 1.0).ln() + 0.577_215_7) - 2.0 * (n - 1.0) / n;
    let mut model = TreeEnsembleModel {
        variant,
        base: 0.0,
        extra: c_n,
        metric: 0.0,
        trees,
        points: pts,
    };
    let pairs: Vec<(f32, bool)> = model
        .points
        .iter()
        .map(|p| (model.predict_full(p[0], p[1]).0, p[2] > 0.5))
        .collect();
    model.metric = roc_auc_binary(&pairs);
    model
}

fn build_tree_2d(variant: u8, rng: &mut XorShift64) -> TreeEnsembleModel {
    let mut pts = Vec::with_capacity(72);
    for i in 0..72 {
        let (cx, cy, lbl) = match i % 4 {
            0 => (-0.95f32, -0.95f32, 0.0f32),
            1 => (0.95, 0.95, 0.0),
            2 => (-0.95, 0.95, 1.0),
            _ => (0.95, -0.95, 1.0),
        };
        pts.push([
            (cx + rng.next_normal() * 0.42).clamp(-1.95, 1.95),
            (cy + rng.next_normal() * 0.42).clamp(-1.95, 1.95),
            lbl,
        ]);
    }
    let (n_trees, depth, rand_t) = match variant {
        0 => (1usize, 4usize, false),
        5 => (16usize, 1usize, false),
        2 => (14usize, 4usize, true),
        _ => (12usize, 4usize, false),
    };
    let mut trees = Vec::with_capacity(n_trees);
    for t in 0..n_trees {
        let sub: Vec<[f32; 3]> = if n_trees == 1 {
            pts.clone()
        } else {
            (0..pts.len())
                .map(|_| pts[(rng.next_u64() as usize) % pts.len()])
                .collect()
        };
        let mut nodes = Vec::new();
        if variant == 5 {
            let sign = if t % 3 == 0 { 1.0 } else { -1.0 };
            nodes.push(split(
                (t % 2) as u8,
                -1.2 + ((t * 5) % 9) as f32 * 0.3,
                1,
                2,
            ));
            nodes.push(leaf(sign * 0.45, 0.0, 1.0));
            nodes.push(leaf(-sign * 0.45, 0.0, 1.0));
            trees.push(TreeItem {
                weight: 0.35,
                nodes,
            });
        } else {
            build_cart_recursive(&sub, 0, depth, rng, rand_t, &mut nodes);
            trees.push(TreeItem { weight: 1.0, nodes });
        }
    }
    let mut model = TreeEnsembleModel {
        variant,
        base: 0.0,
        extra: 0.0,
        metric: 0.0,
        trees,
        points: pts,
    };
    let hits = model
        .points
        .iter()
        .filter(|p| (model.predict_full(p[0], p[1]).0 >= 0.5) == (p[2] > 0.5))
        .count();
    model.metric = hits as f32 / model.points.len().max(1) as f32;
    model
}

pub fn build_tree_ensemble(variant: u8) -> TreeEnsembleModel {
    let mut rng = XorShift64(0x5EED_3E00 + u64::from(variant) * 113);
    match variant {
        3 | 4 | 7 => build_tree_1d(variant, &mut rng),
        6 => build_isoforest(variant, &mut rng),
        _ => build_tree_2d(variant, &mut rng),
    }
}

fn build_itree(
    pts: &[[f32; 3]],
    depth: usize,
    max_depth: usize,
    rng: &mut XorShift64,
    nodes: &mut Vec<TreeNode>,
) -> u16 {
    let idx = nodes.len() as u16;
    if depth >= max_depth || pts.len() <= 2 {
        let adj = if pts.len() > 2 {
            let n = pts.len() as f32;
            depth as f32 + 2.0 * ((n - 1.0).ln() + 0.577_215_7) - 2.0 * (n - 1.0) / n
        } else {
            depth as f32
        };
        nodes.push(leaf(adj, 0.0, 0.0));
        return idx;
    }
    let feat = (rng.next_u64() & 1) as u8;
    let (mut mn, mut mx) = (f32::INFINITY, f32::NEG_INFINITY);
    for p in pts {
        mn = mn.min(p[feat as usize]);
        mx = mx.max(p[feat as usize]);
    }
    let thr = mn + rng.next_f32() * (mx - mn).max(1e-5);
    let (l_pts, r_pts): (Vec<[f32; 3]>, Vec<[f32; 3]>) =
        pts.iter().copied().partition(|p| p[feat as usize] <= thr);
    nodes.push(leaf(depth as f32, 0.0, 0.0));
    let l_id = build_itree(&l_pts, depth + 1, max_depth, rng, nodes);
    let r_id = build_itree(&r_pts, depth + 1, max_depth, rng, nodes);
    nodes[idx as usize] = split(feat, thr, l_id, r_id);
    idx
}

fn build_moons_cluster(variant: u8, rng: &mut XorShift64) -> ClusterManifoldModel {
    let mut pts = Vec::with_capacity(68);
    for i in 0..30 {
        let a = (i as f32 / 29.0) * std::f32::consts::PI;
        let x = 3.6 + 2.4 * a.cos() + rng.next_normal() * 0.22;
        let y = 4.6 + 2.4 * a.sin() + rng.next_normal() * 0.22;
        pts.push([x.clamp(0.4, 9.6), y.clamp(0.4, 9.6), 0.0]);
    }
    for i in 0..30 {
        let a = (i as f32 / 29.0) * std::f32::consts::PI;
        let x = 6.2 - 2.4 * a.cos() + rng.next_normal() * 0.22;
        let y = 5.4 - 2.4 * a.sin() + rng.next_normal() * 0.22;
        pts.push([x.clamp(0.4, 9.6), y.clamp(0.4, 9.6), 1.0]);
    }
    for _ in 0..8 {
        pts.push([0.6 + rng.next_f32() * 8.8, 0.6 + rng.next_f32() * 8.8, -1.0]);
    }
    let eps = if variant == 1 { 0.85 } else { 0.95 };
    let sil = silhouette_score(&pts);
    ClusterManifoldModel {
        variant,
        scalar: sil,
        aux: eps,
        protos: vec![[3.6, 6.5, eps, 0.0, 0.0], [6.2, 3.5, eps, 0.0, 1.0]],
        points: pts,
    }
}

fn build_gmm_cluster(variant: u8, rng: &mut XorShift64) -> ClusterManifoldModel {
    let comps = [
        [2.5f32, 2.8, 0.75, 0.65, 0.25],
        [7.4, 2.7, 0.80, 0.70, 0.25],
        [2.8, 7.5, 0.70, 0.80, 0.25],
        [7.5, 7.4, 0.85, 0.75, 0.25],
    ];
    let mut pts = Vec::with_capacity(64);
    for (k, &[mx, my, sx, sy, _]) in comps.iter().enumerate() {
        for _ in 0..16 {
            pts.push([
                (mx + rng.next_normal() * sx).clamp(0.4, 9.6),
                (my + rng.next_normal() * sy).clamp(0.4, 9.6),
                k as f32,
            ]);
        }
    }
    let mut ll_sum = 0.0f32;
    for &[x, y, _] in &pts {
        let mut p_mix = 0.0f32;
        for &[mx, my, sx, sy, pi] in &comps {
            let zx = (x - mx) / sx;
            let zy = (y - my) / sy;
            p_mix += pi * (-0.5 * (zx * zx + zy * zy)).exp() / (std::f32::consts::TAU * sx * sy);
        }
        ll_sum += p_mix.max(1e-12).ln();
    }
    let mean_ll = ll_sum / pts.len() as f32;
    ClusterManifoldModel {
        variant,
        scalar: mean_ll,
        aux: 4.0,
        protos: comps.to_vec(),
        points: pts,
    }
}

fn build_pca_cluster(variant: u8, rng: &mut XorShift64) -> ClusterManifoldModel {
    let (ct, st) = (0.62f32.cos(), 0.62f32.sin());
    let mut pts = Vec::with_capacity(60);
    for _ in 0..60 {
        let (u, v) = (rng.next_normal() * 2.1, rng.next_normal() * 0.55);
        pts.push([
            (5.0 + u * ct - v * st).clamp(0.4, 9.6),
            (5.0 + u * st + v * ct).clamp(0.4, 9.6),
            if u >= 0.0 { 1.0 } else { 0.0 },
        ]);
    }
    let mx = pts.iter().map(|p| p[0]).sum::<f32>() / pts.len() as f32;
    let my = pts.iter().map(|p| p[1]).sum::<f32>() / pts.len() as f32;
    let mut var1 = 0.0f32;
    let mut var2 = 0.0f32;
    for &[x, y, _] in &pts {
        let (dx, dy) = (x - mx, y - my);
        let z1 = dx * ct + dy * st;
        let z2 = -dx * st + dy * ct;
        var1 += z1 * z1;
        var2 += z2 * z2;
    }
    let ev1 = var1 / (var1 + var2).max(1e-6);
    let ev2 = 1.0 - ev1;
    ClusterManifoldModel {
        variant,
        scalar: ev1,
        aux: ev2,
        protos: vec![[mx, my, ct, st, ev1], [0.0, 0.0, -st, ct, ev2]],
        points: pts,
    }
}

fn build_centroid_cluster(variant: u8, rng: &mut XorShift64) -> ClusterManifoldModel {
    let centers: Vec<[f32; 2]> = match variant {
        0 => vec![[2.0, 2.2], [7.8, 2.3], [5.0, 5.0], [2.2, 7.9], [7.8, 7.7]],
        5 => vec![[5.0, 5.0], [5.0, 5.0]],
        _ => vec![[2.6, 2.8], [7.4, 2.9], [5.0, 7.6], [7.5, 7.5]],
    };
    let mut pts = Vec::with_capacity(60);
    if variant == 5 {
        for r_idx in 0..2 {
            let rad = if r_idx == 0 { 1.3f32 } else { 3.4f32 };
            for i in 0..30 {
                let a = (i as f32 / 30.0) * std::f32::consts::TAU;
                pts.push([5.0 + rad * a.cos(), 5.0 + rad * a.sin(), r_idx as f32]);
            }
        }
    } else {
        let count = 60 / centers.len();
        for (k, &[cx, cy]) in centers.iter().enumerate() {
            for _ in 0..count {
                pts.push([
                    (cx + rng.next_normal() * 0.72).clamp(0.4, 9.6),
                    (cy + rng.next_normal() * 0.72).clamp(0.4, 9.6),
                    k as f32,
                ]);
            }
        }
    }
    let protos = centers
        .iter()
        .enumerate()
        .map(|(i, &[cx, cy])| [cx, cy, 0.0, 0.0, i as f32])
        .collect();
    let scalar = if variant == 0 {
        let mut inertia = 0.0f32;
        for &[x, y, _] in &pts {
            inertia += nearest_centroid(x, y, &centers).1;
        }
        inertia
    } else {
        silhouette_score(&pts)
    };
    ClusterManifoldModel {
        variant,
        scalar,
        aux: centers.len() as f32,
        protos,
        points: pts,
    }
}

pub fn build_cluster_manifold(variant: u8) -> ClusterManifoldModel {
    let mut rng = XorShift64(0x5EED_C100 + u64::from(variant) * 79);
    match variant {
        1 | 2 => build_moons_cluster(variant, &mut rng),
        4 => build_gmm_cluster(variant, &mut rng),
        6 | 7 => build_pca_cluster(variant, &mut rng),
        _ => build_centroid_cluster(variant, &mut rng),
    }
}

fn paint_cnn_digits() -> Vec<f32> {
    const DIGITS: [[u8; 6]; 4] = [
        [0x7e, 0x42, 0x42, 0x42, 0x42, 0x7e],
        [0x10, 0x10, 0x10, 0x10, 0x10, 0x10],
        [0x7e, 0x40, 0x7e, 0x02, 0x02, 0x7e],
        [0x7e, 0x40, 0x7e, 0x40, 0x40, 0x7e],
    ];
    let mut imgs = vec![0.0f32; 4 * 64];
    for (d, rows) in DIGITS.iter().enumerate() {
        for (ri, &mask) in rows.iter().enumerate() {
            for c in 1..7 {
                imgs[d * 64 + (ri + 1) * 8 + c] = f32::from((mask >> c) & 1);
            }
        }
    }
    imgs
}

fn build_cnn_net(variant: u8, _rng: &mut XorShift64) -> NeuralNetModel {
    let imgs = paint_cnn_digits();
    let mut w_b = vec![
        -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, -1.0, 0.0, 1.0, -1.0, -1.0, -1.0, 0.0, 0.0, 0.0, 1.0, 1.0,
        1.0, 0.2, 0.5, 0.2, 0.5, 1.0, 0.5, 0.2, 0.5, 0.2,
    ];
    w_b.resize(27 + 48, 0.0);
    let mut model = NeuralNetModel {
        variant,
        metric: 1.0,
        aux: 8.0,
        w_a: imgs,
        w_b,
        q_bytes: vec![],
        labels: vec!["0".into(), "1".into(), "2".into(), "3".into()],
    };
    let feats: Vec<[f32; 12]> = (0..4).map(|d| model.cnn_features(d)).collect();
    for _ in 0..240 {
        for (d, feat) in feats.iter().enumerate() {
            let probs = model.cnn_classify(d);
            for (c, &p) in probs.iter().enumerate() {
                let g = p - if c == d { 1.0 } else { 0.0 };
                for (f, &fv) in feat.iter().enumerate() {
                    model.w_b[27 + c * 12 + f] -= 0.08 * g * fv;
                }
            }
        }
    }
    let hits = (0..4)
        .filter(|&d| {
            let p = model.cnn_classify(d);
            p.iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(9, |(i, _)| i)
                == d
        })
        .count();
    model.metric = hits as f32 / 4.0;
    model
}

fn build_q4k_net(variant: u8, rng: &mut XorShift64) -> NeuralNetModel {
    let w_a: Vec<f32> = (0..64).map(|_| rng.next_normal() * 0.7).collect();
    let (mut w_b, mut q_bytes) = (Vec::with_capacity(8), vec![0u8; 32]);
    for b in 0..4 {
        let blk = &w_a[b * 16..(b + 1) * 16];
        let mn = blk.iter().copied().fold(f32::INFINITY, f32::min);
        let mx = blk.iter().copied().fold(f32::NEG_INFINITY, f32::max);
        let (d, m) = ((mx - mn).max(1e-5) / 15.0, -mn);
        w_b.extend_from_slice(&[d, m]);
        for (i, &w) in blk.iter().enumerate() {
            let q = ((w + m) / d).round().clamp(0.0, 15.0) as u8;
            q_bytes[b * 8 + i / 2] |= if i % 2 == 0 { q } else { q << 4 };
        }
    }
    let mut model = NeuralNetModel {
        variant,
        metric: 0.0,
        aux: 4.5,
        w_a,
        w_b,
        q_bytes,
        labels: vec!["Q4_K".into(), "FP32".into()],
    };
    model.metric = model.quant_dot_compare(0.0, 0.0).2;
    model
}

fn build_q8_net(variant: u8, rng: &mut XorShift64) -> NeuralNetModel {
    let w_a: Vec<f32> = (0..64).map(|_| rng.next_normal() * 0.7).collect();
    let (mut w_b, mut q_bytes) = (Vec::with_capacity(4), Vec::with_capacity(64));
    for b in 0..4 {
        let blk = &w_a[b * 16..(b + 1) * 16];
        let s = blk.iter().map(|v| v.abs()).fold(0.0f32, f32::max).max(1e-5) / 127.0;
        w_b.push(s);
        for &w in blk {
            q_bytes.push(((w / s).round().clamp(-127.0, 127.0) as i8) as u8);
        }
    }
    let mut model = NeuralNetModel {
        variant,
        metric: 0.0,
        aux: 8.5,
        w_a,
        w_b,
        q_bytes,
        labels: vec!["Q8_0".into(), "FP32".into()],
    };
    model.metric = model.quant_dot_compare(0.0, 0.0).2;
    model
}

fn build_whisper_net(variant: u8) -> NeuralNetModel {
    let mut w_a = Vec::with_capacity(24 * 16);
    for t in 0..24 {
        for m in 0..16 {
            let f = (-(m as f32 - (4.0 + (t as f32 * 0.4).sin() * 4.0)).powi(2) * 0.2).exp();
            w_a.push((f + 0.05).log10() + 1.5);
        }
    }
    let w_b: Vec<f32> = (0..64).map(|i| (i as f32 * 0.29).sin() * 0.4).collect();
    let labels = ["s", "a", "r", "t"]
        .iter()
        .map(|c| format!("/{c}/"))
        .collect();
    let mut model = NeuralNetModel {
        variant,
        metric: 0.0,
        aux: 0.12,
        w_a,
        w_b,
        q_bytes: vec![],
        labels,
    };
    let mean_conf: f32 = (0..24)
        .map(|t| {
            model
                .whisper_frame_probs(t)
                .into_iter()
                .fold(0.0f32, f32::max)
        })
        .sum::<f32>()
        / 24.0;
    model.metric = mean_conf;
    model
}

fn build_embed_net(variant: u8) -> NeuralNetModel {
    let labels = [
        "yoshida", "kepler", "kalman", "kmeans", "bashrs", "pmat", "forjar", "aprender",
    ]
    .into_iter()
    .map(String::from)
    .collect();
    let mut w_a = Vec::with_capacity(8 * 16);
    for i in 0..8 {
        let v: Vec<f32> = (0..16)
            .map(|d| ((i as f32 + 1.0) * (d as f32 + 1.0) * 0.37).sin())
            .collect();
        let inv = 1.0 / v.iter().map(|x| x * x).sum::<f32>().sqrt().max(1e-6);
        for x in v {
            w_a.push(x * inv);
        }
    }
    let mean_norm: f32 = (0..8)
        .map(|i| {
            w_a[i * 16..(i + 1) * 16]
                .iter()
                .map(|x| x * x)
                .sum::<f32>()
                .sqrt()
        })
        .sum::<f32>()
        / 8.0;
    NeuralNetModel {
        variant,
        metric: mean_norm,
        aux: 16.0,
        w_a,
        w_b: vec![],
        q_bytes: vec![],
        labels,
    }
}

pub fn build_neural_net(variant: u8) -> NeuralNetModel {
    let mut rng = XorShift64(0x5EED_4E00 + u64::from(variant) * 53);
    match variant {
        0 => build_cnn_net(variant, &mut rng),
        1 => {
            let mut m = NeuralNetModel {
                variant,
                metric: 0.0,
                aux: 8.0,
                w_a: (0..96).map(|i| (i as f32 * 0.37).sin() * 0.9).collect(),
                w_b: vec![],
                q_bytes: vec![],
                labels: ["fn", "main", "(", ")", "{", "let", "x", "="]
                    .into_iter()
                    .map(String::from)
                    .collect(),
            };
            m.metric = (0..8)
                .map(|r| m.attention_row(r).into_iter().fold(0.0f32, f32::max))
                .sum::<f32>()
                / 8.0;
            m
        }
        2 => {
            let w_a: Vec<f32> = (0..32).map(|i| (i as f32 * 0.43).cos() * 0.85).collect();
            let mut w_b: Vec<f32> = (0..12).map(|i| (i as f32 * 0.61).sin() * 0.6).collect();
            w_b.push(1.5);
            let norm = w_b[..12].iter().map(|v| v * v).sum::<f32>().sqrt() * 1.5;
            NeuralNetModel {
                variant,
                metric: norm,
                aux: 2.0,
                w_a,
                w_b,
                q_bytes: vec![],
                labels: vec!["base".into(), "lora-r2".into()],
            }
        }
        3 => build_q4k_net(variant, &mut rng),
        4 => build_q8_net(variant, &mut rng),
        5 => build_whisper_net(variant),
        6 => {
            let labels: Vec<String> = [
                "apr", "rust", "wasm", "simd", "pmat", "bash", "sha256", "forjar",
            ]
            .into_iter()
            .map(String::from)
            .collect();
            let ratio = labels.iter().map(String::len).sum::<usize>() as f32 / labels.len() as f32;
            NeuralNetModel {
                variant,
                metric: ratio,
                aux: labels.len() as f32,
                w_a: (0..16).map(|i| 1.0 - (i as f32) * 0.055).collect(),
                w_b: vec![],
                q_bytes: vec![],
                labels,
            }
        }
        _ => build_embed_net(variant),
    }
}

fn build_arima_ts(variant: u8, n: usize, rng: &mut XorShift64) -> TimeSeriesModel {
    let (mut s, mut hat, mut lo, mut hi) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    let (mut y1, mut y2) = (1.0f32, 1.2f32);
    for t in 0..n {
        let f = 0.72 * y1 - 0.18 * y2 + 0.45;
        let y = if t < 34 {
            f + rng.next_normal() * 0.35
        } else {
            f
        };
        let ci = if t < 34 {
            0.35
        } else {
            0.35 * ((t - 33) as f32).sqrt()
        };
        s.push(y);
        hat.push(f);
        lo.push(f - ci);
        hi.push(f + ci);
        y2 = y1;
        y1 = y;
    }
    let r2 = series_r2(&s[..34], &hat[..34]);
    TimeSeriesModel {
        variant,
        params: [0.72, -0.18, 0.35, 0.0, r2, 34.0],
        series: s,
        secondary: hat,
        band_lo: lo,
        band_hi: hi,
    }
}

fn build_ets_ts(variant: u8, n: usize, rng: &mut XorShift64) -> TimeSeriesModel {
    let (alpha, beta, gamma) = (0.35f32, 0.15f32, 0.25f32);
    let (mut s, mut hat, mut lo, mut hi) = (
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
        Vec::with_capacity(n),
    );
    let (mut lvl, mut trd, mut seas) = (4.0f32, 0.08f32, [0.0f32; 12]);
    for t in 0..n {
        let raw = 4.0
            + 0.08 * t as f32
            + 1.8 * (t as f32 * std::f32::consts::TAU / 12.0).sin()
            + rng.next_normal() * 0.28;
        let m = t % 12;
        let pred = lvl + trd + seas[m];
        let next_lvl = alpha * (raw - seas[m]) + (1.0 - alpha) * (lvl + trd);
        trd = beta * (next_lvl - lvl) + (1.0 - beta) * trd;
        seas[m] = gamma * (raw - next_lvl) + (1.0 - gamma) * seas[m];
        lvl = next_lvl;
        s.push(raw);
        hat.push(pred);
        lo.push(pred - 0.55);
        hi.push(pred + 0.55);
    }
    let r2 = series_r2(&s, &hat);
    TimeSeriesModel {
        variant,
        params: [alpha, beta, gamma, 12.0, r2, 0.0],
        series: s,
        secondary: hat,
        band_lo: lo,
        band_hi: hi,
    }
}

fn build_kalman_ts(variant: u8, n: usize, rng: &mut XorShift64) -> TimeSeriesModel {
    let (q_proc, r_meas) = (0.12f32, 0.85f32);
    let (mut x_est, mut p_est) = (0.0f32, 1.0f32);
    let (mut s, mut hat, mut lo, mut hi) = (Vec::new(), Vec::new(), Vec::new(), Vec::new());
    for t in 0..n {
        let z = 3.0
            + 1.8 * (t as f32 * 0.18).sin()
            + 0.06 * t as f32
            + rng.next_normal() * r_meas.sqrt();
        let p_pred = p_est + q_proc;
        let k = p_pred / (p_pred + r_meas);
        x_est += k * (z - x_est);
        p_est = (1.0 - k) * p_pred;
        let sig = p_est.sqrt() * 2.0;
        s.push(z);
        hat.push(x_est);
        lo.push(x_est - sig);
        hi.push(x_est + sig);
    }
    TimeSeriesModel {
        variant,
        params: [0.0, 0.0, q_proc, r_meas, p_est, 0.0],
        series: s,
        secondary: hat,
        band_lo: lo,
        band_hi: hi,
    }
}

fn build_fft_ts(variant: u8, rng: &mut XorShift64) -> TimeSeriesModel {
    let m = 32usize;
    let x: Vec<f32> = (0..m)
        .map(|i| {
            let t = i as f32 * std::f32::consts::TAU / m as f32;
            1.2 * (3.0 * t).sin() + 0.7 * (7.0 * t).cos() + rng.next_normal() * 0.1
        })
        .collect();
    let (mut psd, mut e_freq) = (Vec::with_capacity(m), 0.0f32);
    for k in 0..m {
        let (mut re, mut im) = (0.0f32, 0.0f32);
        for (i, &xi) in x.iter().enumerate() {
            let ang = std::f32::consts::TAU * (k * i) as f32 / m as f32;
            re += xi * ang.cos();
            im -= xi * ang.sin();
        }
        let p = re * re + im * im;
        e_freq += p;
        psd.push(p.sqrt() / (m as f32 * 0.5));
    }
    let e_time: f32 = x.iter().map(|v| v * v).sum();
    let err = (e_time - e_freq / m as f32).abs() / e_time.max(1e-6);
    TimeSeriesModel {
        variant,
        params: [m as f32, 0.0, 0.0, 0.0, err, 1.0],
        series: x,
        secondary: psd,
        band_lo: vec![0.0; m],
        band_hi: vec![0.0; m],
    }
}

pub fn build_timeseries(variant: u8) -> TimeSeriesModel {
    let mut rng = XorShift64(0x5EED_7500 + u64::from(variant) * 67);
    let n = 48usize;
    match variant {
        0 => build_arima_ts(variant, n, &mut rng),
        1 => build_ets_ts(variant, n, &mut rng),
        2 => build_kalman_ts(variant, n, &mut rng),
        3 => build_fft_ts(variant, &mut rng),
        4 => {
            let mut y = 0.0f32;
            let s: Vec<f32> = (0..n)
                .map(|_| {
                    y = (0.96 * y + 0.04 * rng.next_normal() * 4.5).clamp(-0.98, 0.98);
                    y
                })
                .collect();
            let peak = s.iter().map(|v| v.abs()).fold(0.0f32, f32::max);
            let mean = s.iter().sum::<f32>() / n as f32;
            let (mut num, mut den) = (0.0f32, 0.0f32);
            for i in 1..n {
                num += (s[i] - mean) * (s[i - 1] - mean);
                den += (s[i - 1] - mean).powi(2);
            }
            let acf1 = num / den.max(1e-6);
            TimeSeriesModel {
                variant,
                params: [0.96, 0.0, 0.0, 0.0, acf1, peak],
                series: s,
                secondary: (1..=n).map(|k| 1.0 / (k as f32)).collect(),
                band_lo: vec![0.0; n],
                band_hi: vec![0.0; n],
            }
        }
        _ => {
            let s: Vec<f32> = (0..n)
                .map(|i| {
                    2.0 * (i as f32 * 0.22).sin()
                        + if i == 22 { 2.5 } else { 0.0 }
                        + rng.next_normal() * 0.45
                })
                .collect();
            let mut den = s.clone();
            for i in 1..(n - 1) {
                den[i] = 0.25 * s[i - 1] + 0.5 * s[i] + 0.25 * s[i + 1];
            }
            let rmse = (s
                .iter()
                .zip(&den)
                .map(|(a, b)| (a - b) * (a - b))
                .sum::<f32>()
                / n as f32)
                .sqrt();
            TimeSeriesModel {
                variant,
                params: [5.0, 0.45, 0.0, 0.0, rmse, 0.0],
                series: s,
                secondary: den,
                band_lo: vec![0.0; n],
                band_hi: vec![0.0; n],
            }
        }
    }
}

fn build_nb_bayesian(variant: u8, rng: &mut XorShift64) -> BayesianModel {
    let specs = [
        [2.5f32, 0.9, 2.8, 0.8],
        [7.5, 0.8, 3.0, 0.9],
        [5.0, 1.0, 7.6, 0.8],
    ];
    let (mut params, mut points) = (Vec::new(), Vec::new());
    for (c, &[mx, sx, my, sy]) in specs.iter().enumerate() {
        params.extend_from_slice(&[mx, sx * sx, my, sy * sy, (1.0f32 / 3.0).ln()]);
        for _ in 0..18 {
            points.push([
                (mx + rng.next_normal() * sx).clamp(0.4, 9.6),
                (my + rng.next_normal() * sy).clamp(0.4, 9.6),
                c as f32,
            ]);
        }
    }
    BayesianModel {
        variant,
        params,
        points,
    }
}

fn solve_gp_cholesky(k: &[f32], y_c: &[f32], n: usize) -> (Vec<f32>, Vec<f32>) {
    let mut l = vec![0.0f32; n * n];
    for i in 0..n {
        for j in 0..=i {
            let sum = k[i * n + j] - (0..j).map(|m| l[i * n + m] * l[j * n + m]).sum::<f32>();
            l[i * n + j] = if i == j {
                sum.max(1e-6).sqrt()
            } else {
                sum / l[j * n + j]
            };
        }
    }
    let mut z = vec![0.0f32; n];
    for i in 0..n {
        z[i] = (y_c[i] - (0..i).map(|j| l[i * n + j] * z[j]).sum::<f32>()) / l[i * n + i];
    }
    let mut alpha = vec![0.0f32; n];
    for i in (0..n).rev() {
        alpha[i] =
            (z[i] - ((i + 1)..n).map(|j| l[j * n + i] * alpha[j]).sum::<f32>()) / l[i * n + i];
    }
    (l, alpha)
}

fn build_gp_bayesian(variant: u8, rng: &mut XorShift64) -> BayesianModel {
    let (ell, sig_f2, sig_n2, n) = (1.35f32, 1.6f32, 0.08f32, 12usize);
    let xs: Vec<f32> = (0..n)
        .map(|i| 0.8 + i as f32 * (8.4 / (n - 1) as f32))
        .collect();
    let ys: Vec<f32> = xs
        .iter()
        .map(|&x| (x * 0.75).sin() * 2.2 + 5.0 + rng.next_normal() * 0.25)
        .collect();
    let my = ys.iter().sum::<f32>() / n as f32;
    let y_c: Vec<f32> = ys.iter().map(|&y| y - my).collect();
    let mut k = vec![0.0f32; n * n];
    for i in 0..n {
        for j in 0..n {
            let d = xs[i] - xs[j];
            k[i * n + j] =
                sig_f2 * (-0.5 * d * d / (ell * ell)).exp() + if i == j { sig_n2 } else { 0.0 };
        }
    }
    let (l, alpha) = solve_gp_cholesky(&k, &y_c, n);
    let mut params = vec![ell, sig_f2];
    params.extend_from_slice(&l);
    params.push(my);
    BayesianModel {
        variant,
        params,
        points: (0..n).map(|i| [xs[i], ys[i], alpha[i]]).collect(),
    }
}

fn build_bandit_bayesian(variant: u8, rng: &mut XorShift64) -> BayesianModel {
    let true_p = [0.22f32, 0.41, 0.58, 0.79, 0.49, 0.64, 0.35, 0.52];
    let (mut succ, mut fail, mut pulls) = ([1.0f32; 8], [1.0f32; 8], [1.0f32; 8]);
    for t in 1..=240usize {
        let arm = (0..8)
            .max_by(|&a, &b| {
                let mut score = |i: usize| {
                    if variant == 2 {
                        succ[i] / (succ[i] + fail[i]) + rng.next_normal() * 0.08
                    } else {
                        (succ[i] - 1.0) / pulls[i] + (2.0 * (t as f32).ln() / pulls[i]).sqrt()
                    }
                };
                let sa = score(a);
                let sb = score(b);
                sa.total_cmp(&sb)
            })
            .unwrap_or(0);
        pulls[arm] += 1.0;
        if rng.next_f32() < true_p[arm] {
            succ[arm] += 1.0;
        } else {
            fail[arm] += 1.0;
        }
    }
    let points = (0..8)
        .map(|i| {
            if variant == 2 {
                [succ[i], fail[i], true_p[i]]
            } else {
                let mean = (succ[i] - 1.0) / pulls[i];
                [
                    mean,
                    pulls[i],
                    mean + (2.0 * (240.0f32).ln() / pulls[i]).sqrt(),
                ]
            }
        })
        .collect();
    BayesianModel {
        variant,
        params: true_p.to_vec(),
        points,
    }
}

fn build_hmm_bayesian(variant: u8) -> BayesianModel {
    let a = [
        0.70f32, 0.20, 0.05, 0.05, 0.10, 0.70, 0.15, 0.05, 0.05, 0.15, 0.70, 0.10, 0.05, 0.05,
        0.20, 0.70,
    ];
    let obs = [0usize, 0, 1, 1, 2, 2, 3, 2];
    let (mut v, mut back) = (vec![[0.0f32; 4]; obs.len()], vec![[0usize; 4]; obs.len()]);
    for (s, slot) in v[0].iter_mut().enumerate().take(4) {
        *slot = 0.25f32.ln() + if s == obs[0] { 0.7f32 } else { 0.1f32 }.ln();
    }
    for t in 1..obs.len() {
        for j in 0..4 {
            let emit = if j == obs[t] { 0.7f32 } else { 0.1f32 }.ln();
            let (best_i, best_p) = (0..4)
                .map(|i| (i, v[t - 1][i] + a[i * 4 + j].ln()))
                .max_by(|x, y| x.1.total_cmp(&y.1))
                .unwrap_or((0, 0.0));
            v[t][j] = best_p + emit;
            back[t][j] = best_i;
        }
    }
    let mut path = vec![0usize; obs.len()];
    path[obs.len() - 1] = (0..4)
        .max_by(|&i, &j| v[obs.len() - 1][i].total_cmp(&v[obs.len() - 1][j]))
        .unwrap_or(0);
    for t in (1..obs.len()).rev() {
        path[t - 1] = back[t][path[t]];
    }
    let mut params = a.to_vec();
    params.push(
        (0..4)
            .map(|r| (a[r * 4..r * 4 + 4].iter().sum::<f32>() - 1.0).abs())
            .fold(0.0f32, f32::max),
    );
    BayesianModel {
        variant,
        params,
        points: (0..obs.len())
            .map(|t| [obs[t] as f32, path[t] as f32, v[t][path[t]]])
            .collect(),
    }
}

fn build_mcmc_bayesian(variant: u8, rng: &mut XorShift64) -> BayesianModel {
    let log_pi = |x: f32, y: f32| -> f32 {
        let d1 = -0.5 * ((x - 3.0) * (x - 3.0) + (y - 3.2) * (y - 3.2)) / 0.85;
        let d2 = -0.5 * ((x - 7.1) * (x - 7.1) + (y - 6.8) * (y - 6.8)) / 0.85;
        (d1.exp() + d2.exp()).max(1e-12).ln()
    };
    let (mut x, mut y) = (3.0f32, 3.2f32);
    let mut lp = log_pi(x, y);
    let mut pts = Vec::with_capacity(80);
    for step in 0..480 {
        let (nx, ny) = (
            (x + rng.next_normal() * 1.1).clamp(0.4, 9.6),
            (y + rng.next_normal() * 1.1).clamp(0.4, 9.6),
        );
        let nlp = log_pi(nx, ny);
        if rng.next_f32().max(1e-6).ln() < (nlp - lp) {
            x = nx;
            y = ny;
            lp = nlp;
        }
        if step >= 80 && step % 5 == 0 {
            pts.push([x, y, lp]);
        }
    }
    let half = pts.len() / 2;
    let m1 = pts[..half].iter().map(|p| p[0]).sum::<f32>() / half.max(1) as f32;
    let m2 = pts[half..].iter().map(|p| p[0]).sum::<f32>() / (pts.len() - half).max(1) as f32;
    let v1 = pts[..half].iter().map(|p| (p[0] - m1).powi(2)).sum::<f32>()
        / (half.saturating_sub(1)).max(1) as f32;
    let v2 = pts[half..].iter().map(|p| (p[0] - m2).powi(2)).sum::<f32>()
        / (pts.len() - half).saturating_sub(1).max(1) as f32;
    let w_var = (0.5 * (v1 + v2)).max(1e-6);
    let b_var = 0.5 * (m1 - m2).powi(2) * half as f32;
    let r_hat = (((half as f32 - 1.0) / half as f32) + b_var / (half as f32 * w_var))
        .max(1.0)
        .sqrt();
    let mean_all = pts.iter().map(|p| p[0]).sum::<f32>() / pts.len() as f32;
    let (mut ac_num, mut ac_den) = (0.0f32, 0.0f32);
    for i in 1..pts.len() {
        ac_num += (pts[i][0] - mean_all) * (pts[i - 1][0] - mean_all);
        ac_den += (pts[i - 1][0] - mean_all).powi(2);
    }
    let rho1 = (ac_num / ac_den.max(1e-6)).clamp(-0.95, 0.95);
    let ess = (pts.len() as f32 * (1.0 - rho1) / (1.0 + rho1)).max(1.0);
    BayesianModel {
        variant,
        params: vec![r_hat, ess],
        points: pts,
    }
}

pub fn build_bayesian(variant: u8) -> BayesianModel {
    let mut rng = XorShift64(0x5EED_BA10 + u64::from(variant) * 83);
    match variant {
        0 => build_nb_bayesian(variant, &mut rng),
        1 => build_gp_bayesian(variant, &mut rng),
        2 | 3 => build_bandit_bayesian(variant, &mut rng),
        4 => build_hmm_bayesian(variant),
        _ => build_mcmc_bayesian(variant, &mut rng),
    }
}

pub fn build_nlp_sparse(variant: u8) -> NlpSparseModel {
    let (labels, weights, matrix): (Vec<&str>, Vec<f32>, Vec<f32>) = match variant {
        0 => (
            vec![
                "pure rust simd",
                "zero regressions",
                "sha256 verified",
                "fast apr kernel",
                "flaky build step",
                "timeout failure",
                "memory leak bug",
                "broken pipeline",
            ],
            vec![2.1, 1.8, 1.6, 1.4, -1.3, -1.8, -2.0, -2.2],
            vec![],
        ),
        1 => (
            vec![
                "symplectic yoshida",
                "apr v2 format",
                "bashrs strict ci",
                "pmat complexity",
                "forjar converged",
                "kalman filter",
                "q4k quantization",
                "wasm zero-js",
            ],
            vec![0.94, 0.88, 0.76, 0.71, 0.65, 0.58, 0.49, 0.42],
            vec![],
        ),
        2 => (
            vec![
                "apr v2 format",
                "apr inspect sha256",
                "zero hand JS",
                "trueno simd matmul",
                "yoshida symplectic",
                "bashrs lint gate",
                "pmat satd zero",
                "forjar apply iac",
            ],
            vec![4.82, 4.15, 3.64, 3.21, 2.75, 2.38, 1.92, 1.44],
            vec![],
        ),
        3 => (
            vec![
                "cargo test --workspace",
                "cargo clippy -- -D",
                "cargo llvm-cov",
                "cargo fmt --check",
                "cargo build --release",
                "apr run ols",
                "bashrs lint",
                "pmat analyze",
            ],
            vec![0.38, 0.24, 0.16, 0.09, 0.06, 0.03, 0.02, 0.02],
            vec![],
        ),
        4 => (
            vec![
                "PAIML [B-ORG]",
                "released [O]",
                "aprender [B-TOOL]",
                "v0.75 [B-VER]",
                "and [O]",
                "bashrs [B-TOOL]",
                "for [O]",
                "Rust [B-ORG]",
            ],
            vec![4.2, 3.8, 4.5, 4.1, 3.9, 4.4, 3.7, 4.0],
            vec![1.0, 0.0, 1.0, 1.0, 1.0, 1.0],
        ),
        _ => (
            vec![
                "pure rust",
                "deterministic build",
                "zero javascript",
                "sha256 verified",
                "sovereign stack",
                "llvm coverage",
                "symplectic step",
                "apr inference",
            ],
            vec![-0.42, -0.51, -0.68, -0.74, -0.89, -1.04, -1.18, -1.35],
            vec![14.2, 7.9, 5.1, 3.84],
        ),
    };
    let metric = match variant {
        0 => weights.iter().map(|w| w.tanh().abs()).sum::<f32>() / weights.len() as f32,
        1 | 2 => weights.iter().sum::<f32>() / weights.len() as f32,
        3 => weights.iter().take(3).sum::<f32>(),
        4 => matrix.iter().sum::<f32>() / matrix.len().max(1) as f32,
        _ => (-weights.iter().sum::<f32>() / weights.len() as f32).exp(),
    };
    NlpSparseModel {
        variant,
        metric,
        labels: labels.into_iter().map(String::from).collect(),
        weights,
        matrix,
    }
}

/// Build deterministic `APR1` blobs for all 55 models in `MODEL_CATALOG`.
pub fn generate_all_blobs() -> Vec<(&'static str, Vec<u8>)> {
    MODEL_CATALOG
        .iter()
        .map(|spec| {
            let payload = match spec.kind {
                ModelKind::OlsLinear => build_ols_model().encode_payload(),
                ModelKind::KMeansLloyd => build_kmeans_model().encode_payload(),
                ModelKind::TinyMlp => build_mlp_model().encode_payload(),
                ModelKind::Linear1D => build_linear1d(spec.variant).encode_payload(),
                ModelKind::Linear2D => build_linear2d(spec.variant).encode_payload(),
                ModelKind::TreeEnsemble => build_tree_ensemble(spec.variant).encode_payload(),
                ModelKind::ClusterManifold => build_cluster_manifold(spec.variant).encode_payload(),
                ModelKind::NeuralNet => build_neural_net(spec.variant).encode_payload(),
                ModelKind::TimeSeries => build_timeseries(spec.variant).encode_payload(),
                ModelKind::Bayesian => build_bayesian(spec.variant).encode_payload(),
                ModelKind::NlpSparse => build_nlp_sparse(spec.variant).encode_payload(),
            };
            (
                spec.slug,
                encode_apr_variant(spec.kind, spec.variant, &payload),
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::AprModel;
    use crate::sha256::{hex_encode, sha256};

    #[test]
    fn generates_and_verifies_all_55_apr_blobs() {
        let blobs = generate_all_blobs();
        assert_eq!(blobs.len(), 55);
        for (spec, (slug, bytes)) in MODEL_CATALOG.iter().zip(&blobs) {
            assert_eq!(spec.slug, *slug);
            assert!(bytes.len() <= 20_000);
            let hash = hex_encode(&sha256(bytes));
            let decoded =
                AprModel::from_bytes_spec(bytes, Some(&hash), Some(*spec)).expect("valid apr blob");
            let m0 = decoded.format_metric(None);
            let m1 = decoded.format_metric(Some([3.5, 4.2]));
            assert!(!m0.is_empty() && !m1.is_empty());
        }
    }

    #[test]
    fn wave1_models_satisfy_original_invariants() {
        let ols = build_ols_model();
        assert!(ols.r2 > 0.90);
        let q = ols.predict_query(5.0, 10.0);
        assert!((q.y_hat - (ols.w * 5.0 + ols.b)).abs() < 1e-5);
        let (lo, hi) = ols.confidence_band(5.0);
        assert!(lo <= hi);

        let km = build_kmeans_model();
        assert_eq!(km.centroids.len(), 3);
        assert_eq!(km.points.len(), 60);
        let qa = km.assign(km.centroids[1][0], km.centroids[1][1]);
        assert_eq!(qa.cluster, 1);
        assert!(qa.dist < 1e-5);

        let mlp = build_mlp_model();
        assert!(mlp.train_accuracy() >= 0.92);
        for &(x, y) in &[(-1.0, -1.0), (1.0, 1.0), (-1.0, 1.0), (1.0, -1.0)] {
            let p = mlp.forward(x, y);
            assert!(((p[0] + p[1]) - 1.0).abs() < 1e-6);
        }

        let cnn = build_neural_net(0);
        for d in 0..4 {
            let p = cnn.cnn_classify(d);
            let best = p
                .iter()
                .enumerate()
                .max_by(|a, b| a.1.total_cmp(b.1))
                .map_or(9, |(i, _)| i);
            assert_eq!(best, d);
            assert!(p[d] > 0.95);
        }

        let gp = build_bayesian(1);
        let (mu, sd) = gp.gp_predict(gp.points[0][0]);
        assert!((mu - gp.points[0][1]).abs() < 1.5);
        assert!(sd > 0.0);
    }

    #[test]
    fn metric_helpers_cover_edge_cases() {
        assert!((roc_auc_binary(&[]) - 0.5).abs() < 1e-6);
        assert!((roc_auc_binary(&[(0.5, true), (0.5, false)]) - 0.5).abs() < 1e-6);
        assert!((silhouette_score(&[]) - 0.0).abs() < 1e-6);
        assert!(silhouette_score(&[[0.0, 0.0, 0.0], [5.0, 5.0, 1.0]]) > 0.9);
        assert!((silhouette_score(&[[0.0, 0.0, 0.0], [1.0, 1.0, 0.0]]) - 0.0).abs() < 1e-6);
        assert!((series_r2(&[], &[]) - 0.0).abs() < 1e-6);
    }
}
