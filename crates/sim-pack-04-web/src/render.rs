//! HiDPI Canvas2D renderer (`wasm32` only) for Spatial SEIR Grid (`sim-pack-04-web`).

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, fmt_fixed3, Palette, Rgb, ARENA_H, ARENA_W};
use crate::heat_equation::{HeatEquationSim, GRID_H as HEAT_H, GRID_W as HEAT_W};
use crate::raymarch_sdf::{RaymarchSdfSim, LIT_BASE, LIT_LEVELS, MISS, TUNNEL, VIEW_H, VIEW_W};
use crate::sim::{SimKind, SimPack04Controller};
use crate::spatial_seir::{Cell, SpatialSeirSim, GRID_H, GRID_W, POP_N};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &SimPack04Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.sim {
            SimKind::SpatialSeir(sim) => {
                draw_seir_grid(ctx, &self.pal, sim);
                draw_seir_scope(ctx, &self.pal, sim);
            }
            SimKind::HeatPlate(sim) => {
                draw_heat_grid(ctx, &self.pal, sim);
                draw_heat_scope(ctx, &self.pal, sim);
            }
            SimKind::RaymarchSdf(sim) => {
                draw_sdf_view(ctx, &self.pal, sim);
                draw_sdf_scope(ctx, &self.pal, sim);
            }
        }
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn cell_color(pal: &Palette, c: Cell, ok: bool) -> (Rgb, f64) {
    if !ok || !c.all_finite() || c.min_comp() < -1e-6 || (c.total() - POP_N).abs() > 1e-3 {
        return (pal.coral, 0.85);
    }
    if c.i >= c.e && c.i >= 0.05 {
        return (pal.coral, (0.25 + c.i * 1.4).clamp(0.25, 0.96));
    }
    if c.e >= 0.05 && c.e > c.r * 0.45 {
        return (pal.accent, (0.25 + c.e * 1.4).clamp(0.25, 0.94));
    }
    if c.r >= 0.15 {
        return (pal.green, (0.20 + c.r * 0.72).clamp(0.20, 0.90));
    }
    (pal.blue, (0.12 + c.s * 0.25).clamp(0.12, 0.40))
}

fn draw_seir_grid(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &SpatialSeirSim) {
    let (gx, gy, gw, gh) = (24.0, 44.0, 360.0, 290.0);
    let ok = sim.invariant_ok();
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.9));
    ctx.fill_rect(gx, gy, gw, gh);
    let cw = gw / (GRID_W as f64);
    let ch = gh / (GRID_H as f64);
    for y in 0..GRID_H {
        for x in 0..GRID_W {
            let cell = sim.grid[y * GRID_W + x];
            let (col, alpha) = cell_color(pal, cell, ok);
            ctx.set_fill_style_str(&col.css_rgba(alpha));
            ctx.fill_rect(
                gx + (x as f64) * cw + 0.5,
                gy + (y as f64) * ch + 0.5,
                cw - 1.0,
                ch - 1.0,
            );
        }
    }
    ctx.set_stroke_style_str(&if ok { pal.border_subtle } else { pal.coral }.css_rgb());
    ctx.set_line_width(1.5);
    ctx.stroke_rect(gx, gy, gw, gh);
}

fn draw_meter_row(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    rect: (f64, f64, f64),
    bar: (&str, &str, f64, Rgb),
) {
    let (x, y, w) = rect;
    let (lbl, val_str, frac, col) = bar;
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(lbl, x, y);
    ctx.set_text_align("right");
    ctx.set_fill_style_str(&col.css_rgb());
    let _ = ctx.fill_text(val_str, x + w, y);
    ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
    ctx.fill_rect(x, y + 6.0, w, 8.0);
    ctx.set_fill_style_str(&col.css_rgb());
    ctx.fill_rect(x, y + 6.0, w * frac.clamp(0.0, 1.0), 8.0);
}

