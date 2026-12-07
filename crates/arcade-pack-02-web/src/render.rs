//! HiDPI Canvas2D renderer (`wasm32` only) for Centipede Arcade.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::centipede::{CentipedeGame, GRID_COLS, GRID_ROWS, PLAYER_MIN_ROW};
use crate::common::{bounded_canvas_dims, GameStatus, Palette, Rgb, ARENA_H, ARENA_W};
use crate::sim::{ArcadePack02Controller, GameKind};

const CELL_W: f64 = 24.0;
const CELL_H: f64 = 19.0;
const OX: f64 = (ARENA_W - (GRID_COLS as f64) * CELL_W) * 0.5;
const OY: f64 = 38.0;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &ArcadePack02Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.game {
            GameKind::Centipede(g) => draw_centipede(ctx, &self.pal, g),
        }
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

fn draw_board_and_mushrooms(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &CentipedeGame) {
    let bw = (GRID_COLS as f64) * CELL_W;
    let bh = (GRID_ROWS as f64) * CELL_H;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.72));
    ctx.fill_rect(OX, OY, bw, bh);
    let zone_y = OY + (PLAYER_MIN_ROW as f64) * CELL_H;
    ctx.set_fill_style_str(&pal.blue.css_rgba(0.06));
    ctx.fill_rect(OX, zone_y, bw, bh - (PLAYER_MIN_ROW as f64) * CELL_H);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.stroke_rect(OX, OY, bw, bh);

    for m in &g.mushrooms {
        let cx = OX + (f64::from(m.x) + 0.5) * CELL_W;
        let cy = OY + (f64::from(m.y) + 0.5) * CELL_H;
        let r = 4.0 + f64::from(m.hp) * 1.1;
        let col = if m.hp >= 3 { pal.accent } else { pal.blue };
        ctx.begin_path();
        let _ = ctx.arc(cx, cy, r, core::f64::consts::PI, TAU);
        ctx.close_path();
        ctx.set_fill_style_str(&col.css_rgba(0.35));
        ctx.fill();
        stroke_glow(ctx, col, 1.3);
        ctx.set_fill_style_str(&pal.text_muted.css_rgb());
        ctx.fill_rect(cx - 2.5, cy, 5.0, 5.0);
    }
}

fn draw_segment_link(
    ctx: &CanvasRenderingContext2d,
    col: Rgb,
    a: crate::centipede::Segment,
    b: crate::centipede::Segment,
) {
    let sx = OX + (f64::from(a.x) + 0.5) * CELL_W;
    let sy = OY + (f64::from(a.y) + 0.5) * CELL_H;
    let nx = OX + (f64::from(b.x) + 0.5) * CELL_W;
    let ny = OY + (f64::from(b.y) + 0.5) * CELL_H;
    ctx.begin_path();
    ctx.move_to(sx, sy);
    ctx.line_to(nx, ny);
    stroke_glow(ctx, col, 2.2);
}

fn draw_segment_node(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    seg: crate::centipede::Segment,
    ok: bool,
) {
    let sx = OX + (f64::from(seg.x) + 0.5) * CELL_W;
    let sy = OY + (f64::from(seg.y) + 0.5) * CELL_H;
    let is_head = seg.prev.is_none();
    let col = if !ok {
        pal.coral
    } else if is_head {
        pal.accent
    } else {
        pal.green
    };
    let r = if is_head { 8.2 } else { 6.8 };
    ctx.begin_path();
    let _ = ctx.arc(sx, sy, r, 0.0, TAU);
    ctx.set_fill_style_str(&col.css_rgba(0.45));
    ctx.fill();
    stroke_glow(ctx, col, 1.6);
    if is_head {
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let dir = f64::from(seg.dir.signum());
        for ey in [-2.8, 2.8] {
            ctx.begin_path();
            let _ = ctx.arc(sx + dir * 3.0, sy + ey, 1.6, 0.0, TAU);
            ctx.fill();
        }
    }
}

fn draw_chain_links_and_segments(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &CentipedeGame) {
    let ok = g.invariant_ok();
    let link_col = if ok { pal.green } else { pal.coral };
    for &seg in &g.segments {
        if let Some(n) = seg.next.and_then(|idx| g.segments.get(idx)) {
            draw_segment_link(ctx, link_col, seg, *n);
        }
    }
    for &seg in &g.segments {
        draw_segment_node(ctx, pal, seg, ok);
    }
}

fn draw_spider_bolts_and_player(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &CentipedeGame) {
    if g.spider.active {
        let sx = OX + g.spider.x * CELL_W;
        let sy = OY + g.spider.y * CELL_H;
        ctx.begin_path();
        let _ = ctx.arc(sx, sy, 7.0, 0.0, TAU);
        ctx.set_fill_style_str(&pal.coral.css_rgba(0.35));
        ctx.fill();
        stroke_glow(ctx, pal.coral, 1.5);
    }
    for b in &g.bolts {
        let bx = OX + b.x * CELL_W;
        let by = OY + b.y * CELL_H;
        ctx.begin_path();
        ctx.move_to(bx, by - 7.0);
        ctx.line_to(bx, by + 5.0);
        stroke_glow(ctx, pal.accent, 2.0);
    }
    let px = OX + g.player_x * CELL_W;
    let py = OY + g.player_y * CELL_H;
    let pcol = if g.invariant_ok() {
        pal.blue
    } else {
        pal.coral
    };
    ctx.begin_path();
    ctx.move_to(px, py - 9.0);
    ctx.line_to(px - 8.5, py + 7.5);
    ctx.line_to(px + 8.5, py + 7.5);
    ctx.close_path();
    ctx.set_fill_style_str(&pcol.css_rgba(0.42));
    ctx.fill();
    stroke_glow(ctx, pcol, 1.8);
}

fn draw_centipede(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &CentipedeGame) {
    draw_board_and_mushrooms(ctx, pal, g);
    draw_chain_links_and_segments(ctx, pal, g);
    draw_spider_bolts_and_player(ctx, pal, g);
}

fn active_status_label(status: GameStatus, ai_mode: bool) -> &'static str {
    match status {
        GameStatus::Playing => {
            if ai_mode {
                "AI ATTRACT"
            } else {
                "HUMAN PLAY"
            }
        }
        GameStatus::GameOver => "GAME OVER",
        GameStatus::Victory => "CLEARED",
    }
}

fn hud_status_tag(ctrl: &ArcadePack02Controller) -> &'static str {
    if !ctrl.invariant_text().starts_with("OK:") {
        return "FALSIFIED";
    }
    if !ctrl.is_playing() {
        return "PAUSED";
    }
    active_status_label(ctrl.game.status(), ctrl.ai_mode)
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &ArcadePack02Controller) {
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 20.0, 26.0);

    ctx.set_text_align("right");
    let status_tag = hud_status_tag(ctrl);
    let status_col = if matches!(status_tag, "FALSIFIED" | "GAME OVER") {
        pal.coral
    } else {
        pal.green
    };
    ctx.set_fill_style_str(&status_col.css_rgb());
    let GameKind::Centipede(g) = &ctrl.game;
    let hud_stats = format!(
        "SCORE {} | CHAINS {} | {}",
        g.score,
        g.chain_count(),
        status_tag
    );
    let _ = ctx.fill_text(&hud_stats, ARENA_W - 20.0, 26.0);
}
