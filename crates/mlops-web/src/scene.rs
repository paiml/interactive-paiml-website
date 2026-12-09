//! Pure-Rust Canvas2D display-list builder for the GPU Silicon & Memory Theater.
//! Strictly adheres to the Sovereign Obsidian + Amber-Gold `tokens.toml` palette.

use mlops_core::{
    DistributedPlanReport, GpuTheaterSnapshot, InferenceRooflineReport, TrainingVramReport,
};

pub const BG_GROUND: &str = "#0a0a0a";
pub const BG_SURFACE: &str = "#101010";
pub const BG_ELEV: &str = "#161616";
pub const BORDER_SUBTLE: &str = "#2e2b24";
pub const TEXT_PRIMARY: &str = "#ebe7dd";
pub const TEXT_SECONDARY: &str = "#c4bfb3";
pub const TEXT_MUTED: &str = "#9a958a";
pub const ACCENT: &str = "#ffb000";
pub const GREEN: &str = "#6bd968";
pub const BLUE: &str = "#7cc4ff";
pub const CORAL: &str = "#ff5d3b";

pub const STAGE_W: f64 = 960.0;
pub const STAGE_H: f64 = 540.0;

#[derive(Clone, Debug, PartialEq)]
pub enum DrawOp {
    FillRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        color: &'static str,
    },
    StrokeRect {
        x: f64,
        y: f64,
        w: f64,
        h: f64,
        color: &'static str,
        width: f64,
    },
    FillCircle {
        cx: f64,
        cy: f64,
        r: f64,
        color: &'static str,
    },
    Line {
        x1: f64,
        y1: f64,
        x2: f64,
        y2: f64,
        color: &'static str,
        width: f64,
    },
    Text {
        x: f64,
        y: f64,
        size: f64,
        color: &'static str,
        text: String,
    },
}

// Tower glass column, shared by the HBM drawing steps.
const TOWER_X: f64 = 44.0;
const TOWER_Y: f64 = 110.0;
const TOWER_W: f64 = 156.0;
const TOWER_H: f64 = 330.0;

fn draw_hbm_tower(
    ops: &mut Vec<DrawOp>,
    snap: &GpuTheaterSnapshot,
    tr: &TrainingVramReport,
    gpu_vram_gib: f64,
    damped_hbm: [f64; 4],
) {
    ops.push(DrawOp::FillRect {
        x: 20.0,
        y: 56.0,
        w: 360.0,
        h: 468.0,
        color: BG_SURFACE,
    });
    let frame_col = if snap.is_oom { CORAL } else { BORDER_SUBTLE };
    ops.push(DrawOp::StrokeRect {
        x: 20.0,
        y: 56.0,
        w: 360.0,
        h: 468.0,
        color: frame_col,
        width: 1.8,
    });
    ops.push(DrawOp::Text {
        x: 34.0,
        y: 78.0,
        size: 12.0,
        color: ACCENT,
        text: format!(
            "HBM TOWER // {:.1} / {:.1} GiB ({})",
            tr.total_gib,
            gpu_vram_gib,
            if snap.is_oom { "OOM SHATTER" } else { "FITS" }
        ),
    });

    ops.push(DrawOp::FillRect {
        x: TOWER_X,
        y: TOWER_Y,
        w: TOWER_W,
        h: TOWER_H,
        color: BG_ELEV,
    });

    let scale_max = snap.hbm_total_ratio.max(1.15);
    let cap_y = TOWER_Y + TOWER_H - (1.0 / scale_max) * TOWER_H;
    draw_hbm_strata(ops, scale_max, gpu_vram_gib, damped_hbm);

    draw_hbm_ceiling(ops, snap.is_oom, cap_y);
    ops.push(DrawOp::StrokeRect {
        x: TOWER_X,
        y: TOWER_Y,
        w: TOWER_W,
        h: TOWER_H,
        color: frame_col,
        width: 1.5,
    });
    draw_hbm_footer(ops, tr, gpu_vram_gib);
}

