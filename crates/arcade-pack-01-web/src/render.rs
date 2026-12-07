//! HiDPI Canvas2D renderer (`wasm32` only) for Frogger Crossing, Pac-Maze Ghost AI & Missile Command.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, GameStatus, Palette, Rgb, ARENA_H, ARENA_W};
use crate::frogger::{FroggerGame, LaneKind, COLS, COLS_F, GOAL_COLS};
use crate::missile_command::{MissileCommandGame, CITY_XS, GROUND_Y, SKY_TOP};
use crate::pac_maze::{PacMazeGame, Tile, COLS as PM_COLS, ROWS as PM_ROWS};
use crate::sim::{ArcadePack01Controller, GameKind};

const CELL_W: f64 = 42.0;
const CELL_H: f64 = 28.0;
const OX: f64 = (ARENA_W - (COLS as f64) * CELL_W) * 0.5;
const OY: f64 = 36.0;

const PM_CELL: f64 = 28.0;
const PM_OX: f64 = (ARENA_W - (PM_COLS as f64) * PM_CELL) * 0.5;
const PM_OY: f64 = 40.0;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &ArcadePack01Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.game {
            GameKind::Frogger(g) => draw_frogger(ctx, &self.pal, g),
            GameKind::PacMaze(g) => draw_pac_maze(ctx, &self.pal, g),
            GameKind::MissileCommand(g) => draw_missile_command(ctx, &self.pal, g),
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

fn draw_frogger_lane_items(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    lane: &crate::frogger::Lane,
    ry: f64,
) {
    for (idx, ob) in lane.items.iter().enumerate() {
        let col = if lane.kind == LaneKind::River {
            pal.accent
        } else if (lane.row + idx as i32) % 2 == 0 {
            pal.coral
        } else {
            pal.blue
        };
        draw_wrapped_rect(ctx, ob.x, ob.len, ry + 4.0, CELL_H - 8.0, col, 0.24);
    }
}

fn draw_frogger_lane(ctx: &CanvasRenderingContext2d, pal: &Palette, lane: &crate::frogger::Lane) {
    let board_w = (COLS as f64) * CELL_W;
    let ry = OY + (lane.row as f64) * CELL_H;
    let fill = match lane.kind {
        LaneKind::Goal | LaneKind::Bank => pal.green.css_rgba(0.11),
        LaneKind::River => pal.blue.css_rgba(0.10),
        LaneKind::Road => pal.bg_ground.css_rgba(0.55),
    };
    ctx.set_fill_style_str(&fill);
    ctx.fill_rect(OX, ry, board_w, CELL_H);
    if lane.kind == LaneKind::Road {
        ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
        ctx.set_line_width(1.0);
        ctx.begin_path();
        ctx.move_to(OX, ry + CELL_H);
        ctx.line_to(OX + board_w, ry + CELL_H);
        ctx.stroke();
    }
    draw_frogger_lane_items(ctx, pal, lane, ry);
}

fn draw_frogger(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &FroggerGame) {
    let board_w = (COLS as f64) * CELL_W;
    for lane in &g.lanes {
        draw_frogger_lane(ctx, pal, lane);
    }
    for (idx, &col_idx) in GOAL_COLS.iter().enumerate() {
        let cx = OX + (col_idx as f64 + 0.5) * CELL_W;
        let col = if g.goals_filled[idx] {
            pal.green
        } else {
            pal.blue
        };
        ctx.begin_path();
        let _ = ctx.arc(cx, OY + 0.5 * CELL_H, 10.0, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgba(if g.goals_filled[idx] { 0.45 } else { 0.14 }));
        ctx.fill();
        stroke_glow(ctx, col, 1.6);
    }
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(OX, OY, board_w, (g.lanes.len() as f64) * CELL_H);
    draw_frog_player(ctx, pal, g);
}

fn draw_frog_player(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &FroggerGame) {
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
    ctx.set_fill_style_str(&pal.text_primary.css_rgb());
    for ex in [-4.0, 4.0] {
        ctx.begin_path();
        let _ = ctx.arc(fx + ex, fy - 4.0, 2.0, 0.0, TAU);
        ctx.fill();
    }
}

fn draw_pac_maze(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PacMazeGame) {
    let board_w = (PM_COLS as f64) * PM_CELL;
    let board_h = (PM_ROWS as f64) * PM_CELL;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.7));
    ctx.fill_rect(PM_OX, PM_OY, board_w, board_h);
    draw_maze_tiles(ctx, pal, g);
    draw_maze_ghosts(ctx, pal, g);
    draw_pac_man(ctx, pal, g);
}

