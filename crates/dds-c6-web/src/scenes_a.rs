//! Course 6 WebGL2 scene builders (Part A: Sims S01–S06).
//!
//! 1. `c6-proposal-shells` (S01 · 1.1.2)
//! 2. `c6-permission-lattice` (S02 · 1.1.4)
//! 3. `c6-context-knee` (S03 · 1.2.2)
//! 4. `c6-stage-hold-dag` (S04 · 1.3.2)
//! 5. `c6-gate-detection-surface` (S05 · 2.1.2)
//! 6. `c6-score-vs-comply` (S06 · 2.1.4)

use std::f32::consts::TAU;

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
    push_terrain_quad,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, CORAL, EMERALD,
    TEXT_PRIMARY,
};
use crate::models::{
    se_threshold_crossing, C6QueryCache, PermDecision, ShellVerdict, N_GRID, R_LOG_GRID, SCAN_GRID,
};

/// Shared runtime animation & parameter state passed into each C6 scene builder.
#[derive(Clone, Debug)]
pub struct SceneParams {
    pub time_sec: f32,
    pub scenario_idx: u8,
    pub swap_shells: bool,
    pub flip_allow: bool,
    pub fail_day: u8,
    pub gate_margin: f32,
    pub progress: Option<f32>,
    pub height: Option<f32>,
}

impl Default for SceneParams {
    fn default() -> Self {
        Self {
            time_sec: 0.0,
            scenario_idx: 0,
            swap_shells: false,
            flip_allow: false,
            fail_day: 7,
            gate_margin: 0.05,
            progress: None,
            height: None,
        }
    }
}

/// Configurable S03 target SE threshold selected by `scenario_idx`.
#[must_use]
pub const fn context_target_se(scenario_idx: u8) -> f32 {
    const TARGETS: [f32; 4] = [0.08, 0.06, 0.10, 0.12];
    TARGETS[(scenario_idx % 4) as usize]
}

fn proposal_shell_ring(
    idx: usize,
    frac: f32,
    prob: f32,
    verdict: ShellVerdict,
) -> (f32, f32, [f32; 3], f32) {
    match verdict {
        ShellVerdict::DroppedTool => (2.95, 0.25 + (idx % 5) as f32 * 0.14, CORAL, 0.065),
        ShellVerdict::DroppedContext => (2.15, 0.35 + (idx % 6) as f32 * 0.16, AMBER, 0.065),
        ShellVerdict::DroppedGate => (
            1.35,
            0.55 + (idx % 7) as f32 * 0.18,
            lerp_rgb(AMBER, CORAL, 0.5),
            0.065,
        ),
        ShellVerdict::Survived => (
            0.62 + (idx % 3) as f32 * 0.10,
            0.45 + frac * 2.1,
            lerp_rgb(BLUE, EMERALD, prob),
            0.085,
        ),
    }
}

/// S01 (`c6-proposal-shells`): Helix of proposals entering 3 concentric harness filter shells.
pub fn build_proposal_shells(cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.8, 0.65);
    let items = &cache.proposals;
    let radii = [2.65_f32, 1.85, 1.10];
    let shell_cols = [BLUE, AMBER, CORAL];

    for i in 0..3 {
        let (r, c) = (radii[i], shell_cols[i]);
        for h_i in 0..4 {
            let y = 0.35 + (h_i as f32) * 0.65;
            push_ring(
                batch,
                Vec3::new(0.0, y, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
                r,
                36,
                [c[0], c[1], c[2], 0.78],
            );
        }
        push_sphere_lit(batch, Vec3::new(0.0, 1.30, 0.0), r * 0.44, 10, 14, c, 0.08);
    }
    push_sphere_lit(batch, Vec3::new(0.0, 1.30, 0.0), 0.32, 12, 16, EMERALD, 1.0);

    let spin = p.time_sec * 0.35;
    for (idx, it) in items.iter().take(120).enumerate() {
        let frac = (idx as f32) / 120.0;
        let ang = frac * TAU * 4.5 + spin;
        let (r, y, col, rad) = proposal_shell_ring(idx, frac, it.prob_home, it.verdict);
        push_sphere_lit(
            batch,
            Vec3::new(ang.cos() * r, y, ang.sin() * r),
            rad,
            6,
            8,
            col,
            1.0,
        );
    }
}

