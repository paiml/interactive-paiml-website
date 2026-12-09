//! Course 2 WebGL2 scene builders (Part B: Sims 7–11).
//!
//! 7. `c2-season-monte-carlo-cloud` (C2 2.2.5)
//! 8. `c2-confounder-planes` (C2 2.3.2)
//! 9. `c2-zscore-shelf` (C2 2.3.5)
//! 10. `c2-league-z-terrain` (C2 3.1.3)
//! 11. `c2-bootstrap-cloud` (C2 3.1.4)

use std::f32::consts::TAU;

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
    push_terrain_quad,
};
use crate::math3d::{
    lerp_rgb, SceneBatch, Vec3, AMBER, BLUE, CORAL, ELEV, EMERALD, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::scenes_a::{anim_ease, anim_smooth, SceneParams};
use crate::stats::{BootstrapCloud, ConfounderData, LeagueZMatrix, MonteCarloSeasons, PlayerZRow};

fn push_simplex_ellipse(
    batch: &mut SceneBatch,
    center: Vec3,
    basis_u: Vec3,
    basis_v: Vec3,
    rgba: [f32; 4],
) {
    let segs = 40usize;
    let pt = |ang: f32| -> Vec3 {
        center
            .add(basis_u.scale(ang.cos()))
            .add(basis_v.scale(ang.sin()))
    };
    for i in 0..segs {
        let a0 = TAU * (i as f32) / (segs as f32);
        let a1 = TAU * ((i + 1) as f32) / (segs as f32);
        batch.push_line(pt(a0), pt(a1), rgba);
    }
}

fn mc_mahalanobis_2d(dh: f32, dd: f32, mc: &MonteCarloSeasons) -> f32 {
    let vh = (mc.sd_hw * mc.sd_hw).max(1.0);
    let vd = (mc.sd_dr * mc.sd_dr).max(1.0);
    let c = mc.cov_hd;
    let det = (vh * vd - c.powi(2)).max(1.0);
    let q = (vd * dh * dh - 2.0 * c * dh * dd + vh * dd * dd) / det;
    q.max(0.0).sqrt()
}

fn mc_point_color(idx: usize, maha: f32) -> [f32; 4] {
    let col = if idx == 0 {
        AMBER
    } else if maha <= 1.25 {
        EMERALD
    } else if maha <= 2.1 {
        BLUE
    } else {
        CORAL
    };
    [col[0], col[1], col[2], if idx == 0 { 1.0 } else { 0.82 }]
}

/// Number of Monte Carlo seasons currently rendered on canvas (shared by scene & readout).
#[must_use]
pub(crate) fn monte_carlo_shown(mc: &MonteCarloSeasons, p: &SceneParams) -> usize {
    let frac = anim_smooth(p.bar_scale, p.reduced_motion, p.time_sec, 0.0, 4.0, 0.55);
    let len = mc.seasons.len();
    (((len as f32) * frac).round() as usize)
        .clamp(1, len.max(1))
        .min(len)
}

/// 7. `c2-season-monte-carlo-cloud` (C2 2.2.5): 1,000 seeded Poisson seasons on the `hw + dr + aw = 380` simplex plane with correlated 2D covariance ellipses.
pub fn build_season_monte_carlo_cloud(
    mc: &MonteCarloSeasons,
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, -0.2, 4.2, 4.2, 0.7);
    let ell_show = anim_smooth(p.explode, p.reduced_motion, p.time_sec, 1.8, 4.2, 0.45);

    let shown = monte_carlo_shown(mc, p);
    let center = Vec3::new(0.0, 1.55, 0.0);
    let scale = 0.075_f32;

    for (idx, &(hw, dr, aw)) in mc.seasons.iter().take(shown).enumerate() {
        let dh = f32::from(hw) - mc.mean_hw;
        let dd = f32::from(dr) - mc.mean_dr;
        let da = f32::from(aw) - mc.mean_aw;
        let pos = Vec3::new(
            center.x + dh * scale,
            center.y + dd * scale,
            center.z + da * scale,
        );
        let maha = mc_mahalanobis_2d(dh, dd, mc);
        batch.push_point(pos, mc_point_color(idx, maha));
    }

    // Highlight Season #1 as a solid amber hero sphere ("any real season table is one draw").
    let (h0, d0, a0) = mc.seasons[0];
    let p0 = Vec3::new(
        center.x + (f32::from(h0) - mc.mean_hw) * scale,
        center.y + (f32::from(d0) - mc.mean_dr) * scale,
        center.z + (f32::from(a0) - mc.mean_aw) * scale,
    );
    push_sphere_lit(batch, p0, 0.14, 10, 14, AMBER, 1.0);
    batch.push_line(center, p0, [AMBER[0], AMBER[1], AMBER[2], 0.90]);

    // Central mean beacon + exact Cholesky in-plane covariance ellipses on dh + dd + da = 0.
    push_sphere_lit(batch, center, 0.11, 8, 12, TEXT_PRIMARY, 1.0);
    let l11 = mc.sd_hw;
    let l21 = mc.cov_hd / l11.max(1.0);
    let l22 = (mc.sd_dr * mc.sd_dr - l21 * l21).max(1.0).sqrt();
    let s1 = scale * ell_show;
    // Columns of Cholesky factor lifted onto simplex plane da = -(dh + dd).
    let basis_u = Vec3::new(l11 * s1, l21 * s1, -(l11 + l21) * s1);
    let basis_v = Vec3::new(0.0, l22 * s1, -l22 * s1);
    push_simplex_ellipse(
        batch,
        center,
        basis_u,
        basis_v,
        [AMBER[0], AMBER[1], AMBER[2], 0.92],
    );
    push_simplex_ellipse(
        batch,
        center,
        basis_u.scale(2.0),
        basis_v.scale(2.0),
        [EMERALD[0], EMERALD[1], EMERALD[2], 0.72],
    );
    batch.point_size = 9.5;
}

