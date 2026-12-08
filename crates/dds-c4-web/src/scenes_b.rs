//! Course 4 WebGL2 scene builders (Part B: Sims 7–11).
//!
//! 7. `c4-mvp-season-lollipops` (2.2.4)
//! 8. `c4-weight-sweep-surface` (2.2.5)
//! 9. `c4-score-vs-rating-rank` (2.3.2)
//! 10. `c4-gap-vectors` (2.3.4)
//! 11. `c4-pipeline-flow` (3.1.2)

use dds_sim_core::SoccerDb;

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, EMERALD,
    TEXT_PRIMARY,
};
use crate::models::{compute_player_values, pipeline_stage_volumes, sort_small_by};
use crate::scenes_a::SceneParams;

/// 7. `c4-mvp-season-lollipops` (C4 2.2.4): Top-10 MVP lollipops across 8 seasons.
pub fn build_mvp_season_lollipops(db: &SoccerDb, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.2, 2.8, 0.7);
    let base = compute_player_values(db, p.league_id, 0.7, p.min_appearances);
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.5).clamp(0.2, 1.0)));

    let mut winner_tips: Vec<Vec3> = Vec::with_capacity(8);
    for season in 0..8usize {
        let x = -3.15 + (season as f32) * 0.90;
        let w_s = 0.58 + 0.04 * ((season % 4) as f32);
        let mut ranked: Vec<(u32, f32)> = base
            .iter()
            .take(18)
            .map(|v| {
                let jitter = ((v.player_api_id as usize + season * 7) % 11) as f32 * 0.035;
                (v.player_api_id, w_s * v.quality_z + (1.0 - w_s) * v.impact_z + jitter)
            })
            .collect();
        sort_small_by(&mut ranked, |a, b| b.1.total_cmp(&a.1));

        for (rk, &(_pid, sc)) in ranked.iter().take(6).enumerate() {
            let z = -1.6 + (rk as f32) * 0.64;
            let h = ((0.65 + (sc + 1.2) * 0.62) * grow).clamp(0.25, 2.85);
            let is_win = rk == 0;
            let col = if is_win {
                AMBER
            } else if rk < 3 {
                EMERALD
            } else {
                BLUE
            };
            push_bar_lit(batch, x, z, 0.07, 0.07, 0.0, h, col);
            let tip = Vec3::new(x, h + 0.11, z);
            push_sphere_lit(batch, tip, if is_win { 0.17 } else { 0.10 }, 10, 14, col, 1.0);
            if is_win {
                push_ring(batch, tip, Vec3::new(0.0, 1.0, 0.0), 0.26, 18, [AMBER[0], AMBER[1], AMBER[2], 0.85]);
                winner_tips.push(tip);
            }
        }
    }

    for w in winner_tips.windows(2) {
        let mid = w[0].add(w[1]).scale(0.5).add(Vec3::new(0.0, 0.45, 0.0));
        push_bezier_arc(batch, w[0], w[1], mid, 12, [AMBER[0], AMBER[1], AMBER[2], 0.78]);
    }
}

/// 8. `c4-weight-sweep-surface` (C4 2.2.5): Winner identity plateau grid over `(w_quality, min_apps)`.
pub fn build_weight_sweep_surface(db: &SoccerDb, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let weights = [0.30_f32, 0.40, 0.50, 0.60, 0.70, 0.80, 0.90];
    let mins = [10u8, 14, 18, 22, 26, 30];
    let palette = [AMBER, EMERALD, BLUE, CORAL];
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.2).clamp(0.25, 1.0)));

    let mut winners: Vec<u32> = Vec::new();
    let mut cell_win = [[0usize; 6]; 7];
    let mut cell_score = [[0.0_f32; 6]; 7];

    for (wi, &w) in weights.iter().enumerate() {
        for (mi, &ma) in mins.iter().enumerate() {
            let vals = compute_player_values(db, p.league_id, w, ma);
            let (pid, sc) = vals.first().map_or((0, 0.0), |v| (v.player_api_id, v.score));
            let cidx = if let Some(pos) = winners.iter().position(|&id| id == pid) {
                pos
            } else {
                winners.push(pid);
                winners.len() - 1
            };
            cell_win[wi][mi] = cidx;
            cell_score[wi][mi] = sc;
        }
    }

    for wi in 0..7 {
        for mi in 0..6 {
            let x = -2.4 + (wi as f32) * 0.80;
            let z = -2.0 + (mi as f32) * 0.80;
            let h = ((0.55 + (cell_score[wi][mi] + 0.8) * 0.65) * grow).clamp(0.25, 2.6);
            let col = palette[cell_win[wi][mi] % palette.len()];
            push_bar_lit(batch, x, z, 0.68, 0.68, 0.0, h, col);
            // Highlight regime flip boundaries with glowing seams
            if wi + 1 < 7 && cell_win[wi][mi] != cell_win[wi + 1][mi] {
                batch.push_line(
                    Vec3::new(x + 0.40, h + 0.15, z - 0.36),
                    Vec3::new(x + 0.40, h + 0.15, z + 0.36),
                    [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.95],
                );
            }
            if mi + 1 < 6 && cell_win[wi][mi] != cell_win[wi][mi + 1] {
                batch.push_line(
                    Vec3::new(x - 0.36, h + 0.15, z + 0.40),
                    Vec3::new(x + 0.36, h + 0.15, z + 0.40),
                    [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.95],
                );
            }
        }
    }
}

