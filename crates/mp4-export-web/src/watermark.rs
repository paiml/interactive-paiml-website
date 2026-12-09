//! Mandatory lower-right PAIML watermark pill specification (1080p / 1440p / 4K).
//!
//! Renders the canonical brain emblem path (`path#_513713104` from `site/assets/img/paiml-logo.svg`)
//! together with the canonical deep-link page URL (e.g. `interactive.paiml.com/simulations/verlet-fur-2d/`)
//! or root brand wordmark (`interactive.paiml.com` in `Clean` preset) inside an obsidian pill
//! anchored inside the bottom perimeter band.

use crate::framing::sanitize_burn_text;

/// Canonical brain emblem SVG path `path#_513713104` from `site/assets/img/paiml-logo.svg`.
///
/// Every relative offset is rounded to 4 decimals (under 0.004 px per number at the 4K emblem size)
/// to fit the WASM size budget. Zero async image load or canvas taint risk.
pub const BRAIN_EMBLEM_PATH: &str = "M1.54346 1.70425c-.0415,-.0234 -.0478,-.0536 -.0207,-.0904 -.0279,-.0625 -.0004,-.0961 .0521,-.1167 .0023,-.0512 .0494,-.0806 .0973,-.0703 .0156,-.0449 .0727,-.0706 .1249,-.0395 .0218,-.0377 .1174,-.0406 .135,.0094 .0556,-.0088 .0965,.0257 .1029,.0847 .0664,.0122 .0822,.0554 .0615,.1211 .0307,.0417 .0277,.1146 -.0584,.1306 -.0405,.0094 -.0755,.1207 -.123,.1594 -.0292,.0225 -.0489,.0124 -.0352,-.0163 .0247,-.0603 .0063,-.1108 -.0427,-.1544 -.0351,.0291 -.072,.0278 -.1105,0 -.0323,.0279 -.0635,.0265 -.0942,.0075 -.0403,.0176 -.0706,.0108 -.0891,-.0251zm.1407 -.2497l.0002 .0006c.0152,.0058 .0279,.0147 .0366,.0295 .0098,.0159 .0278,-.0014 .0109,-.0244 -.0107,-.0144 -.023,-.0233 -.0363,-.0289 .0148,-.0268 .0396,-.0448 .0851,-.0228 .0122,.0059 .0203,.0161 .0234,.0248 .0081,.0192 .0082,.0383 -.0052,.0492 -.031,.0279 -.0511,.0615 -.0329,.0903 .0118,.0186 .0296,.0452 .0536,.0623 .0106,.0078 .0154,.0205 .0133,.0345 -.0019,.012 -.0116,.0225 -.0207,.0322 -.0168,.0099 -.0355,.0128 -.0537,.0072 -.0147,-.0124 -.031,-.0211 -.0443,-.0152 -.0207,.0139 -.0433,.0174 -.0637,.0108l-.0146 -.0011 0 -.1235 0 -.0006c0,-.0055 .0011,-.0107 .0032,-.0155 .0021,-.0048 .005,-.0091 .0086,-.0128 .0037,-.0037 .008,-.0065 .0129,-.0086 .0049,-.0021 .0102,-.0032 .0156,-.0032 .0055,0 .0107,.001 .0156,.0032 .0049,.0021 .0092,.005 .0129,.0086 .0037,.0037 .0065,.0079 .0086,.0128 .0021,.0048 .0032,.01 .0032,.0155 0,.0057 -.0011,.011 -.0032,.0159 -.0021,.0049 -.005,.0092 -.0086,.0129 -.0037,.0037 -.008,.0065 -.0129,.0086 -.0049,.0021 -.0102,.0039 -.0156,.0032 -.0298,-.0043 -.0329,.0211 -.0167,.0261 .0051,.0013 .0107,.0019 .0167,.0019 .0093,0 .0182,-.0018 .0266,-.0053 .0084,-.0036 .0157,-.0085 .0219,-.0147 .0062,-.0062 .0112,-.0135 .0148,-.0218 .0037,-.0083 .0055,-.0172 .0055,-.0267 0,-.0093 -.0018,-.0182 -.0055,-.0265 -.0037,-.0083 -.0086,-.0156 -.0148,-.0218 -.0062,-.0062 -.0135,-.0112 -.0219,-.0148 -.0084,-.0037 -.0173,-.0055 -.0266,-.0055 -.0095,0 -.0184,.0018 -.0267,.0055 -.0083,.0037 -.0155,.0086 -.0217,.0148 -.0061,.0062 -.011,.0135 -.0145,.0218 -.0036,.0083 -.0054,.0171 -.0054,.0265l0 .0006 0 .1282c-.0166,.0047 -.0263,.0007 -.0375,-.0211 -.0352,-.0198 -.0415,-.0453 -.0204,-.0761 -.0279,-.0418 -.0134,-.0766 .0476,-.0977 .002,-.0445 .0397,-.0722 .0867,-.0589zm.17 .2499c.0094,-.0149 .0157,-.0262 .0074,-.055 -.0075,-.0274 -.059,-.0601 -.0664,-.0846 -.011,-.0307 .0148,-.0415 .0412,-.0769 .0093,-.0178 .0024,-.0531 -.0082,-.0716 -.0054,-.0094 -.0088,-.0129 -.0119,-.015 .0262,-.0151 .0707,-.0161 .0912,.0033 -.0224,.0107 -.0342,.0255 -.04,.0426 -.0073,.032 -.0065,.0623 .0264,.0872 .0382,.0268 .0715,.031 .0879,.0621 .0091,.0177 .0121,.0335 .0151,.049 .0036,.018 .0251,.0096 .0239,-.0113 -.0025,-.0181 -.0076,-.038 -.0213,-.059 -.0182,-.0219 -.0519,-.0417 -.0822,-.0531 -.0219,-.0137 -.032,-.0247 -.027,-.0586 .0067,-.0328 .0268,-.0431 .0535,-.0425 .045,.0031 .0625,.0362 .0658,.0797 .041,.0064 .0759,.0196 .0644,.0781l-.0157 -.0154c-.01,-.0079 -.0251,.005 -.0151,.0188l.0238 .0232c.0275,.0374 .0443,.0905 -.0448,.1111 -.0042,.0008 -.0083,.0027 -.0123,.0054 -.0985,-.0475 -.0677,-.1461 -.1482,-.1747 -.0269,-.0094 -.0382,.0129 -.0201,.0176 .0711,.017 .0545,.1322 .1459,.1721 -.0275,.0375 -.0463,.1096 -.0788,.1363 -.0244,.0166 .0025,-.0175 .0035,-.0386 .0037,-.0558 -.0171,-.093 -.058,-.1304z";

