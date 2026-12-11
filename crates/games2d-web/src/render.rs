//! HiDPI Canvas2D phosphor-vector renderer (`wasm32` only) using `getComputedStyle` palette.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::asteroids::AsteroidsGame;
use crate::breakout::{
    BreakoutGame, BRICK_H, BRICK_W, PAD_H as BR_PAD_H, PAD_W as BR_PAD_W, PAD_Y as BR_PAD_Y,
};
use crate::common::{
    bounded_canvas_dims, fmt_fixed1, GameStatus, Palette, Rgb, Spark, Trail, ARENA_H, ARENA_W,
};
use crate::lunar_lander::{
    LunarLanderGame, INIT_FUEL, LANDER_R, THETA_SAFE, VX_SAFE, VY_SAFE, WORLD_H, WORLD_W,
};
use crate::pong::{PongGame, BALL_R as PONG_BALL_R, PAD_H, PAD_MARGIN, PAD_W};
use crate::sim::{GameKind, GamesController};
use crate::snake::{SnakeGame, CELL_PX, GRID_H, GRID_W};
use crate::space_invaders::{SpaceInvadersGame, ALIEN_H, ALIEN_W, GROUND_Y};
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
        self.render_at(canvas, css_w, css_h, dpr, ctrl);
    }

    /// Draws one frame at an explicit CSS size instead of the element rect.
    pub fn render_at(
        &self,
        canvas: &HtmlCanvasElement,
        css_w: f64,
        css_h: f64,
        dpr: f64,
        ctrl: &GamesController,
    ) {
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
            GameKind::Breakout(g) => draw_breakout(ctx, &self.pal, g, ctrl.ai_mode),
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

fn draw_sparks(ctx: &CanvasRenderingContext2d, sparks: &[Spark], col: Rgb) {
    for s in sparks {
        let a = (s.ttl / 0.28).clamp(0.0, 1.0);
        ctx.begin_path();
        let _ = ctx.arc(s.x, s.y, 1.6 + 1.4 * a, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgba(a * 0.9));
        ctx.fill();
    }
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
    let l_col = if g.pad_l_flash > 0.0 {
        pal.text_primary
    } else {
        pal.accent
    };
    let r_col = if g.pad_r_flash > 0.0 {
        pal.text_primary
    } else {
        pal.blue
    };
    ctx.begin_path();
    ctx.rect(PAD_MARGIN, g.pad_l_y - PAD_H * 0.5, PAD_W, PAD_H);
    stroke_glow(ctx, l_col, if g.pad_l_flash > 0.0 { 2.8 } else { 2.0 });
    ctx.begin_path();
    ctx.rect(
        ARENA_W - PAD_MARGIN - PAD_W,
        g.pad_r_y - PAD_H * 0.5,
        PAD_W,
        PAD_H,
    );
    stroke_glow(ctx, r_col, if g.pad_r_flash > 0.0 { 2.8 } else { 2.0 });

    draw_sparks(ctx, &g.sparks, pal.green);
    draw_trail(ctx, &g.trail, pal.green, PONG_BALL_R * 0.85);
    ctx.begin_path();
    let _ = ctx.arc(g.ball_x, g.ball_y, PONG_BALL_R, 0.0, TAU);
    stroke_glow(ctx, pal.green, 2.2);

    if g.rally >= 4 {
        ctx.set_font("700 11px ui-monospace, monospace");
        ctx.set_text_align("center");
        ctx.set_fill_style_str(&pal.green.css_rgba(0.85));
        let _ = ctx.fill_text(&format!("RALLY x{}", g.rally), ARENA_W * 0.5, 48.0);
    }
}

fn draw_breakout(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &BreakoutGame, ai_mode: bool) {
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
    let pad_col = if g.hit_flash > 0.0 {
        pal.text_primary
    } else {
        pal.accent
    };
    ctx.begin_path();
    ctx.rect(g.pad_x - BR_PAD_W * 0.5, BR_PAD_Y, BR_PAD_W, BR_PAD_H);
    stroke_glow(ctx, pad_col, if g.hit_flash > 0.0 { 2.8 } else { 2.0 });

    draw_sparks(ctx, &g.sparks, pal.accent);
    draw_trail(ctx, &g.trail, pal.blue, 4.5);
    ctx.begin_path();
    let _ = ctx.arc(g.ball_x, g.ball_y, 6.0, 0.0, TAU);
    stroke_glow(ctx, pal.blue, 2.0);

    if g.attached && !ai_mode && g.status == GameStatus::Playing {
        ctx.begin_path();
        ctx.move_to(g.ball_x, g.ball_y - 8.0);
        ctx.line_to(g.ball_x, g.ball_y - 34.0);
        ctx.move_to(g.ball_x - 6.0, g.ball_y - 26.0);
        ctx.line_to(g.ball_x, g.ball_y - 34.0);
        ctx.line_to(g.ball_x + 6.0, g.ball_y - 26.0);
        stroke_glow(ctx, pal.green, 1.6);
        ctx.set_font("700 11px ui-monospace, monospace");
        ctx.set_text_align("center");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text("PRESS SPACE TO LAUNCH", ARENA_W * 0.5, 250.0);
    } else if g.combo >= 2 {
        ctx.set_font("700 11px ui-monospace, monospace");
        ctx.set_text_align("left");
        ctx.set_fill_style_str(&pal.accent.css_rgb());
        let _ = ctx.fill_text(&format!("STREAK x{}", g.combo.min(4)), 18.0, 44.0);
    }
}

fn draw_lander(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &LunarLanderGame) {
    let wx = |x: f64| x * (ARENA_W / WORLD_W);
    let wy = |y: f64| ARENA_H - y * (ARENA_H / WORLD_H);

    // Subtle static starfield.
    for &(sx, sy) in &[
        (72.0, 62.0),
        (164.0, 94.0),
        (258.0, 56.0),
        (360.0, 82.0),
        (456.0, 54.0),
        (548.0, 88.0),
        (602.0, 134.0),
        (96.0, 148.0),
    ] {
        ctx.set_fill_style_str(&pal.text_muted.css_rgba(0.45));
        ctx.fill_rect(sx, sy, 2.0, 2.0);
    }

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

    // Highlight landing pad + edge beacons.
    let (px0, px1, py_pad) = (wx(g.pad_min), wx(g.pad_max), wy(g.pad_y));
    ctx.begin_path();
    ctx.move_to(px0, py_pad);
    ctx.line_to(px1, py_pad);
    ctx.move_to(px0, py_pad - 8.0);
    ctx.line_to(px0, py_pad + 3.0);
    ctx.move_to(px1, py_pad - 8.0);
    ctx.line_to(px1, py_pad + 3.0);
    stroke_glow(ctx, pal.green, 2.8);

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
        rot(0.0, -LANDER_R * 0.9),
        rot(LANDER_R * 0.65, LANDER_R * 0.3),
        rot(-LANDER_R * 0.65, LANDER_R * 0.3),
    ];
    draw_poly(ctx, &hull, true);
    stroke_glow(ctx, pal.accent, 2.0);
    // Apollo-style landing struts.
    ctx.begin_path();
    let (l_hip, l_foot) = (
        rot(-LANDER_R * 0.45, LANDER_R * 0.3),
        rot(-LANDER_R * 0.9, LANDER_R * 0.88),
    );
    let (r_hip, r_foot) = (
        rot(LANDER_R * 0.45, LANDER_R * 0.3),
        rot(LANDER_R * 0.9, LANDER_R * 0.88),
    );
    ctx.move_to(l_hip.0, l_hip.1);
    ctx.line_to(l_foot.0, l_foot.1);
    ctx.move_to(r_hip.0, r_hip.1);
    ctx.line_to(r_foot.0, r_foot.1);
    stroke_glow(ctx, pal.blue, 1.5);

    if g.throttle > 0.0 && g.fuel > 0.0 {
        let flame = [
            rot(-4.0, LANDER_R * 0.35),
            rot(0.0, LANDER_R * 1.45),
            rot(4.0, LANDER_R * 0.35),
        ];
        draw_poly(ctx, &flame, true);
        stroke_glow(ctx, pal.coral, 2.0);
    }

    // In-canvas live Flight Telemetry Strip (fuel bar + safe/danger Vy/Vx/Tilt cues).
    let fuel_pct = (g.fuel / INIT_FUEL).clamp(0.0, 1.0);
    let f_col = if fuel_pct > 0.35 {
        pal.green
    } else if fuel_pct > 0.15 {
        pal.accent
    } else {
        pal.coral
    };
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.0);
    ctx.stroke_rect(18.0, 38.0, 84.0, 8.0);
    ctx.set_fill_style_str(&f_col.css_rgb());
    ctx.fill_rect(19.0, 39.0, 82.0 * fuel_pct, 6.0);

    ctx.set_font("700 10px ui-monospace, monospace");
    ctx.set_text_align("left");
    let vy_col = if g.vy.abs() <= VY_SAFE {
        pal.green
    } else {
        pal.coral
    };
    ctx.set_fill_style_str(&vy_col.css_rgb());
    let _ = ctx.fill_text(&format!("VY {}", fmt_fixed1(g.vy)), 112.0, 46.0);
    let vx_col = if g.vx.abs() <= VX_SAFE {
        pal.green
    } else {
        pal.coral
    };
    ctx.set_fill_style_str(&vx_col.css_rgb());
    let _ = ctx.fill_text(&format!("VX {}", fmt_fixed1(g.vx)), 190.0, 46.0);
    let th_col = if g.theta.abs() <= THETA_SAFE {
        pal.green
    } else {
        pal.coral
    };
    ctx.set_fill_style_str(&th_col.css_rgb());
    let deg = g.theta * (180.0 / core::f64::consts::PI);
    let _ = ctx.fill_text(&format!("TILT {}deg", fmt_fixed1(deg)), 268.0, 46.0);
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
    draw_sparks(ctx, &g.sparks, pal.accent);
    draw_trail(ctx, &g.trail, pal.accent, 2.2);
    if g.thrusting {
        let (ca, sa) = (g.ship_angle.cos(), g.ship_angle.sin());
        let rot = |lx: f64, ly: f64| (g.ship_x + lx * ca - ly * sa, g.ship_y + lx * sa + ly * ca);
        let flame = [rot(-9.0, 4.0), rot(-19.0, 0.0), rot(-9.0, -4.0)];
        draw_poly(ctx, &flame, true);
        stroke_glow(ctx, pal.coral, 1.8);
    }
    let ship = g.ship_poly();
    let ship_col = if g.invuln > 0.0 && (g.steps / 6).is_multiple_of(2) {
        pal.text_muted
    } else {
        pal.accent
    };
    draw_poly(ctx, &ship, true);
    stroke_glow(ctx, ship_col, 2.0);
}

