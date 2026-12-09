//! Course 3 WebGL2 scene builders (Part B: Sims 7–11).
//!
//! 7. `c3-time-cutoff-plane` (C3 2.1.3)
//! 8. `c3-rating-plane-fit` (C3 2.2.2)
//! 9. `c3-residual-wall` (C3 2.2.4)
//! 10. `c3-calibration-surface` (C3 2.3.4)
//! 11. `c3-model-compare-bars` (C3 3.1.4)

use dds_sim_core::SplitMix64;

use crate::analytics::{ModelEvalData, RatingOlsData, SplitSummary};
use crate::geom3d::{push_bar_lit, push_box_lit, push_ring, push_sphere_lit, push_studio_grid};
use crate::math3d::{
    lerp_rgb, SceneBatch, Vec3, AMBER, BLUE, CORAL, ELEV, EMERALD, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::scenes_a::{anim_ease, anim_smooth, SceneParams};

/// 7. `c3-time-cutoff-plane` (C3 2.1.3): Clean chronological time-based split plane separating train & test eras.
pub fn build_time_cutoff_plane(split: &SplitSummary, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 3.0, 0.7);
    let slice = anim_ease(
        params.plane_sweep,
        params.reduced_motion,
        params.time_sec,
        2.8,
        0.25,
    );

    // Cutoff at `split.cutoff_season` (6 train seasons vs 2 test seasons): X_cut = +1.45.
    let cut_x = 1.45_f32;
    let plane_y = 3.2 - 1.55 * slice;
    push_box_lit(
        batch,
        Vec3::new(cut_x, plane_y, 0.0),
        Vec3::new(0.04, 1.65, 2.55),
        EMERALD,
        0.28,
        0.95,
    );
    push_ring(
        batch,
        Vec3::new(cut_x, 0.04, 0.0),
        Vec3::new(0.0, 1.0, 0.0),
        0.42,
        18,
        [EMERALD[0], EMERALD[1], EMERALD[2], 0.85],
    );

    let cutoff = usize::from(split.cutoff_season);
    let mut rng = SplitMix64::new(params.seed ^ 0xC3_213);
    let train_step = (cut_x - 0.38 - (-4.10)) / (cutoff.max(1) as f32);
    let test_step = (4.10 - (cut_x + 0.38)) / ((8usize.saturating_sub(cutoff)).max(1) as f32);
    for s in 0..8usize {
        let is_test = s >= cutoff;
        // Natural non-overlapping era layout with zero boundary clamping pile-up.
        let (sx0, span) = if is_test {
            (
                cut_x + 0.38 + ((s - cutoff) as f32) * test_step,
                test_step * 0.72,
            )
        } else {
            (-4.10 + (s as f32) * train_step, train_step * 0.72)
        };
        let col = if is_test { AMBER } else { BLUE };
        push_bar_lit(batch, sx0 + span * 0.5, -2.2, 0.45, 0.18, 0.0, 0.30, col);
        for _ in 0..42 {
            let x =
                sx0 + rng.next_f32() * span + if is_test { 0.12 * slice } else { -0.12 * slice };
            let y = 0.35 + rng.next_f32() * 2.35;
            let z = (rng.next_f32() - 0.5) * 3.8;
            batch.push_point(Vec3::new(x, y, z), [col[0], col[1], col[2], 0.88]);
        }
    }
    // Crisp floor separator bars framing the non-overlapping train & test eras.
    push_box_lit(
        batch,
        Vec3::new(-1.45, 0.06, 0.0),
        Vec3::new(2.65, 0.04, 2.05),
        BLUE,
        0.12,
        0.55,
    );
    push_box_lit(
        batch,
        Vec3::new(3.05, 0.06, 0.0),
        Vec3::new(1.15, 0.04, 2.05),
        AMBER,
        0.14,
        0.65,
    );
    batch.point_size = 10.0;
}