/// Canonical root brand wordmark displayed under `Clean` preset or when no page URL is set.
pub const WATERMARK_WORDMARK: &str = "interactive.paiml.com";

/// Semi-opaque obsidian pill background (`rgba(10,10,10,0.82)`).
pub const PILL_BG_CSS: &str = "rgba(10,10,10,0.82)";

/// Linear gradient start color from `paiml-logo.svg` (`#id0`).
pub const EMBLEM_GRAD_START: &str = "#1B77BA";

/// Linear gradient end color from `paiml-logo.svg` (`#id0`).
pub const EMBLEM_GRAD_END: &str = "#0BB3A2";

/// Gradient coordinates in path space from `paiml-logo.svg` (`#id0`).
pub const EMBLEM_GRAD_X1: f64 = 1.49488;
pub const EMBLEM_GRAD_Y1: f64 = 1.63087;
pub const EMBLEM_GRAD_X2: f64 = 2.12717;
pub const EMBLEM_GRAD_Y2: f64 = 1.63087;

/// Source bounding box of `path#_513713104` in path space.
pub const EMBLEM_MIN_X: f64 = 1.49488;
pub const EMBLEM_MIN_Y: f64 = 1.355;
pub const EMBLEM_SPAN: f64 = 0.63229;

/// Base 1080p icon size (`24px @ 1080p`, `32px @ 1440p`, `48px @ 4K`).
pub const EMBLEM_SIZE_PX: f64 = 24.0;

