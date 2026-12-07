//! HiDPI Canvas2D renderer (`wasm32` only) for Brachistochrone Race.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::brachistochrone::{
    descent_time, eval_track, BrachistochroneSim, HISTORY_LEN, PODIUM_HOLD_SECS,
};
use crate::common::{bounded_canvas_dims, fmt_fixed3, Palette, Rgb, ARENA_H, ARENA_W};
use crate::sim::{SimKind, SimPack03Controller};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &SimPack03Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::Brachistochrone(sim) => {
                draw_race_stage(ctx, &self.pal, sim);
                draw_scope_stage(ctx, &self.pal, sim);
            }
        }
        draw_hud(ctx, &self.pal, ctrl);
    }
}

struct TrackBox {
    ox: f64,
    oy: f64,
    sx: f64,
    sy: f64,
}

fn track_box(sim: &BrachistochroneSim) -> TrackBox {
    let (px, py, pw, ph) = (24.0, 42.0, ARENA_W - 48.0, 152.0);
    let mut max_y = (sim.geom.radius * 2.0).max(sim.params.drop_y).max(0.5);
    for i in 0..=24 {
        let s = (i as f64) / 24.0;
        let (_, y, _, _) = eval_track(0, s, &sim.params, sim.geom);
        if y.is_finite() {
            max_y = max_y.max(y);
        }
    }
    let span = sim.params.span_x.max(0.5);
    TrackBox {
        ox: px + 44.0,
        oy: py + 18.0,
        sx: (pw - 130.0) / span,
        sy: (ph - 36.0) / max_y,
    }
}

fn draw_track_curve(
    ctx: &CanvasRenderingContext2d,
    sim: &BrachistochroneSim,
    tb: &TrackBox,
    track: usize,
    col: Rgb,
    width: f64,
) {
    ctx.begin_path();
    let steps = 48usize;
    for i in 0..=steps {
        let s = (i as f64) / (steps as f64);
        let (x, y, _, _) = eval_track(track, s, &sim.params, sim.geom);
        let cx = tb.ox + x * tb.sx;
        let cy = (tb.oy + y * tb.sy).clamp(46.0, 190.0);
        if i == 0 {
            ctx.move_to(cx, cy);
        } else {
            ctx.line_to(cx, cy);
        }
    }
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(width);
    ctx.stroke();
}

fn draw_bead(
    ctx: &CanvasRenderingContext2d,
    sim: &BrachistochroneSim,
    tb: &TrackBox,
    track: usize,
    col: Rgb,
) {
    let bead = sim.beads[track];
    let (x, y, _, _) = eval_track(track, bead.s, &sim.params, sim.geom);
    let cx = tb.ox + x * tb.sx;
    let cy = (tb.oy + y * tb.sy).clamp(46.0, 190.0);
    ctx.begin_path();
    let _ = ctx.arc(cx, cy, 10.5, 0.0, TAU);
    ctx.set_fill_style_str(&col.css_rgba(0.24));
    ctx.fill();
    ctx.begin_path();
    let _ = ctx.arc(cx, cy, 6.2, 0.0, TAU);
    ctx.set_fill_style_str(&col.css_rgb());
    ctx.fill();
}

