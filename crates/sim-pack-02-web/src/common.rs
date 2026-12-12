//! Shared simulation primitives: presets, number formatters/parsers, kv parser, base64url, colors, HiDPI sizing.

pub const ARENA_W: f64 = 640.0;
pub const ARENA_H: f64 = 360.0;

/// Supported presets in `sim-pack-02`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimPreset {
    PidInvertedPendulum,
    WaveEquation2d,
    ReactionDiffusionGs,
}

impl SimPreset {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s.trim() {
            "pid_inverted_pendulum" => Some(Self::PidInvertedPendulum),
            "wave_equation_2d" => Some(Self::WaveEquation2d),
            "reaction_diffusion_gs" => Some(Self::ReactionDiffusionGs),
            _ => None,
        }
    }

    pub fn hud_title(self) -> &'static str {
        match self {
            Self::PidInvertedPendulum => "CART-POLE PID + APR1",
            Self::WaveEquation2d => "2D WAVE RIPPLE TANK",
            Self::ReactionDiffusionGs => "GRAY-SCOTT REACTION-DIFFUSION",
        }
    }
}

fn fmt_fixed_n(val: f64, scale: f64, width: usize, div: u64) -> String {
    if !val.is_finite() {
        return "NaN".into();
    }
    let v = (val * scale).round() as i64;
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:0width$}", a / div, a % div, width = width)
}

/// Format finite `f64` to 2 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed2(val: f64) -> String {
    fmt_fixed_n(val, 100.0, 2, 100)
}

/// Format finite `f64` to 3 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed3(val: f64) -> String {
    fmt_fixed_n(val, 1000.0, 3, 1000)
}

/// Format finite `f64` to 4 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed4(val: f64) -> String {
    fmt_fixed_n(val, 10000.0, 4, 10000)
}

/// Clamp finite `v` to `[lo, hi]` quantized to `scale`, or return `fallback` on non-finite.
pub fn clamp_f64_scaled(v: f64, lo: f64, hi: f64, fallback: f64, scale: f64) -> f64 {
    let clamped = if v.is_finite() {
        v.max(lo).min(hi)
    } else {
        fallback
    };
    (clamped * scale).round() / scale
}

/// Clamp finite `v` to `[lo, hi]` quantized to 2 decimals, or return `fallback` on non-finite.
pub fn clamp_f64_or(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    clamp_f64_scaled(v, lo, hi, fallback, 100.0)
}

/// Check that `val` is finite and within `[lo, hi]`, returning an ASCII reason on failure.
pub fn check_param_range(name: &str, val: f64, lo: f64, hi: f64) -> Result<(), String> {
    if !val.is_finite() || !(lo..=hi).contains(&val) {
        return Err(format!(
            "{name}={} out of [{}, {}]",
            fmt_fixed2(val),
            fmt_fixed2(lo),
            fmt_fixed2(hi)
        ));
    }
    Ok(())
}

fn parse_mantissa(rest: &[u8]) -> Option<f64> {
    if rest.is_empty() {
        return None;
    }
    let mut val = 0.0_f64;
    let mut frac_div = 1.0_f64;
    let mut seen_dot = false;
    let mut digits = 0usize;
    for &b in rest {
        if b == b'.' && !seen_dot {
            seen_dot = true;
            continue;
        }
        if !b.is_ascii_digit() {
            return None;
        }
        val = val * 10.0 + f64::from(b - b'0');
        frac_div *= if seen_dot { 10.0 } else { 1.0 };
        digits += 1;
    }
    (digits > 0).then_some(val / frac_div)
}

/// Parse a finite decimal number without pulling std float parser tables.
pub fn parse_f64_decimal(raw: &str) -> Option<f64> {
    let s = raw.trim().as_bytes();
    let (sign, rest) = match s.first()? {
        b'-' => (-1.0, &s[1..]),
        b'+' => (1.0, &s[1..]),
        _ => (1.0, s),
    };
    let out = sign * parse_mantissa(rest)?;
    out.is_finite().then_some(out)
}

