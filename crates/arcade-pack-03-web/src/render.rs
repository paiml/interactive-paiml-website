//! HiDPI Canvas2D renderer (`wasm32` only) for 2048 Merge Grid & Minesweeper Logic.

use core::f64::consts::TAU;
use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, GameStatus, Palette, Rgb, ARENA_H, ARENA_W};
use crate::grid_2048::{Grid2048Game, GRID_SIDE};
use crate::minesweeper::{MinesweeperGame, BOARD_BOX_H, BOARD_BOX_W, BOARD_BOX_X, BOARD_BOX_Y};
use crate::sim::{ArcadePack03Controller, GameKind};

const BOARD_X: f64 = 44.0;
const BOARD_Y: f64 = 44.0;
const BOARD_SIZE: f64 = 296.0;
const GAP: f64 = 8.0;
const CELL_SIZE: f64 = (BOARD_SIZE - GAP * 5.0) / 4.0;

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

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &ArcadePack03Controller) {
        self.prepare_canvas(canvas, dpr);
        let ctx = &self.ctx;
        ctx.set_fill_style_str(&self.pal.bg_surface.css_rgba(0.6));
        ctx.fill_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);
        ctx.set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        ctx.set_line_width(1.2);
        ctx.stroke_rect(8.0, 8.0, ARENA_W - 16.0, ARENA_H - 16.0);

        match &ctrl.game {
            GameKind::Grid2048(g) => draw_grid_2048(ctx, &self.pal, g),
            GameKind::Minesweeper(g) => draw_minesweeper(ctx, &self.pal, g),
        }
        draw_hud(ctx, &self.pal, ctrl);
    }
}

fn tile_color(pal: &Palette, val: u32, ok: bool) -> (Rgb, f64) {
    if val == 0 {
        return (pal.border_subtle, 0.25);
    }
    if !ok && !val.is_power_of_two() {
        return (pal.coral, 0.50);
    }
    [
        (4, pal.text_muted, 0.22),
        (16, pal.blue, 0.30),
        (64, pal.green, 0.34),
        (512, pal.accent, 0.38),
    ]
    .into_iter()
    .find(|&(hi, _, _)| val <= hi)
    .map_or((pal.coral, 0.42), |(_, col, a)| (col, a))
}

fn draw_cell(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    g: &Grid2048Game,
    idx: usize,
    ok: bool,
) {
    let r = idx / GRID_SIDE;
    let c = idx % GRID_SIDE;
    let x = BOARD_X + GAP + (c as f64) * (CELL_SIZE + GAP);
    let y = BOARD_Y + GAP + (r as f64) * (CELL_SIZE + GAP);
    let val = g.board[idx];
    let (col, base_alpha) = tile_color(pal, val, ok);
    let flash = g.flash[idx];
    let alpha = (base_alpha + flash * 0.32).min(0.82);

    ctx.set_fill_style_str(&col.css_rgba(alpha));
    ctx.fill_rect(x, y, CELL_SIZE, CELL_SIZE);
    ctx.set_stroke_style_str(&if val == 0 { pal.border_subtle } else { col }.css_rgb());
    ctx.set_line_width(if flash > 0.1 { 2.4 } else { 1.4 });
    ctx.stroke_rect(x, y, CELL_SIZE, CELL_SIZE);

    if val != 0 {
        let font = if val >= 1024 {
            "700 18px ui-monospace, SFMono-Regular, Menlo, monospace"
        } else if val >= 128 {
            "700 21px ui-monospace, SFMono-Regular, Menlo, monospace"
        } else {
            "700 24px ui-monospace, SFMono-Regular, Menlo, monospace"
        };
        ctx.set_font(font);
        ctx.set_text_align("center");
        ctx.set_fill_style_str(&pal.text_primary.css_rgb());
        let _ = ctx.fill_text(
            &val.to_string(),
            x + CELL_SIZE * 0.5,
            y + CELL_SIZE * 0.5 + 8.0,
        );
    }
}

