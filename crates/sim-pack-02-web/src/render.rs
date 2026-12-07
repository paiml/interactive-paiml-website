//! HiDPI Canvas2D renderer (`wasm32` only) for Cart-Pole PID + APR1 PolicyMlp, 2D Wave Ripple Tank & Gray-Scott Reaction-Diffusion.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::cart_pole::{CartPoleSim, HISTORY_LEN, THETA_SAFE, X_MAX};
use crate::common::{bounded_canvas_dims, fmt_fixed3, fmt_fixed4, Palette, Rgb, ARENA_H, ARENA_W};
use crate::reaction_diffusion::{ReactionDiffusionSim, DIFF_CFL_LIMIT, NX as GS_NX, NY as GS_NY};
use crate::sim::{SimKind, SimPack02Controller};
use crate::wave_2d::{Wave2dSim, CFL_2D_LIMIT, MAX_ABS_AMP, NX, NY};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &SimPack02Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::CartPole(sim) => {
                draw_cartpole_stage(ctx, &self.pal, sim);
                draw_oscilloscope(ctx, &self.pal, sim);
            }
            SimKind::Wave2d(sim) => {
                draw_wave_tank(ctx, &self.pal, sim);
                draw_wave_scope(ctx, &self.pal, sim);
            }
            SimKind::ReactionDiffusion(sim) => {
                draw_gs_tank(ctx, &self.pal, sim);
                draw_gs_scope(ctx, &self.pal, sim);
            }
        }
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn draw_cartpole_stage(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &CartPoleSim) {
    let (px, py, pw, ph) = (24.0, 42.0, ARENA_W - 48.0, 152.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.6));
    ctx.fill_rect(px, py, pw, ph);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(px, py, pw, ph);

    let track_y = py + ph - 30.0;
    let left_x = px + 44.0;
    let right_x = px + pw - 44.0;
    let mid_x = (left_x + right_x) * 0.5;
    let rail_half = (right_x - left_x) * 0.5;

    ctx.set_stroke_style_str(&pal.text_muted.css_rgb());
    ctx.set_line_width(2.0);
    ctx.begin_path();
    ctx.move_to(left_x, track_y);
    ctx.line_to(right_x, track_y);
    ctx.stroke();

    for bx in [left_x, right_x] {
        ctx.begin_path();
        ctx.move_to(bx, track_y - 12.0);
        ctx.line_to(bx, track_y + 12.0);
        ctx.stroke();
    }

    let ok = sim.invariant_ok();
    let cart_x = mid_x + (sim.x / X_MAX).clamp(-1.05, 1.05) * rail_half;
    draw_safe_cone(ctx, pal, cart_x, track_y - 14.0);
    draw_cart_and_pole(ctx, pal, sim, cart_x, track_y, ok);
}

fn draw_safe_cone(ctx: &CanvasRenderingContext2d, pal: &Palette, cx: f64, pivot_y: f64) {
    let len = 84.0;
    for sign in [-1.0, 1.0] {
        let ang = sign * THETA_SAFE;
        let tx = cx + len * ang.sin();
        let ty = pivot_y - len * ang.cos();
        ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.begin_path();
        ctx.move_to(cx, pivot_y);
        ctx.line_to(tx, ty);
        ctx.stroke();
    }
}

fn draw_cart_and_pole(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &CartPoleSim,
    cart_x: f64,
    track_y: f64,
    ok: bool,
) {
    let col = if ok { pal.accent } else { pal.coral };
    ctx.set_fill_style_str(&pal.blue.css_rgba(0.28));
    ctx.fill_rect(cart_x - 24.0, track_y - 18.0, 48.0, 16.0);
    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(1.8);
    ctx.stroke_rect(cart_x - 24.0, track_y - 18.0, 48.0, 16.0);

    let pivot_y = track_y - 14.0;
    let pole_len = 86.0;
    let tip_x = cart_x + pole_len * sim.theta.sin();
    let tip_y = pivot_y - pole_len * sim.theta.cos();

    ctx.begin_path();
    ctx.move_to(cart_x, pivot_y);
    ctx.line_to(tip_x, tip_y);
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(4.0);
    ctx.stroke();

    ctx.begin_path();
    let _ = ctx.arc(tip_x, tip_y, 7.5, 0.0, TAU);
    ctx.set_fill_style_str(&if ok { pal.green } else { pal.coral }.css_rgb());
    ctx.fill();

    let f_len = (sim.last_force / 24.0).clamp(-1.0, 1.0) * 44.0;
    ctx.begin_path();
    ctx.move_to(cart_x, track_y + 10.0);
    ctx.line_to(cart_x + f_len, track_y + 10.0);
    ctx.set_stroke_style_str(&pal.green.css_rgb());
    ctx.set_line_width(2.5);
    ctx.stroke();
}

