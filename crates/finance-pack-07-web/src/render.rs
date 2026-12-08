//! HiDPI Canvas2D renderer (`wasm32` only) for F13 (Markowitz Mean-Variance
//! Efficient Frontier & Two-Fund Separation) and F14 (Mortgage Amortization,
//! Principal Schedule & Refinance Break-Even).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, Palette, ARENA_H, ARENA_W};
use crate::markowitz::{
    dot3, quad_form3, solve_markowitz, FrontierSolution, MarkowitzParams, MarkowitzSim, ASSET_MU,
};
use crate::mortgage::{solve_mortgage, MortgageParams, MortgageSim, MortgageSolution};
use crate::sim::{FinancePack07Controller, SimKind};

const FRONTIER_STEPS: i32 = 56;
const MU_MIN: f64 = 0.00;
const MU_MAX: f64 = 0.13;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack07Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::Markowitz(sim) => {
                let (params, sol) = safe_solution(sim);
                draw_frontier_panel(ctx, &self.pal, sim, &params, &sol);
                draw_weights_panel(ctx, &self.pal, &sol);
            }
            SimKind::Mortgage(sim) => {
                let (params, sol) = safe_mortgage_solution(sim);
                draw_balance_panel(ctx, &self.pal, sim, &params, &sol);
                draw_pi_panel(ctx, &self.pal, &sol);
            }
        }
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn safe_solution(sim: &MarkowitzSim) -> (MarkowitzParams, FrontierSolution) {
    if sim.params.bounds_valid() {
        if let Ok(sol) = solve_markowitz(&sim.params) {
            return (sim.params, sol);
        }
    }
    let def = MarkowitzParams::default();
    let sol = solve_markowitz(&def).expect("default params valid");
    (def, sol)
}

fn draw_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, x: f64, y: f64, w: f64, h: f64) {
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.82));
    ctx.fill_rect(x, y, w, h);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.stroke_rect(x, y, w, h);
}

fn draw_axis_line(ctx: &CanvasRenderingContext2d, color: &str, x0: f64, y0: f64, x1: f64, y1: f64) {
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(x0, y0);
    ctx.line_to(x1, y1);
    ctx.stroke();
}

