//! HiDPI Canvas2D phosphor-vector renderer (`wasm32` only) using `getComputedStyle` palette.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::asteroids::AsteroidsGame;
use crate::breakout::{
    BreakoutGame, BRICK_H, BRICK_W, PAD_H as BR_PAD_H, PAD_W as BR_PAD_W, PAD_Y as BR_PAD_Y,
};
use crate::common::{bounded_canvas_dims, GameStatus, Palette, Rgb, Trail, ARENA_H, ARENA_W};
use crate::lunar_lander::{LunarLanderGame, LANDER_R, WORLD_H, WORLD_W};
use crate::pong::{PongGame, BALL_R as PONG_BALL_R, PAD_H, PAD_MARGIN, PAD_W};
use crate::sim::{GameKind, GamesController};
use crate::snake::{SnakeGame, GRID_H, GRID_W};
use crate::space_invaders::{SpaceInvadersGame, ALIEN_H, ALIEN_W};
use crate::tetris::{TetrisGame, WELL_H, WELL_W};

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &GamesController) {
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

        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.55));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.game {
            GameKind::Pong(g) => draw_pong(ctx, &self.pal, g),
            GameKind::Breakout(g) => draw_breakout(ctx, &self.pal, g),
            GameKind::LunarLander(g) => draw_lander(ctx, &self.pal, g),
            GameKind::Asteroids(g) => draw_asteroids(ctx, &self.pal, g),
            GameKind::SpaceInvaders(g) => draw_invaders(ctx, &self.pal, g),
            GameKind::Snake(g) => draw_snake(ctx, &self.pal, g),
            GameKind::Tetris(g) => draw_tetris(ctx, &self.pal, g),
        }

        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn stroke_glow(ctx: &CanvasRenderingContext2d, col: Rgb, width: f64) {
    ctx.set_stroke_style_str(&col.css_rgba(0.28));
    ctx.set_line_width(width * 2.8);
    ctx.stroke();
    ctx.set_stroke_style_str(&col.css_rgb());
    ctx.set_line_width(width);
    ctx.stroke();
}

fn draw_trail<const N: usize>(ctx: &CanvasRenderingContext2d, trail: &Trail<N>, col: Rgb, r: f64) {
    let pts: Vec<(f64, f64)> = trail.iter().collect();
    let n = pts.len().max(1) as f64;
    for (i, &(x, y)) in pts.iter().enumerate() {
        let alpha = ((i + 1) as f64 / n) * 0.35;
        ctx.begin_path();
        let _ = ctx.arc(x, y, r * (0.4 + 0.5 * (i as f64 / n)), 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgba(alpha));
        ctx.fill();
    }
}

fn draw_poly(ctx: &CanvasRenderingContext2d, pts: &[(f64, f64)], close: bool) {
    if pts.is_empty() {
        return;
    }
    ctx.begin_path();
    ctx.move_to(pts[0].0, pts[0].1);
    for &(x, y) in &pts[1..] {
        ctx.line_to(x, y);
    }
    if close {
        ctx.close_path();
    }
}

fn draw_pong(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PongGame) {
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.5);
    for k in 0..12 {
        let y0 = 26.0 + (k as f64) * 26.0;
        ctx.begin_path();
        ctx.move_to(ARENA_W * 0.5, y0);
        ctx.line_to(ARENA_W * 0.5, y0 + 14.0);
        ctx.stroke();
    }
    ctx.begin_path();
    ctx.rect(PAD_MARGIN, g.pad_l_y - PAD_H * 0.5, PAD_W, PAD_H);
    stroke_glow(ctx, pal.accent, 2.0);
    ctx.begin_path();
    ctx.rect(
        ARENA_W - PAD_MARGIN - PAD_W,
        g.pad_r_y - PAD_H * 0.5,
        PAD_W,
        PAD_H,
    );
    stroke_glow(ctx, pal.blue, 2.0);

    draw_trail(ctx, &g.trail, pal.green, PONG_BALL_R * 0.85);
    ctx.begin_path();
    let _ = ctx.arc(g.ball_x, g.ball_y, PONG_BALL_R, 0.0, TAU);
    stroke_glow(ctx, pal.green, 2.2);
}

fn draw_breakout(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &BreakoutGame) {
    let row_cols = [pal.coral, pal.accent, pal.green, pal.blue, pal.text_primary];
    for b in &g.bricks {
        if !b.alive {
            continue;
        }
        let col = row_cols[b.row % row_cols.len()];
        ctx.set_fill_style_str(&col.css_rgba(0.18));
        ctx.fill_rect(b.x, b.y, BRICK_W, BRICK_H);
        ctx.begin_path();
        ctx.rect(b.x, b.y, BRICK_W, BRICK_H);
        stroke_glow(ctx, col, 1.5);
    }
    ctx.begin_path();
    ctx.rect(g.pad_x - BR_PAD_W * 0.5, BR_PAD_Y, BR_PAD_W, BR_PAD_H);
    stroke_glow(ctx, pal.accent, 2.0);

    draw_trail(ctx, &g.trail, pal.blue, 4.5);
    ctx.begin_path();
    let _ = ctx.arc(g.ball_x, g.ball_y, 6.0, 0.0, TAU);
    stroke_glow(ctx, pal.blue, 2.0);
}

