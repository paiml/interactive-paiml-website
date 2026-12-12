//! Sovereign Stack color tokens (12 discrete stops) and precomputed 64-entry OKLCh LUT.

include!(concat!(env!("OUT_DIR"), "/oklch_lut.rs"));

/// Compact RGBA color used across `PlotIr`, Canvas2D, and SVG emitters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    /// Construct an opaque RGB color.
    pub const fn rgb(r: u8, g: u8, b: u8) -> Self {
        Self { r, g, b, a: 255 }
    }

    /// Construct an RGBA color.
    pub const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Self {
        Self { r, g, b, a }
    }

    /// Format as `#rrggbb` (or `rgba(r,g,b,a)` when translucent) without `core::fmt::float` or `LowerHex`.
    pub fn to_css(self) -> String {
        const HEX: &[u8; 16] = b"0123456789abcdef";
        if self.a == 255 {
            let mut s = String::with_capacity(7);
            s.push('#');
            for b in [self.r, self.g, self.b] {
                s.push(HEX[(b >> 4) as usize] as char);
                s.push(HEX[(b & 0xf) as usize] as char);
            }
            s
        } else {
            let pct = ((self.a as u32) * 100 + 127) / 255;
            let mut s = String::with_capacity(22);
            s.push_str("rgba(");
            for (i, b) in [self.r, self.g, self.b].iter().enumerate() {
                if i > 0 {
                    s.push(',');
                }
                push_u8(&mut s, *b);
            }
            s.push(',');
            s.push((b'0' + (pct / 100) as u8) as char);
            s.push('.');
            let rem = pct % 100;
            s.push((b'0' + (rem / 10) as u8) as char);
            s.push((b'0' + (rem % 10) as u8) as char);
            s.push(')');
            s
        }
    }
}

fn push_u8(out: &mut String, n: u8) {
    if n >= 100 {
        out.push((b'0' + n / 100) as char);
    }
    if n >= 10 {
        out.push((b'0' + (n / 10) % 10) as char);
    }
    out.push((b'0' + n % 10) as char);
}

/// Core Sovereign Stack UI surface & typography colors from `tokens.toml`.
pub const BG_GROUND: Color = Color::rgb(0x0a, 0x0a, 0x0a);
pub const BG_SURFACE: Color = Color::rgb(0x10, 0x10, 0x10);
pub const BG_ELEV: Color = Color::rgb(0x16, 0x16, 0x16);
pub const BORDER_SUBTLE: Color = Color::rgb(0x2e, 0x2b, 0x24);
pub const TEXT_PRIMARY: Color = Color::rgb(0xeb, 0xe7, 0xdd);
pub const TEXT_SECONDARY: Color = Color::rgb(0xc4, 0xbf, 0xb3);
pub const TEXT_MUTED: Color = Color::rgb(0x9a, 0x95, 0x8a);
pub const ACCENT: Color = Color::rgb(0xff, 0xb0, 0x00);
pub const GREEN: Color = Color::rgb(0x6b, 0xd9, 0x68);
pub const BLUE: Color = Color::rgb(0x7c, 0xc4, 0xff);
pub const CORAL: Color = Color::rgb(0xff, 0x5d, 0x3b);

/// 12-slot discrete categorical palette strictly restricted to `tokens.toml` stops
/// (8 distinct token hexes cycling cleanly for indices >= 8).
pub const DISCRETE_12: [Color; 12] = [
    ACCENT,
    BLUE,
    GREEN,
    CORAL,
    TEXT_PRIMARY,
    TEXT_SECONDARY,
    TEXT_MUTED,
    BORDER_SUBTLE,
    ACCENT,
    BLUE,
    GREEN,
    CORAL,
];

/// Return a discrete palette color wrapping modulo 12.
pub fn discrete_color(index: usize) -> Color {
    DISCRETE_12[index % DISCRETE_12.len()]
}

/// Sample the precomputed 64-entry OKLCh perceptual ramp for `t` in `[0.0, 1.0]`.
pub fn oklch_sample(t: f64) -> Color {
    let clamped = if t.is_finite() {
        crate::stats::clamp_f64(t, 0.0, 1.0)
    } else {
        0.0
    };
    let idx = ((clamped * 63.0).round() as usize).min(63);
    let [r, g, b] = OKLCH_LUT[idx];
    Color::rgb(r, g, b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn css_formatting_and_palettes_work() {
        assert_eq!(ACCENT.to_css(), "#ffb000");
        assert_eq!(BG_GROUND.to_css(), "#0a0a0a");
        assert_eq!(Color::rgba(10, 20, 30, 128).to_css(), "rgba(10,20,30,0.50)");
        assert_eq!(
            Color::rgba(255, 100, 5, 128).to_css(),
            "rgba(255,100,5,0.50)"
        );
        assert_eq!(discrete_color(0), ACCENT);
        assert_eq!(discrete_color(12), ACCENT);
        assert_eq!(discrete_color(1), BLUE);
        let lo = oklch_sample(0.0);
        let mid = oklch_sample(0.5);
        let hi = oklch_sample(1.0);
        assert_ne!(lo, hi);
        assert_ne!(lo, mid);
        assert_eq!(oklch_sample(f64::NAN), lo);
        assert_eq!(oklch_sample(-5.0), lo);
        assert_eq!(oklch_sample(5.0), hi);

        let allowlist = [
            BG_GROUND,
            BG_SURFACE,
            BG_ELEV,
            BORDER_SUBTLE,
            TEXT_PRIMARY,
            TEXT_SECONDARY,
            TEXT_MUTED,
            ACCENT,
            GREEN,
            BLUE,
            CORAL,
        ];
        for c in DISCRETE_12 {
            assert!(allowlist.contains(&c), "off-token DISCRETE_12 color {c:?}");
        }
        for [r, g, b] in OKLCH_LUT {
            let c = Color::rgb(r, g, b);
            assert!(allowlist.contains(&c), "off-token OKLCH_LUT color {c:?}");
        }
    }

    #[test]
    fn to_css_translucent_alpha_edges() {
        // pct = (a * 100 + 127) / 255: a=0 -> 0, a=3 -> 1, a=254 -> 100.
        assert_eq!(Color::rgba(0, 9, 10, 0).to_css(), "rgba(0,9,10,0.00)");
        assert_eq!(Color::rgba(1, 2, 3, 3).to_css(), "rgba(1,2,3,0.01)");
        assert_eq!(Color::rgba(1, 2, 3, 254).to_css(), "rgba(1,2,3,1.00)");
    }

    #[test]
    fn oklch_sample_returns_lut_entry_for_each_index() {
        // index = round(t * 63) clamped to 63, so t = k / 63 selects entry k.
        for (k, &[r, g, b]) in OKLCH_LUT.iter().enumerate() {
            let t = k as f64 / 63.0;
            assert_eq!(oklch_sample(t), Color::rgb(r, g, b), "LUT index {k}");
        }
    }
}

#[cfg(test)]
mod to_css_alpha_threshold_tests {
    use super::*;

    #[test]
    fn to_css_alpha_189_and_190_straddle_rounding_threshold() {
        // pct = (a * 100 + 127) / 255: a=189 -> 19027/255 = 74 (255*74 = 18870);
        // a=190 -> 19127/255 = 75 (255*75 = 19125). One case each side of the 74/75 step.
        assert_eq!(Color::rgba(1, 2, 3, 189).to_css(), "rgba(1,2,3,0.74)");
        assert_eq!(Color::rgba(1, 2, 3, 190).to_css(), "rgba(1,2,3,0.75)");
    }
}