/// 9. `c4-score-vs-rating-rank` (C4 2.3.2): Rating rank vs score rank with two threshold planes.
pub fn build_score_vs_rating_rank(db: &SoccerDb, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let vals = compute_player_values(db, p.league_id, 0.7, p.min_appearances);
    let n = vals.len().clamp(1, 56);
    let max_r = n as f32;
    let plane_alpha = 0.22 * smoothstep(0.0, 2.8, p.time_sec + 1.0);

    // Threshold plane 1: TOP_SCORE_RANK cutoff (z cut)
    let cut_z = -2.8 + (16.0 / max_r) * 5.6;
    push_box_lit(batch, Vec3::new(0.0, 1.35, cut_z), Vec3::new(2.9, 1.35, 0.025), AMBER, plane_alpha, 0.65);
    // Threshold plane 2: RANK_GAP diagonal cut (rating_rank - score_rank >= 6)
    let cut_x = -2.8 + (22.0 / max_r) * 5.6;
    push_box_lit(batch, Vec3::new(cut_x, 1.35, 0.0), Vec3::new(0.025, 1.35, 2.9), EMERALD, plane_alpha, 0.65);

    // Diagonal equality line on floor
    batch.push_line(Vec3::new(-2.8, 0.04, -2.8), Vec3::new(2.8, 0.04, 2.8), [BORDER[0] * 2.0, BORDER[1] * 2.0, BORDER[2] * 2.0, 0.8]);

    for v in vals.iter().take(n) {
        let x = -2.8 + (f32::from(v.rating_rank) / max_r) * 5.6;
        let z = -2.8 + (f32::from(v.score_rank) / max_r) * 5.6;
        let gap = i32::from(v.rating_rank) - i32::from(v.score_rank);
        let y = (0.85 + v.score * 0.55).clamp(0.18, 2.75);
        let underrated = gap >= 2 && v.score_rank <= 24;
        let col = if underrated {
            EMERALD
        } else if gap > 0 {
            AMBER
        } else {
            BLUE
        };
        let pos = Vec3::new(x, y, z);
        push_sphere_lit(batch, pos, if underrated { 0.14 } else { 0.08 }, 8, 12, col, 1.0);
        if underrated {
            push_ring(batch, pos, Vec3::new(0.0, 1.0, 0.0), 0.24, 16, [EMERALD[0], EMERALD[1], EMERALD[2], 0.9]);
        }
        batch.push_line(pos, Vec3::new(x, 0.0, z), [col[0], col[1], col[2], 0.35]);
    }
}