fn parse_kv_line(idx: usize, line: &str) -> Result<Option<(String, String)>, String> {
    let trimmed = line.trim();
    if trimmed.is_empty() || trimmed.starts_with('#') {
        return Ok(None);
    }
    let (k, v) = trimmed
        .split_once('=')
        .ok_or_else(|| format!("line {}: missing '='", idx + 1))?;
    let (key, val) = (k.trim(), v.trim());
    if key.is_empty() || val.is_empty() {
        return Err(format!("line {}: empty key or value", idx + 1));
    }
    Ok(Some((key.to_string(), val.to_string())))
}

pub const MAX_SPEC_BYTES: usize = 4096;
pub const MAX_KV_PAIRS: usize = 32;

/// Zero-dependency flat `key=value` parser refusing malformed lines or duplicate keys.
pub fn parse_kv_pairs(raw: &str) -> Result<Vec<(String, String)>, String> {
    if raw.len() > MAX_SPEC_BYTES {
        return Err(format!("spec exceeds {MAX_SPEC_BYTES} bytes"));
    }
    let mut out: Vec<(String, String)> = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let Some((key, val)) = parse_kv_line(idx, line)? else {
            continue;
        };
        if out.iter().any(|(ek, _)| ek == &key) {
            return Err(format!("duplicate key '{key}'"));
        }
        if out.len() >= MAX_KV_PAIRS {
            return Err(format!("too many key=value pairs (max {MAX_KV_PAIRS})"));
        }
        out.push((key, val));
    }
    Ok(out)
}

const B64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

fn b64url_val(b: u8) -> Option<u8> {
    B64URL.iter().position(|&c| c == b).map(|i| i as u8)
}

/// Encode bytes using unpadded RFC 4648 base64url.
pub fn base64url_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() * 4).div_ceil(3));
    for chunk in input.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(chunk.get(1).copied().unwrap_or(0));
        let b2 = u32::from(chunk.get(2).copied().unwrap_or(0));
        let n = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64URL[((n >> 18) & 0x3f) as usize] as char);
        out.push(B64URL[((n >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64URL[((n >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64URL[(n & 0x3f) as usize] as char);
        }
    }
    out
}

/// Decode unpadded RFC 4648 base64url bytes, returning `None` on malformed input.
pub fn base64url_decode(encoded: &str) -> Option<Vec<u8>> {
    let bytes = encoded.as_bytes();
    if bytes.len() > MAX_SPEC_BYTES * 2 || bytes.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    for chunk in bytes.chunks(4) {
        let v0 = u32::from(b64url_val(chunk[0])?);
        let v1 = u32::from(b64url_val(chunk[1])?);
        let v2 = if chunk.len() > 2 {
            u32::from(b64url_val(chunk[2])?)
        } else {
            0
        };
        let v3 = if chunk.len() > 3 {
            u32::from(b64url_val(chunk[3])?)
        } else {
            0
        };
        let n = (v0 << 18) | (v1 << 12) | (v2 << 6) | v3;
        out.push(((n >> 16) & 0xff) as u8);
        if chunk.len() > 2 {
            out.push(((n >> 8) & 0xff) as u8);
        }
        if chunk.len() > 3 {
            out.push((n & 0xff) as u8);
        }
    }
    Some(out)
}

/// RGB triple resolved at runtime from CSS custom properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn css_rgb(self) -> String {
        format!("rgb({},{},{})", self.0, self.1, self.2)
    }

    pub fn css_rgba(self, alpha: f64) -> String {
        let pct = (alpha.clamp(0.0, 1.0) * 100.0).round() as u8;
        format!(
            "rgba({},{},{},{}.{:02})",
            self.0,
            self.1,
            self.2,
            pct / 100,
            pct % 100
        )
    }
}

/// Dynamic palette resolved from `:root` CSS variables via `getComputedStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Palette {
    pub bg_ground: Rgb,
    pub bg_surface: Rgb,
    pub border_subtle: Rgb,
    pub text_primary: Rgb,
    pub text_muted: Rgb,
    pub accent: Rgb,
    pub green: Rgb,
    pub blue: Rgb,
    pub coral: Rgb,
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            bg_ground: Rgb(10, 10, 10),
            bg_surface: Rgb(16, 16, 16),
            border_subtle: Rgb(46, 43, 36),
            text_primary: Rgb(235, 231, 221),
            text_muted: Rgb(154, 149, 138),
            accent: Rgb(255, 176, 0),
            green: Rgb(107, 217, 104),
            blue: Rgb(124, 196, 255),
            coral: Rgb(255, 93, 59),
        }
    }
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