fn draw_maze_tile(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    tile: Tile,
    rx: f64,
    ry: f64,
    pulse: f64,
) {
    match tile {
        Tile::Wall => {
            ctx.set_fill_style_str(&pal.blue.css_rgba(0.16));
            ctx.fill_rect(rx + 2.0, ry + 2.0, PM_CELL - 4.0, PM_CELL - 4.0);
            ctx.begin_path();
            ctx.rect(rx + 2.0, ry + 2.0, PM_CELL - 4.0, PM_CELL - 4.0);
            stroke_glow(ctx, pal.blue, 1.3);
        }
        Tile::Pellet => draw_pellet_dot(ctx, pal.text_primary, rx, ry, 2.8),
        Tile::Power => draw_pellet_dot(ctx, pal.accent, rx, ry, pulse),
        Tile::GhostHouse => {
            ctx.set_fill_style_str(&pal.border_subtle.css_rgba(0.45));
            ctx.fill_rect(rx + 1.0, ry + 1.0, PM_CELL - 2.0, PM_CELL - 2.0);
        }
        Tile::Empty => {}
    }
}

fn draw_maze_tiles(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PacMazeGame) {
    let pulse = 5.2 + 1.2 * tri_wave((g.steps as f64) * 0.03);
    for (idx, &tile) in g.grid.iter().enumerate() {
        let rx = PM_OX + ((idx % PM_COLS) as f64) * PM_CELL;
        let ry = PM_OY + ((idx / PM_COLS) as f64) * PM_CELL;
        draw_maze_tile(ctx, pal, tile, rx, ry, pulse);
    }
}

fn draw_pellet_dot(ctx: &CanvasRenderingContext2d, col: Rgb, rx: f64, ry: f64, r: f64) {
    ctx.begin_path();
    let _ = ctx.arc(rx + PM_CELL * 0.5, ry + PM_CELL * 0.5, r, 0.0, TAU);
    ctx.set_fill_style_str(&col.css_rgb());
    ctx.fill();
}

fn draw_maze_ghosts(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PacMazeGame) {
    let ghost_cols = [pal.coral, pal.accent, pal.green];
    for (idx, ghost) in g.ghosts.iter().enumerate() {
        let gx = PM_OX + ghost.x * PM_CELL;
        let gy = PM_OY + ghost.y * PM_CELL;
        let col = if g.fright_timer > 0.0 {
            pal.blue
        } else {
            ghost_cols[idx % ghost_cols.len()]
        };
        ctx.begin_path();
        let _ = ctx.arc(gx, gy - 1.5, 9.2, 0.0, TAU);
        ctx.set_fill_style_str(&col.css_rgba(0.32));
        ctx.fill();
        stroke_glow(ctx, col, 1.8);
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        for ex in [-3.2, 3.2] {
            ctx.begin_path();
            let _ = ctx.arc(gx + ex, gy - 3.5, 2.0, 0.0, TAU);
            ctx.fill();
        }
    }
}

fn draw_pac_man(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &PacMazeGame) {
    let px = PM_OX + g.pac_x * PM_CELL;
    let py = PM_OY + g.pac_y * PM_CELL;
    let angle = match g.pac_dir {
        (-1, 0) => core::f64::consts::PI,
        (0, -1) => -core::f64::consts::FRAC_PI_2,
        (0, 1) => core::f64::consts::FRAC_PI_2,
        _ => 0.0,
    };
    let mouth = 0.22 + 0.25 * tri_wave((g.steps as f64) * 0.06).abs();
    let pac_col = if g.invariant_ok() {
        pal.accent
    } else {
        pal.coral
    };
    ctx.begin_path();
    ctx.move_to(px, py);
    let _ = ctx.arc(px, py, 10.0, angle + mouth, angle + TAU - mouth);
    ctx.close_path();
    ctx.set_fill_style_str(&pac_col.css_rgba(0.75));
    ctx.fill();
    stroke_glow(ctx, pac_col, 1.8);
}

