//! Course 6 WebGL2 scene builders (Part B: Sims S07–S12).
//!
//! 7. `c6-receipt-fork-tree` (S07 · 2.2.2)
//! 8. `c6-andon-parallel-lines` (S08 · 2.2.5)
//! 9. `c6-nested-eval-loops` (S09 · 3.1.2)
//! 10. `c6-leakage-gap-cloud` (S10 · 3.1.3)
//! 11. `c6-baseline-beat-region` (S11 · 3.2.2)
//! 12. `c6-drift-rollback-stairs` (S12 · 3.2.4)

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
    push_terrain_quad,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, SceneBatch, Vec3, AMBER, BLUE, CORAL, EMERALD, TEXT_PRIMARY,
};
use crate::models::{drift_rollback_indices, C6QueryCache, BRIER_GATE_LIMIT};
use crate::scenes_a::SceneParams;

fn push_receipt_branch_node(batch: &mut SceneBatch, k: usize, fork_p: Vec3, grow: f32) {
    let x = fork_p.x + 0.95 + (k as f32) * 0.85;
    let y = fork_p.y + 0.22 + (k as f32) * 0.22 * grow;
    let old_p = Vec3::new(x, y - 0.35, -1.15);
    let new_p = Vec3::new(x, y + 0.15, 1.15);
    push_box_lit(batch, old_p, Vec3::new(0.25, 0.21, 0.25), BLUE, 0.38, 0.45);
    push_box_lit(
        batch,
        new_p,
        Vec3::new(0.29, 0.25, 0.29),
        if k == 0 { AMBER } else { EMERALD },
        1.0,
        0.75,
    );
    if k == 0 {
        push_bezier_arc(
            batch,
            fork_p,
            old_p,
            Vec3::new(fork_p.x + 0.48, fork_p.y + 0.05, -0.6),
            12,
            [BLUE[0], BLUE[1], BLUE[2], 0.5],
        );
        push_bezier_arc(
            batch,
            fork_p,
            new_p,
            Vec3::new(fork_p.x + 0.48, fork_p.y + 0.45, 0.6),
            12,
            [AMBER[0], AMBER[1], AMBER[2], 0.95],
        );
    } else {
        batch.push_line(
            Vec3::new(x - 0.85, y - 0.57 * grow, -1.15),
            old_p,
            [BLUE[0], BLUE[1], BLUE[2], 0.45],
        );
        batch.push_line(
            Vec3::new(x - 0.85, y - 0.07 * grow, 1.15),
            new_p,
            [EMERALD[0], EMERALD[1], EMERALD[2], 0.92],
        );
    }
}

/// Shared S07 trunk length (shared seasons before fork) across scenarios `0..4`.
#[must_use]
pub const fn receipt_trunk_len(scenario_idx: u8) -> usize {
    [3usize, 2, 4, 5][(scenario_idx % 4) as usize]
}

/// S07 (`c6-receipt-fork-tree`): Hashed receipt cube tree forking cleanly on an edited row.
pub fn build_receipt_fork_tree(_cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.2, 2.8, 0.7);
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.5).clamp(0.25, 1.0)));
    let trunk_len = receipt_trunk_len(p.scenario_idx);
    let branch_len = 8 - trunk_len;

    // Shared trunk (seasons 0..trunk_len)
    for i in 0..trunk_len {
        let x = -3.2 + (i as f32) * 0.92;
        let y = 0.55 + (i as f32) * 0.28;
        push_box_lit(
            batch,
            Vec3::new(x, y, 0.0),
            Vec3::new(0.30, 0.26, 0.30),
            BLUE,
            1.0,
            0.65,
        );
        if i > 0 {
            batch.push_line(
                Vec3::new(x - 0.62, y - 0.28, 0.0),
                Vec3::new(x - 0.30, y, 0.0),
                [BLUE[0], BLUE[1], BLUE[2], 0.85],
            );
        }
    }

    // Fork beacon at last shared trunk cube
    let fork_x = -3.2 + ((trunk_len - 1) as f32) * 0.92;
    let fork_y = 0.55 + ((trunk_len - 1) as f32) * 0.28;
    let fork_p = Vec3::new(fork_x, fork_y, 0.0);
    push_ring(
        batch,
        fork_p,
        Vec3::new(1.0, 0.0, 0.0),
        0.52,
        24,
        [AMBER[0], AMBER[1], AMBER[2], 0.95],
    );

    // Old branch (kept dim on -Z) & New recomputed branch (bright emerald/amber on +Z)
    for k in 0..branch_len {
        push_receipt_branch_node(batch, k, fork_p, grow);
    }
}

