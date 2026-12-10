//! HiDPI Canvas2D renderer (`wasm32` only) for F01 (Income Inequality & Gini) & F02 (Inflation & CPI-U).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, fmt_fixed3, Palette, Rgb, ARENA_H, ARENA_W};
use crate::data::{
    bls_cpi_u, census_row, wid_row, CENSUS_END_YEAR, CENSUS_START_YEAR, CPI_END_YEAR,
    CPI_START_YEAR,
};
use crate::income_inequality::{lorenz_trapezoid_gini, IncomeInequalitySim};
use crate::inflation_cpi::InflationCpiSim;
use crate::sim::{FinancePack01Controller, SimKind};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack01Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::IncomeInequality(sim) => draw_inequality(ctx, &self.pal, sim),
            SimKind::InflationCpi(sim) => draw_inflation(ctx, &self.pal, sim),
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

fn draw_lorenz_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &IncomeInequalitySim) {
    let (lx, ly, lw, lh) = (24.0, 52.0, 276.0, 250.0);
    draw_panel(ctx, pal, lx, ly, lw, lh);
    let (px, py, pw, ph) = (lx + 34.0, ly + 22.0, lw - 48.0, lh - 48.0);

    // Line of equality
    ctx.begin_path();
    ctx.move_to(px, py + ph);
    ctx.line_to(px + pw, py);
    ctx.set_stroke_style_str(&pal.text_muted.css_rgba(0.55));
    ctx.set_line_width(1.2);
    ctx.stroke();

    // Lorenz curve
    let (widths, shares) = sim.active_lorenz_brackets();
    let (g_trap, _, _) = lorenz_trapezoid_gini(&widths, &shares);
    let col: Rgb = if sim.invariant_ok() {
        pal.accent
    } else {
        pal.coral
    };
    ctx.begin_path();
    ctx.move_to(px, py + ph);
    let mut cp = 0.0;
    let mut cl = 0.0;
    for (&w, &s) in widths.iter().zip(shares.iter()) {
        cp += w;
        cl += s;
        ctx.line_to(px + cp * pw, py + ph - cl.clamp(0.0, 1.0) * ph);
    }
    ctx.line_to(px + pw, py);
    ctx.close_path();
    ctx.set_fill_style_str(&col.css_rgba(0.18));
    ctx.fill();

    ctx.begin_path();
    ctx.move_to(px, py + ph);
    cp = 0.0;
    cl = 0.0;
    for (&w, &s) in widths.iter().zip(shares.iter()) {
        cp += w;
        cl += s;
        ctx.line_to(px + cp * pw, py + ph - cl.clamp(0.0, 1.0) * ph);
    }
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(2.4);
    ctx.stroke();

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let kind = if sim.params.series == 1 {
        "APPROX "
    } else {
        ""
    };
    let _ = ctx.fill_text(
        &format!("{kind}LORENZ CURVE (G={})", fmt_fixed3(g_trap)),
        lx + 10.0,
        ly + 15.0,
    );
}

fn draw_inequality_history_panel(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &IncomeInequalitySim,
) {
    let (rx, ry, rw, rh) = (314.0, 52.0, 302.0, 250.0);
    draw_panel(ctx, pal, rx, ry, rw, rh);
    let (gx, gy, gw, gh) = (rx + 36.0, ry + 26.0, rw - 50.0, rh - 52.0);
    let span = (CENSUS_END_YEAR - CENSUS_START_YEAR) as f64;
    let (ymin, ymax, series_col, title) = if sim.params.series == 1 {
        let title = "APPROX TOP 1% SHARE, NOT THE PUBLISHED SERIES";
        (0.08, 0.24, pal.blue, title)
    } else {
        let title = "CENSUS H-4 GINI, 1967-2023 (NOT CHECKED)";
        (0.36, 0.52, pal.green, title)
    };
    ctx.begin_path();
    for y in CENSUS_START_YEAR..=CENSUS_END_YEAR {
        let val = if sim.params.series == 1 {
            wid_row(y).top1_share
        } else {
            census_row(y).official_gini
        };
        let tx = gx + ((y - CENSUS_START_YEAR) as f64 / span) * gw;
        let ty = gy + gh - ((val - ymin) / (ymax - ymin)).clamp(0.0, 1.0) * gh;
        if y == CENSUS_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.set_stroke_style_str(&series_col.css_rgb());
    ctx.set_line_width(2.2);
    ctx.stroke();

    // Cursor marker
    let cy = sim.cursor_year.clamp(CENSUS_START_YEAR, CENSUS_END_YEAR);
    let cval = if sim.params.series == 1 {
        wid_row(cy).top1_share
    } else {
        census_row(cy).official_gini
    };
    let cx = gx + ((cy - CENSUS_START_YEAR) as f64 / span) * gw;
    let cpy = gy + gh - ((cval - ymin) / (ymax - ymin)).clamp(0.0, 1.0) * gh;
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(cx - 3.5, cpy - 3.5, 7.0, 7.0);

    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(title, rx + 10.0, ry + 15.0);
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!("Year {}: {}", cy, fmt_fixed3(cval)),
        rx + 10.0,
        ry + rh - 8.0,
    );
}