fn draw_sidebar_card_at(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    rect: (f64, f64, f64),
    label: &str,
    value: &str,
    col: Rgb,
) {
    let (sx, y, sw) = rect;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.75));
    ctx.fill_rect(sx, y, sw, 46.0);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.set_line_width(1.2);
    ctx.stroke_rect(sx, y, sw, 46.0);

    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text(label, sx + 12.0, y + 16.0);

    ctx.set_font("700 15px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(&col.css_rgb());
    let _ = ctx.fill_text(value, sx + 12.0, y + 36.0);
}

fn draw_sidebar_card(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    y: f64,
    label: &str,
    value: &str,
    col: Rgb,
) {
    let sx = BOARD_X + BOARD_SIZE + 22.0;
    let sw = ARENA_W - sx - 28.0;
    draw_sidebar_card_at(ctx, pal, (sx, y, sw), label, value, col);
}

fn draw_grid_2048(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &Grid2048Game) {
    let ok = g.invariant_ok();
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.8));
    ctx.fill_rect(BOARD_X, BOARD_Y, BOARD_SIZE, BOARD_SIZE);
    ctx.set_stroke_style_str(&if ok { pal.border_subtle } else { pal.coral }.css_rgb());
    ctx.set_line_width(1.6);
    ctx.stroke_rect(BOARD_X, BOARD_Y, BOARD_SIZE, BOARD_SIZE);

    for idx in 0..(GRID_SIDE * GRID_SIDE) {
        draw_cell(ctx, pal, g, idx, ok);
    }

    draw_sidebar_card(
        ctx,
        pal,
        44.0,
        "SCORE / BEST",
        &format!("{} / {}", g.score, g.high_score),
        pal.accent,
    );
    draw_sidebar_card(
        ctx,
        pal,
        98.0,
        "MASS SUM == SPAWNED",
        &format!("{} == {}", g.board_sum(), g.spawned_sum),
        if ok { pal.green } else { pal.coral },
    );
    draw_sidebar_card(
        ctx,
        pal,
        152.0,
        "MAX TILE / TARGET",
        &format!("{} / {}", g.max_tile(), g.params.target_tile),
        pal.blue,
    );
    draw_sidebar_card(
        ctx,
        pal,
        206.0,
        "MERGES / LAST SLIDE",
        &format!("{} | {}", g.merges, g.last_dir.symbol()),
        pal.text_primary,
    );

    let sx = BOARD_X + BOARD_SIZE + 22.0;
    let sw = ARENA_W - sx - 28.0;
    let bar_y = 264.0;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.75));
    ctx.fill_rect(sx, bar_y, sw, 76.0);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(sx, bar_y, sw, 76.0);

    let pct = (f64::from(g.max_tile()) / f64::from(g.params.target_tile.max(2))).clamp(0.0, 1.0);
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text("MONOTONE MERGE PROGRESS", sx + 12.0, bar_y + 20.0);

    ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
    ctx.fill_rect(sx + 12.0, bar_y + 30.0, sw - 24.0, 14.0);
    ctx.set_fill_style_str(&if ok { pal.accent } else { pal.coral }.css_rgb());
    ctx.fill_rect(sx + 12.0, bar_y + 30.0, (sw - 24.0) * pct, 14.0);

    let pulse_x = sx + 22.0 + 0.5 * (1.0 + g.pulse_phase.sin()) * (sw - 44.0);
    ctx.begin_path();
    let _ = ctx.arc(pulse_x, bar_y + 60.0, 4.5, 0.0, TAU);
    ctx.set_fill_style_str(&if ok { pal.green } else { pal.coral }.css_rgb());
    ctx.fill();
}

fn clue_color(pal: &Palette, clue: i8, ok: bool) -> Rgb {
    if !ok {
        return pal.coral;
    }
    match clue {
        1 => pal.blue,
        2 => pal.green,
        3 => pal.accent,
        _ => pal.coral,
    }
}

