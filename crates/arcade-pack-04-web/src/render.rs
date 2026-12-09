//! HiDPI Canvas2D renderer (`wasm32` only) for Pinball Bumper Physics (`arcade-pack-04-web`).

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, fmt_fixed2, GameStatus, Palette, Rgb, ARENA_H, ARENA_W};
use crate::heat_runner::{heat_color, HeatGame, CELL_PX, GRID_H, GRID_LEFT, GRID_TOP, GRID_W};
use crate::pinball::{
    flipper_tip, PinballGame, BALL_R, BUMPER_POS, ENERGY_HIST_LEN, FLIPPER_R, LANE_X, LEFT_PIVOT,
    PLUNGER_X, PLUNGER_Y, RIGHT_PIVOT, TABLE_BOTTOM, TABLE_LEFT, TABLE_RIGHT, TABLE_TOP,
    TARGET_POS, TARGET_R, WALL_SEGS,
};
use crate::sim::{ArcadePack04Controller, GameKind};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &ArcadePack04Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.game {
            GameKind::Pinball(g) => {
                draw_pinball_table(ctx, &self.pal, g);
                draw_pinball_scope(ctx, &self.pal, g);
            }
            GameKind::Heat(g) => draw_heat_field(ctx, &self.pal, g),
        }
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn draw_pinball_table(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PinballGame) {
    let ok = g.invariant_ok();
    let tw = TABLE_RIGHT - TABLE_LEFT;
    let th = TABLE_BOTTOM - TABLE_TOP;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.86));
    ctx.fill_rect(TABLE_LEFT, TABLE_TOP, tw, th);
    ctx.set_stroke_style_str(&if ok { pal.border_subtle } else { pal.coral }.css_rgb());
    ctx.set_line_width(1.5);
    ctx.stroke_rect(TABLE_LEFT, TABLE_TOP, tw, th);

    draw_walls_and_plunger(ctx, pal, g);
    draw_bumpers_and_targets(ctx, pal, g, ok);
    draw_flippers(ctx, pal, g);
    draw_ball_and_trail(ctx, pal, g, ok);
}

fn draw_walls_and_plunger(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PinballGame) {
    ctx.set_stroke_style_str(&pal.blue.css_rgba(0.8));
    ctx.set_line_width(3.0);
    for &(a, b) in &WALL_SEGS {
        ctx.begin_path();
        ctx.move_to(a.0, a.1);
        ctx.line_to(b.0, b.1);
        ctx.stroke();
    }
    let spring_top = PLUNGER_Y + 8.0 + g.plunger_charge * 14.0;
    ctx.set_stroke_style_str(&pal.accent.css_rgb());
    ctx.set_line_width(4.0);
    ctx.begin_path();
    ctx.move_to(PLUNGER_X, spring_top);
    ctx.line_to(PLUNGER_X, 336.0);
    ctx.stroke();
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.fill_rect(LANE_X + 5.0, spring_top - 4.0, 20.0, 6.0);
}

fn draw_bumpers_and_targets(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    g: &PinballGame,
    ok: bool,
) {
    let base_col = if ok { pal.accent } else { pal.coral };
    for (i, &(cx, cy)) in BUMPER_POS.iter().enumerate() {
        let flash = g.bumper_flash[i];
        let col = if flash > 0.1 { pal.green } else { base_col };
        ctx.begin_path();
        let rad = (g.params.bumper_radius + flash * 3.0).max(1.0);
        let _ = ctx.arc(cx, cy, rad, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgba(0.22 + flash * 0.45));
        ctx.fill();
        ctx.set_stroke_style_str(&col.css_rgb());
        ctx.set_line_width(2.2);
        ctx.stroke();
    }
    for (i, &(cx, cy)) in TARGET_POS.iter().enumerate() {
        let flash = g.target_flash[i];
        let col = if flash > 0.1 { pal.accent } else { pal.blue };
        ctx.begin_path();
        let _ = ctx.arc(cx, cy, TARGET_R, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgba(0.25 + flash * 0.5));
        ctx.fill();
        ctx.set_stroke_style_str(&col.css_rgb());
        ctx.set_line_width(1.6);
        ctx.stroke();
    }
}

