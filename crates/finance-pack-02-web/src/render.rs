//! HiDPI Canvas2D renderer (`wasm32` only) for F03 (Shiller Stock Market History) & F04 (CAPE-10 & Total-Payout Valuations).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::cape_valuations::{excess_cape_yield, forward_10y_real_return, CapeValuationsSim};
use crate::common::{bounded_canvas_dims, fmt_fixed2, Palette, ARENA_H, ARENA_W};
use crate::data::{
    exact_cape10, shiller_row, CAPE_START_YEAR, FWD_10Y_MAX_YEAR, SHILLER_END_YEAR,
    SHILLER_START_YEAR,
};
use crate::shiller_history::ShillerHistorySim;
use crate::sim::{FinancePack02Controller, SimKind};

pub struct Canvas2dRenderer {
    ctx: CanvasRenderingContext2d,
    pal: Palette,
}

impl Canvas2dRenderer {
    pub fn new(canvas: &HtmlCanvasElement, pal: Palette) -> Result<Self, String> {
        let ctx = canvas
            .get_context("2d")
            .map_err(|_| "getContext('2d') failed".to_string())?
            .ok_or_else(|| "2D context unavailable".to_string())?
            .dyn_into::<CanvasRenderingContext2d>()
            .map_err(|_| "context is not CanvasRenderingContext2d".to_string())?;
        Ok(Self { ctx, pal })
    }

    fn prepare_canvas(&self, canvas: &HtmlCanvasElement, dpr: f64) {
        let rect = canvas.get_bounding_client_rect();
        let css_w = if rect.width() >= 32.0 {
            rect.width()
        } else {
            ARENA_W
        };
        let css_h = if rect.height() >= 32.0 {
            rect.height()
        } else {
            ARENA_H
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
        ctx.set_line_cap("round");
        ctx.set_line_join("round");
        ctx.set_fill_style_str(&self.pal.bg_ground.css_rgb());
        ctx.fill_rect(0.0, 0.0, css_w, css_h);
        let _ = ctx.set_transform(
            scale * (css_w / ARENA_W),
            0.0,
            0.0,
            scale * (css_h / ARENA_H),
            0.0,
            0.0,
        );
    }

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack02Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::ShillerHistory(sim) => draw_shiller_history(ctx, &self.pal, sim),
            SimKind::CapeValuations(sim) => draw_cape_valuations(ctx, &self.pal, sim),
        }
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn draw_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, x: f64, y: f64, w: f64, h: f64) {
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.82));
    ctx.fill_rect(x, y, w, h);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.stroke_rect(x, y, w, h);
}

fn shiller_log_series(sim: &ShillerHistorySim, s: i32, e: i32) -> Vec<f64> {
    let fee_factor = (1.0 - sim.params.fee).clamp(0.01, 1.0);
    let cpi0 = shiller_row(s).cpi;
    let mut log_vals = Vec::with_capacity((e - s + 1) as usize);
    let mut tr = 1.0_f64;
    let mut prev = shiller_row(s);
    log_vals.push(0.0_f64);
    for y in (s + 1)..=e {
        let cur = shiller_row(y);
        let gross = 1.0 + (cur.price - prev.price + cur.dividend) / prev.price;
        tr *= gross * fee_factor;
        let v = if sim.params.real_mode == 1 {
            tr * (cpi0 / cur.cpi)
        } else {
            tr
        };
        log_vals.push(v.max(1e-6).ln());
        prev = cur;
    }
    log_vals
}

