//! Pure-Rust Canvas2D display-list builder for the Glass Kernel cutaway.
//! Strictly adheres to the Sovereign Obsidian + Amber-Gold `tokens.toml` palette.

use std::f64::consts::TAU;
use webos_core::{KernelSnapshot, PidTelemetry, PipeTelemetry, ProcState};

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

/// Logical 16:9 canvas dimensions matching static prerendered `<canvas width="960" height="540">`.
pub const STAGE_W: f64 = 960.0;
pub const STAGE_H: f64 = 540.0;

/// Portable Canvas2D draw operation generated in pure Rust and tested on host.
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
    Polygon {
        pts: Vec<(f64, f64)>,
        fill: &'static str,
        stroke: &'static str,
        width: f64,
    },
    Text {
        x: f64,
        y: f64,
        size: f64,
        color: &'static str,
        text: String,
    },
    CenteredText {
        x: f64,
        y: f64,
        size: f64,
        color: &'static str,
        text: String,
    },
}

fn hex_points(cx: f64, cy: f64, r: f64) -> Vec<(f64, f64)> {
    (0..6)
        .map(|i| {
            let a = (i as f64) * TAU / 6.0 - TAU / 12.0;
            (cx + r * a.cos(), cy + r * a.sin())
        })
        .collect()
}

fn pid_color(state: ProcState) -> &'static str {
    match state {
        ProcState::Running => GREEN,
        ProcState::BlockedRead(_) | ProcState::BlockedWrite(_) => BLUE,
        ProcState::Exited(_) => ACCENT,
        ProcState::Zombie(_) | ProcState::Killed => CORAL,
    }
}

