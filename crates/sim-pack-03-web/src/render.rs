//! HiDPI Canvas2D renderer (`wasm32` only) for Brachistochrone Race, Mandelbrot & Julia Explorer & A* vs Dijkstra Maze Lab.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::astar_dijkstra::{
    AstarDijkstraSim, MazeCell, SearchTrace, GOAL_IDX, GRID_COLS as AD_COLS, GRID_ROWS as AD_ROWS,
    START_IDX,
};
use crate::brachistochrone::{
    descent_time, eval_track, BrachistochroneSim, HISTORY_LEN, PODIUM_HOLD_SECS,
};
use crate::common::{bounded_canvas_dims, fmt_fixed3, Palette, Rgb, ARENA_H, ARENA_W};
use crate::mandelbrot::{MandelbrotSim, GRID_H, GRID_W};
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
            SimKind::Mandelbrot(sim) => {
                draw_mandelbrot_stage(ctx, &self.pal, sim);
                draw_mandelbrot_scope(ctx, &self.pal, sim);
            }
            SimKind::AstarDijkstra(sim) => {
                draw_astar_stage(ctx, &self.pal, sim);
                draw_astar_scope(ctx, &self.pal, sim);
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

fn draw_meter_rows_at(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    origin: (f64, f64, f64, f64),
    rows: [(&str, f64, Rgb); 3],
) {
    let (x, top, w, dy) = origin;
    for (idx, (lbl, val, col)) in rows.into_iter().enumerate() {
        let y = top + 20.0 + (idx as f64) * dy;
        ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_text_align("left");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text(lbl, x + 10.0, y);
        ctx.set_text_align("right");
        ctx.set_fill_style_str(&col.css_rgb());
        let _ = ctx.fill_text(&fmt_fixed3(val), x + w - 10.0, y);
        ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
        ctx.fill_rect(x + 10.0, y + 6.0, w - 20.0, 9.0);
        ctx.set_fill_style_str(&col.css_rgb());
        ctx.fill_rect(x + 10.0, y + 6.0, (w - 20.0) * val.clamp(0.0, 1.0), 9.0);
    }
}

fn draw_meter_rows(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    top: f64,
    left_w: f64,
    rows: [(&str, f64, Rgb); 3],
) {
    draw_meter_rows_at(ctx, pal, (24.0, top + 4.0, left_w, 38.0), rows);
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

fn fractal_bucket_color(pal: &Palette, bucket: u8, ok: bool) -> (Rgb, f64) {
    if !ok {
        return (pal.coral, (0.20 + f64::from(bucket) * 0.05).min(0.95));
    }
    match bucket {
        1..=3 => (pal.blue, 0.22 + f64::from(bucket) * 0.14),
        4..=7 => (pal.green, 0.30 + f64::from(bucket - 3) * 0.14),
        8..=11 => (pal.accent, 0.40 + f64::from(bucket - 7) * 0.13),
        _ => (
            pal.coral,
            0.55 + f64::from(bucket.saturating_sub(11)) * 0.10,
        ),
    }
}

fn draw_fractal_row(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &MandelbrotSim,
    gy: usize,
    geom: (f64, f64, f64, f64),
    ok: bool,
) {
    let (fx, fy, cw, ch) = geom;
    let row = &sim.field[gy * GRID_W..(gy + 1) * GRID_W];
    let mut gx = 0usize;
    while gx < GRID_W {
        let bucket = row[gx];
        let start = gx;
        while gx < GRID_W && row[gx] == bucket {
            gx += 1;
        }
        if bucket == 0 {
            continue;
        }
        let (col, alpha) = fractal_bucket_color(pal, bucket, ok);
        ctx.set_fill_style_str(&col.css_rgba(alpha));
        ctx.fill_rect(
            fx + (start as f64) * cw,
            fy + (gy as f64) * ch,
            ((gx - start) as f64) * cw + 0.4,
            ch + 0.4,
        );
    }
}

fn draw_mandelbrot_stage(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &MandelbrotSim) {
    let (fx, fy, fw, fh) = (24.0, 42.0, 352.0, 288.0);
    let ok = sim.invariant_ok();
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.9));
    ctx.fill_rect(fx, fy, fw, fh);

    let cw = fw / (GRID_W as f64);
    let ch = fh / (GRID_H as f64);
    for gy in 0..GRID_H {
        draw_fractal_row(ctx, pal, sim, gy, (fx, fy, cw, ch), ok);
    }

    ctx.set_stroke_style_str(&if ok { pal.border_subtle } else { pal.coral }.css_rgb());
    ctx.set_line_width(1.5);
    ctx.stroke_rect(fx, fy, fw, fh);

    // Draw probe complex point & crosshairs on fractal viewport
    let (mid_x, mid_y) = (fx + fw * 0.5, fy + fh * 0.5);
    ctx.set_stroke_style_str(&pal.text_muted.css_rgba(0.45));
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(mid_x - 10.0, mid_y);
    ctx.line_to(mid_x + 10.0, mid_y);
    ctx.move_to(mid_x, mid_y - 10.0);
    ctx.line_to(mid_x, mid_y + 10.0);
    ctx.stroke();

    let span_y = 2.6 / sim.anim_zoom.max(0.25);
    let span_x = span_y * (GRID_W as f64 / GRID_H as f64);
    let px = (mid_x + ((sim.probe_c.0 - sim.view_x) / span_x) * fw).clamp(fx + 6.0, fx + fw - 6.0);
    let py = (mid_y + ((sim.probe_c.1 - sim.view_y) / span_y) * fh).clamp(fy + 6.0, fy + fh - 6.0);
    ctx.begin_path();
    let _ = ctx.arc(px, py, 5.0, 0.0, TAU);
    ctx.set_fill_style_str(
        &if sim.probe_escaped {
            pal.accent
        } else {
            pal.green
        }
        .css_rgb(),
    );
    ctx.fill();
}

