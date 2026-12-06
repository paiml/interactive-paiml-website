//! Canvas2D visualization and domain coordinate mapping for all 55 `APR1` models.

use crate::models::AprModel;

#[cfg(target_arch = "wasm32")]
use crate::models::{
    BayesianModel, ClusterManifoldModel, KMeansModel, Linear1DModel, Linear2DModel, MlpModel,
    NeuralNetModel, NlpSparseModel, OlsModel, TimeSeriesModel, TreeEnsembleModel,
};
#[cfg(target_arch = "wasm32")]
use std::f64::consts::TAU;
#[cfg(target_arch = "wasm32")]
use web_sys::CanvasRenderingContext2d;

/// 2D plotting viewport bounds in model domain space.
#[derive(Debug, Clone, Copy)]
pub struct PlotBounds {
    pub x_min: f32,
    pub x_max: f32,
    pub y_min: f32,
    pub y_max: f32,
    pub pad: f32,
}

impl PlotBounds {
    pub fn for_model(model: &AprModel) -> Self {
        match model {
            AprModel::Ols(_) | AprModel::Linear1D(_) => Self {
                x_min: 0.0,
                x_max: 10.0,
                y_min: 0.0,
                y_max: 20.0,
                pad: 32.0,
            },
            AprModel::Tree(m) if m.is_1d() => Self {
                x_min: 0.0,
                x_max: 10.0,
                y_min: 0.0,
                y_max: 20.0,
                pad: 30.0,
            },
            AprModel::KMeans(_)
            | AprModel::Cluster(_)
            | AprModel::TimeSeries(_)
            | AprModel::Bayesian(_)
            | AprModel::Nlp(_) => Self {
                x_min: 0.0,
                x_max: 10.0,
                y_min: 0.0,
                y_max: 10.0,
                pad: 28.0,
            },
            AprModel::Mlp(_) | AprModel::Linear2D(_) | AprModel::Tree(_) | AprModel::Neural(_) => {
                Self {
                    x_min: -2.2,
                    x_max: 2.2,
                    y_min: -2.2,
                    y_max: 2.2,
                    pad: 28.0,
                }
            }
        }
    }

    pub fn to_px(&self, x: f32, y: f32, w: f32, h: f32) -> (f64, f64) {
        let pw = (w - 2.0 * self.pad).max(1.0);
        let ph = (h - 2.0 * self.pad).max(1.0);
        let nx = (x - self.x_min) / (self.x_max - self.x_min);
        let ny = (y - self.y_min) / (self.y_max - self.y_min);
        (
            (self.pad + nx * pw) as f64,
            (self.pad + (1.0 - ny) * ph) as f64,
        )
    }

    pub fn from_px(&self, px: f32, py: f32, w: f32, h: f32) -> [f32; 2] {
        if !px.is_finite() || !py.is_finite() || !w.is_finite() || !h.is_finite() {
            return [
                0.5 * (self.x_min + self.x_max),
                0.5 * (self.y_min + self.y_max),
            ];
        }
        let pw = (w - 2.0 * self.pad).max(1.0);
        let ph = (h - 2.0 * self.pad).max(1.0);
        let nx = ((px - self.pad) / pw).clamp(0.0, 1.0);
        let ny = (1.0 - (py - self.pad) / ph).clamp(0.0, 1.0);
        [
            self.x_min + nx * (self.x_max - self.x_min),
            self.y_min + ny * (self.y_max - self.y_min),
        ]
    }
}

#[cfg(target_arch = "wasm32")]
const BG_OBSIDIAN: &str = "#0a0a0a";
#[cfg(target_arch = "wasm32")]
const GRID_LINE: &str = "#1f1f1f";
#[cfg(target_arch = "wasm32")]
const AMBER_GOLD: &str = "#ffb000";
#[cfg(target_arch = "wasm32")]
const CYAN: &str = "#38bdf8";
#[cfg(target_arch = "wasm32")]
const EMERALD: &str = "#00d26a";
#[cfg(target_arch = "wasm32")]
const CORAL: &str = "#ff5d3b";
#[cfg(target_arch = "wasm32")]
const INK_LIGHT: &str = "#ebe7dd";