/// 8. `c2-confounder-planes` (C2 2.3.2): Team-season scatter + pooled OLS plane vs per-league planes.
pub fn build_confounder_planes(
    conf: &ConfounderData,
    params: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 4.4, 3.6, 0.7);
    let pooled_in = anim_smooth(
        params.plane_sweep,
        params.reduced_motion,
        params.time_sec,
        0.6,
        2.6,
        0.45,
    );
    let within_in = anim_smooth(
        params.merge,
        params.reduced_motion,
        params.time_sec,
        2.0,
        4.2,
        0.45,
    );

    let map_x = |avg_g: f32| -> f32 { ((avg_g - 1.35) * 2.9).clamp(-3.6, 3.6) };
    let map_y = |ppg: f32| -> f32 { (ppg * 1.35).clamp(0.15, 3.5) };
    let map_z = |lid: u16| -> f32 { (f32::from(lid) - 6.0) * 0.52 };

    let palette = [AMBER, EMERALD, BLUE, CORAL];
    for pt in &conf.points {
        let col = palette[usize::from(pt.league_id.saturating_sub(1)) % palette.len()];
        let pos = Vec3::new(map_x(pt.avg_goals), map_y(pt.ppg), map_z(pt.league_id));
        batch.push_point(pos, [col[0], col[1], col[2], 0.92]);
    }

    // Pooled fit plane spanning all leagues (CORAL translucent sheet).
    let (g0, g1) = (0.55_f32, 2.35_f32);
    let py0 = map_y(conf.pooled_intercept + conf.pooled_slope * g0);
    let py1 = map_y(conf.pooled_intercept + conf.pooled_slope * g1);
    let (x0, x1) = (map_x(g0), map_x(g1));
    let plane_n = Vec3::new(py0 - py1, x1 - x0, 0.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let p_col = [CORAL[0], CORAL[1], CORAL[2], 0.28 * pooled_in];
    let pa = Vec3::new(x0, py0, -2.7);
    let pb = Vec3::new(x1, py1, -2.7);
    let pc = Vec3::new(x1, py1, 2.7);
    let pd = Vec3::new(x0, py0, 2.7);
    batch.push_glass_tri(pa, pb, pc, plane_n, p_col);
    batch.push_glass_tri(pa, pc, pd, plane_n, p_col);
    batch.push_line(pa, pb, [CORAL[0], CORAL[1], CORAL[2], 0.85 * pooled_in]);
    batch.push_line(pd, pc, [CORAL[0], CORAL[1], CORAL[2], 0.85 * pooled_in]);

    // Per-league within-group slope ribbons at distinct league Z tiers.
    for (idx, &(sl, ic)) in conf.league_fits.iter().enumerate() {
        let lid = (idx as u16) + 1;
        let lz = map_z(lid);
        let y0 = map_y(ic + sl * g0);
        let y1 = map_y(ic + sl * g1);
        let selected = lid == params.league_id;
        let col = if selected {
            AMBER
        } else {
            palette[idx % palette.len()]
        };
        let rib_n = Vec3::new(y0 - y1, x1 - x0, 0.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
        let half_z = if selected { 0.20 } else { 0.14 };
        let qa = Vec3::new(x0, y0, lz - half_z);
        let qb = Vec3::new(x1, y1, lz - half_z);
        let qc = Vec3::new(x1, y1, lz + half_z);
        let qd = Vec3::new(x0, y0, lz + half_z);
        let gc = [
            col[0],
            col[1],
            col[2],
            (if selected { 0.65 } else { 0.42 }) * within_in,
        ];
        batch.push_glass_tri(qa, qb, qc, rib_n, gc);
        batch.push_glass_tri(qa, qc, qd, rib_n, gc);
        batch.push_line(
            Vec3::new(x0, y0 + 0.015, lz),
            Vec3::new(x1, y1 + 0.015, lz),
            [col[0], col[1], col[2], 0.95 * within_in],
        );
    }
    batch.point_size = 11.5;
}

pub(crate) fn sort_player_ranks(rows: &[PlayerZRow], wt: f32) -> [usize; 16] {
    let mut order: [usize; 16] = std::array::from_fn(|i| i);
    let n = rows.len().min(16);
    for i in 1..n {
        let idx = order[i];
        let sc = wt * rows[idx].z_overall + (1.0 - wt) * rows[idx].z_potential;
        let mut j = i;
        while j > 0 {
            let prev = order[j - 1];
            let sp = wt * rows[prev].z_overall + (1.0 - wt) * rows[prev].z_potential;
            if sp >= sc {
                break;
            }
            order[j] = prev;
            j -= 1;
        }
        order[j] = idx;
    }
    let mut rank = [0usize; 16];
    for (r, &idx) in order[..n].iter().enumerate() {
        rank[idx] = r;
    }
    rank
}

fn push_zscore_pillar(row: &PlayerZRow, ranks: (usize, usize), w: f32, batch: &mut SceneBatch) {
    let (base_r, cur_r) = ranks;
    let spacing = 0.52_f32;
    let x0 = -3.9_f32;
    let r0 = base_r as f32;
    let r1 = cur_r as f32;
    let rx = x0 + r1 * spacing;
    let score = w * row.z_overall + (1.0 - w) * row.z_potential;
    let h_tot = (0.65 + score * 0.95).clamp(0.35, 3.2);
    let h_ov = (h_tot * w).max(0.15);

    let moved = cur_r != base_r;
    let top_col = if cur_r < 3 {
        AMBER
    } else if moved {
        EMERALD
    } else {
        BLUE
    };
    push_bar_lit(batch, rx, 0.0, 0.34, 0.36, 0.16, 0.16 + h_ov, AMBER);
    push_bar_lit(
        batch,
        rx,
        0.0,
        0.34,
        0.36,
        0.16 + h_ov,
        0.16 + h_tot,
        top_col,
    );
    batch.push_point(
        Vec3::new(rx, 0.24 + h_tot, 0.0),
        [top_col[0], top_col[1], top_col[2], 1.0],
    );
    if moved {
        let x_old = x0 + r0 * spacing;
        let x_new = x0 + r1 * spacing;
        push_bezier_arc(
            batch,
            Vec3::new(x_old, 0.20, 0.58),
            Vec3::new(x_new, 0.20, 0.58),
            Vec3::new(
                f32::midpoint(x_old, x_new),
                0.65 + 0.08 * (r1 - r0).abs(),
                0.95,
            ),
            12,
            [EMERALD[0], EMERALD[1], EMERALD[2], 0.80],
        );
    }
}

/// Effective weight `w in [0.0, 1.0]` for `c2-zscore-shelf` (shared across geometry, label, and readout).
#[must_use]
pub(crate) fn zscore_weight(p: &SceneParams) -> f32 {
    p.weight_override.unwrap_or_else(|| {
        p.merge.map_or_else(
            || 0.50 + 0.25 * (p.time_sec * 0.75).sin(),
            |m| 0.20 + 0.65 * m.clamp(0.0, 1.0),
        )
    })
}

/// 9. `c2-zscore-shelf` (C2 2.3.5): Ranked player z-score shelf ordered at the live weight `w`.
pub fn build_zscore_shelf(rows: &[PlayerZRow], p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 2.4, 0.7);
    let w = zscore_weight(p);
    let rank_base = sort_player_ranks(rows, 0.50);
    let rank_cur = sort_player_ranks(rows, w);

    push_box_lit(
        batch,
        Vec3::new(0.0, 0.08, 0.0),
        Vec3::new(4.3, 0.08, 0.95),
        ELEV,
        1.0,
        0.45,
    );
    for (idx, row) in rows.iter().enumerate() {
        push_zscore_pillar(row, (rank_base[idx], rank_cur[idx]), w, batch);
    }
    batch.point_size = 11.0;
}