/// 8. `c3-rating-plane-fit` (C3 2.2.2): 2-feature OLS regression plane + vertical residual error sticks.
pub fn build_rating_plane_fit(ols: &RatingOlsData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.4, 4.4, 0.7);
    let plane_in = anim_smooth(
        params.plane_sweep,
        params.reduced_motion,
        params.time_sec,
        0.6,
        2.6,
        0.55,
    );
    let stick_in = anim_smooth(
        params.explode,
        params.reduced_motion,
        params.time_sec,
        1.8,
        4.0,
        0.55,
    );

    let map_x = |v: f32| -> f32 { ((v - 68.0) / 14.0) * 1.85 };
    let map_z = |v: f32| -> f32 { ((v - 68.0) / 14.0) * 1.85 };
    let map_y = |r: f32| -> f32 { ((r - 45.0) / 48.0) * 3.0 + 0.25 };

    // Fitted OLS translucent AMBER regression plane across [50..88] x [50..88].
    let (v0, v1) = (50.0_f32, 88.0_f32);
    let p00 = Vec3::new(
        map_x(v0),
        map_y(ols.b0 + ols.b1 * v0 + ols.b2 * v0),
        map_z(v0),
    );
    let p10 = Vec3::new(
        map_x(v1),
        map_y(ols.b0 + ols.b1 * v1 + ols.b2 * v0),
        map_z(v0),
    );
    let p11 = Vec3::new(
        map_x(v1),
        map_y(ols.b0 + ols.b1 * v1 + ols.b2 * v1),
        map_z(v1),
    );
    let p01 = Vec3::new(
        map_x(v0),
        map_y(ols.b0 + ols.b1 * v0 + ols.b2 * v1),
        map_z(v1),
    );
    let norm = p10
        .sub(p00)
        .cross(p11.sub(p00))
        .normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let pc = [AMBER[0], AMBER[1], AMBER[2], 0.24 * plane_in];
    batch.push_glass_tri(p00, p10, p11, norm, pc);
    batch.push_glass_tri(p00, p11, p01, norm, pc);
    let ec = [AMBER[0], AMBER[1], AMBER[2], 0.90 * plane_in];
    batch.push_line(p00, p10, ec);
    batch.push_line(p10, p11, ec);
    batch.push_line(p11, p01, ec);
    batch.push_line(p01, p00, ec);

    // Scatter points + vertical residual error sticks straight to the fitted OLS plane!
    for &[x1, x2, actual, pred] in &ols.sample_pts {
        let px = map_x(x1);
        let pz = map_z(x2);
        let ya = map_y(actual);
        let yp = map_y(pred);
        let over = actual >= pred;
        let col = if over { EMERALD } else { CORAL };
        let pt = Vec3::new(px, ya, pz);
        let on_plane = Vec3::new(px, yp, pz);
        let stick_end = on_plane.lerp(pt, stick_in);
        batch.push_line(
            on_plane,
            stick_end,
            [col[0], col[1], col[2], 0.78 * stick_in],
        );
        batch.push_point(pt, [col[0], col[1], col[2], 0.95]);
    }
    batch.point_size = 10.5;
}

/// 9. `c3-residual-wall` (C3 2.2.4): 15-bin OLS residual histogram wall extruded across 11 leagues.
pub fn build_residual_wall(ols: &RatingOlsData, params: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 3.6, 0.7);
    let rise = anim_ease(
        params.height,
        params.reduced_motion,
        params.time_sec,
        2.6,
        0.25,
    );

    let max_c = ols.max_wall_bin.max(1) as f32;
    let dx = 0.52_f32;
    let dz = 0.52_f32;
    let x0 = -3.64_f32;
    let z0 = -2.60_f32;

    // Zero-residual equilibrium glass plane slicing through bin 7 (X = 0).
    push_box_lit(
        batch,
        Vec3::new(0.0, 1.55, 0.0),
        Vec3::new(0.025, 1.55, 3.0),
        TEXT_PRIMARY,
        0.16,
        0.78,
    );

    for (l, row) in ols.residual_wall.iter().enumerate() {
        let z = z0 + (l as f32) * dz;
        for (b, &cnt) in row.iter().enumerate() {
            let frac = (cnt as f32) / max_c;
            let h = (0.08 + frac * 2.85) * rise;
            let x = x0 + (b as f32) * dx;
            let dist = ((b as f32) - 7.0).abs();
            let col = if dist <= 1.5 {
                EMERALD
            } else if dist <= 3.0 {
                BLUE
            } else if dist <= 4.5 {
                AMBER
            } else {
                CORAL
            };
            push_bar_lit(batch, x, z, 0.40, 0.38, 0.0, h, col);
        }
    }
    batch.point_size = 9.0;
}