/// S02 (`c6-permission-lattice`): 5×4 actions×targets lattice with empty policy-gap frames.
pub fn build_permission_lattice(cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.2, 0.65);
    let grid = cache.perm_grid;
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.0).clamp(0.2, 1.0)));

    for a in 0..5 {
        for t in 0..4 {
            let x = -2.4 + (a as f32) * 1.20;
            let z = -1.65 + (t as f32) * 1.10;
            let (dec, cnt) = grid[a][t];
            let col = match dec {
                PermDecision::Allow => EMERALD,
                PermDecision::Ask => AMBER,
                PermDecision::Deny => CORAL,
            };
            if cnt == 0 {
                // Highlight empty policy-gap cell with bright wireframe box + ring
                push_box_lit(
                    batch,
                    Vec3::new(x, 0.35, z),
                    Vec3::new(0.42, 0.35, 0.42),
                    TEXT_PRIMARY,
                    0.10,
                    0.95,
                );
                push_ring(
                    batch,
                    Vec3::new(x, 0.12, z),
                    Vec3::new(0.0, 1.0, 0.0),
                    0.46,
                    18,
                    [AMBER[0], AMBER[1], AMBER[2], 0.92],
                );
            } else {
                let h = (0.35 + (f32::from(cnt) / 36.0) * 2.35) * grow;
                push_bar_lit(batch, x, z, 0.78, 0.78, 0.0, h, col);
            }
        }
    }
}

fn push_se_crossing_markers(
    batch: &mut SceneBatch,
    grid: &[[f32; 10]; 11],
    target_se: f32,
    thr_y: f32,
    lift: f32,
) {
    for (li, row) in grid.iter().enumerate() {
        let (x_frac, crossed) = se_threshold_crossing(row, target_se);
        let z = -2.4 + (li as f32 / 10.0) * 4.8;
        let pos = if crossed {
            Vec3::new(-2.8 + x_frac * 5.6, thr_y + 0.06, z)
        } else {
            let end_y = (row[N_GRID.len() - 1] * 6.2 * lift).clamp(0.10, 2.85);
            Vec3::new(2.8, end_y + 0.06, z)
        };
        let col = if crossed { AMBER } else { CORAL };
        push_sphere_lit(batch, pos, 0.095, 8, 10, col, 1.0);
    }
}

/// S03 (`c6-context-knee`): Analytic SE surface (`sd / sqrt(n)`) across `rows_read × 11 leagues`
/// sliced by the target SE threshold plane with computed per-league crossing markers.
pub fn build_context_knee(cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.4, 0.65);
    let grid = cache.se_grid;
    let target_se = context_target_se(p.scenario_idx);
    let lift = p
        .height
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.0).clamp(0.25, 1.0)));

    let pt = |li: usize, ni: usize| -> Vec3 {
        let x = -2.8 + (ni as f32 / (N_GRID.len() - 1) as f32) * 5.6;
        let z = -2.4 + (li as f32 / 10.0) * 4.8;
        let y = (grid[li][ni] * 6.2 * lift).clamp(0.10, 2.85);
        Vec3::new(x, y, z)
    };

    for li in 0..10 {
        for ni in 0..(N_GRID.len() - 1) {
            let p00 = pt(li, ni);
            let p10 = pt(li, ni + 1);
            let p11 = pt(li + 1, ni + 1);
            let p01 = pt(li + 1, ni);
            let avg_se = (grid[li][ni] + grid[li][ni + 1]) * 0.5;
            let rgb = if avg_se > target_se * 1.5 {
                CORAL
            } else if avg_se > target_se {
                AMBER
            } else {
                EMERALD
            };
            push_terrain_quad(batch, p00, p10, p11, p01, rgb, 0.35);
        }
    }

    // Translucent target SE threshold plane + computed per-league crossing markers
    let thr_y = (target_se * 6.2 * lift).clamp(0.10, 2.85);
    push_box_lit(
        batch,
        Vec3::new(0.0, thr_y, 0.0),
        Vec3::new(3.0, 0.015, 2.6),
        BLUE,
        0.22,
        0.78,
    );
    push_se_crossing_markers(batch, &grid, target_se, thr_y, lift);
}

/// S04 stage-hold node status shared identically between `build_stage_hold_dag` and readout formatting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StageNodeState {
    Green,
    Held,
    Failed,
}