fn map_lin(val: f64, lo: f64, hi: f64, origin: f64, span: f64) -> f64 {
    let frac = ((val - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    origin + frac * span
}

fn map_y(val: f64, lo: f64, hi: f64, gy: f64, gh: f64) -> f64 {
    let frac = ((val - lo) / (hi - lo).max(1e-6)).clamp(0.0, 1.0);
    gy + gh - frac * gh
}

fn plot_x_max(params: &MarkowitzParams, sol: &FrontierSolution) -> f64 {
    let vols = params.asset_vols();
    let max_asset = vols[0].max(vols[1]).max(vols[2]);
    let hi = max_asset.max(sol.tangency.vol).max(sol.target.vol);
    (hi * 1.18).max(0.22)
}

fn draw_feasible_cloud(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sol: &FrontierSolution,
    rect: (f64, f64, f64, f64),
    x_max: f64,
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_fill_style_str(&pal.blue.css_rgba(0.26));
    let n = 12;
    for i in 0..=n {
        for j in 0..=(n - i) {
            let w0 = f64::from(i) / f64::from(n);
            let w1 = f64::from(j) / f64::from(n);
            let w2 = 1.0 - w0 - w1;
            let w = [w0, w1, w2];
            let vol = quad_form3(w, sol.sigma).max(0.0).sqrt();
            let ret = dot3(w, ASSET_MU);
            let px = map_lin(vol, 0.0, x_max, gx, gw);
            let py = map_y(ret, MU_MIN, MU_MAX, gy, gh);
            ctx.fill_rect(px - 1.2, py - 1.2, 2.4, 2.4);
        }
    }
}

fn stroke_frontier_branch(
    ctx: &CanvasRenderingContext2d,
    sol: &FrontierSolution,
    rect: (f64, f64, f64, f64),
    x_max: f64,
    mu_range: (f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    let (mu_lo, mu_hi) = mu_range;
    ctx.begin_path();
    for i in 0..=FRONTIER_STEPS {
        let t = f64::from(i) / f64::from(FRONTIER_STEPS);
        let mu_p = mu_lo + (mu_hi - mu_lo) * t;
        let pt = sol.frontier_portfolio(mu_p);
        let px = map_lin(pt.vol, 0.0, x_max, gx, gw);
        let py = map_y(pt.ret, MU_MIN, MU_MAX, gy, gh);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.stroke();
}

fn draw_cml_line(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sol: &FrontierSolution,
    rect: (f64, f64, f64, f64),
    x_max: f64,
) {
    let (gx, gy, gw, gh) = rect;
    let slope = sol.tangency.sharpe.max(1e-6);
    let start_vol = ((MU_MIN - sol.rf) / slope).max(0.0);
    let end_vol = x_max.min((MU_MAX - sol.rf) / slope).max(start_vol);
    let x0 = map_lin(start_vol, 0.0, x_max, gx, gw);
    let y0 = map_y(sol.cml_return(start_vol), MU_MIN, MU_MAX, gy, gh);
    let x1 = map_lin(end_vol, 0.0, x_max, gx, gw);
    let y1 = map_y(sol.cml_return(end_vol), MU_MIN, MU_MAX, gy, gh);
    ctx.set_stroke_style_str(&pal.green.css_rgb());
    ctx.set_line_width(2.0);
    ctx.begin_path();
    ctx.move_to(x0, y0);
    ctx.line_to(x1, y1);
    ctx.stroke();
}

fn draw_asset_and_key_markers(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    params: &MarkowitzParams,
    sol: &FrontierSolution,
    rect: (f64, f64, f64, f64),
    x_max: f64,
) {
    let (gx, gy, gw, gh) = rect;
    let vols = params.asset_vols();
    let tags = ["EQ", "BD", "RA"];
    ctx.set_font("600 9px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    for (i, (&vol, &mu)) in vols.iter().zip(ASSET_MU.iter()).enumerate() {
        let px = map_lin(vol, 0.0, x_max, gx, gw);
        let py = map_y(mu, MU_MIN, MU_MAX, gy, gh);
        ctx.set_fill_style_str(&pal.blue.css_rgb());
        ctx.fill_rect(px - 3.0, py - 3.0, 6.0, 6.0);
        ctx.set_fill_style_str(&pal.text_muted.css_rgb());
        let _ = ctx.fill_text(tags[i], px + 5.0, py + 3.0);
    }

    let gmv_x = map_lin(sol.gmv.vol, 0.0, x_max, gx, gw);
    let gmv_y = map_y(sol.gmv.ret, MU_MIN, MU_MAX, gy, gh);
    ctx.set_fill_style_str(&pal.coral.css_rgb());
    ctx.fill_rect(gmv_x - 3.5, gmv_y - 3.5, 7.0, 7.0);

    let tan_x = map_lin(sol.tangency.vol, 0.0, x_max, gx, gw);
    let tan_y = map_y(sol.tangency.ret, MU_MIN, MU_MAX, gy, gh);
    ctx.set_fill_style_str(&pal.green.css_rgb());
    ctx.fill_rect(tan_x - 4.0, tan_y - 4.0, 8.0, 8.0);

    let tgt_x = map_lin(sol.target.vol, 0.0, x_max, gx, gw);
    let tgt_y = map_y(sol.target.ret, MU_MIN, MU_MAX, gy, gh);
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(tgt_x - 3.5, tgt_y - 3.5, 7.0, 7.0);
}

fn draw_frontier_panel(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &MarkowitzSim,
    params: &MarkowitzParams,
    sol: &FrontierSolution,
) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 24.0, pw - 56.0, ph - 44.0);
    let x_max = plot_x_max(params, sol);

    let y_rf = map_y(sol.rf, MU_MIN, MU_MAX, rect.1, rect.3);
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        y_rf,
        rect.0 + rect.2,
        y_rf,
    );
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        rect.1,
        rect.0,
        rect.1 + rect.3,
    );

    draw_feasible_cloud(ctx, pal, sol, rect, x_max);

    ctx.set_stroke_style_str(&pal.coral.css_rgba(0.65));
    ctx.set_line_width(1.5);
    let lower_min = 0.02_f64.min(sol.gmv.ret);
    stroke_frontier_branch(ctx, sol, rect, x_max, (lower_min, sol.gmv.ret));

    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.4);
    stroke_frontier_branch(ctx, sol, rect, x_max, (sol.gmv.ret, MU_MAX));

    draw_cml_line(ctx, pal, sol, rect, x_max);
    draw_asset_and_key_markers(ctx, pal, params, sol, rect, x_max);

    let probe = sol.frontier_portfolio(sim.cursor_ret_pct / 100.0);
    let pr_x = map_lin(probe.vol, 0.0, x_max, rect.0, rect.2);
    let pr_y = map_y(probe.ret, MU_MIN, MU_MAX, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    ctx.fill_rect(pr_x - 2.5, pr_y - 2.5, 5.0, 5.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "EFFICIENT FRONTIER (sigma vs E[R]) | rf={}% rho={} | Sharpe*={}",
            fmt_fixed2(params.rf_pct),
            fmt_fixed2(params.corr_sb),
            fmt_fixed2(sol.tangency.sharpe),
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: Efficient Frontier | Green: CML & Tangency | Coral: GMV/Lower | Blue: Assets/Cloud",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn draw_weight_group(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    weights: [f64; 3],
    group_x: f64,
    rect: (f64, f64, f64, f64),
    bounds: (f64, f64),
) {
    let (_, gy, _, gh) = rect;
    let (lo, hi) = bounds;
    let zero_y = map_y(0.0, lo, hi, gy, gh);
    let colors = [pal.accent, pal.blue, pal.green];
    for (i, (&w, &col)) in weights.iter().zip(colors.iter()).enumerate() {
        let bx = group_x + (i as f64) * 34.0;
        let wy = map_y(w, lo, hi, gy, gh);
        ctx.set_fill_style_str(&col.css_rgb());
        ctx.fill_rect(bx, wy.min(zero_y), 26.0, (wy - zero_y).abs().max(1.5));
    }
}

fn weight_bounds(sol: &FrontierSolution) -> (f64, f64) {
    let mut lo = -0.25_f64;
    let mut hi = 1.05_f64;
    for w in [sol.gmv.weights, sol.tangency.weights, sol.target.weights] {
        for v in w {
            lo = lo.min(v - 0.1);
            hi = hi.max(v + 0.1);
        }
    }
    (lo, hi)
}

fn draw_weights_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sol: &FrontierSolution) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 22.0, pw - 56.0, ph - 40.0);
    let bounds = weight_bounds(sol);
    let zero_y = map_y(0.0, bounds.0, bounds.1, rect.1, rect.3);
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        zero_y,
        rect.0 + rect.2,
        zero_y,
    );

    let xs = [rect.0 + 36.0, rect.0 + 216.0, rect.0 + 396.0];
    let labels = ["GMV", "TANGENCY (MAX SHARPE)", "TARGET RETURN"];
    let sets = [sol.gmv.weights, sol.tangency.weights, sol.target.weights];

    ctx.set_font("600 9px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    for ((w, x), lbl) in sets.iter().zip(xs.iter()).zip(labels.iter()) {
        draw_weight_group(ctx, pal, *w, *x, rect, bounds);
        ctx.set_fill_style_str(&pal.text_muted.css_rgb());
        let _ = ctx.fill_text(lbl, *x, py + ph - 16.0);
    }

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "OPTIMAL WEIGHTS (sum=100%) | Tan: EQ={}% BD={}% RA={}%",
            fmt_fixed2(sol.tangency.weights[0] * 100.0),
            fmt_fixed2(sol.tangency.weights[1] * 100.0),
            fmt_fixed2(sol.tangency.weights[2] * 100.0),
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: Equities (10.5%) | Blue: Bonds (5.8%) | Green: Real Assets/Gold (7.5%)",
        px + 10.0,
        py + ph - 5.0,
    );
}