fn draw_missile_ground(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &MissileCommandGame) {
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.65));
    ctx.fill_rect(14.0, SKY_TOP, ARENA_W - 28.0, GROUND_Y - SKY_TOP);
    ctx.begin_path();
    ctx.move_to(14.0, GROUND_Y);
    ctx.line_to(ARENA_W - 14.0, GROUND_Y);
    stroke_glow(ctx, pal.accent, 1.8);

    for (idx, &cx) in CITY_XS.iter().enumerate() {
        let alive = g.cities_alive[idx];
        let col = if alive { pal.blue } else { pal.border_subtle };
        let h = if alive { 16.0 } else { 4.0 };
        ctx.set_fill_style_str(&col.css_rgba(if alive { 0.32 } else { 0.25 }));
        ctx.fill_rect(cx - 14.0, GROUND_Y - h, 28.0, h);
        ctx.begin_path();
        ctx.rect(cx - 14.0, GROUND_Y - h, 28.0, h);
        stroke_glow(ctx, col, 1.2);
    }

    for bat in &g.batteries {
        let col = if bat.ammo > 0 { pal.green } else { pal.coral };
        ctx.begin_path();
        ctx.move_to(bat.x - 16.0, GROUND_Y);
        ctx.line_to(bat.x, GROUND_Y - 16.0);
        ctx.line_to(bat.x + 16.0, GROUND_Y);
        ctx.close_path();
        ctx.set_fill_style_str(&col.css_rgba(0.35));
        ctx.fill();
        stroke_glow(ctx, col, 1.6);
    }
}

fn draw_missile_trails(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &MissileCommandGame) {
    for e in &g.enemies {
        ctx.begin_path();
        ctx.move_to(e.start_x, e.start_y);
        ctx.line_to(e.x, e.y);
        stroke_glow(ctx, pal.coral, 1.4);
        ctx.begin_path();
        let _ = ctx.arc(e.x, e.y, 2.8, 0.0, TAU);
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        ctx.fill();
    }
    for ic in &g.interceptors {
        ctx.begin_path();
        ctx.move_to(ic.start_x, ic.start_y);
        ctx.line_to(ic.x, ic.y);
        stroke_glow(ctx, pal.green, 1.4);
        ctx.begin_path();
        let _ = ctx.arc(ic.target_x, ic.target_y, 3.0, 0.0, TAU);
        stroke_glow(ctx, pal.green, 1.0);
    }
}

fn draw_missile_command(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &MissileCommandGame) {
    draw_missile_ground(ctx, pal, g);
    draw_missile_trails(ctx, pal, g);

    let ok = g.invariant_ok();
    let blast_col = if ok { pal.accent } else { pal.coral };
    for b in &g.blasts {
        ctx.begin_path();
        let _ = ctx.arc(b.x, b.y, b.radius.max(2.0), 0.0, TAU);
        ctx.set_fill_style_str(&blast_col.css_rgba(0.28));
        ctx.fill();
        stroke_glow(ctx, blast_col, 1.8);
    }

    let ccol = if ok { pal.accent } else { pal.coral };
    ctx.begin_path();
    ctx.move_to(g.cursor_x - 10.0, g.cursor_y);
    ctx.line_to(g.cursor_x + 10.0, g.cursor_y);
    ctx.move_to(g.cursor_x, g.cursor_y - 10.0);
    ctx.line_to(g.cursor_x, g.cursor_y + 10.0);
    let _ = ctx.arc(g.cursor_x, g.cursor_y, 7.0, 0.0, TAU);
    stroke_glow(ctx, ccol, 1.4);
}

fn tri_wave(cycles: f64) -> f64 {
    let frac = cycles - cycles.floor();
    1.0 - 2.0 * (2.0 * frac - 1.0).abs()
}

fn playing_status_tag(ai_mode: bool, status: GameStatus) -> &'static str {
    match status {
        GameStatus::Playing if ai_mode => "AI ATTRACT",
        GameStatus::Playing => "HUMAN PLAY",
        GameStatus::GameOver => "GAME OVER",
        GameStatus::Victory => "CLEARED",
    }
}

fn hud_status_tag(ctrl: &ArcadePack01Controller) -> &'static str {
    if !ctrl.invariant_text().starts_with("OK:") {
        return "FALSIFIED";
    }
    if !ctrl.is_playing() {
        return "PAUSED";
    }
    playing_status_tag(ctrl.ai_mode, ctrl.game.status())
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &ArcadePack01Controller) {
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
    let hud_stats = match &ctrl.game {
        GameKind::Frogger(g) => format!(
            "SCORE {} | LIVES {} | {}",
            g.score, g.lives_left, status_tag
        ),
        GameKind::PacMaze(g) => format!(
            "SCORE {} | PELLETS {} | {}",
            g.score, g.pellets_remaining, status_tag
        ),
        GameKind::MissileCommand(g) => format!(
            "SCORE {} | AMMO {} | {}",
            g.score,
            g.total_ammo(),
            status_tag
        ),
    };
    let _ = ctx.fill_text(&hud_stats, ARENA_W - 20.0, 26.0);
}
