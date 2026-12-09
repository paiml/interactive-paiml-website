//! Course 4 WebGL2 scene builders (Part A: Sims 1–6).
//!
//! 1. `c4-elo-trajectory` (1.1.2)
//! 2. `c4-elo-update-vector` (1.1.4)
//! 3. `c4-season-replay-rating-space` (1.2.4)
//! 4. `c4-k-error-surface` (1.3.4)
//! 5. `c4-elo-vs-points-3d` (1.3.5)
//! 6. `c4-score-weight-plane` (2.1.4)

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_radial_pillar, push_ring, push_sphere_lit,
    push_studio_grid, push_terrain_quad,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, EMERALD,
    TEXT_PRIMARY,
};
use crate::models::{
    actual_home_score, elo_expected, sort_small_by, C4QueryCache, ELO_BASE, ELO_HOME_ADV_DEFAULT,
    ELO_K_DEFAULT, HA_GRID, K_GRID,
};

/// Shared runtime animation & parameter state passed into each C4 scene builder.
#[derive(Clone, Debug)]
pub struct SceneParams {
    pub time_sec: f32,
    pub league_id: u16,
    pub season_idx: u8,
    pub k_factor: f32,
    pub home_adv: f32,
    pub w_quality: Option<f32>,
    pub min_appearances: u8,
    pub progress: Option<f32>,
    pub height: Option<f32>,
}

impl Default for SceneParams {
    fn default() -> Self {
        Self {
            time_sec: 0.0,
            league_id: 1,
            season_idx: 5,
            k_factor: ELO_K_DEFAULT,
            home_adv: ELO_HOME_ADV_DEFAULT,
            w_quality: None,
            min_appearances: 12,
            progress: None,
            height: None,
        }
    }
}

fn push_elo_team_track(
    batch: &mut SceneBatch,
    hist: &[(f32, u16, u16)],
    prog: f32,
    col: [f32; 3],
    z: f32,
) {
    if hist.len() < 2 {
        return;
    }
    let max_steps = hist.len();
    let vis = (((max_steps - 1) as f32 * prog).round() as usize).clamp(1, max_steps - 1);
    let mut prev = Vec3::new(-3.4, 1.25, z);
    for s in 0..=vis {
        let frac = (s as f32) / ((max_steps - 1) as f32);
        let x = -3.4 + frac * 6.8;
        let y = (1.25 + (hist[s].0 - ELO_BASE) * 0.011).clamp(0.15, 2.9);
        let cur = Vec3::new(x, y, z);
        if s > 0 {
            let corner = Vec3::new(cur.x, prev.y, z);
            batch.push_line(prev, corner, [col[0], col[1], col[2], 0.92]);
            batch.push_line(corner, cur, [col[0], col[1], col[2], 0.92]);
            let dy = (cur.y - prev.y).abs();
            let bar_c = if cur.y >= prev.y { EMERALD } else { CORAL };
            if s % 2 == 0 {
                push_bar_lit(
                    batch,
                    x,
                    z,
                    0.11,
                    0.18,
                    0.0,
                    y,
                    lerp_rgb(col, bar_c, dy.min(0.45)),
                );
            }
        }
        if s == vis {
            push_sphere_lit(batch, cur, 0.14, 10, 14, col, 1.0);
            push_ring(
                batch,
                cur,
                Vec3::new(0.0, 1.0, 0.0),
                0.24,
                18,
                [col[0], col[1], col[2], 0.85],
            );
        }
        prev = cur;
    }
}

/// 1. `c4-elo-trajectory` (C4 1.1.2): Step-by-step Elo trajectory for two top clubs.
pub fn build_elo_trajectory(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 4.2, 2.2, 0.7);
    let mut states = cache.elo.0.clone();
    sort_small_by(&mut states, |a, b| b.elo.total_cmp(&a.elo));
    let n_show = states.len().min(2);
    let prog = p
        .progress
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.6) / 6.0).clamp(0.15, 1.0)));

    // 1500 baseline glass plane
    push_box_lit(
        batch,
        Vec3::new(0.0, 1.25, 0.0),
        Vec3::new(3.8, 0.012, 1.6),
        BLUE,
        0.10,
        0.35,
    );

    let colors = [AMBER, BLUE];
    let z_offsets = [-0.65_f32, 0.65_f32];
    for idx in 0..n_show {
        push_elo_team_track(
            batch,
            &states[idx].history,
            prog,
            colors[idx],
            z_offsets[idx],
        );
    }
}

