//! Crisp `Canvas2D` renderer (`wasm32` only) for the 6 2D dynamical/PDE `chaos-web` presets.

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::math::bounded_canvas_dims;
use crate::sim::{
    ChaosController, ChaosSimKind, DoublePendulumState, HarmonicState, Heat1dState, LotkaState,
    SeirState, Wave1dState,
};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &ChaosController) {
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

        match &ctrl.sim {
            ChaosSimKind::Seir(s) => draw_seir(ctx, pad, pw_css, ph_css, s),
            ChaosSimKind::Lotka(s) => draw_lotka(ctx, pad, pw_css, ph_css, s),
            ChaosSimKind::Pendulum(s) => draw_pendulum(ctx, pad, pw_css, ph_css, s),
            ChaosSimKind::Harmonic(s) => draw_harmonic(ctx, pad, pw_css, ph_css, s),
            ChaosSimKind::Wave(s) => draw_wave(ctx, pad, pw_css, ph_css, s),
            ChaosSimKind::Heat(s) => draw_heat(ctx, pad, pw_css, ph_css, s),
            _ => {}
        }

        ctx.set_font("600 11px ui-monospace, monospace");
        ctx.set_fill_style_str(INK);
        ctx.set_text_align("left");
        let _ = ctx.fill_text(ctrl.scenario_label(), pad + 6.0, pad - 8.0);
        ctx.set_fill_style_str(AMBER);
        ctx.set_text_align("right");
        let _ = ctx.fill_text(&ctrl.metric_text(), pad + pw_css, pad - 8.0);
    }
}

fn draw_polyline(
    ctx: &CanvasRenderingContext2d,
    pts: impl Iterator<Item = (f64, f64)>,
    color: &str,
    width: f64,
) {
    ctx.begin_path();
    let mut first = true;
    for (x, y) in pts {
        if first {
            ctx.move_to(x, y);
            first = false;
        } else {
            ctx.line_to(x, y);
        }
    }
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(width);
    ctx.stroke();
}

fn draw_dot(ctx: &CanvasRenderingContext2d, x: f64, y: f64, r: f64, color: &str) {
    ctx.begin_path();
    let _ = ctx.arc(x, y, r, 0.0, core::f64::consts::TAU);
    ctx.set_fill_style_str(color);
    ctx.fill();
}

fn draw_seir(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &SeirState) {
    let n = s.hist.len().max(1) as f64;
    let cols = [CYAN, AMBER, CORAL, EMERALD];
    for (comp, col) in cols.iter().enumerate() {
        draw_polyline(
            ctx,
            s.hist.iter().enumerate().map(|(i, row)| {
                let x = px + (i as f64 / n.max(1.0)) * pw;
                let y = px + ph - (f64::from(row[comp])).clamp(0.0, 1.0) * ph;
                (x, y)
            }),
            col,
            2.0,
        );
    }
}

fn draw_lotka(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &LotkaState) {
    let half = pw * 0.48;
    let n = s.hist.len().max(1) as f64;
    draw_polyline(
        ctx,
        s.hist.iter().enumerate().map(|(i, [x, _])| {
            (
                px + (i as f64 / n) * half,
                px + ph - (f64::from(*x) / 5.0).clamp(0.0, 1.0) * ph,
            )
        }),
        EMERALD,
        2.0,
    );
    draw_polyline(
        ctx,
        s.hist.iter().enumerate().map(|(i, [_, y])| {
            (
                px + (i as f64 / n) * half,
                px + ph - (f64::from(*y) / 5.0).clamp(0.0, 1.0) * ph,
            )
        }),
        CORAL,
        2.0,
    );
    let ox = px + pw * 0.54;
    let ow = pw * 0.44;
    ctx.set_stroke_style_str(GRID);
    ctx.stroke_rect(ox, px, ow, ph);
    draw_polyline(
        ctx,
        s.hist.iter().map(|[x, y]| {
            (
                ox + (f64::from(*x) / 5.0).clamp(0.0, 1.0) * ow,
                px + ph - (f64::from(*y) / 5.0).clamp(0.0, 1.0) * ph,
            )
        }),
        AMBER,
        2.0,
    );
}

