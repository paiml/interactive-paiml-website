//! 2-part WebGL visual parity verifier:
//! Part 1: 1px-dilated `delta-L > 0.06` foreground IoU `>= 0.90`.
//! Part 2: Per-Sovereign-token (`#ffb000`, `#6bd968`, `#7cc4ff`, `#ff5d3b`, `#ebe7dd`)
//! pixel ratio `+/-15%` and centroid `+/-4.0px`.

use crate::state::ContractError;

/// Obsidian background ground (`#0a0a0a`).
pub const GROUND_RGB: [u8; 3] = [0x0a, 0x0a, 0x0a];
/// Foreground relative-luminance delta threshold.
pub const FOREGROUND_LUMA_DELTA: f64 = 0.06;
/// Minimum required 1px-dilated foreground IoU.
pub const MIN_FOREGROUND_IOU: f64 = 0.90;
/// Maximum allowed relative pixel-ratio deviation per Sovereign token (`+/-15%`).
pub const MAX_TOKEN_RATIO_DELTA: f64 = 0.15;
/// Maximum allowed Euclidean centroid shift in pixels per Sovereign token (`+/-4.0px`).
pub const MAX_TOKEN_CENTROID_PX: f64 = 4.0;
/// Sub-4px MSAA corner noise floor so 1–3 stray AA pixels never false-fail an absent token.
pub const TOKEN_MSAA_NOISE_FLOOR_PX: usize = 4;
/// Maximum RGB Euclidean distance for assigning a foreground pixel to a Sovereign token.
const TOKEN_MATCH_MAX_DIST_SQ: i32 = 120 * 120;

/// Named Sovereign palette tokens checked by Part 2.
pub const SOVEREIGN_TOKENS: [(&str, [u8; 3]); 5] = [
    ("amber_#ffb000", [0xff, 0xb0, 0x00]),
    ("green_#6bd968", [0x6b, 0xd9, 0x68]),
    ("blue_#7cc4ff", [0x7c, 0xc4, 0xff]),
    ("coral_#ff5d3b", [0xff, 0x5d, 0x3b]),
    ("ink_#ebe7dd", [0xeb, 0xe7, 0xdd]),
];

/// Raw RGBA8 framebuffer for parity verification.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaFrame {
    pub width: usize,
    pub height: usize,
    pub rgba: Vec<u8>,
}

