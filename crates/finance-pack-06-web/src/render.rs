//! HiDPI Canvas2D renderer (`wasm32` only) for F11 (US Phillips Curve & NAIRU Expectations,
//! 1960-2024) and F12 (Sovereign Debt-to-GDP Dynamics, 1966-2024).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, Palette, ARENA_H, ARENA_W};
use crate::data::{
    debt_row, phillips_row, DEBT_END_YEAR, DEBT_START_YEAR, PHILLIPS_END_YEAR, PHILLIPS_START_YEAR,
};
use crate::federal_debt::{
    project_debt_path, snowball_term, stabilizing_primary_balance, DebtParams, FederalDebtSim,
};
use crate::phillips_curve::{
    nairu_star, ols_fit_window, unemployment_gap, OlsFit, PhillipsCurveSim, PhillipsParams,
};
use crate::sim::{FinancePack06Controller, SimKind};

const X_GAP_MIN: f64 = -4.0;
const X_GAP_MAX: f64 = 6.0;
const Y_PI_MIN: f64 = -2.0;
const Y_PI_MAX: f64 = 15.0;
const TS_Y_MIN: f64 = -1.0;
const TS_Y_MAX: f64 = 15.0;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack06Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::PhillipsCurve(sim) => {
                draw_scatter_panel(ctx, &self.pal, sim);
                draw_timeseries_panel(ctx, &self.pal, sim);
            }
            SimKind::FederalDebt(sim) => {
                draw_debt_trajectory_panel(ctx, &self.pal, sim);
                draw_snowball_pb_panel(ctx, &self.pal, sim);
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

fn map_lin(val: f64, lo: f64, hi: f64, start: f64, span: f64) -> f64 {
    let frac = ((val - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    start + frac * span
}

fn map_y(val: f64, lo: f64, hi: f64, gy: f64, gh: f64) -> f64 {
    let frac = ((val - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    gy + gh - frac * gh
}

fn draw_line(
    ctx: &CanvasRenderingContext2d,
    color: &str,
    width: f64,
    p0: (f64, f64),
    p1: (f64, f64),
) {
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(width);
    ctx.begin_path();
    ctx.move_to(p0.0, p0.1);
    ctx.line_to(p1.0, p1.1);
    ctx.stroke();
}

fn safe_params(sim: &PhillipsCurveSim) -> PhillipsParams {
    if sim.params.bounds_valid() {
        sim.params
    } else {
        PhillipsParams::default()
    }
}

fn draw_ols_line(
    ctx: &CanvasRenderingContext2d,
    color: &str,
    width: f64,
    fit: &OlsFit,
    pi_e_pct: f64,
    rect: (f64, f64, f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    let y0 = fit.predict_pi(pi_e_pct, X_GAP_MIN);
    let y1 = fit.predict_pi(pi_e_pct, X_GAP_MAX);
    let p0 = (
        map_lin(X_GAP_MIN, X_GAP_MIN, X_GAP_MAX, gx, gw),
        map_y(y0, Y_PI_MIN, Y_PI_MAX, gy, gh),
    );
    let p1 = (
        map_lin(X_GAP_MAX, X_GAP_MIN, X_GAP_MAX, gx, gw),
        map_y(y1, Y_PI_MIN, Y_PI_MAX, gy, gh),
    );
    draw_line(ctx, color, width, p0, p1);
}

fn draw_scatter_points(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    p: &PhillipsParams,
    cursor_year: i32,
    rect: (f64, f64, f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    for yr in PHILLIPS_START_YEAR..=PHILLIPS_END_YEAR {
        let row = phillips_row(yr);
        let gap = unemployment_gap(row, p.nairu_shift_pct);
        let sx = map_lin(gap, X_GAP_MIN, X_GAP_MAX, gx, gw);
        let sy = map_y(row.cpi_yoy, Y_PI_MIN, Y_PI_MAX, gy, gh);
        let in_win = (p.start_year..=p.end_year).contains(&yr);
        let alpha = if in_win { 0.95 } else { 0.35 };
        let col = if yr < p.split_year {
            pal.blue.css_rgba(alpha)
        } else {
            pal.coral.css_rgba(alpha)
        };
        let r = if in_win { 3.0 } else { 2.0 };
        ctx.set_fill_style_str(&col);
        ctx.fill_rect(sx - r, sy - r, r * 2.0, r * 2.0);
    }
    let cur = phillips_row(cursor_year);
    let cx = map_lin(
        unemployment_gap(cur, p.nairu_shift_pct),
        X_GAP_MIN,
        X_GAP_MAX,
        gx,
        gw,
    );
    let cy = map_y(cur.cpi_yoy, Y_PI_MIN, Y_PI_MAX, gy, gh);
    ctx.set_fill_style_str(&pal.green.css_rgb());
    ctx.fill_rect(cx - 4.0, cy - 4.0, 8.0, 8.0);
}

fn draw_scatter_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &PhillipsCurveSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 24.0, pw - 56.0, ph - 44.0);
    let p = safe_params(sim);

    let x0 = map_lin(0.0, X_GAP_MIN, X_GAP_MAX, rect.0, rect.2);
    let y_pie = map_y(p.pi_e_pct, Y_PI_MIN, Y_PI_MAX, rect.1, rect.3);
    let grid = pal.border_subtle.css_rgb();
    draw_line(ctx, &grid, 1.0, (x0, rect.1), (x0, rect.1 + rect.3));
    draw_line(ctx, &grid, 1.0, (rect.0, y_pie), (rect.0 + rect.2, y_pie));

    let pre = ols_fit_window(&p, PHILLIPS_START_YEAR, p.split_year - 1);
    let post = ols_fit_window(&p, p.split_year, PHILLIPS_END_YEAR);
    draw_ols_line(ctx, &pal.blue.css_rgb(), 1.8, &pre, p.pi_e_pct, rect);
    draw_ols_line(ctx, &pal.coral.css_rgb(), 1.8, &post, p.pi_e_pct, rect);

    let user_y0 = p.pi_e_pct - p.beta_slope * X_GAP_MIN;
    let user_y1 = p.pi_e_pct - p.beta_slope * X_GAP_MAX;
    draw_line(
        ctx,
        &pal.accent.css_rgb(),
        2.4,
        (rect.0, map_y(user_y0, Y_PI_MIN, Y_PI_MAX, rect.1, rect.3)),
        (
            rect.0 + rect.2,
            map_y(user_y1, Y_PI_MIN, Y_PI_MAX, rect.1, rect.3),
        ),
    );

    draw_scatter_points(ctx, pal, &p, sim.cursor_year, rect);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "PHILLIPS SCATTER (u-u* vs CPI%) | Pre-{} b={} | Post-{} b={}",
            p.split_year,
            fmt_fixed2(pre.beta_ols),
            p.split_year,
            fmt_fixed2(post.beta_ols),
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Blue: Pre-split OLS | Coral: Post-split OLS | Amber: pi_e - beta*(u-u*) | Green: Year",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn stroke_ts_series(
    ctx: &CanvasRenderingContext2d,
    color: &str,
    width: f64,
    p: &PhillipsParams,
    rect: (f64, f64, f64, f64),
    mode: u8,
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(width);
    ctx.begin_path();
    for yr in PHILLIPS_START_YEAR..=PHILLIPS_END_YEAR {
        let row = phillips_row(yr);
        let val = match mode {
            0 => row.unrate,
            1 => nairu_star(row, p.nairu_shift_pct),
            _ => row.cpi_yoy,
        };
        let sx = map_lin(
            f64::from(yr),
            f64::from(PHILLIPS_START_YEAR),
            f64::from(PHILLIPS_END_YEAR),
            gx,
            gw,
        );
        let sy = map_y(val, TS_Y_MIN, TS_Y_MAX, gy, gh);
        if yr == PHILLIPS_START_YEAR {
            ctx.move_to(sx, sy);
        } else {
            ctx.line_to(sx, sy);
        }
    }
    ctx.stroke();
}

fn draw_timeseries_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &PhillipsCurveSim) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 22.0, pw - 56.0, ph - 38.0);
    let p = safe_params(sim);

    let split_x = map_lin(
        f64::from(p.split_year),
        f64::from(PHILLIPS_START_YEAR),
        f64::from(PHILLIPS_END_YEAR),
        rect.0,
        rect.2,
    );
    draw_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        1.2,
        (split_x, rect.1),
        (split_x, rect.1 + rect.3),
    );

    stroke_ts_series(ctx, &pal.blue.css_rgb(), 1.6, &p, rect, 1);
    stroke_ts_series(ctx, &pal.coral.css_rgb(), 1.8, &p, rect, 0);
    stroke_ts_series(ctx, &pal.accent.css_rgb(), 2.0, &p, rect, 2);

    let cur_x = map_lin(
        f64::from(sim.cursor_year),
        f64::from(PHILLIPS_START_YEAR),
        f64::from(PHILLIPS_END_YEAR),
        rect.0,
        rect.2,
    );
    draw_line(
        ctx,
        &pal.green.css_rgba(0.75),
        1.2,
        (cur_x, rect.1),
        (cur_x, rect.1 + rect.3),
    );

    let row = phillips_row(sim.cursor_year);
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "TIME SERIES 1960-2024 | {} u={}% u*={}% CPI={}%",
            row.year,
            fmt_fixed2(row.unrate),
            fmt_fixed2(nairu_star(row, p.nairu_shift_pct)),
            fmt_fixed2(row.cpi_yoy),
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Coral: UNRATE | Blue: NAIRU u* | Amber: CPI YoY% | Green: Cursor Year",
        px + 10.0,
        py + ph - 6.0,
    );
}

