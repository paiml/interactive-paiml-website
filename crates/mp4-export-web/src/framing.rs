//! 1920x1080 framing geometry, aspect-preserving letterbox/pillarbox placement,
//! HUD strip text clipping, and export filename sanitization.

/// Canonical 1080p export width in pixels.
pub const EXPORT_WIDTH: u32 = 1920;

/// Canonical 1080p export height in pixels.
pub const EXPORT_HEIGHT: u32 = 1080;

/// Height of the bottom HUD strip in `HudWatermark` mode (`y = 1000..1080`).
pub const HUD_STRIP_HEIGHT: u32 = 80;

/// Canvas viewport height in `HudWatermark` mode (`1920 x 1000`).
pub const HUD_STAGE_HEIGHT: u32 = EXPORT_HEIGHT - HUD_STRIP_HEIGHT;

/// Obsidian ground color (`--bg-ground` from `tokens.toml`).
pub const BG_GROUND_HEX: &str = "#0a0a0a";

/// Surface color for HUD strip (`--bg-surface` from `tokens.toml`).
pub const HUD_BG_HEX: &str = "#101010";

/// Subtle border color (`--border-subtle` from `tokens.toml`).
pub const BORDER_SUBTLE_HEX: &str = "#2e2b24";

/// Primary text color (`--text-primary` from `tokens.toml`).
pub const TEXT_PRIMARY_HEX: &str = "#ebe7dd";

/// Secondary text color (`--text-secondary` from `tokens.toml`).
pub const TEXT_SECONDARY_HEX: &str = "#c4bfb3";

/// Accent amber-gold color (`--accent` from `tokens.toml`).
pub const ACCENT_HEX: &str = "#ffb000";

/// Framing mode selected by the user in `.sim-export-bar`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FramingMode {
    /// `1920 x 1000` aspect-preserving stage + `80px` bottom HUD strip + lower-right watermark pill.
    HudWatermark,
    /// Full `1920 x 1080` aspect-preserving stage + lower-right watermark pill.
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

    /// Return the target stage box `(width, height)` for the source canvas.
    #[must_use]
    pub const fn stage_bounds(self) -> (u32, u32) {
        match self {
            Self::HudWatermark => (EXPORT_WIDTH, HUD_STAGE_HEIGHT),
            Self::FullFrameWatermarked => (EXPORT_WIDTH, EXPORT_HEIGHT),
        }
    }
}

/// Destination rectangle on the 1920x1080 offscreen canvas.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawRect {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
}

/// Compute aspect-preserving letterbox/pillarbox destination rect for `src_w x src_h`
/// inside the stage bounds of `mode`.
#[must_use]
pub fn fit_stage_rect(src_w: u32, src_h: u32, mode: FramingMode) -> DrawRect {
    let (dst_w, dst_h) = mode.stage_bounds();
    let dst_wf = f64::from(dst_w);
    let dst_hf = f64::from(dst_h);
    if src_w == 0 || src_h == 0 {
        return DrawRect {
            x: 0.0,
            y: 0.0,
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
    let y = ((dst_hf - h) * 0.5).floor();
    DrawRect { x, y, w, h }
}

fn collapse_ascii_ws(text: &str) -> String {
    let mut cleaned = String::with_capacity(text.len());
    for word in text
        .split(|c: char| c.is_ascii_whitespace())
        .filter(|s| !s.is_empty())
    {
        if !cleaned.is_empty() {
            cleaned.push(' ');
        }
        cleaned.push_str(word);
    }
    cleaned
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
///
/// Used with `CanvasRenderingContext2d::measure_text` so the bottom HUD strip never
/// collides with the lower-right watermark pill (`max_width = 1920 - pill_w - 56`).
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
        let mut first = true;
        for word in item
            .split(|c: char| c.is_ascii_whitespace())
            .filter(|s| !s.is_empty())
        {
            if first {
                if !out.is_empty() {
                    out.push_str("  |  ");
                }
                first = false;
            } else {
                out.push(' ');
            }
            out.push_str(word);
        }
    }
    out
}

/// Sanitize a page slug into a safe download filename (`<slug>-1080p.<ext>`).
#[must_use]
pub fn export_filename(slug: &str, ext: &str) -> String {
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
    let safe_ext = ext.trim_start_matches('.');
    let mut out = String::with_capacity(clean.len() + 7 + safe_ext.len());
    out.push_str(&clean);
    out.push_str("-1080p.");
    out.push_str(safe_ext);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framing_modes_and_aspect_preserving_fit() {
        assert_eq!(FramingMode::from_value("hud"), FramingMode::HudWatermark);
        assert_eq!(FramingMode::from_value(""), FramingMode::HudWatermark);
        assert_eq!(
            FramingMode::from_value("full"),
            FramingMode::FullFrameWatermarked
        );
        assert_eq!(
            FramingMode::from_value("full-frame"),
            FramingMode::FullFrameWatermarked
        );

        // 16:9 inside FullFrame (1920x1080) -> exact full frame
        let r_full = fit_stage_rect(1280, 720, FramingMode::FullFrameWatermarked);
        assert_eq!(
            r_full,
            DrawRect {
                x: 0.0,
                y: 0.0,
                w: 1920.0,
                h: 1080.0
            }
        );

        // 16:9 inside HudWatermark (1920x1000) -> pillarboxed cleanly
        let r_hud = fit_stage_rect(1920, 1080, FramingMode::HudWatermark);
        assert_eq!(r_hud.h, 1000.0);
        assert_eq!(r_hud.w, 1778.0);
        assert_eq!(r_hud.x, 71.0);
        assert_eq!(r_hud.y, 0.0);

        // 21:9 wide inside 1920x1080 -> letterboxed vertically
        let r_wide = fit_stage_rect(2100, 900, FramingMode::FullFrameWatermarked);
        assert_eq!(r_wide.w, 1920.0);
        assert!(r_wide.y > 0.0);

        // Zero source dimensions fall back cleanly to full stage bounds
        let r_zero = fit_stage_rect(0, 720, FramingMode::HudWatermark);
        assert_eq!(r_zero.w, 1920.0);
        assert_eq!(r_zero.h, 1000.0);
    }

    #[test]
    fn hud_clipping_and_formatting() {
        let mono = |s: &str| (s.len() as f64) * 10.0;
        assert_eq!(clip_hud_text("Hello world", 200.0, mono), "Hello world");
        assert_eq!(clip_hud_text("Hello world", 80.0, mono), "Hello...");
        assert_eq!(clip_hud_text("Hello world", 90.0, mono), "Hello...");
        assert_eq!(clip_hud_text("Hello   world", 0.0, mono), "");
        assert_eq!(clip_hud_text("Hello", 20.0, mono), "");
        assert_eq!(clip_hud_text("   ", 200.0, mono), "");

        let line = format_hud_line(
            "AlphaTensor 4x4",
            &["  rank=47  ".into(), "   ".into(), "OK: residual=0".into()],
        );
        assert_eq!(line, "AlphaTensor 4x4  |  rank=47  |  OK: residual=0");
        assert_eq!(format_hud_line("", &["item".into()]), "item");
        assert_eq!(format_hud_line("", &[]), "");
    }

    #[test]
    fn filename_sanitization() {
        assert_eq!(
            export_filename("alphatensor-4x4", "mp4"),
            "alphatensor-4x4-1080p.mp4"
        );
        assert_eq!(
            export_filename("Earth/Sun Kepler!! ", ".webm"),
            "earth-sun-kepler-1080p.webm"
        );
        assert_eq!(export_filename("///", "mp4"), "interactive-paiml-1080p.mp4");
    }
}
