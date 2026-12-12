//! Shared simulation primitives: presets, number formatters/parsers, kv parser, base64url, colors, HiDPI sizing.

pub const ARENA_W: f64 = 640.0;
pub const ARENA_H: f64 = 360.0;

/// Supported presets in `sim-pack-03`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimPreset {
    BrachistochroneLab,
    MandelbrotZoom,
    AstarDijkstraLab,
}

impl SimPreset {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s.trim() {
            "brachistochrone_lab" => Some(Self::BrachistochroneLab),
            "mandelbrot_zoom" => Some(Self::MandelbrotZoom),
            "astar_dijkstra_lab" => Some(Self::AstarDijkstraLab),
            _ => None,
        }
    }

    pub fn hud_title(self) -> &'static str {
        match self {
            Self::BrachistochroneLab => "BRACHISTOCHRONE RACE",
            Self::MandelbrotZoom => "MANDELBROT & JULIA",
            Self::AstarDijkstraLab => "A* VS DIJKSTRA MAZE LAB",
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

/// Convert a finite non-negative integer-valued `f64` to `u32`.
pub fn f64_to_u32_exact(n: f64) -> Option<u32> {
    (n.is_finite() && n >= 0.0 && n <= f64::from(u32::MAX) && (n - n.round()).abs() < 1e-9)
        .then_some(n.round() as u32)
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

/// Check that `val` is finite and within `[lo, hi]`, returning an ASCII reason on failure.
pub fn check_param_range(name: &str, val: f64, lo: f64, hi: f64) -> Result<(), String> {
    if !val.is_finite() || !(lo..=hi).contains(&val) {
        return Err(format!(
            "{name}={} out of [{}, {}]",
            fmt_fixed3(val),
            fmt_fixed3(lo),
            fmt_fixed3(hi)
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
            SimPreset::from_attr("brachistochrone_lab"),
            Some(SimPreset::BrachistochroneLab)
        );
        assert_eq!(
            SimPreset::from_attr("mandelbrot_zoom"),
            Some(SimPreset::MandelbrotZoom)
        );
        assert_eq!(
            SimPreset::from_attr("astar_dijkstra_lab"),
            Some(SimPreset::AstarDijkstraLab)
        );
        assert_eq!(SimPreset::from_attr("other"), None);
        assert_eq!(
            SimPreset::BrachistochroneLab.hud_title(),
            "BRACHISTOCHRONE RACE"
        );
        assert_eq!(SimPreset::MandelbrotZoom.hud_title(), "MANDELBROT & JULIA");
        assert_eq!(
            SimPreset::AstarDijkstraLab.hud_title(),
            "A* VS DIJKSTRA MAZE LAB"
        );

        assert_eq!(fmt_fixed2(-1.234), "-1.23");
        assert_eq!(fmt_fixed2(f64::NAN), "NaN");
        assert_eq!(fmt_fixed3(-0.1256), "-0.126");
        assert_eq!(fmt_fixed3(f64::NAN), "NaN");
        assert_eq!(f64_to_u32_exact(64.0), Some(64));
        assert_eq!(f64_to_u32_exact(-1.0), None);
        assert_eq!(clamp_f64_scaled(0.04126, 0.0005, 0.2, 0.04, 1000.0), 0.041);
        assert_eq!(clamp_f64_scaled(f64::NAN, 1.0, 5.0, 2.5, 100.0), 2.5);
        assert!(check_param_range("gravity", 9.81, 2.0, 25.0).is_ok());
        assert!(check_param_range("gravity", 1.0, 2.0, 25.0).is_err());

        assert_eq!(parse_f64_decimal("9.810"), Some(9.81));
        assert_eq!(parse_f64_decimal("-0.200"), Some(-0.2));
        assert_eq!(parse_f64_decimal("+3"), Some(3.0));
        assert_eq!(parse_f64_decimal(""), None);
        assert_eq!(parse_f64_decimal("-"), None);
        assert_eq!(parse_f64_decimal("."), None);
        assert_eq!(parse_f64_decimal("1.2.3"), None);

        let kv = parse_kv_pairs("# c\n\ngravity = 9.810\nfriction=0.000\n").unwrap();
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
            b"gravity=9.810\n",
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
mod css_channel_clamp_pins {
    use super::*;

    #[test]
    fn rgb_channels_clamp_to_255_and_reject_bad_input() {
        assert_eq!(parse_css_color("rgb(300, 0, 12)"), Some(Rgb(255, 0, 12)));
        assert_eq!(
            parse_css_color("rgba(7, 250, 999, 0.3)"),
            Some(Rgb(7, 250, 255))
        );
        assert_eq!(parse_css_color("rgb(300, -1, 2)"), None);
        assert_eq!(parse_css_color("rgb(1,2)"), None);
        assert_eq!(
            parse_css_color("rgb(254, 255, 256)"),
            Some(Rgb(254, 255, 255))
        );
    }
}

#[cfg(test)]
mod bounded_canvas_dims_large_css_pins_769 {
    use super::*;

    #[test]
    fn bounded_canvas_dims_scales_and_clamps_large_css_sizes() {
        let (pw_a, ph_a, eff_a) = bounded_canvas_dims(1250.0, 700.0, 2.0);
        assert_eq!((pw_a, ph_a), (2500, 1400));
        assert!((eff_a - 2.0).abs() < 1e-9);
        let (pw_b, ph_b, eff_b) = bounded_canvas_dims(1300.0, 740.0, 2.0);
        assert_eq!((pw_b, ph_b), (2560, 1440));
        assert!((eff_b - 1440.0 / 740.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod bounded_canvas_dims_px_floor_808 {
    use super::*;

    #[test]
    fn bounded_canvas_dims_clamps_small_pixel_width_up_to_64() {
        let (pw_a, ph_a, eff_a) = bounded_canvas_dims(61.0, 360.0, 1.0);
        assert_eq!((pw_a, ph_a), (64, 360));
        assert!((eff_a - 1.0).abs() < 1e-9);
        let (pw_b, ph_b, eff_b) = bounded_canvas_dims(67.2, 360.0, 1.0);
        assert_eq!((pw_b, ph_b), (67, 360));
        assert!((eff_b - 335.0 / 336.0).abs() < 1e-9);
    }
}

#[cfg(test)]
mod check_param_range_edges_889 {
    use super::*;
    #[test]
    fn upper_bound_is_inclusive() {
        assert!(check_param_range("gravity", 25.0, 2.0, 25.0).is_ok());
        assert!(check_param_range("gravity", 23.75, 2.0, 25.0).is_ok());
        assert!(check_param_range("gravity", 26.25, 2.0, 25.0).is_err());
    }
    #[test]
    fn lower_bound_is_inclusive() {
        assert!(check_param_range("gravity", 2.0, 2.0, 25.0).is_ok());
        assert!(check_param_range("gravity", 1.9, 2.0, 25.0).is_err());
    }
}
