//! HiDPI Canvas2D renderer (`wasm32` only) for Coupled Oscillators.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed3, Palette, Rgb, ARENA_H, ARENA_W};
use crate::coupled_oscillators::{CoupledOscillatorsSim, HISTORY_LEN};
use crate::sim::SimPack01Controller;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &SimPack01Controller) {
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

        let sx = css_w / ARENA_W;
        let sy = css_h / ARENA_H;
        let _ = ctx.set_transform(scale * sx, 0.0, 0.0, scale * sy, 0.0, 0.0);

        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        draw_springs_and_masses(ctx, &self.pal, &ctrl.sim);
        draw_energy_and_trace(ctx, &self.pal, &ctrl.sim);
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn draw_spring(ctx: &CanvasRenderingContext2d, x0: f64, x1: f64, y: f64, coils: usize, col: Rgb) {
    let span = x1 - x0;
    let step = span / ((coils * 2) as f64);
    ctx.begin_path();
    ctx.move_to(x0, y);
    for i in 1..(coils * 2) {
        let px = x0 + (i as f64) * step;
        let py = if i % 2 == 1 { y - 10.0 } else { y + 10.0 };
        ctx.line_to(px, py);
    }
    ctx.line_to(x1, y);
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(2.0);
    ctx.stroke();
}

fn draw_mass(ctx: &CanvasRenderingContext2d, cx: f64, cy: f64, label: &str, col: Rgb) {
    let r = 22.0;
    ctx.set_fill_style_str(&col.css_rgba(0.25));
    ctx.fill_rect(cx - r, cy - r, r * 2.0, r * 2.0);
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(2.2);
    ctx.stroke_rect(cx - r, cy - r, r * 2.0, r * 2.0);
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("center");
    ctx.set_fill_style_str(&col.css_rgb());
    let _ = ctx.fill_text(label, cx, cy + 4.0);
}

fn draw_springs_and_masses(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &CoupledOscillatorsSim,
) {
    let panel_x = 24.0;
    let panel_y = 42.0;
    let panel_w = ARENA_W - 48.0;
    let panel_h = 136.0;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.55));
    ctx.fill_rect(panel_x, panel_y, panel_w, panel_h);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(panel_x, panel_y, panel_w, panel_h);

    let cy = panel_y + panel_h * 0.56;
    let left_wall = panel_x + 22.0;
    let right_wall = panel_x + panel_w - 22.0;
    ctx.set_stroke_style_str(&pal.text_muted.css_rgb());
    ctx.set_line_width(3.0);
    ctx.begin_path();
    ctx.move_to(left_wall, cy - 34.0);
    ctx.line_to(left_wall, cy + 34.0);
    ctx.move_to(right_wall, cy - 34.0);
    ctx.line_to(right_wall, cy + 34.0);
    ctx.stroke();

    let eq1 = left_wall + (right_wall - left_wall) * 0.32;
    let eq2 = left_wall + (right_wall - left_wall) * 0.68;
    let disp_scale = 46.0;
    let x1_px =
        (eq1 + sim.x1.clamp(-1.8, 1.8) * disp_scale).clamp(left_wall + 40.0, right_wall - 110.0);
    let x2_px = (eq2 + sim.x2.clamp(-1.8, 1.8) * disp_scale).clamp(x1_px + 56.0, right_wall - 40.0);

    for eq in [eq1, eq2] {
        ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.begin_path();
        ctx.move_to(eq, cy - 36.0);
        ctx.line_to(eq, cy + 36.0);
        ctx.stroke();
    }

    draw_spring(ctx, left_wall, x1_px - 22.0, cy, 6, pal.accent);
    draw_spring(ctx, x1_px + 22.0, x2_px - 22.0, cy, 6, pal.blue);
    draw_spring(ctx, x2_px + 22.0, right_wall, cy, 6, pal.accent);

    draw_mass(ctx, x1_px, cy, "m1", pal.accent);
    draw_mass(ctx, x2_px, cy, "m2", pal.green);
}

