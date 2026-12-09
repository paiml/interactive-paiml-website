//! Course 4 WebGL2 scene builders (Part B: Sims 7–11).
//!
//! 7. `c4-mvp-season-lollipops` (2.2.4)
//! 8. `c4-weight-sweep-surface` (2.2.5)
//! 9. `c4-score-vs-rating-rank` (2.3.2)
//! 10. `c4-gap-vectors` (2.3.4)
//! 11. `c4-pipeline-flow` (3.1.2)

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, EMERALD,
    TEXT_PRIMARY,
};
use crate::models::{
    is_underrated_shortlist, sort_small_by, C4QueryCache, SHORTLIST_MAX_SCORE_RANK,
    UNDERRATED_MIN_GAP,
};
use crate::scenes_a::SceneParams;

fn push_season_lollipops(
    batch: &mut SceneBatch,
    ranked: &[(u32, f32)],
    x: f32,
    grow: f32,
) -> Option<Vec3> {
    let mut winner_tip = None;
    for (rk, &(_pid, sc)) in ranked.iter().take(6).enumerate() {
        let z = -1.6 + (rk as f32) * 0.64;
        let h = ((0.65 + (sc + 1.2) * 0.62) * grow).clamp(0.25, 2.85);
        let col = if rk == 0 {
            AMBER
        } else if rk < 3 {
            EMERALD
        } else {
            BLUE
        };
        push_bar_lit(batch, x, z, 0.07, 0.07, 0.0, h, col);
        let tip = Vec3::new(x, h + 0.11, z);
        push_sphere_lit(
            batch,
            tip,
            if rk == 0 { 0.17 } else { 0.10 },
            10,
            14,
            col,
            1.0,
        );
        if rk == 0 {
            push_ring(
                batch,
                tip,
                Vec3::new(0.0, 1.0, 0.0),
                0.26,
                18,
                [AMBER[0], AMBER[1], AMBER[2], 0.85],
            );
            winner_tip = Some(tip);
        }
    }
    winner_tip
}

/// 7. `c4-mvp-season-lollipops` (C4 2.2.4): Top-6 MVP lollipops across 8 seasons derived from per-season snapshots and team Elo.
pub fn build_mvp_season_lollipops(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.2, 2.8, 0.7);
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.5).clamp(0.2, 1.0)));
    let active_season = usize::from(p.season_idx.min(7));

    let mut winner_tips: [Option<Vec3>; 8] = [None; 8];
    for season in 0..8usize {
        let x = -3.15 + (season as f32) * 0.90;
        if season == active_season {
            push_box_lit(
                batch,
                Vec3::new(x, 0.03, 0.0),
                Vec3::new(0.36, 0.02, 1.95),
                AMBER,
                0.28,
                0.6,
            );
        }
        winner_tips[season] = push_season_lollipops(batch, &cache.season_mvps[season], x, grow);
    }

    for pair in winner_tips.windows(2) {
        if let (Some(a), Some(b)) = (pair[0], pair[1]) {
            let mid = a.add(b).scale(0.5).add(Vec3::new(0.0, 0.45, 0.0));
            push_bezier_arc(batch, a, b, mid, 12, [AMBER[0], AMBER[1], AMBER[2], 0.78]);
        }
    }
}

fn push_sweep_seams(
    batch: &mut SceneBatch,
    cell_win: &[[usize; 6]; 7],
    wi: usize,
    mi: usize,
    x: f32,
    z: f32,
    h: f32,
) {
    let c = [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.95];
    if wi + 1 < 7 && cell_win[wi][mi] != cell_win[wi + 1][mi] {
        batch.push_line(
            Vec3::new(x + 0.40, h + 0.15, z - 0.36),
            Vec3::new(x + 0.40, h + 0.15, z + 0.36),
            c,
        );
    }
    if mi + 1 < 6 && cell_win[wi][mi] != cell_win[wi][mi + 1] {
        batch.push_line(
            Vec3::new(x - 0.36, h + 0.15, z + 0.40),
            Vec3::new(x + 0.36, h + 0.15, z + 0.40),
            c,
        );
    }
}