struct TraceArea {
    x0: f64,
    w: f64,
    base_y: f64,
    amp: f64,
}

fn draw_trace(
    ctx: &CanvasRenderingContext2d,
    area: TraceArea,
    buf: &[f32; HISTORY_LEN],
    head: usize,
    col: Rgb,
) {
    ctx.begin_path();
    for i in 0..HISTORY_LEN {
        let idx = (head + i) % HISTORY_LEN;
        let px = area.x0 + (i as f64 / (HISTORY_LEN - 1) as f64) * area.w;
        let py = area.base_y - f64::from(buf[idx]) * area.amp;
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(1.8);
    ctx.stroke();
}

fn draw_meter_rows(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    top: f64,
    left_w: f64,
    rows: [(&str, f64, Rgb); 3],
) {
    for (idx, (lbl, val, col)) in rows.into_iter().enumerate() {
        let y = top + 24.0 + (idx as f64) * 38.0;
        ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_text_align("left");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text(lbl, 34.0, y);
        ctx.set_text_align("right");
        ctx.set_fill_style_str(&col.css_rgb());
        let _ = ctx.fill_text(&fmt_fixed3(val), 24.0 + left_w - 10.0, y);
        ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
        ctx.fill_rect(34.0, y + 6.0, left_w - 20.0, 10.0);
        ctx.set_fill_style_str(&col.css_rgb());
        ctx.fill_rect(34.0, y + 6.0, (left_w - 20.0) * val.clamp(0.0, 1.0), 10.0);
    }
}

fn draw_oscilloscope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &CartPoleSim) {
    let (top, h, left_w, right_x, right_w) = draw_scope_panels(ctx, pal);

    let ok = sim.invariant_ok();
    let v = sim.lyapunov_v();
    let rows = [
        ("theta/safe", (sim.theta / THETA_SAFE).abs(), pal.accent),
        ("cart x/2.4", (sim.x / X_MAX).abs(), pal.blue),
        ("Lyapunov V", v, if ok { pal.green } else { pal.coral }),
    ];
    draw_meter_rows(ctx, pal, top, left_w, rows);

    let mid_y = top + h * 0.55;
    draw_trace(
        ctx,
        TraceArea {
            x0: right_x + 6.0,
            w: right_w - 12.0,
            base_y: mid_y,
            amp: 34.0,
        },
        &sim.hist_theta,
        sim.hist_head,
        pal.accent,
    );
    draw_trace(
        ctx,
        TraceArea {
            x0: right_x + 6.0,
            w: right_w - 12.0,
            base_y: mid_y,
            amp: 34.0,
        },
        &sim.hist_x,
        sim.hist_head,
        pal.blue,
    );
    draw_trace(
        ctx,
        TraceArea {
            x0: right_x + 6.0,
            w: right_w - 12.0,
            base_y: top + h - 16.0,
            amp: 24.0,
        },
        &sim.hist_v,
        sim.hist_head,
        if ok { pal.green } else { pal.coral },
    );
}

