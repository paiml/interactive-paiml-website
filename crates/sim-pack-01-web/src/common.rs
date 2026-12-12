//! Shared simulation primitives: presets, number formatters/parsers, kv parser, base64url, colors, HiDPI sizing.

pub const ARENA_W: f64 = 640.0;
pub const ARENA_H: f64 = 360.0;

/// Supported presets in `sim-pack-01`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimPreset {
    CoupledOscillators2d,
    GameOfLife2d,
    MdpValueIteration,
}

impl SimPreset {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s.trim() {
            "coupled_oscillators_2d" => Some(Self::CoupledOscillators2d),
            "game_of_life_2d" => Some(Self::GameOfLife2d),
            "mdp_value_iteration" => Some(Self::MdpValueIteration),
            _ => None,
        }
    }

    pub fn hud_title(self) -> &'static str {
        match self {
            Self::CoupledOscillators2d => "COUPLED OSCILLATORS",
            Self::GameOfLife2d => "CONWAY GAME OF LIFE",
            Self::MdpValueIteration => "MDP VALUE ITERATION",
        }
    }
}

/// Format finite `f64` to 3 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed3(val: f64) -> String {
    if !val.is_finite() {
        return "NaN".into();
    }
    let v = (val * 1000.0).round() as i64;
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:03}", a / 1000, a % 1000)
}

/// Quantize a finite `f64` to 3 decimal places.
pub fn quantize_3(v: f64) -> f64 {
    (v * 1000.0).round() / 1000.0
}

/// Clamp finite `v` to `[lo, hi]` quantized to 3 decimals, or return `fallback` on non-finite.
pub fn clamp_f64_or_3(v: f64, lo: f64, hi: f64, fallback: f64) -> f64 {
    quantize_3(if v.is_finite() {
        v.max(lo).min(hi)
    } else {
        fallback
    })
}

/// Check that `val` is finite and within `[lo, hi]`, returning an ASCII reason on failure.
pub fn check_param_range_3(name: &str, val: f64, lo: f64, hi: f64) -> Result<(), String> {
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

/// Format finite `f64` to 4 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed4(val: f64) -> String {
    if !val.is_finite() {
        return "NaN".into();
    }
    let v = (val * 10000.0).round() as i64;
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:04}", a / 10000, a % 10000)
}

