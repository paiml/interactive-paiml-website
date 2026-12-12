//! N03 (`bias-variance-regularization`): Disclosed deterministic synthetic generator
//! (fixed train/val split before sweep), Chebyshev `[-1, 1]` basis (`1 <= degree <= 12`),
//! standardized features, unpenalized intercept, partial-pivoted Gauss-Jordan Ridge,
//! and soft-thresholding coordinate descent Lasso with convergence assertion.

use crate::crypto::{derive_cell_seed, ChaCha8Rng};
use crate::dag::{DagGraph, DagStages, NodeKind, SelectionMask};
use crate::fmt::{
    cos_compact, fmt_fixed2, fmt_fixed4, parse_f64_decimal, parse_i32_decimal, parse_kv_pairs,
    sin_compact,
};
use gg_core::{
    clamp_f64, compile_plot, AxisScale, Domain, FacetWrap, Layer, PanelSpec, PlotIr, PlotSpec,
    ACCENT, BLUE, CORAL, GREEN,
};

/// Parsed parameters for N03.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct N03Params {
    pub degree: i32,
    pub lambda: f64,
    pub noise_std: f64,
    /// `0` = Ridge (L2), `1` = Lasso (L1).
    pub model: i32,
}

impl Default for N03Params {
    fn default() -> Self {
        Self {
            degree: 5,
            lambda: 0.05,
            noise_std: 0.25,
            model: 0,
        }
    }
}

impl N03Params {
    /// Canonical `key=val` serialization.
    pub fn to_spec_string(self) -> String {
        let mut s = String::with_capacity(64);
        s.push_str("degree=");
        crate::colab::push_i32(&mut s, self.degree);
        s.push_str("\nlambda=");
        s.push_str(&fmt_fixed4(self.lambda));
        s.push_str("\nnoise_std=");
        s.push_str(&fmt_fixed2(self.noise_std));
        s.push_str("\nmodel=");
        crate::colab::push_i32(&mut s, self.model);
        s
    }