#[cfg(target_arch = "wasm32")]
fn tint_rgba(hue: u8, strength: f32) -> &'static str {
    let tier = if strength < 0.28 {
        0
    } else if strength < 0.55 {
        1
    } else {
        2
    };
    match (hue % 4, tier) {
        (0, 0) => "rgba(255,176,0,0.10)",
        (0, 1) => "rgba(255,176,0,0.24)",
        (0, _) => "rgba(255,176,0,0.42)",
        (1, 0) => "rgba(56,189,248,0.10)",
        (1, 1) => "rgba(56,189,248,0.24)",
        (1, _) => "rgba(56,189,248,0.42)",
        (2, 0) => "rgba(0,210,106,0.10)",
        (2, 1) => "rgba(0,210,106,0.24)",
        (2, _) => "rgba(0,210,106,0.42)",
        (_, 0) => "rgba(255,93,59,0.10)",
        (_, 1) => "rgba(255,93,59,0.24)",
        _ => "rgba(255,93,59,0.42)",
    }
}

#[cfg(target_arch = "wasm32")]
pub fn render_model(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    model: &AprModel,
    query: Option<[f32; 2]>,
) {
    let bounds = PlotBounds::for_model(model);
    draw_background(ctx, w, h, &bounds);
    match model {
        AprModel::Ols(m) => render_ols(ctx, w, h, &bounds, m, query),
        AprModel::KMeans(m) => render_kmeans(ctx, w, h, &bounds, m, query),
        AprModel::Mlp(m) => render_mlp(ctx, w, h, &bounds, m, query),
        AprModel::Linear1D(m) => render_linear1d(ctx, w, h, &bounds, m, query),
        AprModel::Linear2D(m) => render_linear2d(ctx, w, h, &bounds, m, query),
        AprModel::Tree(m) => render_tree(ctx, w, h, &bounds, m, query),
        AprModel::Cluster(m) => render_cluster(ctx, w, h, &bounds, m, query),
        AprModel::Neural(m) => render_neural(ctx, w, h, &bounds, m, query),
        AprModel::TimeSeries(m) => render_timeseries(ctx, w, h, &bounds, m, query),
        AprModel::Bayesian(m) => render_bayesian(ctx, w, h, &bounds, m, query),
        AprModel::Nlp(m) => render_nlp(ctx, w, h, &bounds, m, query),
    }
}

#[cfg(target_arch = "wasm32")]
fn draw_background(ctx: &CanvasRenderingContext2d, w: f32, h: f32, bounds: &PlotBounds) {
    ctx.set_fill_style_str(BG_OBSIDIAN);
    ctx.fill_rect(0.0, 0.0, w as f64, h as f64);
    ctx.set_stroke_style_str(GRID_LINE);
    ctx.set_line_width(1.0);
    for i in 0..=4 {
        let t = i as f32 / 4.0;
        let x = bounds.x_min + t * (bounds.x_max - bounds.x_min);
        let (px, y0) = bounds.to_px(x, bounds.y_min, w, h);
        let (_, y1) = bounds.to_px(x, bounds.y_max, w, h);
        ctx.begin_path();
        ctx.move_to(px, y0);
        ctx.line_to(px, y1);
        ctx.stroke();

        let y = bounds.y_min + t * (bounds.y_max - bounds.y_min);
        let (x0, py) = bounds.to_px(bounds.x_min, y, w, h);
        let (x1, _) = bounds.to_px(bounds.x_max, y, w, h);
        ctx.begin_path();
        ctx.move_to(x0, py);
        ctx.line_to(x1, py);
        ctx.stroke();
    }
}

