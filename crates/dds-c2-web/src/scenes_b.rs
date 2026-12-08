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
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, ELEV,
    EMERALD, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::scenes_a::SceneParams;
use crate::stats::{BootstrapCloud, ConfounderData, LeagueZMatrix, MonteCarloSeasons, PlayerZRow};

fn push_ellipse_ring(
    batch: &mut SceneBatch,
    center: Vec3,
    rx: f32,
    ry: f32,
    rz: f32,
    plane: u8,
    rgba: [f32; 4],
) {
    let segs = 36usize;
    let pt = |a: f32| -> Vec3 {
        match plane {
            0 => Vec3::new(center.x + rx * a.cos(), center.y + ry * a.sin(), center.z),
            1 => Vec3::new(center.x + rx * a.cos(), center.y, center.z + rz * a.sin()),
            _ => Vec3::new(center.x, center.y + ry * a.cos(), center.z + rz * a.sin()),
        }
    };
    for i in 0..segs {
        let a0 = TAU * (i as f32) / (segs as f32);
        let a1 = TAU * ((i + 1) as f32) / (segs as f32);
        batch.push_line(pt(a0), pt(a1), rgba);
    }
}

/// 7. `c2-season-monte-carlo-cloud` (C2 2.2.5): 1,000 seeded Poisson seasons + mean & ±1 SD 3D ellipsoid.
pub fn build_season_monte_carlo_cloud(
    mc: &MonteCarloSeasons,
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, -0.2, 4.2, 4.2, 0.7);
    let frac = p
        .bar_scale
        .unwrap_or_else(|| smoothstep(0.0, 4.0, p.time_sec).max(0.55));
    let ell_show = p
        .explode
        .unwrap_or_else(|| smoothstep(1.8, 4.2, p.time_sec).max(0.45));

    let shown =
        (((mc.seasons.len() as f32) * frac).round() as usize).clamp(1, mc.seasons.len().max(1));
    let center = Vec3::new(0.0, 1.55, 0.0);
    let scale = 0.075_f32;

    // 1,000 simulated season points centered around (mean_hw, mean_dr, mean_aw).
    for (idx, &(hw, dr, aw)) in mc.seasons.iter().take(shown).enumerate() {
        let dx = (f32::from(hw) - mc.mean_hw) * scale;
        let dy = (f32::from(dr) - mc.mean_dr) * scale;
        let dz = (f32::from(aw) - mc.mean_aw) * scale;
        let pos = Vec3::new(center.x + dx, center.y + dy, center.z + dz);
        let z_dist = (((f32::from(hw) - mc.mean_hw) / mc.sd_hw).powi(2)
            + ((f32::from(dr) - mc.mean_dr) / mc.sd_dr).powi(2)
            + ((f32::from(aw) - mc.mean_aw) / mc.sd_aw).powi(2))
        .sqrt();
        let col = if idx == 0 {
            AMBER
        } else if z_dist <= 1.25 {
            EMERALD
        } else if z_dist <= 2.1 {
            BLUE
        } else {
            CORAL
        };
        batch.push_point(
            pos,
            [col[0], col[1], col[2], if idx == 0 { 1.0 } else { 0.82 }],
        );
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

    // Central mean beacon + 3 orthogonal ±1 SD ellipsoid rings.
    push_sphere_lit(batch, center, 0.11, 8, 12, TEXT_PRIMARY, 1.0);
    let rx = mc.sd_hw * scale * 1.45 * ell_show;
    let ry = mc.sd_dr * scale * 1.45 * ell_show;
    let rz = mc.sd_aw * scale * 1.45 * ell_show;
    push_ellipse_ring(
        batch,
        center,
        rx,
        ry,
        rz,
        0,
        [AMBER[0], AMBER[1], AMBER[2], 0.90],
    );
    push_ellipse_ring(
        batch,
        center,
        rx,
        ry,
        rz,
        1,
        [EMERALD[0], EMERALD[1], EMERALD[2], 0.85],
    );
    push_ellipse_ring(
        batch,
        center,
        rx,
        ry,
        rz,
        2,
        [BLUE[0], BLUE[1], BLUE[2], 0.85],
    );
    // Outer ±2 SD subtle containment ring.
    push_ellipse_ring(
        batch,
        center,
        rx * 1.85,
        ry * 1.85,
        rz * 1.85,
        1,
        [BORDER[0] * 2.0, BORDER[1] * 2.0, BORDER[2] * 2.0, 0.55],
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
    let pooled_in = params
        .plane_sweep
        .unwrap_or_else(|| smoothstep(0.6, 2.6, params.time_sec).max(0.45));
    let within_in = params
        .merge
        .unwrap_or_else(|| smoothstep(2.0, 4.2, params.time_sec).max(0.45));

    let map_x = |avg_g: f32| -> f32 { ((avg_g - 1.35) * 2.9).clamp(-3.6, 3.6) };
    let map_y = |ppg: f32| -> f32 { (ppg * 1.35).clamp(0.15, 3.5) };
    let map_z = |lid: u16| -> f32 { (f32::from(lid) - 6.0) * 0.52 };

    let palette = [AMBER, EMERALD, BLUE, CORAL];
    for pt in &conf.points {
        let col = palette[usize::from(pt.league_id - 1) % palette.len()];
        let pos = Vec3::new(map_x(pt.avg_goals), map_y(pt.ppg), map_z(pt.league_id));
        batch.push_point(pos, [col[0], col[1], col[2], 0.92]);
    }

    // Pooled fit plane spanning all leagues (CORAL translucent sheet).
    let (g0, g1) = (0.55_f32, 2.35_f32);
    let py0 = map_y(conf.pooled_intercept + conf.pooled_slope * g0);
    let py1 = map_y(conf.pooled_intercept + conf.pooled_slope * g1);
    let (x0, x1) = (map_x(g0), map_x(g1));
    let plane_n = Vec3::new(x0 - x1, py1 - py0, 0.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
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
        let lz = map_z((idx as u16) + 1);
        let y0 = map_y(ic + sl * g0);
        let y1 = map_y(ic + sl * g1);
        let col = palette[idx % palette.len()];
        let qa = Vec3::new(x0, y0, lz - 0.14);
        let qb = Vec3::new(x1, y1, lz - 0.14);
        let qc = Vec3::new(x1, y1, lz + 0.14);
        let qd = Vec3::new(x0, y0, lz + 0.14);
        let gc = [col[0], col[1], col[2], 0.42 * within_in];
        batch.push_glass_tri(qa, qb, qc, Vec3::new(0.0, 1.0, 0.0), gc);
        batch.push_glass_tri(qa, qc, qd, Vec3::new(0.0, 1.0, 0.0), gc);
        batch.push_line(
            Vec3::new(x0, y0 + 0.015, lz),
            Vec3::new(x1, y1 + 0.015, lz),
            [col[0], col[1], col[2], 0.95 * within_in],
        );
    }
    batch.point_size = 11.5;
}

/// 9. `c2-zscore-shelf` (C2 2.3.5): Ranked player z-score shelf smoothly re-sorting as weight animates.
pub fn build_zscore_shelf(rows: &[PlayerZRow], p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 2.4, 0.7);
    let w = p.weight_override.unwrap_or_else(|| {
        p.merge.map_or_else(
            || 0.50 + 0.25 * (p.time_sec * 0.75).sin(),
            |m| 0.20 + 0.65 * m.clamp(0.0, 1.0),
        )
    });

    // Compute live combined scores and sort ranks (compact insertion sort avoids driftsort WASM bloat).
    let sort_ranks = |wt: f32| -> [usize; 16] {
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
    };
    let base_rank = sort_ranks(0.5);
    let cur_rank = sort_ranks(w);

    // Obsidian stepped shelf plinth.
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.08, 0.0),
        Vec3::new(4.3, 0.08, 0.95),
        ELEV,
        1.0,
        0.45,
    );
    let spacing = 0.52_f32;
    let x0 = -3.9_f32;
    let slide = ease_out_cubic(((p.time_sec * 0.55) % 1.0).max(0.65));

    for (idx, row) in rows.iter().enumerate() {
        let r0 = base_rank[idx] as f32;
        let r1 = cur_rank[idx] as f32;
        let rx = x0 + (r0 + (r1 - r0) * slide) * spacing;
        let score = w * row.z_overall + (1.0 - w) * row.z_potential;
        let h_tot = (0.65 + score * 0.95).clamp(0.35, 3.2);
        let h_ov = (h_tot * w).max(0.15);

        let moved = cur_rank[idx] != base_rank[idx];
        let top_col = if cur_rank[idx] < 3 {
            AMBER
        } else if moved {
            EMERALD
        } else {
            BLUE
        };
        // Two-segment stacked pillar: bottom = weighted overall_rating z, top = weighted potential z.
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

        // Glowing swap arc for players whose rank changed under the new weighting.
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
    batch.point_size = 11.0;
}