fn draw_race_stage(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &BrachistochroneSim) {
    let (px, py, pw, ph) = (24.0, 42.0, ARENA_W - 48.0, 152.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.8));
    ctx.fill_rect(px, py, pw, ph);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(px, py, pw, ph);

    let tb = track_box(sim);
    let fin_x = tb.ox + sim.params.span_x * tb.sx;
    let fin_y = tb.oy + sim.params.drop_y * tb.sy;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(tb.ox, fin_y);
    ctx.line_to(fin_x, fin_y);
    ctx.stroke();

    let ok = sim.invariant_ok();
    let cyc_col = if ok { pal.accent } else { pal.coral };
    draw_track_curve(ctx, sim, &tb, 2, pal.text_muted, 1.8);
    draw_track_curve(ctx, sim, &tb, 1, pal.blue, 2.2);
    draw_track_curve(ctx, sim, &tb, 0, cyc_col, 2.8);

    draw_bead(ctx, sim, &tb, 2, pal.text_primary);
    draw_bead(ctx, sim, &tb, 1, pal.blue);
    draw_bead(ctx, sim, &tb, 0, if ok { pal.green } else { pal.coral });

    // Start & finish beacons
    for (bx, by, col) in [
        (tb.ox, tb.oy, pal.text_primary),
        (fin_x, fin_y, if ok { pal.green } else { pal.coral }),
    ] {
        ctx.begin_path();
        let _ = ctx.arc(bx, by, 3.6, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgb());
        ctx.fill();
    }

    // Legend & times on right side of track box
    let lx = fin_x + 12.0;
    let tc = descent_time(0, &sim.params, sim.geom);
    let tp = descent_time(1, &sim.params, sim.geom);
    let tl = descent_time(2, &sim.params, sim.geom);
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    for (idx, (name, time_s, col)) in [
        ("CYC", tc, cyc_col),
        ("PAR", tp, pal.blue),
        ("LIN", tl, pal.text_muted),
    ]
    .into_iter()
    .enumerate()
    {
        let ty = py + 24.0 + (idx as f64) * 20.0;
        ctx.set_fill_style_str(&col.css_rgb());
        let _ = ctx.fill_text(&format!("{name} {}s", fmt_fixed3(time_s)), lx, ty);
    }
    let lap_pct = (sim.podium_timer / PODIUM_HOLD_SECS).clamp(0.0, 1.0);
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(&format!("RACE #{}", sim.race_num), lx, py + 96.0);
    if lap_pct > 0.0 {
        ctx.set_fill_style_str(&pal.green.css_rgb());
        ctx.fill_rect(lx, py + 106.0, 60.0 * (1.0 - lap_pct), 6.0);
    }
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

fn draw_scope_stage(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &BrachistochroneSim) {
    let (top, h, left_w) = (206.0, 134.0, 224.0);
    let right_x = 24.0 + left_w + 14.0;
    let right_w = ARENA_W - right_x - 24.0;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.55));
    ctx.fill_rect(24.0, top, left_w, h);
    ctx.fill_rect(right_x, top, right_w, h);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(24.0, top, left_w, h);
    ctx.stroke_rect(right_x, top, right_w, h);

    let ok = sim.invariant_ok();
    let tc = descent_time(0, &sim.params, sim.geom);
    let tl = descent_time(2, &sim.params, sim.geom).max(1e-6);
    let t_ratio = if tc.is_finite() { tc / tl } else { 1.0 };
    let e0 = sim.e0().max(1e-6);
    let drift_norm = (sim.max_energy_drift() / e0).clamp(0.0, 1.0);
    let rows = [
        (
            "T_cyc / T_line",
            t_ratio,
            if ok { pal.green } else { pal.coral },
        ),
        (
            "Drift |E-E0|/E0",
            drift_norm,
            if drift_norm < 0.01 {
                pal.blue
            } else {
                pal.coral
            },
        ),
        (
            "Curvature k",
            sim.params.curvature,
            if ok { pal.accent } else { pal.coral },
        ),
    ];
    draw_meter_rows(ctx, pal, top, left_w, rows);

    let mid_y = top + h * 0.55;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.begin_path();
    ctx.move_to(right_x + 6.0, mid_y);
    ctx.line_to(right_x + right_w - 6.0, mid_y);
    ctx.stroke();

    ctx.begin_path();
    for i in 0..HISTORY_LEN {
        let idx = (sim.hist_head + i) % HISTORY_LEN;
        let px = right_x + 8.0 + (i as f64 / (HISTORY_LEN - 1) as f64) * (right_w - 16.0);
        let py = mid_y - (f64::from(sim.hist_e[idx]) - 1.0) * 52.0;
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(&if ok { pal.accent } else { pal.coral }.css_rgb());
    ctx.set_line_width(2.0);
    ctx.stroke();
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &SimPack03Controller) {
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
    let text = match &ctrl.sim {
        SimKind::Brachistochrone(s) => format!(
            "STEPS {} | T_cyc={}s | {status}",
            ctrl.steps(),
            fmt_fixed3(descent_time(0, &s.params, s.geom))
        ),
    };
    let _ = ctx.fill_text(&text, ARENA_W - 20.0, 26.0);
}