fn draw_ms_cell(
    ctx: &CanvasRenderingContext2d,
    pal: &Palette,
    g: &MinesweeperGame,
    idx: usize,
    geom: (f64, f64, f64),
    ok: bool,
) {
    let (ox, oy, cell) = geom;
    let r = idx / g.grid_cols;
    let c = idx % g.grid_cols;
    let x = ox + (c as f64) * cell + 1.0;
    let y = oy + (r as f64) * cell + 1.0;
    let sz = cell - 2.0;
    let st = g.cells[idx];
    let flash = g.flash[idx];

    let fill = if st.revealed && st.mine {
        pal.coral.css_rgba(0.60)
    } else if st.revealed {
        pal.bg_ground.css_rgba(0.90)
    } else {
        pal.bg_surface.css_rgba((0.85 + flash * 0.15).min(1.0))
    };
    ctx.set_fill_style_str(&fill);
    ctx.fill_rect(x, y, sz, sz);
    ctx.set_stroke_style_str(
        &if st.revealed {
            pal.border_subtle
        } else {
            pal.text_muted
        }
        .css_rgba(0.55),
    );
    ctx.set_line_width(1.0);
    ctx.stroke_rect(x, y, sz, sz);

    let cx = x + sz * 0.5;
    let cy = y + sz * 0.5;
    if st.revealed && st.mine {
        ctx.begin_path();
        let _ = ctx.arc(cx, cy, sz * 0.28, 0.0, TAU);
        ctx.set_fill_style_str(&pal.coral.css_rgb());
        ctx.fill();
    } else if st.revealed && st.clue != 0 {
        ctx.set_font("700 13px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_text_align("center");
        ctx.set_fill_style_str(&clue_color(pal, st.clue, ok).css_rgb());
        let _ = ctx.fill_text(&st.clue.to_string(), cx, cy + 5.0);
    } else if st.flagged {
        ctx.begin_path();
        ctx.move_to(cx - 4.0, cy + 5.0);
        ctx.line_to(cx - 4.0, cy - 6.0);
        ctx.line_to(cx + 6.0, cy - 2.0);
        ctx.line_to(cx - 4.0, cy + 1.0);
        ctx.set_fill_style_str(&pal.accent.css_rgb());
        ctx.fill();
    }
    if r == g.cursor_r && c == g.cursor_c {
        ctx.set_stroke_style_str(&pal.accent.css_rgb());
        ctx.set_line_width(2.2);
        ctx.stroke_rect(x + 1.0, y + 1.0, sz - 2.0, sz - 2.0);
    }
}

fn draw_minesweeper(ctx: &CanvasRenderingContext2d, pal: &Palette, g: &MinesweeperGame) {
    let ok = g.invariant_ok();
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.8));
    ctx.fill_rect(BOARD_BOX_X, BOARD_BOX_Y, BOARD_BOX_W, BOARD_BOX_H);
    ctx.set_stroke_style_str(&if ok { pal.border_subtle } else { pal.coral }.css_rgb());
    ctx.set_line_width(1.5);
    ctx.stroke_rect(BOARD_BOX_X, BOARD_BOX_Y, BOARD_BOX_W, BOARD_BOX_H);

    let geom = g.board_layout();
    for idx in 0..g.cell_count() {
        draw_ms_cell(ctx, pal, g, idx, geom, ok);
    }

    let sx = BOARD_BOX_X + BOARD_BOX_W + 16.0;
    let sw = ARENA_W - sx - 20.0;
    draw_sidebar_card_at(
        ctx,
        pal,
        (sx, 42.0, sw),
        "FLAGS / MINES",
        &format!("{} / {}", g.flag_count(), g.actual_mines()),
        pal.accent,
    );
    draw_sidebar_card_at(
        ctx,
        pal,
        (sx, 96.0, sw),
        "SOLVER / CONSERVATION",
        if ok { "ZERO-GUESS OK" } else { "FALSIFIED" },
        if ok { pal.green } else { pal.coral },
    );
    draw_sidebar_card_at(
        ctx,
        pal,
        (sx, 150.0, sw),
        "SAFE CLEARED",
        &format!("{} / {}", g.revealed_safe_count(), g.total_safe_count()),
        pal.blue,
    );
    draw_sidebar_card_at(
        ctx,
        pal,
        (sx, 204.0, sw),
        "WINS / MOVES",
        &format!("{} | {}", g.wins, g.moves),
        pal.text_primary,
    );

    let bar_y = 262.0;
    ctx.set_fill_style_str(&pal.bg_ground.css_rgba(0.75));
    ctx.fill_rect(sx, bar_y, sw, 76.0);
    ctx.set_stroke_style_str(&pal.border_subtle.css_rgb());
    ctx.stroke_rect(sx, bar_y, sw, 76.0);
    let pct = (g.revealed_safe_count() as f64 / g.total_safe_count().max(1) as f64).clamp(0.0, 1.0);
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.text_muted.css_rgb());
    let _ = ctx.fill_text("LOGIC SOLVER PROGRESS", sx + 12.0, bar_y + 20.0);
    ctx.set_fill_style_str(&pal.bg_surface.css_rgb());
    ctx.fill_rect(sx + 12.0, bar_y + 30.0, sw - 24.0, 14.0);
    ctx.set_fill_style_str(&if ok { pal.accent } else { pal.coral }.css_rgb());
    ctx.fill_rect(sx + 12.0, bar_y + 30.0, (sw - 24.0) * pct, 14.0);
    let pulse_x = sx + 22.0 + 0.5 * (1.0 + g.pulse_phase.sin()) * (sw - 44.0);
    ctx.begin_path();
    let _ = ctx.arc(pulse_x, bar_y + 60.0, 4.5, 0.0, TAU);
    ctx.set_fill_style_str(&if ok { pal.green } else { pal.coral }.css_rgb());
    ctx.fill();
}