fn draw_inequality(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &IncomeInequalitySim) {
    draw_lorenz_panel(ctx, pal, sim);
    draw_inequality_history_panel(ctx, pal, sim);
}

fn draw_inflation(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &InflationCpiSim) {
    let (px, py, pw, ph) = (24.0, 52.0, 592.0, 250.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let (gx, gy, gw, gh) = (px + 46.0, py + 28.0, pw - 64.0, ph - 58.0);
    let span = (CPI_END_YEAR - CPI_START_YEAR) as f64;
    let cpi_max = 330.0_f64;

    // 1978 CPI-W & 1983 OER vertical regime lines
    for yr in [1978, 1983] {
        let vx = gx + ((yr - CPI_START_YEAR) as f64 / span) * gw;
        ctx.begin_path();
        ctx.move_to(vx, gy);
        ctx.line_to(vx, gy + gh);
        ctx.set_stroke_style_str(&pal.text_muted.css_rgba(0.35));
        ctx.set_line_width(1.0);
        ctx.stroke();
    }

    // CPI-U curve
    ctx.begin_path();
    for y in CPI_START_YEAR..=CPI_END_YEAR {
        let cpi = bls_cpi_u(y);
        let tx = gx + ((y - CPI_START_YEAR) as f64 / span) * gw;
        let ty = gy + gh - (cpi / cpi_max).clamp(0.0, 1.0) * gh;
        if y == CPI_START_YEAR {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.2);
    ctx.stroke();

    // Purchasing power decay over active window
    let s = sim
        .params
        .start_year
        .clamp(CPI_START_YEAR, CPI_END_YEAR - 1);
    let e = sim.params.end_year.clamp(s + 1, CPI_END_YEAR);
    let cpi0 = bls_cpi_u(s);
    ctx.begin_path();
    for y in s..=e {
        let pp = (cpi0 / bls_cpi_u(y)).clamp(0.0, 1.0);
        let tx = gx + ((y - CPI_START_YEAR) as f64 / span) * gw;
        let ty = gy + gh - pp * gh;
        if y == s {
            ctx.move_to(tx, ty);
        } else {
            ctx.line_to(tx, ty);
        }
    }
    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(2.0);
    ctx.stroke();

    let cy = sim.cursor_year.clamp(CPI_START_YEAR, CPI_END_YEAR);
    let cx = gx + ((cy - CPI_START_YEAR) as f64 / span) * gw;
    let cpi_c = bls_cpi_u(cy);
    let cpy = gy + gh - (cpi_c / cpi_max).clamp(0.0, 1.0) * gh;
    ctx.set_fill_style_str(&pal.green.css_rgb());
    ctx.fill_rect(cx - 3.5, cpy - 3.5, 7.0, 7.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        "BLS CPI-U (1913-2024, AMBER) vs PURCHASING POWER (BLUE)",
        px + 10.0,
        py + 16.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "Year {}: CPI-U={} | {}",
            cy,
            fmt_fixed2(cpi_c),
            sim.methodology_note()
        ),
        px + 10.0,
        py + ph - 10.0,
    );
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &FinancePack01Controller) {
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