fn terrain_z_point(
    mat: &LeagueZMatrix,
    l: usize,
    s: usize,
    morph: f32,
    h_scale: f32,
) -> (Vec3, f32) {
    let raw_y = (mat.raw_gpm[l][s] - 2.65) * 1.75;
    let z_y = mat.z_scores[l][s] * 0.58;
    let val = (raw_y * (1.0 - morph) + z_y * morph) * h_scale;
    (
        Vec3::new(
            -3.6 + (l as f32) * 0.72,
            1.25 + val,
            -2.73 + (s as f32) * 0.78,
        ),
        val,
    )
}

fn push_z_peak_pins(
    mat: &LeagueZMatrix,
    league_id: u16,
    morph: f32,
    h_scale: f32,
    batch: &mut SceneBatch,
) {
    let sel_l = usize::from(league_id.saturating_sub(1)).min(10);
    for s in 0..7usize {
        let (a, _) = terrain_z_point(mat, sel_l, s, morph, h_scale);
        let (b, _) = terrain_z_point(mat, sel_l, s + 1, morph, h_scale);
        let lift = Vec3::new(0.0, 0.05, 0.0);
        batch.push_line(
            a.add(lift),
            b.add(lift),
            [AMBER[0], AMBER[1], AMBER[2], 1.0],
        );
    }
    for l in 0..11usize {
        for s in 0..8usize {
            let (pt, v) = terrain_z_point(mat, l, s, morph, h_scale);
            if v > 0.65 || (l == sel_l && s == 0) {
                let top = Vec3::new(pt.x, pt.y + 0.34, pt.z);
                batch.push_line(pt, top, [AMBER[0], AMBER[1], AMBER[2], 0.85]);
                batch.push_point(top, [AMBER[0], AMBER[1], AMBER[2], 1.0]);
            }
        }
    }
}

