//! HiDPI Canvas2D renderer (`wasm32` only) for F05 (US Treasury Yield Curve) & F06 (Compound Interest & Rule of 72).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, Palette, ARENA_H, ARENA_W};
use crate::compound_interest::{
    continuous_amount, discrete_amount, doubling_error_abs_rel, doubling_time_discrete, rule_of_k,
    CompoundInterestSim,
};
use crate::data::{treasury_row, TREASURY_END_YEAR, TREASURY_START_YEAR};
use crate::sim::{FinancePack03Controller, SimKind};
use crate::yield_curve::{
    nelson_siegel_forward, nelson_siegel_yield, spread_10y_2y, YieldCurveSim,
};

const MAX_TAU: f64 = 30.0;
const CURVE_SAMPLES: usize = 60;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack03Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::YieldCurve(sim) => {
                draw_yield_curve_panel(ctx, &self.pal, sim);
                draw_spread_strip(ctx, &self.pal, sim);
            }
            SimKind::CompoundInterest(sim) => {
                draw_growth_panel(ctx, &self.pal, sim);
                draw_rule72_error_panel(ctx, &self.pal, sim);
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

fn curve_y_bounds(sim: &YieldCurveSim) -> (f64, f64) {
    let mut lo = 0.0_f64;
    let mut hi = 6.0_f64;
    for i in 0..=CURVE_SAMPLES {
        let tau = MAX_TAU * (i as f64) / (CURVE_SAMPLES as f64);
        let y = nelson_siegel_yield(&sim.params, tau);
        let f = nelson_siegel_forward(&sim.params, tau);
        if y.is_finite() {
            lo = lo.min(y);
            hi = hi.max(y);
        }
        if f.is_finite() {
            lo = lo.min(f);
            hi = hi.max(f);
        }
    }
    let row = treasury_row(sim.params.year);
    lo = lo.min(row.dtb3).min(row.dgs2).min(row.dgs10) - 0.5;
    hi = hi.max(row.dtb3).max(row.dgs2).max(row.dgs10) + 0.8;
    (lo, hi)
}

fn stroke_ns_curve(
    ctx: &CanvasRenderingContext2d,
    sim: &YieldCurveSim,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    is_forward: bool,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.begin_path();
    for i in 0..=CURVE_SAMPLES {
        let tau = MAX_TAU * (i as f64) / (CURVE_SAMPLES as f64);
        let v = if is_forward {
            nelson_siegel_forward(&sim.params, tau)
        } else {
            nelson_siegel_yield(&sim.params, tau)
        };
        let tx = gx + (tau / MAX_TAU) * gw;
        let ty = map_y(v, lo, hi, gy, gh);
        if i == 0 {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_inversion_band(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &YieldCurveSim,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
) {
    let sp = spread_10y_2y(&sim.params);
    if !sp.is_finite() || sp >= 0.0 {
        return;
    }
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    let x2 = gx + (2.0 / MAX_TAU) * gw;
    let x10 = gx + (10.0 / MAX_TAU) * gw;
    let y2 = map_y(nelson_siegel_yield(&sim.params, 2.0), lo, hi, gy, gh);
    let y10 = map_y(nelson_siegel_yield(&sim.params, 10.0), lo, hi, gy, gh);
    ctx.set_fill_style_str(&pal.coral.css_rgba(0.18));
    ctx.fill_rect(x2, y2.min(y10), x10 - x2, (y10 - y2).abs().max(2.0));
}

fn draw_fred_markers(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &YieldCurveSim,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    let row = treasury_row(sim.params.year);
    let pts = [(0.25, row.dtb3), (2.0, row.dgs2), (10.0, row.dgs10)];
    ctx.set_fill_style_str(&pal.green.css_rgb());
    for (tau, yv) in pts {
        let px = gx + (tau / MAX_TAU) * gw;
        let py = map_y(yv, lo, hi, gy, gh);
        ctx.fill_rect(px - 3.5, py - 3.5, 7.0, 7.0);
    }
}

fn draw_yield_curve_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &YieldCurveSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 24.0, pw - 52.0, ph - 44.0);
    let bounds = curve_y_bounds(sim);

    draw_inversion_band(ctx, pal, sim, rect, bounds);

    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(1.6);
    stroke_ns_curve(ctx, sim, rect, bounds, true);

    let sp = spread_10y_2y(&sim.params);
    let spot_col = if sp < 0.0 { pal.coral } else { pal.accent };
    ctx.set_stroke_style_str(&spot_col.css_rgb());
    ctx.set_line_width(2.4);
    stroke_ns_curve(ctx, sim, rect, bounds, false);

    draw_fred_markers(ctx, pal, sim, rect, bounds);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "NELSON-SIEGEL SPOT y(tau) & FORWARD f(tau) | 10Y-2Y = {}%",
            fmt_fixed2(sp)
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "Maturity 0-30Y | Green squares: FRED {} (3M/2Y/10Y) | Blue: f(tau)",
            sim.params.year
        ),
        px + 10.0,
        py + ph - 7.0,
    );
}

