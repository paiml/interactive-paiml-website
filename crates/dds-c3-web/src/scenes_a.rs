//! Course 3 WebGL2 scene builders (Part A: Sims 1–6).
//!
//! 1. `c3-null-voids` (C3 1.2.2)
//! 2. `c3-duplicate-stacks` (C3 1.2.3)
//! 3. `c3-form-trails` (C3 1.3.2)
//! 4. `c3-rest-surface` (C3 1.3.4)
//! 5. `c3-leakage-beams` (C3 1.3.5)
//! 6. `c3-random-split-conveyor` (C3 2.1.2)

use dds_sim_core::SplitMix64;

use crate::analytics::{
    FormTrailsData, NullGridData, RestSurfaceData, SplitSummary, TimelineDupData,
};
use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
    push_terrain_quad,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, ELEV,
    EMERALD, TEXT_MUTED, TEXT_PRIMARY,
};

/// Shared runtime animation & parameter state passed into each C3 scene builder.
#[derive(Clone, Debug)]
pub struct SceneParams {
    pub time_sec: f32,
    pub league_id: u16,
    pub bar_scale: Option<f32>,
    pub plane_sweep: Option<f32>,
    pub explode: Option<f32>,
    pub merge: Option<f32>,
    pub height: Option<f32>,
    pub clean_mode: bool,
}

impl Default for SceneParams {
    fn default() -> Self {
        Self {
            time_sec: 0.0,
            league_id: 1,
            bar_scale: None,
            plane_sweep: None,
            explode: None,
            merge: None,
            height: None,
            clean_mode: false,
        }
    }
}

/// 1. `c3-null-voids` (C3 1.2.2): 3D Player × Attribute matrix where null cells drop out as glowing coral voids.
pub fn build_null_voids(grid: &NullGridData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 3.0, 0.7);
    let drop = params
        .explode
        .unwrap_or_else(|| smoothstep(0.8, 3.2, params.time_sec).max(0.55));

    let dx = 0.44_f32;
    let dz = 0.56_f32;
    let x0 = -((grid.rows as f32 - 1.0) * 0.5) * dx;
    let z0 = -((grid.cols as f32 - 1.0) * 0.5) * dz;

    // Dark obsidian table tray framing the grid.
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.08, 0.0),
        Vec3::new(4.2, 0.06, 2.55),
        ELEV,
        1.0,
        0.38,
    );

    for r in 0..grid.rows {
        for c in 0..grid.cols {
            let idx = r * grid.cols + c;
            let x = x0 + (r as f32) * dx;
            let z = z0 + (c as f32) * dz;
            if grid.is_null[idx] {
                // Missing-value void: recessed dark hollow + glowing coral ring & sinking marker.
                let sink = -0.35 * drop;
                push_box_lit(
                    batch,
                    Vec3::new(x, 0.24 + sink, z),
                    Vec3::new(0.16, 0.04, 0.20),
                    CORAL,
                    0.35,
                    0.90,
                );
                push_ring(
                    batch,
                    Vec3::new(x, 0.22, z),
                    Vec3::new(0.0, 1.0, 0.0),
                    0.18,
                    12,
                    [CORAL[0], CORAL[1], CORAL[2], 0.95],
                );
                let top = Vec3::new(x, 0.85 + 0.35 * drop, z);
                batch.push_line(
                    Vec3::new(x, 0.22, z),
                    top,
                    [CORAL[0], CORAL[1], CORAL[2], 0.85],
                );
                batch.push_point(top, [CORAL[0], CORAL[1], CORAL[2], 1.0]);
            } else {
                let val = grid.values[idx];
                let h = 0.22 + val * 0.55;
                let col = lerp_rgb(BLUE, EMERALD, val);
                push_bar_lit(batch, x, z, 0.32, 0.42, 0.14, 0.14 + h, col);
            }
        }
    }
    batch.point_size = 11.5;
}