fn parse_u8_chan(s: &str) -> Option<u8> {
    let int_part = s.trim().split('.').next()?;
    int_part.parse::<u16>().ok().map(|v| v.min(255) as u8)
}

/// Parse `#rgb`, `#rrggbb`, `rgb(r,g,b)`, or `rgba(r,g,b,a)` CSS strings.
pub fn parse_css_color(raw: &str) -> Option<Rgb> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let b = hex.as_bytes();
        return match b.len() {
            3 => Some(Rgb(
                hex_byte(b[0], b[0])?,
                hex_byte(b[1], b[1])?,
                hex_byte(b[2], b[2])?,
            )),
            6 | 8 => Some(Rgb(
                hex_byte(b[0], b[1])?,
                hex_byte(b[2], b[3])?,
                hex_byte(b[4], b[5])?,
            )),
            _ => None,
        };
    }
    let inner = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(parse_u8_chan);
    Some(Rgb(parts.next()??, parts.next()??, parts.next()??))
}

/// Bounded HiDPI backing dimensions `(pixel_w, pixel_h, effective_scale)`.
pub fn bounded_canvas_dims(css_w: f64, css_h: f64, dpr: f64) -> (u32, u32, f64) {
    let w = if css_w.is_finite() && css_w >= 32.0 {
        css_w
    } else {
        ARENA_W
    };
    let h = if css_h.is_finite() && css_h >= 32.0 {
        css_h
    } else {
        ARENA_H
    };
    let scale = if dpr.is_finite() {
        dpr.clamp(1.0, 2.5)
    } else {
        1.0
    };
    let pw = ((w * scale).round() as u32).clamp(64, 2560);
    let ph = ((h * scale).round() as u32).clamp(64, 1440);
    let eff = (f64::from(pw) / w).min(f64::from(ph) / h);
    (pw, ph, eff)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn presets_formatters_parsers_b64_and_colors_work() {
        assert_eq!(
            SimPreset::from_attr("pid_inverted_pendulum"),
            Some(SimPreset::PidInvertedPendulum)
        );
        assert_eq!(
            SimPreset::from_attr("wave_equation_2d"),
            Some(SimPreset::WaveEquation2d)
        );
        assert_eq!(
            SimPreset::from_attr("reaction_diffusion_gs"),
            Some(SimPreset::ReactionDiffusionGs)
        );
        assert_eq!(SimPreset::from_attr("other"), None);
        assert_eq!(
            SimPreset::PidInvertedPendulum.hud_title(),
            "CART-POLE PID + APR1"
        );
        assert_eq!(SimPreset::WaveEquation2d.hud_title(), "2D WAVE RIPPLE TANK");
        assert_eq!(
            SimPreset::ReactionDiffusionGs.hud_title(),
            "GRAY-SCOTT REACTION-DIFFUSION"
        );

        assert_eq!(fmt_fixed2(-1.234), "-1.23");
        assert_eq!(fmt_fixed2(f64::NAN), "NaN");
        assert_eq!(fmt_fixed3(-0.1256), "-0.126");
        assert_eq!(fmt_fixed3(f64::NAN), "NaN");
        assert_eq!(fmt_fixed4(0.70712), "0.7071");
        assert_eq!(fmt_fixed4(f64::NAN), "NaN");
        assert_eq!(clamp_f64_or(f64::NAN, 1.0, 5.0, 2.5), 2.5);
        assert_eq!(clamp_f64_or(9.0, 1.0, 5.0, 2.5), 5.0);
        assert_eq!(
            clamp_f64_scaled(0.04126, 0.0005, 0.2, 0.04, 10000.0),
            0.0413
        );
        assert!(check_param_range("kp", 42.0, 20.0, 90.0).is_ok());
        assert!(check_param_range("kp", 5.0, 20.0, 90.0).is_err());

        assert_eq!(parse_f64_decimal("42.00"), Some(42.0));
        assert_eq!(parse_f64_decimal("-5.0"), Some(-5.0));
        assert_eq!(parse_f64_decimal("+3"), Some(3.0));
        assert_eq!(parse_f64_decimal(""), None);
        assert_eq!(parse_f64_decimal("-"), None);
        assert_eq!(parse_f64_decimal("."), None);
        assert_eq!(parse_f64_decimal("1.2.3"), None);

        let kv = parse_kv_pairs("# c\n\nkp = 42.00\nkd=10.50\n").unwrap();
        assert_eq!(kv.len(), 2);
        assert!(parse_kv_pairs("badline").is_err());
        assert!(parse_kv_pairs("=1").is_err());
        assert!(parse_kv_pairs("a=").is_err());
        assert!(parse_kv_pairs("a=1\na=2").is_err());
        let big = "k=1\n".repeat(1200);
        assert!(parse_kv_pairs(&big).is_err());
        let many_keys: String = (0..=MAX_KV_PAIRS).map(|i| format!("k{i}=1\n")).collect();
        assert!(parse_kv_pairs(&many_keys).is_err());

        for sample in [
            b"" as &[u8],
            b"a",
            b"ab",
            b"abc",
            b"\xfb\xff",
            b"kp=42.00\n",
        ] {
            let enc = base64url_encode(sample);
            assert_eq!(base64url_decode(&enc).as_deref(), Some(sample));
        }
        assert_eq!(base64url_decode("a"), None);
        assert_eq!(base64url_decode("ab!d"), None);
        assert_eq!(base64url_decode("abc="), None);
        let too_long_b64 = "A".repeat(MAX_SPEC_BYTES * 2 + 4);
        assert_eq!(base64url_decode(&too_long_b64), None);

        let pal = Palette::default();
        assert_eq!(pal.accent.css_rgb(), "rgb(255,176,0)");
        assert_eq!(pal.accent.css_rgba(0.5), "rgba(255,176,0,0.50)");
        assert_eq!(parse_css_color("#ffb000"), Some(Rgb(255, 176, 0)));
        assert_eq!(parse_css_color("#FFB000"), Some(Rgb(255, 176, 0)));
        assert_eq!(parse_css_color("#f80"), Some(Rgb(255, 136, 0)));
        assert_eq!(parse_css_color("#0a0a0aff"), Some(Rgb(10, 10, 10)));
        assert_eq!(parse_css_color("#12"), None);
        assert_eq!(parse_css_color("#gggggg"), None);
        assert_eq!(parse_css_color("rgb(10, 20, 30)"), Some(Rgb(10, 20, 30)));
        assert_eq!(
            parse_css_color("rgba(10, 20, 30, 0.5)"),
            Some(Rgb(10, 20, 30))
        );
        assert_eq!(parse_css_color("hsl(0,0%,0%)"), None);

        let (pw, ph, _) = bounded_canvas_dims(640.0, 360.0, 2.0);
        assert_eq!((pw, ph), (1280, 720));
        let (fw, fh, _) = bounded_canvas_dims(f64::NAN, 10.0, f64::NAN);
        assert_eq!((fw, fh), (640, 360));
    }
}