fn draw_z_plane_scope(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &MandelbrotSim,
    ok: bool,
) {
    let (sx, sy, sw, sh) = (390.0, 42.0, ARENA_W - 414.0, 152.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.7));
    ctx.fill_rect(sx, sy, sw, sh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(sx, sy, sw, sh);

    let (cx, cy) = (sx + sw * 0.5, sy + sh * 0.54);
    let unit = 25.0;
    // Reference |z| = 2.0 verified escape threshold ring
    ctx.begin_path();
    let _ = ctx.arc(cx, cy, 2.0 * unit, 0.0, TAU);
    ctx.set_stroke_style_str(&pal.green.css_rgba(0.55));
    ctx.set_line_width(1.3);
    ctx.stroke();

    // Active escape radius ring
    let r_vis = sim.params.escape_radius.clamp(0.2, 2.8) * unit;
    ctx.begin_path();
    let _ = ctx.arc(cx, cy, r_vis, 0.0, TAU);
    ctx.set_stroke_style_str(&if ok { pal.accent } else { pal.coral }.css_rgb());
    ctx.set_line_width(2.0);
    ctx.stroke();

    // Live complex iteration orbit
    ctx.begin_path();
    for (i, &(zr, zi)) in sim.probe_orbit.iter().enumerate().take(sim.probe_len) {
        let ox = (cx + zr * unit).clamp(sx + 4.0, sx + sw - 4.0);
        let oy = (cy + zi * unit).clamp(sy + 4.0, sy + sh - 4.0);
        if i == 0 {
            ctx.move_to(ox, oy);
        } else {
            ctx.line_to(ox, oy);
        }
    }
    ctx.set_stroke_style_str(&pal.blue.css_rgb());
    ctx.set_line_width(1.6);
    ctx.stroke();

    if sim.witness_escaped {
        ctx.begin_path();
        let _ = ctx.arc(cx - 2.0 * unit, cy, 4.5, 0.0, TAU);
        ctx.set_fill_style_str(&pal.coral.css_rgb());
        ctx.fill();
    }
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text("COMPLEX z-PLANE |z|=2 BOUND", sx + 10.0, sy + 16.0);
}

