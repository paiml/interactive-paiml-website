//! Course 2 WebGL2 scene builders (Part A: Sims 1–6).
//!
//! 1. `c2-percentile-staircase` (C2 1.1.5)
//! 2. `c2-skew-tails-hist` (C2 1.2.3)
//! 3. `c2-league-box-array` (C2 1.3.2)
//! 4. `c2-home-advantage-pairs` (C2 1.3.3)
//! 5. `c2-running-rate-ribbon` (C2 2.1.2)
//! 6. `c2-poisson-fit-bars` (C2 2.2.3)

use crate::geom3d::{
    push_bar_lit, push_bezier_arc, push_box_lit, push_ring, push_sphere_lit, push_studio_grid,
};
use crate::math3d::{
    ease_out_cubic, lerp_rgb, smoothstep, SceneBatch, Vec3, AMBER, BLUE, BORDER, CORAL, ELEV,
    EMERALD, TEXT_MUTED, TEXT_PRIMARY,
};
use crate::stats::{
    EcdfGoals, HomeAwayPair, LeagueBoxStats, PoissonFit, RatingHistogram, RunningRatePoint,
};

/// Shared runtime animation & parameter state passed into each C2 scene builder.
#[derive(Clone, Debug)]
pub struct SceneParams {
    pub time_sec: f32,
    pub league_id: u16,
    pub bar_scale: Option<f32>,
    pub plane_sweep: Option<f32>,
    pub explode: Option<f32>,
    pub merge: Option<f32>,
    pub height: Option<f32>,
    pub weight_override: Option<f32>,
    pub z_mode: bool,
    pub reduced_motion: bool,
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
            weight_override: None,
            z_mode: true,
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

fn ecdf_step_color(k: usize) -> [f32; 3] {
    match k {
        0..=2 => BLUE,
        3..=4 => EMERALD,
        5..=6 => AMBER,
        _ => CORAL,
    }
}

/// 1. `c2-percentile-staircase` (C2 1.1.5): 3D ECDF staircase of total match goals + P25/P50/P75 glass planes.
pub fn build_percentile_staircase(ecdf: &EcdfGoals, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.4, 2.8, 0.7);
    let rise = anim_ease(p.bar_scale, p.reduced_motion, p.time_sec, 2.8, 0.15);
    let plane_in = anim_smooth(p.plane_sweep, p.reduced_motion, p.time_sec, 1.4, 3.6, 0.25);

    let max_h = 3.2_f32;
    let step_w = 0.62_f32;
    let x0 = -3.1_f32;

    for (k, &cdf) in ecdf.cdf.iter().enumerate() {
        let local = ((rise * 1.4) - (k as f32) * 0.04).clamp(0.08, 1.0);
        let h = (cdf * max_h * local).max(0.06);
        let x = x0 + (k as f32) * step_w;
        let col = ecdf_step_color(k);
        let depth = 0.95 + 0.35 * (1.0 - cdf);
        push_bar_lit(batch, x, 0.0, step_w * 0.86, depth, 0.0, h, col);
        batch.push_point(Vec3::new(x, h + 0.09, 0.0), [col[0], col[1], col[2], 0.95]);
        if k > 0 {
            let prev_x = x - step_w;
            let prev_h = (ecdf.cdf[k - 1] * max_h * local).max(0.06);
            batch.push_line(
                Vec3::new(prev_x, prev_h + 0.04, 0.58),
                Vec3::new(x, h + 0.04, 0.58),
                [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.68],
            );
        }
    }

