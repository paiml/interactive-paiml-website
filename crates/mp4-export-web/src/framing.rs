//! Multi-resolution non-occluding perimeter-band framing and burn-in presets.
//!
//! Implements NASA-ERS-EXPORT-001 geometry (1080p/1440p/4K), 5-bit burn-in toggles,
//! HUD strip text clipping, ASCII sanitization, and export filename formatting.

use crate::cadence::push_u64;

/// Default 1440p export width in pixels.
pub const EXPORT_WIDTH: u32 = 2560;

/// Default 1440p export height in pixels.
pub const EXPORT_HEIGHT: u32 = 1440;

/// Base 1080p bottom HUD band height (`B = 80 @ 1080p`, `108 @ 1440p`, `160 @ 4K`).
pub const BASE_BOTTOM_BAND: f64 = 80.0;

/// Base 1080p optional top engineering band height (`T = 64 @ 1080p`, `86 @ 1440p`, `128 @ 4K`).
pub const BASE_TOP_BAND: f64 = 64.0;

/// Obsidian ground color (`--bg-ground` from `tokens.toml`).
pub const BG_GROUND_HEX: &str = "#0a0a0a";

/// Surface color for perimeter bands (`--bg-surface` from `tokens.toml`).
pub const HUD_BG_HEX: &str = "#101010";

/// Subtle border color (`--border-subtle` from `tokens.toml`).
pub const BORDER_SUBTLE_HEX: &str = "#2e2b24";

/// Primary text color (`--text-primary`, 15.4:1 on `#101010`).
pub const TEXT_PRIMARY_HEX: &str = "#ebe7dd";

/// Secondary text color (`--text-secondary`, 10.4:1 on `#101010`).
pub const TEXT_SECONDARY_HEX: &str = "#c4bfb3";

/// Accent amber-gold color (`--accent`, 10.4:1 on `#101010`).
pub const ACCENT_HEX: &str = "#ffb000";

/// NASA-ERS-EXPORT-001 §3 WCAG >= 7:1 color-blind-safe status colors on `#101010`.
pub const STATUS_PASS_HEX: &str = "#56B4E9";
pub const STATUS_WARN_HEX: &str = "#F0E442";
pub const STATUS_FAIL_HEX: &str = "#FF8C69";

/// Composable 5-bit burn-in toggle bitmask (`u8` for tiny WASM size).
pub const BURN_URL: u8 = 1 << 0;
pub const BURN_MATH: u8 = 1 << 1;
pub const BURN_STATIC: u8 = 1 << 2;
pub const BURN_DYNAMIC: u8 = 1 << 3;
pub const BURN_CODE: u8 = 1 << 4;

/// The five burn-in toggle controls: `(CSS selector, mask bit)`. The one table behind both
/// reading the checkboxes and applying a preset to them.
pub const BURN_CONTROLS: [(&str, u8); 5] = [
    ("[data-mp4-burn=\"url\"]", BURN_URL),
    ("[data-mp4-burn=\"math\"]", BURN_MATH),
    ("[data-mp4-burn=\"static\"]", BURN_STATIC),
    ("[data-mp4-burn=\"dynamic\"]", BURN_DYNAMIC),
    ("[data-mp4-burn=\"code\"]", BURN_CODE),
];

/// Map a NASA-ERS-EXPORT-001 preset value (`clean`, `learner`, `nasa`, `marketing`) to its
/// 5-bit burn-in mask, or `None` for any other value, `custom` included.
#[must_use]
pub fn burn_mask_for_preset(val: &str) -> Option<u8> {
    match val.trim_ascii() {
        "clean" => Some(0),
        "learner" => Some(BURN_URL | BURN_MATH | BURN_CODE),
        "nasa" | "nasa-verification" => {
            Some(BURN_URL | BURN_MATH | BURN_STATIC | BURN_DYNAMIC | BURN_CODE)
        }
        "marketing" => Some(BURN_URL | BURN_DYNAMIC | BURN_CODE),
        _ => None,
    }
}

/// Framing mode selected by the user in `.sim-export-bar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramingMode {
    /// Non-occluding perimeter bands (bottom telemetry + optional top math/contract) around stage.
    HudWatermark,
    /// Full-stage framing with lower-right watermark pill (legacy compatibility mode).
    FullFrameWatermarked,
}

impl FramingMode {
    /// Parse `<select>` option value into a `FramingMode`.
    #[must_use]
    pub fn from_value(val: &str) -> Self {
        match val.trim_ascii() {
            "full" | "full-frame" => Self::FullFrameWatermarked,
            _ => Self::HudWatermark,
        }
    }
}