/// 2. `c3-duplicate-stacks` (C3 1.2.3): Chronological date rail with duplicate stacks & recessed date gaps.
pub fn build_duplicate_stacks(
    data: &TimelineDupData,
    params: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 5.2, 2.2, 0.7);
    let rise = params
        .bar_scale
        .unwrap_or_else(|| ease_out_cubic((params.time_sec / 2.6).clamp(0.25, 1.0)));

    let spacing = 0.28_f32;
    let x0 = -((data.slots.len() as f32 - 1.0) * 0.5) * spacing;

    // Continuous chronological timeline rail.
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.06, 0.0),
        Vec3::new(4.75, 0.05, 0.62),
        ELEV,
        1.0,
        0.42,
    );

    for slot in &data.slots {
        let x = x0 + f32::from(slot.slot) * spacing;
        if slot.is_gap {
            // Empty track void bracketed by amber gap markers.
            push_box_lit(
                batch,
                Vec3::new(x, 0.12, 0.0),
                Vec3::new(0.11, 0.015, 0.45),
                AMBER,
                0.22,
                0.85,
            );
            batch.push_line(
                Vec3::new(x, 0.14, -0.55),
                Vec3::new(x, 0.14, 0.55),
                [AMBER[0], AMBER[1], AMBER[2], 0.75],
            );
        } else {
            let layers = usize::from(slot.stack_height);
            for l in 0..layers {
                let y = 0.22 + (l as f32) * 0.46 * rise;
                let col = if l == 0 {
                    BLUE
                } else if l == 1 {
                    AMBER
                } else {
                    CORAL
                };
                push_box_lit(
                    batch,
                    Vec3::new(x, y, 0.0),
                    Vec3::new(0.105, 0.15, 0.42),
                    col,
                    1.0,
                    0.72,
                );
                if l > 0 {
                    batch.push_point(
                        Vec3::new(x, y + 0.20, 0.0),
                        [CORAL[0], CORAL[1], CORAL[2], 0.95],
                    );
                }
            }
            if slot.is_dup {
                let peak = 0.22 + (layers as f32) * 0.46 * rise + 0.25;
                batch.push_line(
                    Vec3::new(x, 0.22, 0.55),
                    Vec3::new(x, peak, 0.55),
                    [CORAL[0], CORAL[1], CORAL[2], 0.85],
                );
                push_sphere_lit(batch, Vec3::new(x, peak, 0.0), 0.10, 8, 10, CORAL, 1.0);
            }
        }
    }
    batch.point_size = 11.0;
}

/// 3. `c3-form-trails` (C3 1.3.2): Rolling 5-match points trails per team + early partial-window zone.
pub fn build_form_trails(data: &FormTrailsData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 5.0, 3.2, 0.7);
    let trail_frac = params
        .plane_sweep
        .unwrap_or_else(|| smoothstep(0.0, 4.6, params.time_sec).max(0.55));

    let x0 = -4.2_f32;
    let x_span = 8.4_f32;
    let z_step = 0.54_f32;
    let z0 = -((data.trails.len() as f32 - 1.0) * 0.5) * z_step;

    // Translucent CORAL "partial-window start bias" zone covering matchdays 1..4.
    let part_x = x0 + (data.partial_cutoff as f32 / 37.0) * x_span;
    push_box_lit(
        batch,
        Vec3::new(f32::midpoint(x0, part_x), 1.45, 0.0),
        Vec3::new((part_x - x0) * 0.5, 1.45, 2.75),
        CORAL,
        0.13,
        0.72,
    );

    let palette = [AMBER, EMERALD, BLUE, TEXT_PRIMARY];
    for (ti, trail) in data.trails.iter().enumerate() {
        let z = z0 + (ti as f32) * z_step;
        let max_len = trail.len().max(2);
        let shown = (((max_len as f32) * trail_frac).round() as usize).clamp(2, max_len);
        let base_col = palette[ti % palette.len()];

        for i in 0..(shown - 1) {
            let xa = x0 + (i as f32 / (max_len - 1) as f32) * x_span;
            let xb = x0 + ((i + 1) as f32 / (max_len - 1) as f32) * x_span;
            let ya = 0.18 + (f32::from(trail[i]) / 15.0) * 2.75;
            let yb = 0.18 + (f32::from(trail[i + 1]) / 15.0) * 2.75;
            let is_partial = i < data.partial_cutoff;
            let seg_col = if is_partial { CORAL } else { base_col };
            let a = Vec3::new(xa, ya, z);
            let b = Vec3::new(xb, yb, z);
            let a0 = Vec3::new(xa, 0.04, z);
            let b0 = Vec3::new(xb, 0.04, z);
            // Translucent ribbon curtain under each team's rolling form spine.
            let gc = [
                seg_col[0],
                seg_col[1],
                seg_col[2],
                if is_partial { 0.36 } else { 0.22 },
            ];
            batch.push_glass_tri(a0, b0, b, Vec3::new(0.0, 0.0, 1.0), gc);
            batch.push_glass_tri(a0, b, a, Vec3::new(0.0, 0.0, 1.0), gc);
            batch.push_line(a, b, [seg_col[0], seg_col[1], seg_col[2], 0.96]);
            if is_partial {
                batch.push_point(a, [CORAL[0], CORAL[1], CORAL[2], 0.98]);
            }
        }
        let last = shown - 1;
        let lx = x0 + (last as f32 / (max_len - 1) as f32) * x_span;
        let ly = 0.18 + (f32::from(trail[last]) / 15.0) * 2.75;
        push_sphere_lit(batch, Vec3::new(lx, ly, z), 0.085, 6, 8, base_col, 1.0);
    }
    batch.point_size = 10.5;
}