    fn apply_kv(&mut self, k: &str, v: &str) -> Result<(), String> {
        match k {
            "degree" => self.degree = parse_i32_decimal(v).ok_or("invalid degree")?,
            "lambda" => self.lambda = parse_f64_decimal(v).ok_or("invalid lambda")?,
            "noise_std" => self.noise_std = parse_f64_decimal(v).ok_or("invalid noise_std")?,
            "model" => self.model = parse_i32_decimal(v).ok_or("invalid model")?.clamp(0, 1),
            _ => {
                let mut e = String::from("unknown N03 param '");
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

/// Fitted regularized Chebyshev model with unpenalized intercept.
#[derive(Clone, Debug)]
pub struct RegularizedFit {
    pub intercept: f64,
    pub weights: Vec<f64>,
    pub means: Vec<f64>,
    pub stds: Vec<f64>,
    pub converged: bool,
    pub max_delta: f64,
}

impl RegularizedFit {
    /// Predict `y` at raw `x in [-1, 1]`.
    pub fn predict(&self, x: f64) -> f64 {
        let basis = chebyshev_basis(x, self.weights.len());
        let mut y = self.intercept;
        for (j, &bv) in basis.iter().enumerate().take(self.weights.len()) {
            y += self.weights[j] * (bv - self.means[j]) / self.stds[j];
        }
        y
    }
}

/// Evaluated N03 reactive notebook output.
#[derive(Clone, Debug)]
pub struct N03Evaluation {
    pub plot: PlotIr,
    pub table_headers: Vec<String>,
    pub table_rows: Vec<Vec<String>>,
    pub assertion_ok: bool,
    pub assertion_msg: String,
    pub telemetry: String,
    pub train_mse: f64,
    pub val_mse: f64,
}

/// Build the strictly acyclic reactive DAG for N03.
pub fn build_dag() -> DagGraph {
    let mut g = DagGraph::new();
    let _ = g.add_node("src_synth", NodeKind::SourceDataset, &[]);
    let _ = g.add_node("src_params", NodeKind::SourceParam, &[]);
    let _ = g.add_node("src_selection", NodeKind::SourceSelection, &[]);
    let _ = g.add_node(
        "xf_chebyshev_fit",
        NodeKind::Transform,
        &["src_synth", "src_params", "src_selection"],
    );
    let _ = g.add_node("view_plot", NodeKind::ViewPlot, &["xf_chebyshev_fit"]);
    let _ = g.add_node("view_table", NodeKind::ViewTable, &["xf_chebyshev_fit"]);
    let _ = g.add_node(
        "view_assert",
        NodeKind::ViewAssertion,
        &["xf_chebyshev_fit"],
    );
    g
}

fn true_fn(x: f64) -> f64 {
    sin_compact(core::f64::consts::PI * x) + 0.30 * x * x
}

fn next_normal(rng: &mut ChaCha8Rng) -> f64 {
    let u1 = clamp_f64(rng.next_f64(), 1e-12, 1.0 - 1e-12);
    let u2 = rng.next_f64();
    (-2.0 * u1.ln()).sqrt() * cos_compact(core::f64::consts::TAU * u2)
}

/// Disclosed deterministic synthetic train/val split generated once before degree sweep.
pub fn generate_split(noise_std: f64) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
    let mut rng = ChaCha8Rng::from_seed(derive_cell_seed(2025, "n03-split", "fixed-v1"));
    let mut tx = Vec::with_capacity(40);
    let mut ty = Vec::with_capacity(40);
    let mut vx = Vec::with_capacity(40);
    let mut vy = Vec::with_capacity(40);
    let sig = noise_std.max(0.0);
    for i in 0..80 {
        let x = -1.0 + 2.0 * ((i as f64) + 0.5) / 80.0;
        let y = true_fn(x) + sig * next_normal(&mut rng);
        if i % 2 == 0 {
            tx.push(x);
            ty.push(y);
        } else {
            vx.push(x);
            vy.push(y);
        }
    }
    (tx, ty, vx, vy)
}

/// Evaluate Chebyshev orthogonal polynomials `T_1(x) .. T_degree(x)` on `[-1, 1]`.
pub fn chebyshev_basis(x: f64, degree: usize) -> Vec<f64> {
    let d = degree.max(1);
    let mut out = Vec::with_capacity(d);
    let mut t_prev = 1.0;
    let mut t_curr = x;
    out.push(t_curr);
    for _ in 2..=d {
        let t_next = 2.0 * x * t_curr - t_prev;
        out.push(t_next);
        t_prev = t_curr;
        t_curr = t_next;
    }
    out
}

fn standardize_design(xs: &[f64], degree: usize) -> (Vec<Vec<f64>>, Vec<f64>, Vec<f64>) {
    let n = xs.len().max(1);
    let nf = n as f64;
    let raw: Vec<Vec<f64>> = xs.iter().map(|&x| chebyshev_basis(x, degree)).collect();
    let mut means = vec![0.0; degree];
    let mut stds = vec![1.0; degree];
    for j in 0..degree {
        let m = raw.iter().map(|r| r[j]).sum::<f64>() / nf;
        let var = raw.iter().map(|r| (r[j] - m) * (r[j] - m)).sum::<f64>() / nf;
        means[j] = m;
        stds[j] = var.sqrt().max(1e-9);
    }
    let z: Vec<Vec<f64>> = raw
        .iter()
        .map(|r| (0..degree).map(|j| (r[j] - means[j]) / stds[j]).collect())
        .collect();
    (z, means, stds)
}

fn find_pivot_row(a: &[Vec<f64>], col: usize) -> usize {
    let mut piv = col;
    let mut best = a[col][col].abs();
    for (r, row) in a.iter().enumerate().skip(col + 1) {
        if row[col].abs() > best {
            best = row[col].abs();
            piv = r;
        }
    }
    piv
}

fn eliminate_column(a: &mut [Vec<f64>], b: &mut [f64], col: usize) {
    let p = b.len();
    let diag = a[col][col];
    let inv = if diag.abs() > 1e-12 { 1.0 / diag } else { 0.0 };
    for cell in a[col].iter_mut().skip(col) {
        *cell *= inv;
    }
    b[col] *= inv;
    let pivot_row = a[col].clone();
    for r in 0..p {
        if r != col {
            let factor = a[r][col];
            for (dst, &src) in a[r][col..p].iter_mut().zip(&pivot_row[col..p]) {
                *dst -= factor * src;
            }
            b[r] -= factor * b[col];
        }
    }
}

fn solve_gauss_jordan(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Vec<f64> {
    for col in 0..b.len() {
        let piv = find_pivot_row(&a, col);
        a.swap(col, piv);
        b.swap(col, piv);
        eliminate_column(&mut a, &mut b, col);
    }
    b
}

/// Fit Ridge regression via partial-pivoted Gauss-Jordan with unpenalized intercept.
pub fn fit_ridge(xs: &[f64], ys: &[f64], degree: usize, lambda: f64) -> RegularizedFit {
    let n = xs.len().max(1) as f64;
    let intercept = ys.iter().sum::<f64>() / n;
    let (z, means, stds) = standardize_design(xs, degree);
    let mut gram = vec![vec![0.0; degree]; degree];
    let mut rhs = vec![0.0; degree];
    for i in 0..xs.len() {
        let yc = ys[i] - intercept;
        for j in 0..degree {
            rhs[j] += z[i][j] * yc / n;
            for k in 0..degree {
                gram[j][k] += z[i][j] * z[i][k] / n;
            }
        }
    }
    for (j, row) in gram.iter_mut().enumerate() {
        row[j] += lambda.max(0.0);
    }
    let weights = solve_gauss_jordan(gram, rhs);
    RegularizedFit {
        intercept,
        weights,
        means,
        stds,
        converged: true,
        max_delta: 0.0,
    }
}

fn soft_threshold(z: f64, lam: f64) -> f64 {
    if z > lam {
        z - lam
    } else if z < -lam {
        z + lam
    } else {
        0.0
    }
}

/// Fit Lasso regression via cyclic soft-thresholding coordinate descent with unpenalized intercept.
pub fn fit_lasso_cd(xs: &[f64], ys: &[f64], degree: usize, lambda: f64) -> RegularizedFit {
    let n = xs.len().max(1) as f64;
    let intercept = ys.iter().sum::<f64>() / n;
    let (z, means, stds) = standardize_design(xs, degree);
    let mut w = vec![0.0; degree];
    let mut resid: Vec<f64> = ys.iter().map(|&y| y - intercept).collect();
    let lam = lambda.max(0.0);
    let mut max_delta = 0.0_f64;
    for _ in 0..300 {
        max_delta = 0.0;
        for j in 0..degree {
            let old = w[j];
            let mut rho = 0.0;
            for i in 0..xs.len() {
                rho += z[i][j] * (resid[i] + old * z[i][j]);
            }
            let new_w = soft_threshold(rho / n, lam);
            let dw = new_w - old;
            if dw.abs() > 0.0 {
                for i in 0..xs.len() {
                    resid[i] -= dw * z[i][j];
                }
                w[j] = new_w;
                max_delta = max_delta.max(dw.abs());
            }
        }
        if max_delta < 1e-7 {
            break;
        }
    }
    RegularizedFit {
        intercept,
        weights: w,
        means,
        stds,
        converged: max_delta < 1e-5,
        max_delta,
    }
}

fn mse(xs: &[f64], ys: &[f64], fit: &RegularizedFit) -> f64 {
    let n = xs.len().max(1) as f64;
    xs.iter()
        .zip(ys.iter())
        .map(|(&x, &y)| {
            let e = fit.predict(x) - y;
            e * e
        })
        .sum::<f64>()
        / n
}

fn filter_train_split(
    tx_all: Vec<f64>,
    ty_all: Vec<f64>,
    selection: &SelectionMask,
) -> (Vec<f64>, Vec<f64>) {
    let mut tx = Vec::new();
    let mut ty = Vec::new();
    for i in 0..tx_all.len() {
        if selection.is_empty() || selection.is_selected(i) {
            tx.push(tx_all[i]);
            ty.push(ty_all[i]);
        }
    }
    if tx.len() < 4 {
        (tx_all, ty_all)
    } else {
        (tx, ty)
    }
}

fn fit_by_model(model: i32, tx: &[f64], ty: &[f64], d: usize, lam: f64) -> RegularizedFit {
    if model == 0 {
        fit_ridge(tx, ty, d, lam)
    } else {
        fit_lasso_cd(tx, ty, d, lam)
    }
}

fn sweep_degrees(
    params: N03Params,
    deg: usize,
    tx: &[f64],
    ty: &[f64],
    vx: &[f64],
    vy: &[f64],
) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<Vec<String>>) {
    let lam = params.lambda.max(0.0);
    let (mut degs, mut tr_curve, mut va_curve, mut rows) = (
        Vec::with_capacity(12),
        Vec::with_capacity(12),
        Vec::with_capacity(12),
        Vec::new(),
    );
    for d in 1..=12 {
        let f = fit_by_model(params.model, tx, ty, d, lam);
        let tm = mse(tx, ty, &f);
        let vm = mse(vx, vy, &f);
        degs.push(d as f64);
        tr_curve.push(tm);
        va_curve.push(vm);
        if matches!(d, 1 | 3 | 8 | 12) || d == deg {
            let l1: f64 = f.weights.iter().map(|w| w.abs()).sum();
            let mut ds = String::from("deg=");
            crate::colab::push_u32(&mut ds, d as u32);
            rows.push(vec![ds, fmt_fixed4(tm), fmt_fixed4(vm), fmt_fixed4(l1)]);
        }
    }
    (degs, tr_curve, va_curve, rows)
}

fn n03_domain_ok(params: N03Params) -> bool {
    (1..=12).contains(&params.degree)
        && params.lambda >= 0.0
        && params.lambda.is_finite()
        && params.noise_std >= 0.0
}

fn n03_assertion(
    params: N03Params,
    deg: usize,
    fit: &RegularizedFit,
    mean_y: f64,
    train_mse: f64,
    val_mse: f64,
) -> (bool, String) {
    let domain_ok = n03_domain_ok(params);
    let ok = domain_ok
        && fit.converged
        && (fit.intercept - mean_y).abs() < 1e-9
        && train_mse.is_finite()
        && val_mse.is_finite();
    let mode_name = if params.model == 0 { "Ridge" } else { "Lasso" };
    let mut msg = String::with_capacity(96);
    if ok {
        msg.push_str("OK: ");
        msg.push_str(mode_name);
        msg.push_str(" deg=");
        crate::colab::push_u32(&mut msg, deg as u32);
        msg.push_str(" converged (dw=");
        msg.push_str(&fmt_fixed4(fit.max_delta));
        msg.push_str("), unpenalized b0=");
        msg.push_str(&fmt_fixed4(fit.intercept));
        msg.push_str(", val_mse=");
        msg.push_str(&fmt_fixed4(val_mse));
    } else {
        msg.push_str("FALSIFIED: domain_ok=");
        msg.push_str(if domain_ok { "true" } else { "false" });
        msg.push_str(" converged=");
        msg.push_str(if fit.converged { "true" } else { "false" });
        msg.push_str(" deg=");
        crate::colab::push_i32(&mut msg, params.degree);
        msg.push_str(" lambda=");
        msg.push_str(&fmt_fixed4(params.lambda));
    }
    (ok, msg)
}

struct N03Runner<'a> {
    params: N03Params,
    selection: &'a SelectionMask,
    width: f64,
    height: f64,
    deg: usize,
    lam: f64,
    tx: Vec<f64>,
    ty: Vec<f64>,
    vx: Vec<f64>,
    vy: Vec<f64>,
    active_fit: RegularizedFit,
    train_mse: f64,
    val_mse: f64,
    mean_y: f64,
    degs: Vec<f64>,
    tr_curve: Vec<f64>,
    va_curve: Vec<f64>,
    table_headers: Vec<String>,
    table_rows: Vec<Vec<String>>,
    plot: PlotIr,
    assertion_ok: bool,
    assertion_msg: String,
}

impl DagStages for N03Runner<'_> {
    fn transform(&mut self) {
        let (tx_all, ty_all, vx_all, vy_all) = generate_split(self.params.noise_std);
        (self.tx, self.ty) = filter_train_split(tx_all, ty_all, self.selection);
        (self.vx, self.vy) = (vx_all, vy_all);
        self.active_fit = fit_by_model(self.params.model, &self.tx, &self.ty, self.deg, self.lam);
        self.train_mse = mse(&self.tx, &self.ty, &self.active_fit);
        self.val_mse = mse(&self.vx, &self.vy, &self.active_fit);
        self.mean_y = self.ty.iter().sum::<f64>() / (self.ty.len() as f64);
        (self.degs, self.tr_curve, self.va_curve, self.table_rows) = sweep_degrees(
            self.params,
            self.deg,
            &self.tx,
            &self.ty,
            &self.vx,
            &self.vy,
        );
    }

    fn view_plot(&mut self) {
        self.plot = build_n03_plot(
            &self.tx,
            &self.ty,
            &self.vx,
            &self.vy,
            &self.active_fit,
            &self.degs,
            &self.tr_curve,
            &self.va_curve,
            self.width,
            self.height,
        );
    }

    fn view_table(&mut self) {
        self.table_headers = vec![
            "Degree".into(),
            "Train MSE".into(),
            "Val MSE".into(),
            "||w||_1".into(),
        ];
    }

    fn view_assertion(&mut self) {
        (self.assertion_ok, self.assertion_msg) = n03_assertion(
            self.params,
            self.deg,
            &self.active_fit,
            self.mean_y,
            self.train_mse,
            self.val_mse,
        );
    }
}

/// Evaluate N03 reactive DAG for given parameters, selection, and viewport dimensions.
pub fn evaluate(
    params: N03Params,
    selection: &SelectionMask,
    width: f64,
    height: f64,
) -> N03Evaluation {
    let deg = params.degree.clamp(1, 12) as usize;
    let lam = params.lambda.max(0.0);
    let mut r = N03Runner {
        params,
        selection,
        width,
        height,
        deg,
        lam,
        tx: Vec::new(),
        ty: Vec::new(),
        vx: Vec::new(),
        vy: Vec::new(),
        active_fit: RegularizedFit {
            intercept: 0.0,
            weights: Vec::new(),
            means: Vec::new(),
            stds: Vec::new(),
            converged: true,
            max_delta: 0.0,
        },
        train_mse: 0.0,
        val_mse: 0.0,
        mean_y: 0.0,
        degs: Vec::new(),
        tr_curve: Vec::new(),
        va_curve: Vec::new(),
        table_headers: Vec::new(),
        table_rows: Vec::new(),
        plot: PlotIr::new(width, height, ""),
        assertion_ok: false,
        assertion_msg: String::new(),
    };
    build_dag().run(&mut r);

    let mode_name = if params.model == 0 { "Ridge" } else { "Lasso" };
    let mut telemetry = String::with_capacity(140);
    telemetry.push_str("N03 | ");
    telemetry.push_str(mode_name);
    telemetry.push_str(" deg=");
    crate::colab::push_u32(&mut telemetry, deg as u32);
    telemetry.push_str(" lam=");
    telemetry.push_str(&fmt_fixed4(lam));
    telemetry.push_str(" | train=");
    telemetry.push_str(&fmt_fixed4(r.train_mse));
    telemetry.push_str(" val=");
    telemetry.push_str(&fmt_fixed4(r.val_mse));
    telemetry.push_str(" | digest=");
    telemetry.push_str(&r.plot.digest_hex());
    telemetry.push_str(" | ");
    telemetry.push_str(&r.assertion_msg);

    N03Evaluation {
        plot: r.plot,
        table_headers: r.table_headers,
        table_rows: r.table_rows,
        assertion_ok: r.assertion_ok,
        assertion_msg: r.assertion_msg,
        telemetry,
        train_mse: r.train_mse,
        val_mse: r.val_mse,
    }
}

#[allow(clippy::too_many_arguments)]
fn build_n03_plot(
    tx: &[f64],
    ty: &[f64],
    vx: &[f64],
    vy: &[f64],
    fit: &RegularizedFit,
    degs: &[f64],
    tr_curve: &[f64],
    va_curve: &[f64],
    width: f64,
    height: f64,
) -> PlotIr {
    let grid_x: Vec<f64> = (0..=60).map(|i| -1.0 + 2.0 * (i as f64) / 60.0).collect();
    let pred_y: Vec<f64> = grid_x.iter().map(|&x| fit.predict(x)).collect();
    let true_y: Vec<f64> = grid_x.iter().map(|&x| true_fn(x)).collect();
    let p1 = PanelSpec {
        title: "Fit (Amber) vs True (Green) | Train (Blue) Val (Coral)".into(),
        x_domain: Domain::new(-1.05, 1.05),
        y_domain: Domain::new(-1.6, 1.8),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers: vec![
            Layer::points(tx.to_vec(), ty.to_vec(), BLUE),
            Layer::points(vx.to_vec(), vy.to_vec(), CORAL),
            Layer::path(grid_x.clone(), true_y, GREEN),
            Layer::path(grid_x, pred_y, ACCENT),
        ],
    };
    let max_mse = tr_curve
        .iter()
        .chain(va_curve.iter())
        .copied()
        .fold(0.2_f64, f64::max)
        .min(2.5);
    let p2 = PanelSpec {
        title: "Bias-Variance Sweep (Blue=Train, Coral=Val MSE)".into(),
        x_domain: Domain::new(1.0, 12.0),
        y_domain: Domain::new(0.0, max_mse * 1.1),
        x_scale: AxisScale::Linear,
        y_scale: AxisScale::Linear,
        layers: vec![
            Layer::path(degs.to_vec(), tr_curve.to_vec(), BLUE),
            Layer::path(degs.to_vec(), va_curve.to_vec(), CORAL),
        ],
    };
    compile_plot(&PlotSpec {
        title: "Chebyshev Bias-Variance & Ridge/Lasso Regularization".into(),
        x_label: "x / Degree".into(),
        y_label: "y / MSE".into(),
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
    fn n03_ridge_lasso_and_falsification_work() {
        let def = N03Params::default();
        assert_eq!(N03Params::parse(&def.to_spec_string()).unwrap(), def);
        assert!(N03Params::parse("bad=1").is_err());

        let sel = SelectionMask::all_selected(40);
        let ev_ridge = evaluate(def, &sel, 640.0, 360.0);
        assert!(ev_ridge.assertion_ok, "{}", ev_ridge.assertion_msg);
        assert!(ev_ridge.val_mse < 0.35);

        // Lasso mode + sparse soft-thresholding
        let lasso = N03Params {
            model: 1,
            lambda: 0.08,
            ..def
        };
        let ev_lasso = evaluate(lasso, &sel, 640.0, 360.0);
        assert!(ev_lasso.assertion_ok, "{}", ev_lasso.assertion_msg);

        // Empty selection fallback
        let tiny_sel = SelectionMask::empty(40);
        assert!(evaluate(def, &tiny_sel, 375.0, 480.0).assertion_ok);

        // Falsification via negative lambda
        let bad = N03Params {
            lambda: -0.5,
            ..def
        };
        let ev_bad = evaluate(bad, &sel, 640.0, 360.0);
        assert!(!ev_bad.assertion_ok);
        assert!(ev_bad.assertion_msg.starts_with("FALSIFIED:"));

        // Cover negative soft_threshold and partial-pivoting row swap
        assert!((soft_threshold(-1.0, 0.2) + 0.8).abs() < 1e-9);
        let piv = solve_gauss_jordan(vec![vec![0.0, 1.0], vec![2.0, 0.0]], vec![3.0, 4.0]);
        assert!((piv[0] - 2.0).abs() < 1e-9 && (piv[1] - 3.0).abs() < 1e-9);
    }

    #[test]
    fn n03_soft_threshold_positive_and_zero_branches() {
        // Positive branch: z - lam (a mutant z + lam gives 0.7)
        assert!((soft_threshold(0.5, 0.2) - 0.3).abs() < 1e-9);
        // Inside the dead zone, and the exact lower boundary, both give 0
        assert!(soft_threshold(0.1, 0.2).abs() < 1e-9);
        assert!(soft_threshold(-0.2, 0.2).abs() < 1e-9);
    }

    #[test]
    fn n03_filter_train_split_fallback_threshold() {
        let tx_all: Vec<f64> = (0..40).map(|i| i as f64).collect();
        let ty_all = tx_all.clone();
        // Three selected rows: below 4, so the full 40 rows fall back (a 4 -> 3 mutant keeps 3)
        let mut three = SelectionMask::empty(40);
        for i in 0..3 {
            three.select(i);
        }
        let (tx, _) = filter_train_split(tx_all.clone(), ty_all.clone(), &three);
        assert_eq!(tx.len(), 40);
        // Four selected rows: exactly 4 are kept
        let mut four = SelectionMask::empty(40);
        for i in 0..4 {
            four.select(i);
        }
        let (tx, _) = filter_train_split(tx_all, ty_all, &four);
        assert_eq!(tx, vec![0.0, 1.0, 2.0, 3.0]);
    }
}

#[cfg(test)]
mod model_clamp_pin_tests {
    use super::*;

    fn parsed_model(spec: &str) -> i32 {
        N03Params::parse(spec).unwrap().model
    }

    #[test]
    fn parse_model_clamps_to_zero_one_range() {
        // Both bounds accepted as-is.
        assert_eq!(parsed_model("model=0"), 0);
        assert_eq!(parsed_model("model=1"), 1);
        // One over the upper bound clamps down to 1.
        assert_eq!(parsed_model("model=2"), 1);
        // One under the lower bound clamps up to 0.
        assert_eq!(parsed_model("model=-1"), 0);
    }
}
