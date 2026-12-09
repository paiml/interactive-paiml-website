//! Pure-Rust Canvas2D 2.5D display-list builder for the Living Rack Kubernetes cutaway.
//! Strictly adheres to the Sovereign Obsidian + Amber-Gold `tokens.toml` palette.

use k8s_core::{ClusterSnapshot, NodeRackTelemetry, PodBrickTelemetry, PodPhase};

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

/// Portable Canvas2D draw primitive.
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
    StrokeCircle {
        cx: f64,
        cy: f64,
        r: f64,
        color: &'static str,
        width: f64,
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

fn pod_color(pod: &PodBrickTelemetry) -> &'static str {
    match pod.phase {
        PodPhase::Running if pod.ready => GREEN,
        PodPhase::Running | PodPhase::Pending => ACCENT,
        PodPhase::Terminating => BLUE,
        PodPhase::CrashLoopBackOff | PodPhase::Evicted | PodPhase::OomKilled => CORAL,
    }
}

fn draw_control_plane(ops: &mut Vec<DrawOp>, snap: &ClusterSnapshot, traffic_rps: f64) {
    ops.push(DrawOp::FillRect {
        x: 20.0,
        y: 12.0,
        w: 920.0,
        h: 92.0,
        color: BG_SURFACE,
    });
    ops.push(DrawOp::StrokeRect {
        x: 20.0,
        y: 12.0,
        w: 920.0,
        h: 92.0,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    // Floating Control Plane Reconciliation Ring
    let cx = 480.0;
    let cy = 58.0;
    let r = 34.0;
    ops.push(DrawOp::StrokeCircle {
        cx,
        cy,
        r,
        color: BORDER_SUBTLE,
        width: 3.0,
    });
    ops.push(DrawOp::StrokeCircle {
        cx,
        cy,
        r: r - 7.0,
        color: ACCENT,
        width: 1.5,
    });
    let hx = cx + r * snap.heartbeat_phase_rad.cos();
    let hy = cy + r * snap.heartbeat_phase_rad.sin();
    ops.push(DrawOp::FillCircle {
        cx: hx,
        cy: hy,
        r: 6.0,
        color: ACCENT,
    });

    ops.push(DrawOp::Text {
        x: 36.0,
        y: 42.0,
        size: 13.0,
        color: ACCENT,
        text: format!(
            "CONTROL PLANE // etcd rev {} // t={:.1}s",
            snap.etcd_revision, snap.sim_time_s
        ),
    });
    ops.push(DrawOp::Text {
        x: 36.0,
        y: 72.0,
        size: 12.0,
        color: TEXT_SECONDARY,
        text: format!(
            "Traffic: {traffic_rps:.0} rps | Active Flows: {}",
            snap.traffic_flows.len()
        ),
    });
    ops.push(DrawOp::Text {
        x: 560.0,
        y: 42.0,
        size: 12.0,
        color: GREEN,
        text: format!("Served Requests: {}", snap.served_requests),
    });
    let drop_col = if snap.dropped_requests > 0 {
        CORAL
    } else {
        TEXT_MUTED
    };
    ops.push(DrawOp::Text {
        x: 560.0,
        y: 72.0,
        size: 12.0,
        color: drop_col,
        text: format!("Dropped Requests: {}", snap.dropped_requests),
    });
}

fn draw_gauge(
    ops: &mut Vec<DrawOp>,
    x: f64,
    y: f64,
    h: f64,
    ratio: f64,
    color: &'static str,
    lbl: &str,
) {
    let clamped = ratio.clamp(0.0, 1.0);
    let fill_h = (clamped * h).max(3.0);
    ops.push(DrawOp::FillRect {
        x,
        y,
        w: 18.0,
        h,
        color: BG_ELEV,
    });
    ops.push(DrawOp::FillRect {
        x,
        y: y + (h - fill_h),
        w: 18.0,
        h: fill_h,
        color,
    });
    ops.push(DrawOp::StrokeRect {
        x,
        y,
        w: 18.0,
        h,
        color: BORDER_SUBTLE,
        width: 1.0,
    });
    ops.push(DrawOp::Text {
        x: x - 1.0,
        y: y + h + 14.0,
        size: 9.0,
        color: TEXT_MUTED,
        text: lbl.to_string(),
    });
}

fn draw_node_chassis(
    ops: &mut Vec<DrawOp>,
    idx: usize,
    node: &NodeRackTelemetry,
    pods: &[&PodBrickTelemetry],
    flow_targets: &[&str],
) {
    let x = 20.0 + (idx as f64) * 314.0;
    let y = 128.0;
    let w = 292.0;
    let h = 296.0;
    // 2.5D bevel depth offset
    ops.push(DrawOp::FillRect {
        x: x + 6.0,
        y: y + 6.0,
        w,
        h,
        color: BG_ELEV,
    });
    ops.push(DrawOp::FillRect {
        x,
        y,
        w,
        h,
        color: BG_SURFACE,
    });
    let frame_col = if node.memory_pressure {
        CORAL
    } else {
        BORDER_SUBTLE
    };
    ops.push(DrawOp::StrokeRect {
        x,
        y,
        w,
        h,
        color: frame_col,
        width: 1.8,
    });
    ops.push(DrawOp::Text {
        x: x + 12.0,
        y: y + 22.0,
        size: 12.0,
        color: ACCENT,
        text: format!(
            "{}  CPU:{:.0}% RAM:{:.0}%",
            node.name,
            node.cpu_ratio * 100.0,
            node.mem_ratio * 100.0
        ),
    });

    // Twin CPU/RAM/GPU glass water-level gauges on right edge of chassis
    let ram_col = if node.mem_ratio > 0.85 { CORAL } else { GREEN };
    draw_gauge(
        ops,
        x + w - 74.0,
        y + 40.0,
        224.0,
        node.cpu_ratio,
        BLUE,
        "CPU",
    );
    draw_gauge(
        ops,
        x + w - 50.0,
        y + 40.0,
        224.0,
        node.mem_ratio,
        ram_col,
        "RAM",
    );
    draw_gauge(
        ops,
        x + w - 26.0,
        y + 40.0,
        224.0,
        node.gpu_ratio,
        ACCENT,
        "GPU",
    );

    // Chamfered Pod Tetris bricks stacked bottom-up inside rack bay
    let mut cur_y = y + h - 18.0;
    for pod in pods.iter().take(6) {
        let brick_h = 34.0;
        cur_y -= brick_h + 6.0;
        let col = pod_color(pod);
        ops.push(DrawOp::FillRect {
            x: x + 14.0,
            y: cur_y,
            w: 192.0,
            h: brick_h,
            color: BG_ELEV,
        });
        ops.push(DrawOp::StrokeRect {
            x: x + 14.0,
            y: cur_y,
            w: 192.0,
            h: brick_h,
            color: col,
            width: 2.0,
        });
        // Coral OOMKill/CrashLoop shockwave ring
        if pod.phase == PodPhase::CrashLoopBackOff {
            ops.push(DrawOp::StrokeCircle {
                cx: x + 188.0,
                cy: cur_y + 17.0,
                r: 12.0,
                color: CORAL,
                width: 2.0,
            });
        }
        // Blue traffic ribbon from Control Plane Ring into ready pod
        if flow_targets.contains(&pod.name.as_str()) {
            ops.push(DrawOp::Line {
                x1: 480.0,
                y1: 94.0,
                x2: x + 110.0,
                y2: cur_y,
                color: BLUE,
                width: 1.4,
            });
        }
        let short: String = pod.name.chars().take(15).collect();
        ops.push(DrawOp::Text {
            x: x + 22.0,
            y: cur_y + 14.0,
            size: 10.5,
            color: col,
            text: format!("{short} v{}", pod.image_rev),
        });
        ops.push(DrawOp::Text {
            x: x + 22.0,
            y: cur_y + 28.0,
            size: 9.5,
            color: TEXT_SECONDARY,
            text: format!(
                "{:?} {}m {}Mi r={}",
                pod.phase, pod.cpu_milli, pod.mem_mib, pod.restarts
            ),
        });
    }
}

fn draw_footer_dock(ops: &mut Vec<DrawOp>, snap: &ClusterSnapshot) {
    ops.push(DrawOp::FillRect {
        x: 20.0,
        y: 444.0,
        w: 920.0,
        h: 82.0,
        color: BG_SURFACE,
    });
    ops.push(DrawOp::StrokeRect {
        x: 20.0,
        y: 444.0,
        w: 920.0,
        h: 82.0,
        color: BORDER_SUBTLE,
        width: 1.5,
    });
    let pending: Vec<&PodBrickTelemetry> = snap.pods.iter().filter(|p| p.node.is_none()).collect();
    let pend_col = if pending.is_empty() { GREEN } else { ACCENT };
    let pend_text = if pending.is_empty() {
        "Scheduler Queue: 0 unschedulable pending pods".to_string()
    } else {
        format!(
            "UNSCHEDULABLE PENDING ({}): {}",
            pending.len(),
            pending[0].name
        )
    };
    ops.push(DrawOp::Text {
        x: 36.0,
        y: 472.0,
        size: 12.0,
        color: pend_col,
        text: pend_text,
    });

    if let Some(ev) = snap.recent_shockwaves.last() {
        let clip: String = ev.detail.chars().take(64).collect();
        ops.push(DrawOp::Text {
            x: 36.0,
            y: 504.0,
            size: 12.0,
            color: CORAL,
            text: format!(
                "SHOCKWAVE [{} @ {:.1}s] {}: {clip}",
                ev.kind, ev.at_s, ev.subject
            ),
        });
    } else {
        ops.push(DrawOp::Text {
            x: 36.0,
            y: 504.0,
            size: 12.0,
            color: TEXT_MUTED,
            text: "Cluster Control Loop: steady-state reconciliation healthy".into(),
        });
    }
}

/// Build the Living Rack 2.5D Kubernetes Canvas2D display list.
#[must_use]
pub fn build_k8s_scene(snap: &ClusterSnapshot, traffic_rps: f64) -> Vec<DrawOp> {
    let mut ops = Vec::with_capacity(96);
    ops.push(DrawOp::FillRect {
        x: 0.0,
        y: 0.0,
        w: STAGE_W,
        h: STAGE_H,
        color: BG_GROUND,
    });
    draw_control_plane(&mut ops, snap, traffic_rps);
    let flow_targets: Vec<&str> = snap
        .traffic_flows
        .iter()
        .map(|f| f.target_pod.as_str())
        .collect();
    for (idx, node) in snap.nodes.iter().take(3).enumerate() {
        let node_pods: Vec<&PodBrickTelemetry> = snap
            .pods
            .iter()
            .filter(|p| p.node.as_deref() == Some(node.name.as_str()))
            .collect();
        draw_node_chassis(&mut ops, idx, node, &node_pods, &flow_targets);
    }
    draw_footer_dock(&mut ops, snap);
    ops
}