/// 10. `c2-league-z-terrain` (C2 3.1.3): 11 leagues × 8 seasons within-league z-score terrain + z=0 plane.
pub fn build_league_z_terrain(mat: &LeagueZMatrix, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.35, 4.6, 3.6, 0.7);
    let h_scale = p
        .height
        .unwrap_or_else(|| ease_out_cubic((p.time_sec / 2.6).clamp(0.25, 1.0)));
    let morph = p.merge.unwrap_or(if p.z_mode { 1.0 } else { 0.0 });

    let dx = 0.72_f32;
    let dz = 0.78_f32;
    let x0 = -3.6_f32;
    let z0 = -2.73_f32;
    let y_base = 1.25_f32;

    // Translucent z = 0 equilibrium plane.
    push_box_lit(
        batch,
        Vec3::new(0.0, y_base, 0.0),
        Vec3::new(3.95, 0.012, 3.0),
        TEXT_MUTED,
        0.14,
        0.48,
    );

    let pt_at = |l: usize, s: usize| -> (Vec3, f32) {
        let raw_y = (mat.raw_gpm[l][s] - 2.65) * 1.75;
        let z_y = mat.z_scores[l][s] * 0.58;
        let val = (raw_y * (1.0 - morph) + z_y * morph) * h_scale;
        (
            Vec3::new(x0 + (l as f32) * dx, y_base + val, z0 + (s as f32) * dz),
            val,
        )
    };

    for l in 0..10usize {
        for s in 0..7usize {
            let (p00, v00) = pt_at(l, s);
            let (p10, v10) = pt_at(l + 1, s);
            let (p11, v11) = pt_at(l + 1, s + 1);
            let (p01, v01) = pt_at(l, s + 1);
            let avg = (v00 + v10 + v11 + v01) * 0.25;
            let col = if avg >= 0.0 {
                lerp_rgb(EMERALD, AMBER, (avg / 0.95).clamp(0.0, 1.0))
            } else {
                lerp_rgb(BLUE, CORAL, (-avg / 0.95).clamp(0.0, 1.0))
            };
            push_terrain_quad(batch, p00, p10, p11, p01, col, 0.42);
        }
    }

    // Highlight positive z peaks with vertical pins and glowing bokeh tips.
    for l in 0..11usize {
        for s in 0..8usize {
            let (pt, v) = pt_at(l, s);
            if v > 0.65 {
                let top = Vec3::new(pt.x, pt.y + 0.34, pt.z);
                batch.push_line(pt, top, [AMBER[0], AMBER[1], AMBER[2], 0.85]);
                batch.push_point(top, [AMBER[0], AMBER[1], AMBER[2], 1.0]);
            }
        }
    }
    batch.point_size = 10.0;
}