/// Independent home and away Elo updates `(h_post - h_pre, a_post - a_pre)` for the single-match
/// zero-sum impulse demonstration (`c4-elo-update-vector`), shared by both the 3D scene builder
/// and the live DOM invariant readout.
#[must_use]
pub fn elo_update_vector_deltas(k_factor: f32, home_adv: f32, hg: u8, ag: u8) -> (f32, f32) {
    let home_pre = 1545.0_f32;
    let away_pre = 1480.0_f32;
    let exp_h = elo_expected(home_pre, away_pre, home_adv);
    let exp_a = elo_expected(away_pre, home_pre, -home_adv);
    let act_h = actual_home_score(hg, ag);
    let act_a = 1.0 - act_h;
    let home_post = home_pre + k_factor * (act_h - exp_h);
    let away_post = away_pre + k_factor * (act_a - exp_a);
    (home_post - home_pre, away_post - away_pre)
}

/// 2. `c4-elo-update-vector` (C4 1.1.4): Single-match zero-sum Elo impulse arrows.
pub fn build_elo_update_vector(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 2.4, 0.6);
    let (hg, ag) = cache.sample_goals;
    let (delta_h, delta_a) = elo_update_vector_deltas(p.k_factor, p.home_adv, hg, ag);
    let anim = p
        .progress
        .unwrap_or_else(|| smoothstep(0.0, 4.0, p.time_sec + 1.2));

    let h_base = 1.45_f32;
    let a_base = 1.18_f32;
    // Scale 0.0115 keeps |delta| * 0.0115 < 80 * 0.0115 = 0.92 < max_dh (0.93) across the entire
    // (K=5..=80, home_adv=0..=250) domain so K=20, K=40, K=60, and K=80 remain strictly distinct
    // without saturating against the monolith bounds.
    let max_dh = (h_base - 0.25)
        .min(2.9 - h_base)
        .min(a_base - 0.25)
        .min(2.9 - a_base);
    let dh = (delta_h * 0.0115 * anim).max(-max_dh).min(max_dh);
    let da = (delta_a * 0.0115 * anim).max(-max_dh).min(max_dh);

    // Applied delta slabs (independent home/away Elo updates): each club's opaque base
    // monolith stops at min(base, tip) so BOTH the winner's gain slab and the loser's
    // lost-Elo slab stack cleanly above their monoliths with zero occlusion.
    let h_col = if dh >= 0.0 { EMERALD } else { CORAL };
    let a_col = if da >= 0.0 { EMERALD } else { CORAL };
    let h_tip = h_base + dh;
    let a_tip = a_base + da;
    let h_lo = h_base.min(h_tip);
    let h_hi = h_base.max(h_tip).max(h_lo + 0.03);
    let a_lo = a_base.min(a_tip);
    let a_hi = a_base.max(a_tip).max(a_lo + 0.03);

    // Two club rating monoliths (stopping at post-update floor for the losing side)
    push_bar_lit(batch, -1.55, 0.0, 0.85, 0.85, 0.0, h_lo, BLUE);
    push_bar_lit(batch, 1.55, 0.0, 0.85, 0.85, 0.0, a_lo, AMBER);

    // Unoccluded equal-height delta slabs sitting cleanly above each monolith
    push_bar_lit(batch, -1.55, 0.0, 0.80, 0.80, h_lo, h_hi, h_col);
    push_bar_lit(batch, 1.55, 0.0, 0.80, 0.80, a_lo, a_hi, a_col);

    // Opposed vector shafts + arrowheads
    let dir_h = if dh >= 0.0 { 1.0 } else { -1.0 };
    push_radial_pillar(
        batch,
        Vec3::new(-1.55, h_base, 0.65),
        Vec3::new(0.0, dir_h, 0.0),
        0.09,
        dh.abs().max(0.25),
        8,
        h_col,
    );
    push_radial_pillar(
        batch,
        Vec3::new(1.55, a_base, 0.65),
        Vec3::new(0.0, -dir_h, 0.0),
        0.09,
        dh.abs().max(0.25),
        8,
        a_col,
    );

    // Central zero-sum conservation balance beam & verification ring
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.25, 0.0),
        Vec3::new(1.55, 0.05, 0.14),
        BORDER,
        1.0,
        0.5,
    );
    push_sphere_lit(batch, Vec3::new(0.0, 0.55, 0.0), 0.22, 12, 16, EMERALD, 1.0);
    let ring_r = 0.42 + 0.08 * (p.time_sec * 2.5).sin().abs();
    push_ring(
        batch,
        Vec3::new(0.0, 0.55, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        ring_r,
        24,
        [EMERALD[0], EMERALD[1], EMERALD[2], 0.9],
    );
    push_bezier_arc(
        batch,
        Vec3::new(-1.55, h_tip, 0.0),
        Vec3::new(1.55, a_tip, 0.0),
        Vec3::new(0.0, 2.65, 0.0),
        20,
        [AMBER[0], AMBER[1], AMBER[2], 0.85],
    );
}

