//! `Canvas2D` renderer (`wasm32` only) for `krebs_cycle` and `verlet_fur_2d`.
//! Uses Sovereign AI Stack tokens: Obsidian `#0a0a0a`, Amber `#ffb000`, Blue `#7cc4ff`, Green `#6bd968`, Coral `#ff5d3b`.

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d as Ctx, HtmlCanvasElement};

use crate::fur::{VerletFurSim, ERR_HIST_LEN, NODES_PER_STRAND, STRAND_COUNT};
use crate::krebs::{KrebsSim, C_ADENINE, C_FAD, C_NAD, HISTORY_LEN};
use crate::math::bounded_canvas_dims;
use crate::SimKind;

const BG_GROUND: &str = "#0a0a0a";
const BG_SURFACE: &str = "#101010";
const BORDER_SUBTLE: &str = "#2e2b24";
const TEXT_PRIMARY: &str = "#ebe7dd";
const TEXT_MUTED: &str = "#9a958a";
const ACCENT: &str = "#ffb000";
const GREEN: &str = "#6bd968";
const BLUE: &str = "#7cc4ff";
const CORAL: &str = "#ff5d3b";

#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// `Canvas2D` renderer owning context and drawing `HiDPI` vector scenes.
pub struct Canvas2dRenderer {
    ctx: Ctx,
}

impl Canvas2dRenderer {
    /// Acquire `2d` rendering context on the given canvas.
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let ctx = canvas
            .get_context("2d")
            .map_err(|_| "getContext('2d') failed".to_string())?
            .ok_or_else(|| "2D context unavailable".to_string())?
            .dyn_into::<Ctx>()
            .map_err(|_| "context is not CanvasRenderingContext2d".to_string())?;
        Ok(Self { ctx })
    }

    /// Render the active 2D simulation at clamped `HiDPI` scale.
    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, sim: &SimKind) -> bool {
        let rect = canvas.get_bounding_client_rect();
        let (phys_w, phys_h, scale) = bounded_canvas_dims(rect.width(), rect.height(), dpr);
        if canvas.width() != phys_w {
            canvas.set_width(phys_w);
        }
        if canvas.height() != phys_h {
            canvas.set_height(phys_h);
        }
        let css_w = f64::from(phys_w) / scale;
        let css_h = f64::from(phys_h) / scale;

        let _ = self.ctx.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
        self.ctx.set_fill_style_str(BG_GROUND);
        self.ctx.fill_rect(0.0, 0.0, css_w, css_h);

        match sim {
            SimKind::Krebs(s) => render_krebs(&self.ctx, css_w, css_h, s),
            SimKind::Fur(s) => render_fur(&self.ctx, css_w, css_h, s),
            SimKind::Docking(_) | SimKind::Bounce(_) => return false,
        }
        true
    }
}