fn push_andon_beacon(batch: &mut SceneBatch, z: f32, time_sec: f32) {
    push_bar_lit(batch, 0.55, z, 0.10, 0.10, 0.0, 2.35, CORAL);
    let lamp = Vec3::new(0.55, 2.50, z);
    push_sphere_lit(batch, lamp, 0.22, 10, 14, CORAL, 1.0);
    let r = 0.35 + 0.16 * (time_sec * 3.8).sin().abs();
    push_ring(
        batch,
        lamp,
        Vec3::new(0.0, 1.0, 0.0),
        r,
        24,
        [CORAL[0], CORAL[1], CORAL[2], 0.95],
    );
}

fn push_andon_lane(batch: &mut SceneBatch, z: f32, fault: bool, time_sec: f32) {
    let belt_col = if fault { CORAL } else { EMERALD };
    push_box_lit(
        batch,
        Vec3::new(-0.3, 0.14, z),
        Vec3::new(3.5, 0.09, 0.44),
        belt_col,
        0.35,
        0.70,
    );
    for k in 0..8 {
        let phase = if fault {
            (k as f32) / 8.0 * 0.55
        } else {
            ((time_sec * 0.42 + k as f32 / 8.0) % 1.0 + 1.0) % 1.0
        };
        let px = -3.5 + phase * 6.4;
        push_box_lit(
            batch,
            Vec3::new(px, 0.38, z),
            Vec3::new(0.22, 0.16, 0.24),
            belt_col,
            1.0,
            0.6,
        );
    }
    let th_h = if fault {
        0.85
    } else {
        1.45 + 0.85 * ((time_sec * 0.18).min(1.0))
    };
    push_bar_lit(batch, 3.65, z, 0.55, 0.55, 0.0, th_h, belt_col);
    if fault {
        push_andon_beacon(batch, z, time_sec);
    }
}

/// Shared S08 halted-line index across scenarios `0..4` (`None` = all 3 lines running).
#[must_use]
pub const fn andon_halted_line(scenario_idx: u8) -> Option<usize> {
    [Some(1usize), Some(0), Some(2), None][(scenario_idx % 4) as usize]
}

/// S08 (`c6-andon-parallel-lines`): Three parallel conveyor lines; halted line stops red while healthy lines continue.
pub fn build_andon_parallel_lines(_cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.4, 3.0, 0.7);
    let zs = [-1.45_f32, 0.0, 1.45];
    let halted = andon_halted_line(p.scenario_idx);
    for (li, &z) in zs.iter().enumerate() {
        push_andon_lane(batch, z, halted == Some(li), p.time_sec);
    }
}