/// 4. `c3-rest-surface` (C3 1.3.4): Home-win rate surface across `rest_diff (0..7)` × `11 leagues`.
pub fn build_rest_surface(data: &RestSurfaceData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.6, 3.6, 0.7);
    let h_scale = params
        .height
        .unwrap_or_else(|| ease_out_cubic((params.time_sec / 2.6).clamp(0.25, 1.0)));

    let dx = 0.72_f32;
    let dz = 0.78_f32;
    let x0 = -3.6_f32;
    let z0 = -2.73_f32;
    let y_of = |rate: f32| -> f32 { (0.35 + (rate - 0.30) * 6.5) * h_scale };

    // Translucent baseline average home-win rate plane.
    let base_y = y_of(data.baseline_rate);
    push_box_lit(
        batch,
        Vec3::new(0.0, base_y, 0.0),
        Vec3::new(3.9, 0.012, 3.0),
        TEXT_MUTED,
        0.14,
        0.48,
    );

    let pt = |l: usize, r: usize| -> (Vec3, f32) {
        let rate = data.rates[l][r];
        (
            Vec3::new(x0 + (l as f32) * dx, y_of(rate), z0 + (r as f32) * dz),
            rate,
        )
    };

    for l in 0..10usize {
        for r in 0..7usize {
            let (p00, v00) = pt(l, r);
            let (p10, v10) = pt(l + 1, r);
            let (p11, v11) = pt(l + 1, r + 1);
            let (p01, v01) = pt(l, r + 1);
            let avg = (v00 + v10 + v11 + v01) * 0.25;
            let delta = (avg - data.baseline_rate) * 14.0;
            let col = if delta >= 0.0 {
                lerp_rgb(EMERALD, AMBER, delta.clamp(0.0, 1.0))
            } else {
                lerp_rgb(BLUE, CORAL, (-delta).clamp(0.0, 1.0))
            };
            push_terrain_quad(batch, p00, p10, p11, p01, col, 0.40);
        }
    }

    for l in 0..11usize {
        let (tip, rate) = pt(l, 7);
        if rate > data.baseline_rate + 0.01 {
            let top = Vec3::new(tip.x, tip.y + 0.35, tip.z);
            batch.push_line(tip, top, [AMBER[0], AMBER[1], AMBER[2], 0.85]);
            batch.push_point(top, [AMBER[0], AMBER[1], AMBER[2], 1.0]);
        }
    }
    batch.point_size = 10.5;
}

