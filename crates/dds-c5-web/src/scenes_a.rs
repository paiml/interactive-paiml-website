//! Course 5 WebGL2 scene builders (Part A: Sims 1–6).
//!
//! 1. `c5-update-rule-layers` (1.1.4)
//! 2. `c5-order-date-slots` (1.2.2)
//! 3. `c5-recursive-cte-unroll` (1.2.3)
//! 4. `c5-check-towers` (1.2.5)
//! 5. `c5-sql-k-grid` (1.3.4)
//! 6. `c5-score-floor-cut` (2.1.4)

use crate::geom3d::{
    push_bar_lit, push_box_lit, push_ring, push_sphere_lit, push_studio_grid, push_terrain_quad,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, CORAL, EMERALD,
    TEXT_PRIMARY,
};
use crate::models::{C5QueryCache, ELO_BASE, HA_GRID, K_GRID};

/// Shared runtime animation & parameter state passed into each C5 scene builder.
#[derive(Clone, Debug)]
pub struct SceneParams {
    pub time_sec: f32,
    pub league_id: u16,
    pub season_idx: u8,
    pub min_starts: u8,
    pub inject_fail: bool,
    pub progress: Option<f32>,
    pub height: Option<f32>,
}

impl Default for SceneParams {
    fn default() -> Self {
        Self {
            time_sec: 0.0,
            league_id: 1,
            season_idx: 5,
            min_starts: 10,
            inject_fail: false,
            progress: None,
            height: None,
        }
    }
}

/// 1. `c5-update-rule-layers` (C5 1.1.4): Stacked SQL Elo rating checkpoints sampled evenly across a season.
pub fn build_update_rule_layers(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 2.4, 0.65);
    let layers = &cache.layers;
    let prog = p
        .progress
        .unwrap_or_else(|| smoothstep(0.0, 4.5, p.time_sec + 1.4));
    let n_vis = (((layers.len() as f32) * prog) as usize + 1)
        .min(layers.len())
        .max(1);

    for (li, row) in layers.iter().take(n_vis).enumerate() {
        let y = 0.20 + (li as f32) * 0.36;
        let frac = (li as f32) / (layers.len().max(2) - 1) as f32;
        let plate_col = lerp_rgb(BLUE, AMBER, frac);
        push_box_lit(
            batch,
            Vec3::new(0.0, y, 0.0),
            Vec3::new(3.1, 0.022, 1.05),
            plate_col,
            0.24,
            0.65,
        );

        let cols = row.len().max(2);
        for (ti, &elo) in row.iter().enumerate() {
            let x = -2.6 + (ti as f32 / (cols - 1) as f32) * 5.2;
            let z = ((ti % 2) as f32 - 0.5) * 0.72;
            let d = (elo - ELO_BASE) * 0.0055;
            let bar_col = if d >= 0.03 {
                EMERALD
            } else if d <= -0.03 {
                CORAL
            } else {
                BLUE
            };
            let bar_h = (0.16 + d.abs() * 0.6).clamp(0.08, 0.34);
            push_bar_lit(batch, x, z, 0.20, 0.20, y + 0.02, y + bar_h, bar_col);
            if li > 0 {
                batch.push_line(
                    Vec3::new(x, y - 0.34, z),
                    Vec3::new(x, y, z),
                    [plate_col[0], plate_col[1], plate_col[2], 0.55],
                );
            }
        }
    }
}

/// 2. `c5-order-date-slots` (C5 1.2.2): First 10 distinct `day_index` date slots (`0..10`) with up to 7 same-day match ID stacks per date (`rank_in_day < 7`, capped for visual legibility).
pub fn build_order_date_slots(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.2, 2.4, 0.65);
    let fall = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.9) / 3.2).clamp(0.2, 1.0)));

    // Each slot (0..10) is one distinct calendar day_index; same-day matches stack in Z and Y
    for &(slot, rank_in_day) in &cache.date_slots {
        if rank_in_day >= 7 {
            continue;
        }
        let x = -3.3 + f32::from(slot) * 0.74;
        let z = -1.35 + f32::from(rank_in_day) * 0.44;
        let target_y = 0.22 + f32::from(rank_in_day) * 0.26;
        let y = target_y + (1.0 - fall) * (1.8 + f32::from(rank_in_day) * 0.25);
        let col = if rank_in_day == 0 {
            AMBER
        } else if rank_in_day < 4 {
            BLUE
        } else {
            EMERALD
        };
        push_box_lit(
            batch,
            Vec3::new(x, y, z),
            Vec3::new(0.24, 0.11, 0.16),
            col,
            1.0,
            0.55,
        );
        batch.push_line(
            Vec3::new(x, 0.0, z),
            Vec3::new(x, y - 0.11, z),
            [col[0], col[1], col[2], 0.35],
        );
    }
    // Timeline rail
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.03, -1.75),
        Vec3::new(3.8, 0.03, 0.08),
        AMBER,
        1.0,
        0.6,
    );
}