/// True when the bottom strip carries live telemetry: the HUD framing always does, Full Frame
/// only when the Live Telemetry toggle is on.
#[must_use]
pub fn shows_telemetry(framing: FramingMode, burn_mask: u8) -> bool {
    framing == FramingMode::HudWatermark || (burn_mask & BURN_DYNAMIC) != 0
}

/// Exact NASA-ERS-EXPORT-001 §2 even-pixel non-occluding band geometry for any 16:9 tier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BandGeometry {
    pub top_h: u32,
    pub bottom_h: u32,
    pub stage_y: u32,
    pub stage_h: u32,
    pub margin: f64,
    pub scale: f64,
}

fn round_even(v: f64) -> u32 {
    let r = (v * 0.5).ceil() as u32;
    r * 2
}

/// Compute exact non-occluding perimeter band dimensions (`1080p: B=80/T=64`, `1440p: B=108/T=86`,
/// `4K: B=160/T=128`).
#[must_use]
pub fn band_geometry(canvas_h: u32, has_top_band: bool, has_bottom_band: bool) -> BandGeometry {
    let scale = f64::from(canvas_h) / 1080.0;
    let top_h = if has_top_band {
        round_even(BASE_TOP_BAND * scale)
    } else {
        0
    };
    let bottom_h = if has_bottom_band {
        round_even(BASE_BOTTOM_BAND * scale)
    } else {
        0
    };
    let stage_h = canvas_h.saturating_sub(top_h + bottom_h);
    let margin = f64::from(round_even(28.0 * scale));
    BandGeometry {
        top_h,
        bottom_h,
        stage_y: top_h,
        stage_h,
        margin,
        scale,
    }
}

/// Which top-band items are drawn `(math, static_contract)`: toggled on AND present on the page.
#[must_use]
pub fn visible_top_items(burn_mask: u8, math_present: bool, static_present: bool) -> (bool, bool) {
    (
        (burn_mask & BURN_MATH) != 0 && math_present,
        (burn_mask & BURN_STATIC) != 0 && static_present,
    )
}

/// Bands of one export frame. The URL watermark pill is drawn in every framing and every burn
/// mask, so the bottom band that holds it is always reserved: no burn-in covers the stage.
#[must_use]
pub fn frame_bands(canvas_h: u32, has_top_band: bool) -> BandGeometry {
    band_geometry(canvas_h, has_top_band, true)
}

/// Destination rectangle on the offscreen canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Compute aspect-preserving letterbox/pillarbox destination rect for `src_w x src_h`
/// strictly inside `(0..dst_w, y_offset..y_offset+dst_h)`.
#[must_use]
pub fn fit_stage_rect_in(
    src_w: u32,
    src_h: u32,
    dst_w: u32,
    dst_h: u32,
    y_offset: u32,
) -> DrawRect {
    let dst_wf = f64::from(dst_w);
    let dst_hf = f64::from(dst_h);
    let y0 = f64::from(y_offset);
    if src_w == 0 || src_h == 0 {
        return DrawRect {
            x: 0.0,
            y: y0,
            w: dst_wf,
            h: dst_hf,
        };
    }
    let src_wf = f64::from(src_w);
    let src_hf = f64::from(src_h);
    let scale = (dst_wf / src_wf).min(dst_hf / src_hf);
    let w = (src_wf * scale).round();
    let h = (src_hf * scale).round();
    let x = ((dst_wf - w) * 0.5).floor();
    let y = y0 + ((dst_hf - h) * 0.5).floor();
    DrawRect { x, y, w, h }
}

/// True enlargement of the source on the export frame: destination height over source height.
/// A source with no height has no scale to report, so it reads as 1:1 (`1.0`).
#[must_use]
pub fn export_scale(dst: DrawRect, src_h: u32) -> f64 {
    if src_h == 0 {
        return 1.0;
    }
    dst.h / f64::from(src_h)
}

/// Scale label with two decimals and an `x` suffix, e.g. `2.62x`, built without `format!`.
#[must_use]
pub fn upscale_label(scale: f64) -> String {
    let hundredths = (scale * 100.0).round() as u64;
    let (whole, frac) = (hundredths / 100, hundredths % 100);
    let mut out = String::with_capacity(6);
    push_u64(&mut out, whole);
    out.push('.');
    if frac < 10 {
        out.push('0');
    }
    push_u64(&mut out, frac);
    out.push('x');
    out
}