    // Three quartile glass planes (P25, P50, P75) slicing cleanly across the staircase.
    let cuts = [
        (0.25_f32, ecdf.p25, BLUE),
        (0.50_f32, ecdf.p50, AMBER),
        (0.75_f32, ecdf.p75, EMERALD),
    ];
    for (q, qx, col) in cuts {
        let py = q * max_h;
        let slide = -1.6 + 1.6 * plane_in;
        push_box_lit(
            batch,
            Vec3::new(0.0, py, slide),
            Vec3::new(3.65, 0.015, 1.25),
            col,
            0.16 * plane_in,
            0.65 * plane_in,
        );
        let hit_x = x0 + qx * step_w;
        push_ring(
            batch,
            Vec3::new(hit_x, py + 0.02, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            0.22,
            18,
            [col[0], col[1], col[2], 0.92],
        );
        batch.push_line(
            Vec3::new(hit_x, 0.02, 0.0),
            Vec3::new(hit_x, py, 0.0),
            [col[0], col[1], col[2], 0.85],
        );
        batch.push_point(
            Vec3::new(hit_x, py + 0.05, 0.0),
            [col[0], col[1], col[2], 1.0],
        );
    }
    batch.point_size = 11.0;
}

/// 2. `c2-skew-tails-hist` (C2 1.2.3): Extruded `overall_rating` histogram + mean & median pillars.
pub fn build_skew_tails_hist(hist: &RatingHistogram, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.6, 2.8, 0.7);
    let grow = anim_ease(p.bar_scale, p.reduced_motion, p.time_sec, 2.6, 0.18);
    let pillar_rise = anim_smooth(p.height, p.reduced_motion, p.time_sec, 1.2, 3.8, 0.35);

    let max_b = hist.max_bin as f32;
    let bin_w = 0.48_f32;
    let x_start = -3.6_f32;
    // Bin i covers ratings [48 + 3i ..= 50 + 3i], centered at 49 + 3i.
    let rating_to_x = |r: f32| -> f32 { x_start + ((r - 49.0) / 3.0) * bin_w };

    for (i, &cnt) in hist.bins.iter().enumerate() {
        let frac = (cnt as f32) / max_b;
        let h = (0.08 + 2.55 * frac) * grow;
        let depth = 0.42 + 1.35 * frac;
        let x = x_start + (i as f32) * bin_w;
        let rating_mid = 49.0 + (i as f32) * 3.0;
        let col = if rating_mid < hist.mean - 6.0 {
            CORAL
        } else if rating_mid > hist.mean + 6.0 {
            AMBER
        } else {
            lerp_rgb(BLUE, EMERALD, frac)
        };
        push_bar_lit(batch, x, 0.0, bin_w * 0.82, depth, 0.0, h, col);
    }

    // Rising Mean (AMBER) and Median (EMERALD) marker pillars + physical skew-gap beam.
    let mx = rating_to_x(hist.mean);
    let mdx = rating_to_x(hist.median);
    let ph = 3.35 * pillar_rise;
    push_bar_lit(batch, mx, 1.15, 0.16, 0.16, 0.0, ph, AMBER);
    push_bar_lit(batch, mdx, 1.15, 0.16, 0.16, 0.0, ph * 0.92, EMERALD);
    push_sphere_lit(
        batch,
        Vec3::new(mx, ph + 0.16, 1.15),
        0.15,
        10,
        14,
        AMBER,
        1.0,
    );
    push_sphere_lit(
        batch,
        Vec3::new(mdx, ph * 0.92 + 0.16, 1.15),
        0.15,
        10,
        14,
        EMERALD,
        1.0,
    );
    // Glowing translucent planes slicing through the histogram at Mean and Median.
    push_box_lit(
        batch,
        Vec3::new(mx, ph * 0.45, 0.0),
        Vec3::new(0.02, ph * 0.45, 1.15),
        AMBER,
        0.22,
        0.75,
    );
    push_box_lit(
        batch,
        Vec3::new(mdx, ph * 0.42, 0.0),
        Vec3::new(0.02, ph * 0.42, 1.15),
        EMERALD,
        0.22,
        0.75,
    );
    // Skew-gap connecting arc between mean and median peaks.
    push_bezier_arc(
        batch,
        Vec3::new(mx, ph + 0.16, 1.15),
        Vec3::new(mdx, ph * 0.92 + 0.16, 1.15),
        Vec3::new(f32::midpoint(mx, mdx), ph + 0.55, 1.15),
        14,
        [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.92],
    );
    batch.push_point(
        Vec3::new(mx, ph + 0.18, 1.15),
        [AMBER[0], AMBER[1], AMBER[2], 1.0],
    );
    batch.push_point(
        Vec3::new(mdx, ph * 0.92 + 0.18, 1.15),
        [EMERALD[0], EMERALD[1], EMERALD[2], 1.0],
    );
    batch.point_size = 13.0;
}