fn draw_energy_and_trace(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &CoupledOscillatorsSim,
) {
    let top = 190.0;
    let h = 150.0;
    let left_w = 240.0;
    let right_x = 24.0 + left_w + 14.0;
    let right_w = ARENA_W - right_x - 24.0;

    // Modal energy panel
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.55));
    ctx.fill_rect(24.0, top, left_w, h);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(24.0, top, left_w, h);

    let (e1, e2) = sim.modal_energies();
    let e_tot = e1 + e2;
    let denom = sim.params.e0.max(e_tot).max(0.1);
    let ok = sim.invariant_ok();
    let rows = [
        ("E1 (Symmetric)", e1, pal.accent),
        ("E2 (Antisym)", e2, pal.blue),
        ("E1+E2 vs E0", e_tot, if ok { pal.green } else { pal.coral }),
    ];
    for (idx, (lbl, val, col)) in rows.into_iter().enumerate() {
        let y = top + 28.0 + (idx as f64) * 40.0;
        ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_text_align("left");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text(lbl, 34.0, y);
        ctx.set_text_align("right");
        ctx.set_fill_style_str(&col.css_rgb());
        let _ = ctx.fill_text(&fmt_fixed3(val), 24.0 + left_w - 10.0, y);

        ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
        ctx.fill_rect(34.0, y + 6.0, left_w - 20.0, 12.0);
        let frac = (val / denom).clamp(0.0, 1.0);
        ctx.set_fill_style_str(&col.css_rgb());
        ctx.fill_rect(34.0, y + 6.0, (left_w - 20.0) * frac, 12.0);
    }

    // Displacement & energy trace panel
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.55));
    ctx.fill_rect(right_x, top, right_w, h);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(right_x, top, right_w, h);

    let mid_y = top + h * 0.55;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.begin_path();
    ctx.move_to(right_x, mid_y);
    ctx.line_to(right_x + right_w, mid_y);
    ctx.stroke();

    draw_trace(
        ctx,
        TraceArea {
            x0: right_x + 6.0,
            w: right_w - 12.0,
            base_y: mid_y,
            amp: 38.0,
        },
        &sim.hist_x1,
        sim.hist_head,
        pal.accent,
    );
    draw_trace(
        ctx,
        TraceArea {
            x0: right_x + 6.0,
            w: right_w - 12.0,
            base_y: mid_y,
            amp: 38.0,
        },
        &sim.hist_x2,
        sim.hist_head,
        pal.blue,
    );
    draw_trace(
        ctx,
        TraceArea {
            x0: right_x + 6.0,
            w: right_w - 12.0,
            base_y: top + h - 18.0,
            amp: 24.0,
        },
        &sim.hist_e,
        sim.hist_head,
        if ok { pal.green } else { pal.coral },
    );

    ctx.begin_path();
    let _ = ctx.arc(right_x + right_w - 14.0, top + 16.0, 4.0, 0.0, TAU);
    ctx.set_fill_style_str(&if ok { pal.green } else { pal.coral }.css_rgb());
    ctx.fill();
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
        let px = area.x0 + (i as f64 / ((HISTORY_LEN - 1) as f64)) * area.w;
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

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &SimPack01Controller) {
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 24.0, 28.0);

    ctx.set_text_align("right");
    let inv = ctrl.invariant_text();
    let ok = inv.starts_with("OK:");
    ctx.set_fill_style_str(&if ok { pal.green } else { pal.coral }.css_rgb());
    let tag = if ok {
        if ctrl.is_playing() {
            "CONSERVED"
        } else {
            "PAUSED"
        }
    } else {
        "FALSIFIED"
    };
    let _ = ctx.fill_text(
        &format!("{} | {}", ctrl.scenario_label(), tag),
        ARENA_W - 24.0,
        28.0,
    );
}