/// 3. `c5-recursive-cte-unroll` (C5 1.2.3): Stacked recursive CTE season checkpoints linking each stratum to the prior checkpoint.
pub fn build_recursive_cte_unroll(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let layers = &cache.layers;
    let unroll = p
        .progress
        .unwrap_or_else(|| smoothstep(0.0, 5.0, p.time_sec + 1.8));
    let n_vis = (((layers.len() as f32) * unroll) as usize + 1)
        .min(layers.len())
        .max(1);

    for (li, row) in layers.iter().take(n_vis).enumerate() {
        let y = 0.18 + (li as f32) * 0.33;
        let radius = 2.45 - (li as f32) * 0.14;
        let frac = (li as f32) / (layers.len().max(2) - 1) as f32;
        let ring_col = lerp_rgb(BLUE, EMERALD, frac);
        push_ring(
            batch,
            Vec3::new(0.0, y, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            radius,
            32,
            [ring_col[0], ring_col[1], ring_col[2], 0.85],
        );
        push_box_lit(
            batch,
            Vec3::new(0.0, y, 0.0),
            Vec3::new(radius * 0.72, 0.014, radius * 0.72),
            ring_col,
            0.16,
            0.45,
        );

        let n_t = row.len().max(1);
        for (ti, &elo) in row.iter().enumerate() {
            let ang = std::f32::consts::TAU * (ti as f32) / (n_t as f32);
            let pt = Vec3::new(
                ang.cos() * radius * 0.82,
                y + 0.08,
                ang.sin() * radius * 0.82,
            );
            let col = if elo >= ELO_BASE + 8.0 {
                AMBER
            } else if elo <= ELO_BASE - 8.0 {
                CORAL
            } else {
                BLUE
            };
            push_sphere_lit(batch, pt, 0.095, 8, 10, col, 1.0);
            if li > 0 {
                let prev_r = 2.45 - ((li - 1) as f32) * 0.14;
                let prev_pt = Vec3::new(
                    ang.cos() * prev_r * 0.82,
                    y - 0.25,
                    ang.sin() * prev_r * 0.82,
                );
                batch.push_line(prev_pt, pt, [AMBER[0], AMBER[1], AMBER[2], 0.65]);
            }
        }
    }
}

/// 4. `c5-check-towers` (C5 1.2.5): Five SQL invariant guard towers (emerald pass / coral broken).
pub fn build_check_towers(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.2, 2.2, 0.7);
    let towers = &cache.towers;
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.0).clamp(0.2, 1.0)));

    for (i, tw) in towers.iter().enumerate() {
        let x = -3.0 + (i as f32) * 1.50;
        let h = (0.65 + tw.value_norm * 2.0) * grow;
        let col = if tw.passed { EMERALD } else { CORAL };
        push_bar_lit(batch, x, 0.0, 0.72, 0.72, 0.0, h, col);
        // Translucent guard shield housing
        push_box_lit(
            batch,
            Vec3::new(x, h * 0.5, 0.0),
            Vec3::new(0.46, h * 0.52, 0.46),
            col,
            0.14,
            0.55,
        );
        // Crown beacon + verification ring
        let crown = Vec3::new(x, h + 0.22, 0.0);
        push_sphere_lit(
            batch,
            crown,
            0.15,
            10,
            14,
            if tw.passed { AMBER } else { CORAL },
            1.0,
        );
        let r = 0.26 + 0.06 * (p.time_sec * 2.8 + i as f32).sin().abs();
        push_ring(
            batch,
            crown,
            Vec3::new(0.0, 1.0, 0.0),
            r,
            20,
            [col[0], col[1], col[2], 0.88],
        );
        batch.push_point(
            crown.add(Vec3::new(0.0, 0.24, 0.0)),
            [col[0], col[1], col[2], 0.92],
        );
    }
}

fn k_grid_point(
    src: &[[f32; 7]; 7],
    ki: usize,
    hi: usize,
    min_err: f32,
    span_err: f32,
    lift: f32,
    bias: f32,
) -> Vec3 {
    let x = -2.6 + (ki as f32 / (K_GRID.len() - 1) as f32) * 5.2;
    let z = -2.6 + (hi as f32 / (HA_GRID.len() - 1) as f32) * 5.2;
    let norm = ((src[ki][hi] - min_err) / span_err).clamp(0.0, 1.0);
    Vec3::new(x, (0.35 + norm * 2.25) * lift + bias, z)
}