/// 10. `c3-calibration-surface` (C3 2.3.4): Predicted probability × observed win rate bars + 45° diagonal rail.
pub fn build_calibration_surface(
    eval: &ModelEvalData,
    params: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 4.4, 4.4, 0.7);
    let rise = anim_ease(
        params.height,
        params.reduced_motion,
        params.time_sec,
        2.6,
        0.25,
    );

    let span = 6.4_f32;
    let x0 = -3.2_f32;
    let z0 = -3.2_f32;
    let max_c = eval.max_cal_count.max(1) as f32;

    // Luminous 45° perfect-calibration diagonal rail (predicted == observed).
    let d0 = Vec3::new(x0, 0.12, z0);
    let d1 = Vec3::new(x0 + span, 0.12, z0 + span);
    batch.push_line(d0, d1, [AMBER[0], AMBER[1], AMBER[2], 1.0]);
    batch.push_line(
        Vec3::new(x0, 1.65, z0),
        Vec3::new(x0 + span, 1.65, z0 + span),
        [AMBER[0], AMBER[1], AMBER[2], 0.55],
    );
    // Translucent diagonal curtain wall spanning full bar height [0.12..3.25].
    let diag_n = Vec3::new(-1.0, 0.0, 1.0).normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let dc = [AMBER[0], AMBER[1], AMBER[2], 0.14];
    batch.push_glass_tri(d0, d1, Vec3::new(x0 + span, 3.25, z0 + span), diag_n, dc);
    batch.push_glass_tri(
        d0,
        Vec3::new(x0 + span, 3.25, z0 + span),
        Vec3::new(x0, 3.25, z0),
        diag_n,
        dc,
    );

    for b in 0..10usize {
        if eval.cal_counts[b] == 0 {
            continue;
        }
        let pm = eval.cal_pred_mean[b];
        let om = eval.cal_obs_rate[b];
        let frac = (eval.cal_counts[b] as f32) / max_c;
        let x = x0 + pm * span;
        let z = z0 + om * span;
        let h = (0.20 + frac * 2.85) * rise;
        let err = (pm - om).abs();
        let col = if err < 0.03 {
            EMERALD
        } else if pm > om {
            CORAL
        } else {
            BLUE
        };
        push_bar_lit(batch, x, z, 0.44, 0.44, 0.0, h, col);
        // Horizontal calibration-error tether to the y=x diagonal curtain wall, plus drop pin to the y=0.12 rail.
        let on_wall = Vec3::new(x, h + 0.05, x);
        let on_rail = Vec3::new(x, 0.12, x);
        batch.push_line(
            Vec3::new(x, h + 0.05, z),
            on_wall,
            [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.85],
        );
        batch.push_line(on_wall, on_rail, [AMBER[0], AMBER[1], AMBER[2], 0.65]);
        push_sphere_lit(batch, Vec3::new(x, h + 0.12, z), 0.11, 8, 10, col, 1.0);
        batch.push_point(Vec3::new(x, h + 0.14, z), [col[0], col[1], col[2], 1.0]);
    }
    batch.point_size = 11.5;
}