#[cfg(target_arch = "wasm32")]
#[inline(never)]
fn draw_pts3(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    pts: &[[f32; 3]],
    binary: bool,
    swap_yz: bool,
) {
    for &[x, a, b] in pts {
        let (y, c) = if swap_yz { (b, 1.0) } else { (a, b) };
        let (px, py) = bounds.to_px(x, y, w, h);
        let col = if binary {
            if c > 0.5 {
                CYAN
            } else {
                AMBER_GOLD
            }
        } else if c < 0.0 {
            CORAL
        } else {
            palette_color(c as usize)
        };
        fill_circle(ctx, px, py, 3.6, col);
    }
}

#[cfg(target_arch = "wasm32")]
#[inline(never)]
fn draw_residual_query(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    qx: f32,
    qy: f32,
    y_hat: f32,
) {
    let (px, py_obs) = bounds.to_px(qx, qy, w, h);
    let (_, py_hat) = bounds.to_px(qx, y_hat, w, h);
    ctx.set_stroke_style_str(EMERALD);
    ctx.set_line_width(2.0);
    ctx.begin_path();
    ctx.move_to(px, py_obs);
    ctx.line_to(px, py_hat);
    ctx.stroke();
    draw_query_dot(ctx, bounds, w, h, [qx, qy]);
    fill_circle(ctx, px, py_hat, 4.5, AMBER_GOLD);
}

#[cfg(target_arch = "wasm32")]
#[inline(never)]
fn fill_circle(ctx: &CanvasRenderingContext2d, x: f64, y: f64, r: f64, color: &str) {
    ctx.set_fill_style_str(color);
    ctx.begin_path();
    let _ = ctx.arc(x, y, r, 0.0, TAU);
    ctx.fill();
}

#[cfg(target_arch = "wasm32")]
fn stroke_circle(ctx: &CanvasRenderingContext2d, x: f64, y: f64, r: f64, color: &str, lw: f64) {
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(lw);
    ctx.begin_path();
    let _ = ctx.arc(x, y, r, 0.0, TAU);
    ctx.stroke();
}

#[cfg(target_arch = "wasm32")]
fn draw_query_dot(
    ctx: &CanvasRenderingContext2d,
    bounds: &PlotBounds,
    w: f32,
    h: f32,
    q: [f32; 2],
) {
    let (px, py) = bounds.to_px(q[0], q[1], w, h);
    fill_circle(ctx, px, py, 6.0, EMERALD);
    stroke_circle(ctx, px, py, 9.5, INK_LIGHT, 2.0);
}

#[cfg(target_arch = "wasm32")]
fn palette_color(idx: usize) -> &'static str {
    match idx % 4 {
        0 => AMBER_GOLD,
        1 => CYAN,
        2 => EMERALD,
        _ => CORAL,
    }
}