/// Format non-negative `f64` in scientific notation without `core::fmt::float`.
pub fn fmt_sci1(val: f64) -> String {
    let a = val.abs();
    if !a.is_finite() {
        return "NaN".into();
    }
    if a < 1e-30 {
        return "0.0e0".into();
    }
    let mut exp = 0i32;
    let mut m = a;
    while m >= 10.0 {
        m *= 0.1;
        exp += 1;
    }
    while m < 1.0 {
        m *= 10.0;
        exp -= 1;
    }
    let d = (m * 10.0).round() as u32;
    let (d, exp) = if d >= 100 {
        (d / 10, exp + 1)
    } else {
        (d, exp)
    };
    format!("{}.{}e{exp}", d / 10, d % 10)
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

fn strip_int_sign(s: &[u8]) -> Option<(i64, &[u8])> {
    match *s.first()? {
        b'-' => Some((-1, &s[1..])),
        b'+' => Some((1, &s[1..])),
        _ => Some((1, s)),
    }
}

/// Parse a signed base-10 integer without float rounding.
pub fn parse_i32_decimal(raw: &str) -> Option<i32> {
    let (sign, rest) = strip_int_sign(raw.trim().as_bytes())?;
    if rest.is_empty() || !rest.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let mut val = 0i64;
    for &b in rest {
        val = val * 10 + i64::from(b - b'0');
        if val > i64::from(i32::MAX) + 1 {
            return None;
        }
    }
    i32::try_from(sign * val).ok()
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

/// Zero-dependency flat `key=value` parser refusing malformed lines or duplicate keys.
pub fn parse_kv_pairs(raw: &str) -> Result<Vec<(String, String)>, String> {
    let mut out: Vec<(String, String)> = Vec::new();
    for (idx, line) in raw.lines().enumerate() {
        let Some((key, val)) = parse_kv_line(idx, line)? else {
            continue;
        };
        if out.iter().any(|(ek, _)| ek == &key) {
            return Err(format!("duplicate key '{key}'"));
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
    if bytes.len() % 4 == 1 {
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
            SimPreset::from_attr("coupled_oscillators_2d"),
            Some(SimPreset::CoupledOscillators2d)
        );
        assert_eq!(
            SimPreset::from_attr("game_of_life_2d"),
            Some(SimPreset::GameOfLife2d)
        );
        assert_eq!(
            SimPreset::from_attr("mdp_value_iteration"),
            Some(SimPreset::MdpValueIteration)
        );
        assert_eq!(SimPreset::from_attr("other"), None);
        assert_eq!(
            SimPreset::CoupledOscillators2d.hud_title(),
            "COUPLED OSCILLATORS"
        );
        assert_eq!(SimPreset::GameOfLife2d.hud_title(), "CONWAY GAME OF LIFE");
        assert_eq!(
            SimPreset::MdpValueIteration.hud_title(),
            "MDP VALUE ITERATION"
        );

        assert_eq!(fmt_fixed3(-0.125), "-0.125");
        assert_eq!(fmt_fixed3(f64::NAN), "NaN");
        assert_eq!(clamp_f64_or_3(f64::NAN, 0.1, 1.0, 0.5), 0.5);
        assert_eq!(clamp_f64_or_3(2.0, 0.1, 1.0, 0.5), 1.0);
        assert!(check_param_range_3("g", 0.5, 0.1, 1.0).is_ok());
        assert!(check_param_range_3("g", 1.5, 0.1, 1.0).is_err());
        assert_eq!(fmt_fixed4(2.175), "2.1750");
        assert_eq!(fmt_fixed4(-1.0), "-1.0000");
        assert_eq!(fmt_fixed4(f64::INFINITY), "NaN");
        assert_eq!(fmt_sci1(0.0), "0.0e0");
        assert_eq!(fmt_sci1(f64::NAN), "NaN");
        assert_eq!(fmt_sci1(15.0), "1.5e1");
        assert_eq!(fmt_sci1(0.005), "5.0e-3");
        assert_eq!(fmt_sci1(9.99), "1.0e1");

        assert_eq!(parse_f64_decimal("4.000"), Some(4.0));
        assert_eq!(parse_f64_decimal("-0.5"), Some(-0.5));
        assert_eq!(parse_f64_decimal("+1.5"), Some(1.5));
        assert_eq!(parse_f64_decimal(""), None);
        assert_eq!(parse_f64_decimal("-"), None);
        assert_eq!(parse_f64_decimal("."), None);
        assert_eq!(parse_f64_decimal("1..2"), None);

        assert_eq!(parse_i32_decimal("48"), Some(48));
        assert_eq!(parse_i32_decimal("-12"), Some(-12));
        assert_eq!(parse_i32_decimal("+8"), Some(8));
        assert_eq!(parse_i32_decimal(""), None);
        assert_eq!(parse_i32_decimal("-"), None);
        assert_eq!(parse_i32_decimal("3.5"), None);
        assert_eq!(parse_i32_decimal("9999999999999"), None);

        let kv = parse_kv_pairs("# hdr\n\nk=4.0\nc=0.0\n").unwrap();
        assert_eq!(kv.len(), 2);
        assert!(parse_kv_pairs("bad").is_err());
        assert!(parse_kv_pairs("=1").is_err());
        assert!(parse_kv_pairs("k=").is_err());
        assert!(parse_kv_pairs("k=1\nk=2").is_err());

        for s in [b"" as &[u8], b"a", b"ab", b"abc", b"\xfb\xff", b"c=0.500\n"] {
            let e = base64url_encode(s);
            assert_eq!(base64url_decode(&e).as_deref(), Some(s));
        }
        assert_eq!(base64url_decode("a"), None);
        assert_eq!(base64url_decode("ab$d"), None);
        assert_eq!(base64url_decode("ab=="), None);

        let pal = Palette::default();
        assert_eq!(pal.accent.css_rgb(), "rgb(255,176,0)");
        assert_eq!(pal.blue.css_rgba(0.25), "rgba(124,196,255,0.25)");
        assert_eq!(parse_css_color("#ffb000"), Some(Rgb(255, 176, 0)));
        assert_eq!(parse_css_color("#FFB000"), Some(Rgb(255, 176, 0)));
        assert_eq!(parse_css_color("#f80"), Some(Rgb(255, 136, 0)));
        assert_eq!(parse_css_color("#0a0a0aff"), Some(Rgb(10, 10, 10)));
        assert_eq!(parse_css_color("#12"), None);
        assert_eq!(parse_css_color("#zzzzzz"), None);
        assert_eq!(parse_css_color("rgb(1,2,3)"), Some(Rgb(1, 2, 3)));
        assert_eq!(parse_css_color("rgba(1,2,3,0.4)"), Some(Rgb(1, 2, 3)));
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
    fn css_floor_dpr_band_and_pixel_caps_are_pinned() {
        let (w_low, h_low, _) = bounded_canvas_dims(30.7, 360.0, 1.0);
        assert_eq!((w_low, h_low), (640, 360));

        let (w_just_below, h_just_below, _) = bounded_canvas_dims(31.5, 360.0, 1.0);
        assert_eq!((w_just_below, h_just_below), (640, 360));

        let (w_just_above, h_just_above, _) = bounded_canvas_dims(32.5, 360.0, 1.0);
        assert_eq!((w_just_above, h_just_above), (64, 360));

        let (w_floor, h_floor, _) = bounded_canvas_dims(33.3, 360.0, 1.0);
        assert_eq!((w_floor, h_floor), (64, 360));

        let (w_mid, h_mid, _) = bounded_canvas_dims(2458.0, 1382.0, 1.0);
        assert_eq!((w_mid, h_mid), (2458, 1382));

        let (w_cap, h_cap, _) = bounded_canvas_dims(2662.0, 1498.0, 1.0);
        assert_eq!((w_cap, h_cap), (2560, 1440));

        let (w_dpr_lo, h_dpr_lo, _) = bounded_canvas_dims(400.0, 300.0, 2.4);
        assert_eq!((w_dpr_lo, h_dpr_lo), (960, 720));

        let (w_dpr_hi, h_dpr_hi, _) = bounded_canvas_dims(400.0, 300.0, 2.6);
        assert_eq!((w_dpr_hi, h_dpr_hi), (1000, 750));
    }
}

#[cfg(test)]
mod check_param_range_edges_889 {
    use super::*;
    #[test]
    fn upper_bound_is_inclusive() {
        assert!(check_param_range_3("g", 1.0, 0.1, 1.0).is_ok());
        assert!(check_param_range_3("g", 0.95, 0.1, 1.0).is_ok());
        assert!(check_param_range_3("g", 1.05, 0.1, 1.0).is_err());
    }
    #[test]
    fn lower_bound_is_inclusive() {
        assert!(check_param_range_3("g", 0.1, 0.1, 1.0).is_ok());
        assert!(check_param_range_3("g", 0.095, 0.1, 1.0).is_err());
    }
}

#[cfg(test)]
mod clamp_f64_or_3_lower_bound_pins {
    use super::*;

    #[test]
    fn below_lo_clamps_at_lo_kept_inside_quantized() {
        let below_lo = clamp_f64_or_3(0.05, 0.1, 1.0, 0.5);
        assert!((below_lo - 0.1).abs() < 1e-9);

        let at_lo = clamp_f64_or_3(0.1, 0.1, 1.0, 0.5);
        assert!((at_lo - 0.1).abs() < 1e-9);

        let inside = clamp_f64_or_3(0.94, 0.1, 1.0, 0.5);
        assert!((inside - 0.94).abs() < 1e-9);

        let fine = clamp_f64_or_3(0.9994, 0.1, 1.0, 0.5);
        assert!((fine - 0.999).abs() < 1e-9);
    }
}