/// 5. `c3-leakage-beams` (C3 1.3.5): Future-to-past leakage beams piercing the temporal cutoff wall, then severed cleanly.
pub fn build_leakage_beams(_split: &SplitSummary, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 3.0, 0.7);
    let leak_strength = params.merge.unwrap_or_else(|| {
        if params.clean_mode {
            0.0
        } else {
            let phase = params.time_sec % 8.0;
            if phase < 4.5 {
                smoothstep(0.4, 2.0, phase).max(0.55)
            } else {
                1.0 - smoothstep(4.5, 6.2, phase)
            }
        }
    });

    // Towering translucent AMBER/EMERALD temporal cutoff shield at X = 0.
    let wall_col = lerp_rgb(AMBER, EMERALD, 1.0 - leak_strength);
    push_box_lit(
        batch,
        Vec3::new(0.0, 1.65, 0.0),
        Vec3::new(0.05, 1.65, 2.55),
        wall_col,
        0.26,
        0.95,
    );

    // Past training rows (X < 0) and Future test rows (X > 0).
    let mut rng = SplitMix64::new(0x04b8 ^ 0xC3_135);
    let mut train_nodes = Vec::with_capacity(24);
    let mut test_nodes = Vec::with_capacity(14);

    for i in 0..24usize {
        let x = -0.65 - rng.next_f32() * 3.4;
        let y = 0.35 + rng.next_f32() * 2.2;
        let z = (rng.next_f32() - 0.5) * 4.2;
        let p = Vec3::new(x, y, z);
        let col = if i < 12 && leak_strength > 0.15 {
            lerp_rgb(BLUE, CORAL, leak_strength)
        } else {
            lerp_rgb(BLUE, EMERALD, 1.0 - leak_strength)
        };
        push_sphere_lit(batch, p, 0.10, 6, 8, col, 1.0);
        batch.push_point(p, [col[0], col[1], col[2], 0.95]);
        train_nodes.push(p);
    }

    for _ in 0..14usize {
        let x = 0.65 + rng.next_f32() * 3.2;
        let y = 0.45 + rng.next_f32() * 2.2;
        let z = (rng.next_f32() - 0.5) * 4.0;
        let p = Vec3::new(x, y, z);
        push_sphere_lit(batch, p, 0.11, 6, 8, AMBER, 1.0);
        batch.push_point(p, [AMBER[0], AMBER[1], AMBER[2], 0.98]);
        test_nodes.push(p);
    }

    // Leakage beams firing BACKWARD from future test nodes across X=0 into past training nodes!
    if leak_strength > 0.03 {
        for i in 0..12usize {
            let src = test_nodes[i % test_nodes.len()];
            let dst = train_nodes[i];
            let end = src.lerp(dst, leak_strength);
            let ctrl = Vec3::new(
                f32::midpoint(src.x, end.x),
                src.y.max(end.y) + 0.65,
                f32::midpoint(src.z, end.z),
            );
            push_bezier_arc(
                batch,
                src,
                end,
                ctrl,
                16,
                [CORAL[0], CORAL[1], CORAL[2], 0.92 * leak_strength],
            );
            // Impact spark where beam pierces the X=0 cutoff wall.
            let pierce = Vec3::new(
                0.0,
                f32::midpoint(src.y, dst.y) + 0.35,
                f32::midpoint(src.z, dst.z),
            );
            push_ring(
                batch,
                pierce,
                Vec3::new(1.0, 0.0, 0.0),
                0.16 * leak_strength,
                12,
                [CORAL[0], CORAL[1], CORAL[2], 0.90 * leak_strength],
            );
        }
    }
    batch.point_size = 12.0;
}

/// 6. `c3-random-split-conveyor` (C3 2.1.2): Random 80/20 split conveyor interleaving train & test across time.
pub fn build_random_split_conveyor(params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 5.0, 2.8, 0.7);
    let divert = params
        .explode
        .unwrap_or_else(|| smoothstep(0.6, 3.2, params.time_sec).max(0.55));

    // Main chronological conveyor belt (train) and parallel test diverter bin.
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.14, -0.55),
        Vec3::new(4.5, 0.06, 0.55),
        ELEV,
        1.0,
        0.45,
    );
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.14, 1.35),
        Vec3::new(4.5, 0.06, 0.55),
        BORDER,
        0.55,
        0.75,
    );

    let mut rng = SplitMix64::new(0x04b8 ^ 0xC3_212);
    let n = 40usize;
    let x0 = -4.1_f32;
    let dx = 8.2 / ((n - 1) as f32);

    for i in 0..n {
        let x = x0 + (i as f32) * dx;
        let is_test = rng.next_f32() < 0.22;
        if is_test {
            let z = -0.55 + 1.90 * divert;
            let arc_y = 0.38 + (divert * (1.0 - divert) * 3.4).max(0.0);
            push_box_lit(
                batch,
                Vec3::new(x, arc_y, z),
                Vec3::new(0.085, 0.18, 0.24),
                CORAL,
                1.0,
                0.85,
            );
            // Diverter arc trail proving future & past test blocks interleave along the entire timeline.
            push_bezier_arc(
                batch,
                Vec3::new(x, 0.26, -0.55),
                Vec3::new(x, 0.34, 1.35),
                Vec3::new(x, 1.25, 0.40),
                10,
                [AMBER[0], AMBER[1], AMBER[2], 0.65 * divert],
            );
            batch.push_point(
                Vec3::new(x, arc_y + 0.24, z),
                [CORAL[0], CORAL[1], CORAL[2], 0.98],
            );
        } else {
            // Training block staying on main belt (note: late-time training blocks sit AFTER early test blocks!).
            let is_late = i > 28;
            let col = if is_late { AMBER } else { BLUE };
            push_box_lit(
                batch,
                Vec3::new(x, 0.36, -0.55),
                Vec3::new(0.085, 0.18, 0.24),
                col,
                1.0,
                0.60,
            );
        }
    }
    batch.point_size = 11.0;
}