/// Shared single source of truth for S04 5-node DAG states across scenarios `0..4`.
#[must_use]
pub const fn stage_hold_node_states(scenario_idx: u8) -> [StageNodeState; 5] {
    use StageNodeState::{Failed, Green, Held};
    match scenario_idx % 4 {
        1 => [Failed, Green, Held, Held, Held],
        2 => [Green, Green, Green, Failed, Held],
        3 => [Green, Green, Green, Green, Green],
        _ => [Green, Green, Failed, Held, Held],
    }
}

fn stage_hold_node_colors(scenario_idx: u8) -> ([[f32; 3]; 5], Option<usize>) {
    let states = stage_hold_node_states(scenario_idx);
    let cols = std::array::from_fn(|i| match states[i] {
        StageNodeState::Green => EMERALD,
        StageNodeState::Held => AMBER,
        StageNodeState::Failed => CORAL,
    });
    let failed_idx = states.iter().position(|&s| s == StageNodeState::Failed);
    (cols, failed_idx)
}

fn push_stage_hold_edges(
    batch: &mut SceneBatch,
    nodes: &[(Vec3, f32, [f32; 3]); 5],
    time_sec: f32,
) {
    let edges = [(0usize, 2usize), (2, 3), (3, 4), (1, 3)];
    let phase = ((time_sec * 0.65) % 1.0 + 1.0) % 1.0;
    for &(u, v) in &edges {
        let col = nodes[u].2;
        let moving = col == EMERALD && nodes[v].2 != CORAL;
        let a = Vec3::new(nodes[u].0.x, nodes[u].1 + 0.20, nodes[u].0.z);
        let b = Vec3::new(nodes[v].0.x, nodes[v].1 + 0.20, nodes[v].0.z);
        let ctrl = a.add(b).scale(0.5).add(Vec3::new(0.0, 0.65, 0.0));
        push_bezier_arc(batch, a, b, ctrl, 18, [col[0], col[1], col[2], 0.88]);
        let t = if moving { phase } else { 0.32 };
        let omt = 1.0 - t;
        let pk = a
            .scale(omt * omt)
            .add(ctrl.scale(2.0 * omt * t))
            .add(b.scale(t * t));
        push_sphere_lit(
            batch,
            pk,
            0.11,
            8,
            10,
            if moving { TEXT_PRIMARY } else { col },
            1.0,
        );
    }
}

/// S04 (`c6-stage-hold-dag`): 3-layer 5-node DAG (`match`, `league`, `team_form`, `season_table`, `report`).
pub fn build_stage_hold_dag(_cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.4, 2.8, 0.7);
    let (cols, failed_idx) = stage_hold_node_colors(p.scenario_idx);
    let nodes = [
        (Vec3::new(-3.2, 0.0, -1.0), 1.65_f32, cols[0]), // 0: match
        (Vec3::new(-3.2, 0.0, 1.3), 1.35_f32, cols[1]),  // 1: league
        (Vec3::new(-0.9, 0.0, -1.0), 1.85_f32, cols[2]), // 2: team_form
        (Vec3::new(1.4, 0.0, 0.0), 1.60_f32, cols[3]),   // 3: season_table
        (Vec3::new(3.4, 0.0, 0.0), 1.25_f32, cols[4]),   // 4: report
    ];

    for (i, &(pos, h, col)) in nodes.iter().enumerate() {
        push_bar_lit(batch, pos.x, pos.z, 0.85, 0.85, 0.0, h, col);
        push_box_lit(
            batch,
            Vec3::new(pos.x, h * 0.5, pos.z),
            Vec3::new(0.54, h * 0.52, 0.54),
            col,
            0.15,
            0.60,
        );
        let top = Vec3::new(pos.x, h + 0.20, pos.z);
        let is_failed = failed_idx == Some(i);
        push_sphere_lit(
            batch,
            top,
            if is_failed { 0.20 } else { 0.13 },
            10,
            14,
            col,
            1.0,
        );
        if is_failed {
            let r = 0.34 + 0.14 * (p.time_sec * 3.4).sin().abs();
            push_ring(
                batch,
                top,
                Vec3::new(0.0, 1.0, 0.0),
                r,
                24,
                [CORAL[0], CORAL[1], CORAL[2], 0.95],
            );
        }
    }
    push_stage_hold_edges(batch, &nodes, p.time_sec);
}