fn draw_pendulum(
    ctx: &CanvasRenderingContext2d,
    px: f64,
    pw: f64,
    ph: f64,
    s: &DoublePendulumState,
) {
    let cx = px + pw * 0.5;
    let cy = px + ph * 0.42;
    let arm = (pw.min(ph) * 0.22).max(20.0);
    draw_polyline(
        ctx,
        s.trail
            .iter()
            .map(|[tx, ty]| (cx + f64::from(*tx) * arm, cy + f64::from(*ty) * arm)),
        CYAN,
        1.5,
    );
    let x1 = cx + s.th1.sin() * arm;
    let y1 = cy + s.th1.cos() * arm;
    let x2 = x1 + s.th2.sin() * arm;
    let y2 = y1 + s.th2.cos() * arm;
    draw_polyline(ctx, [(cx, cy), (x1, y1), (x2, y2)].into_iter(), AMBER, 2.5);
    draw_dot(ctx, x1, y1, 5.0, AMBER);
    draw_dot(ctx, x2, y2, 6.0, CORAL);

    let bx1 = cx + s.b_th1.sin() * arm;
    let by1 = cy + s.b_th1.cos() * arm;
    let bx2 = bx1 + s.b_th2.sin() * arm;
    let by2 = by1 + s.b_th2.cos() * arm;
    draw_polyline(
        ctx,
        [(cx, cy), (bx1, by1), (bx2, by2)].into_iter(),
        EMERALD,
        1.5,
    );
}

fn draw_harmonic(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &HarmonicState) {
    let half = pw * 0.48;
    let n = s.trail.len().max(1) as f64;
    let mid_y = px + ph * 0.5;
    draw_polyline(
        ctx,
        [(px, mid_y), (px + half, mid_y)].into_iter(),
        GRID,
        1.0,
    );
    draw_polyline(
        ctx,
        s.trail.iter().enumerate().map(|(i, [x, _])| {
            (
                px + (i as f64 / n) * half,
                mid_y - (f64::from(*x)).clamp(-1.8, 1.8) * (ph * 0.25),
            )
        }),
        AMBER,
        2.0,
    );
    let ox = px + pw * 0.54;
    let ow = pw * 0.44;
    let pcx = ox + ow * 0.5;
    let pcy = px + ph * 0.5;
    draw_polyline(
        ctx,
        s.trail.iter().map(|[x, v]| {
            (
                pcx + f64::from(*x) * (ow * 0.24),
                pcy - f64::from(*v) * (ph * 0.24),
            )
        }),
        CYAN,
        2.0,
    );
    if let Some([lx, lv]) = s.trail.last() {
        draw_dot(
            ctx,
            pcx + f64::from(*lx) * (ow * 0.24),
            pcy - f64::from(*lv) * (ph * 0.24),
            5.0,
            EMERALD,
        );
    }
}

fn draw_wave(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &Wave1dState) {
    let mid_y = px + ph * 0.5;
    draw_polyline(ctx, [(px, mid_y), (px + pw, mid_y)].into_iter(), GRID, 1.0);
    let max_i = (s.curr.len() - 1) as f64;
    draw_polyline(
        ctx,
        s.curr
            .iter()
            .enumerate()
            .map(|(i, u)| (px + (i as f64 / max_i) * pw, mid_y - u * (ph * 0.38))),
        CYAN,
        2.5,
    );
}

fn draw_heat(ctx: &CanvasRenderingContext2d, px: f64, pw: f64, ph: f64, s: &Heat1dState) {
    let n = s.temp.len();
    let bw = pw / (n as f64);
    let bar_h = ph * 0.22;
    for (i, t) in s.temp.iter().enumerate() {
        let u = t.clamp(0.0, 1.0);
        let r = (10.0 + u * 245.0) as u8;
        let g = (10.0 + u * 166.0) as u8;
        let b = (16.0 + (1.0 - u) * 140.0) as u8;
        ctx.set_fill_style_str(&format!("rgb({r},{g},{b})"));
        ctx.fill_rect(px + (i as f64) * bw, px + 8.0, bw + 0.5, bar_h);
    }
    let max_i = (n - 1) as f64;
    draw_polyline(
        ctx,
        s.temp.iter().enumerate().map(|(i, t)| {
            (
                px + (i as f64 / max_i) * pw,
                px + ph - 12.0 - t.clamp(0.0, 1.0) * (ph * 0.62),
            )
        }),
        AMBER,
        2.5,
    );
}
