//! `Canvas2D` renderer (`wasm32` only) for the three bioinformatics simulations.
//! Palette: Obsidian `#0a0a0a`, Amber `#ffb000`, Cyan `#38bdf8`, Emerald `#00d26a`.

use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::dna::{amino_acid_3letter, translate_codon, DnaSim};
use crate::enzyme::{EnzymeSim, InhibitorMode, MAX_SUBSTRATE_UM};
use crate::pkpd::{hill_effect, PkPdSim, HORIZON_HR};
use crate::sim::{clamped_dpr, BioController, BioSimKind};

const BG_OBSIDIAN: &str = "#0a0a0a";
const PANEL_BG: &str = "#111318";
const GRID_LINE: &str = "#1e2430";
const TEXT_MAIN: &str = "#e2e8f0";
const TEXT_MUTED: &str = "#94a3b8";
const AMBER: &str = "#ffb000";
const CYAN: &str = "#38bdf8";
const EMERALD: &str = "#00d26a";

/// Plot rectangle in CSS pixels.
#[derive(Clone, Copy)]
struct Rect {
    x: f64,
    y: f64,
    w: f64,
    h: f64,
}

/// Render the active simulation to the given canvas at clamped `HiDPI` resolution.
pub fn render_canvas(
    canvas: &HtmlCanvasElement,
    ctx: &CanvasRenderingContext2d,
    raw_dpr: f64,
    controller: &BioController,
) -> bool {
    let rect = canvas.get_bounding_client_rect();
    let css_w = rect.width();
    let css_h = rect.height();
    if !css_w.is_finite() || !css_h.is_finite() || css_w < 32.0 || css_h < 32.0 {
        return false;
    }

    let dpr = clamped_dpr(raw_dpr);
    let phys_w = (css_w * dpr).round().max(1.0) as u32;
    let phys_h = (css_h * dpr).round().max(1.0) as u32;
    if canvas.width() != phys_w {
        canvas.set_width(phys_w);
    }
    if canvas.height() != phys_h {
        canvas.set_height(phys_h);
    }

    let _ = ctx.set_transform(dpr, 0.0, 0.0, dpr, 0.0, 0.0);
    ctx.set_fill_style_str(BG_OBSIDIAN);
    ctx.fill_rect(0.0, 0.0, css_w, css_h);

    match &controller.sim {
        BioSimKind::Dna(sim) => render_dna(ctx, css_w, css_h, sim),
        BioSimKind::PkPd(sim) => render_pkpd(ctx, css_w, css_h, sim),
        BioSimKind::Enzyme(sim) => render_enzyme(ctx, css_w, css_h, sim),
    }
    true
}