fn draw_alien_silhouette(ctx: &CanvasRenderingContext2d, x: f64, y: f64, row: usize, col: Rgb) {
    let hw = ALIEN_W * 0.45;
    let hh = ALIEN_H * 0.44;
    if row == 0 {
        // Squid: diamond crown + tentacles
        let pts = [
            (x, y - hh),
            (x + hw * 0.75, y),
            (x, y + hh * 0.55),
            (x - hw * 0.75, y),
        ];
        draw_poly(ctx, &pts, true);
        ctx.move_to(x - hw * 0.5, y + hh * 0.3);
        ctx.line_to(x - hw * 0.8, y + hh);
        ctx.move_to(x + hw * 0.5, y + hh * 0.3);
        ctx.line_to(x + hw * 0.8, y + hh);
    } else if row <= 2 {
        // Crab: hex shell + raised claws
        let pts = [
            (x - hw * 0.65, y - hh * 0.6),
            (x + hw * 0.65, y - hh * 0.6),
            (x + hw, y + hh * 0.2),
            (x + hw * 0.5, y + hh * 0.7),
            (x - hw * 0.5, y + hh * 0.7),
            (x - hw, y + hh * 0.2),
        ];
        draw_poly(ctx, &pts, true);
        ctx.move_to(x - hw * 0.8, y - hh * 0.2);
        ctx.line_to(x - hw, y - hh);
        ctx.move_to(x + hw * 0.8, y - hh * 0.2);
        ctx.line_to(x + hw, y - hh);
    } else {
        // Octopus: domed cap + legs
        let pts = [
            (x - hw * 0.5, y - hh * 0.85),
            (x + hw * 0.5, y - hh * 0.85),
            (x + hw, y + hh * 0.25),
            (x - hw, y + hh * 0.25),
        ];
        draw_poly(ctx, &pts, true);
        ctx.move_to(x - hw * 0.7, y + hh * 0.25);
        ctx.line_to(x - hw * 0.9, y + hh);
        ctx.move_to(x, y + hh * 0.25);
        ctx.line_to(x, y + hh);
        ctx.move_to(x + hw * 0.7, y + hh * 0.25);
        ctx.line_to(x + hw * 0.9, y + hh);
    }
    stroke_glow(ctx, col, 1.5);
}