/// 3. `c2-league-box-array` (C2 1.3.2): 11-league 3D box-and-whisker array with floating outlier spheres.
pub fn build_league_box_array(boxes: &[LeagueBoxStats], p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.8, 2.4, 0.7);
    let grow = anim_ease(p.bar_scale, p.reduced_motion, p.time_sec, 2.6, 0.20);
    let out_show = anim_smooth(p.explode, p.reduced_motion, p.time_sec, 1.6, 4.0, 0.30);

    let y_scale = 0.36_f32;
    let spacing = 0.78_f32;
    let x0 = -3.9_f32;

    for (i, b) in boxes.iter().enumerate() {
        let x = x0 + (i as f32) * spacing;
        let z = ((i % 3) as f32 - 1.0) * 0.38;
        let selected = b.league_id == p.league_id;
        let col = if selected {
            AMBER
        } else if i % 2 == 0 {
            BLUE
        } else {
            EMERALD
        };

        let y_min = b.whisker_lo * y_scale * grow;
        let y_q1 = b.q1 * y_scale * grow;
        let y_med = b.median * y_scale * grow;
        let y_q3 = b.q3 * y_scale * grow;
        let y_hi = b.whisker_hi * y_scale * grow;

        // Translucent IQR glass prism + crisp edges (minimum 0.04 half-slab only when Q3 == Q1).
        let mid_y = f32::midpoint(y_q1, y_q3);
        let half_h = ((y_q3 - y_q1) * 0.5).max(0.04);
        push_box_lit(
            batch,
            Vec3::new(x, mid_y, z),
            Vec3::new(0.24, half_h, 0.24),
            col,
            0.34,
            0.82,
        );
        // Solid luminous median plate inside the IQR box.
        push_box_lit(
            batch,
            Vec3::new(x, y_med, z),
            Vec3::new(0.26, 0.04, 0.26),
            AMBER,
            1.0,
            0.90,
        );
        // Whisker rods + end caps.
        let wc = [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.85];
        batch.push_line(Vec3::new(x, y_min, z), Vec3::new(x, y_q1, z), wc);
        batch.push_line(Vec3::new(x, y_q3, z), Vec3::new(x, y_hi, z), wc);
        push_box_lit(
            batch,
            Vec3::new(x, y_min, z),
            Vec3::new(0.14, 0.02, 0.14),
            TEXT_MUTED,
            1.0,
            0.4,
        );
        push_box_lit(
            batch,
            Vec3::new(x, y_hi, z),
            Vec3::new(0.14, 0.02, 0.14),
            col,
            1.0,
            0.5,
        );

        // Floating outlier spheres outside both lower and upper Tukey 1.5*IQR fences.
        // Offset strictly along X/Z so every outlier sits at its exact data height on Y.
        for (oi, &ov) in b.outliers.iter().take(8).enumerate() {
            let oy = ov * y_scale * grow * out_show;
            let ox = x + (((oi % 2) as f32) - 0.5) * 0.14;
            let oz = z + ((oi as f32) - 3.5) * 0.06;
            push_sphere_lit(batch, Vec3::new(ox, oy, oz), 0.075, 6, 8, CORAL, 1.0);
            batch.push_point(Vec3::new(ox, oy, oz), [CORAL[0], CORAL[1], CORAL[2], 0.95]);
        }
    }
    batch.point_size = 10.0;
}