fn draw_flippers(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PinballGame) {
    let l_tip = flipper_tip(true, g.left_lift);
    let r_tip = flipper_tip(false, g.right_lift);
    ctx.set_line_width(FLIPPER_R * 2.0);
    for (piv, tip, lift) in [
        (LEFT_PIVOT, l_tip, g.left_lift),
        (RIGHT_PIVOT, r_tip, g.right_lift),
    ] {
        let col = if lift > 0.25 { pal.accent } else { pal.green };
        ctx.set_stroke_style_str(&col.css_rgb());
        ctx.begin_path();
        ctx.move_to(piv.0, piv.1);
        ctx.line_to(tip.0, tip.1);
        ctx.stroke();
    }
}

fn draw_ball_and_trail(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PinballGame, ok: bool) {
    let n = g.trail.len().max(1);
    for (i, &(tx, ty)) in g.trail.iter().enumerate() {
        let alpha = 0.08 + 0.35 * ((i + 1) as f64 / n as f64);
        ctx.begin_path();
        let _ = ctx.arc(tx, ty, BALL_R * 0.55, 0.0, TAU);
        ctx.set_fill_style_str(&pal.blue.css_rgba(alpha));
        ctx.fill();
    }
    let col = if ok { pal.text_primary } else { pal.coral };
    ctx.begin_path();
    let _ = ctx.arc(g.bx, g.by, BALL_R + 3.0, 0.0, TAU);
    ctx.set_fill_style_str(&col.css_rgba(0.22));
    ctx.fill();
    ctx.begin_path();
    let _ = ctx.arc(g.bx, g.by, BALL_R, 0.0, TAU);
    ctx.set_fill_style_str(&col.css_rgb());
    ctx.fill();
}

/// Top-left pixel of grid cell `(x, y)`.
fn cell_origin(x: usize, y: usize) -> (f64, f64) {
    (
        GRID_LEFT + x as f64 * CELL_PX,
        GRID_TOP + y as f64 * CELL_PX,
    )
}

fn draw_heat_cells(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &HeatGame) {
    for y in 0..GRID_H {
        for x in 0..GRID_W {
            let t = g.field.at(x, y);
            let (px, py) = cell_origin(x, y);
            ctx.set_fill_style_str(&heat_color(pal, t).css_rgb());
            ctx.fill_rect(px, py, CELL_PX - 1.0, CELL_PX - 1.0);
            if t > g.params.burn {
                ctx.set_stroke_style_str(&pal.coral.css_rgb());
                ctx.set_line_width(1.5);
                ctx.stroke_rect(px + 1.0, py + 1.0, CELL_PX - 3.0, CELL_PX - 3.0);
            }
        }
    }
}

fn draw_heat_sources(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &HeatGame) {
    for s in &g.sources {
        let (px, py) = cell_origin(s.x, s.y);
        let on = s.on <= g.tick;
        ctx.begin_path();
        let _ = ctx.arc(px + CELL_PX / 2.0, py + CELL_PX / 2.0, 5.0, 0.0, TAU);
        ctx.set_stroke_style_str(&pal.accent.css_rgba(if on { 1.0 } else { 0.35 }));
        ctx.set_line_width(2.0);
        ctx.stroke();
    }
}

fn draw_coolant_and_runners(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &HeatGame) {
    ctx.set_fill_style_str(&pal.green.css_rgb());
    for &(x, y) in &g.coolant {
        let (px, py) = cell_origin(x, y);
        ctx.fill_rect(px + 11.0, py + 11.0, 11.0, 11.0);
    }
    for (r, col) in g.runners.iter().zip([pal.text_primary, pal.green]) {
        let (px, py) = cell_origin(r.x, r.y);
        ctx.set_stroke_style_str(&col.css_rgb());
        ctx.set_line_width(3.0);
        ctx.stroke_rect(px + 4.0, py + 4.0, CELL_PX - 9.0, CELL_PX - 9.0);
    }
}