#[cfg(test)]
mod clamp_f64_or_bounds_pin {
    use super::*;

    #[test]
    fn clamp_f64_or_bounds_and_two_decimal_rounding_are_pinned() {
        let above_high = clamp_f64_or(5.2, 1.0, 5.0, 2.5);
        assert!((above_high - 5.0).abs() < 1e-9);
        let inside_high = clamp_f64_or(4.8, 1.0, 5.0, 2.5);
        assert!((inside_high - 4.8).abs() < 1e-9);
        let below_low = clamp_f64_or(0.96, 1.0, 5.0, 2.5);
        assert!((below_low - 1.0).abs() < 1e-9);
        let inside_low = clamp_f64_or(1.04, 1.0, 5.0, 2.5);
        assert!((inside_low - 1.04).abs() < 1e-9);
    }
}

#[cfg(test)]
mod check_param_range_edges_889 {
    use super::*;
    #[test]
    fn upper_bound_is_inclusive() {
        assert!(check_param_range("kp", 90.0, 20.0, 90.0).is_ok());
        assert!(check_param_range("kp", 85.5, 20.0, 90.0).is_ok());
        assert!(check_param_range("kp", 94.5, 20.0, 90.0).is_err());
    }
    #[test]
    fn lower_bound_is_inclusive() {
        assert!(check_param_range("kp", 20.0, 20.0, 90.0).is_ok());
        assert!(check_param_range("kp", 19.0, 20.0, 90.0).is_err());
    }
}