fn draw_wave_cell(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &Wave2dSim,
    geom: (f64, f64, f64, f64),
    x: usize,
    y: usize,
    ok: bool,
) {
    let (px, py, cw, ch) = geom;
    let idx = y * NX + x;
    let sx = px + (x as f64) * cw;
    let sy = py + (y as f64) * ch;
    if sim.wall[idx] != 0 {
        if (1..NX - 1).contains(&x) && (1..NY - 1).contains(&y) {
            ctx.set_fill_style_str(&pal.text_muted.css_rgb());
            ctx.fill_rect(sx, sy, cw + 0.4, ch + 0.4);
        }
        return;
    }
    let u = sim.u[idx];
    let amp = if u.is_finite() { u.abs() } else { 2.0 };
    if amp <= 0.015 {
        return;
    }
    let col = if !ok {
        pal.coral
    } else if u >= 0.0 {
        pal.accent
    } else {
        pal.blue
    };
    ctx.set_fill_style_str(&col.css_rgba((amp * 1.15).clamp(0.08, 0.95)));
    ctx.fill_rect(sx, sy, cw + 0.5, ch + 0.5);
}

fn draw_tank_frame(ctx: &CanvasRenderingContext2d, pal: &Palette) -> (f64, f64, f64, f64) {
    let (px, py, pw, ph) = (24.0, 42.0, ARENA_W - 48.0, 152.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.8));
    ctx.fill_rect(px, py, pw, ph);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(px, py, pw, ph);
    (px, py, pw, ph)
}

fn draw_scope_panels(ctx: &CanvasRenderingContext2d, pal: &Palette) -> (f64, f64, f64, f64, f64) {
    let (top, h, left_w) = (206.0, 134.0, 224.0);
    let right_x = 24.0 + left_w + 14.0;
    let right_w = ARENA_W - right_x - 24.0;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.55));
    ctx.fill_rect(24.0, top, left_w, h);
    ctx.fill_rect(right_x, top, right_w, h);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(24.0, top, left_w, h);
    ctx.stroke_rect(right_x, top, right_w, h);
    (top, h, left_w, right_x, right_w)
}

fn draw_wave_tank(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &Wave2dSim) {
    let (px, py, pw, ph) = draw_tank_frame(ctx, pal);

    let cw = pw / (NX as f64);
    let ch = ph / (NY as f64);
    let ok = sim.invariant_ok();
    for y in 0..NY {
        for x in 0..NX {
            draw_wave_cell(ctx, pal, sim, (px, py, cw, ch), x, y, ok);
        }
    }
}