fn replay_tier_color(rank: usize) -> [f32; 3] {
    if rank < 4 {
        AMBER
    } else if rank < 10 {
        EMERALD
    } else if rank < 16 {
        BLUE
    } else {
        CORAL
    }
}

/// 3. `c4-season-replay-rating-space` (C4 1.2.4): 20 teams moving in `(Elo, points, played)` space.
pub fn build_season_replay_rating_space(
    cache: &C4QueryCache,
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let mut states = cache.elo.0.clone();
    sort_small_by(&mut states, |a, b| b.points.cmp(&a.points));
    let prog = p
        .progress
        .unwrap_or_else(|| smoothstep(0.0, 8.0, (p.time_sec + 2.4) % 9.5));

    for (ti, st) in states.iter().enumerate() {
        if st.history.len() < 2 {
            continue;
        }
        let len = st.history.len();
        let vis = (((len - 1) as f32 * prog).round() as usize).clamp(1, len - 1);
        let rank_t = (ti as f32) / (states.len().max(2) - 1) as f32;
        let col = replay_tier_color(ti);

        let mut prev = Vec3::new(0.0, 0.05, -2.8);
        for s in 0..=vis {
            let (elo, pts, played) = st.history[s];
            let x = ((elo - ELO_BASE) * 0.017).clamp(-3.1, 3.1);
            let y = (f32::from(pts) / 90.0 * 2.75).clamp(0.08, 2.85);
            let z = -2.8 + (f32::from(played) / 38.0) * 5.6;
            let cur = Vec3::new(x, y, z);
            if s > 0 && ti < 12 {
                batch.push_line(prev, cur, [col[0], col[1], col[2], 0.52]);
            }
            if s == vis {
                let rad = 0.09 + 0.06 * (1.0 - rank_t);
                push_sphere_lit(batch, cur, rad, 8, 12, col, 1.0);
                batch.push_line(
                    cur,
                    Vec3::new(cur.x, 0.0, cur.z),
                    [col[0], col[1], col[2], 0.28],
                );
            }
            prev = cur;
        }
    }
}