fn safe_mortgage_solution(sim: &MortgageSim) -> (MortgageParams, MortgageSolution) {
    let params = if sim.params.bounds_valid() {
        sim.params
    } else {
        MortgageParams::default()
    };
    let sol = solve_mortgage(&params);
    (params, sol)
}

fn stroke_balance_curve(
    ctx: &CanvasRenderingContext2d,
    balances: &[f64],
    start_month: usize,
    total_months: f64,
    y_max: f64,
    rect: (f64, f64, f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    ctx.begin_path();
    for (i, &bal) in balances.iter().enumerate() {
        let px = map_lin((start_month + i) as f64, 0.0, total_months, gx, gw);
        let py = map_y(bal, 0.0, y_max, gy, gh);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.stroke();
}

fn draw_balance_panel(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &MortgageSim,
    params: &MortgageParams,
    sol: &MortgageSolution,
) {
    let (px, py, pw, ph) = (24.0, 48.0, 592.0, 168.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 24.0, pw - 56.0, ph - 44.0);
    let total_m = params.total_months() as f64;
    let y_max = params.principal().max(1.0);

    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        rect.1 + rect.3,
        rect.0 + rect.2,
        rect.1 + rect.3,
    );
    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        rect.1,
        rect.0,
        rect.1 + rect.3,
    );

    let refi_x = map_lin(sol.refi_month as f64, 0.0, total_m, rect.0, rect.2);
    draw_axis_line(
        ctx,
        &pal.text_muted.css_rgba(0.6),
        refi_x,
        rect.1,
        refi_x,
        rect.1 + rect.3,
    );

    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(2.4);
    stroke_balance_curve(ctx, &sol.orig.balances, 0, total_m, y_max, rect);

    ctx.set_stroke_style_str(&pal.green.css_rgb());
    ctx.set_line_width(2.0);
    stroke_balance_curve(
        ctx,
        &sol.refi.balances,
        sol.refi_month,
        total_m,
        y_max,
        rect,
    );

    if let Some(be_after) = sol.break_even_months {
        let be_m = (sol.refi_month + be_after).min(params.total_months());
        let be_x = map_lin(be_m as f64, 0.0, total_m, rect.0, rect.2);
        let be_y = map_y(sol.refi.balances[be_after], 0.0, y_max, rect.1, rect.3);
        draw_axis_line(
            ctx,
            &pal.blue.css_rgba(0.7),
            be_x,
            rect.1,
            be_x,
            rect.1 + rect.3,
        );
        ctx.set_fill_style_str(&pal.blue.css_rgb());
        ctx.fill_rect(be_x - 3.5, be_y - 3.5, 7.0, 7.0);
    }

    let c_idx = (sim.cursor_month.round() as usize).min(params.total_months());
    let cx = map_lin(c_idx as f64, 0.0, total_m, rect.0, rect.2);
    let cy = map_y(sol.orig.balances[c_idx], 0.0, y_max, rect.1, rect.3);
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    ctx.fill_rect(cx - 2.5, cy - 2.5, 5.0, 5.0);

    let be_lbl = match sol.break_even_months {
        Some(m) => format!("BE={m}mo"),
        None => "No break-even".into(),
    };
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "REMAINING BALANCE ($0..${}k, {}yr) | {}% -> {}% Yr5 | {be_lbl}",
            params.principal_k.round() as i64,
            params.term_years,
            fmt_fixed2(params.rate_pct),
            fmt_fixed2(params.refi_rate_pct),
        ),
        px + 10.0,
        py + 15.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Amber: Original Balance | Green: Refi Balance (Yr 5) | Blue: Break-Even Marker",
        px + 10.0,
        py + ph - 7.0,
    );
}