fn draw_wave_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &Wave2dSim) {
    let (top, h, left_w, right_x, right_w) = draw_scope_panels(ctx, pal);

    let ok = sim.invariant_ok();
    let cfl_norm = sim.params.cfl() / CFL_2D_LIMIT;
    let e_norm = sim.discrete_energy() / sim.params.max_energy.max(1.0);
    let u_norm = sim.peak_amplitude() / MAX_ABS_AMP;
    let rows = [
        (
            "2D CFL/0.707",
            cfl_norm,
            if ok { pal.green } else { pal.coral },
        ),
        ("Energy/Emax", e_norm, pal.accent),
        ("Peak |u|/2.5", u_norm, pal.blue),
    ];
    draw_meter_rows(ctx, pal, top, left_w, rows);

    let mid_y = top + h * 0.52;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.begin_path();
    ctx.move_to(right_x + 6.0, mid_y);
    ctx.line_to(right_x + right_w - 6.0, mid_y);
    ctx.stroke();

    let row_y = NY / 2;
    ctx.begin_path();
    for x in 0..NX {
        let u = sim.u[row_y * NX + x];
        let u_clamped = if u.is_finite() {
            u.clamp(-1.5, 1.5)
        } else {
            0.0
        };
        let px = right_x + 8.0 + (x as f64 / (NX - 1) as f64) * (right_w - 16.0);
        let py = mid_y - u_clamped * 38.0;
        if x == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(&if ok { pal.accent } else { pal.coral }.css_rgb());
    ctx.set_line_width(2.0);
    ctx.stroke();
}

fn draw_gs_cell(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &ReactionDiffusionSim,
    geom: (f64, f64, f64, f64),
    x: usize,
    y: usize,
    ok: bool,
) {
    let (px, py, cw, ch) = geom;
    let idx = y * GS_NX + x;
    let u = sim.u[idx];
    let v = sim.v[idx];
    let bad = !ok || !u.is_finite() || !v.is_finite() || u < 0.0 || u > 1.0 || v < 0.0 || v > 1.0;
    let sx = px + (x as f64) * cw;
    let sy = py + (y as f64) * ch;
    if bad {
        let strength = if v.is_finite() {
            v.abs().clamp(0.15, 0.95)
        } else {
            0.95
        };
        ctx.set_fill_style_str(&pal.coral.css_rgba(strength));
        ctx.fill_rect(sx, sy, cw + 0.5, ch + 0.5);
        return;
    }
    if v <= 0.03 {
        return;
    }
    let col = if v >= 0.22 { pal.accent } else { pal.blue };
    ctx.set_fill_style_str(&col.css_rgba((v * 2.2).clamp(0.12, 0.95)));
    ctx.fill_rect(sx, sy, cw + 0.5, ch + 0.5);
}

fn draw_gs_tank(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &ReactionDiffusionSim) {
    let (px, py, pw, ph) = draw_tank_frame(ctx, pal);

    let cw = pw / (GS_NX as f64);
    let ch = ph / (GS_NY as f64);
    let ok = sim.invariant_ok();
    for y in 0..GS_NY {
        for x in 0..GS_NX {
            draw_gs_cell(ctx, pal, sim, (px, py, cw, ch), x, y, ok);
        }
    }
}

fn draw_gs_profile(
    ctx: &CanvasRenderingContext2d,
    right_x: f64,
    right_w: f64,
    base_y: f64,
    field: &[f64],
    col: Rgb,
) {
    let row_y = GS_NY / 2;
    ctx.begin_path();
    for x in 0..GS_NX {
        let val = field[row_y * GS_NX + x];
        let cval = if val.is_finite() {
            val.clamp(0.0, 1.2)
        } else {
            1.2
        };
        let px = right_x + 8.0 + (x as f64 / (GS_NX - 1) as f64) * (right_w - 16.0);
        let py = base_y - cval * 82.0;
        if x == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(2.0);
    ctx.stroke();
}

fn draw_gs_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &ReactionDiffusionSim) {
    let (top, h, left_w, right_x, right_w) = draw_scope_panels(ctx, pal);

    let ok = sim.invariant_ok();
    let vmax = sim.v_max();
    let umin = sim.u_min();
    let rows = [
        (
            "4*Du*dt/0.96",
            sim.params.diff_number() / DIFF_CFL_LIMIT,
            if ok { pal.green } else { pal.coral },
        ),
        (
            "Peak v in [0,1]",
            if vmax.is_finite() { vmax } else { 1.0 },
            pal.accent,
        ),
        (
            "Min u in [0,1]",
            if umin.is_finite() { umin } else { 0.0 },
            pal.blue,
        ),
    ];
    draw_meter_rows(ctx, pal, top, left_w, rows);

    let base_y = top + h - 18.0;
    draw_gs_profile(ctx, right_x, right_w, base_y, &sim.u, pal.blue);
    let v_col = if ok { pal.accent } else { pal.coral };
    draw_gs_profile(ctx, right_x, right_w, base_y, &sim.v, v_col);
}

fn hud_stats_text(ctrl: &SimPack02Controller, status: &str) -> String {
    match &ctrl.sim {
        SimKind::CartPole(s) => {
            let apr = if s.apr_verified {
                "APR1=OK"
            } else {
                "APR1=MEM"
            };
            format!("STEPS {} | {apr} | {status}", ctrl.steps())
        }
        SimKind::Wave2d(s) => {
            format!(
                "STEPS {} | CFL={} | {status}",
                ctrl.steps(),
                fmt_fixed4(s.params.cfl())
            )
        }
        SimKind::ReactionDiffusion(s) => {
            format!(
                "STEPS {} | F={} | {status}",
                ctrl.steps(),
                fmt_fixed4(s.params.f)
            )
        }
    }
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &SimPack02Controller) {
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 20.0, 26.0);

    ctx.set_text_align("right");
    let ok = ctrl.invariant_text().starts_with("OK:");
    let col = if ok { pal.green } else { pal.coral };
    let status = if !ok {
        "FALSIFIED"
    } else if !ctrl.is_playing() {
        "PAUSED"
    } else {
        "LIVE"
    };
    ctx.set_fill_style_str(&col.css_rgb());
    let text = hud_stats_text(ctrl, status);
    let _ = ctx.fill_text(&text, ARENA_W - 20.0, 26.0);
}
