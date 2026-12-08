//! HiDPI Canvas2D renderer (`wasm32` only) for F07 (Taylor Rule vs Effective Federal Funds Rate, 1960-2024).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, Palette, ARENA_H, ARENA_W};
use crate::data::{taylor_row, TAYLOR_END_YEAR, TAYLOR_START_YEAR};
use crate::sim::{FinancePack04Controller, SimKind};
use crate::taylor_rule::{policy_stance_gap, taylor_rate, taylor_raw_rate, TaylorRuleSim};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack04Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::TaylorRule(sim) => {
                draw_rates_panel(ctx, &self.pal, sim);
                draw_gap_panel(ctx, &self.pal, sim);
            }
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

fn map_y(val: f64, lo: f64, hi: f64, gy: f64, gh: f64) -> f64 {
    let frac = ((val - lo) / (hi - lo).max(0.5)).clamp(0.0, 1.0);
    gy + gh - frac * gh
}

fn map_year_x(year: i32, gx: f64, gw: f64) -> f64 {
    let span = (TAYLOR_END_YEAR - TAYLOR_START_YEAR) as f64;
    gx + ((year - TAYLOR_START_YEAR) as f64 / span) * gw
}

fn rates_y_bounds(sim: &TaylorRuleSim) -> (f64, f64) {
    let mut lo: f64 = if sim.params.zlb_floor == 1 { 0.0 } else { -4.0 };
    let mut hi: f64 = 17.5;
    for y in TAYLOR_START_YEAR..=TAYLOR_END_YEAR {
        let row = taylor_row(y);
        let it = taylor_rate(&sim.params, row.core_pce, row.output_gap);
        if it.is_finite() {
            lo = lo.min(it - 0.5);
            hi = hi.max(it + 1.0);
        }
    }
    (lo.max(-10.0), hi.min(28.0))
}

fn draw_stance_shading(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &TaylorRuleSim,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    let span = (TAYLOR_END_YEAR - TAYLOR_START_YEAR) as f64;
    let bar_w = (gw / span).max(2.0);
    for y in TAYLOR_START_YEAR..=TAYLOR_END_YEAR {
        let row = taylor_row(y);
        let it = taylor_rate(&sim.params, row.core_pce, row.output_gap);
        let tx = map_year_x(y, gx, gw);
        let y_ffr = map_y(row.fedfunds, lo, hi, gy, gh);
        let y_tay = map_y(it, lo, hi, gy, gh);
        let col = if row.fedfunds >= it {
            pal.green.css_rgba(0.20)
        } else {
            pal.coral.css_rgba(0.22)
        };
        ctx.set_fill_style_str(&col);
        ctx.fill_rect(
            tx - bar_w * 0.45,
            y_ffr.min(y_tay),
            bar_w * 0.9,
            (y_ffr - y_tay).abs().max(1.0),
        );
    }
}