fn draw_seir_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &SpatialSeirSim) {
    let (sx, sy, sw, sh) = (398.0, 44.0, 218.0, 290.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.75));
    ctx.fill_rect(sx, sy, sw, sh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(sx, sy, sw, sh);

    let m = sim.mean_compartments();
    let rows = [
        ("Susceptible S", m.s, pal.blue),
        ("Exposed E", m.e, pal.accent),
        ("Infectious I", m.i, pal.coral),
        ("Recovered R", m.r, pal.green),
    ];
    for (idx, (lbl, val, col)) in rows.into_iter().enumerate() {
        let ry = sy + 24.0 + (idx as f64) * 34.0;
        draw_meter_row(
            ctx,
            pal,
            (sx + 10.0, ry, sw - 20.0),
            (lbl, &fmt_fixed3(val), val, col),
        );
    }
    draw_history_curves(ctx, pal, sim, (sx + 10.0, sy + 166.0, sw - 20.0, 112.0));
}

fn stroke_history_series(
    ctx: &CanvasRenderingContext2d,
    sim: &SpatialSeirSim,
    rect: (f64, f64, f64, f64),
    col: Rgb,
    pick: usize,
) {
    let (gx, gy, gw, gh) = rect;
    let n = sim.history.len();
    ctx.begin_path();
    for (idx, sample) in sim.history.iter().enumerate() {
        let v = [sample.s, sample.e, sample.i, sample.r][pick];
        let px = gx + 4.0 + (idx as f64 / (n - 1) as f64) * (gw - 8.0);
        let py = gy + gh - 6.0 - v.clamp(0.0, 1.0) * (gh - 12.0);
        if idx == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(1.8);
    ctx.stroke();
}

fn draw_history_curves(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &SpatialSeirSim,
    rect: (f64, f64, f64, f64),
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
    ctx.fill_rect(gx, gy, gw, gh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(gx, gy, gw, gh);
    if sim.history.len() < 2 {
        return;
    }
    for (col, pick) in [
        (pal.blue, 0usize),
        (pal.accent, 1usize),
        (pal.coral, 2usize),
        (pal.green, 3usize),
    ] {
        stroke_history_series(ctx, sim, rect, col, pick);
    }
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &SimPack04Controller) {
    ctx.set_font("700 11px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 24.0, 30.0);
    let (all_ok, status) = match &ctrl.sim {
        SimKind::SpatialSeir(sim) => {
            let (max_err, _, ok) = sim.simplex_stats();
            let all_ok = ok && sim.invariant_ok();
            let st = if all_ok {
                format!("WAVE #{} | ERR {}", sim.wave_num, fmt_fixed2(max_err))
            } else {
                "CONTRACT FALSIFIED".into()
            };
            (all_ok, st)
        }
        SimKind::HeatPlate(sim) => {
            let all_ok = sim.invariant_ok();
            let st = if all_ok {
                format!("4r={} <= 1.000", fmt_fixed3(sim.params.fourier_4r()))
            } else {
                "CONTRACT FALSIFIED".into()
            };
            (all_ok, st)
        }
        SimKind::RaymarchSdf(sim) => sdf_status(sim),
    };
    ctx.set_text_align("right");
    ctx.set_fill_style_str(&if all_ok { pal.text_muted } else { pal.coral }.css_rgb());
    let _ = ctx.fill_text(&status, ARENA_W - 24.0, 30.0);
}

fn temp_color(pal: &Palette, t: f64, lo: f64, hi: f64, ok: bool) -> (Rgb, f64) {
    if !ok || !t.is_finite() || !(lo - 1e-4..=hi + 1e-4).contains(&t) {
        return (pal.coral, 0.90);
    }
    let u = ((t - lo) / (hi - lo).max(1.0)).clamp(0.0, 1.0);
    let stops = [
        (0.72, pal.coral, 0.35, 2.2),
        (0.38, pal.accent, 0.25, 1.8),
        (0.14, pal.green, 0.20, 1.4),
        (0.00, pal.blue, 0.16, 1.2),
    ];
    let (thr, col, base, gain) = stops.into_iter().find(|s| u >= s.0).unwrap_or(stops[3]);
    (col, base + (u - thr) * gain)
}

fn draw_heat_grid(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &HeatEquationSim) {
    let (gx, gy, gw, gh) = (24.0, 44.0, 360.0, 290.0);
    let ok = sim.invariant_ok();
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.9));
    ctx.fill_rect(gx, gy, gw, gh);
    let cw = gw / (HEAT_W as f64);
    let ch = gh / (HEAT_H as f64);
    for y in 0..HEAT_H {
        for x in 0..HEAT_W {
            let t = sim.temp[y * HEAT_W + x];
            let (col, alpha) = temp_color(pal, t, sim.params.t_min, sim.params.t_max, ok);
            ctx.set_fill_style_str(&col.css_rgba(alpha.clamp(0.14, 0.96)));
            ctx.fill_rect(
                gx + (x as f64) * cw + 0.4,
                gy + (y as f64) * ch + 0.4,
                cw - 0.8,
                ch - 0.8,
            );
        }
    }
    ctx.set_stroke_style_str(&if ok { pal.border_subtle } else { pal.coral }.css_rgb());
    ctx.set_line_width(1.5);
    ctx.stroke_rect(gx, gy, gw, gh);
}

fn draw_heat_chart(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &HeatEquationSim,
    rect: (f64, f64, f64, f64),
) {
    let (cx, cy, cw, ch) = rect;
    ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
    ctx.fill_rect(cx, cy, cw, ch);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(cx, cy, cw, ch);
    let n = sim.mean_hist.len();
    if n < 2 {
        return;
    }
    let span = (sim.params.t_max - sim.params.t_min).max(1.0);
    for (series, col) in [(&sim.max_hist, pal.coral), (&sim.mean_hist, pal.accent)] {
        ctx.begin_path();
        for (i, &val) in series.iter().enumerate() {
            let px = cx + 4.0 + (i as f64 / (n - 1) as f64) * (cw - 8.0);
            let u = ((val - sim.params.t_min) / span).clamp(0.0, 1.0);
            let py = cy + ch - 6.0 - u * (ch - 12.0);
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
}

fn draw_heat_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &HeatEquationSim) {
    let (sx, sy, sw, sh) = (396.0, 44.0, 220.0, 290.0);
    let ok = sim.invariant_ok();
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.86));
    ctx.fill_rect(sx, sy, sw, sh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(sx, sy, sw, sh);

    let (lo, hi, mean) = sim.stats();
    ctx.set_font("700 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text("MAX PRINCIPLE TELEMETRY", sx + 10.0, sy + 20.0);

    let rows: [(&str, String, Rgb); 4] = [
        (
            "4*a*dt/dx^2",
            fmt_fixed3(sim.params.fourier_4r()),
            if ok { pal.green } else { pal.coral },
        ),
        ("T_max", fmt_fixed2(hi), pal.coral),
        ("T_mean", fmt_fixed2(mean), pal.accent),
        ("T_min", fmt_fixed2(lo), pal.blue),
    ];
    for (i, (label, val, col)) in rows.iter().enumerate() {
        let ry = sy + 42.0 + (i as f64) * 24.0;
        ctx.set_fill_style_str(&pal.text_muted.css_rgb());
        let _ = ctx.fill_text(label, sx + 10.0, ry);
        ctx.set_text_align("right");
        ctx.set_fill_style_str(&col.css_rgb());
        let _ = ctx.fill_text(val, sx + sw - 10.0, ry);
        ctx.set_text_align("left");
    }
    draw_heat_chart(ctx, pal, sim, (sx + 10.0, sy + 146.0, sw - 20.0, 130.0));
}

fn sdf_status(sim: &RaymarchSdfSim) -> (bool, String) {
    if sim.invariant_ok() {
        let mult = fmt_fixed3(sim.params.step_mult);
        return (true, format!("STEP {mult} <= 1.000"));
    }
    (false, "CONTRACT FALSIFIED".into())
}

/// Colour and alpha of one raymarch pixel bucket (indices below `LIT_BASE` are the ground).
fn sdf_bucket_color(pal: &Palette, bucket: u8) -> (Rgb, f64) {
    const GROUND_ALPHA: [f64; 4] = [0.0, 0.46, 0.12, 0.24];
    if bucket == TUNNEL {
        return (pal.coral, 0.95);
    }
    match GROUND_ALPHA.get(usize::from(bucket)) {
        Some(&alpha) => (pal.blue, alpha),
        None => {
            let lit = f64::from(bucket - LIT_BASE) / f64::from(LIT_LEVELS - 1);
            (pal.accent, 0.12 + 0.86 * lit)
        }
    }
}

/// Add every horizontal run of `bucket` pixels to the current path.
fn path_sdf_runs(ctx: &CanvasRenderingContext2d, cells: &[u8], bucket: u8) {
    let (cw, ch) = (360.0 / VIEW_W as f64, 290.0 / VIEW_H as f64);
    for (y, row) in cells.chunks(VIEW_W).enumerate() {
        let mut x = 0;
        for run in row.chunk_by(|a, b| a == b) {
            if run[0] == bucket {
                let w = run.len() as f64 * cw;
                ctx.rect(24.0 + x as f64 * cw, 44.0 + y as f64 * ch, w, ch);
            }
            x += run.len();
        }
    }
}

fn draw_sdf_view(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &RaymarchSdfSim) {
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.9));
    ctx.fill_rect(24.0, 44.0, 360.0, 290.0);
    for bucket in MISS + 1..=TUNNEL {
        let (col, alpha) = sdf_bucket_color(pal, bucket);
        ctx.begin_path();
        path_sdf_runs(ctx, &sim.frame.buckets, bucket);
        ctx.set_fill_style_str(&col.css_rgba(alpha));
        ctx.fill();
    }
    let rim = if sim.invariant_ok() {
        pal.border_subtle
    } else {
        pal.coral
    };
    ctx.set_stroke_style_str(&rim.css_rgb());
    ctx.set_line_width(1.5);
    ctx.stroke_rect(24.0, 44.0, 360.0, 290.0);
}

