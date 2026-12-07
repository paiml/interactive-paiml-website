//! 2-panel labeled Diagnostic Canvas2D visualization and coordinate mapping for all 55 `APR1` models.
//! Every color emitted here comes strictly from `site/content/tokens.toml`.

use crate::models::AprModel;

#[cfg(target_arch = "wasm32")]
use crate::inspect::{histogram_24, quant_errors};
#[cfg(target_arch = "wasm32")]
use crate::models::{
    push_fp, push_u64, BayesianModel, ClusterManifoldModel, KMeansModel, Linear1DModel,
    Linear2DModel, MlpModel, NeuralNetModel, NlpSparseModel, OlsModel, TimeSeriesModel,
    TreeEnsembleModel,
};
#[cfg(target_arch = "wasm32")]
use std::f64::consts::TAU;
#[cfg(target_arch = "wasm32")]
use web_sys::CanvasRenderingContext2d;

/// Interactive render state passed from `dom.rs` into the 2-panel Canvas2D renderer.
#[derive(Debug, Clone, Copy)]
pub struct RenderParams {
    pub query: Option<[f32; 2]>,
    pub hover: Option<[f32; 2]>,
    pub threshold: f32,
    pub param: f32,
}

impl Default for RenderParams {
    fn default() -> Self {
        Self {
            query: None,
            hover: None,
            threshold: 0.5,
            param: 1.0,
        }
    }
}

/// 2D plotting viewport bounds in model domain space.
#[derive(Debug, Clone, Copy)]
pub struct PlotBounds {
    pub x_min: f32,
    pub x_max: f32,
    pub y_min: f32,
    pub y_max: f32,
    pub pad: f32,
}

/// Compute the left (primary) panel width in CSS pixels (58% on desktop, 100% on narrow mobile).
pub fn left_panel_width(total_w: f32) -> f32 {
    if total_w >= 460.0 {
        (total_w * 0.58).floor()
    } else {
        total_w
    }
}