fn push_eval_loop_ring(batch: &mut SceneBatch, i: usize, focused: bool, time_sec: f32) -> Vec3 {
    const RADII: [f32; 6] = [0.55, 1.05, 1.55, 2.05, 2.55, 3.10];
    const SPEEDS: [f32; 6] = [2.4, 1.55, 1.05, 0.72, 0.48, 0.28];
    const COLS: [[f32; 3]; 6] = [TEXT_PRIMARY, BLUE, BLUE, EMERALD, AMBER, CORAL];
    let r = RADII[i];
    let y = 0.30 + (i as f32) * 0.26;
    let col = if focused { AMBER } else { COLS[i] };
    push_ring(
        batch,
        Vec3::new(0.0, y, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        r,
        42,
        [col[0], col[1], col[2], 0.88],
    );
    push_ring(
        batch,
        Vec3::new(0.0, y + 0.05, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        r,
        42,
        [col[0], col[1], col[2], 0.40],
    );
    let ang = time_sec * SPEEDS[i] + (i as f32) * 0.9;
    let pos = Vec3::new(ang.cos() * r, y + 0.08, ang.sin() * r);
    let rad = if focused {
        0.17
    } else {
        0.11 + (i as f32) * 0.012
    };
    push_sphere_lit(batch, pos, rad, 8, 12, col, 1.0);
    batch.push_point(
        pos.add(Vec3::new(0.0, 0.16, 0.0)),
        [col[0], col[1], col[2], 0.9],
    );
    pos
}

/// Shared S09 focused evaluation ring `(ring_idx, label)` across scenarios `0..4`.
#[must_use]
pub const fn nested_eval_focus(scenario_idx: u8) -> Option<(usize, &'static str)> {
    [
        None,
        Some((1usize, "L1 Unit")),
        Some((2, "L2 Gate")),
        Some((5, "L4 Drift")),
    ][(scenario_idx % 4) as usize]
}

/// S09 (`c6-nested-eval-loops`): Six concentric loops (`L0, L1, L2, L3a, L3b, L4`), each watched from outside.
pub fn build_nested_eval_loops(_cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.0, 4.0, 0.7);
    let focus_ring = nested_eval_focus(p.scenario_idx).map(|(idx, _)| idx);

    let mut pkt_pos = [Vec3::new(0.0, 0.0, 0.0); 6];
    for i in 0..6 {
        let pos = push_eval_loop_ring(batch, i, focus_ring == Some(i), p.time_sec);
        pkt_pos[i] = pos;
        if i > 0 {
            let mid = pos
                .add(pkt_pos[i - 1])
                .scale(0.5)
                .add(Vec3::new(0.0, 0.38, 0.0));
            push_bezier_arc(
                batch,
                pos,
                pkt_pos[i - 1],
                mid,
                12,
                [AMBER[0], AMBER[1], AMBER[2], 0.72],
            );
        }
    }
    push_sphere_lit(batch, Vec3::new(0.0, 0.32, 0.0), 0.18, 10, 14, EMERALD, 1.0);
}

/// Shared accuracy domain `[0.25, 1.00]` used identically by S10 X (train), Y (test), and the
/// `test == train` diagonal plane so neither axis clips empirical split accuracies.
pub const LEAKAGE_ACC_MIN: f32 = 0.25;
pub const LEAKAGE_ACC_SPAN: f32 = 0.75;

/// Normalize accuracy in `[0.25, 1.00]` to `[0.0, 1.0]` identically for both S10 axes.
#[must_use]
pub fn leakage_acc_to_axis(acc: f32) -> f32 {
    ((acc - LEAKAGE_ACC_MIN) / LEAKAGE_ACC_SPAN).clamp(0.0, 1.0)
}

/// Shared accuracy-to-Y mapping over `[0.25, 1.00]` used identically by S10 points, equality plane, and drop lines.
#[must_use]
pub fn leakage_acc_to_y(acc: f32) -> f32 {
    0.20 + leakage_acc_to_axis(acc) * 2.55
}

/// S10 (`c6-leakage-gap-cloud`): 120 empirical `SoccerDb` splits on a unified `[0.25, 1.00]`
/// train/test domain comparing clean splits (below the `test == train` diagonal) against leaky
/// splits (collapsed onto the diagonal at elevated test accuracy).
pub fn build_leakage_gap_cloud(cache: &C6QueryCache, _p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.6, 0.65);
    let pts = &cache.leakage_pts;

    // Exact translucent diagonal plane where test_acc == train_acc over unified [0.25, 1.00]
    let y_lo = leakage_acc_to_y(LEAKAGE_ACC_MIN);
    let y_hi = leakage_acc_to_y(LEAKAGE_ACC_MIN + LEAKAGE_ACC_SPAN);
    let d0 = Vec3::new(-2.8, y_lo, -2.6);
    let d1 = Vec3::new(2.8, y_hi, -2.6);
    let d2 = Vec3::new(2.8, y_hi, 2.6);
    let d3 = Vec3::new(-2.8, y_lo, 2.6);
    let norm = Vec3::new(-(y_hi - y_lo), 5.6, 0.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
    batch.push_glass_tri(d0, d1, d2, norm, [BLUE[0], BLUE[1], BLUE[2], 0.16]);
    batch.push_glass_tri(d0, d2, d3, norm, [BLUE[0], BLUE[1], BLUE[2], 0.16]);
    batch.push_line(d0, d1, [BLUE[0], BLUE[1], BLUE[2], 0.75]);
    batch.push_line(d3, d2, [BLUE[0], BLUE[1], BLUE[2], 0.75]);

    for (idx, &(tr, te, leaky)) in pts.iter().enumerate() {
        let fx = leakage_acc_to_axis(tr);
        let x = -2.8 + fx * 5.6;
        let y = leakage_acc_to_y(te);
        let z = if leaky {
            0.75 + ((idx % 15) as f32 / 14.0) * 1.45
        } else {
            -2.15 + ((idx % 15) as f32 / 14.0) * 1.45
        };
        let col = if leaky { AMBER } else { EMERALD };
        let pos = Vec3::new(x, y, z);
        push_sphere_lit(batch, pos, 0.085, 6, 8, col, 1.0);
        // Clean points drop down from the test==train diagonal (honest generalization drop).
        let diag_y = leakage_acc_to_y(tr);
        if !leaky && idx % 3 == 0 {
            batch.push_line(
                pos,
                Vec3::new(x, diag_y, z),
                [CORAL[0], CORAL[1], CORAL[2], 0.65],
            );
        }
    }
}

/// Find `(best_ki, best_fi)` across the full `8 × 8` accuracy grid (including `ki=7` and `fi=7`).
#[must_use]
pub fn find_baseline_grid_peak(grid: &[[f32; 8]; 8]) -> (usize, usize) {
    let mut best_k = 0usize;
    let mut best_f = 0usize;
    let mut best_v = f32::NEG_INFINITY;
    for (ki, row) in grid.iter().enumerate() {
        for (fi, &val) in row.iter().enumerate() {
            if val > best_v {
                best_v = val;
                best_k = ki;
                best_f = fi;
            }
        }
    }
    (best_k, best_f)
}

/// S11 (`c6-baseline-beat-region`): Strict past-only held-out accuracy surface over `(shrinkage k, train_frac)` sliced by majority-class baseline plane.
pub fn build_baseline_beat_region(cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.8, 0.65);
    let (grid, base) = cache.baseline_grid;
    let lift = p
        .height
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.0).clamp(0.25, 1.0)));

    let acc_to_y = |a: f32| -> f32 { ((a - 0.34) / 0.32 * 2.55 * lift).clamp(0.15, 2.75) };
    let pt = |ki: usize, fi: usize| -> Vec3 {
        let x = -2.6 + (ki as f32 / 7.0) * 5.2;
        let z = -2.6 + (fi as f32 / 7.0) * 5.2;
        Vec3::new(x, acc_to_y(grid[ki][fi]), z)
    };

    for ki in 0..7 {
        for fi in 0..7 {
            let p00 = pt(ki, fi);
            let p10 = pt(ki + 1, fi);
            let p11 = pt(ki + 1, fi + 1);
            let p01 = pt(ki, fi + 1);
            let avg =
                (grid[ki][fi] + grid[ki + 1][fi] + grid[ki + 1][fi + 1] + grid[ki][fi + 1]) * 0.25;
            let rgb = if avg >= base {
                lerp_rgb(BLUE, EMERALD, ((avg - base) / 0.08).clamp(0.0, 1.0))
            } else {
                CORAL
            };
            push_terrain_quad(batch, p00, p10, p11, p01, rgb, 0.36);
        }
    }

    let (peak_row, peak_col) = find_baseline_grid_peak(&grid);
    let best_p = pt(peak_row, peak_col);

    // Translucent majority-class baseline plane + golden peak marker at true global max
    let by = acc_to_y(base);
    push_box_lit(
        batch,
        Vec3::new(0.0, by, 0.0),
        Vec3::new(2.85, 0.016, 2.85),
        AMBER,
        0.22,
        0.85,
    );
    push_sphere_lit(
        batch,
        best_p.add(Vec3::new(0.0, 0.16, 0.0)),
        0.16,
        10,
        14,
        AMBER,
        1.0,
    );
    push_ring(
        batch,
        best_p.add(Vec3::new(0.0, 0.16, 0.0)),
        Vec3::new(0.0, 1.0, 0.0),
        0.30,
        20,
        [AMBER[0], AMBER[1], AMBER[2], 0.92],
    );
}