/// Progress-line suffix for the true export scale, e.g. ` | src 678x381 2.46x`. `bands` is `None`
/// before the first frame is laid out, and the suffix is then empty.
#[must_use]
pub fn src_scale_tag(src_w: u32, src_h: u32, dst_w: u32, bands: Option<BandGeometry>) -> String {
    let Some(b) = bands else {
        return String::new();
    };
    let dst = fit_stage_rect_in(src_w, src_h, dst_w, b.stage_h, b.stage_y);
    let mut out = String::from(" | src ");
    push_u64(&mut out, u64::from(src_w));
    out.push('x');
    push_u64(&mut out, u64::from(src_h));
    out.push(' ');
    out.push_str(&upscale_label(export_scale(dst, src_h)));
    out
}

/// Codec-size contract (PORT-WGL2 R-13): the offscreen drawing buffer must be exactly the codec
/// size of the locked tier. Both dimensions must match; a transposed size is a mismatch.
#[must_use]
pub fn codec_size_ok(off_w: u32, off_h: u32, tier_w: u32, tier_h: u32) -> bool {
    off_w == tier_w && off_h == tier_h
}

/// Sanitize a prerendered `data-mp4-*` burn-in string to clean single-line printable ASCII
/// (`0x20..=0x7E`, stripping control chars and Unicode bidi overrides, capped at `max_len`).
#[must_use]
pub fn sanitize_burn_text(raw: &str, max_len: usize) -> String {
    clean_ws(raw, max_len, true)
}

fn clean_ws(raw: &str, max_len: usize, ascii_only: bool) -> String {
    let mut out = String::with_capacity(raw.len().min(max_len));
    let mut prev_space = true;
    for ch in raw.chars() {
        if out.len() >= max_len {
            break;
        }
        if ch.is_ascii_whitespace() {
            if !prev_space {
                out.push(' ');
                prev_space = true;
            }
        } else if !ascii_only || (' '..='~').contains(&ch) {
            out.push(ch);
            prev_space = false;
        }
    }
    while out.ends_with(' ') {
        out.pop();
    }
    out
}

/// Flag words `(word, severity)`. A plural counter word (violations, failures, warnings) followed by an
/// all-zero integer is clean ("Violations: 0"); every other flag word flags whatever follows it.
const FLAGS: [(&str, u8); 15] = [
    ("fail", 2),
    ("fails", 2),
    ("failed", 2),
    ("failure", 2),
    ("failures", 2),
    ("falsified", 2),
    ("nan", 2),
    ("violation", 2),
    ("violations", 2),
    ("warn", 1),
    ("warns", 1),
    ("warning", 1),
    ("warnings", 1),
    ("clamp", 1),
    ("clamped", 1),
];

/// Worst severity (2 fail, 1 warn, 0 clean) over the flag words of `line`, ASCII case-insensitive.
/// Words are whole tokens split on punctuation and dots, so "Finance" or "Nano" never match "nan"
/// but "NaN.0%" does. A counter is zero when the next token is made of `0` and `.` only ("0",
/// "00", "0.0"); "0.5" is not.
fn line_severity(line: &str) -> u8 {
    let mut worst = 0;
    let mut toks = line
        .as_bytes()
        .split(|c| !(c.is_ascii_alphanumeric() || *c == b'.'))
        .filter(|t| !t.is_empty())
        .peekable();
    while let Some(t) = toks.next() {
        let zero = toks
            .peek()
            .is_some_and(|n| n.contains(&b'0') && n.iter().all(|b| matches!(b, b'0' | b'.')));
        for w in t.split(|b| *b == b'.') {
            if let Some(&(f, sev)) = FLAGS
                .iter()
                .find(|f| w.eq_ignore_ascii_case(f.0.as_bytes()))
            {
                if !(f.ends_with('s') && zero) {
                    worst = worst.max(sev);
                }
            }
        }
    }
    worst
}

/// Classify live HUD telemetry text into NASA-ERS-EXPORT-001 triple-encoded `(label, hex_color)`.
#[must_use]
pub fn classify_telemetry_status(line: &str) -> (&'static str, &'static str) {
    match line_severity(line) {
        2 => ("\u{25A0} FAIL", STATUS_FAIL_HEX),
        1 => ("\u{25B2} WARN", STATUS_WARN_HEX),
        _ => ("\u{25CF} PASS", STATUS_PASS_HEX),
    }
}

/// Status of the live telemetry fragments alone: the page title is never classified.
#[must_use]
pub fn telemetry_status(telemetry: &[String]) -> (&'static str, &'static str) {
    classify_telemetry_status(&format_hud_line("", telemetry))
}