fn draw_spread_strip(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &YieldCurveSim) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let (gx, gy, gw, gh) = (px + 38.0, py + 22.0, pw - 52.0, ph - 38.0);
    let span = (TREASURY_END_YEAR - TREASURY_START_YEAR) as f64;
    let zero_y = map_y(0.0, -1.5, 3.0, gy, gh);

    // Zero-line
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(gx, zero_y);
    ctx.line_to(gx + gw, zero_y);
    ctx.stroke();

    // Inversion shading bars + spread polyline
    let bar_w = (gw / span).max(2.0);
    ctx.begin_path();
    for y in TREASURY_START_YEAR..=TREASURY_END_YEAR {
        let sp = treasury_row(y).spread_10y_2y();
        let tx = gx + ((y - TREASURY_START_YEAR) as f64 / span) * gw;
        let ty = map_y(sp, -1.5, 3.0, gy, gh);
        if sp < 0.0 {
            ctx.set_fill_style_str(&pal.coral.css_rgba(0.28));
            ctx.fill_rect(
                tx - bar_w * 0.4,
                zero_y,
                bar_w * 0.8,
                (ty - zero_y).max(1.5),
            );
        }
        if y == TREASURY_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(1.8);
    ctx.stroke();

    // Animated cursor marker
    let cy = sim
        .cursor_year
        .clamp(TREASURY_START_YEAR, TREASURY_END_YEAR);
    let crow = treasury_row(cy);
    let cx = gx + ((cy - TREASURY_START_YEAR) as f64 / span) * gw;
    let cpy = map_y(crow.spread_10y_2y(), -1.5, 3.0, gy, gh);
    ctx.set_fill_style_str(&pal.blue.css_rgb());
    ctx.fill_rect(cx - 3.5, cpy - 3.5, 7.0, 7.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "FRED 10Y-2Y SPREAD (1977-2025) | {}: {}% (coral = inverted)",
            cy,
            fmt_fixed2(crow.spread_10y_2y())
        ),
        px + 10.0,
        py + 14.0,
    );
}

