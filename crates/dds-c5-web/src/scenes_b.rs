//! Course 5 WebGL2 scene builders (Part B: Sims 7–11).
//!
//! 7. `c5-team-elo-colors` (2.2.3)
//! 8. `c5-sql-params-sweep` (2.2.5)
//! 9. `c5-rank-ribbons` (2.3.2)
//! 10. `c5-score-breakdown-stacks` (2.3.5)
//! 11. `c5-view-dag` (3.1.2)

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, CORAL, EMERALD,
    TEXT_PRIMARY,
};
use crate::models::{is_sql_shortlist, C5QueryCache, ELO_BASE};
use crate::scenes_a::SceneParams;

/// 7. `c5-team-elo-colors` (C5 2.2.3): Player scores colored in 3D bands by joined team Elo.
pub fn build_team_elo_colors(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.4, 0.65);
    let rows = &cache.mvp_elig;
    let fade = p
        .progress
        .unwrap_or_else(|| smoothstep(0.0, 2.8, p.time_sec + 1.2));

    for r in rows.iter().take(60) {
        let x = -2.8 + ((r.win_share - 0.1) / 1.05).clamp(0.0, 1.0) * 5.6;
        let y = (0.30 + r.score * 2.25).clamp(0.20, 2.80);
        let elo_t = ((r.team_elo - (ELO_BASE - 85.0)) / 170.0).clamp(0.0, 1.0);
        let z = -2.4 + elo_t * 4.8;
        let band_col = if elo_t > 0.66 {
            AMBER
        } else if elo_t > 0.42 {
            EMERALD
        } else if elo_t > 0.22 {
            BLUE
        } else {
            CORAL
        };
        let col = lerp_rgb(BLUE, band_col, fade);
        let pos = Vec3::new(x, y, z);
        push_sphere_lit(batch, pos, 0.10 + elo_t * 0.04, 8, 12, col, 1.0);
        batch.push_line(pos, Vec3::new(x, 0.0, z), [col[0], col[1], col[2], 0.35]);
    }

    // Translucent high-Elo band highlight plane
    push_box_lit(
        batch,
        Vec3::new(0.0, 1.35, 1.45),
        Vec3::new(3.1, 1.15, 0.85),
        AMBER,
        0.09,
        0.42,
    );
}

/// 8. `c5-sql-params-sweep` (C5 2.2.5): SQL `params` CTE sensitivity surface over `(w_rating, min_starts)` using a 4-color cyclic palette with luminous boundary seams separating every adjacent winner change.
pub fn build_sql_params_sweep(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.8, 3.8, 0.65);
    let palette = [AMBER, EMERALD, BLUE, CORAL];
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.0).clamp(0.25, 1.0)));
    let (cell_w, cell_s) = &cache.mvp_sweep;

    for wi in 0..7 {
        for si in 0..6 {
            let x = -2.4 + (wi as f32) * 0.80;
            let z = -2.0 + (si as f32) * 0.80;
            let h = ((0.55 + cell_s[wi][si] * 1.95) * grow).clamp(0.30, 2.65);
            let col = palette[cell_w[wi][si] % palette.len()];
            push_bar_lit(batch, x, z, 0.66, 0.66, 0.0, h, col);
            if wi + 1 < 7 && cell_w[wi][si] != cell_w[wi + 1][si] {
                batch.push_line(
                    Vec3::new(x + 0.40, h + 0.14, z - 0.35),
                    Vec3::new(x + 0.40, h + 0.14, z + 0.35),
                    [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.95],
                );
            }
            if si + 1 < 6 && cell_w[wi][si] != cell_w[wi][si + 1] {
                batch.push_line(
                    Vec3::new(x - 0.35, h + 0.14, z + 0.40),
                    Vec3::new(x + 0.35, h + 0.14, z + 0.40),
                    [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.95],
                );
            }
        }
    }
}

/// 9. `c5-rank-ribbons` (C5 2.3.2): Two parallel 3D rails (`rating_rank` -> `score_rank`) linked by crossing Bezier ribbons.
pub fn build_rank_ribbons(cache: &C5QueryCache, _p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.2, 2.6, 0.7);
    let rows = &cache.mvp_elig;

    // Left rail (rating_rank) and right rail (score_rank)
    push_box_lit(
        batch,
        Vec3::new(-2.8, 0.18, 0.0),
        Vec3::new(0.14, 0.18, 2.3),
        BLUE,
        1.0,
        0.55,
    );
    push_box_lit(
        batch,
        Vec3::new(2.8, 0.18, 0.0),
        Vec3::new(0.14, 0.18, 2.3),
        AMBER,
        1.0,
        0.55,
    );

    let n = rows.len().min(18);
    if n == 0 {
        return;
    }
    let slice = &rows[..n];
    let mut by_rat: Vec<usize> = (0..n).collect();
    crate::models::sort_small_by(&mut by_rat, |&a, &b| {
        slice[a].rating_rank.cmp(&slice[b].rating_rank)
    });
    let mut left_slot = [0usize; 18];
    for (slot, &i) in by_rat.iter().enumerate() {
        left_slot[i] = slot;
    }
    let denom = n.saturating_sub(1).max(1) as f32;

    for idx in 0..n {
        let zl = -2.1 + (left_slot[idx] as f32 / denom) * 4.2;
        let zr = -2.1 + (idx as f32 / denom) * 4.2;
        let delta = left_slot[idx] as i32 - idx as i32;
        let col = if delta >= 2 {
            EMERALD
        } else {
            lerp_rgb(CORAL, BLUE, ((delta as f32 + 6.0) / 8.0).clamp(0.0, 1.0))
        };
        let a = Vec3::new(-2.8, 0.42 + (idx as f32) * 0.08, zl);
        let b = Vec3::new(2.8, 0.42 + (idx as f32) * 0.08, zr);
        let arch = 0.65 + (delta.unsigned_abs() as f32 * 0.14).min(1.3);
        let ctrl = Vec3::new(0.0, a.y + arch, (zl + zr) * 0.5);
        push_sphere_lit(batch, a, 0.085, 6, 8, BLUE, 1.0);
        push_sphere_lit(batch, b, 0.085, 6, 8, AMBER, 1.0);
        batch.push_point(ctrl, [col[0], col[1], col[2], 0.85]);
        // Thick multi-strand glowing ribbon
        for off in [-0.04_f32, 0.0, 0.04] {
            let dv = Vec3::new(0.0, off, 0.0);
            push_bezier_arc(
                batch,
                a.add(dv),
                b.add(dv),
                ctrl.add(dv),
                18,
                [col[0], col[1], col[2], 0.88],
            );
        }
    }
}

