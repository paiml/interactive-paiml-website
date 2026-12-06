//! Canvas2D visualization and domain coordinate mapping for `APR1` models.

use crate::models::AprModel;

#[cfg(target_arch = "wasm32")]
use crate::models::{KMeansModel, MlpModel, OlsModel};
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
            AprModel::Ols(_) => Self {
                x_min: 0.0,
                x_max: 10.0,
                y_min: 0.0,
                y_max: 20.0,
                pad: 32.0,
            },
            AprModel::KMeans(_) => Self {
                x_min: 0.0,
                x_max: 10.0,
                y_min: 0.0,
                y_max: 10.0,
                pad: 28.0,
            },
            AprModel::Mlp(_) => Self {
                x_min: -2.2,
                x_max: 2.2,
                y_min: -2.2,
                y_max: 2.2,
                pad: 28.0,
            },
        }
    }

    pub fn to_px(&self, x: f32, y: f32, w: f32, h: f32) -> (f64, f64) {
        let pw = (w - 2.0 * self.pad).max(1.0);
        let ph = (h - 2.0 * self.pad).max(1.0);
        let nx = (x - self.x_min) / (self.x_max - self.x_min);
        let ny = (y - self.y_min) / (self.y_max - self.y_min);
        let px = self.pad + nx * pw;
        let py = self.pad + (1.0 - ny) * ph;
        (px as f64, py as f64)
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
const INK_LIGHT: &str = "#ebe7dd";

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
    }
}