fn draw_lander(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &LunarLanderGame) {
    let wx = |x: f64| x * (ARENA_W / WORLD_W);
    let wy = |y: f64| ARENA_H - y * (ARENA_H / WORLD_H);

    ctx.begin_path();
    for (i, &(tx, ty)) in g.terrain.iter().enumerate() {
        let (px, py) = (wx(tx), wy(ty));
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    stroke_glow(ctx, pal.text_muted, 1.8);

    // Highlight landing pad
    ctx.begin_path();
    ctx.move_to(wx(g.pad_min), wy(g.pad_y));
    ctx.line_to(wx(g.pad_max), wy(g.pad_y));
    stroke_glow(ctx, pal.green, 3.0);

    let trail_pts: Vec<(f64, f64)> = g.trail.iter().map(|(x, y)| (wx(x), wy(y))).collect();
    if trail_pts.len() >= 2 {
        draw_poly(ctx, &trail_pts, false);
        ctx.set_stroke_style_str(&pal.blue.css_rgba(0.4));
        ctx.set_line_width(1.5);
        ctx.stroke();
    }

    let (lx, ly) = (wx(g.x), wy(g.y));
    let (ca, sa) = (g.theta.cos(), g.theta.sin());
    let rot = |dx: f64, dy: f64| (lx + dx * ca - dy * sa, ly + dx * sa + dy * ca);
    let hull = [
        rot(0.0, -LANDER_R),
        rot(LANDER_R * 0.75, LANDER_R * 0.45),
        rot(-LANDER_R * 0.75, LANDER_R * 0.45),
    ];
    draw_poly(ctx, &hull, true);
    stroke_glow(ctx, pal.accent, 2.0);
    if g.throttle > 0.0 && g.fuel > 0.0 {
        let flame = [
            rot(-4.0, LANDER_R * 0.5),
            rot(0.0, LANDER_R * 1.45),
            rot(4.0, LANDER_R * 0.5),
        ];
        draw_poly(ctx, &flame, true);
        stroke_glow(ctx, pal.coral, 2.0);
    }
}

fn draw_asteroids(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &AsteroidsGame) {
    for a in &g.asteroids {
        let poly = a.world_poly();
        draw_poly(ctx, &poly, true);
        stroke_glow(ctx, pal.blue, 1.8);
    }
    for b in &g.bullets {
        ctx.begin_path();
        let _ = ctx.arc(b.x, b.y, 2.4, 0.0, TAU);
        ctx.set_fill_style_str(&pal.green.css_rgb());
        ctx.fill();
    }
    draw_trail(ctx, &g.trail, pal.accent, 2.2);
    let ship = g.ship_poly();
    let ship_col = if g.invuln > 0.0 && (g.steps / 6).is_multiple_of(2) {
        pal.text_muted
    } else {
        pal.accent
    };
    draw_poly(ctx, &ship, true);
    stroke_glow(ctx, ship_col, 2.0);
}

fn draw_invaders(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &SpaceInvadersGame) {
    let cols = [pal.coral, pal.accent, pal.accent, pal.green, pal.blue];
    for a in &g.aliens {
        if !a.alive {
            continue;
        }
        let col = cols[a.row % cols.len()];
        ctx.begin_path();
        ctx.rect(a.x - ALIEN_W * 0.5, a.y - ALIEN_H * 0.5, ALIEN_W, ALIEN_H);
        stroke_glow(ctx, col, 1.5);
    }
    for s in &g.shots {
        let col = if s.from_player { pal.green } else { pal.coral };
        ctx.begin_path();
        ctx.move_to(s.x, s.y - 5.0);
        ctx.line_to(s.x, s.y + 5.0);
        stroke_glow(ctx, col, 2.0);
    }
    draw_trail(ctx, &g.trail, pal.accent, 1.5);
    let py = ARENA_H - 30.0;
    let ship = [
        (g.player_x, py - 10.0),
        (g.player_x + 14.0, py + 7.0),
        (g.player_x - 14.0, py + 7.0),
    ];
    draw_poly(ctx, &ship, true);
    stroke_glow(ctx, pal.accent, 2.0);
}

fn draw_snake(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &SnakeGame) {
    let cell = 24.0;
    let ox = (ARENA_W - f64::from(GRID_W) * cell) * 0.5;
    let oy = (ARENA_H - f64::from(GRID_H) * cell) * 0.5 + 10.0;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(ox, oy, f64::from(GRID_W) * cell, f64::from(GRID_H) * cell);

    if let Some((fx, fy)) = g.food {
        let (cx, cy) = (ox + (fx as f64 + 0.5) * cell, oy + (fy as f64 + 0.5) * cell);
        ctx.begin_path();
        let _ = ctx.arc(cx, cy, cell * 0.34, 0.0, TAU);
        stroke_glow(ctx, pal.coral, 2.2);
    }
    for (i, &(gx, gy)) in g.body.iter().enumerate() {
        let col = if i == 0 { pal.accent } else { pal.green };
        ctx.set_fill_style_str(&col.css_rgba(0.24));
        ctx.fill_rect(
            ox + (gx as f64) * cell + 2.0,
            oy + (gy as f64) * cell + 2.0,
            cell - 4.0,
            cell - 4.0,
        );
        ctx.begin_path();
        ctx.rect(
            ox + (gx as f64) * cell + 2.0,
            oy + (gy as f64) * cell + 2.0,
            cell - 4.0,
            cell - 4.0,
        );
        stroke_glow(ctx, col, 1.6);
    }
}

fn draw_tetris(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &TetrisGame) {
    let cell = 14.8;
    let ox = (ARENA_W - (WELL_W as f64) * cell) * 0.5;
    let oy = 40.0;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.5);
    ctx.stroke_rect(ox, oy, (WELL_W as f64) * cell, (WELL_H as f64) * cell);

    let cols = [
        pal.blue, pal.accent, pal.coral, pal.green, pal.coral, pal.blue, pal.accent,
    ];
    for (y, row) in g.board.iter().enumerate() {
        for (x, c) in row.iter().enumerate() {
            if let Some(ci) = c {
                let col = cols[usize::from(*ci) % cols.len()];
                ctx.set_fill_style_str(&col.css_rgba(0.26));
                ctx.fill_rect(
                    ox + (x as f64) * cell + 1.0,
                    oy + (y as f64) * cell + 1.0,
                    cell - 2.0,
                    cell - 2.0,
                );
                ctx.begin_path();
                ctx.rect(
                    ox + (x as f64) * cell + 1.0,
                    oy + (y as f64) * cell + 1.0,
                    cell - 2.0,
                    cell - 2.0,
                );
                stroke_glow(ctx, col, 1.3);
            }
        }
    }
    if let (Some(p), Some(gy)) = (g.active, g.ghost_y()) {
        for (dx, dy) in p.kind.cells(p.rot) {
            let (gx, gcy) = (p.x + dx, gy + dy);
            ctx.set_stroke_style_str(&pal.text_muted.css_rgba(0.45));
            ctx.set_line_width(1.0);
            ctx.stroke_rect(
                ox + (gx as f64) * cell + 2.0,
                oy + (gcy as f64) * cell + 2.0,
                cell - 4.0,
                cell - 4.0,
            );
        }
        let col = cols[usize::from(p.kind.color_idx()) % cols.len()];
        for (cx, cy) in p.world_cells() {
            ctx.begin_path();
            ctx.rect(
                ox + (cx as f64) * cell + 1.0,
                oy + (cy as f64) * cell + 1.0,
                cell - 2.0,
                cell - 2.0,
            );
            stroke_glow(ctx, col, 1.8);
        }
    }
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &GamesController) {
    ctx.set_font("700 11px ui-monospace, monospace");
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    ctx.set_text_align("left");
    let mode = if ctrl.ai_mode { "AI ATTRACT" } else { "HUMAN" };
    let _ = ctx.fill_text(
        &format!("{} // {mode}", ctrl.game.preset().hud_title()),
        18.0,
        26.0,
    );
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    ctx.set_text_align("right");
    let _ = ctx.fill_text(&ctrl.game.metric_text(ctrl.ai_mode), ARENA_W - 18.0, 26.0);

    let banner = match (ctrl.is_playing(), ctrl.game.status()) {
        (false, _) => Some(("PAUSED", "Click Play or press P")),
        (_, GameStatus::Victory) => Some((
            "VICTORY",
            if ctrl.ai_mode {
                "Auto-resetting..."
            } else {
                "Press R or Space to replay"
            },
        )),
        (_, GameStatus::GameOver) => Some((
            "GAME OVER",
            if ctrl.ai_mode {
                "Auto-resetting..."
            } else {
                "Press R or Space to replay"
            },
        )),
        (true, GameStatus::Playing) => None,
    };
    if let Some((title, sub)) = banner {
        let bx = ARENA_W * 0.5 - 140.0;
        let by = ARENA_H * 0.5 - 38.0;
        ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.86));
        ctx.fill_rect(bx, by, 280.0, 76.0);
        ctx.begin_path();
        ctx.rect(bx, by, 280.0, 76.0);
        stroke_glow(ctx, pal.accent, 1.8);
        ctx.set_text_align("center");
        ctx.set_font("700 16px ui-monospace, monospace");
        ctx.set_fill_style_str(&pal.accent.css_rgb());
        let _ = ctx.fill_text(title, ARENA_W * 0.5, by + 32.0);
        ctx.set_font("500 11px ui-monospace, monospace");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text(sub, ARENA_W * 0.5, by + 56.0);
    }
}
