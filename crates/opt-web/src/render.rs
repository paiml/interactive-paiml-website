//! Crisp `Canvas2D` renderer (`wasm32` only) for `opt-web`.

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::sim::{bounded_canvas_dims, OptController, OptPreset, OptSim};

const BG: &str = "#0a0a0a";
const PANEL: &str = "#141414";
const GRID: &str = "#2e2b24";
const INK: &str = "#ebe7dd";
const AMBER: &str = "#ffb000";
const CYAN: &str = "#7cc4ff";
const EMERALD: &str = "#6bd968";
const CORAL: &str = "#ff5d3b";

pub struct Canvas2dRenderer {
    ctx: CanvasRenderingContext2d,
}

impl Canvas2dRenderer {
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let ctx = canvas
            .get_context("2d")
            .map_err(|_| "getContext('2d') failed".to_string())?
            .ok_or_else(|| "2D context unavailable".to_string())?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "context is not CanvasRenderingContext2d".to_string())?;
        Ok(Self { ctx })
    }

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &OptController) {
        let rect = canvas.get_bounding_client_rect();
        let css_w = if rect.width() >= 32.0 {
            rect.width()
        } else {
            640.0
        };
        let css_h = if rect.height() >= 32.0 {
            rect.height()
        } else {
            360.0
        };
        let (pw, ph, scale) = bounded_canvas_dims(css_w, css_h, dpr);
        if canvas.width() != pw {
            canvas.set_width(pw);
        }
        if canvas.height() != ph {
            canvas.set_height(ph);
        }
        let ctx = &self.ctx;
        let _ = ctx.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
        ctx.set_fill_style_str(BG);
        ctx.fill_rect(0.0, 0.0, css_w, css_h);

        let pad = 28.0;
        let pw_css = (css_w - 2.0 * pad).max(80.0);
        let ph_css = (css_h - 2.0 * pad).max(60.0);
        ctx.set_fill_style_str(PANEL);
        ctx.fill_rect(pad, pad, pw_css, ph_css);
        ctx.set_stroke_style_str(GRID);
        ctx.set_line_width(1.0);
        ctx.stroke_rect(pad, pad, pw_css, ph_css);

        draw_opt(ctx, pad, pw_css, ph_css, &ctrl.sim);

        ctx.set_font("600 11px ui-monospace, monospace");
        ctx.set_fill_style_str(INK);
        ctx.set_text_align("left");
        let _ = ctx.fill_text(ctrl.sim.scenario_label(), pad + 6.0, pad - 8.0);
        ctx.set_fill_style_str(AMBER);
        ctx.set_text_align("right");
        let _ = ctx.fill_text(&ctrl.sim.metric_text(), pad + pw_css, pad - 8.0);
    }
}

fn draw_opt(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &OptSim) {
    match s.preset {
        OptPreset::SimAnneal | OptPreset::Aco => draw_tour(ctx, px, pw, ph, s),
        OptPreset::Dsatur | OptPreset::Maxflow => draw_graph(ctx, px, pw, ph, s),
        OptPreset::Knapsack => draw_knapsack(ctx, px, pw, ph, s),
        OptPreset::GaSchedule | OptPreset::BranchBound => {
            draw_curve(ctx, px + 8.0, pw - 16.0, px, ph, &s.hist, AMBER);
        }
    }
}

fn draw_tour(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &OptSim) {
    let half = pw * 0.56;
    if !s.order.is_empty() && s.nodes.len() == s.order.len() {
        ctx.begin_path();
        for (k, &idx) in s.order.iter().enumerate() {
            let [nx, ny] = s.nodes[idx];
            let (x, y) = (px + 14.0 + nx * (half - 28.0), px + 14.0 + ny * (ph - 28.0));
            if k == 0 {
                ctx.move_to(x, y);
            } else {
                ctx.line_to(x, y);
            }
        }
        ctx.close_path();
        ctx.set_stroke_style_str(AMBER);
        ctx.set_line_width(2.0);
        ctx.stroke();
    }
    for &[nx, ny] in &s.nodes {
        ctx.set_fill_style_str(CYAN);
        ctx.fill_rect(
            px + 11.0 + nx * (half - 28.0),
            px + 11.0 + ny * (ph - 28.0),
            6.0,
            6.0,
        );
    }
    draw_curve(ctx, px + pw * 0.60, pw * 0.38, px, ph, &s.hist, EMERALD);
}

fn draw_graph(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &OptSim) {
    let palette = [AMBER, CYAN, EMERALD, CORAL, INK];
    for (ei, &(u, v, cap)) in s.edges.iter().enumerate() {
        let (a, b) = (s.nodes[u], s.nodes[v]);
        let active = s.preset == OptPreset::Maxflow && s.colors.get(ei).copied().unwrap_or(0) > 0;
        ctx.begin_path();
        ctx.move_to(px + a[0] * pw, px + a[1] * ph);
        ctx.line_to(px + b[0] * pw, px + b[1] * ph);
        ctx.set_stroke_style_str(if active { AMBER } else { GRID });
        ctx.set_line_width(if cap > 5.0 { 2.5 } else { 1.5 });
        ctx.stroke();
    }
    for (i, &[nx, ny]) in s.nodes.iter().enumerate() {
        let col = if s.preset == OptPreset::Dsatur {
            let ci = s.colors.get(i).copied().unwrap_or(usize::MAX);
            palette.get(ci).copied().unwrap_or(GRID)
        } else {
            CYAN
        };
        ctx.begin_path();
        let _ = ctx.arc(px + nx * pw, px + ny * ph, 8.0, 0.0, core::f64::consts::TAU);
        ctx.set_fill_style_str(col);
        ctx.fill();
    }
}

fn draw_knapsack(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &OptSim) {
    let bw = pw / (s.hist.len().max(1) as f64);
    let max_v = s.best_val.max(1.0);
    for (i, &val) in s.hist.iter().enumerate() {
        let bh = (val / max_v).clamp(0.0, 1.0) * (ph * 0.85);
        ctx.set_fill_style_str(EMERALD);
        ctx.fill_rect(
            px + (i as f64) * bw + 4.0,
            px + ph - bh,
            (bw - 8.0).max(4.0),
            bh,
        );
    }
}

fn draw_curve(
    ctx: &CanvasRenderingContext2d,
    x0: f64,
    w: f64,
    y0: f64,
    h: f64,
    vals: &[f64],
    col: &str,
) {
    if vals.len() < 2 {
        return;
    }
    let mut lo = f64::INFINITY;
    let mut hi = f64::NEG_INFINITY;
    for &v in vals {
        if v.is_finite() {
            lo = lo.min(v);
            hi = hi.max(v);
        }
    }
    let span = (hi - lo).max(1e-4);
    ctx.begin_path();
    let max_i = (vals.len() - 1) as f64;
    for (i, &v) in vals.iter().enumerate() {
        let x = x0 + (i as f64 / max_i) * w;
        let y = y0 + h - 10.0 - ((v - lo) / span).clamp(0.0, 1.0) * (h - 20.0);
        if i == 0 {
            ctx.move_to(x, y);
        } else {
            ctx.line_to(x, y);
        }
    }
    ctx.set_stroke_style_str(col);
    ctx.set_line_width(2.0);
    ctx.stroke();
}
