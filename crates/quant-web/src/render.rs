//! Crisp `Canvas2D` renderer (`wasm32` only) for `quant-web`.

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::sim::{bounded_canvas_dims, QuantController};

const BG: &str = "#0a0a0a";
const PANEL: &str = "#141414";
const GRID: &str = "#2e2b24";
const INK: &str = "#ebe7dd";
const AMBER: &str = "#ffb000";
const CYAN: &str = "#7cc4ff";
const EMERALD: &str = "#6bd968";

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &QuantController) {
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

        let data = ctrl.sim.plot_data();
        if !data.bars.is_empty() {
            let bw = pw_css / (data.bars.len() as f64);
            for (i, h) in data.bars.iter().enumerate() {
                let bh = f64::from(*h) * (ph_css * 0.86);
                ctx.set_fill_style_str(AMBER);
                ctx.fill_rect(
                    pad + (i as f64) * bw + 3.0,
                    pad + ph_css - bh,
                    (bw - 6.0).max(2.0),
                    bh,
                );
            }
        } else if !data.pts.is_empty() {
            for &[u, v] in &data.pts {
                ctx.set_fill_style_str(if u * u + v * v <= 1.0 { EMERALD } else { AMBER });
                ctx.fill_rect(
                    pad + f64::from(u) * pw_css - 2.0,
                    pad + (1.0 - f64::from(v)) * ph_css - 2.0,
                    4.0,
                    4.0,
                );
            }
        } else {
            draw_series(ctx, pad, pw_css, ph_css, &data.line_a, AMBER);
            draw_series(ctx, pad, pw_css, ph_css, &data.line_b, CYAN);
        }

        ctx.set_font("600 11px ui-monospace, monospace");
        ctx.set_fill_style_str(INK);
        ctx.set_text_align("left");
        let _ = ctx.fill_text(data.title_a, pad + 6.0, pad - 8.0);
        ctx.set_fill_style_str(AMBER);
        ctx.set_text_align("right");
        let _ = ctx.fill_text(&ctrl.sim.metric_text(), pad + pw_css, pad - 8.0);
    }
}

fn draw_series(
    ctx: &CanvasRenderingContext2d,
    pad: f64,
    pw: f64,
    ph: f64,
    vals: &[f32],
    color: &str,
) {
    if vals.len() < 2 {
        return;
    }
    let mut lo = f32::INFINITY;
    let mut hi = f32::NEG_INFINITY;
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
        let x = pad + (i as f64 / max_i) * pw;
        let norm = f64::from((v - lo) / span).clamp(0.0, 1.0);
        let y = pad + ph - 8.0 - norm * (ph - 16.0);
        if i == 0 {
            ctx.move_to(x, y);
        } else {
            ctx.line_to(x, y);
        }
    }
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(2.0);
    ctx.stroke();
}