/// 4. `c4-k-error-surface` (C4 1.3.4): 7×7 `(K, home_adv)` MSE surface with pulsing minimum.
pub fn build_k_error_surface(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let (grid, best_k, best_h, min_err) = cache.k_surface;
    let max_err = grid
        .iter()
        .flatten()
        .copied()
        .fold(min_err + 1e-4, f32::max);
    let lift = p
        .height
        .unwrap_or_else(|| ease_out_cubic(((p.time_sec + 0.8) / 3.2).clamp(0.25, 1.0)));

    let norm = |ki: usize, hi: usize| -> f32 {
        ((grid[ki][hi] - min_err) / (max_err - min_err).max(1e-5)).clamp(0.0, 1.0)
    };
    let pt = |ki: usize, hi: usize| -> Vec3 {
        let x = -2.6 + (ki as f32 / (K_GRID.len() - 1) as f32) * 5.2;
        let z = -2.6 + (hi as f32 / (HA_GRID.len() - 1) as f32) * 5.2;
        let y = (0.35 + norm(ki, hi) * 2.25) * lift;
        Vec3::new(x, y, z)
    };

    for ki in 0..(K_GRID.len() - 1) {
        for hi in 0..(HA_GRID.len() - 1) {
            let p00 = pt(ki, hi);
            let p10 = pt(ki + 1, hi);
            let p11 = pt(ki + 1, hi + 1);
            let p01 = pt(ki, hi + 1);
            let avg_n =
                (norm(ki, hi) + norm(ki + 1, hi) + norm(ki + 1, hi + 1) + norm(ki, hi + 1)) * 0.25;
            let rgb = if avg_n < 0.35 {
                lerp_rgb(EMERALD, BLUE, avg_n / 0.35)
            } else {
                lerp_rgb(BLUE, CORAL, (avg_n - 0.35) / 0.65)
            };
            push_terrain_quad(batch, p00, p10, p11, p01, rgb, 0.42);
        }
    }

    // Pulsing amber beacon at surface minimum
    let min_pos = pt(best_k, best_h);
    push_sphere_lit(
        batch,
        min_pos.add(Vec3::new(0.0, 0.14, 0.0)),
        0.16,
        10,
        14,
        AMBER,
        1.0,
    );
    push_bar_lit(
        batch,
        min_pos.x,
        min_pos.z,
        0.09,
        0.09,
        0.0,
        min_pos.y + 0.85,
        AMBER,
    );
    let r = 0.28 + 0.14 * (p.time_sec * 3.0).sin().abs();
    push_ring(
        batch,
        min_pos.add(Vec3::new(0.0, 0.14, 0.0)),
        Vec3::new(0.0, 1.0, 0.0),
        r,
        24,
        [AMBER[0], AMBER[1], AMBER[2], 0.92],
    );
}

fn push_agreement_plane(batch: &mut SceneBatch) {
    let p_a = Vec3::new(-2.6, 0.1, -2.6);
    let p_b = Vec3::new(2.6, 2.5, -2.6);
    let p_c = Vec3::new(2.6, 2.5, 2.6);
    let p_d = Vec3::new(-2.6, 0.1, 2.6);
    let norm = Vec3::new(-0.42, 0.91, 0.0);
    let col = [EMERALD[0], EMERALD[1], EMERALD[2], 0.18];
    batch.push_glass_tri(p_a, p_b, p_c, norm, col);
    batch.push_glass_tri(p_a, p_c, p_d, norm, col);
    batch.push_line(p_a, p_b, [EMERALD[0], EMERALD[1], EMERALD[2], 0.75]);
    batch.push_line(p_d, p_c, [EMERALD[0], EMERALD[1], EMERALD[2], 0.75]);
}

