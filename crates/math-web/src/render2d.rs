//! `Canvas2D` renderer for Aperiodic Monotile, PFR (`F_2^5`), and Busy Beaver 5 (`wasm32` only).
//!
//! Obsidian `#0a0a0a` ground + Amber `#ffb000` + Cyan `#38bdf8` + Emerald `#00d26a`.

use std::f64::consts::TAU;

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d as Ctx2d, HtmlCanvasElement};

use crate::math_core::{
    capped_dpr, ActiveMathSim, BusyBeaver5Sim, MathController, MonotileSim, PfrSim,
};

const BG_OBSIDIAN: &str = "#0a0a0a";
const BG_PANEL: &str = "#12141a";
const GRID_LINE: &str = "#2a3142";
const ACCENT_AMBER: &str = "#ffb000";
const ACCENT_CYAN: &str = "#38bdf8";
const ACCENT_EMERALD: &str = "#00d26a";

/// 13-vertex Hat polykite unit outline (normalized for crisp `Canvas2D` rendering).
const HAT_VERTS: [(f64, f64); 13] = [
    (0.0, 0.0),
    (0.50, 0.0),
    (0.75, 0.43),
    (0.50, 0.87),
    (0.0, 0.87),
    (-0.25, 0.43),
    (-0.75, 0.43),
    (-1.0, 0.0),
    (-0.75, -0.43),
    (-0.50, -0.87),
    (0.0, -0.87),
    (0.25, -0.43),
    (0.0, -0.22),
];

/// `Canvas2D` renderer for `math-web`.
pub struct Canvas2dRenderer {
    ctx: Ctx2d,
}

impl Canvas2dRenderer {
    /// Acquire a `2d` rendering context from `canvas`.
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let context = canvas
            .get_context("2d")
            .map_err(|e| format!("getContext('2d') threw: {e:?}"))?
            .ok_or_else(|| "2D canvas context unavailable".to_string())?;
        let ctx = context
            .dyn_into::<Ctx2d>()
            .map_err(|_| "context is not CanvasRenderingContext2d".to_string())?;
        Ok(Self { ctx })
    }

    /// Resize backing buffer with `capped_dpr` (`[1.0, 2.0]`) and render active proof.
    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &MathController) {
        let scale = capped_dpr(dpr);
        let rect = canvas.get_bounding_client_rect();
        let css_w = if rect.width().is_finite() {
            rect.width().max(1.0)
        } else {
            320.0
        };
        let css_h = if rect.height().is_finite() {
            rect.height().max(1.0)
        } else {
            240.0
        };

        let target_w = (css_w * scale).round().max(1.0) as u32;
        let target_h = (css_h * scale).round().max(1.0) as u32;
        if canvas.width() != target_w {
            canvas.set_width(target_w);
        }
        if canvas.height() != target_h {
            canvas.set_height(target_h);
        }

        let _ = self.ctx.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
        self.ctx.set_fill_style_str(BG_OBSIDIAN);
        self.ctx.fill_rect(0.0, 0.0, css_w, css_h);

        match ctrl.active_sim() {
            ActiveMathSim::Monotile(s) => render_monotile(&self.ctx, css_w, css_h, s),
            ActiveMathSim::Pfr(s) => render_pfr(&self.ctx, css_w, css_h, s),
            ActiveMathSim::BusyBeaver5(s) => render_bb5(&self.ctx, css_w, css_h, s),
        }
    }
}

fn draw_hat_tile(ctx: &Ctx2d, px: f64, py: f64, rad: f64, angle: f64, reflected: bool, kind: u8) {
    let (ca, sa) = (angle.cos(), angle.sin());
    let flip = if reflected { -1.0 } else { 1.0 };

    ctx.begin_path();
    for (idx, &(vx, vy)) in HAT_VERTS.iter().enumerate() {
        let fx = vx * flip;
        let rx = (fx * ca - vy * sa) * rad;
        let ry = (fx * sa + vy * ca) * rad;
        if idx == 0 {
            ctx.move_to(px + rx, py + ry);
        } else {
            ctx.line_to(px + rx, py + ry);
        }
    }
    ctx.close_path();

    let (fill, stroke) = if reflected {
        ("rgba(255, 176, 0, 0.34)", ACCENT_AMBER)
    } else if kind == 2 {
        ("rgba(0, 210, 106, 0.22)", ACCENT_EMERALD)
    } else {
        ("rgba(56, 189, 248, 0.22)", ACCENT_CYAN)
    };
    ctx.set_fill_style_str(fill);
    ctx.fill();
    ctx.set_stroke_style_str(stroke);
    ctx.set_line_width(1.25);
    ctx.stroke();
}

fn render_monotile(ctx: &Ctx2d, w: f64, h: f64, sim: &MonotileSim) {
    let tiles = sim.tiles();
    if tiles.is_empty() {
        return;
    }

    let mut max_ext = 1.0_f64;
    for t in tiles {
        let ext = f64::from(t.cx.abs().max(t.cy.abs())) + f64::from(t.scale);
        if ext.is_finite() && ext > max_ext {
            max_ext = ext;
        }
    }
    let unit = (w.min(h) * 0.44) / max_ext;
    let cx0 = w * 0.5;
    let cy0 = h * 0.5;
    let pulse = 0.88 + 0.12 * (f64::from(sim.phase()) * TAU).sin();

    for t in tiles {
        let px = cx0 + f64::from(t.cx) * unit;
        let py = cy0 + f64::from(t.cy) * unit;
        let rad = (f64::from(t.scale) * unit * 0.55 * pulse).max(2.5);
        if px.is_finite() && py.is_finite() && rad.is_finite() {
            draw_hat_tile(ctx, px, py, rad, f64::from(t.angle), t.reflected, t.kind);
        }
    }
}