fn draw_heat_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &HeatGame) {
    let y = GRID_TOP + GRID_H as f64 * CELL_PX + 14.0;
    for (i, r) in g.runners.iter().enumerate() {
        let x = GRID_LEFT + i as f64 * 290.0;
        let lbl = if i == 0 { "YOU" } else { "RIVAL" };
        draw_meter_row(
            ctx,
            pal,
            (x, y, 254.0),
            (lbl, &r.score.to_string(), r.integrity, pal.accent),
        );
    }
    if g.status == GameStatus::GameOver {
        ctx.set_font("700 13px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_text_align("right");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text(g.win_label(), GRID_LEFT + GRID_W as f64 * CELL_PX, 42.0);
    }
}

fn draw_heat_field(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &HeatGame) {
    draw_heat_cells(ctx, pal, g);
    draw_heat_sources(ctx, pal, g);
    draw_coolant_and_runners(ctx, pal, g);
    draw_heat_hud(ctx, pal, g);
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
    ctx.fill_rect(x, y + 6.0, w, 9.0);
    ctx.set_fill_style_str(&col.css_rgb());
    ctx.fill_rect(x, y + 6.0, w * frac.clamp(0.0, 1.0), 9.0);
}

fn draw_pinball_scope(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PinballGame) {
    let (sx, sy, sw, sh) = (414.0, 26.0, 206.0, 316.0);
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.75));
    ctx.fill_rect(sx, sy, sw, sh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(sx, sy, sw, sh);

    let ok = g.invariant_ok();
    let e_col = if ok { pal.green } else { pal.coral };
    draw_meter_row(
        ctx,
        pal,
        (sx + 12.0, sy + 32.0, sw - 24.0),
        (
            "Restitution e<=1",
            &fmt_fixed2(g.params.restitution),
            g.params.restitution / 1.5,
            e_col,
        ),
    );
    let spd_ratio = g.ball_speed() / g.params.max_ball_speed.max(1.0);
    draw_meter_row(
        ctx,
        pal,
        (sx + 12.0, sy + 76.0, sw - 24.0),
        (
            "Speed |v|/v_max",
            &fmt_fixed2(spd_ratio),
            spd_ratio,
            if spd_ratio <= 1.0 {
                pal.blue
            } else {
                pal.coral
            },
        ),
    );
    draw_meter_row(
        ctx,
        pal,
        (sx + 12.0, sy + 120.0, sw - 24.0),
        (
            "Bumpers Hit",
            &g.bumper_hits.to_string(),
            f64::from(g.bumper_hits % 20) / 20.0,
            pal.accent,
        ),
    );

    draw_energy_trace(ctx, pal, g, (sx + 12.0, sy + 166.0, sw - 24.0, 132.0), ok);
}

fn draw_energy_trace(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    g: &PinballGame,
    rect: (f64, f64, f64, f64),
    ok: bool,
) {
    let (gx, gy, gw, gh) = rect;
    ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
    ctx.fill_rect(gx, gy, gw, gh);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(gx, gy, gw, gh);
    let cap_y = gy + gh * 0.25;
    ctx.set_stroke_style_str(&pal.green.css_rgba(0.6));
    ctx.begin_path();
    ctx.move_to(gx + 4.0, cap_y);
    ctx.line_to(gx + gw - 4.0, cap_y);
    ctx.stroke();

    ctx.begin_path();
    let n = g.energy_hist.len().max(2);
    for (i, &ratio) in g.energy_hist.iter().enumerate() {
        let px = gx + 4.0 + (i as f64 / (n - 1) as f64) * (gw - 8.0);
        let py = gy + gh - 8.0 - (ratio / 1.35).clamp(0.0, 1.0) * (gh - 16.0);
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

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &ArcadePack04Controller) {
    ctx.set_font("700 11px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 50.0, 42.0);
    let tag = match (ctrl.game.status(), ctrl.ai_mode) {
        (GameStatus::GameOver, _) => "GAME OVER",
        (GameStatus::Playing, true) => "AI ATTRACT",
        (GameStatus::Playing, false) => "HUMAN",
    };
    ctx.set_text_align("right");
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(tag, 358.0, 42.0);
    let _ = ENERGY_HIST_LEN;
}