fn draw_mandelbrot_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &MandelbrotSim) {
    let ok = sim.invariant_ok();
    draw_z_plane_scope(ctx, pal, sim, ok);

    let (sx, sy, sw, sh) = (390.0, 204.0, ARENA_W - 414.0, 126.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.6));
    ctx.fill_rect(sx, sy, sw, sh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(sx, sy, sw, sh);

    let r_norm = (sim.params.escape_radius / 8.0).clamp(0.0, 1.0);
    let zoom_log = (sim.anim_zoom.max(1.0).log10() / 4.0).clamp(0.0, 1.0);
    let rows = [
        ("Escape R", r_norm, if ok { pal.green } else { pal.coral }),
        ("Escaped Frac", sim.escaped_frac, pal.blue),
        ("log10(Zoom)/4", zoom_log, pal.accent),
    ];
    draw_meter_rows_at(ctx, pal, (sx, sy, sw, 38.0), rows);
}

fn draw_maze_panel(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &AstarDijkstraSim,
    trace: &SearchTrace,
    geom: (f64, f64, f64, f64),
    accent: Rgb,
    title: &str,
) {
    let (mx, my, mw, mh) = geom;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.85));
    ctx.fill_rect(mx, my, mw, mh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(mx, my, mw, mh);

    let cell = (mw / AD_COLS as f64).min((mh - 20.0) / AD_ROWS as f64);
    let ox = mx + (mw - cell * AD_COLS as f64) * 0.5;
    let oy = my + 20.0;
    let shown = (sim.anim_step.floor() as usize).min(trace.visited.len());
    for (idx, &kind) in sim.grid.iter().enumerate() {
        let r = idx / AD_COLS;
        let c = idx % AD_COLS;
        let x = ox + (c as f64) * cell + 0.8;
        let y = oy + (r as f64) * cell + 0.8;
        let sz = cell - 1.6;
        let fill = match kind {
            MazeCell::Wall => pal.border_subtle.css_rgb(),
            MazeCell::Mud => pal.coral.css_rgba(0.28),
            MazeCell::Open => pal.bg_surface.css_rgb(),
        };
        ctx.set_fill_style_str(&fill);
        ctx.fill_rect(x, y, sz, sz);
    }
    for (order, &idx) in trace.visited.iter().take(shown).enumerate() {
        let r = idx / AD_COLS;
        let c = idx % AD_COLS;
        let alpha = if order + 1 == shown { 0.85 } else { 0.34 };
        ctx.set_fill_style_str(&accent.css_rgba(alpha));
        ctx.fill_rect(
            ox + (c as f64) * cell + 2.0,
            oy + (r as f64) * cell + 2.0,
            cell - 4.0,
            cell - 4.0,
        );
    }
    if shown >= trace.visited.len() && !trace.path.is_empty() {
        ctx.begin_path();
        for (i, &idx) in trace.path.iter().enumerate() {
            let px = ox + ((idx % AD_COLS) as f64 + 0.5) * cell;
            let py = oy + ((idx / AD_COLS) as f64 + 0.5) * cell;
            if i == 0 {
                ctx.move_to(px, py);
            } else {
                ctx.line_to(px, py);
            }
        }
        ctx.set_stroke_style_str(&accent.css_rgb());
        ctx.set_line_width(2.6);
        ctx.stroke();
    }
    for (idx, col) in [(START_IDX, pal.blue), (GOAL_IDX, pal.green)] {
        let px = ox + ((idx % AD_COLS) as f64 + 0.5) * cell;
        let py = oy + ((idx / AD_COLS) as f64 + 0.5) * cell;
        ctx.begin_path();
        let _ = ctx.arc(px, py, cell * 0.28, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgb());
        ctx.fill();
    }
    ctx.set_font("700 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&accent.css_rgb());
    let _ = ctx.fill_text(title, mx + 8.0, my + 14.0);
}

fn draw_astar_stage(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &AstarDijkstraSim) {
    let ok = sim.invariant_ok();
    let a_col = if ok { pal.green } else { pal.coral };
    draw_maze_panel(
        ctx,
        pal,
        sim,
        &sim.astar,
        (20.0, 42.0, 292.0, 214.0),
        a_col,
        &format!(
            "A* (w={}) | cost={} | exp={}",
            fmt_fixed3(sim.params.w),
            fmt_fixed3(sim.astar.total_cost),
            sim.astar.expanded
        ),
    );
    draw_maze_panel(
        ctx,
        pal,
        sim,
        &sim.dijkstra,
        (328.0, 42.0, 292.0, 214.0),
        pal.blue,
        &format!(
            "DIJKSTRA (w=0) | cost={} | exp={}",
            fmt_fixed3(sim.dijkstra.total_cost),
            sim.dijkstra.expanded
        ),
    );
}

fn draw_astar_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &AstarDijkstraSim) {
    let ok = sim.invariant_ok();
    let (sx, sy, sw, sh) = (20.0, 266.0, ARENA_W - 40.0, 76.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.65));
    ctx.fill_rect(sx, sy, sw, sh);
    ctx.set_stroke_style_str(&if ok { pal.border_subtle } else { pal.coral }.css_rgb());
    ctx.stroke_rect(sx, sy, sw, sh);

    let opt_ratio = if sim.dijkstra.total_cost.is_finite()
        && sim.astar.total_cost.is_finite()
        && sim.astar.total_cost > 0.0
    {
        (sim.dijkstra.total_cost / sim.astar.total_cost).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let saved = if sim.dijkstra.expanded > 0 {
        1.0 - (sim.astar.expanded as f64 / sim.dijkstra.expanded as f64).clamp(0.0, 1.0)
    } else {
        0.0
    };
    let w_bar = (sim.params.w / 3.0).clamp(0.0, 1.0);
    let col_w = (sw - 32.0) / 3.0;
    for (i, (lbl, val, col)) in [
        (
            "Optimal Ratio c*/c_A*",
            opt_ratio,
            if ok { pal.green } else { pal.coral },
        ),
        ("Expansions Saved", saved, pal.blue),
        (
            "Heuristic w (<=1)",
            w_bar,
            if sim.params.w <= 1.0 {
                pal.accent
            } else {
                pal.coral
            },
        ),
    ]
    .into_iter()
    .enumerate()
    {
        let bx = sx + 12.0 + (i as f64) * (col_w + 4.0);
        ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_text_align("left");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text(lbl, bx, sy + 22.0);
        ctx.set_fill_style_str(&col.css_rgb());
        let _ = ctx.fill_text(&fmt_fixed3(val), bx, sy + 40.0);
        ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
        ctx.fill_rect(bx, sy + 48.0, col_w - 14.0, 10.0);
        ctx.set_fill_style_str(&col.css_rgb());
        ctx.fill_rect(bx, sy + 48.0, (col_w - 14.0) * val.clamp(0.0, 1.0), 10.0);
    }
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
        SimKind::Mandelbrot(s) => format!(
            "STEPS {} | R={} | {status}",
            ctrl.steps(),
            fmt_fixed3(s.params.escape_radius)
        ),
        SimKind::AstarDijkstra(s) => format!(
            "STEPS {} | w={} | {status}",
            ctrl.steps(),
            fmt_fixed3(s.params.w)
        ),
    };
    let _ = ctx.fill_text(&text, ARENA_W - 20.0, 26.0);
}