/// 11. `c2-bootstrap-cloud` (C2 3.1.4): 2,000 bootstrap resamples + 3D 95% confidence bounding box.
pub fn build_bootstrap_cloud(boot: &BootstrapCloud, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, -0.2, 4.2, 4.2, 0.7);
    let frac = p
        .bar_scale
        .unwrap_or_else(|| smoothstep(0.0, 3.8, p.time_sec).max(0.55));
    let box_in = p
        .explode
        .unwrap_or_else(|| smoothstep(1.8, 4.2, p.time_sec).max(0.45));

    let shown = (((boot.samples.len() as f32) * frac).round() as usize)
        .clamp(20, boot.samples.len().max(20));
    let origin = Vec3::new(0.0, 1.65, 0.0);
    let sx = 12.5_f32;
    let sy = 14.0_f32;
    let sz = 24.0_f32;
    let map = |pt: [f32; 3]| -> Vec3 {
        Vec3::new(
            origin.x + (pt[0] - boot.mean[0]) * sx,
            origin.y + (pt[1] - boot.mean[1]) * sy,
            origin.z + (pt[2] - boot.mean[2]) * sz,
        )
    };

    for &sample in boot.samples.iter().take(shown) {
        let inside = sample[0] >= boot.ci_lo[0]
            && sample[0] <= boot.ci_hi[0]
            && sample[1] >= boot.ci_lo[1]
            && sample[1] <= boot.ci_hi[1]
            && sample[2] >= boot.ci_lo[2]
            && sample[2] <= boot.ci_hi[2];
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

    // Translucent 95% 3D confidence interval box around [ci_lo .. ci_hi].
    let p_lo = map(boot.ci_lo);
    let p_hi = map(boot.ci_hi);
    let b_center = p_lo.add(p_hi).scale(0.5);
    let b_half = p_hi.sub(p_lo).scale(0.5 * box_in.max(0.25));
    push_box_lit(batch, b_center, b_half, AMBER, 0.14 * box_in, 0.92 * box_in);

    // Central median bootstrap estimate sphere + floor shadow projection ring.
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