/// 4. `c2-home-advantage-pairs` (C2 1.3.3): Paired home-win & away-win pillars with Wilson 95% CI caps.
pub fn build_home_advantage_pairs(
    pairs: &[HomeAwayPair; 11],
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 4.8, 2.4, 0.7);
    let grow = anim_ease(p.bar_scale, p.reduced_motion, p.time_sec, 2.8, 0.18);
    let cap_show = anim_smooth(p.explode, p.reduced_motion, p.time_sec, 1.8, 4.2, 0.35);

    let y_scale = 5.4_f32;
    let spacing = 0.78_f32;
    let x0 = -3.9_f32;

    // Reference 50% horizon frame.
    push_box_lit(
        batch,
        Vec3::new(0.0, 0.5 * y_scale, 0.0),
        Vec3::new(4.3, 0.01, 1.35),
        BORDER,
        0.10,
        0.40,
    );

    for (i, r) in pairs.iter().enumerate() {
        let x = x0 + (i as f32) * spacing;
        let hy = r.home_rate * y_scale * grow;
        let ay = r.away_rate * y_scale * grow;
        let selected = r.league_id == p.league_id;

        push_bar_lit(batch, x, 0.58, 0.28, 0.28, 0.0, hy, AMBER);
        push_bar_lit(batch, x, -0.58, 0.28, 0.28, 0.0, ay, BLUE);
        if selected {
            push_ring(
                batch,
                Vec3::new(x, 0.03, 0.58),
                Vec3::new(0.0, 1.0, 0.0),
                0.28,
                16,
                [AMBER[0], AMBER[1], AMBER[2], 0.95],
            );
        }

        // Wilson 95% CI translucent error caps + vertical stems.
        let h_lo = r.home_lo * y_scale * grow;
        let h_hi = r.home_hi * y_scale * grow;
        let a_lo = r.away_lo * y_scale * grow;
        let a_hi = r.away_hi * y_scale * grow;

        push_box_lit(
            batch,
            Vec3::new(x, f32::midpoint(h_lo, h_hi), 0.58),
            Vec3::new(0.17, ((h_hi - h_lo) * 0.5 * cap_show).max(0.04), 0.17),
            EMERALD,
            0.35 * cap_show,
            0.85 * cap_show,
        );
        push_box_lit(
            batch,
            Vec3::new(x, f32::midpoint(a_lo, a_hi), -0.58),
            Vec3::new(0.17, ((a_hi - a_lo) * 0.5 * cap_show).max(0.04), 0.17),
            CORAL,
            0.35 * cap_show,
            0.85 * cap_show,
        );
        // Connecting gap bar showing clearance between home CI lower bound and away CI upper bound.
        batch.push_line(
            Vec3::new(x, h_lo, 0.58),
            Vec3::new(x, a_hi, -0.58),
            [EMERALD[0], EMERALD[1], EMERALD[2], 0.72 * cap_show],
        );
        batch.push_point(
            Vec3::new(x, h_hi + 0.05, 0.58),
            [AMBER[0], AMBER[1], AMBER[2], 0.92],
        );
        batch.push_point(
            Vec3::new(x, a_hi + 0.05, -0.58),
            [BLUE[0], BLUE[1], BLUE[2], 0.92],
        );
    }
    batch.point_size = 9.0;
}

