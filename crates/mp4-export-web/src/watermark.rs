//! Mandatory lower-right PAIML watermark pill specification (1080p / 1440p / 4K).
//!
//! Renders the canonical brain emblem path (`path#_513713104` from `site/assets/img/paiml-logo.svg`)
//! together with the canonical deep-link page URL (e.g. `interactive.paiml.com/simulations/verlet-fur-2d/`)
//! or root brand wordmark (`interactive.paiml.com` in `Clean` preset) inside an obsidian pill
//! anchored inside the bottom perimeter band.

use crate::framing::sanitize_burn_text;

/// Canonical brain emblem SVG path `path#_513713104` extracted verbatim from
/// `site/assets/img/paiml-logo.svg` (zero async image load or canvas taint risk).
pub const BRAIN_EMBLEM_PATH: &str = "M1.54346 1.70425c-0.0415157,-0.023374 -0.0478228,-0.0536181 -0.0207165,-0.0903898 -0.0278622,-0.0624685 -0.000405512,-0.0961299 0.0520984,-0.116748 0.0022874,-0.0512323 0.0493937,-0.0805787 0.0972913,-0.0702992 0.0155866,-0.0449331 0.0727087,-0.070563 0.124909,-0.0395433 0.0217559,-0.037689 0.117378,-0.040563 0.134953,0.00941732 0.0556063,-0.00875197 0.0965197,0.025689 0.102937,0.0847362 0.0663583,0.0121654 0.0821969,0.0554173 0.0615118,0.121142 0.0307323,0.0416929 0.0276811,0.114594 -0.0583701,0.130555 -0.0405276,0.00938189 -0.0755433,0.120654 -0.123024,0.159433 -0.0291969,0.0224803 -0.0488543,0.0124213 -0.0351535,-0.0163189 0.0247047,-0.0603189 0.00626772,-0.110831 -0.0426811,-0.154413 -0.0351142,0.0291063 -0.0720118,0.0278071 -0.110472,0 -0.0322913,0.0278661 -0.0635394,0.0265433 -0.0941535,0.00753543 -0.0402638,0.0176181 -0.070622,0.0108346 -0.0891299,-0.0251063zm0.140665 -0.24965l0.000188976 0.000622047c0.015185,0.00584252 0.0278898,0.0146811 0.0365984,0.0295039 0.00979921,0.0159252 0.0277598,-0.00138976 0.0109331,-0.0243543 -0.0107244,-0.0144488 -0.0229803,-0.0232638 -0.0363268,-0.0289331 0.0148228,-0.0268346 0.0395787,-0.0448268 0.0851024,-0.0227913 0.0121614,0.00588189 0.0202677,0.0160866 0.0233504,0.0247677 0.0080748,0.0192087 0.00822835,0.0383346 -0.00524803,0.0492047 -0.0309685,0.0278543 -0.0511417,0.0614567 -0.0328937,0.0902953 0.0117756,0.0186142 0.0295551,0.0451575 0.0536496,0.0623465 0.0106142,0.00779528 0.0154016,0.0204724 0.0133465,0.0345118 -0.0019252,0.0120276 -0.0116102,0.0225315 -0.0206929,0.0322402 -0.0167835,0.00990157 -0.0354882,0.0127638 -0.053685,0.00721654 -0.0146969,-0.0124409 -0.0310276,-0.0210827 -0.0442953,-0.0151614 -0.0206969,0.0139488 -0.0433386,0.0173701 -0.0637441,0.0107913l-0.0145984 -0.00111417 0 -0.123531 0 -0.000551181c0,-0.00548819 0.00105512,-0.0106575 0.00315748,-0.0155 0.00210236,-0.00484646 0.00498425,-0.00910236 0.00864173,-0.0127559 0.00365748,-0.00366142 0.00795669,-0.00653937 0.0128937,-0.00864567 0.00493701,-0.0021063 0.0101535,-0.00315354 0.0156378,-0.00315354 0.00548819,0 0.0107008,0.00104724 0.0156378,0.00315354 0.00494094,0.0021063 0.00924016,0.00498425 0.0128937,0.00864567 0.00365748,0.00365354 0.00653937,0.00790945 0.00864173,0.0127559 0.0021063,0.00484252 0.00315748,0.0100118 0.00315748,0.0155 0,0.00566929 -0.00105118,0.0109724 -0.00315748,0.0159134 -0.00210236,0.00493701 -0.00498425,0.00923228 -0.00864173,0.0128937 -0.00365354,0.00365748 -0.00795276,0.00653937 -0.0128937,0.00864173 -0.00493701,0.00210236 -0.0102047,0.00393701 -0.0156378,0.00315354 -0.0298307,-0.00428346 -0.0328622,0.0210709 -0.0167362,0.026063 0.00512205,0.00127953 0.0107008,0.00192126 0.0167362,0.00192126 0.00933071,0 0.0181969,-0.00177953 0.0266142,-0.00534646 0.00841339,-0.00357087 0.0157283,-0.00846063 0.0219488,-0.0146811 0.00621654,-0.00621654 0.0111535,-0.0134882 0.014815,-0.021811 0.00365748,-0.00832283 0.00548819,-0.0172402 0.00548819,-0.026748 0,-0.00932677 -0.00183071,-0.0181535 -0.00548819,-0.0264764 -0.00366142,-0.0083189 -0.00859843,-0.0155906 -0.014815,-0.021811 -0.00622047,-0.00621654 -0.0135354,-0.0111575 -0.0219488,-0.014815 -0.00841732,-0.00365748 -0.0172835,-0.00548819 -0.0266142,-0.00548819 -0.00951181,0 -0.0184291,0.00183071 -0.026748,0.00548819 -0.00832283,0.00365748 -0.0155472,0.00859843 -0.0216772,0.014815 -0.00612598,0.00622047 -0.0109724,0.0134921 -0.0145394,0.021811 -0.00356693,0.00832283 -0.00535039,0.0171496 -0.00535039,0.0264764l0 0.000551181 0 0.128189c-0.0165748,0.00469685 -0.0262992,0.000688976 -0.0375079,-0.0210787 -0.0352008,-0.019815 -0.0415394,-0.0452677 -0.0204409,-0.0760669 -0.0278937,-0.0417992 -0.013374,-0.0765669 0.047563,-0.0977205 0.00198819,-0.0445472 0.0396969,-0.0722165 0.086685,-0.058937zm0.169992 0.249886c0.0093622,-0.0148622 0.0156693,-0.0262165 0.0073937,-0.0550039 -0.0075315,-0.0273819 -0.0589803,-0.0600945 -0.0663583,-0.0846142 -0.0110276,-0.0306969 0.0147953,-0.0414646 0.0411575,-0.0768543 0.00932283,-0.0178307 0.00244094,-0.0530551 -0.00816535,-0.0715591 -0.00537402,-0.00938189 -0.00884646,-0.0129055 -0.0118661,-0.0150276 0.0262047,-0.0150748 0.0707244,-0.0161142 0.0912441,0.00334646 -0.0223819,0.0107165 -0.0342008,0.0254961 -0.0399882,0.0425945 -0.00734252,0.0320197 -0.00646457,0.0623465 0.0263622,0.087248 0.0382205,0.0267677 0.0714764,0.0309646 0.087878,0.0621417 0.00911417,0.0176969 0.0121102,0.0335079 0.015063,0.0489606 0.00355512,0.0180472 0.0251142,0.00959055 0.0238543,-0.0112992 -0.00247244,-0.0181457 -0.0076063,-0.0379528 -0.0213425,-0.0590039 -0.0181929,-0.021874 -0.0519331,-0.0417126 -0.0822165,-0.0531102 -0.0218858,-0.0137165 -0.0319961,-0.0247441 -0.027,-0.0586181 0.0066811,-0.0327795 0.0268346,-0.0430984 0.0535472,-0.0424921 0.0449567,0.00314961 0.0624567,0.0361732 0.0658071,0.0797126 0.0410394,0.00640551 0.0758701,0.0196496 0.0643701,0.0781181l-0.015685 -0.0154252c-0.0100433,-0.00785039 -0.0251063,0.00501969 -0.015063,0.0188307l0.0237559 0.0231693c0.0275472,0.0373819 0.0442717,0.0905039 -0.044815,0.111098 -0.00421654,0.00076378 -0.00829134,0.00265354 -0.012252,0.00544094 -0.0985433,-0.0474606 -0.0677362,-0.146067 -0.148228,-0.174654 -0.0268858,-0.00936614 -0.0381811,0.012874 -0.0200827,0.0175787 0.0711378,0.0169646 0.0545039,0.132224 0.145941,0.172106 -0.0274606,0.0375118 -0.0463386,0.109583 -0.078815,0.136268 -0.0244252,0.0165551 0.00250394,-0.0174961 0.00347638,-0.0385866 0.00368898,-0.0557717 -0.0170551,-0.0930079 -0.0579724,-0.130366z";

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