/// 8. `c4-weight-sweep-surface` (C4 2.2.5): Winner identity plateau grid over `(w_quality, min_apps)`.
pub fn build_weight_sweep_surface(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let palette = [AMBER, EMERALD, BLUE, CORAL];
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.2).clamp(0.25, 1.0)));
    let (cell_win, cell_score) = &cache.weight_sweep;

    for wi in 0..7 {
        for mi in 0..6 {
            let x = -2.4 + (wi as f32) * 0.80;
            let z = -2.0 + (mi as f32) * 0.80;
            let h = ((0.55 + (cell_score[wi][mi] + 0.8) * 0.65) * grow).clamp(0.25, 2.6);
            push_bar_lit(
                batch,
                x,
                z,
                0.68,
                0.68,
                0.0,
                h,
                palette[cell_win[wi][mi] % palette.len()],
            );
            push_sweep_seams(batch, cell_win, wi, mi, x, z, h);
        }
    }
}

const RANK_PLOT_HALF: f32 = 2.55;

fn push_rank_scatter_point(batch: &mut SceneBatch, v: &crate::models::PlayerValue, max_r: f32) {
    let span = RANK_PLOT_HALF * 2.0;
    let x = -RANK_PLOT_HALF + (f32::from(v.rating_rank) / max_r) * span;
    let z = -RANK_PLOT_HALF + (f32::from(v.score_rank) / max_r) * span;
    let gap = i32::from(v.rating_rank) - i32::from(v.score_rank);
    let y = (0.85 + v.score * 0.55).clamp(0.18, 2.75);
    let underrated = is_underrated_shortlist(v);
    let col = if underrated {
        EMERALD
    } else if gap > 0 {
        AMBER
    } else {
        BLUE
    };
    let pos = Vec3::new(x, y, z);
    push_sphere_lit(
        batch,
        pos,
        if underrated { 0.14 } else { 0.08 },
        8,
        12,
        col,
        1.0,
    );
    if underrated {
        push_ring(
            batch,
            pos,
            Vec3::new(0.0, 1.0, 0.0),
            0.24,
            16,
            [EMERALD[0], EMERALD[1], EMERALD[2], 0.9],
        );
    }
    batch.push_line(pos, Vec3::new(x, 0.0, z), [col[0], col[1], col[2], 0.35]);
}

fn push_rank_threshold_planes(batch: &mut SceneBatch, max_r: f32, plane_alpha: f32) {
    let span = RANK_PLOT_HALF * 2.0;
    // Threshold plane 1: exact score_rank <= SHORTLIST_MAX_SCORE_RANK (24) cut
    let cut_z = -RANK_PLOT_HALF + (f32::from(SHORTLIST_MAX_SCORE_RANK).min(max_r) / max_r) * span;
    push_box_lit(
        batch,
        Vec3::new(0.0, 1.35, cut_z),
        Vec3::new(RANK_PLOT_HALF + 0.05, 1.35, 0.022),
        AMBER,
        plane_alpha,
        0.65,
    );
    // Threshold plane 2: exact diagonal cut rating_rank - score_rank == UNDERRATED_MIN_GAP (3)
    let gap_off = (UNDERRATED_MIN_GAP as f32 / max_r).min(1.0) * span;
    let d0 = Vec3::new(-RANK_PLOT_HALF + gap_off, 0.0, -RANK_PLOT_HALF);
    let d1 = Vec3::new(RANK_PLOT_HALF, 0.0, RANK_PLOT_HALF - gap_off);
    let d2 = Vec3::new(RANK_PLOT_HALF, 2.7, RANK_PLOT_HALF - gap_off);
    let d3 = Vec3::new(-RANK_PLOT_HALF + gap_off, 2.7, -RANK_PLOT_HALF);
    let diag_n = Vec3::new(-0.707, 0.0, 0.707);
    let gc = [EMERALD[0], EMERALD[1], EMERALD[2], plane_alpha];
    batch.push_glass_tri(d0, d1, d2, diag_n, gc);
    batch.push_glass_tri(d0, d2, d3, diag_n, gc);
    batch.push_line(d0, d1, [EMERALD[0], EMERALD[1], EMERALD[2], 0.85]);
    batch.push_line(d3, d2, [EMERALD[0], EMERALD[1], EMERALD[2], 0.85]);
}

