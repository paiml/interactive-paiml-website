//! HiDPI Canvas2D renderer (`wasm32` only) for F09 (Bond Pricing, Macaulay/Modified
//! Duration & Convexity) and F10 (US Real Wages vs Nonfarm Business Productivity, 1947-2024).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::bond_duration::{
    bond_metrics, bond_price, dur_conv_price_change, duration_price_change, evaluate_shock,
    BondDurationSim, BondMetrics, BondParams,
};
use crate::common::{bounded_canvas_dims, fmt_fixed2, Palette, ARENA_H, ARENA_W};
use crate::data::{WAGE_END_YEAR, WAGE_START_YEAR};
use crate::sim::{FinancePack05Controller, SimKind};
use crate::wage_productivity::{evaluate_year, WageProdParams, WageProductivitySim};

const PLOT_BPS_MIN: f64 = -300.0;
const PLOT_BPS_MAX: f64 = 300.0;
const PLOT_STEPS: i32 = 60;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack05Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::BondDuration(sim) => {
                draw_price_yield_panel(ctx, &self.pal, sim);
                draw_error_panel(ctx, &self.pal, sim);
            }
            SimKind::WageProductivity(sim) => {
                draw_wage_index_panel(ctx, &self.pal, sim);
                draw_wedge_panel(ctx, &self.pal, sim);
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

fn map_x(bps: f64, gx: f64, gw: f64) -> f64 {
    let frac = ((bps - PLOT_BPS_MIN) / (PLOT_BPS_MAX - PLOT_BPS_MIN)).clamp(0.0, 1.0);
    gx + frac * gw
}

fn map_y(val: f64, lo: f64, hi: f64, gy: f64, gh: f64) -> f64 {
    let frac = ((val - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0);
    gy + gh - frac * gh
}

fn draw_axis_line(ctx: &CanvasRenderingContext2d, color: &str, x0: f64, y0: f64, x1: f64, y1: f64) {
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(x0, y0);
    ctx.line_to(x1, y1);
    ctx.stroke();
}

fn safe_params(sim: &BondDurationSim) -> BondParams {
    if sim.params.bounds_valid() {
        sim.params
    } else {
        BondParams::default()
    }
}

fn price_y_bounds(p: &BondParams, m: &BondMetrics) -> (f64, f64) {
    let mut lo = m.price;
    let mut hi = m.price;
    for i in 0..=PLOT_STEPS {
        let bps =
            PLOT_BPS_MIN + (PLOT_BPS_MAX - PLOT_BPS_MIN) * (f64::from(i) / f64::from(PLOT_STEPS));
        let dy = bps / 10_000.0;
        let exact = bond_price(p.coupon(), p.ytm() + dy, p.maturity_yr);
        let lin = m.price + duration_price_change(m, dy);
        lo = lo.min(exact).min(lin);
        hi = hi.max(exact).max(lin);
    }
    let pad = ((hi - lo) * 0.08).max(10.0);
    ((lo - pad).max(0.0), hi + pad)
}

fn stroke_price_curve(
    ctx: &CanvasRenderingContext2d,
    p: &BondParams,
    m: &BondMetrics,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    mode: u8,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.begin_path();
    for i in 0..=PLOT_STEPS {
        let bps =
            PLOT_BPS_MIN + (PLOT_BPS_MAX - PLOT_BPS_MIN) * (f64::from(i) / f64::from(PLOT_STEPS));
        let dy = bps / 10_000.0;
        let val = match mode {
            0 => bond_price(p.coupon(), p.ytm() + dy, p.maturity_yr),
            1 => m.price + duration_price_change(m, dy),
            _ => m.price + dur_conv_price_change(m, dy),
        };
        let px = map_x(bps, gx, gw);
        let py = map_y(val, lo, hi, gy, gh);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.stroke();
}

fn draw_price_yield_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &BondDurationSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 24.0, pw - 56.0, ph - 44.0);
    let p = safe_params(sim);
    let m = bond_metrics(p.coupon(), p.ytm(), p.maturity_yr);
    let bounds = price_y_bounds(&p, &m);

    let x0 = map_x(0.0, rect.0, rect.2);
    let y0 = map_y(m.price, bounds.0, bounds.1, rect.1, rect.3);
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        x0,
        rect.1,
        x0,
        rect.1 + rect.3,
    );
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        y0,
        rect.0 + rect.2,
        y0,
    );

    ctx.set_stroke_style_str(&pal.coral.css_rgb());
    ctx.set_line_width(1.7);
    stroke_price_curve(ctx, &p, &m, rect, bounds, 1);

    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(2.0);
    stroke_price_curve(ctx, &p, &m, rect, bounds, 2);

    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.4);
    stroke_price_curve(ctx, &p, &m, rect, bounds, 0);

    let shock_x = map_x(
        p.shock_bps.clamp(PLOT_BPS_MIN, PLOT_BPS_MAX),
        rect.0,
        rect.2,
    );
    let ev = evaluate_shock(&p, &m, p.shock_dy());
    let y_ex = map_y(ev.exact_price, bounds.0, bounds.1, rect.1, rect.3);
    let y_lin = map_y(ev.lin_price, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(shock_x - 3.5, y_ex - 3.5, 7.0, 7.0);
    ctx.set_fill_style_str(&pal.coral.css_rgb());
    ctx.fill_rect(shock_x - 3.0, y_lin - 3.0, 6.0, 6.0);

    let probe_x = map_x(sim.cursor_bps, rect.0, rect.2);
    let probe_p = bond_price(
        p.coupon(),
        p.ytm() + sim.cursor_bps / 10_000.0,
        p.maturity_yr,
    );
    let probe_y = map_y(probe_p, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.green.css_rgb());
    ctx.fill_rect(probe_x - 2.5, probe_y - 2.5, 5.0, 5.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "PRICE-YIELD (-300..+300 bps) | P=${} D_mac={}y D_mod={} Conv={}",
            fmt_fixed2(m.price),
            fmt_fixed2(m.macaulay_dur),
            fmt_fixed2(m.modified_dur),
            fmt_fixed2(m.convexity),
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: Exact P(y+dy) | Blue: Dur+Conv | Coral: Linear Dur | Green: Probe",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn error_y_bounds(p: &BondParams, m: &BondMetrics) -> (f64, f64) {
    let mut lo = -2.0_f64;
    let mut hi = 5.0_f64;
    for i in 0..=PLOT_STEPS {
        let bps =
            PLOT_BPS_MIN + (PLOT_BPS_MAX - PLOT_BPS_MIN) * (f64::from(i) / f64::from(PLOT_STEPS));
        let ev = evaluate_shock(p, m, bps / 10_000.0);
        lo = lo.min(ev.err_lin).min(ev.err_quad);
        hi = hi.max(ev.err_lin).max(ev.err_quad);
    }
    let pad = ((hi - lo) * 0.12).max(1.0);
    (lo - pad, hi + pad)
}

fn stroke_error_curve(
    ctx: &CanvasRenderingContext2d,
    p: &BondParams,
    m: &BondMetrics,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    is_quad: bool,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.begin_path();
    for i in 0..=PLOT_STEPS {
        let bps =
            PLOT_BPS_MIN + (PLOT_BPS_MAX - PLOT_BPS_MIN) * (f64::from(i) / f64::from(PLOT_STEPS));
        let ev = evaluate_shock(p, m, bps / 10_000.0);
        let val = if is_quad { ev.err_quad } else { ev.err_lin };
        let px = map_x(bps, gx, gw);
        let py = map_y(val, lo, hi, gy, gh);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.stroke();
}

fn draw_error_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &BondDurationSim) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 22.0, pw - 56.0, ph - 38.0);
    let p = safe_params(sim);
    let m = bond_metrics(p.coupon(), p.ytm(), p.maturity_yr);
    let bounds = error_y_bounds(&p, &m);

    let x0 = map_x(0.0, rect.0, rect.2);
    let zero_y = map_y(0.0, bounds.0, bounds.1, rect.1, rect.3);
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        zero_y,
        rect.0 + rect.2,
        zero_y,
    );
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        x0,
        rect.1,
        x0,
        rect.1 + rect.3,
    );

    ctx.set_stroke_style_str(&pal.coral.css_rgb());
    ctx.set_line_width(2.2);
    stroke_error_curve(ctx, &p, &m, rect, bounds, false);

    ctx.set_stroke_style_str(&pal.green.css_rgb());
    ctx.set_line_width(2.0);
    stroke_error_curve(ctx, &p, &m, rect, bounds, true);

    let shock_x = map_x(
        p.shock_bps.clamp(PLOT_BPS_MIN, PLOT_BPS_MAX),
        rect.0,
        rect.2,
    );
    let ev = evaluate_shock(&p, &m, p.shock_dy());
    let y_lin = map_y(ev.err_lin, bounds.0, bounds.1, rect.1, rect.3);
    let y_quad = map_y(ev.err_quad, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.coral.css_rgb());
    ctx.fill_rect(shock_x - 3.5, y_lin - 3.5, 7.0, 7.0);
    ctx.set_fill_style_str(&pal.green.css_rgb());
    ctx.fill_rect(shock_x - 3.0, y_quad - 3.0, 6.0, 6.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "APPROXIMATION ERROR | dy={}bps: Exact-Lin=${} | Exact-(Dur+Conv)=${}",
            fmt_fixed2(p.shock_bps),
            fmt_fixed2(ev.err_lin),
            fmt_fixed2(ev.err_quad),
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Coral: Exact - Linear Duration | Green: Exact - (Duration + Convexity)",
        px + 10.0,
        py + ph - 6.0,
    );
}