impl PlotBounds {
    pub fn for_model(model: &AprModel) -> Self {
        match model {
            AprModel::Ols(_) | AprModel::Linear1D(_) => Self {
                x_min: 0.0,
                x_max: 10.0,
                y_min: 0.0,
                y_max: 20.0,
                pad: 34.0,
            },
            AprModel::Tree(m) if m.is_1d() => Self {
                x_min: 0.0,
                x_max: 10.0,
                y_min: 0.0,
                y_max: 20.0,
                pad: 34.0,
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
                pad: 32.0,
            },
            AprModel::Mlp(_) | AprModel::Linear2D(_) | AprModel::Tree(_) | AprModel::Neural(_) => {
                Self {
                    x_min: -2.2,
                    x_max: 2.2,
                    y_min: -2.2,
                    y_max: 2.2,
                    pad: 32.0,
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

// ============================================================================
// Strictly `tokens.toml` Palette (Zero Off-Token Hexes)
// ============================================================================
#[cfg(target_arch = "wasm32")]
const BG_GROUND: &str = "#0a0a0a";
#[cfg(target_arch = "wasm32")]
const BG_SURFACE: &str = "#101010";
#[cfg(target_arch = "wasm32")]
const BG_ELEV: &str = "#161616";
#[cfg(target_arch = "wasm32")]
const BORDER_SUBTLE: &str = "#2e2b24";
#[cfg(target_arch = "wasm32")]
const TEXT_PRIMARY: &str = "#ebe7dd";
#[cfg(target_arch = "wasm32")]
const TEXT_MUTED: &str = "#9a958a";
#[cfg(target_arch = "wasm32")]
const ACCENT: &str = "#ffb000";
#[cfg(target_arch = "wasm32")]
const BLUE: &str = "#7cc4ff";
#[cfg(target_arch = "wasm32")]
const GREEN: &str = "#6bd968";
#[cfg(target_arch = "wasm32")]
const CORAL: &str = "#ff5d3b";

#[cfg(target_arch = "wasm32")]
fn tint_rgba(hue: u8, strength: f32) -> &'static str {
    const TABLE: [[&str; 3]; 4] = [
        [
            "rgba(255,176,0,0.10)",
            "rgba(255,176,0,0.24)",
            "rgba(255,176,0,0.42)",
        ],
        [
            "rgba(124,196,255,0.10)",
            "rgba(124,196,255,0.24)",
            "rgba(124,196,255,0.42)",
        ],
        [
            "rgba(107,217,104,0.10)",
            "rgba(107,217,104,0.24)",
            "rgba(107,217,104,0.42)",
        ],
        [
            "rgba(255,93,59,0.10)",
            "rgba(255,93,59,0.24)",
            "rgba(255,93,59,0.42)",
        ],
    ];
    let tier = if strength < 0.28 {
        0
    } else if strength < 0.55 {
        1
    } else {
        2
    };
    TABLE[(hue % 4) as usize][tier]
}

#[cfg(target_arch = "wasm32")]
fn palette_color(idx: usize) -> &'static str {
    match idx % 4 {
        0 => ACCENT,
        1 => BLUE,
        2 => GREEN,
        _ => CORAL,
    }
}

#[cfg(target_arch = "wasm32")]
fn fmt_num(v: f32, dp: u8) -> String {
    let mut s = String::new();
    push_fp(&mut s, v, dp);
    s
}

#[cfg(target_arch = "wasm32")]
fn draw_text(ctx: &CanvasRenderingContext2d, text: &str, x: f64, y: f64, color: &str) {
    ctx.set_fill_style_str(color);
    let _ = ctx.fill_text(text, x, y);
}

#[cfg(target_arch = "wasm32")]
fn draw_background_and_axes(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    x_label: &str,
    y_label: &str,
    show_grid: bool,
) {
    ctx.set_fill_style_str(BG_GROUND);
    ctx.fill_rect(0.0, 0.0, w as f64, h as f64);
    ctx.set_font("10px ui-monospace, monospace");

    if !show_grid {
        draw_text(ctx, y_label, 10.0, 14.0, TEXT_MUTED);
        draw_text(
            ctx,
            x_label,
            (w as f64 - 60.0).max(10.0),
            h as f64 - 8.0,
            TEXT_MUTED,
        );
        return;
    }

    ctx.set_stroke_style_str(BORDER_SUBTLE);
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
        draw_text(ctx, &fmt_num(x, 1), px - 10.0, y0 + 13.0, TEXT_MUTED);

        let y = bounds.y_min + t * (bounds.y_max - bounds.y_min);
        let (x0, py) = bounds.to_px(bounds.x_min, y, w, h);
        let (x1, _) = bounds.to_px(bounds.x_max, y, w, h);
        ctx.begin_path();
        ctx.move_to(x0, py);
        ctx.line_to(x1, py);
        ctx.stroke();
        draw_text(ctx, &fmt_num(y, 1), 3.0, py + 3.0, TEXT_MUTED);
    }
    draw_text(ctx, y_label, 6.0, 13.0, TEXT_MUTED);
    draw_text(
        ctx,
        x_label,
        (w as f64) * 0.5 - 12.0,
        h as f64 - 4.0,
        TEXT_MUTED,
    );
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
    fill_circle(ctx, px, py, 5.5, GREEN);
    stroke_circle(ctx, px, py, 9.0, TEXT_PRIMARY, 1.8);
}

#[cfg(target_arch = "wasm32")]
fn draw_hover_crosshair(
    ctx: &CanvasRenderingContext2d,
    bounds: &PlotBounds,
    w: f32,
    h: f32,
    hover: [f32; 2],
    readout: &str,
) {
    let (px, py) = bounds.to_px(hover[0], hover[1], w, h);
    ctx.set_stroke_style_str(TEXT_MUTED);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(bounds.pad as f64, py);
    ctx.line_to((w - bounds.pad) as f64, py);
    ctx.move_to(px, bounds.pad as f64);
    ctx.line_to(px, (h - bounds.pad) as f64);
    ctx.stroke();

    let bw = 152.0f64.min((w as f64) - 16.0);
    let bx = (px + 10.0).min((w as f64) - bw - 6.0).max(6.0);
    let by = (py - 28.0).max(16.0).min((h as f64) - 28.0);
    ctx.set_fill_style_str(BG_ELEV);
    ctx.fill_rect(bx, by, bw, 22.0);
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.stroke_rect(bx, by, bw, 22.0);
    let clipped = readout.get(..24).unwrap_or(readout);
    draw_text(ctx, clipped, bx + 5.0, by + 14.0, TEXT_PRIMARY);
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
                BLUE
            } else {
                ACCENT
            }
        } else if c < 0.0 {
            CORAL
        } else {
            palette_color(c as usize)
        };
        fill_circle(ctx, px, py, 3.4, col);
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
    ctx.set_stroke_style_str(GREEN);
    ctx.set_line_width(2.0);
    ctx.begin_path();
    ctx.move_to(px, py_obs);
    ctx.line_to(px, py_hat);
    ctx.stroke();
    draw_query_dot(ctx, bounds, w, h, [qx, qy]);
    fill_circle(ctx, px, py_hat, 4.2, ACCENT);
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
    ctx.set_line_width(2.2);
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
fn draw_heatmap_and_contour(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    cells: usize,
    contour: Option<f32>,
    prob_and_hue: &mut dyn FnMut(f32, f32) -> (f32, u8),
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
            let (p, hue) = prob_and_hue(x, y);
            ctx.set_fill_style_str(tint_rgba(hue, p));
            ctx.fill_rect(px - cw * 0.5, py - ch * 0.5, cw, ch);
            if let Some(thr) = contour {
                if (p - thr).abs() < 0.045 {
                    ctx.set_fill_style_str(TEXT_PRIMARY);
                    ctx.fill_rect(px - 1.2, py - 1.2, 2.4, 2.4);
                }
            }
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn render_model_group_a(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &AprModel,
    params: RenderParams,
) {
    match model {
        AprModel::Ols(m) => render_ols(ctx, w, h, bounds, m, params),
        AprModel::KMeans(m) => render_kmeans(ctx, w, h, bounds, m, params.query),
        AprModel::Mlp(m) => render_mlp(ctx, w, h, bounds, m, params),
        AprModel::Linear1D(m) => render_linear1d(ctx, w, h, bounds, m, params),
        _ => {}
    }
}

#[cfg(target_arch = "wasm32")]
fn render_model_group_b(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &AprModel,
    params: RenderParams,
) {
    match model {
        AprModel::Linear2D(m) => render_linear2d(ctx, w, h, bounds, m, params),
        AprModel::Tree(m) => render_tree(ctx, w, h, bounds, m, params),
        AprModel::Cluster(m) => render_cluster(ctx, w, h, bounds, m, params.query),
        AprModel::Neural(m) => render_neural(ctx, w, h, bounds, m, params),
        _ => {}
    }
}

#[cfg(target_arch = "wasm32")]
fn render_model_group_c(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &AprModel,
    params: RenderParams,
) {
    match model {
        AprModel::TimeSeries(m) => render_timeseries(ctx, w, h, bounds, m, params.query),
        AprModel::Bayesian(m) => render_bayesian(ctx, w, h, bounds, m, params),
        AprModel::Nlp(m) => render_nlp(ctx, w, h, m, params.query),
        _ => {}
    }
}

/// Render the full 2-panel Model Studio diagnostic canvas.
#[cfg(target_arch = "wasm32")]
pub fn render_model(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    model: &AprModel,
    params: RenderParams,
) {
    let left_w = left_panel_width(w);
    let bounds = PlotBounds::for_model(model);
    let (xl, yl, show_grid) = axis_labels(model);
    draw_background_and_axes(ctx, left_w, h, &bounds, xl, yl, show_grid);

    render_model_group_a(ctx, left_w, h, &bounds, model, params);
    render_model_group_b(ctx, left_w, h, &bounds, model, params);
    render_model_group_c(ctx, left_w, h, &bounds, model, params);

    if show_grid {
        if let Some(hov) = params.hover {
            let readout = model.format_metric(Some(hov));
            draw_hover_crosshair(ctx, &bounds, left_w, h, hov, &readout);
        }
    }

    if w >= 460.0 {
        let rx = left_w + 4.0;
        let rw = (w - rx - 4.0).max(80.0);
        render_right_diagnostic(ctx, rx, 0.0, rw, h, model, params);
    }
}

#[cfg(target_arch = "wasm32")]
fn axis_labels_special(model: &AprModel) -> Option<(&'static str, &'static str, bool)> {
    match model {
        AprModel::Neural(m) => (m.variant != 2).then_some(("feature / token", "response", false)),
        AprModel::Bayesian(m) => {
            (m.variant == 2 || m.variant == 3).then_some(("arm", "rate", false))
        }
        AprModel::Nlp(_) => Some(("score", "token", false)),
        _ => None,
    }
}

#[cfg(target_arch = "wasm32")]
fn axis_labels(model: &AprModel) -> (&'static str, &'static str, bool) {
    if let Some(lbl) = axis_labels_special(model) {
        return lbl;
    }
    match model {
        AprModel::Ols(_) | AprModel::Linear1D(_) => ("x", "y", true),
        AprModel::Tree(m) => {
            if m.is_1d() {
                ("x", "y", true)
            } else {
                ("x1", "x2", true)
            }
        }
        AprModel::TimeSeries(_) => ("step t", "value", true),
        _ => ("x1", "x2", true),
    }
}

#[cfg(target_arch = "wasm32")]
fn scale_band((lo, hi): (f32, f32), param: f32) -> (f32, f32) {
    let mid = 0.5 * (lo + hi);
    let half = 0.5 * (hi - lo) * param.clamp(0.05, 10.0);
    (mid - half, mid + half)
}

#[cfg(target_arch = "wasm32")]
fn render_ols(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &OlsModel,
    params: RenderParams,
) {
    draw_band_fn(ctx, w, h, bounds, 24, "rgba(255,176,0,0.14)", &mut |x| {
        scale_band(model.confidence_band(x), params.param)
    });
    for &[x, y] in &model.points {
        let (px, py) = bounds.to_px(x, y, w, h);
        fill_circle(ctx, px, py, 3.4, BLUE);
    }
    draw_curve(ctx, w, h, bounds, 1, ACCENT, &mut |x| model.predict(x));
    if let Some([qx, qy]) = params.query {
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
    params: RenderParams,
) {
    if !model.band.is_empty() {
        draw_band_fn(ctx, w, h, bounds, 16, "rgba(255,176,0,0.14)", &mut |x| {
            scale_band(model.band_at(x), params.param)
        });
    }
    for &[x, y, wt] in &model.points {
        let (px, py) = bounds.to_px(x, y, w, h);
        fill_circle(ctx, px, py, 3.4, if wt < 0.5 { CORAL } else { BLUE });
    }
    draw_curve(ctx, w, h, bounds, 24, ACCENT, &mut |x| model.predict(x));
    if let Some([qx, qy]) = params.query {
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
    params: RenderParams,
) {
    let is_bin = model.variant == 0;
    draw_heatmap_and_contour(
        ctx,
        w,
        h,
        bounds,
        26,
        is_bin.then_some(params.threshold),
        &mut |x, y| {
            let probs = model.predict_probs(x, y);
            if is_bin {
                let p1 = probs.get(1).copied().unwrap_or(0.5);
                (p1, if p1 >= params.threshold { 1 } else { 0 })
            } else {
                let mut best = 0u8;
                let mut bp = -1.0f32;
                for (i, &p) in probs.iter().enumerate() {
                    if p > bp {
                        bp = p;
                        best = i as u8;
                    }
                }
                (bp * 0.65, best)
            }
        },
    );
    draw_pts3(ctx, w, h, bounds, &model.points, false, false);
    if let Some(q) = params.query {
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
    params: RenderParams,
) {
    if model.is_1d() {
        draw_band_fn(ctx, w, h, bounds, 28, "rgba(124,196,255,0.16)", &mut |x| {
            let (_, lo, hi) = model.predict_full(x, 0.0);
            (lo, hi)
        });
        draw_pts3(ctx, w, h, bounds, &model.points, false, true);
        draw_curve(ctx, w, h, bounds, 32, ACCENT, &mut |x| {
            model.predict_full(x, 0.0).0
        });
        if let Some([qx, qy]) = params.query {
            draw_residual_query(ctx, w, h, bounds, qx, qy, model.predict_full(qx, 0.0).0);
        }
        return;
    }

    draw_heatmap_and_contour(
        ctx,
        w,
        h,
        bounds,
        26,
        Some(params.threshold),
        &mut |x, y| {
            let (s, _, _) = model.predict_full(x, y);
            if model.variant == 6 {
                (s, 3)
            } else if s >= params.threshold {
                (s, 1)
            } else {
                (1.0 - s, 0)
            }
        },
    );
    draw_pts3(ctx, w, h, bounds, &model.points, true, false);
    if let Some(q) = params.query {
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
    draw_heatmap_and_contour(ctx, w, h, bounds, 26, None, &mut |x, y| {
        (0.15, model.assign(x, y).cluster as u8)
    });
    for p in &model.points {
        let (px, py) = bounds.to_px(p.x, p.y, w, h);
        fill_circle(ctx, px, py, 3.4, palette_color(p.cluster as usize));
    }
    for (i, &[cx, cy]) in model.centroids.iter().enumerate() {
        let (px, py) = bounds.to_px(cx, cy, w, h);
        fill_circle(ctx, px, py, 6.0, palette_color(i));
        stroke_circle(ctx, px, py, 8.8, TEXT_PRIMARY, 1.8);
    }
    if let Some([qx, qy]) = query {
        let q = model.assign(qx, qy);
        let (px, py) = bounds.to_px(qx, qy, w, h);
        if let Some(&[cx, cy]) = model.centroids.get(q.cluster) {
            let (cpx, cpy) = bounds.to_px(cx, cy, w, h);
            ctx.set_stroke_style_str(TEXT_PRIMARY);
            ctx.set_line_width(1.6);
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
        draw_heatmap_and_contour(ctx, w, h, bounds, 24, None, &mut |x, y| {
            let (c, _, _) = model.query_cluster(x, y);
            (0.18, c.max(0) as u8)
        });
    }
    if matches!(model.variant, 6 | 7) && model.protos.len() >= 2 {
        let p0 = model.protos[0];
        let p1 = model.protos[1];
        for (p, col) in [(p0, ACCENT), (p1, GREEN)] {
            let (ax, ay) = bounds.to_px(p0[0] - p[2] * 3.0, p0[1] - p[3] * 3.0, w, h);
            let (bx, by) = bounds.to_px(p0[0] + p[2] * 3.0, p0[1] + p[3] * 3.0, w, h);
            ctx.set_stroke_style_str(col);
            ctx.set_line_width(2.0);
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
            fill_circle(ctx, px, py, 5.5, palette_color(i));
            stroke_circle(ctx, px, py, 8.2, TEXT_PRIMARY, 1.6);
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
    params: RenderParams,
) {
    draw_heatmap_and_contour(
        ctx,
        w,
        h,
        bounds,
        26,
        Some(params.threshold),
        &mut |x, y| {
            let p1 = model.forward(x, y)[1];
            (p1, if p1 >= params.threshold { 1 } else { 0 })
        },
    );
    for p in &model.points {
        let (px, py) = bounds.to_px(p.x, p.y, w, h);
        fill_circle(ctx, px, py, 3.4, if p.label == 1 { BLUE } else { ACCENT });
    }
    if let Some(q) = params.query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_neural_cnn(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    m: &NeuralNetModel,
    q: [f32; 2],
) {
    let d = ((q[0] + 2.0) * 0.9).clamp(0.0, 3.9) as usize;
    let cell = ((w.min(h) - 64.0) / 8.5).max(8.0) as f64;
    let ox = (w as f64 - cell * 8.0) * 0.5;
    for r in 0..8 {
        for c in 0..8 {
            let v = m.w_a.get(d * 64 + r * 8 + c).copied().unwrap_or(0.0);
            ctx.set_fill_style_str(if v > 0.5 { ACCENT } else { BG_ELEV });
            ctx.fill_rect(
                ox + c as f64 * cell,
                28.0 + r as f64 * cell,
                cell - 2.0,
                cell - 2.0,
            );
        }
    }
    let mut lbl = String::from("Input 8x8 Digit ");
    push_u64(&mut lbl, d as u64);
    draw_text(ctx, &lbl, ox, 20.0, TEXT_PRIMARY);
}

#[cfg(target_arch = "wasm32")]
fn render_neural_attn(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    m: &NeuralNetModel,
    q: [f32; 2],
) {
    let sel_r = ((q[0] + 2.0) * 2.0).clamp(0.0, 7.9) as usize;
    let side = ((h - 68.0) / 8.0).min((w - 68.0) / 8.0) as f64;
    let ox = 40.0f64;
    for r in 0..8 {
        let tok = m.labels.get(r).map_or("t", String::as_str);
        draw_text(
            ctx,
            tok,
            6.0,
            38.0 + r as f64 * side + side * 0.5,
            TEXT_MUTED,
        );
        draw_text(ctx, tok, ox + r as f64 * side + 2.0, 26.0, TEXT_MUTED);
        for (c, &wt) in m.attention_row(r).iter().enumerate() {
            ctx.set_fill_style_str(tint_rgba(0, wt));
            ctx.fill_rect(
                ox + c as f64 * side,
                32.0 + r as f64 * side,
                side - 2.0,
                side - 2.0,
            );
        }
        if r == sel_r {
            ctx.set_stroke_style_str(GREEN);
            ctx.set_line_width(1.8);
            ctx.stroke_rect(ox - 1.5, 30.5 + r as f64 * side, side * 8.0 + 1.0, side);
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn render_neural_quant(ctx: &CanvasRenderingContext2d, w: f32, h: f32, model: &NeuralNetModel) {
    let n = 16usize.min(model.w_a.len());
    let bw = (w as f64 - 48.0) / n.max(1) as f64;
    let mid = h as f64 * 0.52;
    let scale = h as f64 * 0.24;
    let (errs, _, _, _) = quant_errors(model);
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.begin_path();
    ctx.move_to(24.0, mid);
    ctx.line_to(w as f64 - 20.0, mid);
    ctx.stroke();
    for i in 0..n {
        let wf = model.w_a[i].clamp(-2.0, 2.0) as f64 * scale;
        let x = 24.0 + i as f64 * bw;
        ctx.set_fill_style_str(BLUE);
        ctx.fill_rect(
            x,
            if wf >= 0.0 { mid - wf } else { mid },
            bw * 0.4,
            wf.abs(),
        );
        let wq =
            (model.w_a[i] - errs.get(i).copied().unwrap_or(0.0)).clamp(-2.0, 2.0) as f64 * scale;
        ctx.set_fill_style_str(ACCENT);
        ctx.fill_rect(
            x + bw * 0.42,
            if wq >= 0.0 { mid - wq } else { mid },
            bw * 0.4,
            wq.abs(),
        );
    }
    draw_text(
        ctx,
        "FP32 (blue) vs Dequant (amber)",
        24.0,
        22.0,
        TEXT_PRIMARY,
    );
}

#[cfg(target_arch = "wasm32")]
fn render_neural_lora(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &NeuralNetModel,
    params: RenderParams,
) {
    draw_heatmap_and_contour(
        ctx,
        w,
        h,
        bounds,
        26,
        Some(params.threshold),
        &mut |x, y| {
            let p1 = model.lora_forward(x, y, true)[1];
            (p1, if p1 >= params.threshold { 2 } else { 0 })
        },
    );
    if let Some(pt) = params.query {
        draw_query_dot(ctx, bounds, w, h, pt);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_neural_mel(ctx: &CanvasRenderingContext2d, w: f32, h: f32, model: &NeuralNetModel) {
    let (cw, ch) = ((w as f64 - 44.0) / 24.0, (h as f64 - 56.0) / 16.0);
    for t in 0..24 {
        for m in 0..16 {
            let val = model.w_a.get(t * 16 + m).copied().unwrap_or(0.0);
            ctx.set_fill_style_str(tint_rgba(1, val * 0.55));
            ctx.fill_rect(
                24.0 + t as f64 * cw,
                28.0 + (15 - m) as f64 * ch,
                cw - 1.0,
                ch - 1.0,
            );
        }
    }
    draw_text(ctx, "Log-Mel Spectrogram (24x16)", 24.0, 18.0, TEXT_PRIMARY);
}

#[cfg(target_arch = "wasm32")]
fn render_neural_bars(ctx: &CanvasRenderingContext2d, w: f32, h: f32, model: &NeuralNetModel) {
    let n = model.labels.len().clamp(1, 8);
    let row_h = ((h as f64 - 52.0) / n as f64).max(16.0);
    for (i, lbl) in model.labels.iter().take(n).enumerate() {
        let v = model
            .w_a
            .get(i)
            .copied()
            .unwrap_or(0.5)
            .abs()
            .clamp(0.08, 1.0) as f64;
        let y = 26.0 + i as f64 * row_h;
        draw_text(ctx, lbl, 8.0, y + row_h * 0.62, TEXT_PRIMARY);
        ctx.set_fill_style_str(palette_color(i));
        ctx.fill_rect(64.0, y + 3.0, v * (w as f64 - 88.0).max(20.0), row_h - 7.0);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_neural(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &NeuralNetModel,
    params: RenderParams,
) {
    let q = params.query.unwrap_or([0.0, 0.0]);
    if model.variant <= 2 {
        match model.variant {
            0 => render_neural_cnn(ctx, w, h, model, q),
            1 => render_neural_attn(ctx, w, h, model, q),
            _ => render_neural_lora(ctx, w, h, bounds, model, params),
        }
        return;
    }
    match model.variant {
        3 | 4 => render_neural_quant(ctx, w, h, model),
        5 => render_neural_mel(ctx, w, h, model),
        _ => render_neural_bars(ctx, w, h, model),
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
        ctx.set_fill_style_str("rgba(255,176,0,0.14)");
        ctx.begin_path();
        for (i, &hi) in model.band_hi.iter().enumerate() {
            let (px, py) = bounds.to_px((i as f32 / (n - 1) as f32) * 10.0, map_y(hi), w, h);
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        for (i, &lo) in model.band_lo.iter().enumerate().rev() {
            let (px, py) = bounds.to_px((i as f32 / (n - 1) as f32) * 10.0, map_y(lo), w, h);
            ctx.line_to(px, py);
        }
        ctx.close_path();
        ctx.fill();
    }

    for (vals, col) in [(&model.series, BLUE), (&model.secondary, ACCENT)] {
        ctx.set_stroke_style_str(col);
        ctx.set_line_width(2.0);
        ctx.begin_path();
        for (i, &v) in vals.iter().enumerate() {
            let (px, py) = bounds.to_px((i as f32 / (n - 1) as f32) * 10.0, map_y(v), w, h);
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        ctx.stroke();
    }
    if let Some([qx, _]) = query {
        let (px, y0) = bounds.to_px(qx, bounds.y_min, w, h);
        let (_, y1) = bounds.to_px(qx, bounds.y_max, w, h);
        ctx.set_stroke_style_str(GREEN);
        ctx.set_line_width(1.5);
        ctx.begin_path();
        ctx.move_to(px, y0);
        ctx.line_to(px, y1);
        ctx.stroke();
    }
}

#[cfg(target_arch = "wasm32")]
fn render_bayesian_gp(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &BayesianModel,
    query: Option<[f32; 2]>,
) {
    draw_band_fn(ctx, w, h, bounds, 28, "rgba(124,196,255,0.16)", &mut |x| {
        let (mu, sd) = model.gp_predict(x);
        (
            (mu - 1.96 * sd).clamp(0.2, 9.8),
            (mu + 1.96 * sd).clamp(0.2, 9.8),
        )
    });
    draw_curve(ctx, w, h, bounds, 28, ACCENT, &mut |x| {
        model.gp_predict(x).0.clamp(0.2, 9.8)
    });
    for &[x, y, _] in &model.points {
        let (px, py) = bounds.to_px(x, y, w, h);
        fill_circle(ctx, px, py, 3.8, BLUE);
    }
    if let Some([qx, qy]) = query {
        draw_residual_query(ctx, w, h, bounds, qx, qy, model.gp_predict(qx).0);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_bayesian_bandit(ctx: &CanvasRenderingContext2d, w: f32, h: f32, model: &BayesianModel) {
    let n = model.points.len().max(1);
    let bw = (w as f64 - 44.0) / n as f64;
    for (i, &[a, b, _]) in model.points.iter().enumerate() {
        let val = if model.variant == 2 {
            a / (a + b).max(1.0)
        } else {
            a
        };
        let bh = (val.clamp(0.05, 1.0) as f64) * (h as f64 - 72.0);
        let x = 22.0 + i as f64 * bw;
        ctx.set_fill_style_str(palette_color(i));
        ctx.fill_rect(x, h as f64 - 30.0 - bh, bw * 0.72, bh);
        let mut lbl = String::from("A");
        push_u64(&mut lbl, i as u64);
        draw_text(ctx, &lbl, x + 2.0, h as f64 - 16.0, TEXT_MUTED);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_bayesian_viterbi(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &BayesianModel,
) {
    ctx.set_stroke_style_str(ACCENT);
    ctx.set_line_width(2.2);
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
        fill_circle(ctx, px, py, 5.0, BLUE);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_bayesian_mcmc(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &BayesianModel,
    query: Option<[f32; 2]>,
) {
    for (i, &[x, y, _]) in model.points.iter().enumerate() {
        let (px, py) = bounds.to_px(x, y, w, h);
        fill_circle(ctx, px, py, 3.6, palette_color(i));
    }
    if let Some(q) = query {
        draw_query_dot(ctx, bounds, w, h, q);
    }
}

#[cfg(target_arch = "wasm32")]
fn render_bayesian_nb(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    bounds: &PlotBounds,
    model: &BayesianModel,
    query: Option<[f32; 2]>,
) {
    draw_heatmap_and_contour(ctx, w, h, bounds, 24, None, &mut |x, y| {
        (0.22, model.nb_posterior(x, y).0 as u8)
    });
    draw_pts3(ctx, w, h, bounds, &model.points, false, false);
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
    params: RenderParams,
) {
    match model.variant {
        0 => render_bayesian_nb(ctx, w, h, bounds, model, params.query),
        1 => render_bayesian_gp(ctx, w, h, bounds, model, params.query),
        2 | 3 => render_bayesian_bandit(ctx, w, h, model),
        4 => render_bayesian_viterbi(ctx, w, h, bounds, model),
        _ => render_bayesian_mcmc(ctx, w, h, bounds, model, params.query),
    }
}

#[cfg(target_arch = "wasm32")]
fn render_nlp(
    ctx: &CanvasRenderingContext2d,
    w: f32,
    h: f32,
    model: &NlpSparseModel,
    query: Option<[f32; 2]>,
) {
    let n = model.labels.len().max(1);
    let sel_row = query.map_or(0, |[_, y]| {
        ((1.0 - y / 10.0) * n as f32).max(0.0).min((n - 1) as f32) as usize
    });
    let row_h = ((h as f64 - 44.0) / n as f64).max(16.0);
    let max_w = model.weights.iter().map(|v| v.abs()).fold(0.5f32, f32::max);
    let bar_x = (w as f64 * 0.42).clamp(90.0, 150.0);
    let max_bar = (w as f64 - bar_x - 42.0).max(24.0);
    for (i, lbl) in model.labels.iter().enumerate() {
        let wt = model.weights.get(i).copied().unwrap_or(0.0);
        let frac = (wt.abs() / max_w).clamp(0.06, 1.0) as f64;
        let y = 24.0 + i as f64 * row_h;
        let short = lbl.get(..16).unwrap_or(lbl);
        draw_text(
            ctx,
            short,
            8.0,
            y + row_h * 0.62,
            if i == sel_row { GREEN } else { TEXT_PRIMARY },
        );
        let col = if i == sel_row {
            GREEN
        } else if wt >= 0.0 {
            ACCENT
        } else {
            CORAL
        };
        ctx.set_fill_style_str(col);
        ctx.fill_rect(bar_x, y + 3.0, frac * max_bar, row_h - 7.0);
        draw_text(
            ctx,
            &fmt_num(wt, 2),
            bar_x + frac * max_bar + 4.0,
            y + row_h * 0.62,
            TEXT_MUTED,
        );
    }
}

// ============================================================================
// Right 42% Family-Specific Diagnostic Panel
// ============================================================================
#[cfg(target_arch = "wasm32")]
fn render_linear2d_cm(
    ctx: &CanvasRenderingContext2d,
    rect: [f32; 4],
    m: &Linear2DModel,
    threshold: f32,
) {
    let k = if m.variant == 0 { 2 } else { 3 };
    let mut cm = vec![0u32; k * k];
    for &[px, py, lbl] in &m.points {
        let p = m.predict_probs(px, py);
        let pred = if k == 2 {
            usize::from(p.get(1).copied().unwrap_or(0.0) >= threshold)
        } else {
            let (mut bi, mut bv) = (0usize, f32::NEG_INFINITY);
            for (i, &pv) in p.iter().enumerate() {
                if pv > bv {
                    bv = pv;
                    bi = i;
                }
            }
            bi
        };
        cm[(lbl as usize).min(k - 1) * k + pred.min(k - 1)] += 1;
    }
    draw_confusion_matrix(ctx, rect, k, &cm, "Confusion Matrix");
}

#[cfg(target_arch = "wasm32")]
fn regression_pairs_linear(model: &AprModel) -> Option<(&'static str, Vec<[f32; 2]>)> {
    match model {
        AprModel::Ols(m) => Some((
            "Pred vs Actual (OLS)",
            m.points
                .iter()
                .map(|&[px, py]| [py, m.predict(px)])
                .collect(),
        )),
        AprModel::Linear1D(m) => Some((
            "Pred vs Actual",
            m.points
                .iter()
                .map(|&[px, py, _]| [py, m.predict(px)])
                .collect(),
        )),
        _ => None,
    }
}

#[cfg(target_arch = "wasm32")]
fn regression_pairs_for_model(model: &AprModel) -> Option<(&'static str, Vec<[f32; 2]>)> {
    if let Some(pair) = regression_pairs_linear(model) {
        return Some(pair);
    }
    match model {
        AprModel::Tree(m) if m.is_1d() => Some((
            "Tree Pred vs Actual",
            m.points
                .iter()
                .map(|&[px, _, py]| [py, m.predict_full(px, 0.0).0])
                .collect(),
        )),
        AprModel::Bayesian(m) if m.variant == 1 => Some((
            "GP Pred vs Actual",
            m.points
                .iter()
                .map(|&[px, py, _]| [py, m.gp_predict(px).0])
                .collect(),
        )),
        _ => None,
    }
}

#[cfg(target_arch = "wasm32")]
fn render_right_regression(
    ctx: &CanvasRenderingContext2d,
    rect: [f32; 4],
    model: &AprModel,
) -> bool {
    let Some((title, pairs)) = regression_pairs_for_model(model) else {
        return false;
    };
    let [x, y, w, h] = rect;
    draw_pred_vs_actual(ctx, x, y, w, h, &pairs, title);
    true
}

#[cfg(target_arch = "wasm32")]
fn render_right_tree_cm(
    ctx: &CanvasRenderingContext2d,
    rect: [f32; 4],
    m: &TreeEnsembleModel,
    threshold: f32,
) {
    let mut cm = vec![0u32; 4];
    for &[px, py, lbl] in &m.points {
        let pred = usize::from(m.predict_full(px, py).0 >= threshold);
        cm[usize::from(lbl > 0.5) * 2 + pred] += 1;
    }
    draw_confusion_matrix(ctx, rect, 2, &cm, "Confusion Matrix");
}

#[cfg(target_arch = "wasm32")]
fn render_right_nb_cm(ctx: &CanvasRenderingContext2d, rect: [f32; 4], m: &BayesianModel) {
    let mut cm = vec![0u32; 9];
    for &[px, py, lbl] in &m.points {
        cm[(lbl as usize).min(2) * 3 + m.nb_posterior(px, py).0.min(2)] += 1;
    }
    draw_confusion_matrix(ctx, rect, 3, &cm, "GaussianNB Matrix");
}

#[cfg(target_arch = "wasm32")]
fn render_right_quant_hist(ctx: &CanvasRenderingContext2d, rect: [f32; 4], m: &NeuralNetModel) {
    let [x, y, w, h] = rect;
    let (errs, cos, mae, _) = quant_errors(m);
    let mut title = String::from("|W_fp-W_q| cos=");
    push_fp(&mut title, cos, 4);
    title.push_str(" mae=");
    push_fp(&mut title, mae, 4);
    draw_hist_panel(ctx, x, y, w, h, &errs, &title);
}

#[cfg(target_arch = "wasm32")]
fn render_right_ts_resid(ctx: &CanvasRenderingContext2d, rect: [f32; 4], m: &TimeSeriesModel) {
    let [x, y, w, h] = rect;
    let resids: Vec<f32> = m
        .series
        .iter()
        .zip(&m.secondary)
        .map(|(a, b)| a - b)
        .collect();
    draw_hist_panel(ctx, x, y, w, h, &resids, "Residual Distribution");
}

#[cfg(target_arch = "wasm32")]
fn render_right_bars(
    ctx: &CanvasRenderingContext2d,
    rect: [f32; 4],
    model: &AprModel,
    params: RenderParams,
) {
    let [x, y, w, h] = rect;
    let bars = model.gauge_bars(params.query, params.threshold, params.param);
    draw_diag_bars(ctx, x, y, w, h, &bars, "Live Diagnostic");
}

#[cfg(target_arch = "wasm32")]
fn render_right_extra(
    ctx: &CanvasRenderingContext2d,
    rect: [f32; 4],
    model: &AprModel,
    params: RenderParams,
) {
    match model {
        AprModel::Bayesian(m) if m.variant == 0 => render_right_nb_cm(ctx, rect, m),
        AprModel::Neural(m) if m.variant == 3 || m.variant == 4 => {
            render_right_quant_hist(ctx, rect, m)
        }
        AprModel::TimeSeries(m) => render_right_ts_resid(ctx, rect, m),
        _ => render_right_bars(ctx, rect, model, params),
    }
}

#[cfg(target_arch = "wasm32")]
fn render_right_primary(
    ctx: &CanvasRenderingContext2d,
    rect: [f32; 4],
    model: &AprModel,
    params: RenderParams,
) {
    let [x, y, w, h] = rect;
    match model {
        AprModel::Mlp(m) => draw_mlp_history(ctx, x, y, w, h, m),
        AprModel::Linear2D(m) => render_linear2d_cm(ctx, rect, m, params.threshold),
        AprModel::Tree(m) if m.variant != 6 => render_right_tree_cm(ctx, rect, m, params.threshold),
        _ => render_right_extra(ctx, rect, model, params),
    }
}

#[cfg(target_arch = "wasm32")]
#[inline(never)]
fn render_right_diagnostic(
    ctx: &CanvasRenderingContext2d,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    model: &AprModel,
    params: RenderParams,
) {
    ctx.set_fill_style_str(BG_SURFACE);
    ctx.fill_rect(x as f64, y as f64, w as f64, h as f64);
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.set_line_width(1.0);
    ctx.stroke_rect(
        x as f64 + 0.5,
        y as f64 + 0.5,
        w as f64 - 1.0,
        h as f64 - 1.0,
    );
    ctx.set_font("10px ui-monospace, monospace");

    let rect = [x, y, w, h];
    if !render_right_regression(ctx, rect, model) {
        render_right_primary(ctx, rect, model, params);
    }
}

#[cfg(target_arch = "wasm32")]
fn draw_pred_vs_actual(
    ctx: &CanvasRenderingContext2d,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    pairs: &[[f32; 2]],
    title: &str,
) {
    draw_text(ctx, title, x as f64 + 8.0, y as f64 + 16.0, TEXT_PRIMARY);
    let mut mn = f32::INFINITY;
    let mut mx = f32::NEG_INFINITY;
    for &[a, p] in pairs {
        mn = mn.min(a).min(p);
        mx = mx.max(a).max(p);
    }
    let span = (mx - mn).max(1.0);
    let pad = 26.0f64;
    let pw = (w as f64 - 2.0 * pad).max(10.0);
    let ph = (h as f64 - 2.0 * pad - 10.0).max(10.0);
    let ox = x as f64 + pad;
    let oy = y as f64 + pad + 8.0;

    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.stroke_rect(ox, oy, pw, ph);
    ctx.set_stroke_style_str(ACCENT);
    ctx.begin_path();
    ctx.move_to(ox, oy + ph);
    ctx.line_to(ox + pw, oy);
    ctx.stroke();

    for &[a, p] in pairs {
        let px = ox + ((a - mn) / span) as f64 * pw;
        let py = oy + (1.0 - ((p - mn) / span) as f64) * ph;
        fill_circle(ctx, px, py, 2.8, BLUE);
    }
    draw_text(ctx, "Actual", ox + pw * 0.4, oy + ph + 14.0, TEXT_MUTED);
}

#[cfg(target_arch = "wasm32")]
fn draw_mlp_history(ctx: &CanvasRenderingContext2d, x: f32, y: f32, w: f32, h: f32, m: &MlpModel) {
    draw_text(
        ctx,
        "Training: Loss (coral) / Acc (green)",
        x as f64 + 8.0,
        y as f64 + 16.0,
        TEXT_PRIMARY,
    );
    let n = m.history.len().max(2);
    let pad = 24.0f64;
    let pw = (w as f64 - 2.0 * pad).max(10.0);
    let ph = (h as f64 - 2.0 * pad - 10.0).max(10.0);
    let ox = x as f64 + pad;
    let oy = y as f64 + pad + 8.0;
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.stroke_rect(ox, oy, pw, ph);

    let max_l = m.history.iter().map(|h| h[0]).fold(1.0f32, f32::max);
    for (chan, col, scale) in [(0usize, CORAL, max_l), (1usize, GREEN, 1.0)] {
        ctx.set_stroke_style_str(col);
        ctx.set_line_width(1.8);
        ctx.begin_path();
        for (i, row) in m.history.iter().enumerate() {
            let px = ox + (i as f64 / (n - 1) as f64) * pw;
            let py = oy + (1.0 - (row[chan] / scale).clamp(0.0, 1.0) as f64) * ph;
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        ctx.stroke();
    }
}

#[cfg(target_arch = "wasm32")]
fn draw_confusion_matrix(
    ctx: &CanvasRenderingContext2d,
    rect: [f32; 4],
    k: usize,
    cm: &[u32],
    title: &str,
) {
    let [x, y, w, h] = rect;
    let total: u32 = cm.iter().sum();
    let diag: u32 = (0..k).map(|i| cm[i * k + i]).sum();
    let acc = diag as f32 / total.max(1) as f32;
    let mut hdr = String::from(title);
    hdr.push_str(" | Acc=");
    push_fp(&mut hdr, acc, 3);
    draw_text(ctx, &hdr, x as f64 + 8.0, y as f64 + 16.0, TEXT_PRIMARY);

    let side = ((w.min(h) as f64 - 56.0) / k as f64).max(24.0);
    let ox = x as f64 + (w as f64 - side * k as f64) * 0.5;
    let oy = y as f64 + 34.0;
    let mx = cm.iter().copied().max().unwrap_or(1).max(1) as f32;
    for r in 0..k {
        for c in 0..k {
            let v = cm[r * k + c];
            let frac = v as f32 / mx;
            ctx.set_fill_style_str(tint_rgba(if r == c { 2 } else { 3 }, frac));
            ctx.fill_rect(
                ox + c as f64 * side,
                oy + r as f64 * side,
                side - 3.0,
                side - 3.0,
            );
            let mut num = String::new();
            push_u64(&mut num, u64::from(v));
            draw_text(
                ctx,
                &num,
                ox + c as f64 * side + side * 0.36,
                oy + r as f64 * side + side * 0.56,
                TEXT_PRIMARY,
            );
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn draw_diag_bars(
    ctx: &CanvasRenderingContext2d,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    bars: &[(String, f32)],
    title: &str,
) {
    draw_text(ctx, title, x as f64 + 8.0, y as f64 + 16.0, TEXT_PRIMARY);
    let n = bars.len().max(1);
    let row_h = ((h as f64 - 40.0) / n as f64).clamp(18.0, 34.0);
    let bw = (w as f64 - 92.0).max(24.0);
    for (i, (lbl, val)) in bars.iter().enumerate() {
        let ry = y as f64 + 28.0 + i as f64 * row_h;
        let short = lbl.get(..8).unwrap_or(lbl);
        draw_text(ctx, short, x as f64 + 8.0, ry + 12.0, TEXT_MUTED);
        ctx.set_fill_style_str(BG_ELEV);
        ctx.fill_rect(x as f64 + 62.0, ry + 2.0, bw, 13.0);
        ctx.set_fill_style_str(palette_color(i));
        ctx.fill_rect(
            x as f64 + 62.0,
            ry + 2.0,
            bw * f64::from(val.clamp(0.0, 1.0)),
            13.0,
        );
    }
}

#[cfg(target_arch = "wasm32")]
fn draw_hist_panel(
    ctx: &CanvasRenderingContext2d,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    vals: &[f32],
    title: &str,
) {
    draw_text(ctx, title, x as f64 + 8.0, y as f64 + 16.0, TEXT_PRIMARY);
    let (bins, mn, mx) = histogram_24(vals);
    let max_b = bins.iter().copied().max().unwrap_or(1).max(1) as f64;
    let pad = 16.0f64;
    let bw = ((w as f64 - 2.0 * pad) / 24.0).max(2.0);
    let bh = (h as f64 - 52.0).max(12.0);
    let base_y = y as f64 + h as f64 - 22.0;
    for (i, &c) in bins.iter().enumerate() {
        let bar_h = (f64::from(c) / max_b) * bh;
        ctx.set_fill_style_str(ACCENT);
        ctx.fill_rect(
            x as f64 + pad + i as f64 * bw,
            base_y - bar_h,
            (bw - 1.0).max(1.0),
            bar_h,
        );
    }
    draw_text(
        ctx,
        &fmt_num(mn, 2),
        x as f64 + pad,
        base_y + 13.0,
        TEXT_MUTED,
    );
    draw_text(
        ctx,
        &fmt_num(mx, 2),
        x as f64 + w as f64 - pad - 28.0,
        base_y + 13.0,
        TEXT_MUTED,
    );
}

/// Render a standalone 24-bin weight/error histogram into `[data-apr-hist-canvas]`.
#[cfg(target_arch = "wasm32")]
pub fn render_histogram(ctx: &CanvasRenderingContext2d, w: f32, h: f32, vals: &[f32], title: &str) {
    ctx.set_fill_style_str(BG_SURFACE);
    ctx.fill_rect(0.0, 0.0, w as f64, h as f64);
    ctx.set_font("10px ui-monospace, monospace");
    draw_hist_panel(ctx, 0.0, 0.0, w, h, vals, title);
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
        assert_eq!(left_panel_width(600.0), 348.0);
        assert_eq!(left_panel_width(375.0), 375.0);
        let d = RenderParams::default();
        assert!((d.threshold - 0.5).abs() < 1e-6);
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