fn draw_shiller_history(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &ShillerHistorySim) {
    let (px, py, pw, ph) = (24.0, 52.0, 592.0, 250.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let (gx, gy, gw, gh) = (px + 42.0, py + 28.0, pw - 58.0, ph - 58.0);
    let s = sim
        .params
        .start_year
        .clamp(SHILLER_START_YEAR, SHILLER_END_YEAR - 1);
    let e = sim.params.end_year.clamp(s + 1, SHILLER_END_YEAR);
    let log_vals = shiller_log_series(sim, s, e);
    let min_l = log_vals.iter().copied().fold(0.0_f64, f64::min) - 0.2;
    let max_l = log_vals.iter().copied().fold(1.0_f64, f64::max) + 0.2;
    let span = (e - s) as f64;

    ctx.begin_path();
    for (i, &lv) in log_vals.iter().enumerate() {
        let tx = gx + (i as f64 / span) * gw;
        let ty = gy + gh - ((lv - min_l) / (max_l - min_l)).clamp(0.0, 1.0) * gh;
        if i == 0 {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    let col = if sim.params.real_mode == 1 {
        pal.green
    } else {
        pal.accent
    };
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(2.2);
    ctx.stroke();

    let cy = sim.cursor_year.clamp(s, e);
    let cidx = (cy - s) as usize;
    let cx = gx + (cidx as f64 / span) * gw;
    let cpy = gy + gh - ((log_vals[cidx] - min_l) / (max_l - min_l)).clamp(0.0, 1.0) * gh;
    ctx.set_fill_style_str(&pal.blue.css_rgb());
    ctx.fill_rect(cx - 3.5, cpy - 3.5, 7.0, 7.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let mode = if sim.params.real_mode == 1 {
        "LOG REAL TOTAL RETURN"
    } else {
        "LOG NOMINAL TOTAL RETURN"
    };
    let _ = ctx.fill_text(
        &format!("ILLUSTRATIVE S&P COMPOSITE {mode} ({s}-{e})"),
        px + 10.0,
        py + 16.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "Year {}: mult={}x | approximate figures, not the published series",
            cy,
            fmt_fixed2(log_vals[cidx].exp())
        ),
        px + 10.0,
        py + ph - 10.0,
    );
}

fn draw_cape_valuations(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &CapeValuationsSim) {
    // Left panel: Historical CAPE-10 (1881-2024)
    let (lx, ly, lw, lh) = (24.0, 52.0, 290.0, 250.0);
    draw_panel(ctx, pal, lx, ly, lw, lh);
    let (gx, gy, gw, gh) = (lx + 32.0, ly + 26.0, lw - 44.0, lh - 52.0);
    let span = (SHILLER_END_YEAR - CAPE_START_YEAR) as f64;
    ctx.begin_path();
    for y in CAPE_START_YEAR..=SHILLER_END_YEAR {
        let c = exact_cape10(y);
        let tx = gx + ((y - CAPE_START_YEAR) as f64 / span) * gw;
        let ty = gy + gh - (c / 48.0).clamp(0.0, 1.0) * gh;
        if y == CAPE_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.0);
    ctx.stroke();

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let (cape, _, ecy) = excess_cape_yield(sim.params.year);
    let _ = ctx.fill_text(
        &format!(
            "ILLUSTRATIVE CAPE-10={} ECY={}%",
            fmt_fixed2(cape),
            fmt_fixed2(ecy * 100.0)
        ),
        lx + 10.0,
        ly + 15.0,
    );

    // Right panel: CAPE vs Forward 10Y Real Return scatter (strictly <= 2014)
    let (rx, ry, rw, rh) = (326.0, 52.0, 290.0, 250.0);
    draw_panel(ctx, pal, rx, ry, rw, rh);
    let (sx, sy, sw, sh) = (rx + 32.0, ry + 26.0, rw - 44.0, rh - 52.0);
    for y in CAPE_START_YEAR..=FWD_10Y_MAX_YEAR {
        let Some(fwd) = forward_10y_real_return(y) else {
            continue;
        };
        let c = exact_cape10(y);
        let px_pt = sx + ((c - 5.0) / 42.0).clamp(0.0, 1.0) * sw;
        let py_pt = sy + sh - ((fwd + 0.05) / 0.25).clamp(0.0, 1.0) * sh;
        let is_cur = y == sim.cursor_year;
        let pt_col = if is_cur {
            pal.coral.css_rgb()
        } else {
            pal.blue.css_rgba(0.75)
        };
        ctx.set_fill_style_str(&pt_col);
        let r = if is_cur { 4.0 } else { 2.2 };
        ctx.fill_rect(px_pt - r, py_pt - r, r * 2.0, r * 2.0);
    }
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        "ILLUSTRATIVE CAPE vs FWD-10Y REAL (<=2014)",
        rx + 10.0,
        ry + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Approximate, not the published series",
        rx + 10.0,
        ry + rh - 8.0,
    );
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &FinancePack02Controller) {
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 24.0, 32.0);

    let inv = ctrl.invariant_text();
    let ok = inv.starts_with("OK:");
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    let inv_col = if ok {
        pal.green.css_rgb()
    } else {
        pal.coral.css_rgb()
    };
    ctx.set_fill_style_str(&inv_col);
    let _ = ctx.fill_text(&inv, 24.0, ARENA_H - 18.0);
}