fn draw_pi_panel(ctx: &CanvasRenderingContext2d, pal: &Palette, sol: &MortgageSolution) {
    let (px, py, pw, ph) = (24.0, 224.0, 592.0, 102.0);
    draw_panel(ctx, pal, px, py, pw, ph);
    let rect = (px + 42.0, py + 22.0, pw - 56.0, ph - 40.0);
    let years = sol.orig.annual_principal.len().max(1);
    let slot_w = rect.2 / (years as f64);
    let bar_w = (slot_w * 0.72).max(2.0);
    let y_max = (sol.orig.monthly_payment * 12.0).max(1.0);

    draw_axis_line(
        ctx,
        &pal.border_subtle.css_rgb(),
        rect.0,
        rect.1 + rect.3,
        rect.0 + rect.2,
        rect.1 + rect.3,
    );

    for yr in 0..years {
        let bx = rect.0 + (yr as f64) * slot_w + (slot_w - bar_w) * 0.5;
        let prin_h = (sol.orig.annual_principal[yr] / y_max).clamp(0.0, 1.0) * rect.3;
        let int_h = (sol.orig.annual_interest[yr] / y_max).clamp(0.0, 1.0) * rect.3;
        let base_y = rect.1 + rect.3;
        ctx.set_fill_style_str(&pal.green.css_rgb());
        ctx.fill_rect(bx, base_y - prin_h, bar_w, prin_h.max(0.5));
        ctx.set_fill_style_str(&pal.coral.css_rgb());
        ctx.fill_rect(bx, base_y - prin_h - int_h, bar_w, int_h.max(0.5));
    }

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "ANNUAL P&I | M=${}/mo -> ${}/mo | Save=${}/mo | Close=${}k | Net=${}k",
            fmt_fixed2(sol.orig.monthly_payment),
            fmt_fixed2(sol.refi.monthly_payment),
            fmt_fixed2(sol.monthly_savings),
            fmt_fixed2(sol.closing_cost / 1000.0),
            fmt_fixed2(sol.lifetime_net_savings / 1000.0),
        ),
        px + 10.0,
        py + 14.0,
    );
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(
        "Green: Principal Paid | Coral: Interest Paid | Exact B_N = 0.00 (<= 1e-6)",
        px + 10.0,
        py + ph - 5.0,
    );
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &FinancePack07Controller) {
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