/// 5. `c4-elo-vs-points-3d` (C4 1.3.5): Points rank vs Elo rank with Spearman agreement plane.
pub fn build_elo_vs_points_3d(cache: &C4QueryCache, _p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.4, 3.4, 0.6);
    push_agreement_plane(batch);

    let states = &cache.elo.0;
    let n = states.len();
    if n == 0 {
        return;
    }

    let mut by_pts: Vec<usize> = (0..n).collect();
    sort_small_by(&mut by_pts, |&a, &b| {
        states[b].points.cmp(&states[a].points)
    });
    let mut by_elo: Vec<usize> = (0..n).collect();
    sort_small_by(&mut by_elo, |&a, &b| {
        states[b].elo.total_cmp(&states[a].elo)
    });

    let mut pts_rank = vec![0usize; n];
    let mut elo_rank = vec![0usize; n];
    for (r, &i) in by_pts.iter().enumerate() {
        pts_rank[i] = r;
    }
    for (r, &i) in by_elo.iter().enumerate() {
        elo_rank[i] = r;
    }

    let denom = n.saturating_sub(1).max(1) as f32;
    for i in 0..n {
        let fx = 1.0 - (pts_rank[i] as f32) / denom;
        let fy = 1.0 - (elo_rank[i] as f32) / denom;
        let x = -2.6 + fx * 5.2;
        let y = 0.1 + fy * 2.4;
        let z = (f32::from(states[i].goal_diff) * 0.045).clamp(-2.3, 2.3);
        let plane_y = 0.1 + fx * 2.4;
        let gap = (y - plane_y).abs();
        let col = if gap > 0.35 {
            CORAL
        } else if gap > 0.18 {
            AMBER
        } else {
            BLUE
        };
        let pt = Vec3::new(x, y, z);
        push_sphere_lit(batch, pt, 0.13, 10, 12, col, 1.0);
        batch.push_line(pt, Vec3::new(x, plane_y, z), [col[0], col[1], col[2], 0.85]);
        batch.push_point(
            Vec3::new(x, plane_y, z),
            [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.8],
        );
    }
}

/// 6. `c4-score-weight-plane` (C4 2.1.4): Tilting `w_quality * q_z + w_impact * i_z` score plane.
pub fn build_score_weight_plane(cache: &C4QueryCache, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.02, 3.6, 3.6, 0.6);
    let w_q = p
        .w_quality
        .unwrap_or_else(|| 0.50 + 0.20 * smoothstep(0.0, 5.0, p.time_sec + 1.5));
    let w_i = 1.0 - w_q;
    let vals = &cache.players;

    // Draw tilting translucent score plane over (quality_z, impact_z) in [-2.2, 2.2]
    let plane_pt = |qx: f32, iz: f32| -> Vec3 {
        let s = w_q * qx + w_i * iz;
        Vec3::new(qx * 1.15, (1.35 + s * 0.48).clamp(0.15, 2.85), iz * 1.15)
    };
    let c00 = plane_pt(-2.2, -2.2);
    let c10 = plane_pt(2.2, -2.2);
    let c11 = plane_pt(2.2, 2.2);
    let c01 = plane_pt(-2.2, 2.2);
    let n = Vec3::new(-w_q * 0.42, 1.0, -w_i * 0.42).normalize_or(Vec3::new(0.0, 1.0, 0.0));
    batch.push_glass_tri(c00, c10, c11, n, [AMBER[0], AMBER[1], AMBER[2], 0.22]);
    batch.push_glass_tri(c00, c11, c01, n, [AMBER[0], AMBER[1], AMBER[2], 0.22]);
    batch.push_line(c00, c10, [AMBER[0], AMBER[1], AMBER[2], 0.8]);
    batch.push_line(c10, c11, [AMBER[0], AMBER[1], AMBER[2], 0.8]);
    batch.push_line(c11, c01, [AMBER[0], AMBER[1], AMBER[2], 0.8]);
    batch.push_line(c01, c00, [AMBER[0], AMBER[1], AMBER[2], 0.8]);

    for (idx, v) in vals.iter().take(48).enumerate() {
        let qx = v.quality_z.clamp(-2.2, 2.2);
        let iz = v.impact_z.clamp(-2.2, 2.2);
        let sc = w_q * v.quality_z + w_i * v.impact_z;
        let y = (1.35 + sc * 0.48).clamp(0.15, 2.85);
        let pos = Vec3::new(qx * 1.15, y, iz * 1.15);
        let col = if idx < 5 {
            AMBER
        } else if idx < 15 {
            EMERALD
        } else {
            BLUE
        };
        let rad = if idx < 5 { 0.13 } else { 0.08 };
        push_sphere_lit(batch, pos, rad, 8, 10, col, 1.0);
        batch.push_line(
            pos,
            Vec3::new(pos.x, 0.0, pos.z),
            [col[0], col[1], col[2], 0.35],
        );
    }
}