impl RgbaFrame {
    #[must_use]
    pub fn filled(width: usize, height: usize, rgb: [u8; 3]) -> Self {
        let mut rgba = Vec::with_capacity(width * height * 4);
        for _ in 0..(width * height) {
            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
        Self {
            width,
            height,
            rgba,
        }
    }

    pub fn set_pixel(&mut self, x: usize, y: usize, rgb: [u8; 3]) {
        if x < self.width && y < self.height {
            let idx = (y * self.width + x) * 4;
            self.rgba[idx] = rgb[0];
            self.rgba[idx + 1] = rgb[1];
            self.rgba[idx + 2] = rgb[2];
            self.rgba[idx + 3] = 255;
        }
    }

    pub fn pixel_rgb(&self, x: usize, y: usize) -> [u8; 3] {
        let idx = (y * self.width + x) * 4;
        [self.rgba[idx], self.rgba[idx + 1], self.rgba[idx + 2]]
    }
}

/// Part 2 parity measurement for a single Sovereign color token.
#[derive(Clone, Debug, PartialEq)]
pub struct TokenParity {
    pub name: &'static str,
    pub ref_ratio: f64,
    pub cand_ratio: f64,
    pub ratio_delta: f64,
    pub centroid_shift_px: f64,
    pub passed: bool,
}

/// Combined 2-part WebGL parity verification report.
#[derive(Clone, Debug, PartialEq)]
pub struct ParityReport {
    pub foreground_iou: f64,
    pub iou_passed: bool,
    pub token_reports: Vec<TokenParity>,
    pub passed: bool,
}

fn luma(rgb: [u8; 3]) -> f64 {
    (0.2126 * f64::from(rgb[0]) + 0.7152 * f64::from(rgb[1]) + 0.0722 * f64::from(rgb[2])) / 255.0
}

fn foreground_mask(frame: &RgbaFrame) -> Vec<bool> {
    let bg_luma = luma(GROUND_RGB);
    let mut mask = vec![false; frame.width * frame.height];
    for y in 0..frame.height {
        for x in 0..frame.width {
            let l = luma(frame.pixel_rgb(x, y));
            mask[y * frame.width + x] = (l - bg_luma).abs() > FOREGROUND_LUMA_DELTA;
        }
    }
    mask
}

fn dilate_1px(mask: &[bool], w: usize, h: usize) -> Vec<bool> {
    let mut out = vec![false; w * h];
    for y in 0..h {
        let y0 = y.saturating_sub(1);
        let y1 = (y + 1).min(h - 1);
        for x in 0..w {
            if !mask[y * w + x] {
                continue;
            }
            let x0 = x.saturating_sub(1);
            let x1 = (x + 1).min(w - 1);
            for ny in y0..=y1 {
                for nx in x0..=x1 {
                    out[ny * w + nx] = true;
                }
            }
        }
    }
    out
}

fn classify_token(rgb: [u8; 3]) -> Option<usize> {
    let mut best_idx = None;
    let mut best_dist_sq = TOKEN_MATCH_MAX_DIST_SQ + 1;
    for (idx, (_, tok)) in SOVEREIGN_TOKENS.iter().enumerate() {
        let dr = i32::from(rgb[0]) - i32::from(tok[0]);
        let dg = i32::from(rgb[1]) - i32::from(tok[1]);
        let db = i32::from(rgb[2]) - i32::from(tok[2]);
        let d2 = dr * dr + dg * dg + db * db;
        if d2 < best_dist_sq {
            best_dist_sq = d2;
            best_idx = Some(idx);
        }
    }
    best_idx
}

#[derive(Clone, Copy, Default)]
struct TokenStats {
    count: usize,
    sum_x: f64,
    sum_y: f64,
}

fn collect_token_stats(frame: &RgbaFrame, mask: &[bool]) -> [TokenStats; 5] {
    let mut stats = [TokenStats::default(); 5];
    for y in 0..frame.height {
        for x in 0..frame.width {
            if !mask[y * frame.width + x] {
                continue;
            }
            if let Some(tid) = classify_token(frame.pixel_rgb(x, y)) {
                stats[tid].count += 1;
                stats[tid].sum_x += x as f64;
                stats[tid].sum_y += y as f64;
            }
        }
    }
    stats
}

fn compute_dilated_iou(fg_ref: &[bool], fg_cand: &[bool], w: usize, h: usize) -> f64 {
    let dil_ref = dilate_1px(fg_ref, w, h);
    let dil_cand = dilate_1px(fg_cand, w, h);
    let mut matched = 0usize;
    let mut unmatched = 0usize;
    for i in 0..fg_ref.len() {
        if fg_ref[i] {
            if dil_cand[i] {
                matched += 1;
            } else {
                unmatched += 1;
            }
        }
        if fg_cand[i] {
            if dil_ref[i] {
                matched += 1;
            } else {
                unmatched += 1;
            }
        }
    }
    let denom = matched + 2 * unmatched;
    if denom == 0 {
        0.0
    } else {
        matched as f64 / denom as f64
    }
}

fn evaluate_token_parity(
    name: &'static str,
    rs: TokenStats,
    cs: TokenStats,
    total_px: f64,
) -> TokenParity {
    let ref_ratio = rs.count as f64 / total_px;
    let cand_ratio = cs.count as f64 / total_px;
    let (ratio_delta, centroid_shift_px, passed) =
        if rs.count < TOKEN_MSAA_NOISE_FLOOR_PX && cs.count < TOKEN_MSAA_NOISE_FLOOR_PX {
            (0.0, 0.0, true)
        } else if rs.count == 0 || cs.count == 0 {
            (1.0, f64::INFINITY, false)
        } else {
            let rd = (cand_ratio - ref_ratio).abs() / ref_ratio;
            let shift = (cs.sum_x / cs.count as f64 - rs.sum_x / rs.count as f64)
                .hypot(cs.sum_y / cs.count as f64 - rs.sum_y / rs.count as f64);
            (
                rd,
                shift,
                rd <= MAX_TOKEN_RATIO_DELTA && shift <= MAX_TOKEN_CENTROID_PX,
            )
        };
    TokenParity {
        name,
        ref_ratio,
        cand_ratio,
        ratio_delta,
        centroid_shift_px,
        passed,
    }
}

/// Verify 2-part WebGL visual parity between `reference` and `candidate` RGBA8 frames.
pub fn verify_visual_parity(
    reference: &RgbaFrame,
    candidate: &RgbaFrame,
) -> Result<ParityReport, ContractError> {
    if reference.width == 0 || reference.height == 0 {
        return Err(ContractError::new(
            "sim-product-v1",
            "empty_frame_dimensions",
            format!("{}x{}", reference.width, reference.height),
        ));
    }
    if reference.width != candidate.width || reference.height != candidate.height {
        return Err(ContractError::new(
            "sim-product-v1",
            "frame_dimension_mismatch",
            format!(
                "{}x{} != {}x{}",
                reference.width, reference.height, candidate.width, candidate.height
            ),
        ));
    }
    let expected_len = reference.width * reference.height * 4;
    if reference.rgba.len() != expected_len || candidate.rgba.len() != expected_len {
        return Err(ContractError::new(
            "sim-product-v1",
            "invalid_rgba_buffer_len",
            format!("{}/{}", reference.rgba.len(), candidate.rgba.len()),
        ));
    }

    let fg_ref = foreground_mask(reference);
    let fg_cand = foreground_mask(candidate);
    let foreground_iou = compute_dilated_iou(&fg_ref, &fg_cand, reference.width, reference.height);
    let iou_passed = foreground_iou >= MIN_FOREGROUND_IOU;

    let total_px = (reference.width * reference.height) as f64;
    let ref_stats = collect_token_stats(reference, &fg_ref);
    let cand_stats = collect_token_stats(candidate, &fg_cand);

    let token_reports: Vec<TokenParity> = SOVEREIGN_TOKENS
        .iter()
        .enumerate()
        .map(|(idx, (name, _))| {
            evaluate_token_parity(name, ref_stats[idx], cand_stats[idx], total_px)
        })
        .collect();
    let all_tokens_pass = token_reports.iter().all(|t| t.passed);

    Ok(ParityReport {
        foreground_iou,
        iou_passed,
        token_reports,
        passed: iou_passed && all_tokens_pass,
    })
}

#[cfg(test)]
mod pin_605_iou_and_centroid_boundary {
    use super::*;