fn push_psi_ribbon(batch: &mut SceneBatch, psi: &[f32; 8]) {
    let max_psi = psi.iter().copied().fold(1e-4_f32, f32::max);
    let mut prev = Vec3::new(-3.5, 0.30, -0.95);
    for (s, &val) in psi.iter().enumerate() {
        let x = -3.5 + (s as f32 / 7.0) * 7.0;
        let norm = (val / max_psi).clamp(0.0, 1.0);
        let y = 0.30 + norm * 2.15;
        let cur = Vec3::new(x, y, -0.95);
        let col = if norm > 0.72 {
            CORAL
        } else if norm > 0.38 {
            AMBER
        } else {
            BLUE
        };
        if s > 0 {
            push_terrain_quad(
                batch,
                Vec3::new(prev.x, 0.05, -0.95),
                Vec3::new(cur.x, 0.05, -0.95),
                cur,
                prev,
                col,
                0.45,
            );
        }
        push_sphere_lit(batch, cur, 0.09, 6, 8, col, 1.0);
        prev = cur;
    }
}

fn push_rollback_arc(batch: &mut SceneBatch, from: Vec3, to: Vec3, time_sec: f32) {
    let ctrl = from.add(to).scale(0.5).add(Vec3::new(0.0, 0.85, 0.0));
    push_bezier_arc(
        batch,
        from,
        to,
        ctrl,
        22,
        [AMBER[0], AMBER[1], AMBER[2], 0.98],
    );
    let t = ((time_sec * 0.6) % 1.0 + 1.0) % 1.0;
    let omt = 1.0 - t;
    let rb = from
        .scale(omt * omt)
        .add(ctrl.scale(2.0 * omt * t))
        .add(to.scale(t * t));
    push_sphere_lit(batch, rb, 0.12, 8, 10, AMBER, 1.0);
}