fn push_k_grid_wireframe(
    batch: &mut SceneBatch,
    grid: &[[f32; 7]; 7],
    ref_grid: &[[f32; 7]; 7],
    min_err: f32,
    span_err: f32,
    lift: f32,
) {
    let cell_ok = |ki: usize, hi: usize| (grid[ki][hi] - ref_grid[ki][hi]).abs() <= 1e-4;
    let mut emit = |a: (usize, usize), b: (usize, usize)| {
        let ra = k_grid_point(ref_grid, a.0, a.1, min_err, span_err, lift, 0.015);
        let rb = k_grid_point(ref_grid, b.0, b.1, min_err, span_err, lift, 0.015);
        let wc = if cell_ok(a.0, a.1) && cell_ok(b.0, b.1) {
            EMERALD
        } else {
            CORAL
        };
        batch.push_line(ra, rb, [wc[0], wc[1], wc[2], 0.80]);
    };
    for ki in 0..K_GRID.len() {
        for hi in 0..HA_GRID.len() {
            if ki + 1 < K_GRID.len() {
                emit((ki, hi), (ki + 1, hi));
            }
            if hi + 1 < HA_GRID.len() {
                emit((ki, hi), (ki, hi + 1));
            }
        }
    }
}

/// 5. `c5-sql-k-grid` (C5 1.3.4): SQL `elo_params` 7×7 error basin with f64 precision-check wireframe covering all 49 cells.
pub fn build_sql_k_grid(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let kg = &cache.k_grid;
    let grid = &kg.grid;
    let ref_grid = &kg.ref_grid;
    let min_err = kg.min_mse;
    let max_err = grid
        .iter()
        .flatten()
        .chain(ref_grid.iter().flatten())
        .copied()
        .fold(min_err + 1e-4, f32::max);
    let span_err = (max_err - min_err).max(1e-5);
    let lift = p
        .height
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.0).clamp(0.25, 1.0)));

    let cell_norm =
        |ki: usize, hi: usize| -> f32 { ((grid[ki][hi] - min_err) / span_err).clamp(0.0, 1.0) };
    for ki in 0..(K_GRID.len() - 1) {
        for hi in 0..(HA_GRID.len() - 1) {
            let p00 = k_grid_point(grid, ki, hi, min_err, span_err, lift, 0.0);
            let p10 = k_grid_point(grid, ki + 1, hi, min_err, span_err, lift, 0.0);
            let p11 = k_grid_point(grid, ki + 1, hi + 1, min_err, span_err, lift, 0.0);
            let p01 = k_grid_point(grid, ki, hi + 1, min_err, span_err, lift, 0.0);
            let avg = (cell_norm(ki, hi)
                + cell_norm(ki + 1, hi)
                + cell_norm(ki + 1, hi + 1)
                + cell_norm(ki, hi + 1))
                * 0.25;
            let rgb = lerp_rgb(BLUE, AMBER, avg);
            push_terrain_quad(batch, p00, p10, p11, p01, rgb, 0.45);
        }
    }
    push_k_grid_wireframe(batch, grid, ref_grid, min_err, span_err, lift);

    let mp = k_grid_point(grid, kg.best_k, kg.best_h, min_err, span_err, lift, 0.0);
    push_sphere_lit(
        batch,
        mp.add(Vec3::new(0.0, 0.16, 0.0)),
        0.17,
        10,
        14,
        EMERALD,
        1.0,
    );
    push_ring(
        batch,
        mp.add(Vec3::new(0.0, 0.16, 0.0)),
        Vec3::new(0.0, 1.0, 0.0),
        0.34,
        24,
        [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.9],
    );
    batch.push_point(
        mp.add(Vec3::new(0.0, 0.38, 0.0)),
        [EMERALD[0], EMERALD[1], EMERALD[2], 0.95],
    );
}

/// 6. `c5-score-floor-cut` (C5 2.1.4): `HAVING starts >= 10` translucent cut plane excluding low-start players.
pub fn build_score_floor_cut(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.4, 0.65);
    let rows = &cache.mvp_all;
    let cut_x = -2.8 + (f32::from(p.min_starts) / 36.0) * 5.6;
    let plane_a = 0.24
        * p.progress
            .unwrap_or_else(|| smoothstep(0.0, 2.5, p.time_sec + 1.0));

    // Vertical min_starts floor cut plane
    push_box_lit(
        batch,
        Vec3::new(cut_x, 1.35, 0.0),
        Vec3::new(0.03, 1.35, 2.8),
        AMBER,
        plane_a,
        0.80,
    );

    for r in rows.iter().take(64) {
        let x = -2.8 + (f32::from(r.starts) / 36.0) * 5.6;
        let z = -2.2 + ((r.win_share - 0.1) / 1.05).clamp(0.0, 1.0) * 4.4;
        let y = (0.35 + r.score * 2.15).clamp(0.20, 2.75);
        let eligible = r.starts >= p.min_starts;
        let col = if eligible { EMERALD } else { CORAL };
        let alpha = if eligible { 1.0 } else { 0.45 };
        let rad = if eligible { 0.11 } else { 0.075 };
        push_sphere_lit(batch, Vec3::new(x, y, z), rad, 8, 10, col, alpha);
        batch.push_line(
            Vec3::new(x, 0.0, z),
            Vec3::new(x, y, z),
            [col[0], col[1], col[2], if eligible { 0.42 } else { 0.15 }],
        );
    }
}