    fn ink_row(ref_xs: &[usize], cand_xs: &[usize]) -> ParityReport {
        let ink = SOVEREIGN_TOKENS[4].1;
        let mut reference = RgbaFrame::filled(12, 1, GROUND_RGB);
        let mut candidate = RgbaFrame::filled(12, 1, GROUND_RGB);
        ref_xs.iter().for_each(|&x| reference.set_pixel(x, 0, ink));
        cand_xs.iter().for_each(|&x| candidate.set_pixel(x, 0, ink));
        verify_visual_parity(&reference, &candidate).expect("row report")
    }

    #[test]
    fn foreground_iou_is_exactly_half_with_one_extra_candidate_pixel() {
        let white = [0xff; 3];
        let mut reference = RgbaFrame::filled(5, 1, GROUND_RGB);
        reference.set_pixel(1, 0, white);
        let mut candidate = RgbaFrame::filled(5, 1, GROUND_RGB);
        candidate.set_pixel(2, 0, white);
        candidate.set_pixel(4, 0, white);
        let report = verify_visual_parity(&reference, &candidate).expect("iou report");
        assert!((report.foreground_iou - 0.5).abs() < 1e-9);
        assert!(!report.iou_passed && !report.passed);
    }

    #[test]
    fn ink_centroid_shift_boundary_is_inclusive_at_four_px() {
        // Ref mean x 4.0 vs candidate mean 8.0 (shift 4.0) or 8.2 (shift 4.2)
        let at = ink_row(&[2, 3, 4, 5, 6], &[6, 7, 8, 9, 10]).token_reports[4].clone();
        assert!((at.centroid_shift_px - 4.0).abs() < 1e-9 && at.passed);
        let over = ink_row(&[2, 3, 4, 5, 6], &[6, 7, 8, 9, 11]).token_reports[4].clone();
        assert!((over.centroid_shift_px - 4.2).abs() < 1e-9 && !over.passed);
    }
}

#[cfg(test)]
mod pin_900_token_ratio_delta_boundary {
    use super::*;

    fn tokens(count: usize) -> TokenStats {
        // Same centroid on both sides, so only the pixel ratio decides the verdict.
        TokenStats {
            count,
            sum_x: count as f64 * 10.0,
            sum_y: count as f64 * 10.0,
        }
    }

    #[test]
    fn ratio_delta_145_percent_passes_both_sides() {
        let over_side = evaluate_token_parity("amber", tokens(200), tokens(229), 1000.0);
        assert!((over_side.ratio_delta - 0.145).abs() < 1e-9 && over_side.passed);
        let under_side = evaluate_token_parity("amber", tokens(200), tokens(171), 1000.0);
        assert!((under_side.ratio_delta - 0.145).abs() < 1e-9 && under_side.passed);
    }

    #[test]
    fn ratio_delta_155_percent_fails_both_sides() {
        let over_side = evaluate_token_parity("amber", tokens(200), tokens(231), 1000.0);
        assert!((over_side.ratio_delta - 0.155).abs() < 1e-9 && !over_side.passed);
        let under_side = evaluate_token_parity("amber", tokens(200), tokens(169), 1000.0);
        assert!((under_side.ratio_delta - 0.155).abs() < 1e-9 && !under_side.passed);
    }
}

#[cfg(test)]
mod pin_932_msaa_noise_floor {
    use super::*;

    fn stats(count: usize) -> TokenStats {
        // Same centroid (10, 10) on every count, so only the floor and ratio decide.
        TokenStats {
            count,
            sum_x: count as f64 * 10.0,
            sum_y: count as f64 * 10.0,
        }
    }

    fn verdict(ref_count: usize, cand_count: usize) -> bool {
        evaluate_token_parity("amber", stats(ref_count), stats(cand_count), 1000.0).passed
    }

    #[test]
    fn floor_passes_three_and_fails_four_against_empty_side() {
        assert!(verdict(3, 0));
        assert!(!verdict(4, 0));
    }

    #[test]
    fn floor_needs_both_sides_under_four() {
        assert!(!verdict(3, 4));
        assert!(!verdict(4, 3));
    }

    #[test]
    fn floor_does_not_apply_at_or_over_four_on_both_sides() {
        assert!(verdict(4, 4));
    }
}