fn render_pfr(ctx: &Ctx2d, w: f64, h: f64, sim: &PfrSim) {
    let pad = 16.0;
    let left_w = ((w - 3.0 * pad) * 0.62).max(80.0);
    let inner_h = (h - 2.0 * pad).max(60.0);

    // Left panel: 32-element F_2^5 hypercube grid (8 x 4) with elements of A
    // snapping smoothly onto their covering cosets x + H.
    ctx.set_fill_style_str(BG_PANEL);
    ctx.fill_rect(pad, pad, left_w, inner_h);
    ctx.set_stroke_style_str(GRID_LINE);
    ctx.set_line_width(1.0);
    ctx.stroke_rect(pad, pad, left_w, inner_h);

    let cell_w = left_w / 8.0;
    let cell_h = inner_h / 4.0;
    let snap = f64::from(sim.snap_progress()).clamp(0.0, 1.0);
    let subgroup = sim.subgroup_h();
    let shifts = sim.coset_shifts();

    for elem in 0_u8..32 {
        let col = f64::from(elem % 8);
        let row = f64::from(elem / 8);
        let gx = pad + (col + 0.5) * cell_w;
        let gy = pad + (row + 0.5) * cell_h;

        let in_a = sim.subset_a().contains(&elem);
        let in_h = subgroup.contains(&elem);

        if in_a {
            let coset_idx = shifts
                .iter()
                .position(|&x| subgroup.contains(&(elem ^ x)))
                .unwrap_or(0);
            let target_y =
                pad + ((coset_idx as f64) + 0.5) * (inner_h / (shifts.len().max(1) as f64));
            let py = gy + (target_y - gy) * snap * 0.55;
            let color = if in_h { ACCENT_EMERALD } else { ACCENT_CYAN };
            ctx.set_fill_style_str(color);
            ctx.begin_path();
            let _ = ctx.arc(gx, py, cell_w.min(cell_h) * 0.28, 0.0, TAU);
        } else {
            ctx.set_fill_style_str(GRID_LINE);
            ctx.begin_path();
            let _ = ctx.arc(gx, gy, 3.0, 0.0, TAU);
        }
        ctx.fill();
    }

    // Right panel: Shannon entropy bars H(X) vs H(X+Y) & doubling K bar.
    let rx = pad + left_w + pad;
    let rw = (w - rx - pad).max(40.0);
    ctx.set_fill_style_str(BG_PANEL);
    ctx.fill_rect(rx, pad, rw, inner_h);
    ctx.set_stroke_style_str(GRID_LINE);
    ctx.stroke_rect(rx, pad, rw, inner_h);

    let max_bits = 5.0_f64;
    let bars = [
        (sim.entropy_x() / max_bits, ACCENT_CYAN),
        (sim.entropy_x_plus_y() / max_bits, ACCENT_AMBER),
        ((sim.doubling_k() / 4.0).clamp(0.0, 1.0), ACCENT_EMERALD),
    ];
    let bw = (rw - 24.0) / 3.0;
    for (i, &(frac, color)) in bars.iter().enumerate() {
        let f = if frac.is_finite() {
            frac.clamp(0.05, 1.0)
        } else {
            0.05
        };
        let bh = (inner_h - 24.0) * f;
        let bx = rx + 12.0 + (i as f64) * bw + 4.0;
        let by = pad + inner_h - 12.0 - bh;
        ctx.set_fill_style_str(color);
        ctx.fill_rect(bx, by, (bw - 8.0).max(4.0), bh);
    }
}

fn render_bb5(ctx: &Ctx2d, w: f64, h: f64, sim: &BusyBeaver5Sim) {
    let pad = 14.0;
    let inner_w = (w - 2.0 * pad).max(40.0);
    let inner_h = (h - 2.0 * pad).max(40.0);
    ctx.set_fill_style_str(BG_PANEL);
    ctx.fill_rect(pad, pad, inner_w, inner_h);
    ctx.set_stroke_style_str(GRID_LINE);
    ctx.set_line_width(1.0);
    ctx.stroke_rect(pad, pad, inner_w, inner_h);

    let rows = sim.history();
    if rows.is_empty() {
        return;
    }

    let cell_w = inner_w / 96.0;
    let row_h = (inner_h / (BusyBeaver5Sim::HISTORY_ROWS as f64)).max(1.5);

    for (r_idx, (head_rel, state, cells)) in rows.iter().enumerate() {
        let ry = pad + (r_idx as f64) * row_h;
        if ry > pad + inner_h {
            break;
        }
        ctx.set_fill_style_str(ACCENT_CYAN);
        for (c_idx, &bit) in cells.iter().enumerate() {
            if bit != 0 {
                ctx.fill_rect(
                    pad + (c_idx as f64) * cell_w,
                    ry,
                    cell_w.max(1.2),
                    row_h.max(1.2),
                );
            }
        }
        // Highlight Turing machine head in amber (or emerald on HALT).
        let head_color = if *state >= 5 {
            ACCENT_EMERALD
        } else {
            ACCENT_AMBER
        };
        ctx.set_fill_style_str(head_color);
        ctx.fill_rect(
            pad + (*head_rel as f64) * cell_w,
            ry,
            (cell_w * 1.4).max(2.0),
            row_h.max(1.5),
        );
    }
}