/// Effective morph factor for `c2-league-z-terrain`: `0.0` = raw goals/match, `1.0` = within-league z-score.
#[must_use]
pub(crate) fn terrain_morph(p: &SceneParams) -> f32 {
    p.merge.unwrap_or(if p.z_mode { 1.0 } else { 0.0 })
}

/// 10. `c2-league-z-terrain` (C2 3.1.3): 11 leagues × 8 seasons within-league z-score terrain + z=0 plane.
pub fn build_league_z_terrain(mat: &LeagueZMatrix, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.35, 4.6, 3.6, 0.7);
    let h_scale = anim_ease(p.height, p.reduced_motion, p.time_sec, 2.6, 0.25);
    let morph = terrain_morph(p);

    // Reference baseline plane: z = 0 in z-mode; 2.65 goals/match league average in raw mode.
    push_box_lit(
        batch,
        Vec3::new(0.0, 1.25, 0.0),
        Vec3::new(3.95, 0.012, 3.0),
        TEXT_MUTED,
        0.14,
        0.48,
    );
    for l in 0..10usize {
        for s in 0..7usize {
            let (p00, v00) = terrain_z_point(mat, l, s, morph, h_scale);
            let (p10, v10) = terrain_z_point(mat, l + 1, s, morph, h_scale);
            let (p11, v11) = terrain_z_point(mat, l + 1, s + 1, morph, h_scale);
            let (p01, v01) = terrain_z_point(mat, l, s + 1, morph, h_scale);
            let avg = (v00 + v10 + v11 + v01) * 0.25;
            let col = if avg >= 0.0 {
                lerp_rgb(EMERALD, AMBER, (avg / 0.95).clamp(0.0, 1.0))
            } else {
                lerp_rgb(BLUE, CORAL, (-avg / 0.95).clamp(0.0, 1.0))
            };
            push_terrain_quad(batch, p00, p10, p11, p01, col, 0.42);
        }
    }
    push_z_peak_pins(mat, p.league_id, morph, h_scale, batch);
    batch.point_size = 10.0;
}