/// S05 (`c6-gate-detection-surface`): Detection probability over `(log10(r), scan_frac)` vs 0.99 target plane.
pub fn build_gate_detection_surface(cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.6, 0.65);
    let det = cache.det_grid;
    let lift = p
        .height
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.0).clamp(0.25, 1.0)));

    let pt = |ri: usize, si: usize| -> Vec3 {
        let x = -2.6 + (ri as f32 / (R_LOG_GRID.len() - 1) as f32) * 5.2;
        let z = -2.4 + (si as f32 / (SCAN_GRID.len() - 1) as f32) * 4.8;
        Vec3::new(x, (0.12 + det[ri][si] * 2.45) * lift, z)
    };

    for ri in 0..(R_LOG_GRID.len() - 1) {
        for si in 0..(SCAN_GRID.len() - 1) {
            let p00 = pt(ri, si);
            let p10 = pt(ri + 1, si);
            let p11 = pt(ri + 1, si + 1);
            let p01 = pt(ri, si + 1);
            let v = (det[ri][si] + det[ri + 1][si + 1]) * 0.5;
            let rgb = if v > 0.92 {
                EMERALD
            } else if v > 0.50 {
                AMBER
            } else {
                CORAL
            };
            push_terrain_quad(batch, p00, p10, p11, p01, rgb, 0.38);
        }
    }

    // Translucent 0.99 detection target plane
    let y99 = (0.12 + 0.99 * 2.45) * lift;
    push_box_lit(
        batch,
        Vec3::new(0.0, y99, 0.0),
        Vec3::new(2.8, 0.015, 2.55),
        BLUE,
        0.18,
        0.80,
    );
    // Rare-defect blindspot beacon at (r=1e-4, scan=5%)
    let blind = pt(0, 0);
    push_sphere_lit(
        batch,
        blind.add(Vec3::new(0.0, 0.15, 0.0)),
        0.16,
        10,
        12,
        CORAL,
        1.0,
    );
    push_ring(
        batch,
        blind.add(Vec3::new(0.0, 0.15, 0.0)),
        Vec3::new(0.0, 1.0, 0.0),
        0.32,
        20,
        [CORAL[0], CORAL[1], CORAL[2], 0.92],
    );
}

/// S06 (`c6-score-vs-comply`): 11 league quality bars, amber warn band (95..98), and coral comply block plane (95).
pub fn build_score_vs_comply(cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.4, 2.2, 0.7);
    let scores = cache.league_scores;
    let anim = p
        .progress
        .unwrap_or_else(|| smoothstep(0.0, 3.2, p.time_sec + 1.4));

    let score_to_y = |sc: f32| -> f32 { ((sc - 90.0) / 10.0 * 2.65).clamp(0.20, 2.80) };

    // Hard comply block plane at 95.0 (coral) and warn band 95..98 (amber)
    let y95 = score_to_y(95.0);
    let y98 = score_to_y(98.0);
    push_box_lit(
        batch,
        Vec3::new(0.0, y95, 0.0),
        Vec3::new(4.1, 0.02, 1.15),
        CORAL,
        0.32,
        0.92,
    );
    push_box_lit(
        batch,
        Vec3::new(0.0, (y95 + y98) * 0.5, 0.0),
        Vec3::new(4.0, (y98 - y95) * 0.5, 1.05),
        AMBER,
        0.10,
        0.45,
    );

    for (i, &sc) in scores.iter().enumerate() {
        let x = -3.75 + (i as f32) * 0.75;
        let cur_sc = 99.0 + (sc - 99.0) * anim;
        let h = score_to_y(cur_sc);
        let col = if cur_sc < 95.0 {
            CORAL
        } else if cur_sc < 98.0 {
            AMBER
        } else {
            EMERALD
        };
        push_bar_lit(batch, x, 0.0, 0.48, 0.52, 0.0, h, col);
        if cur_sc < 95.0 {
            let b = Vec3::new(x, h + 0.24, 0.0);
            push_sphere_lit(batch, b, 0.15, 10, 12, CORAL, 1.0);
            push_ring(
                batch,
                b,
                Vec3::new(0.0, 1.0, 0.0),
                0.30,
                18,
                [CORAL[0], CORAL[1], CORAL[2], 0.95],
            );
        }
    }
}