/// 9. `c4-score-vs-rating-rank` (C4 2.3.2): Rating rank vs score rank with two aligned threshold planes.
pub fn build_score_vs_rating_rank(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let vals = &cache.players;
    let n = vals.len().min(56);
    let max_r = f32::from(
        vals.iter()
            .take(n)
            .map(|v| v.rating_rank.max(v.score_rank))
            .max()
            .unwrap_or(1)
            .max(1),
    );
    let plane_alpha = 0.22 * smoothstep(0.0, 2.8, p.time_sec + 1.0);
    push_rank_threshold_planes(batch, max_r, plane_alpha);

    // Diagonal equality line on floor (rating_rank == score_rank)
    batch.push_line(
        Vec3::new(-RANK_PLOT_HALF, 0.04, -RANK_PLOT_HALF),
        Vec3::new(RANK_PLOT_HALF, 0.04, RANK_PLOT_HALF),
        [BORDER[0] * 2.0, BORDER[1] * 2.0, BORDER[2] * 2.0, 0.8],
    );

    for v in vals.iter().take(n) {
        push_rank_scatter_point(batch, v, max_r);
    }
}

fn select_gap_vector_players(
    players: &[crate::models::PlayerValue],
) -> Vec<&crate::models::PlayerValue> {
    let mut shortlist: Vec<&crate::models::PlayerValue> = players
        .iter()
        .filter(|v| is_underrated_shortlist(v))
        .collect();
    sort_small_by(&mut shortlist, |a, b| {
        let ga = i32::from(a.rating_rank) - i32::from(a.score_rank);
        let gb = i32::from(b.rating_rank) - i32::from(b.score_rank);
        gb.cmp(&ga).then_with(|| a.score_rank.cmp(&b.score_rank))
    });
    shortlist.truncate(20);

    let mut contrast: Vec<&crate::models::PlayerValue> = players
        .iter()
        .filter(|v| !is_underrated_shortlist(v))
        .collect();
    sort_small_by(&mut contrast, |a, b| {
        let ga = i32::from(a.rating_rank) - i32::from(a.score_rank);
        let gb = i32::from(b.rating_rank) - i32::from(b.score_rank);
        ga.cmp(&gb).then_with(|| b.score_rank.cmp(&a.score_rank))
    });
    contrast.truncate(8);

    shortlist.extend(contrast);
    shortlist
}

/// 10. `c4-gap-vectors` (C4 2.3.4): Vertical rank-gap vectors for the top-20 undervalued shortlist plus lowest-gap contrast bars.
pub fn build_gap_vectors(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    let baseline_y = 1.45_f32;
    let span = 1.25_f32;
    push_studio_grid(batch, baseline_y, 4.2, 1.8, 0.7);
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.2).clamp(0.2, 1.0)));

    let picked = select_gap_vector_players(&cache.players);
    let max_abs_gap = picked
        .iter()
        .map(|v| (i32::from(v.rating_rank) - i32::from(v.score_rank)).abs())
        .max()
        .unwrap_or(UNDERRATED_MIN_GAP)
        .max(UNDERRATED_MIN_GAP) as f32;

    // Shortlist threshold plane at gap = +UNDERRATED_MIN_GAP (+3) aligned with dynamic scale
    let thr_y = baseline_y + (UNDERRATED_MIN_GAP as f32 / max_abs_gap) * span;
    push_box_lit(
        batch,
        Vec3::new(0.0, thr_y, 0.0),
        Vec3::new(3.9, 0.015, 1.35),
        AMBER,
        0.18,
        0.65,
    );

    let show = picked.len().max(2);
    for (idx, v) in picked.iter().enumerate() {
        let gap = (i32::from(v.rating_rank) - i32::from(v.score_rank)) as f32;
        let x = -3.6 + (idx as f32 / (show - 1) as f32) * 7.2;
        let z = ((idx % 3) as f32 - 1.0) * 0.52;
        let tip_y = baseline_y + (gap / max_abs_gap) * span * grow;
        let shortlist = is_underrated_shortlist(v);
        let col = if shortlist {
            EMERALD
        } else if gap >= 0.0 {
            AMBER
        } else {
            CORAL
        };
        push_bar_lit(
            batch,
            x,
            z,
            0.14,
            0.14,
            tip_y.min(baseline_y),
            tip_y.max(baseline_y),
            col,
        );
        if shortlist {
            push_sphere_lit(
                batch,
                Vec3::new(x, tip_y + 0.11, z),
                0.11,
                8,
                10,
                AMBER,
                1.0,
            );
        }
    }
}