fn sample_in_ci(sample: [f32; 3], boot: &BootstrapCloud) -> bool {
    (0..3).all(|k| sample[k] >= boot.ci_lo[k] && sample[k] <= boot.ci_hi[k])
}

/// Number of bootstrap resamples currently rendered on canvas (shared by scene & readout).
#[must_use]
pub(crate) fn bootstrap_shown(boot: &BootstrapCloud, p: &SceneParams) -> usize {
    let frac = anim_smooth(p.bar_scale, p.reduced_motion, p.time_sec, 0.0, 3.8, 0.55);
    let len = boot.samples.len();
    (((len as f32) * frac).round() as usize)
        .clamp(20, len.max(20))
        .min(len)
}

/// 11. `c2-bootstrap-cloud` (C2 3.1.4): 2,000 bootstrap resamples + 3D 95% confidence bounding box.
pub fn build_bootstrap_cloud(boot: &BootstrapCloud, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.2, 4.2, 4.2, 0.7);
    let box_in = anim_smooth(p.explode, p.reduced_motion, p.time_sec, 1.8, 4.2, 0.45);

    let shown = bootstrap_shown(boot, p);
    let origin = Vec3::new(0.0, 1.65, 0.0);
    let map = |pt: [f32; 3]| -> Vec3 {
        Vec3::new(
            origin.x + (pt[0] - boot.median[0]) * 12.5,
            origin.y + (pt[1] - boot.median[1]) * 14.0,
            origin.z + (pt[2] - boot.median[2]) * 24.0,
        )
    };

    for &sample in boot.samples.iter().take(shown) {
        let inside = sample_in_ci(sample, boot);
        let pos = map(sample);
        let col = if inside {
            lerp_rgb(BLUE, EMERALD, ((pos.y - 0.5) / 2.2).clamp(0.0, 1.0))
        } else {
            CORAL
        };
        batch.push_point(
            pos,
            [col[0], col[1], col[2], if inside { 0.72 } else { 0.92 }],
        );
    }

    let p_lo = map(boot.ci_lo);
    let p_hi = map(boot.ci_hi);
    let b_center = p_lo.add(p_hi).scale(0.5);
    let b_half = p_hi.sub(p_lo).scale(0.5 * box_in.max(0.25));
    push_box_lit(batch, b_center, b_half, AMBER, 0.14 * box_in, 0.92 * box_in);
    push_sphere_lit(batch, origin, 0.13, 10, 14, AMBER, 1.0);
    push_ring(
        batch,
        Vec3::new(origin.x, -0.17, origin.z),
        Vec3::new(0.0, 1.0, 0.0),
        b_half.x.max(0.45),
        24,
        [AMBER[0], AMBER[1], AMBER[2], 0.58 * box_in],
    );
    batch.push_line(
        origin,
        Vec3::new(origin.x, -0.17, origin.z),
        [AMBER[0], AMBER[1], AMBER[2], 0.55],
    );
    batch.point_size = 8.5;
}