fn safe_debt_params(sim: &FederalDebtSim) -> DebtParams {
    if sim.params.bounds_valid() {
        sim.params
    } else {
        DebtParams::default()
    }
}

fn debt_y_bounds(path: &[f64], b0_pct: f64) -> (f64, f64) {
    let mut hi = 140.0_f64.max(b0_pct + 20.0);
    for &b in path {
        if b.is_finite() {
            hi = hi.max(b + 10.0);
        }
    }
    (0.0, hi.min(350.0))
}

fn stroke_hist_debt(
    ctx: &CanvasRenderingContext2d,
    color: &str,
    x_end: f64,
    y_max: f64,
    rect: (f64, f64, f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(2.0);
    ctx.begin_path();
    for yr in DEBT_START_YEAR..=DEBT_END_YEAR {
        let row = debt_row(yr);
        let sx = map_lin(f64::from(yr), f64::from(DEBT_START_YEAR), x_end, gx, gw);
        let sy = map_y(row.debt_gdp_pct, 0.0, y_max, gy, gh);
        if yr == DEBT_START_YEAR {
            ctx.move_to(sx, sy);
        } else {
            ctx.line_to(sx, sy);
        }
    }
    ctx.stroke();
}

fn stroke_proj_debt(
    ctx: &CanvasRenderingContext2d,
    color: &str,
    path: &[f64],
    x_end: f64,
    y_max: f64,
    rect: (f64, f64, f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(2.4);
    ctx.begin_path();
    for (i, &b) in path.iter().enumerate() {
        let yr = f64::from(DEBT_END_YEAR + i as i32);
        let sx = map_lin(yr, f64::from(DEBT_START_YEAR), x_end, gx, gw);
        let sy = map_y(b, 0.0, y_max, gy, gh);
        if i == 0 {
            ctx.move_to(sx, sy);
        } else {
            ctx.line_to(sx, sy);
        }
    }
    ctx.stroke();
}

fn draw_debt_trajectory_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &FederalDebtSim) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 24.0, pw - 56.0, ph - 44.0);
    let p = safe_debt_params(sim);
    let path = project_debt_path(&p);
    let x_end = f64::from(DEBT_END_YEAR + p.horizon_yr);
    let (_, y_max) = debt_y_bounds(&path, p.b0_pct);

    let x_2024 = map_lin(
        f64::from(DEBT_END_YEAR),
        f64::from(DEBT_START_YEAR),
        x_end,
        rect.0,
        rect.2,
    );
    draw_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        1.2,
        (x_2024, rect.1),
        (x_2024, rect.1 + rect.3),
    );
    let y_stab = map_y(p.b0_pct, 0.0, y_max, rect.1, rect.3);
    draw_line(
        ctx,
        &pal.green.css_rgb(),
        1.8,
        (x_2024, y_stab),
        (rect.0 + rect.2, y_stab),
    );

    stroke_hist_debt(ctx, &pal.blue.css_rgb(), x_end, y_max, rect);
    let proj_col = if path.last().copied().unwrap_or(p.b0_pct) > p.b0_pct + 0.5 {
        pal.coral.css_rgb()
    } else {
        pal.accent.css_rgb()
    };
    stroke_proj_debt(ctx, &proj_col, &path, x_end, y_max, rect);

    let idx = sim.cursor_step.min(path.len().saturating_sub(1));
    let cx = map_lin(
        f64::from(DEBT_END_YEAR + idx as i32),
        f64::from(DEBT_START_YEAR),
        x_end,
        rect.0,
        rect.2,
    );
    let cy = map_y(path[idx], 0.0, y_max, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.green.css_rgb());
    ctx.fill_rect(cx - 4.0, cy - 4.0, 8.0, 8.0);

    let pb_star = stabilizing_primary_balance(p.b0_pct, p.r_pct, p.g_pct);
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "DEBT-TO-GDP 1966-{} | b0={}% -> b_T={}% | pb*={}%",
            DEBT_END_YEAR + p.horizon_yr,
            fmt_fixed2(p.b0_pct),
            fmt_fixed2(path.last().copied().unwrap_or(p.b0_pct)),
            fmt_fixed2(pb_star),
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Blue: FRED Historical 1966-2024 | Coral/Amber: Projected b_t | Green: Stabilizing pb* Flat",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn stroke_snowball_series(
    ctx: &CanvasRenderingContext2d,
    color: &str,
    rect: (f64, f64, f64, f64),
    is_snowball: bool,
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(1.8);
    ctx.begin_path();
    for yr in DEBT_START_YEAR..=DEBT_END_YEAR {
        let row = debt_row(yr);
        let val = if is_snowball {
            snowball_term(row.debt_gdp_pct, row.eff_r_pct, row.nom_g_pct)
        } else {
            row.primary_bal_pct
        };
        let sx = map_lin(
            f64::from(yr),
            f64::from(DEBT_START_YEAR),
            f64::from(DEBT_END_YEAR),
            gx,
            gw,
        );
        let sy = map_y(val, -15.0, 8.0, gy, gh);
        if yr == DEBT_START_YEAR {
            ctx.move_to(sx, sy);
        } else {
            ctx.line_to(sx, sy);
        }
    }
    ctx.stroke();
}

fn draw_snowball_pb_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &FederalDebtSim) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 22.0, pw - 56.0, ph - 38.0);
    let p = safe_debt_params(sim);

    let y0 = map_y(0.0, -15.0, 8.0, rect.1, rect.3);
    draw_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        1.2,
        (rect.0, y0),
        (rect.0 + rect.2, y0),
    );
    stroke_snowball_series(ctx, &pal.coral.css_rgb(), rect, true);
    stroke_snowball_series(ctx, &pal.blue.css_rgb(), rect, false);

    let user_snow = snowball_term(p.b0_pct, p.r_pct, p.g_pct);
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "SNOWBALL ((r-g)/(1+g))*b vs PRIMARY BALANCE (% GDP) | User: snow={}% pb={}%",
            fmt_fixed2(user_snow),
            fmt_fixed2(p.pb_pct),
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Coral: (r-g) snowball term | Blue: approximate primary balance, not the published series",
        px + 10.0,
        py + ph - 6.0,
    );
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &FinancePack06Controller) {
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