fn draw_panel(ctx: &Ctx, r: Rect, title: &str) {
    ctx.set_fill_style_str(BG_SURFACE);
    ctx.fill_rect(r.x, r.y, r.w, r.h);
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.set_line_width(1.2);
    ctx.stroke_rect(r.x, r.y, r.w, r.h);
    ctx.set_font("600 11px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(TEXT_MUTED);
    let _ = ctx.fill_text(title, r.x + 10.0, r.y + 18.0);
}

fn draw_dot(ctx: &Ctx, x: f64, y: f64, radius: f64, color: &str) {
    if !x.is_finite() || !y.is_finite() || !radius.is_finite() {
        return;
    }
    ctx.begin_path();
    let _ = ctx.arc(x, y, radius, 0.0, core::f64::consts::TAU);
    ctx.set_fill_style_str(color);
    ctx.fill();
}

// ---------------------------------------------------------------------------
// 1. Cortassa (2003) Krebs Cycle Flux & Cofactor Pool Conservation
// ---------------------------------------------------------------------------

const TCA_NODES: [&str; 8] = ["Cit", "Isoc", "aKG", "SCoA", "Suc", "Fum", "Mal", "OAA"];

fn render_krebs(ctx: &Ctx, w: f64, h: f64, sim: &KrebsSim) {
    let pad = 14.0;
    let gap = 12.0;
    let left_w = ((w - pad * 2.0 - gap) * 0.56).max(80.0);
    let right_w = (w - pad * 2.0 - gap - left_w).max(80.0);
    let ph = (h - pad * 2.0).max(80.0);

    let ring_rect = Rect {
        x: pad,
        y: pad,
        w: left_w,
        h: ph,
    };
    let pools_rect = Rect {
        x: pad + left_w + gap,
        y: pad,
        w: right_w,
        h: ph,
    };

    draw_krebs_ring(ctx, ring_rect, sim);
    draw_krebs_pools(ctx, pools_rect, sim);
}

fn draw_krebs_ring(ctx: &Ctx, area: Rect, sim: &KrebsSim) {
    draw_panel(ctx, area, "TCA / KREBS CYCLE FLUX (CORTASSA 2003)");
    let cx = area.x + area.w * 0.5;
    let cy = area.y + area.h * 0.54;
    let rad = (area.w.min(area.h) * 0.31).max(32.0);
    let fluxes = sim.fluxes.ring_array();
    let concs = sim.state.to_array();

    // Outer cycle ring
    ctx.begin_path();
    let _ = ctx.arc(cx, cy, rad, 0.0, core::f64::consts::TAU);
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.set_line_width(2.0);
    ctx.stroke();

    // Animated flux arcs and cofactor output badges
    for (i, &flux) in fluxes.iter().enumerate() {
        let a0 = (i as f64) * core::f64::consts::FRAC_PI_4 - core::f64::consts::FRAC_PI_2;
        let a1 = a0 + core::f64::consts::FRAC_PI_4;
        let flux_norm = (flux / 0.8).clamp(0.15, 1.0);
        let arc_col = match i {
            2 | 3 | 7 => ACCENT, // NADH producing steps (IDH, KGDH, MDH)
            5 => BLUE,           // FADH2 producing step (SDH)
            4 => GREEN,          // ATP producing step (SL)
            _ => TEXT_MUTED,
        };
        ctx.begin_path();
        let _ = ctx.arc(cx, cy, rad, a0 + 0.14, a1 - 0.14);
        ctx.set_stroke_style_str(arc_col);
        ctx.set_line_width(1.5 + 3.0 * flux_norm);
        ctx.stroke();

        // Animated metabolite pulse dot
        let t = (sim.anim_phase * 0.4 + (i as f64) * 0.25) % 1.0;
        let ap = a0 + 0.14 + t * (core::f64::consts::FRAC_PI_4 - 0.28);
        draw_dot(ctx, cx + rad * ap.cos(), cy + rad * ap.sin(), 3.2, arc_col);
    }

    // Center cycle telemetry
    ctx.set_text_align("center");
    ctx.set_font("700 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(ACCENT);
    let _ = ctx.fill_text(
        &format!("J_TCA = {:.2} mM/s", sim.current_tca_flux()),
        cx,
        cy - 4.0,
    );
    ctx.set_font("500 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(TEXT_MUTED);
    let _ = ctx.fill_text(sim.scenario().label(), cx, cy + 14.0);

    // 8 TCA metabolite nodes
    for (i, label) in TCA_NODES.iter().enumerate() {
        let ang = (i as f64) * core::f64::consts::FRAC_PI_4 - core::f64::consts::FRAC_PI_2;
        let nx = cx + rad * ang.cos();
        let ny = cy + rad * ang.sin();
        let r_node = (9.0 + concs[i] * 14.0).clamp(9.0, 18.0);
        draw_dot(ctx, nx, ny, r_node, BG_GROUND);
        ctx.begin_path();
        let _ = ctx.arc(nx, ny, r_node, 0.0, core::f64::consts::TAU);
        ctx.set_stroke_style_str(if i == 0 || i == 7 { GREEN } else { BLUE });
        ctx.set_line_width(1.8);
        ctx.stroke();

        ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_fill_style_str(TEXT_PRIMARY);
        let _ = ctx.fill_text(label, nx, ny + 3.5);
    }
}

fn draw_krebs_pools(ctx: &Ctx, area: Rect, sim: &KrebsSim) {
    draw_panel(ctx, area, "CONSERVED COFACTOR POOLS & TRACE");
    let x0 = area.x + 14.0;
    let bw = (area.w - 28.0).max(40.0);
    let inner_h = (area.h - 32.0).max(48.0);
    let bar_h = (inner_h * 0.08).clamp(8.0, 16.0);
    let row_step = (inner_h * 0.20).clamp(22.0, 40.0);
    let start_y = area.y + 34.0;

    draw_pool_bar(
        ctx,
        Rect {
            x: x0,
            y: start_y,
            w: bw,
            h: bar_h,
        },
        "NADH / (NAD+ + NADH)",
        sim.state.nadh / C_NAD,
        ACCENT,
    );
    draw_pool_bar(
        ctx,
        Rect {
            x: x0,
            y: start_y + row_step,
            w: bw,
            h: bar_h,
        },
        "FADH2 / (FAD + FADH2)",
        sim.state.fadh2 / C_FAD,
        BLUE,
    );
    draw_pool_bar(
        ctx,
        Rect {
            x: x0,
            y: start_y + row_step * 2.0,
            w: bw,
            h: bar_h,
        },
        "ATP / (ATP + ADP)",
        sim.state.atp / C_ADENINE,
        GREEN,
    );

    // Live NADH (Amber) and ATP (Emerald) fractional history trace bounded strictly inside panel
    let trace_y = start_y + row_step * 2.0 + bar_h + 10.0;
    let trace_h = area.y + area.h - trace_y - 10.0;
    if trace_h < 14.0 {
        return;
    }
    let trace = Rect {
        x: x0,
        y: trace_y,
        w: bw,
        h: trace_h,
    };
    ctx.set_fill_style_str(BG_GROUND);
    ctx.fill_rect(trace.x, trace.y, trace.w, trace.h);
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.stroke_rect(trace.x, trace.y, trace.w, trace.h);

    draw_ring_trace(ctx, trace, &sim.history_nadh, sim.history_head, ACCENT);
    draw_ring_trace(ctx, trace, &sim.history_atp, sim.history_head, GREEN);
}

fn draw_pool_bar(ctx: &Ctx, bar: Rect, label: &str, frac: f64, color: &str) {
    ctx.set_font("500 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(TEXT_PRIMARY);
    let _ = ctx.fill_text(label, bar.x, bar.y - 4.0);
    ctx.set_text_align("right");
    ctx.set_fill_style_str(color);
    let _ = ctx.fill_text(&format!("{:.1}%", frac * 100.0), bar.x + bar.w, bar.y - 4.0);

    ctx.set_fill_style_str(BG_GROUND);
    ctx.fill_rect(bar.x, bar.y, bar.w, bar.h);
    ctx.set_fill_style_str(color);
    ctx.fill_rect(
        bar.x + 1.0,
        bar.y + 1.0,
        (bar.w - 2.0) * frac.clamp(0.0, 1.0),
        bar.h - 2.0,
    );
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.stroke_rect(bar.x, bar.y, bar.w, bar.h);
}

fn draw_ring_trace(ctx: &Ctx, area: Rect, buf: &[f32; HISTORY_LEN], head: usize, color: &str) {
    ctx.begin_path();
    for i in 0..HISTORY_LEN {
        let idx = (head + i) % HISTORY_LEN;
        let val = f64::from(buf[idx].clamp(0.0, 1.0));
        let px = area.x + (i as f64 / ((HISTORY_LEN - 1) as f64)) * area.w;
        let py = area.y + area.h * (1.0 - val);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(2.0);
    ctx.stroke();
}

// ---------------------------------------------------------------------------
// 2. Position-Based / Verlet 2D Fur Strands
// ---------------------------------------------------------------------------

fn render_fur(ctx: &Ctx, w: f64, h: f64, sim: &VerletFurSim) {
    let pad = 14.0;
    let panel = Rect {
        x: pad,
        y: pad,
        w: (w - pad * 2.0).max(80.0),
        h: (h - pad * 2.0).max(80.0),
    };
    draw_panel(
        ctx,
        panel,
        "2D VERLET / PBD FUR STRAND DYNAMICS (FIXED BUFFER)",
    );

    // Curved pelt base connecting follicle roots
    let anchors = sim.anchors();
    ctx.begin_path();
    for (i, &(ax, ay, _)) in anchors.iter().enumerate() {
        let px = panel.x + f64::from(ax) * panel.w;
        let py = panel.y + f64::from(ay) * panel.h;
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(BLUE);
    ctx.set_line_width(3.0);
    ctx.stroke();

    // 36 layered PBD strands with color gradient from Amber root to Emerald/Cyan tip
    let nodes = sim.nodes();
    for s in 0..STRAND_COUNT {
        let base = s * NODES_PER_STRAND;
        let col = if s % 3 == 0 {
            ACCENT
        } else if s % 3 == 1 {
            BLUE
        } else {
            GREEN
        };
        for j in 1..NODES_PER_STRAND {
            let a = nodes[base + j - 1];
            let b = nodes[base + j];
            let width = 3.2 - (j as f64) * 0.30;
            ctx.begin_path();
            ctx.move_to(
                panel.x + f64::from(a.x) * panel.w,
                panel.y + f64::from(a.y) * panel.h,
            );
            ctx.line_to(
                panel.x + f64::from(b.x) * panel.w,
                panel.y + f64::from(b.y) * panel.h,
            );
            ctx.set_stroke_style_str(col);
            ctx.set_line_width(width.max(1.0));
            ctx.stroke();
        }
        let tip = nodes[base + NODES_PER_STRAND - 1];
        draw_dot(
            ctx,
            panel.x + f64::from(tip.x) * panel.w,
            panel.y + f64::from(tip.y) * panel.h,
            2.2,
            CORAL,
        );
    }

    // Constraint stretch error sparkline in top-right inset
    let spark = Rect {
        x: panel.x + panel.w - 164.0,
        y: panel.y + 10.0,
        w: 152.0,
        h: 44.0,
    };
    ctx.set_fill_style_str(BG_GROUND);
    ctx.fill_rect(spark.x, spark.y, spark.w, spark.h);
    ctx.set_stroke_style_str(BORDER_SUBTLE);
    ctx.stroke_rect(spark.x, spark.y, spark.w, spark.h);

    let (hist, head) = sim.error_history();
    ctx.begin_path();
    for i in 0..ERR_HIST_LEN {
        let idx = (head + i) % ERR_HIST_LEN;
        let norm = (f64::from(hist[idx]) / 0.04).clamp(0.0, 1.0);
        let px = spark.x + (i as f64 / ((ERR_HIST_LEN - 1) as f64)) * spark.w;
        let py = spark.y + spark.h * (1.0 - norm);
        if i == 0 {
            ctx.move_to(px, py);
        } else {
            ctx.line_to(px, py);
        }
    }
    ctx.set_stroke_style_str(GREEN);
    ctx.set_line_width(1.6);
    ctx.stroke();
}