/// 5. `c2-running-rate-ribbon` (C2 2.1.2): Running home-win rate path + narrowing 3D Wilson 95% confidence ribbon.
pub fn build_running_rate_ribbon(
    pts: &[RunningRatePoint],
    p: &SceneParams,
    batch: &mut SceneBatch,
) {
    push_studio_grid(batch, 0.0, 4.8, 2.8, 0.7);
    let path_frac = anim_smooth(p.plane_sweep, p.reduced_motion, p.time_sec, 0.0, 5.5, 0.45);
    let rib_scale = p.height.unwrap_or(1.0).clamp(0.25, 1.8);

    if pts.len() < 2 {
        return;
    }
    let count = (((pts.len() as f32) * path_frac).round() as usize).clamp(2, pts.len());
    let asymp = pts.last().map_or(0.46, |r| r.rate);
    let y_of = |rate: f32| -> f32 { (1.6 + (rate - 0.45) * 6.5).clamp(0.15, 3.6) };
    let x_of = |i: usize| -> f32 { -4.1 + 8.2 * (i as f32) / ((pts.len() - 1).max(1) as f32) };

    // Asymptotic long-run rate glass reference sheet.
    let y_asymp = y_of(asymp);
    push_box_lit(
        batch,
        Vec3::new(0.0, y_asymp, 0.0),
        Vec3::new(4.2, 0.012, 1.55),
        EMERALD,
        0.10,
        0.35,
    );

    let up = Vec3::new(0.0, 1.0, 0.0);
    for i in 0..(count - 1) {
        let a = pts[i];
        let b = pts[i + 1];
        let xa = x_of(i);
        let xb = x_of(i + 1);
        let ya = y_of(a.rate);
        let yb = y_of(b.rate);
        let wa = (a.ci_half_width * 6.8 * rib_scale).clamp(0.04, 1.95);
        let wb = (b.ci_half_width * 6.8 * rib_scale).clamp(0.04, 1.95);

        let prog = (i as f32) / ((pts.len() - 1).max(1) as f32);
        let col = lerp_rgb(CORAL, EMERALD, prog);
        let glass = [col[0], col[1], col[2], 0.36];
        let edge = [col[0], col[1], col[2], 0.88];

        let al = Vec3::new(xa, ya, -wa);
        let ar = Vec3::new(xa, ya, wa);
        let bl = Vec3::new(xb, yb, -wb);
        let br = Vec3::new(xb, yb, wb);

        // Translucent 3D ribbon surface + top/bottom edge rails + luminous centerline spine.
        batch.push_glass_tri(al, bl, br, up, glass);
        batch.push_glass_tri(al, br, ar, up, glass);
        batch.push_line(al, bl, edge);
        batch.push_line(ar, br, edge);
        batch.push_line(
            Vec3::new(xa, ya + 0.02, 0.0),
            Vec3::new(xb, yb + 0.02, 0.0),
            [AMBER[0], AMBER[1], AMBER[2], 1.0],
        );
        if i % 6 == 0 {
            batch.push_line(
                al,
                ar,
                [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.48],
            );
            batch.push_line(
                Vec3::new(xa, 0.02, 0.0),
                Vec3::new(xa, ya, 0.0),
                [BORDER[0] * 1.6, BORDER[1] * 1.6, BORDER[2] * 1.6, 0.45],
            );
        }
    }

    // Leading beacon sphere at the live tip of the cumulative trajectory.
    let last_i = count - 1;
    let tip = Vec3::new(x_of(last_i), y_of(pts[last_i].rate), 0.0);
    push_sphere_lit(batch, tip, 0.14, 10, 14, AMBER, 1.0);
    batch.push_point(tip, [AMBER[0], AMBER[1], AMBER[2], 1.0]);
    batch.point_size = 13.0;
}