fn collapse_ascii_ws(text: &str) -> String {
    clean_ws(text, usize::MAX, false)
}

fn clip_prefix<F>(cleaned: &str, ellipsis: &str, max_width: f64, measure: &mut F) -> String
where
    F: FnMut(&str) -> f64,
{
    let mut best_len = 0usize;
    let mut cur = String::with_capacity(cleaned.len() + ellipsis.len());
    for ch in cleaned.chars() {
        cur.push(ch);
        let prev_len = cur.len();
        cur.push_str(ellipsis);
        let fits = measure(&cur) <= max_width;
        cur.truncate(prev_len);
        if !fits {
            break;
        }
        best_len = prev_len;
    }
    cur.truncate(best_len);
    cur
}

/// Clip `text` so `measure(candidate) <= max_width`, appending `"..."` when truncated. Returns an
/// empty string when the ellipsis alone does not fit.
#[must_use]
pub fn clip_hud_text<F>(text: &str, max_width: f64, mut measure: F) -> String
where
    F: FnMut(&str) -> f64,
{
    let cleaned = collapse_ascii_ws(text);
    if max_width <= 0.0 || cleaned.is_empty() {
        return String::new();
    }
    if measure(&cleaned) <= max_width {
        return cleaned;
    }
    let ellipsis = "...";
    if measure(ellipsis) > max_width {
        return String::new();
    }
    let mut out = clip_prefix(&cleaned, ellipsis, max_width, &mut measure);
    while out.ends_with(' ') {
        out.pop();
    }
    out.push_str(ellipsis);
    out
}

/// Join non-empty title and telemetry fragments into a single ASCII-safe HUD line.
#[must_use]
pub fn format_hud_line(title: &str, telemetry: &[String]) -> String {
    let mut out = String::new();
    let t = title.trim_ascii();
    if !t.is_empty() {
        out.push_str(t);
    }
    for item in telemetry {
        let piece = collapse_ascii_ws(item);
        if !piece.is_empty() {
            if !out.is_empty() {
                out.push_str("  |  ");
            }
            out.push_str(&piece);
        }
    }
    out
}

