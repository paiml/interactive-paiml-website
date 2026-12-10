//! HiDPI Canvas2D renderer (`wasm32` only) for F07 (Taylor Rule, 1960-2024)
//! and F08 (US Real Home Prices & Price-to-Income FHFA HPI, 1975-2024).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, Palette, ARENA_H, ARENA_W};
use crate::data::{
    hpi_row, taylor_row, HPI_END_YEAR, HPI_START_YEAR, TAYLOR_END_YEAR, TAYLOR_START_YEAR,
};
use crate::housing_hpi::{
    home_price_usd, loan_principal, monthly_mortgage_payment, payment_to_income_pct,
    price_to_income_ratio, real_hpi, HousingHpiSim, DTI_THRESHOLD_PCT,
};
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
            SimKind::HousingHpi(sim) => {
                draw_hpi_panel(ctx, &self.pal, sim);
                draw_affordability_panel(ctx, &self.pal, sim);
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

fn map_range_x(year: i32, start: i32, end: i32, gx: f64, gw: f64) -> f64 {
    let span = (end - start).max(1) as f64;
    gx + ((year - start) as f64 / span) * gw
}

fn draw_horiz_line(
    ctx: &CanvasRenderingContext2d,
    color: &str,
    rect: (f64, f64, f64, f64),
    y_pos: f64,
) {
    let (gx, _, gw, _) = rect;
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(gx, y_pos);
    ctx.line_to(gx + gw, y_pos);
    ctx.stroke();
}

// --- F07: Taylor Rule ---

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
        let tx = map_range_x(y, TAYLOR_START_YEAR, TAYLOR_END_YEAR, gx, gw);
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
        let tx = map_range_x(y, TAYLOR_START_YEAR, TAYLOR_END_YEAR, gx, gw);
        let ty = map_y(v, lo, hi, gy, gh);
        if y == TAYLOR_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_rates_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &TaylorRuleSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 24.0, pw - 52.0, ph - 44.0);
    let bounds = rates_y_bounds(sim);
    let zlb_y = map_y(0.0, bounds.0, bounds.1, rect.1, rect.3);
    draw_horiz_line(ctx, &pal.border_subtle.css_rgb(), rect, zlb_y);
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
    let cx = map_range_x(cy, TAYLOR_START_YEAR, TAYLOR_END_YEAR, rect.0, rect.2);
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
            "FEDFUNDS vs ILLUSTRATIVE TAYLOR RULE (1960-2024) | {}: FFR={}% Taylor={}%",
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
        let tx = map_range_x(y, TAYLOR_START_YEAR, TAYLOR_END_YEAR, gx, gw);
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
    draw_horiz_line(ctx, &pal.border_subtle.css_rgb(), rect, zero_y);
    draw_gap_bars(ctx, pal, sim, rect, zero_y);

    let cy = sim.cursor_year.clamp(TAYLOR_START_YEAR, TAYLOR_END_YEAR);
    let row = taylor_row(cy);
    let gap = policy_stance_gap(&sim.params, row);
    let raw = taylor_raw_rate(&sim.params, row.core_pce, row.output_gap);
    let cx = map_range_x(cy, TAYLOR_START_YEAR, TAYLOR_END_YEAR, rect.0, rect.2);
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
            "ILLUSTRATIVE STANCE (FFR - i_taylor) | {}: {}% [{zlb_tag}]",
            cy,
            fmt_fixed2(gap)
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "{}: FRED core PCE={}% | Approximate output gap={}% (not published) | i_raw={}%",
            cy,
            fmt_fixed2(row.core_pce),
            fmt_fixed2(row.output_gap),
            fmt_fixed2(raw)
        ),
        px + 10.0,
        py + ph - 6.0,
    );
}

// --- F08: FHFA HPI & Affordability ---

fn hpi_y_bounds(base_year: i32) -> (f64, f64) {
    let base_cpi = hpi_row(base_year).cpi_u;
    let mut hi: f64 = 700.0;
    for y in HPI_START_YEAR..=HPI_END_YEAR {
        let row = hpi_row(y);
        let r = real_hpi(row.hpi_nom, row.cpi_u, base_cpi);
        hi = hi.max(row.hpi_nom).max(r);
    }
    (0.0, (hi * 1.08).min(2400.0))
}