fn draw_hbm_strata(ops: &mut Vec<DrawOp>, scale_max: f64, gpu_vram_gib: f64, damped_hbm: [f64; 4]) {
    let strata: [(&str, f64, &'static str); 4] = [
        ("Weights", damped_hbm[0], ACCENT),
        ("Opt+Grad", damped_hbm[1], BLUE),
        ("Act+Logit", damped_hbm[2], GREEN),
        ("Workspace", damped_hbm[3], TEXT_MUTED),
    ];
    let mut cur_y = TOWER_Y + TOWER_H;
    for (idx, (name, ratio, col)) in strata.iter().enumerate() {
        let seg_h = ((*ratio / scale_max) * TOWER_H).clamp(0.0, cur_y - TOWER_Y);
        if seg_h >= 2.0 {
            cur_y -= seg_h;
            ops.push(DrawOp::FillRect {
                x: TOWER_X + 3.0,
                y: cur_y,
                w: TOWER_W - 6.0,
                h: seg_h,
                color: col,
            });
        }
        let ly = 138.0 + (idx as f64) * 58.0;
        ops.push(DrawOp::FillRect {
            x: 214.0,
            y: ly - 10.0,
            w: 12.0,
            h: 12.0,
            color: col,
        });
        ops.push(DrawOp::Text {
            x: 232.0,
            y: ly,
            size: 11.5,
            color: TEXT_PRIMARY,
            text: format!("{name}: {:.1} GiB", ratio * gpu_vram_gib),
        });
        ops.push(DrawOp::Text {
            x: 232.0,
            y: ly + 17.0,
            size: 11.5,
            color: TEXT_MUTED,
            text: format!("{:.0}% of HBM", ratio * 100.0),
        });
    }
}

fn draw_hbm_ceiling(ops: &mut Vec<DrawOp>, is_oom: bool, cap_y: f64) {
    // Horizontal GPU HBM ceiling line + OOM shatter cracks
    ops.push(DrawOp::Line {
        x1: TOWER_X - 8.0,
        y1: cap_y,
        x2: TOWER_X + TOWER_W + 8.0,
        y2: cap_y,
        color: if is_oom { CORAL } else { GREEN },
        width: 2.2,
    });
    if is_oom {
        ops.push(DrawOp::Line {
            x1: TOWER_X + 18.0,
            y1: TOWER_Y + 14.0,
            x2: TOWER_X + 78.0,
            y2: cap_y,
            color: CORAL,
            width: 2.0,
        });
        ops.push(DrawOp::Line {
            x1: TOWER_X + 132.0,
            y1: TOWER_Y + 8.0,
            x2: TOWER_X + 78.0,
            y2: cap_y,
            color: CORAL,
            width: 2.0,
        });
    }
}

fn draw_hbm_footer(ops: &mut Vec<DrawOp>, tr: &TrainingVramReport, gpu_vram_gib: f64) {
    ops.push(DrawOp::Text {
        x: 34.0,
        y: 472.0,
        size: 11.5,
        color: TEXT_SECONDARY,
        text: format!(
            "Vocab Logits Peak: {:.2} GiB | Trainable: {:.3}B",
            tr.vocab_logits_gib,
            tr.trainable_params / 1e9
        ),
    });
    ops.push(DrawOp::Text {
        x: 34.0,
        y: 498.0,
        size: 11.5,
        color: TEXT_MUTED,
        text: format!("Headroom: {:+.1} GiB", gpu_vram_gib - tr.total_gib),
    });
}

fn draw_sm_grid(ops: &mut Vec<DrawOp>, snap: &GpuTheaterSnapshot, anim_t: f64) {
    ops.push(DrawOp::FillRect {
        x: 396.0,
        y: 56.0,
        w: 544.0,
        h: 132.0,
        color: BG_SURFACE,
    });
    ops.push(DrawOp::StrokeRect {
        x: 396.0,
        y: 56.0,
        w: 544.0,
        h: 132.0,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    ops.push(DrawOp::Text {
        x: 412.0,
        y: 78.0,
        size: 12.0,
        color: ACCENT,
        text: format!(
            "SM COMPUTE GRID // Utilization {:.0}% // {:.1} TFLOPS",
            snap.sm_utilization * 100.0,
            snap.roofline_achieved_tflops
        ),
    });
    let total_tiles = 32usize;
    let active_tiles =
        ((snap.sm_utilization * total_tiles as f64).round() as usize).clamp(1, total_tiles);
    let pulse = (anim_t * 6.0) as usize % total_tiles;
    for i in 0..total_tiles {
        let col = i % 16;
        let row = i / 16;
        let tx = 412.0 + (col as f64) * 32.0;
        let ty = 94.0 + (row as f64) * 38.0;
        let fill = if i == pulse && i < active_tiles {
            ACCENT
        } else if i < active_tiles {
            GREEN
        } else {
            BG_ELEV
        };
        ops.push(DrawOp::FillRect {
            x: tx,
            y: ty,
            w: 24.0,
            h: 28.0,
            color: fill,
        });
        ops.push(DrawOp::StrokeRect {
            x: tx,
            y: ty,
            w: 24.0,
            h: 28.0,
            color: BORDER_SUBTLE,
            width: 1.0,
        });
    }
}

fn draw_roofline(ops: &mut Vec<DrawOp>, snap: &GpuTheaterSnapshot, inf: &InferenceRooflineReport) {
    ops.push(DrawOp::FillRect {
        x: 396.0,
        y: 204.0,
        w: 544.0,
        h: 178.0,
        color: BG_SURFACE,
    });
    ops.push(DrawOp::StrokeRect {
        x: 396.0,
        y: 204.0,
        w: 544.0,
        h: 178.0,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    ops.push(DrawOp::Text {
        x: 412.0,
        y: 226.0,
        size: 12.0,
        color: ACCENT,
        text: format!(
            "ROOFLINE GLIDER // Ridge I*={:.0} F/B // KV={:.2} GiB",
            snap.roofline_ridge_flops_per_byte, inf.kv_cache_gib
        ),
    });

    let gx = 418.0;
    let gy = 244.0;
    let gw = 300.0;
    let gh = 112.0;
    let ridge_x = gx + gw * 0.52;
    // Axes
    ops.push(DrawOp::Line {
        x1: gx,
        y1: gy + gh,
        x2: gx + gw,
        y2: gy + gh,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    ops.push(DrawOp::Line {
        x1: gx,
        y1: gy,
        x2: gx,
        y2: gy + gh,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    // Roofline ramp + plateau
    ops.push(DrawOp::Line {
        x1: gx,
        y1: gy + gh,
        x2: ridge_x,
        y2: gy + 12.0,
        color: ACCENT,
        width: 2.5,
    });
    ops.push(DrawOp::Line {
        x1: ridge_x,
        y1: gy + 12.0,
        x2: gx + gw,
        y2: gy + 12.0,
        color: ACCENT,
        width: 2.5,
    });
    // Decode operating orb (HBM-BW bound on ramp)
    let ratio = (snap.roofline_ai_flops_per_byte / snap.roofline_ridge_flops_per_byte.max(1.0))
        .clamp(0.05, 1.8);
    let orb_x = gx + (ratio * 0.52).min(0.95) * gw;
    let orb_y = gy + gh - ratio.min(1.0) * (gh - 12.0);
    ops.push(DrawOp::FillCircle {
        cx: orb_x,
        cy: orb_y,
        r: 7.0,
        color: BLUE,
    });
    // Prefill operating orb (compute-bound plateau)
    ops.push(DrawOp::FillCircle {
        cx: gx + gw * 0.84,
        cy: gy + 12.0,
        r: 6.5,
        color: GREEN,
    });

    ops.push(DrawOp::Text {
        x: 734.0,
        y: 266.0,
        size: 11.5,
        color: GREEN,
        text: format!("TTFT: {:.1} ms", inf.ttft_ms),
    });
    ops.push(DrawOp::Text {
        x: 734.0,
        y: 292.0,
        size: 11.5,
        color: BLUE,
        text: format!("TPOT: {:.2} ms", inf.tpot_ms),
    });
    ops.push(DrawOp::Text {
        x: 734.0,
        y: 318.0,
        size: 11.5,
        color: TEXT_PRIMARY,
        text: format!("Decode: {:.1} tok/s", inf.decode_tok_per_s),
    });
    ops.push(DrawOp::Text {
        x: 734.0,
        y: 344.0,
        size: 11.5,
        color: TEXT_MUTED,
        text: format!("I_dec={:.1} F/B", inf.decode_intensity),
    });
}

fn draw_pipeline_wave(
    ops: &mut Vec<DrawOp>,
    snap: &GpuTheaterSnapshot,
    dist: &DistributedPlanReport,
) {
    ops.push(DrawOp::FillRect {
        x: 396.0,
        y: 398.0,
        w: 544.0,
        h: 126.0,
        color: BG_SURFACE,
    });
    ops.push(DrawOp::StrokeRect {
        x: 396.0,
        y: 398.0,
        w: 544.0,
        h: 126.0,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    ops.push(DrawOp::Text {
        x: 412.0,
        y: 420.0,
        size: 12.0,
        color: ACCENT,
        text: format!(
            "DISTRIBUTED 1F1B WAVE // World={} GPUs // Bubble {:.0}% // MFU {:.0}%",
            dist.world_size,
            snap.pipeline_bubble_fraction * 100.0,
            dist.estimated_mfu * 100.0
        ),
    });
    let slots = 16usize;
    let bubble_slots = ((snap.pipeline_bubble_fraction * slots as f64).round() as usize).min(slots);
    for i in 0..slots {
        let sx = 412.0 + (i as f64) * 32.0;
        let col = if i < bubble_slots {
            CORAL
        } else if i % 2 == 0 {
            GREEN
        } else {
            BLUE
        };
        ops.push(DrawOp::FillRect {
            x: sx,
            y: 440.0,
            w: 24.0,
            h: 32.0,
            color: col,
        });
    }
    ops.push(DrawOp::Text {
        x: 412.0,
        y: 500.0,
        size: 11.5,
        color: TEXT_SECONDARY,
        text: format!(
            "Per-GPU VRAM: {:.1} GiB | Comm/Step: {:.2} GB | Fits Cluster: {}",
            dist.per_gpu_vram_gib,
            dist.collective_comm_gb_per_step,
            if dist.fits_per_gpu { "YES" } else { "NO" }
        ),
    });
}

/// Build the full GPU Silicon & Memory Theater Canvas2D display list.
#[must_use]
#[allow(clippy::too_many_arguments)]
pub fn build_mlops_scene(
    snap: &GpuTheaterSnapshot,
    tr: &TrainingVramReport,
    inf: &InferenceRooflineReport,
    dist: &DistributedPlanReport,
    header_title: &str,
    gpu_vram_gib: f64,
    damped_hbm: [f64; 4],
    anim_t: f64,
) -> Vec<DrawOp> {
    let mut ops = Vec::with_capacity(110);
    ops.push(DrawOp::FillRect {
        x: 0.0,
        y: 0.0,
        w: STAGE_W,
        h: STAGE_H,
        color: BG_GROUND,
    });
    ops.push(DrawOp::FillRect {
        x: 20.0,
        y: 12.0,
        w: 920.0,
        h: 34.0,
        color: BG_SURFACE,
    });
    ops.push(DrawOp::StrokeRect {
        x: 20.0,
        y: 12.0,
        w: 920.0,
        h: 34.0,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    ops.push(DrawOp::Text {
        x: 34.0,
        y: 34.0,
        size: 13.0,
        color: ACCENT,
        text: header_title.to_string(),
    });
    draw_hbm_tower(&mut ops, snap, tr, gpu_vram_gib, damped_hbm);
    draw_sm_grid(&mut ops, snap, anim_t);
    draw_roofline(&mut ops, snap, inf);
    draw_pipeline_wave(&mut ops, snap, dist);
    ops
}
