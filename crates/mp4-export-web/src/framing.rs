//! Multi-resolution non-occluding perimeter-band framing and burn-in presets.
//!
//! Implements NASA-ERS-EXPORT-001 geometry (1080p/1440p/4K), 5-bit burn-in toggles,
//! HUD strip text clipping, ASCII sanitization, and export filename formatting.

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

/// Map a NASA-ERS-EXPORT-001 preset value (`clean`, `learner`, `nasa`, `marketing`) to its
/// 5-bit burn-in mask, or `None` for `custom`.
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

/// True if any alphanumeric token of `line` equals one of `words` (ASCII case-insensitive), so
/// "Finance" or "Nano" never match "nan".
fn has_token(line: &str, words: &[&str]) -> bool {
    line.split(|c: char| !c.is_ascii_alphanumeric())
        .any(|t| words.iter().any(|w| t.eq_ignore_ascii_case(w)))
}

/// Classify live HUD telemetry text into NASA-ERS-EXPORT-001 triple-encoded `(label, hex_color)`.
#[must_use]
pub fn classify_telemetry_status(line: &str) -> (&'static str, &'static str) {
    if has_token(line, &["fail", "failed", "falsified", "nan", "violation"]) {
        ("\u{25A0} FAIL", STATUS_FAIL_HEX)
    } else if has_token(line, &["warn", "warning", "clamp", "clamped"]) {
        ("\u{25B2} WARN", STATUS_WARN_HEX)
    } else {
        ("\u{25CF} PASS", STATUS_PASS_HEX)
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

/// Clip `text` so `measure(candidate) <= max_width`, appending `"..."` when truncated.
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