/// 6. `c2-poisson-fit-bars` (C2 2.2.3): Fitted Poisson PMF bars vs observed goal frequency bars (`k = 0..=7`).
pub fn build_poisson_fit_bars(pois: &PoissonFit, p: &SceneParams, batch: &mut SceneBatch) {
    push_studio_grid(batch, 0.0, 4.4, 2.4, 0.7);
    let fit_grow = anim_ease(p.bar_scale, p.reduced_motion, p.time_sec, 2.2, 0.20);
    let obs_grow = anim_smooth(p.merge, p.reduced_motion, p.time_sec, 1.2, 3.6, 0.35);

    let y_scale = 8.2_f32;
    let spacing = 0.92_f32;
    let x0 = -3.22_f32;

    for k in 0..8usize {
        let x = x0 + (k as f32) * spacing;
        let fh = (pois.fitted[k] * y_scale * fit_grow).max(0.05);
        let oh = (pois.observed[k] * y_scale * obs_grow).max(0.05);

        // Front row: Fitted Poisson PMF (AMBER); Back row: Observed empirical frequencies (BLUE).
        push_bar_lit(batch, x, 0.55, 0.46, 0.44, 0.0, fh, AMBER);
        push_bar_lit(batch, x, -0.55, 0.46, 0.44, 0.0, oh, BLUE);

        // Parity bridge between fitted top and observed top.
        let diff = (pois.fitted[k] - pois.observed[k]).abs();
        let bridge_col = if diff < 0.015 { EMERALD } else { CORAL };
        batch.push_line(
            Vec3::new(x, fh + 0.04, 0.55),
            Vec3::new(x, oh + 0.04, -0.55),
            [bridge_col[0], bridge_col[1], bridge_col[2], 0.90],
        );
        batch.push_point(
            Vec3::new(x, fh + 0.08, 0.55),
            [AMBER[0], AMBER[1], AMBER[2], 0.95],
        );
        batch.push_point(
            Vec3::new(x, oh + 0.08, -0.55),
            [BLUE[0], BLUE[1], BLUE[2], 0.95],
        );

        if k > 0 {
            let px = x - spacing;
            let pfh = (pois.fitted[k - 1] * y_scale * fit_grow).max(0.05);
            batch.push_line(
                Vec3::new(px, pfh + 0.14, 0.55),
                Vec3::new(x, fh + 0.14, 0.55),
                [TEXT_PRIMARY[0], TEXT_PRIMARY[1], TEXT_PRIMARY[2], 0.78],
            );
        }
    }

    // Subtle obsidian base pedestal framing the two rows.
    push_box_lit(
        batch,
        Vec3::new(0.0, -0.05, 0.0),
        Vec3::new(3.85, 0.04, 1.15),
        ELEV,
        1.0,
        0.30,
    );
    batch.point_size = 11.0;
}

#[cfg(test)]
mod anim_ease_floor_cap_tests_836 {
    use super::anim_ease;

    fn assert_close(got: f32, want: f32, tol: f32) {
        assert!((got - want).abs() < tol, "got {got}, want {want}");
    }

    #[test]
    fn anim_ease_floor_quarter_and_cap_at_one_dur_16() {
        // Floor 0.25 on dur 16.0: t 3.8 gives ratio 0.2375 (floored to 0.25), t 4.0 gives exactly 0.25.
        assert_close(anim_ease(None, false, 4.0, 16.0, 0.25), 0.578_125, 1e-6);
        assert_close(anim_ease(None, false, 3.8, 16.0, 0.25), 0.578_125, 1e-6);
        // Ratio 0.2625 sits 5 percent above the floor: 1 - 0.7375^3 = 0.598869140625.
        assert_close(anim_ease(None, false, 4.2, 16.0, 0.25), 0.598_869_1, 1e-5);
        // Cap at 1.0: t 16.0 gives ratio 1.0; t 15.2 gives ratio 0.95, result 1 - 0.05^3.
        assert_close(anim_ease(None, false, 16.0, 16.0, 0.25), 1.0, 1e-6);
        assert_close(anim_ease(None, false, 15.2, 16.0, 0.25), 0.999_875, 1e-6);
    }

    #[test]
    fn anim_ease_override_wins_and_reduced_motion_returns_one() {
        assert_close(anim_ease(Some(0.3), false, 0.0, 16.0, 0.25), 0.3, 1e-6);
        assert_close(anim_ease(None, true, 0.0, 16.0, 0.25), 1.0, 1e-6);
    }
}