#[cfg(target_arch = "wasm32")]
#[inline(never)]
fn draw_curve(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    steps: usize,
    color: &str,
    y_fn: &mut dyn FnMut(f32) -> f32,
) {
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(2.5);
    ctx.begin_path();
    for i in 0..=steps {
        let x = bounds.x_min + (i as f32 / steps.max(1) as f32) * (bounds.x_max - bounds.x_min);
        let (px, py) = bounds.to_px(x, y_fn(x), w, h);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.stroke();
}

#[cfg(target_arch = "wasm32")]
#[inline(never)]
fn draw_band_fn(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    steps: usize,
    color: &str,
    band_fn: &mut dyn FnMut(f32) -> (f32, f32),
) {
    ctx.set_fill_style_str(color);
    ctx.begin_path();
    for i in 0..=steps {
        let x = bounds.x_min + (i as f32 / steps.max(1) as f32) * (bounds.x_max - bounds.x_min);
        let (_, hi) = band_fn(x);
        let (px, py) = bounds.to_px(x, hi, w, h);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    for i in (0..=steps).rev() {
        let x = bounds.x_min + (i as f32 / steps.max(1) as f32) * (bounds.x_max - bounds.x_min);
        let (lo, _) = band_fn(x);
        let (px, py) = bounds.to_px(x, lo, w, h);
        ctx.line_to(px, py);
    }
    ctx.close_path();
    ctx.fill();
}

#[cfg(target_arch = "wasm32")]
#[inline(never)]
fn draw_heatmap_grid(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    cells: usize,
    cell_color: &mut dyn FnMut(f32, f32) -> &'static str,
) {
    let pw = (w - 2.0 * bounds.pad).max(1.0);
    let ph = (h - 2.0 * bounds.pad).max(1.0);
    let cw = (pw / cells as f32) as f64 + 0.6;
    let ch = (ph / cells as f32) as f64 + 0.6;
    for gy in 0..cells {
        let y = bounds.y_min + (gy as f32 + 0.5) * (bounds.y_max - bounds.y_min) / cells as f32;
        for gx in 0..cells {
            let x = bounds.x_min + (gx as f32 + 0.5) * (bounds.x_max - bounds.x_min) / cells as f32;
            let (px, py) = bounds.to_px(x, y, w, h);
            ctx.set_fill_style_str(cell_color(x, y));
            ctx.fill_rect(px - cw * 0.5, py - ch * 0.5, cw, ch);
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn render_ols(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &OlsModel,
    query: Option<[f32; 2]>,
) {
    draw_band_fn(ctx, w, h, bounds, 24, "rgba(255,176,0,0.14)", &mut |x| {
        model.confidence_band(x)
    });
    for &[x, y] in &model.points {
        let (px, py) = bounds.to_px(x, y, w, h);
        fill_circle(ctx, px, py, 3.5, CYAN);
    }
    draw_curve(ctx, w, h, bounds, 1, AMBER_GOLD, &mut |x| model.predict(x));
    if let Some([qx, qy]) = query {
        draw_residual_query(ctx, w, h, bounds, qx, qy, model.predict(qx));
    }
}

#[cfg(target_arch = "wasm32")]
fn render_linear1d(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &Linear1DModel,
    query: Option<[f32; 2]>,
) {
    if !model.band.is_empty() {
        draw_band_fn(ctx, w, h, bounds, 16, "rgba(255,176,0,0.14)", &mut |x| {
            model.band_at(x)
        });
    }
    for &[x, y, wt] in &model.points {
        let (px, py) = bounds.to_px(x, y, w, h);
        fill_circle(ctx, px, py, 3.5, if wt < 0.5 { CORAL } else { CYAN });
    }
    draw_curve(ctx, w, h, bounds, 24, AMBER_GOLD, &mut |x| model.predict(x));
    if let Some([qx, qy]) = query {
        draw_residual_query(ctx, w, h, bounds, qx, qy, model.predict(qx));
    }
}

#[cfg(target_arch = "wasm32")]
fn render_linear2d(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &Linear2DModel,
    query: Option<[f32; 2]>,
) {
    draw_heatmap_grid(ctx, w, h, bounds, 28, &mut |x, y| {
        let probs = model.predict_probs(x, y);
        let mut best = 0u8;
        let mut best_p = -1.0f32;
        for (i, &p) in probs.iter().enumerate() {
            if p > best_p {
                best_p = p;
                best = i as u8;
            }
        }
        tint_rgba(best, best_p * 0.5)
    });
    draw_pts3(ctx, w, h, bounds, &model.points, false, false);
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_tree(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &TreeEnsembleModel,
    query: Option<[f32; 2]>,
) {
    if model.is_1d() {
        draw_band_fn(ctx, w, h, bounds, 32, "rgba(124,196,255,0.14)", &mut |x| {
            let (_, lo, hi) = model.predict_full(x, 0.0);
            (lo, hi)
        });
        draw_pts3(ctx, w, h, bounds, &model.points, false, true);
        draw_curve(ctx, w, h, bounds, 36, AMBER_GOLD, &mut |x| {
            model.predict_full(x, 0.0).0
        });
        if let Some(q) = query {
            draw_query_dot(ctx, bounds, w, h, q);
        }
        return;
    }

    draw_heatmap_grid(ctx, w, h, bounds, 28, &mut |x, y| {
        let (s, _, _) = model.predict_full(x, y);
        if model.variant == 6 {
            tint_rgba(3, s)
        } else if s >= 0.5 {
            tint_rgba(1, s - 0.3)
        } else {
            tint_rgba(0, 0.7 - s)
        }
    });
    draw_pts3(ctx, w, h, bounds, &model.points, true, false);
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_kmeans(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &KMeansModel,
    query: Option<[f32; 2]>,
) {
    draw_heatmap_grid(ctx, w, h, bounds, 30, &mut |x, y| {
        tint_rgba(model.assign(x, y).cluster as u8, 0.12)
    });
    for p in &model.points {
        let (px, py) = bounds.to_px(p.x, p.y, w, h);
        fill_circle(ctx, px, py, 3.5, palette_color(p.cluster as usize));
    }
    for (i, &[cx, cy]) in model.centroids.iter().enumerate() {
        let (px, py) = bounds.to_px(cx, cy, w, h);
        fill_circle(ctx, px, py, 6.5, palette_color(i));
        stroke_circle(ctx, px, py, 9.5, INK_LIGHT, 2.0);
    }
    if let Some([qx, qy]) = query {
        let q = model.assign(qx, qy);
        let (px, py) = bounds.to_px(qx, qy, w, h);
        if let Some(&[cx, cy]) = model.centroids.get(q.cluster) {
            let (cpx, cpy) = bounds.to_px(cx, cy, w, h);
            ctx.set_stroke_style_str(INK_LIGHT);
            ctx.set_line_width(1.75);
            ctx.begin_path();
            ctx.move_to(px, py);
            ctx.line_to(cpx, cpy);
            ctx.stroke();
        }
        draw_query_dot(ctx, bounds, w, h, [qx, qy]);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_cluster(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &ClusterManifoldModel,
    query: Option<[f32; 2]>,
) {
    if matches!(model.variant, 0 | 4) {
        draw_heatmap_grid(ctx, w, h, bounds, 26, &mut |x, y| {
            let (c, _, _) = model.query_cluster(x, y);
            tint_rgba(c.max(0) as u8, 0.15)
        });
    }
    if matches!(model.variant, 6 | 7) && model.protos.len() >= 2 {
        let p0 = model.protos[0];
        let p1 = model.protos[1];
        for (p, col) in [(p0, AMBER_GOLD), (p1, EMERALD)] {
            let (ax, ay) = bounds.to_px(p0[0] - p[2] * 3.0, p0[1] - p[3] * 3.0, w, h);
            let (bx, by) = bounds.to_px(p0[0] + p[2] * 3.0, p0[1] + p[3] * 3.0, w, h);
            ctx.set_stroke_style_str(col);
            ctx.set_line_width(2.2);
            ctx.begin_path();
            ctx.move_to(ax, ay);
            ctx.line_to(bx, by);
            ctx.stroke();
        }
    }
    draw_pts3(ctx, w, h, bounds, &model.points, false, false);
    if !matches!(model.variant, 6 | 7) {
        for (i, &[cx, cy, _, _, _]) in model.protos.iter().enumerate() {
            let (px, py) = bounds.to_px(cx, cy, w, h);
            fill_circle(ctx, px, py, 6.0, palette_color(i));
            stroke_circle(ctx, px, py, 9.0, INK_LIGHT, 1.8);
        }
    }
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_mlp(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &MlpModel,
    query: Option<[f32; 2]>,
) {
    draw_heatmap_grid(ctx, w, h, bounds, 30, &mut |x, y| {
        let p1 = model.forward(x, y)[1];
        if p1 >= 0.5 {
            tint_rgba(1, p1 - 0.2)
        } else {
            tint_rgba(0, 0.8 - p1)
        }
    });
    for p in &model.points {
        let (px, py) = bounds.to_px(p.x, p.y, w, h);
        fill_circle(
            ctx,
            px,
            py,
            3.6,
            if p.label == 1 { CYAN } else { AMBER_GOLD },
        );
    }
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_cnn(ctx: &CanvasRenderingContext2d, w: f32, h: f32, model: &NeuralNetModel, q: [f32; 2]) {
    let d = ((q[0] + 2.0) * 0.9).clamp(0.0, 3.9) as usize;
    let cell = ((w.min(h) - 80.0) / 10.0).max(8.0) as f64;
    for r in 0..8 {
        for c in 0..8 {
            let v = model.w_a.get(d * 64 + r * 8 + c).copied().unwrap_or(0.0);
            ctx.set_fill_style_str(if v > 0.5 { AMBER_GOLD } else { GRID_LINE });
            ctx.fill_rect(
                42.0 + c as f64 * cell,
                46.0 + r as f64 * cell,
                cell - 2.0,
                cell - 2.0,
            );
        }
    }
    for (i, &p) in model.cnn_classify(d).iter().enumerate() {
        ctx.set_fill_style_str(palette_color(i));
        ctx.fill_rect(
            (w as f64) * 0.56,
            60.0 + i as f64 * 42.0,
            (p as f64) * (w as f64 * 0.34),
            24.0,
        );
    }
}

#[cfg(target_arch = "wasm32")]
fn render_attn(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    model: &NeuralNetModel,
    q: [f32; 2],
) {
    let sel_r = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
    let side = ((h - 72.0) / 8.0).min((w - 72.0) / 8.0) as f64;
    let ox = (w as f64 - side * 8.0) * 0.5;
    for r in 0..8 {
        for (c, &wt) in model.attention_row(r).iter().enumerate() {
            ctx.set_fill_style_str(tint_rgba(0, wt));
            ctx.fill_rect(
                ox + c as f64 * side,
                36.0 + r as f64 * side,
                side - 2.0,
                side - 2.0,
            );
        }
        if r == sel_r {
            ctx.set_stroke_style_str(EMERALD);
            ctx.set_line_width(2.0);
            ctx.stroke_rect(ox - 2.0, 34.0 + r as f64 * side, side * 8.0 + 2.0, side);
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn render_whisper(ctx: &CanvasRenderingContext2d, w: f32, h: f32, model: &NeuralNetModel) {
    let (cw, ch) = ((w as f64 - 64.0) / 24.0, (h as f64 - 64.0) / 16.0);
    for t in 0..24 {
        for m in 0..16 {
            let val = model.w_a.get(t * 16 + m).copied().unwrap_or(0.0);
            ctx.set_fill_style_str(tint_rgba(1, val * 0.6));
            ctx.fill_rect(
                32.0 + t as f64 * cw,
                32.0 + (15 - m) as f64 * ch,
                cw - 1.0,
                ch - 1.0,
            );
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn render_vec_bars(ctx: &CanvasRenderingContext2d, w: f32, h: f32, model: &NeuralNetModel) {
    let n = 16usize.min(model.w_a.len());
    let bw = (w as f64 - 72.0) / n.max(1) as f64;
    let mid = h as f64 * 0.5;
    for i in 0..n {
        let bh = (model.w_a[i].clamp(-1.8, 1.8) as f64 / 2.0) * (h as f64 * 0.35);
        ctx.set_fill_style_str(if i % 2 == 0 { AMBER_GOLD } else { CYAN });
        let y = if bh >= 0.0 { mid - bh } else { mid };
        ctx.fill_rect(36.0 + i as f64 * bw, y, bw * 0.72, bh.abs());
    }
}

#[cfg(target_arch = "wasm32")]
fn render_neural(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &NeuralNetModel,
    query: Option<[f32; 2]>,
) {
    let q = query.unwrap_or([0.0, 0.0]);
    match model.variant {
        0 => render_cnn(ctx, w, h, model, q),
        1 => render_attn(ctx, w, h, model, q),
        2 => draw_heatmap_grid(ctx, w, h, bounds, 28, &mut |x, y| {
            let p1 = model.lora_forward(x, y, true)[1];
            if p1 >= 0.5 {
                tint_rgba(2, p1 - 0.2)
            } else {
                tint_rgba(0, 0.8 - p1)
            }
        }),
        5 => render_whisper(ctx, w, h, model),
        _ => render_vec_bars(ctx, w, h, model),
    }
    if matches!(model.variant, 2 | 5) || !matches!(model.variant, 0 | 1) {
        if let Some(pt) = query {
            draw_query_dot(ctx, bounds, w, h, pt);
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn render_timeseries(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &TimeSeriesModel,
    query: Option<[f32; 2]>,
) {
    let n = model.series.len().max(2);
    let mut mn = f32::INFINITY;
    let mut mx = f32::NEG_INFINITY;
    for &v in model.series.iter().chain(&model.secondary) {
        mn = mn.min(v);
        mx = mx.max(v);
    }
    let span = (mx - mn).max(0.5);
    let map_y = |v: f32| -> f32 { 1.0 + ((v - mn) / span) * 8.0 };

    if !model.band_hi.is_empty() && model.band_hi.len() == n {
        ctx.set_fill_style_str("rgba(255,176,0,0.15)");
        ctx.begin_path();
        for (i, &hi) in model.band_hi.iter().enumerate() {
            let x = (i as f32 / (n - 1) as f32) * 10.0;
            let (px, py) = bounds.to_px(x, map_y(hi), w, h);
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        for (i, &lo) in model.band_lo.iter().enumerate().rev() {
            let x = (i as f32 / (n - 1) as f32) * 10.0;
            let (px, py) = bounds.to_px(x, map_y(lo), w, h);
            ctx.line_to(px, py);
        }
        ctx.close_path();
        ctx.fill();
    }

    for (vals, col) in [(&model.series, CYAN), (&model.secondary, AMBER_GOLD)] {
        ctx.set_stroke_style_str(col);
        ctx.set_line_width(2.0);
        ctx.begin_path();
        for (i, &v) in vals.iter().enumerate() {
            let x = (i as f32 / (n - 1) as f32) * 10.0;
            let (px, py) = bounds.to_px(x, map_y(v), w, h);
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        ctx.stroke();
    }
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_bayesian(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &BayesianModel,
    query: Option<[f32; 2]>,
) {
    match model.variant {
        0 => {
            draw_heatmap_grid(ctx, w, h, bounds, 26, &mut |x, y| {
                tint_rgba(model.nb_posterior(x, y).0 as u8, 0.16)
            });
            draw_pts3(ctx, w, h, bounds, &model.points, false, false);
        }
        1 => {
            draw_band_fn(ctx, w, h, bounds, 32, "rgba(124,196,255,0.16)", &mut |x| {
                let (mu, sd) = model.gp_predict(x);
                (
                    (mu - 1.96 * sd).clamp(0.2, 9.8),
                    (mu + 1.96 * sd).clamp(0.2, 9.8),
                )
            });
            draw_curve(ctx, w, h, bounds, 32, AMBER_GOLD, &mut |x| {
                model.gp_predict(x).0.clamp(0.2, 9.8)
            });
            for &[x, y, _] in &model.points {
                let (px, py) = bounds.to_px(x, y, w, h);
                fill_circle(ctx, px, py, 4.0, CYAN);
            }
        }
        2 | 3 => {
            let n = model.points.len().max(1);
            let bw = (w as f64 - 64.0) / n as f64;
            for (i, &[a, b, _]) in model.points.iter().enumerate() {
                let val = if model.variant == 2 {
                    a / (a + b).max(1.0)
                } else {
                    a
                };
                let bh = (val.clamp(0.05, 1.0) as f64) * (h as f64 - 80.0);
                ctx.set_fill_style_str(palette_color(i));
                ctx.fill_rect(32.0 + i as f64 * bw, h as f64 - 36.0 - bh, bw * 0.72, bh);
            }
        }
        4 => {
            ctx.set_stroke_style_str(AMBER_GOLD);
            ctx.set_line_width(2.5);
            ctx.begin_path();
            for (t, &[_, s, _]) in model.points.iter().enumerate() {
                let (px, py) = bounds.to_px(t as f32 * 1.2 + 0.8, s * 2.2 + 1.5, w, h);
                if t == 0 {
                    ctx.move_to(px, py);
                } else {
                    ctx.line_to(px, py);
                }
            }
            ctx.stroke();
            for (t, &[_, s, _]) in model.points.iter().enumerate() {
                let (px, py) = bounds.to_px(t as f32 * 1.2 + 0.8, s * 2.2 + 1.5, w, h);
                fill_circle(ctx, px, py, 5.5, CYAN);
            }
        }
        _ => {
            for (i, &[x, y, _]) in model.points.iter().enumerate() {
                let (px, py) = bounds.to_px(x, y, w, h);
                fill_circle(ctx, px, py, 3.8, palette_color(i));
            }
        }
    }
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_nlp(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &NlpSparseModel,
    query: Option<[f32; 2]>,
) {
    let n = model.labels.len().max(1);
    let sel_row = query.map_or(0, |[_, y]| {
        ((1.0 - y / 10.0) * n as f32).clamp(0.0, (n - 1) as f32) as usize
    });
    let row_h = ((h as f64 - 64.0) / n as f64).max(16.0);
    let max_w = model.weights.iter().map(|v| v.abs()).fold(0.5f32, f32::max);
    for (i, _) in model.labels.iter().enumerate() {
        let wt = model.weights.get(i).copied().unwrap_or(0.0);
        let frac = (wt.abs() / max_w).clamp(0.06, 1.0) as f64;
        let y = 32.0 + i as f64 * row_h;
        let col = if i == sel_row {
            EMERALD
        } else if wt >= 0.0 {
            AMBER_GOLD
        } else {
            CORAL
        };
        ctx.set_fill_style_str(col);
        ctx.fill_rect(42.0, y + 3.0, frac * (w as f64 - 100.0), row_h - 8.0);
        if i == sel_row {
            ctx.set_stroke_style_str(INK_LIGHT);
            ctx.set_line_width(1.5);
            ctx.stroke_rect(38.0, y + 1.0, w as f64 - 92.0, row_h - 4.0);
        }
    }
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::format::MODEL_CATALOG;
    use crate::models::AprModel;
    use crate::train;

    #[test]
    fn plot_bounds_roundtrip_and_covers_all_55_models() {
        let blobs = train::generate_all_blobs();
        for (spec, (_, bytes)) in MODEL_CATALOG.iter().zip(&blobs) {
            let model = AprModel::from_bytes_spec(bytes, None, Some(*spec)).expect("decode");
            let b = PlotBounds::for_model(&model);
            let mid_x = 0.5 * (b.x_min + b.x_max);
            let mid_y = 0.5 * (b.y_min + b.y_max);
            let (px, py) = b.to_px(mid_x, mid_y, 400.0, 300.0);
            let [rx, ry] = b.from_px(px as f32, py as f32, 400.0, 300.0);
            assert!((rx - mid_x).abs() < 1e-4);
            assert!((ry - mid_y).abs() < 1e-4);
        }
    }

    #[test]
    fn plot_bounds_guards_non_finite_inputs() {
        let model = AprModel::Ols(train::build_ols_model());
        let b = PlotBounds::for_model(&model);
        let [cx, cy] = b.from_px(f32::NAN, 100.0, 400.0, 300.0);
        assert!((cx - 5.0).abs() < 1e-6);
        assert!((cy - 10.0).abs() < 1e-6);
        let [ix, iy] = b.from_px(10.0, f32::INFINITY, f32::NAN, 300.0);
        assert!(ix.is_finite() && iy.is_finite());
    }
}
