//! Shared simulation primitives: presets, number formatters/parsers, kv parser, base64url, colors, HiDPI sizing.

pub const ARENA_W: f64 = 640.0;
pub const ARENA_H: f64 = 360.0;

/// Supported presets in `sim-pack-04`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimPreset {
    EpidemicSeirSpatial,
    HeatEquation2d,
    RaymarchSdf3d,
}

impl SimPreset {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s.trim() {
            "epidemic_seir_spatial" => Some(Self::EpidemicSeirSpatial),
            "heat_equation_2d" => Some(Self::HeatEquation2d),
            "raymarch_sdf_3d" => Some(Self::RaymarchSdf3d),
            _ => None,
        }
    }

    pub fn hud_title(self) -> &'static str {
        match self {
            Self::EpidemicSeirSpatial => "SPATIAL SEIR GRID",
            Self::HeatEquation2d => "2D HEAT PLATE (FTCS)",
            Self::RaymarchSdf3d => "SDF RAYMARCHER",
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

fn decode_quad(chunk: &[u8], out: &mut Vec<u8>) -> Option<()> {
    let v0 = u32::from(b64url_val(chunk[0])?);
    let v1 = u32::from(b64url_val(chunk[1])?);
    let v2 = if let Some(&b) = chunk.get(2) {
        Some(b64url_val(b)?)
    } else {
        None
    };
    let v3 = if let Some(&b) = chunk.get(3) {
        Some(b64url_val(b)?)
    } else {
        None
    };
    let n =
        (v0 << 18) | (v1 << 12) | (u32::from(v2.unwrap_or(0)) << 6) | u32::from(v3.unwrap_or(0));
    out.push(((n >> 16) & 0xff) as u8);
    if v2.is_some() {
        out.push(((n >> 8) & 0xff) as u8);
    }
    if v3.is_some() {
        out.push((n & 0xff) as u8);
    }
    Some(())
}

/// Decode unpadded RFC 4648 base64url bytes, returning `None` on malformed input.
pub fn base64url_decode(encoded: &str) -> Option<Vec<u8>> {
    let bytes = encoded.as_bytes();
    if bytes.len() > MAX_SPEC_BYTES * 2 || bytes.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    for chunk in bytes.chunks(4) {
        decode_quad(chunk, &mut out)?;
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

fn parse_hex_color(hex: &str) -> Option<Rgb> {
    let b = hex.as_bytes();
    match b.len() {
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
    }
}

/// Parse `#rgb`, `#rrggbb`, `rgb(r,g,b)`, or `rgba(r,g,b,a)` CSS strings.
pub fn parse_css_color(raw: &str) -> Option<Rgb> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        return parse_hex_color(hex);
    }
    let inner = s
        .strip_prefix("rgb(")
        .or_else(|| s.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(parse_u8_chan);
    Some(Rgb(parts.next()??, parts.next()??, parts.next()??))
}

fn finite_min(val: f64, min_val: f64, fallback: f64) -> f64 {
    if val.is_finite() && val >= min_val {
        val
    } else {
        fallback
    }
}

/// Bounded HiDPI backing dimensions `(pixel_w, pixel_h, effective_scale)`.
pub fn bounded_canvas_dims(css_w: f64, css_h: f64, dpr: f64) -> (u32, u32, f64) {
    let w = finite_min(css_w, 32.0, ARENA_W);
    let h = finite_min(css_h, 32.0, ARENA_H);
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
            SimPreset::from_attr("epidemic_seir_spatial"),
            Some(SimPreset::EpidemicSeirSpatial)
        );
        assert_eq!(
            SimPreset::from_attr("heat_equation_2d"),
            Some(SimPreset::HeatEquation2d)
        );
        assert_eq!(
            SimPreset::from_attr("raymarch_sdf_3d"),
            Some(SimPreset::RaymarchSdf3d)
        );
        assert_eq!(SimPreset::RaymarchSdf3d.hud_title(), "SDF RAYMARCHER");
        assert_eq!(SimPreset::from_attr("other"), None);
        assert_eq!(
            SimPreset::EpidemicSeirSpatial.hud_title(),
            "SPATIAL SEIR GRID"
        );
        assert_eq!(
            SimPreset::HeatEquation2d.hud_title(),
            "2D HEAT PLATE (FTCS)"
        );

        assert_eq!(fmt_fixed2(-1.234), "-1.23");
        assert_eq!(fmt_fixed2(f64::NAN), "NaN");
        assert_eq!(fmt_fixed3(-0.1256), "-0.126");
        assert_eq!(fmt_fixed3(f64::NAN), "NaN");
        assert_eq!(clamp_f64_scaled(0.04126, 0.0005, 0.2, 0.04, 1000.0), 0.041);
        assert_eq!(clamp_f64_scaled(f64::NAN, 1.0, 5.0, 2.5, 100.0), 2.5);
        assert!(check_param_range("beta", 0.72, 0.0, 2.5).is_ok());
        assert!(check_param_range("beta", -0.1, 0.0, 2.5).is_err());

        assert_eq!(parse_f64_decimal("0.720"), Some(0.72));
        assert_eq!(parse_f64_decimal("-0.200"), Some(-0.2));
        assert_eq!(parse_f64_decimal("+3"), Some(3.0));
        assert_eq!(parse_f64_decimal(""), None);
        assert_eq!(parse_f64_decimal("-"), None);
        assert_eq!(parse_f64_decimal("."), None);
        assert_eq!(parse_f64_decimal("1.2.3"), None);

        let kv = parse_kv_pairs("# c\n\nbeta = 0.720\ngamma=0.140\n").unwrap();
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
            b"beta=0.720\n",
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
        assert_eq!(parse_css_color("#AbC"), Some(Rgb(170, 187, 204)));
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
mod bounded_canvas_dims_pins {
    use super::*;

    #[test]
    fn dpr_cap_and_fractional_rounding_hand_derived() {
        // css 100 x 50 at dpr 2.6 clamps to the 2.5 cap: 250 x 125.
        let (cap_w, cap_h, cap_scale) = bounded_canvas_dims(100.0, 50.0, 2.6);
        assert_eq!((cap_w, cap_h), (250, 125));
        assert!((cap_scale - 2.5).abs() < 1e-12);
        // dpr 2.4 is 4 percent under the 2.5 cap: 240 x 120.
        let (near_w, near_h, near_scale) = bounded_canvas_dims(100.0, 50.0, 2.4);
        assert_eq!((near_w, near_h), (240, 120));
        assert!((near_scale - 2.4).abs() < 1e-12);
        // css 101 x 41 at dpr 1.7: 171.7 and 69.7 round up to 172 and 70.
        // eff = min(172/101, 70/41) = 172/101, so max would give 70/41.
        let (up_w, up_h, up_eff) = bounded_canvas_dims(101.0, 41.0, 1.7);
        assert_eq!((up_w, up_h), (172, 70));
        assert!((up_eff - 1.702_970_297).abs() < 1e-9);
        // css 102 x 39 at dpr 1.7: 173.4 and 66.3 round down to 173 and 66.
        // eff = min(173/102, 66/39) = 66/39, so max would give 173/102.
        let (down_w, down_h, down_eff) = bounded_canvas_dims(102.0, 39.0, 1.7);
        assert_eq!((down_w, down_h), (173, 66));
        assert!((down_eff - 1.692_307_692).abs() < 1e-9);
    }
}

#[cfg(test)]
mod check_param_range_edges_889 {
    use super::*;
    #[test]
    fn upper_bound_is_inclusive() {
        assert!(check_param_range("beta", 2.5, 0.0, 2.5).is_ok());
        assert!(check_param_range("beta", 2.375, 0.0, 2.5).is_ok());
        assert!(check_param_range("beta", 2.625, 0.0, 2.5).is_err());
    }
    #[test]
    fn lower_bound_is_inclusive() {
        assert!(check_param_range("beta", 0.0, 0.0, 2.5).is_ok());
        assert!(check_param_range("beta", -0.125, 0.0, 2.5).is_err());
    }
}

#[cfg(test)]
mod canvas_dim_floor_pins {
    use super::*;

    #[test]
    fn width_floor_32_kept_and_31_9_falls_back() {
        // css 32 x 40 at dpr 2.0: width 32 is at the floor, kept: 64 x 80.
        let (at_w, at_h, at_eff) = bounded_canvas_dims(32.0, 40.0, 2.0);
        assert_eq!((at_w, at_h), (64, 80));
        assert!((at_eff - 2.0).abs() < 1e-12);
        // css 31.9 x 40 at dpr 2.0: width under the floor falls back to ARENA_W 640: 1280 x 80.
        let (under_w, under_h, under_eff) = bounded_canvas_dims(31.9, 40.0, 2.0);
        assert_eq!((under_w, under_h), (1280, 80));
        assert!((under_eff - 2.0).abs() < 1e-12);
    }

    #[test]
    fn height_floor_32_kept_and_31_9_falls_back() {
        // css 40 x 32 at dpr 2.0: height 32 is at the floor, kept: 80 x 64.
        let (at_w, at_h, at_eff) = bounded_canvas_dims(40.0, 32.0, 2.0);
        assert_eq!((at_w, at_h), (80, 64));
        assert!((at_eff - 2.0).abs() < 1e-12);
        // css 40 x 31.9 at dpr 2.0: height under the floor falls back to ARENA_H 360: 80 x 720.
        let (under_w, under_h, under_eff) = bounded_canvas_dims(40.0, 31.9, 2.0);
        assert_eq!((under_w, under_h), (80, 720));
        assert!((under_eff - 2.0).abs() < 1e-12);
    }
}