fn draw_invaders(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &SpaceInvadersGame) {
    let cols = [pal.coral, pal.accent, pal.accent, pal.green, pal.blue];
    ctx.begin_path();
    ctx.move_to(8.0, GROUND_Y);
    ctx.line_to(ARENA_W - 8.0, GROUND_Y);
    stroke_glow(ctx, pal.green, 1.5);
    for a in &g.aliens {
        if !a.alive {
            continue;
        }
        draw_alien_silhouette(ctx, a.x, a.y, a.row, cols[a.row % cols.len()]);
    }
    for s in &g.shots {
        let col = if s.from_player { pal.green } else { pal.coral };
        ctx.begin_path();
        ctx.move_to(s.x, s.y - 5.0);
        ctx.line_to(s.x, s.y + 5.0);
        stroke_glow(ctx, col, 2.0);
    }
    draw_sparks(ctx, &g.sparks, pal.accent);
    draw_trail(ctx, &g.trail, pal.accent, 1.5);
    let py = ARENA_H - 30.0;
    if g.muzzle_flash > 0.0 {
        ctx.begin_path();
        let _ = ctx.arc(g.player_x, py - 14.0, 4.5, 0.0, TAU);
        ctx.set_fill_style_str(&pal.green.css_rgba(0.85));
        ctx.fill();
    }
    let ship_col = if g.hit_flash > 0.0 {
        pal.coral
    } else {
        pal.accent
    };
    let ship = [
        (g.player_x, py - 10.0),
        (g.player_x + 14.0, py + 7.0),
        (g.player_x - 14.0, py + 7.0),
    ];
    draw_poly(ctx, &ship, true);
    stroke_glow(ctx, ship_col, 2.0);
}