/// 10. `c5-score-breakdown-stacks` (C5 2.3.5): Shortlisted top-6 players (`is_sql_shortlist`, matching `c5-view-dag`) split into proportional `0.7*rating_norm` + `0.3*win_share` blocks.
pub fn build_score_breakdown_stacks(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.4, 2.2, 0.7);
    let rows = &cache.mvp_elig;
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.2).clamp(0.2, 1.0)));

    for (i, r) in rows
        .iter()
        .filter(|r| is_sql_shortlist(r))
        .take(6)
        .enumerate()
    {
        let x = -3.25 + (i as f32) * 1.30;
        let h_rat = (0.7 * r.rating_norm.max(0.0) * 2.4 * grow).max(0.01);
        let h_win = (0.3 * r.win_share.max(0.0) * 2.4 * grow).max(0.01);
        // Bottom block: 0.7 * rating (sky blue)
        push_bar_lit(batch, x, 0.0, 0.76, 0.76, 0.0, h_rat, BLUE);
        // Top block: 0.3 * win_share (amber-gold)
        push_bar_lit(
            batch,
            x,
            0.0,
            0.72,
            0.72,
            h_rat + 0.04,
            h_rat + 0.04 + h_win,
            AMBER,
        );
        // Seam ring separating the two SQL terms
        push_ring(
            batch,
            Vec3::new(x, h_rat + 0.02, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            0.50,
            20,
            [EMERALD[0], EMERALD[1], EMERALD[2], 0.85],
        );
        push_sphere_lit(
            batch,
            Vec3::new(x, h_rat + h_win + 0.20, 0.0),
            0.11,
            8,
            12,
            EMERALD,
            1.0,
        );
    }
}

/// 11. `c5-view-dag` (C5 3.1.2): 7-view SQL dependency DAG (`elo_params`..`shortlist`) with volume-scaled monoliths.
pub fn build_view_dag(cache: &C5QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.6, 2.8, 0.75);
    let counts = cache.dag;
    let max_log = (counts.iter().copied().max().unwrap_or(10) as f32)
        .ln()
        .max(1.0);
    let positions = [
        Vec3::new(-3.6, 0.0, -1.1), // 0: elo_params
        Vec3::new(-3.6, 0.0, 1.1),  // 1: elo_sides
        Vec3::new(-1.5, 0.0, 0.0),  // 2: elo_rec
        Vec3::new(0.4, 0.0, -1.1),  // 3: team_elo
        Vec3::new(0.4, 0.0, 1.1),   // 4: mvp_inputs
        Vec3::new(2.2, 0.0, 0.0),   // 5: mvp_scores
        Vec3::new(3.8, 0.0, 0.0),   // 6: shortlist
    ];
    let cols = [BLUE, BLUE, EMERALD, EMERALD, AMBER, AMBER, CORAL];
    let edges = [(0, 2), (1, 2), (2, 3), (3, 5), (4, 5), (5, 6)];
    let wave = ((p.time_sec * 0.45) % 1.0 + 1.0) % 1.0;

    let mut tops = [Vec3::new(0.0, 0.0, 0.0); 7];
    for i in 0..7 {
        let frac = ((counts[i].max(2) as f32).ln() / max_log).clamp(0.22, 1.0);
        let h = 0.48 + frac * 2.15;
        push_bar_lit(
            batch,
            positions[i].x,
            positions[i].z,
            0.68,
            0.68,
            0.0,
            h,
            cols[i],
        );
        push_box_lit(
            batch,
            Vec3::new(positions[i].x, h * 0.5, positions[i].z),
            Vec3::new(0.42, h * 0.52, 0.42),
            cols[i],
            0.14,
            0.55,
        );
        tops[i] = Vec3::new(positions[i].x, h + 0.10, positions[i].z);
        push_sphere_lit(batch, tops[i], 0.11, 8, 10, cols[i], 1.0);
    }

    for (ei, &(u, v)) in edges.iter().enumerate() {
        let a = tops[u];
        let b = tops[v];
        let ctrl = a.add(b).scale(0.5).add(Vec3::new(0.0, 0.65, 0.0));
        push_bezier_arc(batch, a, b, ctrl, 16, [AMBER[0], AMBER[1], AMBER[2], 0.85]);
        let pt_t = ((wave + ei as f32 * 0.16) % 1.0 + 1.0) % 1.0;
        let omt = 1.0 - pt_t;
        let pk = a
            .scale(omt * omt)
            .add(ctrl.scale(2.0 * omt * pt_t))
            .add(b.scale(pt_t * pt_t));
        push_sphere_lit(batch, pk, 0.09, 6, 8, TEXT_PRIMARY, 1.0);
    }
}