#[cfg(target_arch = "wasm32")]
fn draw_background(ctx: &CanvasRenderingContext2d, w: f32, h: f32, bounds: &PlotBounds) {
    ctx.set_fill_style_str(BG_OBSIDIAN);
    ctx.fill_rect(0.0, 0.0, w as f64, h as f64);

    ctx.set_stroke_style_str(GRID_LINE);
    ctx.set_line_width(1.0);
    let steps = 4;
    for i in 0..=steps {
        let t = i as f32 / steps as f32;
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
fn render_ols(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &OlsModel,
    query: Option<[f32; 2]>,
) {
    // 95% bootstrap confidence band
    ctx.set_fill_style_str("rgba(255, 176, 0, 0.14)");
    ctx.begin_path();
    let samples = 24;
    for i in 0..=samples {
        let x = bounds.x_min + (i as f32 / samples as f32) * (bounds.x_max - bounds.x_min);
        let (_, hi) = model.confidence_band(x);
        let (px, py) = bounds.to_px(x, hi, w, h);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    for i in (0..=samples).rev() {
        let x = bounds.x_min + (i as f32 / samples as f32) * (bounds.x_max - bounds.x_min);
        let (lo, _) = model.confidence_band(x);
        let (px, py) = bounds.to_px(x, lo, w, h);
        ctx.line_to(px, py);
    }
    ctx.close_path();
    ctx.fill();

    // Training points
    for &[x, y] in &model.points {
        let (px, py) = bounds.to_px(x, y, w, h);
        fill_circle(ctx, px, py, 3.5, CYAN);
    }

    // Fitted OLS line
    let (x0, y0) = bounds.to_px(bounds.x_min, model.predict(bounds.x_min), w, h);
    let (x1, y1) = bounds.to_px(bounds.x_max, model.predict(bounds.x_max), w, h);
    ctx.set_stroke_style_str(AMBER_GOLD);
    ctx.set_line_width(2.5);
    ctx.begin_path();
    ctx.move_to(x0, y0);
    ctx.line_to(x1, y1);
    ctx.stroke();

    // Interactive query point + residual segment
    if let Some([qx, qy]) = query {
        let res = model.predict_query(qx, qy);
        let (px, py_obs) = bounds.to_px(res.x, res.y_obs, w, h);
        let (_, py_hat) = bounds.to_px(res.x, res.y_hat, w, h);

        ctx.set_stroke_style_str(EMERALD);
        ctx.set_line_width(2.0);
        ctx.begin_path();
        ctx.move_to(px, py_obs);
        ctx.line_to(px, py_hat);
        ctx.stroke();

        fill_circle(ctx, px, py_obs, 5.5, EMERALD);
        stroke_circle(ctx, px, py_obs, 8.0, INK_LIGHT, 1.5);
        fill_circle(ctx, px, py_hat, 4.5, AMBER_GOLD);
    }
}

#[cfg(target_arch = "wasm32")]
fn cluster_color(idx: usize) -> &'static str {
    match idx % 3 {
        0 => AMBER_GOLD,
        1 => CYAN,
        _ => EMERALD,
    }
}

#[cfg(target_arch = "wasm32")]
fn cluster_tint(idx: usize) -> &'static str {
    match idx % 3 {
        0 => "rgba(255, 176, 0, 0.10)",
        1 => "rgba(56, 189, 248, 0.10)",
        _ => "rgba(0, 210, 106, 0.10)",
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
    // Live Voronoi region cells
    let cells = 36;
    let pw = (w - 2.0 * bounds.pad).max(1.0);
    let ph = (h - 2.0 * bounds.pad).max(1.0);
    let cw = (pw / cells as f32) as f64 + 0.6;
    let ch = (ph / cells as f32) as f64 + 0.6;
    for gy in 0..cells {
        let y = bounds.y_min + (gy as f32 + 0.5) * (bounds.y_max - bounds.y_min) / cells as f32;
        for gx in 0..cells {
            let x = bounds.x_min + (gx as f32 + 0.5) * (bounds.x_max - bounds.x_min) / cells as f32;
            let assign = model.assign(x, y);
            let (px, py) = bounds.to_px(x, y, w, h);
            ctx.set_fill_style_str(cluster_tint(assign.cluster));
            ctx.fill_rect(px - cw * 0.5, py - ch * 0.5, cw, ch);
        }
    }

    // Dataset points
    for p in &model.points {
        let (px, py) = bounds.to_px(p.x, p.y, w, h);
        fill_circle(ctx, px, py, 3.5, cluster_color(p.cluster as usize));
    }

    // Centroids (ringed diamonds/circles)
    for (i, &[cx, cy]) in model.centroids.iter().enumerate() {
        let (px, py) = bounds.to_px(cx, cy, w, h);
        fill_circle(ctx, px, py, 6.5, cluster_color(i));
        stroke_circle(ctx, px, py, 9.5, INK_LIGHT, 2.0);
    }

    // Query point connected to nearest centroid
    if let Some([qx, qy]) = query {
        let q = model.assign(qx, qy);
        let (px, py) = bounds.to_px(qx, qy, w, h);
        let [cx, cy] = model.centroids[q.cluster];
        let (cpx, cpy) = bounds.to_px(cx, cy, w, h);

        ctx.set_stroke_style_str(INK_LIGHT);
        ctx.set_line_width(1.75);
        ctx.begin_path();
        ctx.move_to(px, py);
        ctx.line_to(cpx, cpy);
        ctx.stroke();

        fill_circle(ctx, px, py, 5.5, cluster_color(q.cluster));
        stroke_circle(ctx, px, py, 8.5, INK_LIGHT, 2.0);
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
    // 2D decision boundary heatmap via live Rust forward pass
    let cells = 34;
    let pw = (w - 2.0 * bounds.pad).max(1.0);
    let ph = (h - 2.0 * bounds.pad).max(1.0);
    let cw = (pw / cells as f32) as f64 + 0.6;
    let ch = (ph / cells as f32) as f64 + 0.6;

    for gy in 0..cells {
        let y = bounds.y_min + (gy as f32 + 0.5) * (bounds.y_max - bounds.y_min) / cells as f32;
        for gx in 0..cells {
            let x = bounds.x_min + (gx as f32 + 0.5) * (bounds.x_max - bounds.x_min) / cells as f32;
            let probs = model.forward(x, y);
            let p1 = probs[1];
            let alpha = 0.08 + (p1 - 0.5).abs() * 0.48;
            let color = if p1 >= 0.5 {
                format!("rgba(56, 189, 248, {:.2})", alpha)
            } else {
                format!("rgba(255, 176, 0, {:.2})", alpha)
            };
            let (px, py) = bounds.to_px(x, y, w, h);
            ctx.set_fill_style_str(&color);
            ctx.fill_rect(px - cw * 0.5, py - ch * 0.5, cw, ch);
        }
    }

    // Labeled training points
    for p in &model.points {
        let (px, py) = bounds.to_px(p.x, p.y, w, h);
        let col = if p.label == 1 { CYAN } else { AMBER_GOLD };
        fill_circle(ctx, px, py, 3.6, col);
        stroke_circle(ctx, px, py, 3.6, BG_OBSIDIAN, 1.0);
    }

    // Interactive query point
    if let Some([qx, qy]) = query {
        let (px, py) = bounds.to_px(qx, qy, w, h);
        fill_circle(ctx, px, py, 6.0, EMERALD);
        stroke_circle(ctx, px, py, 9.5, INK_LIGHT, 2.0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::train;

    #[test]
    fn plot_bounds_roundtrip() {
        let model = AprModel::Ols(train::build_ols_model());
        let b = PlotBounds::for_model(&model);
        let (px, py) = b.to_px(5.0, 10.0, 400.0, 300.0);
        let [rx, ry] = b.from_px(px as f32, py as f32, 400.0, 300.0);
        assert!((rx - 5.0).abs() < 1e-4);
        assert!((ry - 10.0).abs() < 1e-4);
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