fn stroke_rate_series(
    ctx: &CanvasRenderingContext2d,
    sim: &TaylorRuleSim,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    is_taylor: bool,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.begin_path();
    for y in TAYLOR_START_YEAR..=TAYLOR_END_YEAR {
        let row = taylor_row(y);
        let v = if is_taylor {
            taylor_rate(&sim.params, row.core_pce, row.output_gap)
        } else {
            row.fedfunds
        };
        let tx = map_year_x(y, gx, gw);
        let ty = map_y(v, lo, hi, gy, gh);
        if y == TAYLOR_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_zero_line(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    rect: (f64, f64, f64, f64),
    zero_y: f64,
) {
    let (gx, _, gw, _) = rect;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(gx, zero_y);
    ctx.line_to(gx + gw, zero_y);
    ctx.stroke();
}

fn draw_rates_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &TaylorRuleSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 24.0, pw - 52.0, ph - 44.0);
    let bounds = rates_y_bounds(sim);
    let zlb_y = map_y(0.0, bounds.0, bounds.1, rect.1, rect.3);
    draw_zero_line(ctx, pal, rect, zlb_y);

    draw_stance_shading(ctx, pal, sim, rect, bounds);

    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(2.0);
    stroke_rate_series(ctx, sim, rect, bounds, true);

    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.3);
    stroke_rate_series(ctx, sim, rect, bounds, false);

    let cy = sim.cursor_year.clamp(TAYLOR_START_YEAR, TAYLOR_END_YEAR);
    let row = taylor_row(cy);
    let it = taylor_rate(&sim.params, row.core_pce, row.output_gap);
    let cx = map_year_x(cy, rect.0, rect.2);
    let y_ffr = map_y(row.fedfunds, bounds.0, bounds.1, rect.1, rect.3);
    let y_tay = map_y(it, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(cx - 3.5, y_ffr - 3.5, 7.0, 7.0);
    ctx.set_fill_style_str(&pal.blue.css_rgb());
    ctx.fill_rect(cx - 3.0, y_tay - 3.0, 6.0, 6.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "FEDFUNDS vs TAYLOR RULE (1960-2024) | {}: FFR={}% Taylor={}%",
            cy,
            fmt_fixed2(row.fedfunds),
            fmt_fixed2(it)
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: Effective Fed Funds | Blue: Taylor Rule | Green: tighter | Coral: looser",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn draw_gap_bars(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &TaylorRuleSim,
    rect: (f64, f64, f64, f64),
    zero_y: f64,
) {
    let (gx, gy, gw, gh) = rect;
    let span = (TAYLOR_END_YEAR - TAYLOR_START_YEAR) as f64;
    let bar_w = (gw / span).max(2.0);
    for y in TAYLOR_START_YEAR..=TAYLOR_END_YEAR {
        let row = taylor_row(y);
        let gap = policy_stance_gap(&sim.params, row);
        let tx = map_year_x(y, gx, gw);
        let ty = map_y(gap, -9.0, 9.0, gy, gh);
        let col = if gap >= 0.0 {
            pal.green.css_rgba(0.45)
        } else {
            pal.coral.css_rgba(0.45)
        };
        ctx.set_fill_style_str(&col);
        ctx.fill_rect(
            tx - bar_w * 0.4,
            ty.min(zero_y),
            bar_w * 0.8,
            (ty - zero_y).abs().max(1.5),
        );
    }
}

fn draw_gap_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &TaylorRuleSim) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 22.0, pw - 52.0, ph - 38.0);
    let zero_y = map_y(0.0, -9.0, 9.0, rect.1, rect.3);
    draw_zero_line(ctx, pal, rect, zero_y);
    draw_gap_bars(ctx, pal, sim, rect, zero_y);

    let cy = sim.cursor_year.clamp(TAYLOR_START_YEAR, TAYLOR_END_YEAR);
    let row = taylor_row(cy);
    let gap = policy_stance_gap(&sim.params, row);
    let raw = taylor_raw_rate(&sim.params, row.core_pce, row.output_gap);
    let cx = map_year_x(cy, rect.0, rect.2);
    let cpy = map_y(gap, -9.0, 9.0, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.blue.css_rgb());
    ctx.fill_rect(cx - 3.5, cpy - 3.5, 7.0, 7.0);

    let zlb_tag = if raw < 0.0 && sim.params.zlb_floor == 1 {
        "ZLB CLAMPED"
    } else if raw < 0.0 {
        "SHADOW NEGATIVE"
    } else {
        "ABOVE ZLB"
    };
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "POLICY STANCE GAP (FFR - i_taylor) | {}: {}% [{zlb_tag}]",
            cy,
            fmt_fixed2(gap)
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "FRED {}: Core PCE={}% CBO Output Gap={}% | i_raw={}%",
            cy,
            fmt_fixed2(row.core_pce),
            fmt_fixed2(row.output_gap),
            fmt_fixed2(raw)
        ),
        px + 10.0,
        py + ph - 6.0,
    );
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &FinancePack04Controller) {
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 24.0, 30.0);

    let inv = ctrl.invariant_text();
    let ok = inv.starts_with("OK:");
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    let inv_col = if ok {
        pal.green.css_rgb()
    } else {
        pal.coral.css_rgb()
    };
    ctx.set_fill_style_str(&inv_col);
    let _ = ctx.fill_text(&inv, 24.0, ARENA_H - 14.0);
}
