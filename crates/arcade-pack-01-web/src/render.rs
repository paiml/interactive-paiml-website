//! HiDPI Canvas2D renderer (`wasm32` only) for Frogger Crossing.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, GameStatus, Palette, Rgb, ARENA_H, ARENA_W};
use crate::frogger::{FroggerGame, LaneKind, COLS, COLS_F, GOAL_COLS};
use crate::sim::ArcadePack01Controller;

const CELL_W: f64 = 42.0;
const CELL_H: f64 = 28.0;
const OX: f64 = (ARENA_W - (COLS as f64) * CELL_W) * 0.5;
const OY: f64 = 36.0;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &ArcadePack01Controller) {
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

        draw_frogger(ctx, &self.pal, &ctrl.game);
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn stroke_glow(ctx: &CanvasRenderingContext2d, col: Rgb, width: f64) {
    ctx.set_stroke_style_str(&col.css_rgba(0.28));
    ctx.set_line_width(width * 2.6);
    ctx.stroke();
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(width);
    ctx.stroke();
}

fn draw_wrapped_rect(
    ctx: &CanvasRenderingContext2d,
    x_cell: f64,
    len_cell: f64,
    ry: f64,
    rh: f64,
    col: Rgb,
    fill_alpha: f64,
) {
    let board_w = COLS_F * CELL_W;
    for shift in [-board_w, 0.0, board_w] {
        let rx = OX + x_cell * CELL_W + shift;
        let rw = len_cell * CELL_W;
        let left = rx.max(OX);
        let right = (rx + rw).min(OX + board_w);
        if right - left <= 2.0 {
            continue;
        }
        ctx.set_fill_style_str(&col.css_rgba(fill_alpha));
        ctx.fill_rect(left, ry, right - left, rh);
        ctx.begin_path();
        ctx.rect(left, ry, right - left, rh);
        stroke_glow(ctx, col, 1.5);
    }
}

fn draw_frogger(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &FroggerGame) {
    let board_w = (COLS as f64) * CELL_W;
    for lane in &g.lanes {
        let ry = OY + (lane.row as f64) * CELL_H;
        match lane.kind {
            LaneKind::Goal | LaneKind::Bank => {
                ctx.set_fill_style_str(&pal.green.css_rgba(0.11));
                ctx.fill_rect(OX, ry, board_w, CELL_H);
            }
            LaneKind::River => {
                ctx.set_fill_style_str(&pal.blue.css_rgba(0.10));
                ctx.fill_rect(OX, ry, board_w, CELL_H);
            }
            LaneKind::Road => {
                ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.55));
                ctx.fill_rect(OX, ry, board_w, CELL_H);
                ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
                ctx.set_line_width(1.0);
                ctx.begin_path();
                ctx.move_to(OX, ry + CELL_H);
                ctx.line_to(OX + board_w, ry + CELL_H);
                ctx.stroke();
            }
        }
        for (idx, ob) in lane.items.iter().enumerate() {
            let col = match lane.kind {
                LaneKind::River => pal.accent,
                LaneKind::Road => {
                    if (lane.row + idx as i32) % 2 == 0 {
                        pal.coral
                    } else {
                        pal.blue
                    }
                }
                LaneKind::Goal | LaneKind::Bank => pal.green,
            };
            draw_wrapped_rect(ctx, ob.x, ob.len, ry + 4.0, CELL_H - 8.0, col, 0.24);
        }
    }

    for (idx, &col_idx) in GOAL_COLS.iter().enumerate() {
        let cx = OX + (col_idx as f64 + 0.5) * CELL_W;
        let cy = OY + 0.5 * CELL_H;
        let col = if g.goals_filled[idx] {
            pal.green
        } else {
            pal.blue
        };
        ctx.begin_path();
        let _ = ctx.arc(cx, cy, 10.0, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgba(if g.goals_filled[idx] { 0.45 } else { 0.14 }));
        ctx.fill();
        stroke_glow(ctx, col, 1.6);
    }

    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(OX, OY, board_w, (g.lanes.len() as f64) * CELL_H);

    // Draw frog
    let fx = OX + g.frog_x * CELL_W;
    let fy = OY + (f64::from(g.frog_y) + 0.5) * CELL_H;
    let frog_col = if g.invariant_ok() {
        pal.green
    } else {
        pal.coral
    };
    ctx.set_fill_style_str(&frog_col.css_rgba(0.35));
    ctx.begin_path();
    let _ = ctx.arc(fx, fy, 9.5, 0.0, TAU);
    ctx.fill();
    stroke_glow(ctx, frog_col, 2.0);
    // Eyes
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    for ex in [-4.0, 4.0] {
        ctx.begin_path();
        let _ = ctx.arc(fx + ex, fy - 4.0, 2.0, 0.0, TAU);
        ctx.fill();
    }
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &ArcadePack01Controller) {
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 20.0, 26.0);

    ctx.set_text_align("right");
    let status_tag = if !ctrl.invariant_text().starts_with("OK:") {
        "FALSIFIED"
    } else if !ctrl.is_playing() {
        "PAUSED"
    } else {
        match ctrl.game.status {
            GameStatus::Playing => {
                if ctrl.ai_mode {
                    "AI ATTRACT"
                } else {
                    "HUMAN PLAY"
                }
            }
            GameStatus::GameOver => "GAME OVER",
            GameStatus::Victory => "CLEARED",
        }
    };
    let status_col = if status_tag == "FALSIFIED" || status_tag == "GAME OVER" {
        pal.coral
    } else {
        pal.green
    };
    ctx.set_fill_style_str(&status_col.css_rgb());
    let _ = ctx.fill_text(
        &format!(
            "SCORE {} | LIVES {} | {}",
            ctrl.game.score, ctrl.game.lives_left, status_tag
        ),
        ARENA_W - 20.0,
        26.0,
    );
}