// --- F10: US Real Wages vs Nonfarm Business Productivity (1947-2024) ---

fn map_year_x(year: i32, gx: f64, gw: f64) -> f64 {
    let span = (WAGE_END_YEAR - WAGE_START_YEAR).max(1) as f64;
    let frac = (f64::from(year - WAGE_START_YEAR) / span).clamp(0.0, 1.0);
    gx + frac * gw
}

fn safe_wage_params(sim: &WageProductivitySim) -> WageProdParams {
    if sim.params.bounds_valid() {
        sim.params
    } else {
        WageProdParams::default()
    }
}

fn wage_index_bounds(p: &WageProdParams) -> (f64, f64) {
    let mut lo = 100.0_f64;
    let mut hi = 100.0_f64;
    for y in WAGE_START_YEAR..=WAGE_END_YEAR {
        let m = evaluate_year(p, y);
        lo = lo.min(m.i_prod).min(m.i_wage_cpi).min(m.i_wage_pce);
        hi = hi.max(m.i_prod).max(m.i_wage_cpi).max(m.i_wage_pce);
    }
    let pad = ((hi - lo) * 0.08).max(10.0);
    ((lo - pad).max(0.0), hi + pad)
}

fn fill_productivity_gap(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    p: &WageProdParams,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.set_fill_style_str(&pal.coral.css_rgba(0.14));
    ctx.begin_path();
    for y in WAGE_START_YEAR..=WAGE_END_YEAR {
        let m = evaluate_year(p, y);
        let px = map_year_x(y, gx, gw);
        let py = map_y(m.i_prod, lo, hi, gy, gh);
        if y == WAGE_START_YEAR {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    for y in (WAGE_START_YEAR..=WAGE_END_YEAR).rev() {
        let m = evaluate_year(p, y);
        let px = map_year_x(y, gx, gw);
        let py = map_y(m.i_wage_cpi, lo, hi, gy, gh);
        ctx.line_to(px, py);
    }
    ctx.close_path();
    ctx.fill();
}

fn stroke_wage_series(
    ctx: &CanvasRenderingContext2d,
    p: &WageProdParams,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    mode: u8,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.begin_path();
    for y in WAGE_START_YEAR..=WAGE_END_YEAR {
        let m = evaluate_year(p, y);
        let val = match mode {
            0 => m.i_prod,
            1 => m.i_wage_pce,
            _ => m.i_wage_cpi,
        };
        let px = map_year_x(y, gx, gw);
        let py = map_y(val, lo, hi, gy, gh);
        if y == WAGE_START_YEAR {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.stroke();
}

fn draw_wage_index_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &WageProductivitySim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 24.0, pw - 56.0, ph - 44.0);
    let p = safe_wage_params(sim);
    let bounds = wage_index_bounds(&p);

    let bx = map_year_x(p.base_year, rect.0, rect.2);
    let y100 = map_y(100.0, bounds.0, bounds.1, rect.1, rect.3);
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        bx,
        rect.1,
        bx,
        rect.1 + rect.3,
    );
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        y100,
        rect.0 + rect.2,
        y100,
    );

    fill_productivity_gap(ctx, pal, &p, rect, bounds);

    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(2.0);
    stroke_wage_series(ctx, &p, rect, bounds, 2);

    ctx.set_stroke_style_str(&pal.green.css_rgb());
    ctx.set_line_width(2.0);
    stroke_wage_series(ctx, &p, rect, bounds, 1);

    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.4);
    stroke_wage_series(ctx, &p, rect, bounds, 0);

    let cy = sim.cursor_year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
    let m = evaluate_year(&p, cy);
    let cx = map_year_x(cy, rect.0, rect.2);
    let yp = map_y(m.i_prod, bounds.0, bounds.1, rect.1, rect.3);
    let yc = map_y(m.i_wage_cpi, bounds.0, bounds.1, rect.1, rect.3);
    let ye = map_y(m.i_wage_pce, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(cx - 3.5, yp - 3.5, 7.0, 7.0);
    ctx.set_fill_style_str(&pal.green.css_rgb());
    ctx.fill_rect(cx - 3.0, ye - 3.0, 6.0, 6.0);
    ctx.set_fill_style_str(&pal.blue.css_rgb());
    ctx.fill_rect(cx - 3.0, yc - 3.0, 6.0, 6.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "INDEXED PRODUCTIVITY vs REAL WAGE (base {}=100) | {}: Prod={} PCE={} CPI={}",
            p.base_year,
            cy,
            fmt_fixed2(m.i_prod),
            fmt_fixed2(m.i_wage_pce),
            fmt_fixed2(m.i_wage_cpi),
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: BLS OPHNFB | Green: Real Comp (PCE) | Blue: Real Comp (CPI-U) | Shade: Gap",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn wedge_y_bounds(p: &WageProdParams) -> (f64, f64) {
    let mut lo = -10.0_f64;
    let mut hi = 20.0_f64;
    for y in WAGE_START_YEAR..=WAGE_END_YEAR {
        let m = evaluate_year(p, y);
        lo = lo.min(m.total_gap_pct).min(m.deflator_wedge_pct);
        hi = hi.max(m.total_gap_pct).max(m.deflator_wedge_pct);
    }
    let pad = ((hi - lo) * 0.12).max(4.0);
    (lo - pad, hi + pad)
}

fn draw_wedge_bars(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    p: &WageProdParams,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    zero_y: f64,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    let span = (WAGE_END_YEAR - WAGE_START_YEAR) as f64;
    let bar_w = (gw / span).max(2.0);
    ctx.set_fill_style_str(&pal.green.css_rgba(0.45));
    for y in WAGE_START_YEAR..=WAGE_END_YEAR {
        let m = evaluate_year(p, y);
        let tx = map_year_x(y, gx, gw);
        let ty = map_y(m.deflator_wedge_pct, lo, hi, gy, gh);
        ctx.fill_rect(
            tx - bar_w * 0.4,
            ty.min(zero_y),
            bar_w * 0.8,
            (ty - zero_y).abs().max(1.2),
        );
    }
}

fn stroke_total_gap_pct(
    ctx: &CanvasRenderingContext2d,
    p: &WageProdParams,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.begin_path();
    for y in WAGE_START_YEAR..=WAGE_END_YEAR {
        let m = evaluate_year(p, y);
        let tx = map_year_x(y, gx, gw);
        let ty = map_y(m.total_gap_pct, lo, hi, gy, gh);
        if y == WAGE_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_wedge_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &WageProductivitySim) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 22.0, pw - 56.0, ph - 38.0);
    let p = safe_wage_params(sim);
    let bounds = wedge_y_bounds(&p);
    let zero_y = map_y(0.0, bounds.0, bounds.1, rect.1, rect.3);
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        zero_y,
        rect.0 + rect.2,
        zero_y,
    );

    draw_wedge_bars(ctx, pal, &p, rect, bounds, zero_y);

    ctx.set_stroke_style_str(&pal.coral.css_rgb());
    ctx.set_line_width(2.2);
    stroke_total_gap_pct(ctx, &p, rect, bounds);

    let cy = sim.cursor_year.clamp(WAGE_START_YEAR, WAGE_END_YEAR);
    let m = evaluate_year(&p, cy);
    let cx = map_year_x(cy, rect.0, rect.2);
    let yg = map_y(m.total_gap_pct, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.coral.css_rgb());
    ctx.fill_rect(cx - 3.5, yg - 3.5, 7.0, 7.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "DEFLATOR WEDGE vs TOTAL GAP (% of Prod) | {}: Total={}% | PCE-CPI={}%",
            cy,
            fmt_fixed2(m.total_gap_pct),
            fmt_fixed2(m.deflator_wedge_pct),
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "Coral Line: Total Gap | Green Bars: PCE-CPI Wedge | Blend={} Cash={}",
            fmt_fixed2(m.i_wage_blended),
            fmt_fixed2(m.i_cash_wage),
        ),
        px + 10.0,
        py + ph - 6.0,
    );
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &FinancePack05Controller) {
    ctx.set_font("600 11px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 24.0, 32.0);
    ctx.set_text_align("right");
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(ctrl.scenario_label(), ARENA_W - 24.0, 32.0);
    ctx.set_text_align("left");
    let status = if ctrl.invariant_text().starts_with("OK:") {
        pal.green
    } else {
        pal.coral
    };
    ctx.set_fill_style_str(&status.css_rgb());
    let _ = ctx.fill_text(&ctrl.invariant_text(), 24.0, ARENA_H - 18.0);
}