fn active_status_label(status: GameStatus, ai_mode: bool, target_tile: u32) -> String {
    match status {
        GameStatus::Playing => {
            if ai_mode {
                "AI ATTRACT".to_string()
            } else {
                "HUMAN PLAY".to_string()
            }
        }
        GameStatus::GameOver => "GAME OVER".to_string(),
        GameStatus::Victory => format!("TARGET {target_tile}"),
    }
}

fn hud_status_tag(ctrl: &ArcadePack03Controller) -> String {
    if !ctrl.invariant_text().starts_with("OK:") {
        return "FALSIFIED".to_string();
    }
    if !ctrl.is_playing() {
        return "PAUSED".to_string();
    }
    match &ctrl.game {
        GameKind::Grid2048(g) => active_status_label(g.status, ctrl.ai_mode, g.params.target_tile),
        GameKind::Minesweeper(g) => active_status_label(g.status, ctrl.ai_mode, g.actual_mines()),
    }
}

fn hud_stats_text(ctrl: &ArcadePack03Controller, status_tag: &str) -> String {
    match &ctrl.game {
        GameKind::Grid2048(g) => {
            format!("SCORE {} | MAX {} | {}", g.score, g.max_tile(), status_tag)
        }
        GameKind::Minesweeper(g) => {
            format!(
                "MINES {} | SAFE {}/{} | {}",
                g.actual_mines(),
                g.revealed_safe_count(),
                g.total_safe_count(),
                status_tag
            )
        }
    }
}

fn draw_hud(ctx: &CanvasRenderingContext2d, pal: &Palette, ctrl: &ArcadePack03Controller) {
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(&pal.accent.css_rgb());
    let _ = ctx.fill_text(ctrl.preset.hud_title(), 20.0, 26.0);

    ctx.set_text_align("right");
    let status_tag = hud_status_tag(ctrl);
    let status_col = if matches!(status_tag.as_str(), "FALSIFIED" | "GAME OVER") {
        pal.coral
    } else {
        pal.green
    };
    ctx.set_fill_style_str(&status_col.css_rgb());
    let hud_stats = hud_stats_text(ctrl, &status_tag);
    let _ = ctx.fill_text(&hud_stats, ARENA_W - 20.0, 26.0);
}