fn draw_panel(ops: &mut Vec<DrawOp>, x: f64, y: f64, w: f64, h: f64, title: &str) {
    ops.push(DrawOp::FillRect {
        x,
        y,
        w,
        h,
        color: BG_SURFACE,
    });
    ops.push(DrawOp::StrokeRect {
        x,
        y,
        w,
        h,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    ops.push(DrawOp::Text {
        x: x + 14.0,
        y: y + 22.0,
        size: 12.0,
        color: ACCENT,
        text: title.to_string(),
    });
}

fn draw_pid_tree(ops: &mut Vec<DrawOp>, pids: &[PidTelemetry], anim_t: f64) {
    draw_panel(ops, 20.0, 56.0, 450.0, 224.0, "PROCESS HEX TREE (PIDs)");
    let visible: Vec<&PidTelemetry> = pids.iter().take(6).collect();
    let base_y = 144.0;
    for (idx, proc) in visible.iter().enumerate() {
        let col = idx % 3;
        let row = idx / 3;
        let cx = 102.0 + (col as f64) * 144.0;
        let cy = base_y + (row as f64) * 84.0 + (anim_t * 2.0 + idx as f64).sin() * 2.0;
        if col > 0 {
            ops.push(DrawOp::Line {
                x1: cx - 108.0,
                y1: cy,
                x2: cx - 34.0,
                y2: cy,
                color: BORDER_SUBTLE,
                width: 2.0,
            });
        }
        let stroke = pid_color(proc.state);
        ops.push(DrawOp::Polygon {
            pts: hex_points(cx, cy, 30.0),
            fill: BG_ELEV,
            stroke,
            width: 2.2,
        });
        ops.push(DrawOp::CenteredText {
            x: cx,
            y: cy - 3.0,
            size: 12.0,
            color: stroke,
            text: format!("P{}", proc.pid),
        });
        let short_name: String = proc.name.chars().take(7).collect();
        ops.push(DrawOp::CenteredText {
            x: cx,
            y: cy + 13.0,
            size: 11.5,
            color: TEXT_PRIMARY,
            text: short_name,
        });
    }
}

fn draw_pipes(ops: &mut Vec<DrawOp>, pipes: &[PipeTelemetry], anim_t: f64) {
    draw_panel(
        ops,
        490.0,
        56.0,
        450.0,
        224.0,
        "4 KB GLASS PIPE RING-BUFFERS",
    );
    if pipes.is_empty() {
        ops.push(DrawOp::Text {
            x: 508.0,
            y: 120.0,
            size: 12.0,
            color: TEXT_MUTED,
            text: "No active pipes. Run a pipeline (cat | grep | wc).".into(),
        });
        return;
    }
    for (idx, pipe) in pipes.iter().take(4).enumerate() {
        let y = 96.0 + (idx as f64) * 44.0;
        let fill_w = (pipe.fill_ratio.clamp(0.0, 1.0) * 280.0).max(6.0);
        let pipe_color = if pipe.sigpipe_delivered { CORAL } else { BLUE };
        ops.push(DrawOp::FillRect {
            x: 508.0,
            y,
            w: 280.0,
            h: 22.0,
            color: BG_ELEV,
        });
        ops.push(DrawOp::FillRect {
            x: 508.0,
            y,
            w: fill_w,
            h: 22.0,
            color: pipe_color,
        });
        ops.push(DrawOp::StrokeRect {
            x: 508.0,
            y,
            w: 280.0,
            h: 22.0,
            color: BORDER_SUBTLE,
            width: 1.5,
        });
        let phase = (anim_t * 90.0 + (idx as f64) * 45.0) % 260.0;
        ops.push(DrawOp::FillCircle {
            cx: 518.0 + phase,
            cy: y + 11.0,
            r: 4.5,
            color: ACCENT,
        });
        let tag = if pipe.sigpipe_delivered {
            format!("pipe#{} SIGPIPE", pipe.id)
        } else {
            format!("pipe#{} {}B", pipe.id, pipe.total_bytes_passed)
        };
        ops.push(DrawOp::Text {
            x: 798.0,
            y: y + 15.0,
            size: 11.5,
            color: TEXT_SECONDARY,
            text: tag,
        });
    }
}

fn draw_zram_and_vfs(ops: &mut Vec<DrawOp>, snap: &KernelSnapshot) {
    draw_panel(
        ops,
        20.0,
        298.0,
        450.0,
        222.0,
        "VFS PAGE CACHE -> SIMULATED ZRAM SLAB",
    );
    let cache_w = (snap.page_cache_hit_ratio.clamp(0.0, 1.0) * 380.0).max(8.0);
    ops.push(DrawOp::Text {
        x: 38.0,
        y: 344.0,
        size: 11.5,
        color: TEXT_SECONDARY,
        text: format!(
            "Page Cache Hit Ratio: {:.0}%",
            snap.page_cache_hit_ratio * 100.0
        ),
    });
    ops.push(DrawOp::FillRect {
        x: 38.0,
        y: 354.0,
        w: 380.0,
        h: 20.0,
        color: BG_ELEV,
    });
    ops.push(DrawOp::FillRect {
        x: 38.0,
        y: 354.0,
        w: cache_w,
        h: 20.0,
        color: BLUE,
    });

    let comp = snap.zram_compression_ratio.max(1.0);
    let slab_w = (380.0 / comp).clamp(40.0, 380.0);
    ops.push(DrawOp::Text {
        x: 38.0,
        y: 412.0,
        size: 11.5,
        color: TEXT_SECONDARY,
        text: format!("Simulated ZRAM Compression: {:.2}x", comp),
    });
    ops.push(DrawOp::FillRect {
        x: 38.0,
        y: 422.0,
        w: 380.0,
        h: 26.0,
        color: BG_ELEV,
    });
    ops.push(DrawOp::FillRect {
        x: 38.0,
        y: 422.0,
        w: slab_w,
        h: 26.0,
        color: GREEN,
    });
    ops.push(DrawOp::StrokeRect {
        x: 38.0,
        y: 422.0,
        w: 380.0,
        h: 26.0,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    ops.push(DrawOp::Text {
        x: 38.0,
        y: 484.0,
        size: 11.5,
        color: TEXT_MUTED,
        text: format!("Deterministic Tick: {}", snap.sim_tick),
    });
}

fn draw_cgroup_and_reaper(ops: &mut Vec<DrawOp>, snap: &KernelSnapshot) {
    draw_panel(
        ops,
        490.0,
        298.0,
        450.0,
        222.0,
        "CGROUP v2 + REAPER WATCHDOG",
    );
    draw_memory_pressure(ops, snap);
    draw_watchdog_status(ops, snap);
}

fn draw_memory_pressure(ops: &mut Vec<DrawOp>, snap: &KernelSnapshot) {
    let mem_pct = (snap.cgroup_mem_ratio * 100.0).clamp(0.0, 100.0);
    let mem_w = (mem_pct / 100.0 * 380.0).max(6.0);
    let mem_color = if snap.oom_kills > 0 || mem_pct > 80.0 {
        CORAL
    } else {
        GREEN
    };
    ops.push(DrawOp::Text {
        x: 508.0,
        y: 344.0,
        size: 11.5,
        color: TEXT_SECONDARY,
        text: format!("Cgroup Memory Pressure: {mem_pct:.1}% (cap 4 MiB)"),
    });
    ops.push(DrawOp::FillRect {
        x: 508.0,
        y: 354.0,
        w: 380.0,
        h: 22.0,
        color: BG_ELEV,
    });
    ops.push(DrawOp::FillRect {
        x: 508.0,
        y: 354.0,
        w: mem_w,
        h: 22.0,
        color: mem_color,
    });
}

fn draw_watchdog_status(ops: &mut Vec<DrawOp>, snap: &KernelSnapshot) {
    let status_color = if snap.last_fault.is_some() {
        CORAL
    } else if snap.last_signal.is_some() {
        ACCENT
    } else {
        GREEN
    };
    let fault_str = match (&snap.last_fault, &snap.last_signal) {
        (Some(f), _) => format!("FAULT: {f:?}"),
        (None, Some(sig)) => format!("SIGNAL: {sig}"),
        (None, None) => "SANDBOX: NOMINAL".into(),
    };
    ops.push(DrawOp::FillRect {
        x: 508.0,
        y: 398.0,
        w: 380.0,
        h: 40.0,
        color: BG_ELEV,
    });
    ops.push(DrawOp::StrokeRect {
        x: 508.0,
        y: 398.0,
        w: 380.0,
        h: 40.0,
        color: status_color,
        width: 2.0,
    });
    ops.push(DrawOp::Text {
        x: 522.0,
        y: 423.0,
        size: 13.0,
        color: status_color,
        text: fault_str,
    });
    ops.push(DrawOp::Text {
        x: 508.0,
        y: 472.0,
        size: 12.0,
        color: TEXT_PRIMARY,
        text: format!(
            "OOMKills: {}  |  Reaped Zombies: {}  |  Active PIDs: {}",
            snap.oom_kills,
            snap.reaped_zombies,
            snap.active_pids.len()
        ),
    });
}

/// Build the full Glass Kernel Canvas2D display list for a frame.
#[must_use]
pub fn build_webos_scene(snap: &KernelSnapshot, anim_t: f64, last_cmd: &str) -> Vec<DrawOp> {
    let mut ops = Vec::with_capacity(64);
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
    let cmd_clip: String = last_cmd.chars().take(68).collect();
    ops.push(DrawOp::Text {
        x: 34.0,
        y: 34.0,
        size: 13.0,
        color: ACCENT,
        text: format!("GLASS KERNEL $ {cmd_clip}"),
    });
    draw_pid_tree(&mut ops, &snap.active_pids, anim_t);
    draw_pipes(&mut ops, &snap.pipe_fills, anim_t);
    draw_zram_and_vfs(&mut ops, snap);
    draw_cgroup_and_reaper(&mut ops, snap);
    ops
}
