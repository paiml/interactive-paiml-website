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
    FormTrailsData, NullGridData, RestSurfaceData, SplitSummary, TimelineDupData, TimelineDupSlot,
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
    pub seed: u64,
    pub league_id: u16,
    pub bar_scale: Option<f32>,
    pub plane_sweep: Option<f32>,
    pub explode: Option<f32>,
    pub merge: Option<f32>,
    pub height: Option<f32>,
    pub clean_mode: bool,
    pub reduced_motion: bool,
}

impl Default for SceneParams {
    fn default() -> Self {
        Self {
            time_sec: 0.0,
            seed: dds_sim_core::DEFAULT_SEED,
            league_id: 1,
            bar_scale: None,
            plane_sweep: None,
            explode: None,
            merge: None,
            height: None,
            clean_mode: false,
            reduced_motion: false,
        }
    }
}

pub(crate) fn anim_ease(ov: Option<f32>, reduced: bool, t: f32, dur: f32, floor: f32) -> f32 {
    ov.unwrap_or_else(|| {
        if reduced {
            1.0
        } else {
            ease_out_cubic((t / dur).max(floor).min(1.0))
        }
    })
}

pub(crate) fn anim_smooth(
    ov: Option<f32>,
    reduced: bool,
    t: f32,
    a: f32,
    b: f32,
    floor: f32,
) -> f32 {
    ov.unwrap_or_else(|| {
        if reduced {
            1.0
        } else {
            smoothstep(a, b, t).max(floor)
        }
    })
}

/// 1. `c3-null-voids` (C3 1.2.2): 3D `18 × 8` grid of 144 evenly-spaced `Player_Attributes.stamina` records where missing NULL values drop out as glowing coral voids.
pub fn build_null_voids(grid: &NullGridData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 3.0, 0.7);
    let drop = anim_smooth(
        params.explode,
        params.reduced_motion,
        params.time_sec,
        0.8,
        3.2,
        0.55,
    );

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

fn push_dup_slot_stack(x: f32, slot: &TimelineDupSlot, rise: f32, batch: &mut SceneBatch) {
    let layers = usize::from(slot.stack_height);
    for l in 0..layers {
        let y = 0.22 + (l as f32) * 0.46 * rise;
        let col = match l {
            0 => BLUE,
            1 => AMBER,
            _ => CORAL,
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

/// 2. `c3-duplicate-stacks` (C3 1.2.3): Chronological date rail with duplicate stacks & recessed date gaps.
pub fn build_duplicate_stacks(
    data: &TimelineDupData,
    params: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 5.2, 2.2, 0.7);
    let rise = anim_ease(
        params.bar_scale,
        params.reduced_motion,
        params.time_sec,
        2.6,
        0.25,
    );
    let spacing = 0.28_f32;
    let x0 = -((data.slots.len() as f32 - 1.0) * 0.5) * spacing;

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
            push_dup_slot_stack(x, slot, rise, batch);
        }
    }
    batch.point_size = 11.0;
}

fn push_single_form_trail(
    trail: &[u8],
    z: f32,
    base_col: [f32; 3],
    trail_frac: f32,
    partial_cutoff: usize,
    batch: &mut SceneBatch,
) {
    let x0 = -4.2_f32;
    let x_span = 8.4_f32;
    let len = trail.len();
    if len == 0 {
        return;
    }
    if len == 1 {
        let ly = 0.18 + (f32::from(trail[0]) / 15.0) * 2.75;
        push_sphere_lit(batch, Vec3::new(x0, ly, z), 0.085, 6, 8, base_col, 1.0);
        return;
    }
    let shown = (((len as f32) * trail_frac).round() as usize).clamp(2, len);
    let span_denom = (len - 1) as f32;

    for i in 0..(shown - 1) {
        let xa = x0 + (i as f32 / span_denom) * x_span;
        let xb = x0 + ((i + 1) as f32 / span_denom) * x_span;
        let ya = 0.18 + (f32::from(trail[i]) / 15.0) * 2.75;
        let yb = 0.18 + (f32::from(trail[i + 1]) / 15.0) * 2.75;
        let is_partial = i < partial_cutoff;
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
    let lx = x0 + (last as f32 / span_denom) * x_span;
    let ly = 0.18 + (f32::from(trail[last]) / 15.0) * 2.75;
    push_sphere_lit(batch, Vec3::new(lx, ly, z), 0.085, 6, 8, base_col, 1.0);
}

/// 3. `c3-form-trails` (C3 1.3.2): Rolling 5-match points trails per team + early partial-window zone.
pub fn build_form_trails(data: &FormTrailsData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 5.0, 3.2, 0.7);
    let trail_frac = anim_smooth(
        params.plane_sweep,
        params.reduced_motion,
        params.time_sec,
        0.0,
        4.6,
        0.55,
    );

    let x0 = -4.2_f32;
    let x_span = 8.4_f32;
    let z_step = 0.54_f32;
    let z0 = -((data.trails.len() as f32 - 1.0) * 0.5) * z_step;

    // Translucent CORAL "partial-window start bias" zone scaled to the actual league round count.
    let max_rounds = data.trails.iter().map(Vec::len).max().unwrap_or(2);
    let denom = max_rounds.saturating_sub(1).max(1) as f32;
    let part_x = x0 + ((data.partial_cutoff as f32) / denom).min(1.0) * x_span;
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
        let base_col = palette[ti % palette.len()];
        push_single_form_trail(trail, z, base_col, trail_frac, data.partial_cutoff, batch);
    }
    batch.point_size = 10.5;
}