fn stroke_hpi_series(
    ctx: &CanvasRenderingContext2d,
    base_cpi: f64,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
    is_real: bool,
) {
    let (gx, gy, gw, gh) = rect;
    let (lo, hi) = bounds;
    ctx.begin_path();
    for y in HPI_START_YEAR..=HPI_END_YEAR {
        let row = hpi_row(y);
        let v = if is_real {
            real_hpi(row.hpi_nom, row.cpi_u, base_cpi)
        } else {
            row.hpi_nom
        };
        let tx = map_range_x(y, HPI_START_YEAR, HPI_END_YEAR, gx, gw);
        let ty = map_y(v, lo, hi, gy, gh);
        if y == HPI_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_hpi_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &HousingHpiSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 24.0, pw - 52.0, ph - 44.0);
    let by = sim.params.base_year.clamp(HPI_START_YEAR, HPI_END_YEAR);
    let base_cpi = hpi_row(by).cpi_u;
    let bounds = hpi_y_bounds(by);

    let bx = map_range_x(by, HPI_START_YEAR, HPI_END_YEAR, rect.0, rect.2);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(bx, rect.1);
    ctx.line_to(bx, rect.1 + rect.3);
    ctx.stroke();

    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.2);
    stroke_hpi_series(ctx, base_cpi, rect, bounds, false);
    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(2.2);
    stroke_hpi_series(ctx, base_cpi, rect, bounds, true);

    let cy = sim.cursor_year.clamp(HPI_START_YEAR, HPI_END_YEAR);
    let row = hpi_row(cy);
    let hpi_r = real_hpi(row.hpi_nom, row.cpi_u, base_cpi);
    let cx = map_range_x(cy, HPI_START_YEAR, HPI_END_YEAR, rect.0, rect.2);
    let y_nom = map_y(row.hpi_nom, bounds.0, bounds.1, rect.1, rect.3);
    let y_real = map_y(hpi_r, bounds.0, bounds.1, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(cx - 3.5, y_nom - 3.5, 7.0, 7.0);
    ctx.set_fill_style_str(&pal.blue.css_rgb());
    ctx.fill_rect(cx - 3.0, y_real - 3.0, 6.0, 6.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "FHFA HPI NOMINAL vs REAL (1975-2024, base {by}) | {cy}: Nom={} Real={}",
            fmt_fixed2(row.hpi_nom),
            fmt_fixed2(hpi_r)
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: Nominal FHFA USSTHPI (1980=100) | Blue: CPI-U Real HPI | Vertical: Base Year",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn draw_pti_bars(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &HousingHpiSim,
    rect: (f64, f64, f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    let span = (HPI_END_YEAR - HPI_START_YEAR) as f64;
    let bar_w = (gw / span).max(2.0);
    let base_y = gy + gh;
    for y in HPI_START_YEAR..=HPI_END_YEAR {
        let row = hpi_row(y);
        let price = home_price_usd(row.hpi_nom);
        let pmt = monthly_mortgage_payment(
            loan_principal(price, sim.params.down_pct),
            row.mortgage_rate,
            sim.params.term_years,
        );
        let pti = payment_to_income_pct(pmt, row.median_income);
        let tx = map_range_x(y, HPI_START_YEAR, HPI_END_YEAR, gx, gw);
        let ty = map_y(pti, 0.0, 55.0, gy, gh);
        let col = if pti > DTI_THRESHOLD_PCT {
            pal.coral.css_rgba(0.45)
        } else {
            pal.green.css_rgba(0.45)
        };
        ctx.set_fill_style_str(&col);
        ctx.fill_rect(tx - bar_w * 0.4, ty, bar_w * 0.8, (base_y - ty).max(1.5));
    }
}

fn stroke_pir_curve(ctx: &CanvasRenderingContext2d, pal: &Palette, rect: (f64, f64, f64, f64)) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(1.9);
    ctx.begin_path();
    for y in HPI_START_YEAR..=HPI_END_YEAR {
        let row = hpi_row(y);
        let pir = price_to_income_ratio(home_price_usd(row.hpi_nom), row.median_income);
        let tx = map_range_x(y, HPI_START_YEAR, HPI_END_YEAR, gx, gw);
        let ty = map_y(pir, 1.5, 6.5, gy, gh);
        if y == HPI_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.stroke();
}

fn draw_affordability_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &HousingHpiSim) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 38.0, py + 22.0, pw - 52.0, ph - 38.0);

    draw_pti_bars(ctx, pal, sim, rect);
    let dti_y = map_y(DTI_THRESHOLD_PCT, 0.0, 55.0, rect.1, rect.3);
    draw_horiz_line(ctx, &pal.coral.css_rgb(), rect, dti_y);
    stroke_pir_curve(ctx, pal, rect);

    let cy = sim.cursor_year.clamp(HPI_START_YEAR, HPI_END_YEAR);
    let row = hpi_row(cy);
    let price = home_price_usd(row.hpi_nom);
    let pmt = monthly_mortgage_payment(
        loan_principal(price, sim.params.down_pct),
        sim.params.rate_pct,
        sim.params.term_years,
    );
    let pti = payment_to_income_pct(pmt, row.median_income);
    let pir = price_to_income_ratio(price, row.median_income);
    let cx = map_range_x(cy, HPI_START_YEAR, HPI_END_YEAR, rect.0, rect.2);
    let cpy = map_y(pti, 0.0, 55.0, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(cx - 3.5, cpy - 3.5, 7.0, 7.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "AFFORDABILITY (PTI % & P/I) | {cy}: PTI={}% P/I={}x [28% DTI Line]",
            fmt_fixed2(pti),
            fmt_fixed2(pir)
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "Rate={}% Down={}% Term={}y | HistRate={}% Pmt=${}/mo",
            fmt_fixed2(sim.params.rate_pct),
            fmt_fixed2(sim.params.down_pct),
            sim.params.term_years,
            fmt_fixed2(row.mortgage_rate),
            fmt_fixed2(pmt)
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