fn draw_header(ctx: &CanvasRenderingContext2d, w: f64, title: &str, right_tag: &str) {
    ctx.set_font("600 12px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(TEXT_MAIN);
    let _ = ctx.fill_text(title, 14.0, 20.0);

    ctx.set_font("500 11px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("right");
    ctx.set_fill_style_str(AMBER);
    let _ = ctx.fill_text(right_tag, w - 14.0, 20.0);
}

fn draw_panel_box(ctx: &CanvasRenderingContext2d, r: Rect, title: &str) {
    ctx.set_fill_style_str(PANEL_BG);
    ctx.fill_rect(r.x, r.y, r.w, r.h);
    ctx.set_stroke_style_str(GRID_LINE);
    ctx.set_line_width(1.0);
    ctx.stroke_rect(r.x, r.y, r.w, r.h);

    ctx.set_font("600 11px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("left");
    ctx.set_fill_style_str(TEXT_MUTED);
    let _ = ctx.fill_text(title, r.x + 10.0, r.y + 16.0);
}

fn draw_dot(ctx: &CanvasRenderingContext2d, x: f64, y: f64, radius: f64, color: &str) {
    if !x.is_finite() || !y.is_finite() || !radius.is_finite() {
        return;
    }
    ctx.begin_path();
    let _ = ctx.arc(x, y, radius, 0.0, core::f64::consts::TAU);
    ctx.set_fill_style_str(color);
    ctx.fill();
}

// ---------------------------------------------------------------------------
// 1. Smith-Waterman DNA Alignment + 64-Codon Translation Ribbon
// ---------------------------------------------------------------------------

fn render_dna(ctx: &CanvasRenderingContext2d, w: f64, h: f64, sim: &DnaSim) {
    let tag = format!("Smith-Waterman · max H = {}", sim.result.max_score);
    draw_header(ctx, w, sim.scenario.label(), &tag);

    let ribbon_h = 72.0_f64.min(h * 0.24);
    let top_y = 32.0;
    let grid_h = (h - top_y - ribbon_h - 18.0).max(60.0);
    let grid_rect = Rect {
        x: 14.0,
        y: top_y,
        w: (w - 28.0).max(80.0),
        h: grid_h,
    };
    draw_dna_heatmap(ctx, grid_rect, sim);

    let ribbon_rect = Rect {
        x: 14.0,
        y: top_y + grid_h + 10.0,
        w: (w - 28.0).max(80.0),
        h: ribbon_h,
    };
    draw_codon_ribbon(ctx, ribbon_rect, sim);
}

fn draw_dna_heatmap(ctx: &CanvasRenderingContext2d, area: Rect, sim: &DnaSim) {
    let rows = sim.result.rows;
    let cols = sim.result.cols;
    if rows == 0 || cols == 0 {
        return;
    }

    let pad_l = 24.0;
    let pad_t = 20.0;
    let cell_w = ((area.w - pad_l) / cols as f64).max(4.0);
    let cell_h = ((area.h - pad_t) / rows as f64).max(4.0);
    let vis_diag = sim.visible_diagonal();
    let max_h = f64::from(sim.result.max_score.max(1));

    draw_dna_axes(ctx, area, pad_l, pad_t, cell_w, cell_h, sim);

    for r in 0..rows {
        for c in 0..cols {
            let x = area.x + pad_l + c as f64 * cell_w;
            let y = area.y + pad_t + r as f64 * cell_h;
            let diag = r + c;
            let val = sim.result.cell(r, c);
            let fill = heatmap_cell_color(val, max_h, diag, vis_diag);
            ctx.set_fill_style_str(&fill);
            ctx.fill_rect(
                x + 0.5,
                y + 0.5,
                (cell_w - 1.0).max(1.0),
                (cell_h - 1.0).max(1.0),
            );

            if diag <= vis_diag && cell_w >= 18.0 && cell_h >= 13.0 && val > 0 {
                ctx.set_font("500 9px ui-monospace, SFMono-Regular, Menlo, monospace");
                ctx.set_text_align("center");
                ctx.set_fill_style_str(TEXT_MAIN);
                let _ = ctx.fill_text(&val.to_string(), x + cell_w * 0.5, y + cell_h * 0.68);
            }
        }
    }

    draw_dna_traceback(ctx, area, pad_l, pad_t, cell_w, cell_h, sim);
}

fn draw_dna_axes(
    ctx: &CanvasRenderingContext2d,
    area: Rect,
    pad_l: f64,
    pad_t: f64,
    cell_w: f64,
    cell_h: f64,
    sim: &DnaSim,
) {
    ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_text_align("center");
    for (j, &b) in sim.scenario.query().iter().enumerate() {
        let cx = area.x + pad_l + (j + 1) as f64 * cell_w + cell_w * 0.5;
        let is_snp = sim.scenario.reference().get(j).copied() != Some(b);
        ctx.set_fill_style_str(if is_snp { AMBER } else { CYAN });
        let s = (b as char).to_string();
        let _ = ctx.fill_text(&s, cx, area.y + 13.0);
    }
    ctx.set_text_align("right");
    for (i, &b) in sim.scenario.reference().iter().enumerate() {
        let cy = area.y + pad_t + (i + 1) as f64 * cell_h + cell_h * 0.68;
        ctx.set_fill_style_str(TEXT_MUTED);
        let s = (b as char).to_string();
        let _ = ctx.fill_text(&s, area.x + pad_l - 6.0, cy);
    }
}

fn heatmap_cell_color(val: i32, max_h: f64, diag: usize, vis_diag: usize) -> String {
    if diag > vis_diag {
        return "#111318".to_string();
    }
    if diag == vis_diag {
        return "rgba(255, 176, 0, 0.38)".to_string();
    }
    let norm = (f64::from(val) / max_h).clamp(0.0, 1.0);
    let alpha = 0.12 + 0.65 * norm;
    format!("rgba(56, 189, 248, {alpha:.2})")
}

fn draw_dna_traceback(
    ctx: &CanvasRenderingContext2d,
    area: Rect,
    pad_l: f64,
    pad_t: f64,
    cell_w: f64,
    cell_h: f64,
    sim: &DnaSim,
) {
    let vis = sim.visible_trace_len();
    let total = sim.result.path.len();
    if vis == 0 || total == 0 {
        return;
    }
    let start_idx = total.saturating_sub(vis);
    let slice = &sim.result.path[start_idx..];

    ctx.begin_path();
    for (k, &(r, c)) in slice.iter().enumerate() {
        let cx = area.x + pad_l + c as f64 * cell_w + cell_w * 0.5;
        let cy = area.y + pad_t + r as f64 * cell_h + cell_h * 0.5;
        if k == 0 {
            ctx.move_to(cx, cy);
        } else {
            ctx.line_to(cx, cy);
        }
    }
    ctx.set_stroke_style_str(AMBER);
    ctx.set_line_width(2.5);
    ctx.stroke();

    for &(r, c) in slice {
        let cx = area.x + pad_l + c as f64 * cell_w + cell_w * 0.5;
        let cy = area.y + pad_t + r as f64 * cell_h + cell_h * 0.5;
        draw_dot(ctx, cx, cy, 3.2, EMERALD);
    }
}

fn draw_codon_ribbon(ctx: &CanvasRenderingContext2d, area: Rect, sim: &DnaSim) {
    draw_panel_box(ctx, area, "64-Codon Translation Ribbon (HBB Exon 1)");
    let ref_seq = sim.scenario.reference();
    let qry_seq = sim.scenario.query();
    let codons = ref_seq.len() / 3;
    if codons == 0 {
        return;
    }

    let inner_x = area.x + 10.0;
    let inner_w = (area.w - 20.0).max(40.0);
    let box_w = inner_w / codons as f64;
    let box_y = area.y + 22.0;
    let box_h = (area.h - 28.0).max(20.0);

    for k in 0..codons {
        let r_tri = [ref_seq[k * 3], ref_seq[k * 3 + 1], ref_seq[k * 3 + 2]];
        let q_tri = if (k + 1) * 3 <= qry_seq.len() {
            Some([qry_seq[k * 3], qry_seq[k * 3 + 1], qry_seq[k * 3 + 2]])
        } else {
            None
        };
        let r_aa = translate_codon(r_tri).unwrap_or('?');
        let q_aa = q_tri.and_then(translate_codon).unwrap_or('-');
        let mutated = q_tri != Some(r_tri);

        let x = inner_x + k as f64 * box_w;
        ctx.set_stroke_style_str(if mutated { AMBER } else { EMERALD });
        ctx.set_line_width(if mutated { 1.8 } else { 1.0 });
        ctx.stroke_rect(x + 2.0, box_y, (box_w - 4.0).max(4.0), box_h);

        let r_str = core::str::from_utf8(&r_tri).unwrap_or("---");
        let q_str = q_tri
            .as_ref()
            .and_then(|t| core::str::from_utf8(t).ok())
            .unwrap_or("DEL");
        let cx = x + box_w * 0.5;
        ctx.set_text_align("center");
        ctx.set_font("600 10px ui-monospace, SFMono-Regular, Menlo, monospace");
        ctx.set_fill_style_str(TEXT_MAIN);
        let _ = ctx.fill_text(
            &format!("{r_str} ({})", amino_acid_3letter(r_aa)),
            cx,
            box_y + box_h * 0.42,
        );
        ctx.set_fill_style_str(if mutated { AMBER } else { CYAN });
        let _ = ctx.fill_text(
            &format!("{q_str} ({})", amino_acid_3letter(q_aa)),
            cx,
            box_y + box_h * 0.82,
        );
    }
}

// ---------------------------------------------------------------------------
// 2. 2-Compartment PK/PD Dosing + Hill E_max
// ---------------------------------------------------------------------------

fn render_pkpd(ctx: &CanvasRenderingContext2d, w: f64, h: f64, sim: &PkPdSim) {
    let tag = format!("2-Comp PK + Hill Emax · D={:.0}mg", sim.state.d_total);
    draw_header(ctx, w, sim.scenario.label(), &tag);

    let top = 32.0;
    let body_h = (h - top - 14.0).max(80.0);
    let gap = 12.0;
    let left_w = ((w - 28.0 - gap) * 0.60).max(80.0);
    let right_w = (w - 28.0 - gap - left_w).max(60.0);

    let conc_rect = Rect {
        x: 14.0,
        y: top,
        w: left_w,
        h: body_h,
    };
    let hill_rect = Rect {
        x: 14.0 + left_w + gap,
        y: top,
        w: right_w,
        h: body_h,
    };

    draw_pk_panel(ctx, conc_rect, sim);
    draw_hill_panel(ctx, hill_rect, sim);
}

fn draw_pk_panel(ctx: &CanvasRenderingContext2d, area: Rect, sim: &PkPdSim) {
    draw_panel_box(ctx, area, "Plasma C(t) [mg/L] vs. MEC / MTC");
    let plot = Rect {
        x: area.x + 36.0,
        y: area.y + 26.0,
        w: (area.w - 48.0).max(30.0),
        h: (area.h - 48.0).max(30.0),
    };
    let max_c = 10.0_f64;

    // Therapeutic window band [MEC, MTC]
    let y_effective = plot.y + plot.h * (1.0 - sim.params.mec / max_c);
    let y_toxic = plot.y + plot.h * (1.0 - sim.params.mtc / max_c);
    ctx.set_fill_style_str("rgba(0, 210, 106, 0.10)");
    ctx.fill_rect(plot.x, y_toxic, plot.w, (y_effective - y_toxic).max(0.0));

    draw_h_threshold(ctx, plot, y_effective, EMERALD, "MEC");
    draw_h_threshold(ctx, plot, y_toxic, AMBER, "MTC");

    // Dose event ticks on time axis
    for ev in &sim.schedule {
        let tx = plot.x + (ev.time_hr / HORIZON_HR) * plot.w;
        ctx.set_stroke_style_str(GRID_LINE);
        ctx.begin_path();
        ctx.move_to(tx, plot.y);
        ctx.line_to(tx, plot.y + plot.h);
        ctx.stroke();
    }

    // Plasma C(t) curve
    if !sim.history.is_empty() {
        ctx.begin_path();
        for (i, s) in sim.history.iter().enumerate() {
            let x = plot.x + (s.time_hr / HORIZON_HR).clamp(0.0, 1.0) * plot.w;
            let y = plot.y + plot.h * (1.0 - (s.conc / max_c).clamp(0.0, 1.0));
            if i == 0 {
                ctx.move_to(x, y);
            } else {
                ctx.line_to(x, y);
            }
        }
        let toxic = sim.current_conc() > sim.params.mtc;
        ctx.set_stroke_style_str(if toxic { AMBER } else { CYAN });
        ctx.set_line_width(2.2);
        ctx.stroke();

        if let Some(last) = sim.history.last() {
            let lx = plot.x + (last.time_hr / HORIZON_HR).clamp(0.0, 1.0) * plot.w;
            let ly = plot.y + plot.h * (1.0 - (last.conc / max_c).clamp(0.0, 1.0));
            draw_dot(ctx, lx, ly, 4.0, if toxic { AMBER } else { EMERALD });
        }
    }

    ctx.set_font("500 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(TEXT_MUTED);
    ctx.set_text_align("left");
    let _ = ctx.fill_text("0h", plot.x, plot.y + plot.h + 14.0);
    ctx.set_text_align("right");
    let _ = ctx.fill_text("48h", plot.x + plot.w, plot.y + plot.h + 14.0);
}

fn draw_h_threshold(ctx: &CanvasRenderingContext2d, plot: Rect, y: f64, color: &str, label: &str) {
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(plot.x, y);
    ctx.line_to(plot.x + plot.w, y);
    ctx.stroke();

    ctx.set_font("600 9px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(color);
    ctx.set_text_align("right");
    let _ = ctx.fill_text(label, plot.x - 4.0, y + 3.0);
}

fn draw_hill_panel(ctx: &CanvasRenderingContext2d, area: Rect, sim: &PkPdSim) {
    draw_panel_box(ctx, area, "Hill E_max PD Curve");
    let plot = Rect {
        x: area.x + 32.0,
        y: area.y + 26.0,
        w: (area.w - 42.0).max(30.0),
        h: (area.h - 48.0).max(30.0),
    };
    let max_c = 10.0_f64;

    // EC50 reference crosshair
    let x_ec50 = plot.x + (sim.params.ec50 / max_c) * plot.w;
    let y_half = plot.y + plot.h * 0.5;
    ctx.set_stroke_style_str(GRID_LINE);
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(x_ec50, plot.y);
    ctx.line_to(x_ec50, plot.y + plot.h);
    ctx.move_to(plot.x, y_half);
    ctx.line_to(plot.x + plot.w, y_half);
    ctx.stroke();

    // Sigmoidal Hill curve
    ctx.begin_path();
    for i in 0..=64 {
        let c = max_c * (f64::from(i) / 64.0);
        let e = hill_effect(c, &sim.params);
        let x = plot.x + (c / max_c) * plot.w;
        let y = plot.y + plot.h * (1.0 - (e / sim.params.e_max).clamp(0.0, 1.0));
        if i == 0 {
            ctx.move_to(x, y);
        } else {
            ctx.line_to(x, y);
        }
    }
    ctx.set_stroke_style_str(EMERALD);
    ctx.set_line_width(2.0);
    ctx.stroke();

    // Live operating point
    let c_now = sim.current_conc();
    let e_now = sim.current_effect();
    let px = plot.x + (c_now / max_c).clamp(0.0, 1.0) * plot.w;
    let py = plot.y + plot.h * (1.0 - (e_now / sim.params.e_max).clamp(0.0, 1.0));
    draw_dot(ctx, px, py, 4.5, AMBER);

    ctx.set_font("500 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(TEXT_MUTED);
    ctx.set_text_align("left");
    let _ = ctx.fill_text("EC50", x_ec50 + 3.0, plot.y + plot.h - 4.0);
    ctx.set_text_align("right");
    let _ = ctx.fill_text("100%", plot.x - 4.0, plot.y + 8.0);
}

// ---------------------------------------------------------------------------
// 3. Michaelis-Menten + Lineweaver-Burk Enzyme Kinetics
// ---------------------------------------------------------------------------

fn render_enzyme(ctx: &CanvasRenderingContext2d, w: f64, h: f64, sim: &EnzymeSim) {
    let tag = format!("[I]/Ki = {:.2}", sim.inhibitor_ratio());
    draw_header(ctx, w, sim.mode.label(), &tag);

    let top = 32.0;
    let body_h = (h - top - 14.0).max(80.0);
    let gap = 12.0;
    let half_w = ((w - 28.0 - gap) * 0.5).max(70.0);

    let mm_rect = Rect {
        x: 14.0,
        y: top,
        w: half_w,
        h: body_h,
    };
    let lb_rect = Rect {
        x: 14.0 + half_w + gap,
        y: top,
        w: half_w,
        h: body_h,
    };

    draw_mm_panel(ctx, mm_rect, sim);
    draw_lb_panel(ctx, lb_rect, sim);
}

fn draw_mm_panel(ctx: &CanvasRenderingContext2d, area: Rect, sim: &EnzymeSim) {
    draw_panel_box(ctx, area, "Michaelis-Menten v([S])");
    let plot = Rect {
        x: area.x + 34.0,
        y: area.y + 26.0,
        w: (area.w - 46.0).max(30.0),
        h: (area.h - 48.0).max(30.0),
    };
    let max_v = sim.params.v_max * 1.1;
    let inh = sim.inhibitor_conc();

    // Vmax asymptote
    let y_vmax = plot.y + plot.h * (1.0 - sim.params.v_max / max_v);
    draw_h_threshold(ctx, plot, y_vmax, EMERALD, "Vmax");

    // Uninhibited reference curve (Cyan)
    draw_mm_curve(ctx, plot, max_v, CYAN, |s| {
        sim.params.velocity_uninhibited(s)
    });

    // Inhibited curve (Amber)
    draw_mm_curve(ctx, plot, max_v, AMBER, |s| {
        sim.params.velocity_inhibited(s, inh, sim.mode)
    });

    // Live substrate probe dots
    let s_probe = sim.probe_substrate();
    let px = plot.x + (s_probe / MAX_SUBSTRATE_UM).clamp(0.0, 1.0) * plot.w;
    let y0 = plot.y
        + plot.h * (1.0 - (sim.params.velocity_uninhibited(s_probe) / max_v).clamp(0.0, 1.0));
    let yi = plot.y
        + plot.h
            * (1.0
                - (sim.params.velocity_inhibited(s_probe, inh, sim.mode) / max_v).clamp(0.0, 1.0));
    draw_dot(ctx, px, y0, 3.8, CYAN);
    draw_dot(ctx, px, yi, 4.2, AMBER);

    ctx.set_font("500 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(TEXT_MUTED);
    ctx.set_text_align("left");
    let _ = ctx.fill_text("[S] uM", plot.x, plot.y + plot.h + 14.0);
    ctx.set_text_align("right");
    let _ = ctx.fill_text("120", plot.x + plot.w, plot.y + plot.h + 14.0);
}

fn draw_mm_curve<F: Fn(f64) -> f64>(
    ctx: &CanvasRenderingContext2d,
    plot: Rect,
    max_v: f64,
    color: &str,
    eval: F,
) {
    ctx.begin_path();
    for i in 0..=64 {
        let s = MAX_SUBSTRATE_UM * (f64::from(i) / 64.0);
        let v = eval(s);
        let x = plot.x + (s / MAX_SUBSTRATE_UM) * plot.w;
        let y = plot.y + plot.h * (1.0 - (v / max_v).clamp(0.0, 1.0));
        if i == 0 {
            ctx.move_to(x, y);
        } else {
            ctx.line_to(x, y);
        }
    }
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(2.0);
    ctx.stroke();
}

fn draw_lb_panel(ctx: &CanvasRenderingContext2d, area: Rect, sim: &EnzymeSim) {
    draw_panel_box(ctx, area, "Lineweaver-Burk 1/v vs 1/[S]");
    let plot = Rect {
        x: area.x + 30.0,
        y: area.y + 26.0,
        w: (area.w - 40.0).max(30.0),
        h: (area.h - 48.0).max(30.0),
    };
    let x_min = -0.14_f64;
    let x_max = 0.22_f64;
    let y_max = 0.14_f64;

    let map_x = |inv_s: f64| plot.x + ((inv_s - x_min) / (x_max - x_min)) * plot.w;
    let map_y = |inv_v: f64| plot.y + plot.h * (1.0 - (inv_v / y_max).clamp(0.0, 1.0));

    // Axes at x = 0 and y = 0
    let x0 = map_x(0.0);
    ctx.set_stroke_style_str(GRID_LINE);
    ctx.set_line_width(1.2);
    ctx.begin_path();
    ctx.move_to(x0, plot.y);
    ctx.line_to(x0, plot.y + plot.h);
    ctx.move_to(plot.x, plot.y + plot.h);
    ctx.line_to(plot.x + plot.w, plot.y + plot.h);
    ctx.stroke();

    let inh = sim.inhibitor_conc();
    // Uninhibited line (Cyan), analytically clipped to y_max to preserve exact slope
    let x_int0 = -1.0 / sim.params.km;
    let slope0 = sim.params.km / sim.params.v_max;
    let y_int0 = 1.0 / sim.params.v_max;
    let x_end0 = x_max.min((y_max - y_int0) / slope0);
    draw_lb_line(
        ctx,
        map_x,
        map_y,
        x_int0.max(x_min),
        x_end0,
        CYAN,
        |inv_s| {
            sim.params
                .lineweaver_burk(inv_s, 0.0, InhibitorMode::Competitive)
        },
    );

    // Inhibited line (Amber), analytically clipped to y_max to preserve exact slope
    let km_app = sim.params.km_apparent(inh, sim.mode);
    let vmax_app = sim.params.vmax_apparent(inh, sim.mode);
    let x_int_i = -1.0 / km_app;
    let slope_i = km_app / vmax_app;
    let y_int_i = 1.0 / vmax_app;
    let x_end_i = x_max.min((y_max - y_int_i) / slope_i);
    draw_lb_line(
        ctx,
        map_x,
        map_y,
        x_int_i.max(x_min),
        x_end_i,
        AMBER,
        |inv_s| sim.params.lineweaver_burk(inv_s, inh, sim.mode),
    );

    // Highlight y-intercepts and x-intercepts
    draw_dot(ctx, x0, map_y(y_int0), 3.5, CYAN);
    draw_dot(ctx, x0, map_y(y_int_i), 3.5, AMBER);
    draw_dot(ctx, map_x(x_int0.max(x_min)), plot.y + plot.h, 3.5, CYAN);
    draw_dot(ctx, map_x(x_int_i.max(x_min)), plot.y + plot.h, 3.5, AMBER);

    ctx.set_font("500 10px ui-monospace, SFMono-Regular, Menlo, monospace");
    ctx.set_fill_style_str(TEXT_MUTED);
    ctx.set_text_align("left");
    let _ = ctx.fill_text("-1/Km", plot.x, plot.y + plot.h + 14.0);
    ctx.set_text_align("right");
    let _ = ctx.fill_text("1/[S]", plot.x + plot.w, plot.y + plot.h + 14.0);
}

fn draw_lb_line<MX: Fn(f64) -> f64, MY: Fn(f64) -> f64, F: Fn(f64) -> f64>(
    ctx: &CanvasRenderingContext2d,
    map_x: MX,
    map_y: MY,
    x_start: f64,
    x_end: f64,
    color: &str,
    eval: F,
) {
    ctx.begin_path();
    ctx.move_to(map_x(x_start), map_y(eval(x_start)));
    ctx.line_to(map_x(x_end), map_y(eval(x_end)));
    ctx.set_stroke_style_str(color);
    ctx.set_line_width(2.0);
    ctx.stroke();
}