/// S12 (`c6-drift-rollback-stairs`): Rising PSI ribbon over Brier-encoded version stairs `v1..v6`,
/// horizontal `BRIER_GATE_LIMIT` plane, and dynamic rollback arc from breaching version to best prior version.
pub fn build_drift_rollback_stairs(cache: &C6QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.4, 2.4, 0.7);
    let (psi, brier) = cache.drift;
    push_psi_ribbon(batch, &psi);

    let (breach_idx, rollback_idx, breach_count) = drift_rollback_indices(&brier);
    let max_brier = brier
        .iter()
        .copied()
        .fold(BRIER_GATE_LIMIT + 0.05, f32::max);
    let brier_to_h = |b: f32| -> f32 { (0.45 + (b / max_brier) * 2.15).clamp(0.35, 2.75) };

    // Translucent coral Brier gate ceiling plane at BRIER_GATE_LIMIT (0.25)
    let gate_y = brier_to_h(BRIER_GATE_LIMIT);
    push_box_lit(
        batch,
        Vec3::new(0.0, gate_y, 0.55),
        Vec3::new(3.55, 0.016, 0.55),
        CORAL,
        0.24,
        0.85,
    );

    let mut tops = [Vec3::new(0.0, 0.0, 0.0); 6];
    for i in 0..6 {
        let x = -3.0 + (i as f32) * 1.20;
        let bad = brier[i] > BRIER_GATE_LIMIT;
        let is_target = breach_count > 0 && i == rollback_idx;
        let h = brier_to_h(brier[i]);
        let col = if bad {
            CORAL
        } else if is_target {
            EMERALD
        } else {
            lerp_rgb(BLUE, EMERALD, 0.65)
        };
        push_bar_lit(batch, x, 0.55, 0.78, 0.78, 0.0, h, col);
        tops[i] = Vec3::new(x, h + 0.16, 0.55);
        if bad || is_target {
            push_sphere_lit(batch, tops[i], 0.15, 10, 12, col, 1.0);
            let r = 0.30 + 0.08 * (p.time_sec * 3.0).sin().abs();
            push_ring(
                batch,
                tops[i],
                Vec3::new(0.0, 1.0, 0.0),
                r,
                20,
                [col[0], col[1], col[2], 0.92],
            );
        }
    }

    if breach_count > 0 {
        push_rollback_arc(batch, tops[breach_idx], tops[rollback_idx], p.time_sec);
    }
}