fn draw_snake(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &SnakeGame) {
    let ox = (ARENA_W - f64::from(GRID_W) * CELL_PX) * 0.5;
    let oy = (ARENA_H - f64::from(GRID_H) * CELL_PX) * 0.5 + 10.0;
    let gw = f64::from(GRID_W) * CELL_PX;
    let gh = f64::from(GRID_H) * CELL_PX;
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgba(0.35));
    ctx.set_line_width(0.8);
    for x in 1..GRID_W {
        let lx = ox + f64::from(x) * CELL_PX;
        ctx.begin_path();
        ctx.move_to(lx, oy);
        ctx.line_to(lx, oy + gh);
        ctx.stroke();
    }
    for y in 1..GRID_H {
        let ly = oy + f64::from(y) * CELL_PX;
        ctx.begin_path();
        ctx.move_to(ox, ly);
        ctx.line_to(ox + gw, ly);
        ctx.stroke();
    }
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.4);
    ctx.stroke_rect(ox, oy, gw, gh);

    if let Some((fx, fy)) = g.food {
        let (cx, cy) = (
            ox + (fx as f64 + 0.5) * CELL_PX,
            oy + (fy as f64 + 0.5) * CELL_PX,
        );
        let pulse = 1.0 + 0.16 * ((g.steps as f64) * 0.18).sin();
        ctx.begin_path();
        let _ = ctx.arc(cx, cy, CELL_PX * 0.32 * pulse, 0.0, TAU);
        stroke_glow(ctx, pal.coral, 2.2);
    }
    draw_sparks(ctx, &g.sparks, pal.coral);
    for (i, &(gx, gy)) in g.body.iter().enumerate() {
        let col = if i == 0 { pal.accent } else { pal.green };
        let px = ox + (gx as f64) * CELL_PX + 2.0;
        let py = oy + (gy as f64) * CELL_PX + 2.0;
        let sz = CELL_PX - 4.0;
        ctx.set_fill_style_str(&col.css_rgba(0.24));
        ctx.fill_rect(px, py, sz, sz);
        ctx.begin_path();
        ctx.rect(px, py, sz, sz);
        stroke_glow(ctx, col, 1.6);
        if i == 0 {
            let ex = px + sz * 0.5 + (g.dir.0 as f64) * 4.0;
            let ey = py + sz * 0.5 + (g.dir.1 as f64) * 4.0;
            ctx.set_fill_style_str(&pal.text_primary.css_rgb());
            ctx.fill_rect(ex - 1.5, ey - 1.5, 3.0, 3.0);
        }
    }
    if g.grace_t > 0.0 && g.status == GameStatus::Playing {
        ctx.set_font("700 11px ui-monospace, monospace");
        ctx.set_text_align("center");
        ctx.set_fill_style_str(&pal.accent.css_rgb());
        let _ = ctx.fill_text("READY! STEER WITH ARROWS / WASD", ARENA_W * 0.5, 50.0);
    }
}