/// Safe circles of the probe ray: each centre sits on the rim of the circle before it.
fn draw_sdf_probe(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    sim: &RaymarchSdfSim,
    rect: (f64, f64, f64, f64),
) {
    let (cx, cy, cw, ch) = rect;
    ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
    ctx.fill_rect(cx, cy, cw, ch);
    ctx.save();
    ctx.begin_path();
    ctx.rect(cx, cy, cw, ch);
    ctx.clip();
    let reach = sim.frame.trace.last().map_or(1.0, |p| p.0.max(1.0));
    let scale = (cw - 24.0) / reach;
    let mid = cy + ch * 0.5;
    ctx.set_line_width(1.2);
    ctx.set_stroke_style_str(&pal.blue.css_rgba(0.75));
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    for &(t, f) in &sim.frame.trace {
        let px = cx + 8.0 + t * scale;
        ctx.begin_path();
        let _ = ctx.arc(px, mid, f.max(0.0) * scale, 0.0, core::f64::consts::TAU);
        ctx.stroke();
        ctx.fill_rect(px - 1.5, mid - 1.5, 3.0, 3.0);
    }
    ctx.restore();
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(cx, cy, cw, ch);
}

fn draw_sdf_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, sim: &RaymarchSdfSim) {
    let (sx, sy, sw, sh) = (396.0, 44.0, 220.0, 290.0);
    let verdict = if sim.invariant_ok() {
        pal.green
    } else {
        pal.coral
    };
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.86));
    ctx.fill_rect(sx, sy, sw, sh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(sx, sy, sw, sh);
    ctx.set_font("700 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text("SPHERE TRACE TELEMETRY", sx + 10.0, sy + 20.0);
    let f = &sim.frame;
    let rows = [
        ("step multiplier", fmt_fixed3(sim.params.step_mult), verdict),
        ("max |df|/|dp|", fmt_fixed3(f.lipschitz), pal.accent),
        ("tunnelled rays", f.tunnelled.to_string(), verdict),
        ("mean steps/ray", fmt_fixed2(f.mean_steps), pal.blue),
    ];
    for (i, (label, val, col)) in rows.iter().enumerate() {
        let ry = sy + 42.0 + (i as f64) * 24.0;
        ctx.set_fill_style_str(&pal.text_muted.css_rgb());
        let _ = ctx.fill_text(label, sx + 10.0, ry);
        ctx.set_text_align("right");
        ctx.set_fill_style_str(&col.css_rgb());
        let _ = ctx.fill_text(val, sx + sw - 10.0, ry);
        ctx.set_text_align("left");
    }
    draw_sdf_probe(ctx, pal, sim, (sx + 10.0, sy + 146.0, sw - 20.0, 130.0));
}