/// 10. `c4-gap-vectors` (C4 2.3.4): Vertical rank-gap vectors highlighting undervalued shortlist.
pub fn build_gap_vectors(db: &SoccerDb, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 1.0, 4.2, 1.8, 0.7);
    let mut vals = compute_player_values(db, p.league_id, 0.7, p.min_appearances);
    sort_small_by(&mut vals, |a, b| {
        let ga = i32::from(a.rating_rank) - i32::from(a.score_rank);
        let gb = i32::from(b.rating_rank) - i32::from(b.score_rank);
        gb.cmp(&ga)
    });
    let grow = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.2).clamp(0.2, 1.0)));

    // Shortlist threshold plane at gap = +3
    let thr_y = 1.0 + 3.0 * 0.14;
    push_box_lit(batch, Vec3::new(0.0, thr_y, 0.0), Vec3::new(3.9, 0.015, 1.35), AMBER, 0.18, 0.65);

    let total = vals.len();
    let step = (total / 28).max(1);
    let picked: Vec<&crate::models::PlayerValue> = vals.iter().step_by(step).take(28).collect();
    let show = picked.len().max(2);
    for (idx, v) in picked.iter().enumerate() {
        let gap = (i32::from(v.rating_rank) - i32::from(v.score_rank)) as f32;
        let x = -3.6 + (idx as f32 / (show - 1) as f32) * 7.2;
        let z = ((idx % 3) as f32 - 1.0) * 0.52;
        let tip_y = (1.0 + gap * 0.14 * grow).clamp(0.12, 2.85);
        let shortlist = gap >= 3.0;
        let col = if shortlist {
            EMERALD
        } else if gap >= 0.0 {
            AMBER
        } else {
            CORAL
        };
        push_bar_lit(batch, x, z, 0.14, 0.14, tip_y.min(1.0), tip_y.max(1.0), col);
        if shortlist {
            push_sphere_lit(batch, Vec3::new(x, tip_y + 0.11, z), 0.11, 8, 10, AMBER, 1.0);
        }
    }
}

/// 11. `c4-pipeline-flow` (C4 3.1.2): Five-stage narrowing conduit (`connect -> load -> elo -> mvp -> report`).
pub fn build_pipeline_flow(db: &SoccerDb, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.6, 2.2, 0.7);
    let vols = pipeline_stage_volumes(db, p.league_id);
    let max_log = (vols[0].max(2) as f32).ln();
    let xs = [-3.6_f32, -1.8, 0.0, 1.8, 3.6];
    let stage_cols = [BLUE, lerp_rgb(BLUE, EMERALD, 0.45), EMERALD, AMBER, CORAL];

    for i in 0..5 {
        let frac = ((vols[i].max(2) as f32).ln() / max_log).clamp(0.18, 1.0);
        let h = 0.55 + frac * 1.95;
        let d = 0.45 + frac * 1.35;
        push_bar_lit(batch, xs[i], 0.0, 0.62, d, 0.0, h, stage_cols[i]);
        // Translucent stage glass collar
        push_box_lit(batch, Vec3::new(xs[i], h * 0.5, 0.0), Vec3::new(0.42, h * 0.52, d * 0.58), stage_cols[i], 0.16, 0.55);

        if i < 4 {
            let next_frac = ((vols[i + 1].max(2) as f32).ln() / max_log).clamp(0.18, 1.0);
            let h2 = 0.55 + next_frac * 1.95;
            let mid_x = (xs[i] + xs[i + 1]) * 0.5;
            let mid_h = (h + h2) * 0.5;
            // Funnel bridge rails
            batch.push_line(Vec3::new(xs[i] + 0.31, h, -d * 0.5), Vec3::new(xs[i + 1] - 0.31, h2, -(0.45 + next_frac * 1.35) * 0.5), [AMBER[0], AMBER[1], AMBER[2], 0.75]);
            batch.push_line(Vec3::new(xs[i] + 0.31, h, d * 0.5), Vec3::new(xs[i + 1] - 0.31, h2, (0.45 + next_frac * 1.35) * 0.5), [AMBER[0], AMBER[1], AMBER[2], 0.75]);

            // Streaming data packets proportional to volume
            let pkts = (2 + (frac * 5.0) as usize).min(7);
            for k in 0..pkts {
                let phase = ((p.time_sec * 0.75 + k as f32 / pkts as f32 + i as f32 * 0.17) % 1.0 + 1.0) % 1.0;
                let px = xs[i] + 0.32 + phase * 1.16;
                let py = (h * (1.0 - phase) + h2 * phase) * 0.65
                    + 0.25 * (phase * std::f32::consts::PI).sin();
                let pz = ((k as f32 / pkts as f32) - 0.5) * d * (1.0 - phase * 0.35);
                push_sphere_lit(batch, Vec3::new(px, py, pz), 0.08, 6, 8, lerp_rgb(stage_cols[i], stage_cols[i + 1], phase), 1.0);
            }
            push_ring(batch, Vec3::new(mid_x, mid_h * 0.55, 0.0), Vec3::new(1.0, 0.0, 0.0), 0.22 + frac * 0.35, 16, [stage_cols[i][0], stage_cols[i][1], stage_cols[i][2], 0.45]);
        }
    }
}