fn draw_tetris(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &TetrisGame) {
    let cell = 14.8;
    let well_w = (WELL_W as f64) * cell;
    let well_h = (WELL_H as f64) * cell;
    let ox = (ARENA_W - well_w) * 0.5;
    let oy = 40.0;

    // Subtle interior well grid hairlines for crisp column alignment.
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgba(0.32));
    ctx.set_line_width(0.8);
    for x in 1..WELL_W {
        let lx = ox + (x as f64) * cell;
        ctx.begin_path();
        ctx.move_to(lx, oy);
        ctx.line_to(lx, oy + well_h);
        ctx.stroke();
    }
    let border_col = if g.clear_flash > 0.0 {
        pal.accent
    } else {
        pal.border_subtle
    };
    ctx.set_stroke_style_str(&border_col.css_rgb());
    ctx.set_line_width(if g.clear_flash > 0.0 { 2.4 } else { 1.5 });
    ctx.stroke_rect(ox, oy, well_w, well_h);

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

    // Right-hand NEXT piece preview + LEVEL / LINES / COMBO panel.
    let px = ox + well_w + 22.0;
    let py = oy;
    ctx.set_fill_style_str(&pal.bg_surface.css_rgba(0.8));
    ctx.fill_rect(px, py, 96.0, 96.0);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(px, py, 96.0, 96.0);
    ctx.set_font("700 10px ui-monospace, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text("NEXT", px + 10.0, py + 16.0);

    let ncol = cols[usize::from(g.next_kind.color_idx()) % cols.len()];
    let ncell = 14.0;
    for (dx, dy) in g.next_kind.cells(0) {
        let bx = px + 18.0 + (dx as f64) * ncell;
        let by = py + 28.0 + (dy as f64) * ncell;
        ctx.set_fill_style_str(&ncol.css_rgba(0.28));
        ctx.fill_rect(bx + 1.0, by + 1.0, ncell - 2.0, ncell - 2.0);
        ctx.begin_path();
        ctx.rect(bx + 1.0, by + 1.0, ncell - 2.0, ncell - 2.0);
        stroke_glow(ctx, ncol, 1.4);
    }

    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    let _ = ctx.fill_text(&format!("LEVEL {}", g.level), px + 8.0, py + 124.0);
    let _ = ctx.fill_text(&format!("LINES {}", g.lines_cleared), px + 8.0, py + 142.0);
    if g.combo >= 2 {
        ctx.set_fill_style_str(&pal.green.css_rgb());
        let _ = ctx.fill_text(&format!("COMBO x{}", g.combo), px + 8.0, py + 160.0);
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