fn rest_surface_point(data: &RestSurfaceData, l: usize, r: usize, h_scale: f32) -> (Vec3, f32) {
    let rate = data.rates[l][r];
    let y = (0.35 + (rate - 0.30) * 6.5) * h_scale;
    (
        Vec3::new(-3.6 + (l as f32) * 0.72, y, -2.73 + (r as f32) * 0.78),
        rate,
    )
}

fn push_rest_pins(data: &RestSurfaceData, league_id: u16, h_scale: f32, batch: &mut SceneBatch) {
    for l in 0..11usize {
        let (tip, rate) = rest_surface_point(data, l, 7, h_scale);
        let selected = (l as u16) + 1 == league_id;
        if selected || rate > data.baseline_rate + 0.01 {
            let col = if selected { AMBER } else { EMERALD };
            let top = Vec3::new(tip.x, tip.y + if selected { 0.48 } else { 0.35 }, tip.z);
            batch.push_line(tip, top, [col[0], col[1], col[2], 0.90]);
            batch.push_point(top, [col[0], col[1], col[2], 1.0]);
        }
    }
}

/// 4. `c3-rest-surface` (C3 1.3.4): Home-win rate surface across `rest_diff (0..7)` × `11 leagues`.
pub fn build_rest_surface(data: &RestSurfaceData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.6, 3.6, 0.7);
    let h_scale = anim_ease(
        params.height,
        params.reduced_motion,
        params.time_sec,
        2.6,
        0.25,
    );

    // Translucent baseline average home-win rate plane.
    let base_y = (0.35 + (data.baseline_rate - 0.30) * 6.5) * h_scale;
    push_box_lit(
        batch,
        Vec3::new(0.0, base_y, 0.0),
        Vec3::new(3.9, 0.012, 3.0),
        TEXT_MUTED,
        0.14,
        0.48,
    );

    for l in 0..10usize {
        for r in 0..7usize {
            let (p00, v00) = rest_surface_point(data, l, r, h_scale);
            let (p10, v10) = rest_surface_point(data, l + 1, r, h_scale);
            let (p11, v11) = rest_surface_point(data, l + 1, r + 1, h_scale);
            let (p01, v01) = rest_surface_point(data, l, r + 1, h_scale);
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

    push_rest_pins(data, params.league_id, h_scale, batch);
    batch.point_size = 10.5;
}

fn compute_leak_strength(params: &SceneParams) -> f32 {
    if params.clean_mode {
        return 0.0;
    }
    if let Some(m) = params.merge {
        return m;
    }
    if params.reduced_motion {
        return 1.0;
    }
    let phase = params.time_sec % 8.0;
    if phase < 4.5 {
        smoothstep(0.4, 2.0, phase).max(0.55)
    } else {
        1.0 - smoothstep(4.5, 6.2, phase)
    }
}

fn spawn_leak_nodes(
    split: &SplitSummary,
    leak_strength: f32,
    rng: &mut SplitMix64,
    batch: &mut SceneBatch,
) -> (Vec<Vec3>, Vec<Vec3>) {
    let total = split.total_rows.max(1) as f32;
    let n_train = (((split.train_rows as f32) / total) * 36.0).round() as usize;
    let n_test = (36usize.saturating_sub(n_train)).max(6);
    let mut train_nodes = Vec::with_capacity(n_train);
    for i in 0..n_train {
        let p = Vec3::new(
            -0.65 - rng.next_f32() * 3.4,
            0.35 + rng.next_f32() * 2.2,
            (rng.next_f32() - 0.5) * 4.2,
        );
        let col = if i < 12 && leak_strength > 0.15 {
            lerp_rgb(BLUE, CORAL, leak_strength)
        } else {
            lerp_rgb(BLUE, EMERALD, 1.0 - leak_strength)
        };
        push_sphere_lit(batch, p, 0.10, 6, 8, col, 1.0);
        batch.push_point(p, [col[0], col[1], col[2], 0.95]);
        train_nodes.push(p);
    }
    let mut test_nodes = Vec::with_capacity(n_test);
    for _ in 0..n_test {
        let p = Vec3::new(
            0.65 + rng.next_f32() * 3.2,
            0.45 + rng.next_f32() * 2.2,
            (rng.next_f32() - 0.5) * 4.0,
        );
        push_sphere_lit(batch, p, 0.11, 6, 8, AMBER, 1.0);
        batch.push_point(p, [AMBER[0], AMBER[1], AMBER[2], 0.98]);
        test_nodes.push(p);
    }
    (train_nodes, test_nodes)
}

/// 5. `c3-leakage-beams` (C3 1.3.5): Future-to-past leakage beams piercing the temporal cutoff wall, then severed cleanly.
pub fn build_leakage_beams(split: &SplitSummary, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 3.0, 0.7);
    let leak_strength = compute_leak_strength(params);

    let wall_col = lerp_rgb(AMBER, EMERALD, 1.0 - leak_strength);
    push_box_lit(
        batch,
        Vec3::new(0.0, 1.65, 0.0),
        Vec3::new(0.05, 1.65, 2.55),
        wall_col,
        0.26,
        0.95,
    );

    let mut rng = SplitMix64::new(params.seed ^ 0xC3_135);
    let (train_nodes, test_nodes) = spawn_leak_nodes(split, leak_strength, &mut rng, batch);
    let leak_arcs = (((split.random_leaked_future as f32) / (split.test_rows.max(1) as f32)) * 15.0)
        .round()
        .max(4.0)
        .min(train_nodes.len() as f32) as usize;

    if leak_strength > 0.03 {
        for (i, &dst) in train_nodes.iter().take(leak_arcs).enumerate() {
            let src = test_nodes[i % test_nodes.len()];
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

/// 6. `c3-random-split-conveyor` (C3 2.1.2): Random 80/20 Bernoulli split conveyor interleaving train & test across time.
pub fn build_random_split_conveyor(
    split: &SplitSummary,
    params: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 5.0, 2.8, 0.7);
    let divert = anim_smooth(
        params.explode,
        params.reduced_motion,
        params.time_sec,
        0.6,
        3.2,
        0.55,
    );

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

    let n = split.conveyor_test_slots.len();
    let x0 = -4.1_f32;
    let dx = 8.2 / ((n - 1) as f32);

    for (i, (&is_test, &is_future)) in split
        .conveyor_test_slots
        .iter()
        .zip(&split.conveyor_is_future)
        .enumerate()
    {
        let x = x0 + (i as f32) * dx;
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
            // Training block staying on main belt (future-season blocks >= cutoff_season leak future data into train).
            let col = if is_future { AMBER } else { BLUE };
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

#[cfg(test)]
mod anim_ease_pins {
    use super::anim_ease;

    const TOL: f32 = 1e-6;

    #[test]
    fn override_beats_reduced_motion_and_motion() {
        assert!((anim_ease(Some(0.3), false, 0.0, 2.0, 0.0) - 0.3).abs() < TOL);
        assert!((anim_ease(Some(0.3), true, 0.0, 2.0, 0.0) - 0.3).abs() < TOL);
    }

    #[test]
    fn reduced_motion_without_override_is_one() {
        assert!((anim_ease(None, true, 0.0, 2.0, 0.0) - 1.0).abs() < TOL);
    }

    #[test]
    fn ratio_is_t_over_dur_through_ease_out_cubic() {
        assert!((anim_ease(None, false, 1.0, 2.0, 0.0) - 0.875).abs() < TOL);
        assert!((anim_ease(None, false, 2.0, 2.0, 0.0) - 1.0).abs() < TOL);
        assert!((anim_ease(None, false, 1.9, 2.0, 0.0) - 0.999_875).abs() < TOL);
        assert!((anim_ease(None, false, 1.0, 4.0, 0.0) - 0.578_125).abs() < TOL);
    }

    #[test]
    fn floor_clamps_ratio_from_below() {
        assert!((anim_ease(None, false, 0.0, 2.0, 0.5) - 0.875).abs() < TOL);
        assert!((anim_ease(None, false, 0.95, 2.0, 0.5) - 0.875).abs() < TOL);
        assert!((anim_ease(None, false, 1.05, 2.0, 0.5) - 0.892_828_125).abs() < TOL);
    }
}