/// Base 1080p watermark pill anchoring margins and dimensions.
pub const PILL_MARGIN_RIGHT: f64 = 28.0;
pub const PILL_MARGIN_BOTTOM: f64 = 20.0;
pub const PILL_PAD_X: f64 = 14.0;
pub const PILL_GAP_X: f64 = 10.0;
pub const PILL_HEIGHT: f64 = 40.0;
pub const PILL_RADIUS: f64 = 10.0;

/// Computed layout for the lower-right watermark pill at any 16:9 tier.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WatermarkLayout {
    pub pill_x: f64,
    pub pill_y: f64,
    pub pill_w: f64,
    pub pill_h: f64,
    pub pill_radius: f64,
    pub icon_x: f64,
    pub icon_y: f64,
    pub icon_scale: f64,
    pub text_x: f64,
    pub text_y: f64,
    pub max_text_w: f64,
}

/// Longest deep-link URL label in bytes; longer URLs end in `...`.
const LABEL_MAX: usize = 96;

/// Resolve the display label for the watermark pill: prerendered deep-link URL when `show_deep_url`
/// is true and `data_url` is non-empty, otherwise bare `interactive.paiml.com`.
#[must_use]
pub fn resolve_watermark_label(data_url: Option<&str>, show_deep_url: bool) -> String {
    if show_deep_url {
        if let Some(raw) = data_url {
            // Read two bytes past the limit so an over-long URL is detected, never cut silently.
            let mut clean = sanitize_burn_text(raw, LABEL_MAX + 2);
            if clean.len() > LABEL_MAX {
                clean.truncate(LABEL_MAX - 3);
                while clean.ends_with(' ') {
                    clean.pop();
                }
                clean.push_str("...");
            }
            if !clean.is_empty() {
                return clean;
            }
        }
    }
    WATERMARK_WORDMARK.to_string()
}

/// Compute scaled watermark pill geometry for `canvas_w x canvas_h` and measured label width
/// (clamped to `<= 42%` of `canvas_w` so long URLs never crush bottom HUD telemetry).
#[must_use]
pub fn watermark_layout_scaled(canvas_w: u32, canvas_h: u32, wordmark_w: f64) -> WatermarkLayout {
    let s = f64::from(canvas_h) / 1080.0;
    let margin_r = (PILL_MARGIN_RIGHT * s).round();
    let margin_b = (PILL_MARGIN_BOTTOM * s).round();
    let pad_x = (PILL_PAD_X * s).round();
    let gap_x = (PILL_GAP_X * s).round();
    let icon_sz = (EMBLEM_SIZE_PX * s).round();
    let pill_h = (PILL_HEIGHT * s).round();
    let pill_radius = (PILL_RADIUS * s).round();
    let max_pill_w = (f64::from(canvas_w) * 0.42).floor();
    let chrome_w = pad_x * 2.0 + icon_sz + gap_x;
    let max_text_w = (max_pill_w - chrome_w).max(120.0 * s);
    // Avoid `f64::clamp`, whose panic formatting pulls ~45 KB of Dragonbox/Grisu3 into wasm32.
    let text_w = wordmark_w.max(120.0 * s).min(max_text_w);
    let pill_w = (chrome_w + text_w).ceil();
    let pill_x = f64::from(canvas_w) - margin_r - pill_w;
    let pill_y = f64::from(canvas_h) - margin_b - pill_h;
    let icon_x = pill_x + pad_x;
    let icon_y = pill_y + (pill_h - icon_sz) * 0.5;
    let icon_scale = icon_sz / EMBLEM_SPAN;
    let text_x = icon_x + icon_sz + gap_x;
    let text_y = pill_y + pill_h * 0.5 + s;
    WatermarkLayout {
        pill_x,
        pill_y,
        pill_w,
        pill_h,
        pill_radius,
        icon_x,
        icon_y,
        icon_scale,
        text_x,
        text_y,
        max_text_w,
    }
}