/// 11. `c4-pipeline-flow` (C4 3.1.2): Five-stage narrowing conduit (`connect -> load -> elo -> mvp -> report`).
pub fn build_pipeline_flow(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.6, 2.2, 0.7);
    let vols = cache.pipeline;
    let max_log = (vols[0].max(2) as f32).ln();
    let xs = [-3.6_f32, -1.8, 0.0, 1.8, 3.6];
    let stage_cols = [BLUE, lerp_rgb(BLUE, EMERALD, 0.45), EMERALD, AMBER, CORAL];

    for i in 0..5 {
        let frac = ((vols[i].max(2) as f32).ln() / max_log).clamp(0.18, 1.0);
        let h = 0.55 + frac * 1.95;
        let d = 0.45 + frac * 1.35;
        push_bar_lit(batch, xs[i], 0.0, 0.62, d, 0.0, h, stage_cols[i]);
        // Translucent stage glass collar
        push_box_lit(
            batch,
            Vec3::new(xs[i], h * 0.5, 0.0),
            Vec3::new(0.42, h * 0.52, d * 0.58),
            stage_cols[i],
            0.16,
            0.55,
        );

        if i < 4 {
            let next_frac = ((vols[i + 1].max(2) as f32).ln() / max_log).clamp(0.18, 1.0);
            let h2 = 0.55 + next_frac * 1.95;
            let mid_x = (xs[i] + xs[i + 1]) * 0.5;
            let mid_h = (h + h2) * 0.5;
            // Funnel bridge rails
            batch.push_line(
                Vec3::new(xs[i] + 0.31, h, -d * 0.5),
                Vec3::new(xs[i + 1] - 0.31, h2, -(0.45 + next_frac * 1.35) * 0.5),
                [AMBER[0], AMBER[1], AMBER[2], 0.75],
            );
            batch.push_line(
                Vec3::new(xs[i] + 0.31, h, d * 0.5),
                Vec3::new(xs[i + 1] - 0.31, h2, (0.45 + next_frac * 1.35) * 0.5),
                [AMBER[0], AMBER[1], AMBER[2], 0.75],
            );

            // Streaming data packets proportional to volume
            let pkts = (2 + (frac * 5.0) as usize).min(7);
            for k in 0..pkts {
                let phase = ((p.time_sec * 0.75 + k as f32 / pkts as f32 + i as f32 * 0.17) % 1.0
                    + 1.0)
                    % 1.0;
                let px = xs[i] + 0.32 + phase * 1.16;
                let py = (h * (1.0 - phase) + h2 * phase) * 0.65
                    + 0.25 * (phase * std::f32::consts::PI).sin();
                let pz = ((k as f32 / pkts as f32) - 0.5) * d * (1.0 - phase * 0.35);
                push_sphere_lit(
                    batch,
                    Vec3::new(px, py, pz),
                    0.08,
                    6,
                    8,
                    lerp_rgb(stage_cols[i], stage_cols[i + 1], phase),
                    1.0,
                );
            }
            push_ring(
                batch,
                Vec3::new(mid_x, mid_h * 0.55, 0.0),
                Vec3::new(1.0, 0.0, 0.0),
                0.22 + frac * 0.35,
                16,
                [stage_cols[i][0], stage_cols[i][1], stage_cols[i][2], 0.45],
            );
        }
    }
}