fn stroke_growth_curve(
    ctx: &CanvasRenderingContext2d,
    sim: &CompoundInterestSim,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    freq_m: Option<i32>,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    let p = sim.params.principal.clamp(1.0, 1_000_000.0);
    let r = (sim.params.rate_pct / 100.0).clamp(0.001, 0.50);
    let years = sim.params.years.clamp(1.0, 100.0);
    ctx.begin_path();
    for i in 0..=CURVE_SAMPLES {
        let frac = (i as f64) / (CURVE_SAMPLES as f64);
        let t = years * frac;
        let v = match freq_m {
            Some(m) => discrete_amount(p, r, m, t),
            None => continuous_amount(p, r, t),
        };
        let tx = gx + frac * gw;
        let ty = map_y(v, lo, hi, gy, gh);
        if i == 0 {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_growth_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &CompoundInterestSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 24.0, pw - 52.0, ph - 44.0);
    let p = sim.params.principal.clamp(1.0, 1_000_000.0);
    let r = (sim.params.rate_pct / 100.0).clamp(0.001, 0.50);
    let years = sim.params.years.clamp(1.0, 100.0);
    let hi = continuous_amount(p, r, years).max(p * 1.1) * 1.05;
    let bounds = (p * 0.9, hi);

    let curves: [(Option<i32>, String, f64); 4] = [
        (Some(1), pal.text_muted.css_rgb(), 1.5),
        (Some(12), pal.green.css_rgb(), 1.8),
        (Some(365), pal.blue.css_rgb(), 1.8),
        (None, pal.accent.css_rgb(), 2.4),
    ];
    for (m, col, lw) in curves {
        ctx.set_stroke_style_str(&col);
        ctx.set_line_width(lw);
        stroke_growth_curve(ctx, sim, rect, bounds, m);
    }

    let ct = sim.cursor_t.clamp(0.0, years);
    let m_act = sim.params.freq_m.clamp(1, 3650);
    let a_cur = discrete_amount(p, r, m_act, ct);
    let cx = rect.0 + (ct / years) * rect.2;
    let cy = map_y(a_cur, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.coral.css_rgb());
    ctx.fill_rect(cx - 3.5, cy - 3.5, 7.0, 7.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "WEALTH GROWTH A(m,t) | t={}y: A(m={})=${} vs A_inf=${}",
            fmt_fixed2(ct),
            m_act,
            fmt_fixed2(a_cur),
            fmt_fixed2(continuous_amount(p, r, ct))
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Muted: m=1 (Annual) | Green: m=12 (Monthly) | Blue: m=365 (Daily) | Amber: e^(rt)",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn stroke_rule_error(
    ctx: &CanvasRenderingContext2d,
    rect: (f64, f64, f64, f64),
    rule_k: f64,
    col: &str,
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_stroke_style_str(col);
    ctx.set_line_width(1.8);
    ctx.begin_path();
    for i in 0..=48 {
        let r_pct = 1.0 + 24.0 * (i as f64) / 48.0;
        let r = r_pct / 100.0;
        let exact = doubling_time_discrete(r, 1);
        let (_, rel) = doubling_error_abs_rel(rule_of_k(r, rule_k), exact);
        let tx = gx + ((r_pct - 1.0) / 24.0) * gw;
        let ty = map_y(rel * 100.0, -15.0, 10.0, gy, gh);
        if i == 0 {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_rule72_error_panel(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &CompoundInterestSim,
) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 22.0, pw - 52.0, ph - 38.0);
    let zero_y = map_y(0.0, -15.0, 10.0, rect.1, rect.3);

    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(rect.0, zero_y);
    ctx.line_to(rect.0 + rect.2, zero_y);
    ctx.stroke();

    stroke_rule_error(ctx, rect, 72.0, &pal.accent.css_rgb());
    stroke_rule_error(ctx, rect, 70.0, &pal.blue.css_rgb());
    stroke_rule_error(ctx, rect, 69.3, &pal.green.css_rgb());

    let rp = sim.params.rate_pct.clamp(1.0, 25.0);
    let r = rp / 100.0;
    let (_, rel72) = doubling_error_abs_rel(rule_of_k(r, 72.0), doubling_time_discrete(r, 1));
    let mx = rect.0 + ((rp - 1.0) / 24.0) * rect.2;
    let my = map_y(rel72 * 100.0, -15.0, 10.0, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.coral.css_rgb());
    ctx.fill_rect(mx - 3.5, my - 3.5, 7.0, 7.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "DOUBLING-TIME REL ERROR vs ln(2)/ln(1+r) (1%-25%) | r={}%: R72={}%",
            fmt_fixed2(rp),
            fmt_fixed2(rel72 * 100.0)
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: Rule of 72 | Blue: Rule of 70 | Green: Rule of 69.3",
        px + 10.0,
        py + ph - 6.0,
    );
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &FinancePack03Controller) {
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