/// Maximum horizontal width available for left-side bottom HUD telemetry without colliding with
/// right-side pills (`canvas_w - pills_total_w - 56*s`).
#[must_use]
pub fn hud_max_text_width_scaled(canvas_w: u32, canvas_h: u32, pills_total_w: f64) -> f64 {
    let s = f64::from(canvas_h) / 1080.0;
    (f64::from(canvas_w) - pills_total_w - (56.0 * s).round()).max(0.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scaled_watermark_geometry_and_deep_link_url() {
        assert!(BRAIN_EMBLEM_PATH.starts_with("M1.54346 1.70425"));
        assert!(BRAIN_EMBLEM_PATH.ends_with('z'));

        assert_eq!(
            resolve_watermark_label(
                Some("interactive.paiml.com/simulations/verlet-fur-2d/"),
                true
            ),
            "interactive.paiml.com/simulations/verlet-fur-2d/"
        );
        assert_eq!(
            resolve_watermark_label(
                Some("interactive.paiml.com/simulations/verlet-fur-2d/"),
                false
            ),
            WATERMARK_WORDMARK
        );
        assert_eq!(
            resolve_watermark_label(Some("   "), true),
            WATERMARK_WORDMARK
        );
        assert_eq!(resolve_watermark_label(None, true), WATERMARK_WORDMARK);

        let l1080 = watermark_layout_scaled(1920, 1080, 198.0);
        assert_eq!(l1080.pill_h, 40.0);
        assert_eq!(l1080.pill_y, 1020.0);
        assert_eq!(l1080.pill_x + l1080.pill_w, 1920.0 - 28.0);

        let l1440 = watermark_layout_scaled(2560, 1440, 540.0);
        assert_eq!(l1440.pill_h, 53.0);
        assert!(l1440.pill_w <= 2560.0 * 0.42 + 2.0);
        let max_hud = hud_max_text_width_scaled(2560, 1440, l1440.pill_w);
        assert!(max_hud > 1000.0);
    }

    /// `(canvas_w, canvas_h, pill chrome width, expected cap on pill width)` per tier, each
    /// computed by hand: cap = `floor(0.42 * w)`, chrome = `2 * pad + icon + gap`.
    const CAP_CASES: [(u32, u32, f64, f64); 3] = [
        (1920, 1080, 62.0, 806.0),
        (2560, 1440, 83.0, 1075.0),
        (3840, 2160, 124.0, 1612.0),
    ];

    #[test]
    fn long_label_clamps_the_pill_to_exactly_42_percent_of_the_canvas() {
        for (w, h, chrome, cap) in CAP_CASES {
            let max_text = cap - chrome;
            let clamped = watermark_layout_scaled(w, h, 1.0e6);
            assert_eq!(clamped.max_text_w, max_text, "{w}x{h}");
            assert_eq!(
                clamped.pill_w, cap,
                "{w}x{h}: pill width is the cap, no slack"
            );
            // A label of exactly the cap fits unclamped; one pixel wider is clamped to the same pill.
            assert_eq!(watermark_layout_scaled(w, h, max_text).pill_w, cap);
            assert_eq!(watermark_layout_scaled(w, h, max_text + 1.0).pill_w, cap);
            assert_eq!(
                watermark_layout_scaled(w, h, max_text - 1.0).pill_w,
                cap - 1.0
            );
        }
    }

    #[test]
    fn url_longer_than_the_sanitize_limit_ends_in_an_ellipsis() {
        let exact = "a".repeat(96);
        assert_eq!(resolve_watermark_label(Some(&exact), true), exact);

        let long = "interactive.paiml.com/simulations/".to_string() + &"x".repeat(100);
        let label = resolve_watermark_label(Some(&long), true);
        assert_eq!(label.len(), 96);
        assert!(label.ends_with("..."));
        assert!(label.starts_with("interactive.paiml.com/simulations/x"));

        // One byte over the limit, and an over-limit tail hidden behind collapsed whitespace.
        let one_over = "b".repeat(97);
        assert_eq!(
            resolve_watermark_label(Some(&one_over), true),
            "b".repeat(93) + "..."
        );
        let spaced = "c".repeat(96) + "   tail";
        assert!(resolve_watermark_label(Some(&spaced), true).ends_with("..."));
        // A space at the cut is dropped, so the ellipsis never follows a blank.
        let at_cut = "d".repeat(92) + " " + &"e".repeat(20);
        assert_eq!(
            resolve_watermark_label(Some(&at_cut), true),
            "d".repeat(92) + "..."
        );
    }
}