fn push_compare_season_pair(
    eval: &ModelEvalData,
    s: usize,
    x: f32,
    rise: f32,
    batch: &mut SceneBatch,
) {
    let held_out = s >= 6;
    let mute = |rgb: [f32; 3]| -> [f32; 3] {
        if held_out {
            rgb
        } else {
            lerp_rgb(rgb, TEXT_MUTED, 0.55)
        }
    };
    let (acc_base_col, acc_log_col) = (mute(BLUE), mute(EMERALD));
    let (loss_base_col, loss_log_col) = (mute(CORAL), mute(AMBER));
    let line_alpha = if held_out { 0.95 } else { 0.45 };

    // Front deck: Accuracy (higher is better): Baseline vs Logistic.
    let base_acc_h = (eval.base_acc[s] * 4.4) * rise;
    let log_acc_h = (eval.log_acc[s] * 4.4) * rise;
    push_bar_lit(
        batch,
        x - 0.19,
        0.72,
        0.30,
        0.36,
        0.08,
        0.08 + base_acc_h,
        acc_base_col,
    );
    push_bar_lit(
        batch,
        x + 0.19,
        0.72,
        0.30,
        0.36,
        0.08,
        0.08 + log_acc_h,
        acc_log_col,
    );
    batch.push_line(
        Vec3::new(x - 0.19, 0.12 + base_acc_h, 0.72),
        Vec3::new(x + 0.19, 0.12 + log_acc_h, 0.72),
        [acc_log_col[0], acc_log_col[1], acc_log_col[2], line_alpha],
    );

    // Back deck: Log Loss (lower is better): Baseline vs Logistic.
    let base_loss_h = (eval.base_loss[s] * 3.4) * rise;
    let log_loss_h = (eval.log_loss[s] * 3.4) * rise;
    push_bar_lit(
        batch,
        x - 0.19,
        -0.72,
        0.30,
        0.36,
        0.08,
        0.08 + base_loss_h,
        loss_base_col,
    );
    push_bar_lit(
        batch,
        x + 0.19,
        -0.72,
        0.30,
        0.36,
        0.08,
        0.08 + log_loss_h,
        loss_log_col,
    );
    batch.push_line(
        Vec3::new(x - 0.19, 0.12 + base_loss_h, -0.72),
        Vec3::new(x + 0.19, 0.12 + log_loss_h, -0.72),
        [
            loss_log_col[0],
            loss_log_col[1],
            loss_log_col[2],
            line_alpha,
        ],
    );
    if held_out {
        batch.push_point(
            Vec3::new(x + 0.19, 0.18 + log_acc_h, 0.72),
            [EMERALD[0], EMERALD[1], EMERALD[2], 1.0],
        );
        batch.push_point(
            Vec3::new(x + 0.19, 0.18 + log_loss_h, -0.72),
            [AMBER[0], AMBER[1], AMBER[2], 1.0],
        );
    }
}

/// 11. `c3-model-compare-bars` (C3 3.1.4): Per-season Accuracy & Log Loss bar pairs.
///
/// Separates muted in-sample training seasons (`0..6`) from highlighted held-out test
/// seasons (`6..8`) with a temporal cutoff wall and held-out deck beacons.
pub fn build_model_compare_bars(
    eval: &ModelEvalData,
    params: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 4.8, 2.8, 0.7);
    let rise = anim_ease(
        params.bar_scale,
        params.reduced_motion,
        params.time_sec,
        2.6,
        0.22,
    );

    let spacing = 1.04_f32;
    let x0 = -3.64_f32;

    // Obsidian dual-metric plinth separating Accuracy deck (front Z>0) & Log-Loss deck (back Z<0).
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.04, 0.0),
        Vec3::new(4.35, 0.04, 1.45),
        ELEV,
        1.0,
        0.35,
    );
    // Temporal train/test cutoff wall between in-sample seasons (0–5) and held-out seasons (6–7).
    let cut_x = x0 + 5.5 * spacing;
    push_box_lit(
        batch,
        Vec3::new(cut_x, 1.50, 0.0),
        Vec3::new(0.03, 1.45, 1.50),
        EMERALD,
        0.24,
        0.92,
    );
    // Highlighted emerald floor pad strictly under held-out test seasons (6–7).
    push_box_lit(
        batch,
        Vec3::new(x0 + 6.5 * spacing, 0.09, 0.0),
        Vec3::new(spacing * 1.02, 0.015, 1.42),
        EMERALD,
        0.18,
        0.78,
    );
    batch.push_line(
        Vec3::new(-4.35, 0.10, 0.0),
        Vec3::new(4.35, 0.10, 0.0),
        [TEXT_MUTED[0], TEXT_MUTED[1], TEXT_MUTED[2], 0.65],
    );

    for s in 0..8usize {
        push_compare_season_pair(eval, s, x0 + (s as f32) * spacing, rise, batch);
    }
    batch.point_size = 11.5;
}