/// Sanitize a page slug into a safe download filename (`<slug>-<tier>.<ext>`).
#[must_use]
pub fn export_filename_for(slug: &str, tier_tag: &str, ext: &str) -> String {
    let mut clean = String::new();
    let mut last_dash = false;
    for ch in slug.chars() {
        if ch.is_ascii_alphanumeric() {
            clean.push(ch.to_ascii_lowercase());
            last_dash = false;
        } else if !last_dash && !clean.is_empty() {
            clean.push('-');
            last_dash = true;
        }
    }
    while clean.ends_with('-') {
        clean.pop();
    }
    if clean.is_empty() {
        clean.push_str("interactive-paiml");
    }
    let mut out = String::with_capacity(clean.len() + tier_tag.len() + 2 + ext.len());
    out.push_str(&clean);
    out.push('-');
    out.push_str(tier_tag);
    out.push('.');
    for ch in ext.chars().skip_while(|&c| c == '.') {
        out.push(ch);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nasa_band_geometry_and_presets() {
        assert_eq!(burn_mask_for_preset("clean"), Some(0));
        assert_eq!(
            burn_mask_for_preset("learner"),
            Some(BURN_URL | BURN_MATH | BURN_CODE)
        );
        assert_eq!(burn_mask_for_preset("nasa"), Some(31));
        assert_eq!(burn_mask_for_preset("nasa-verification"), Some(31));
        assert_eq!(
            burn_mask_for_preset("marketing"),
            Some(BURN_URL | BURN_DYNAMIC | BURN_CODE)
        );
        assert_eq!(burn_mask_for_preset("custom"), None);

        // Exact NASA-ERS-EXPORT-001 §2 table!
        let g1080 = band_geometry(1080, true, true);
        assert_eq!((g1080.top_h, g1080.bottom_h, g1080.stage_h), (64, 80, 936));
        let g1440 = band_geometry(1440, true, true);
        assert_eq!(
            (g1440.top_h, g1440.bottom_h, g1440.stage_h),
            (86, 108, 1246)
        );
        let g4k = band_geometry(2160, true, true);
        assert_eq!((g4k.top_h, g4k.bottom_h, g4k.stage_h), (128, 160, 1872));
        let g_no_top = band_geometry(1440, false, true);
        assert_eq!((g_no_top.top_h, g_no_top.stage_h), (0, 1332));
        let g_none = band_geometry(1080, false, false);
        assert_eq!(
            (g_none.top_h, g_none.bottom_h, g_none.stage_h),
            (0, 0, 1080)
        );
    }

    fn overlaps(a: &DrawRect, b: &DrawRect) -> bool {
        a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h
    }

    #[test]
    fn burn_controls_are_one_table_covering_every_bit() {
        let mut union = 0u8;
        for (sel, bit) in BURN_CONTROLS {
            assert_eq!(bit.count_ones(), 1, "{sel}");
            assert_eq!(union & bit, 0, "{sel} repeats a bit");
            union |= bit;
        }
        assert_eq!(union, 31);
        for preset in ["clean", "learner", "nasa", "marketing"] {
            assert!(burn_mask_for_preset(preset).is_some_and(|m| m <= 31));
        }
        assert!(shows_telemetry(FramingMode::HudWatermark, 0));
        assert!(!shows_telemetry(
            FramingMode::FullFrameWatermarked,
            BURN_URL
        ));
        assert!(shows_telemetry(
            FramingMode::FullFrameWatermarked,
            BURN_DYNAMIC
        ));
        assert_eq!(visible_top_items(BURN_MATH, true, true), (true, false));
        assert_eq!(visible_top_items(BURN_STATIC, true, true), (false, true));
        assert_eq!(visible_top_items(31, false, false), (false, false));
    }

    fn pill_rect(wm: &crate::watermark::WatermarkLayout) -> DrawRect {
        DrawRect {
            x: wm.pill_x,
            y: wm.pill_y,
            w: wm.pill_w,
            h: wm.pill_h,
        }
    }

    /// Every label width, from empty to far over the 42% cap: pills stay clear of the stage.
    fn check_pills_clear_of_stage(
        w: u32,
        h: u32,
        stage: &DrawRect,
        strip_y: f64,
        tag: &str,
    ) -> u32 {
        use crate::watermark::watermark_layout_scaled;
        let mut cases = 0;
        for label_w in [0.0, 300.0, 1.0e6] {
            let pill = pill_rect(&watermark_layout_scaled(w, h, label_w));
            assert!(!overlaps(&pill, stage), "{tag}");
            assert!(pill.y >= strip_y && pill.y + pill.h <= f64::from(h));
            assert!(pill.x >= 0.0 && pill.x + pill.w <= f64::from(w));
            // The Code Link pill sits left of the URL pill, at the same height.
            let code_w = (f64::from(w) * 0.24).floor();
            let code = DrawRect {
                x: pill.x - code_w - 14.0,
                ..pill
            };
            assert!(!overlaps(&code, stage), "{tag}");
            cases += 1;
        }
        cases
    }

    /// One tier and one top-band state: bands tile the frame and nothing covers the stage.
    fn check_tier_bands(tier: crate::cadence::ExportTier, top: (u8, bool, bool), tag: &str) -> u32 {
        let (mask, math_on, static_on) = top;
        let (w, h) = tier.dims();
        let (show_math, show_static) = visible_top_items(mask, math_on, static_on);
        let bands = frame_bands(h, show_math || show_static);
        let stage = DrawRect {
            x: 0.0,
            y: f64::from(bands.stage_y),
            w: f64::from(w),
            h: f64::from(bands.stage_h),
        };
        assert_eq!(bands.top_h + bands.stage_h + bands.bottom_h, h);
        assert!(bands.bottom_h > 0, "{tag}: no bottom band");
        let strip_y = f64::from(h - bands.bottom_h);
        let cases = check_pills_clear_of_stage(w, h, &stage, strip_y, tag);
        for (sw, sh) in [(1, 1), (4, 3), (16, 9), (21, 9), (0, 0)] {
            let fit = fit_stage_rect_in(sw, sh, w, bands.stage_h, bands.stage_y);
            assert!(fit.y >= stage.y && fit.y + fit.h <= stage.y + stage.h);
        }
        cases
    }

    #[test]
    fn no_burn_in_ever_covers_the_stage() {
        use crate::cadence::ExportTier;
        use crate::watermark::watermark_layout_scaled;

        let tiers = [
            ExportTier::Uhd4k60,
            ExportTier::Qhd1440p60,
            ExportTier::Hd1080p60,
            ExportTier::Hd720p30,
        ];
        let mut cases = 0;
        for framing in [FramingMode::HudWatermark, FramingMode::FullFrameWatermarked] {
            for mask in 0u8..32 {
                for (math_on, static_on) in
                    [(false, false), (true, false), (false, true), (true, true)]
                {
                    for tier in tiers {
                        let tag = format!("{framing:?} mask {mask} {tier:?}");
                        cases += check_tier_bands(tier, (mask, math_on, static_on), &tag);
                    }
                }
            }
        }
        assert_eq!(cases, 2 * 32 * 4 * 4 * 3);

        // Without a reserved bottom band the pill WOULD sit on the stage (the defect).
        let pill = pill_rect(&watermark_layout_scaled(1920, 1080, 300.0));
        let bare = band_geometry(1080, false, false);
        let stage = DrawRect {
            x: 0.0,
            y: f64::from(bare.stage_y),
            w: 1920.0,
            h: f64::from(bare.stage_h),
        };
        assert!(overlaps(&pill, &stage));
    }

    #[test]
    fn export_scale_labels_the_true_upscale() {
        let tall = |h: f64| DrawRect {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h,
        };
        // 1000 / 381 = 2.6247 -> "2.62x" (1080p stage over the 678x381 on-page canvas).
        assert_eq!(upscale_label(export_scale(tall(1000.0), 381)), "2.62x");
        // 2000 / 381 = 5.2493 -> "5.25x" (4K stage).
        assert_eq!(upscale_label(export_scale(tall(2000.0), 381)), "5.25x");
        // 381 / 381 = 1 -> "1.00x" (no enlargement, zero-padded fraction).
        assert_eq!(upscale_label(export_scale(tall(381.0), 381)), "1.00x");
        // 381 / 1 = 381 -> "381.00x" (whole part keeps its digits).
        assert_eq!(upscale_label(export_scale(tall(381.0), 1)), "381.00x");
        // No source height: the 1:1 fallback, never a division by zero.
        assert_eq!(export_scale(tall(1000.0), 0), 1.0);
        assert_eq!(upscale_label(export_scale(tall(1000.0), 0)), "1.00x");
    }

    #[test]
    fn upscale_label_pads_the_fraction_below_ten() {
        // f64 1.05 = 1.0500000000000000444; x100 = 105.00000000000000444, which rounds to the
        // nearest f64 105.0 (ulp near 105 is 1.4e-14). round -> 105 -> whole 1, frac 5 -> "1.05x".
        assert_eq!(upscale_label(1.05), "1.05x");
        // f64 1.09 = 1.0900000000000000355; x100 -> 109.0 -> frac 9 (still padded) -> "1.09x".
        assert_eq!(upscale_label(1.09), "1.09x");
        // 1.10 -> 110 -> frac 10 is not padded -> "1.10x".
        assert_eq!(upscale_label(1.10), "1.10x");
        // f64 2.10 = 2.1000000000000000888; x100 -> 210.0 -> "2.10x".
        assert_eq!(upscale_label(2.10), "2.10x");
        // 1.0 -> 100 -> frac 0 -> "1.00x".
        assert_eq!(upscale_label(1.0), "1.00x");
    }

    #[test]
    fn src_scale_tag_names_source_and_true_scale() {
        // No bands yet: empty suffix.
        assert_eq!(src_scale_tag(678, 381, 1920, None), "");
        // 1080p bands: stage 936 tall at y 64. Fit height = 936 (the width-limited scale is
        // 1920/678 = 2.83, the height-limited one 936/381 = 2.4567). 936 / 381 = 2.4567 -> "2.46x".
        let hd = band_geometry(1080, true, true);
        assert_eq!(
            src_scale_tag(678, 381, 1920, Some(hd)),
            " | src 678x381 2.46x"
        );
        // 4K bands: stage 1872 tall at y 128. 1872 / 381 = 4.9134 -> 491.34 -> "4.91x".
        let uhd = band_geometry(2160, true, true);
        assert_eq!(
            src_scale_tag(678, 381, 3840, Some(uhd)),
            " | src 678x381 4.91x"
        );
        // Width-limited source: 1000x100 into the 1920 x 936 stage at y 64. The width scale
        // 1920 / 1000 = 1.92 is smaller than the height scale 936 / 100 = 9.36, so the fit is
        // 1920 x 192 (w = 1000 x 1.92, h = 100 x 1.92). Label = 192 / 100 = 1.92 -> "1.92x".
        // A swapped src_w/src_h in the fit call would give 9.36x instead.
        assert_eq!(
            src_scale_tag(1000, 100, 1920, Some(hd)),
            " | src 1000x100 1.92x"
        );
    }

    #[test]
    fn codec_size_ok_accepts_the_exact_1080p_and_4k_tier_sizes() {
        use crate::cadence::ExportTier;
        // ExportTier::Hd1080p60.dims() = (1920, 1080); ExportTier::Uhd4k60.dims() = (3840, 2160).
        let (w, h) = ExportTier::Hd1080p60.dims();
        assert!(codec_size_ok(1920, 1080, w, h));
        let (w, h) = ExportTier::Uhd4k60.dims();
        assert!(codec_size_ok(3840, 2160, w, h));
    }

    #[test]
    fn codec_size_ok_rejects_another_tier_or_transposed_size() {
        use crate::cadence::ExportTier;
        // 1920x1080 against the 4K tier (3840x2160): both axes differ.
        let (w, h) = ExportTier::Uhd4k60.dims();
        assert!(!codec_size_ok(1920, 1080, w, h));
        // 1280x720 and 2560x1440 against the 1080p tier (1920x1080): false.
        let (w, h) = ExportTier::Hd1080p60.dims();
        assert!(!codec_size_ok(1280, 720, w, h));
        assert!(!codec_size_ok(2560, 1440, w, h));
        // Transposed 1080x1920 against 1920x1080: 1080 != 1920 and 1920 != 1080, so false.
        assert!(!codec_size_ok(1080, 1920, w, h));
    }

    #[test]
    fn codec_size_ok_rejects_a_one_pixel_off_width() {
        use crate::cadence::ExportTier;
        // Width 1921 and 1919 against 1920: each false (kills a height-only compare).
        let (w, h) = ExportTier::Hd1080p60.dims();
        assert!(!codec_size_ok(w + 1, h, w, h));
        assert!(!codec_size_ok(w - 1, h, w, h));
    }

    #[test]
    fn codec_size_ok_rejects_a_one_pixel_off_height() {
        use crate::cadence::ExportTier;
        // Height 1081 and 1079 against 1080: each false (kills a width-only compare).
        let (w, h) = ExportTier::Hd1080p60.dims();
        assert!(!codec_size_ok(w, h + 1, w, h));
        assert!(!codec_size_ok(w, h - 1, w, h));
    }

    #[test]
    fn counter_words_are_zero_clean_other_flags_are_not() {
        let pass = ("\u{25CF} PASS", STATUS_PASS_HEX);
        let fail = ("\u{25A0} FAIL", STATUS_FAIL_HEX);
        let warn = ("\u{25B2} WARN", STATUS_WARN_HEX);
        // Only counter words may be zero-clean; a decimal is never zero; any other flag word
        // flags whatever follows it.
        assert_eq!(classify_telemetry_status("Violations: 0.5"), fail);
        assert_eq!(classify_telemetry_status("Warnings: 0.5"), warn);
        assert_eq!(classify_telemetry_status("energy nan 0.003"), fail);
        assert_eq!(classify_telemetry_status("NaN 0.0%"), fail);
        assert_eq!(classify_telemetry_status("clamp 0.25"), warn);
        assert_eq!(classify_telemetry_status("fail 0"), fail);
        assert_eq!(classify_telemetry_status("clamp 0"), warn);
        assert_eq!(classify_telemetry_status("energy: NaN."), fail);
        assert_eq!(classify_telemetry_status("Violations: 0."), pass);
        // Any all-zero number is zero; the plural verbs flag too; dots split flag words.
        for zero in ["0", "00", "0.0", "0.00"] {
            assert_eq!(
                classify_telemetry_status(&format!("Violations: {zero}")),
                pass
            );
            assert_eq!(
                classify_telemetry_status(&format!("Warnings: {zero} | ok")),
                pass
            );
        }
        assert_eq!(classify_telemetry_status("Violations: 0.01"), fail);
        assert_eq!(classify_telemetry_status("solver fails"), fail);
        assert_eq!(classify_telemetry_status("3 fails"), fail);
        assert_eq!(classify_telemetry_status("integrator warns"), warn);
        assert_eq!(classify_telemetry_status("error=NaN.0"), fail);
        assert_eq!(classify_telemetry_status("NaN.0%"), fail);
        assert_eq!(classify_telemetry_status("x.nan"), fail);
        assert_eq!(classify_telemetry_status("Finance 0.5 Nano"), pass);
    }

    #[test]
    fn stage_fit_sanitize_status_and_filenames() {
        assert_eq!(FramingMode::from_value("hud"), FramingMode::HudWatermark);
        assert_eq!(
            FramingMode::from_value("full"),
            FramingMode::FullFrameWatermarked
        );

        let r = fit_stage_rect_in(1920, 1080, 2560, 1332, 0);
        assert_eq!(r.h, 1332.0);
        assert_eq!(r.y, 0.0);
        assert!(r.x > 0.0);

        let r_zero = fit_stage_rect_in(0, 720, 2560, 1246, 86);
        assert_eq!(
            r_zero,
            DrawRect {
                x: 0.0,
                y: 86.0,
                w: 2560.0,
                h: 1246.0
            }
        );

        assert_eq!(
            sanitize_burn_text("  E = mc^2\n\t\u{202E}ok  ", 64),
            "E = mc^2 ok"
        );
        assert_eq!(sanitize_burn_text("abcdefgh", 4), "abcd");
        assert_eq!(sanitize_burn_text("abc", 0), "");

        assert_eq!(
            classify_telemetry_status("Invariant: OK"),
            ("\u{25CF} PASS", STATUS_PASS_HEX)
        );
        assert_eq!(
            classify_telemetry_status("WARN: clamped"),
            ("\u{25B2} WARN", STATUS_WARN_HEX)
        );
        assert_eq!(
            classify_telemetry_status("FAIL: NaN drift"),
            ("\u{25A0} FAIL", STATUS_FAIL_HEX)
        );
        assert_eq!(
            classify_telemetry_status("FALSIFIED: contract"),
            ("\u{25A0} FAIL", STATUS_FAIL_HEX)
        );

        let pass = ("\u{25CF} PASS", STATUS_PASS_HEX);
        let fail = ("\u{25A0} FAIL", STATUS_FAIL_HEX);
        let warn = ("\u{25B2} WARN", STATUS_WARN_HEX);
        // Whole tokens only: "nan" in Finance/Nano and "fail"/"warn" in other words never match.
        assert_eq!(classify_telemetry_status("Finance | Invariant: OK"), pass);
        assert_eq!(classify_telemetry_status("Nano | drift 0.1"), pass);
        assert_eq!(classify_telemetry_status("Failsafe | Warnings: 0"), pass);
        assert_eq!(
            classify_telemetry_status("Violations: 0 | Clamping ok"),
            pass
        );
        assert_eq!(classify_telemetry_status("energy: NaN"), fail);
        assert_eq!(classify_telemetry_status("energy:nan;drift 0"), fail);
        assert_eq!(classify_telemetry_status("check=fail"), fail);
        assert_eq!(classify_telemetry_status("step clamp"), warn);
        // A counter word is judged by its count: non-zero flags, zero is clean.
        assert_eq!(classify_telemetry_status("Violations: 3"), fail);
        assert_eq!(classify_telemetry_status("Failures: 1"), fail);
        assert_eq!(classify_telemetry_status("Warnings: 2"), warn);
        assert_eq!(classify_telemetry_status("Failures=10 | ok"), fail);
        assert_eq!(classify_telemetry_status("Violations: 0"), pass);
        assert_eq!(
            classify_telemetry_status("Failures: 00 | Warnings: 0"),
            pass
        );
        assert_eq!(
            classify_telemetry_status("Warnings: 0 | Violations: 2"),
            fail
        );
        assert_eq!(
            classify_telemetry_status("Violations: 0 | Warnings: 2"),
            warn
        );
        assert_eq!(telemetry_status(&["Violations: 3".to_string()]), fail);
        assert_eq!(telemetry_status(&["Violations: 0".to_string()]), pass);
        // The status is read from telemetry only, never from the page title.
        let ok = ["Invariant: OK".to_string()];
        assert_eq!(telemetry_status(&ok), pass);
        assert_eq!(telemetry_status(&[]), pass);
        assert_eq!(telemetry_status(&["energy: NaN".to_string()]), fail);

        let mono = |s: &str| (s.len() as f64) * 10.0;
        assert_eq!(clip_hud_text("Hello world", 200.0, mono), "Hello world");
        assert_eq!(clip_hud_text("Hello world", 80.0, mono), "Hello...");
        assert_eq!(clip_hud_text("Hello world", 90.0, mono), "Hello...");
        assert_eq!(clip_hud_text("Hello   world", 0.0, mono), "");
        assert_eq!(clip_hud_text("Hello", 20.0, mono), "");

        let line = format_hud_line("Sim", &["  x=1  a=2  ".into(), "   ".into(), "y=2".into()]);
        assert_eq!(line, "Sim  |  x=1 a=2  |  y=2");
        assert_eq!(format_hud_line("", &["a".into()]), "a");
        assert_eq!(
            export_filename_for("verlet-fur-2d/", "1440p60", "mp4"),
            "verlet-fur-2d-1440p60.mp4"
        );
        assert_eq!(
            export_filename_for("///", "1080p60", ".webm"),
            "interactive-paiml-1080p60.webm"
        );
    }
}
