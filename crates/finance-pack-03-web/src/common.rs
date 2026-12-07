//! Shared simulation primitives: presets, zero-table formatters/parsers, kv parser, base64url, colors, HiDPI sizing.

pub const ARENA_W: f64 = 640.0;
pub const ARENA_H: f64 = 360.0;

/// Supported presets in `finance-pack-03`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SimPreset {
    YieldCurveTreasurySpreads,
    CompoundInterestRule72,
}

impl SimPreset {
    pub fn from_attr(s: &str) -> Option<Self> {
        match s.trim() {
            "yield_curve_treasury_spreads" | "yield-curve-treasury-spreads" => {
                Some(Self::YieldCurveTreasurySpreads)
            }
            "compound_interest_rule_of_72" | "compound-interest-rule-of-72" => {
                Some(Self::CompoundInterestRule72)
            }
            _ => None,
        }
    }

    pub fn hud_title(self) -> &'static str {
        match self {
            Self::YieldCurveTreasurySpreads => "US TREASURY YIELD CURVE & 10Y-2Y SPREADS (F05)",
            Self::CompoundInterestRule72 => {
                "COMPOUND INTEREST, CONTINUOUS LIMIT & RULE OF 72 (F06)"
            }
        }
    }
}

/// Verify a numeric contract predicate, returning `Err(msg)` on failure.
pub fn check_tol(ok: bool, msg: &'static str) -> Result<(), String> {
    if ok {
        Ok(())
    } else {
        Err(msg.to_string())
    }
}

/// Check `v.is_finite() && v > lo && v <= hi`.
pub fn in_open_closed(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && v > lo && v <= hi
}

/// Check `v.is_finite() && v >= lo && v <= hi`.
pub fn in_closed(v: f64, lo: f64, hi: f64) -> bool {
    v.is_finite() && v >= lo && v <= hi
}

/// Reject any parsed spec key not listed in `allowed`.
pub fn reject_unknown_keys(pairs: &[(String, String)], allowed: &[&str]) -> Result<(), String> {
    for (key, _) in pairs {
        if !allowed.contains(&key.as_str()) {
            return Err(format!("unknown key '{key}'"));
        }
    }
    Ok(())
}

/// Look up a required parsed `i32` field from parsed key-value pairs.
pub fn req_i32(pairs: &[(String, String)], key: &str) -> Result<i32, String> {
    pairs
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| parse_i32_decimal(v))
        .ok_or_else(|| format!("missing/invalid {key}"))
}

/// Look up a required parsed `f64` field from parsed key-value pairs.
pub fn req_f64(pairs: &[(String, String)], key: &str) -> Result<f64, String> {
    pairs
        .iter()
        .rev()
        .find(|(k, _)| k == key)
        .and_then(|(_, v)| parse_f64_decimal(v))
        .ok_or_else(|| format!("missing/invalid {key}"))
}

/// Format finite `f64` to 2 decimal places without pulling `core::fmt::float`.
pub fn fmt_fixed2(val: f64) -> String {
    if !val.is_finite() {
        return "NaN".into();
    }
    let v = (val * 100.0).round() as i64;
    let a = v.unsigned_abs();
    let sign = if v < 0 { "-" } else { "" };
    format!("{sign}{}.{:02}", a / 100, a % 100)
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

/// Quantize a finite `f64` to 4 decimal places.
pub fn quantize_4(v: f64) -> f64 {
    (v * 10000.0).round() / 10000.0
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
            SimPreset::from_attr("yield_curve_treasury_spreads"),
            Some(SimPreset::YieldCurveTreasurySpreads)
        );
        assert_eq!(
            SimPreset::from_attr("yield-curve-treasury-spreads"),
            Some(SimPreset::YieldCurveTreasurySpreads)
        );
        assert_eq!(
            SimPreset::from_attr("compound_interest_rule_of_72"),
            Some(SimPreset::CompoundInterestRule72)
        );
        assert_eq!(
            SimPreset::from_attr("compound-interest-rule-of-72"),
            Some(SimPreset::CompoundInterestRule72)
        );
        assert_eq!(SimPreset::from_attr("other"), None);
        assert!(SimPreset::YieldCurveTreasurySpreads
            .hud_title()
            .contains("F05"));
        assert!(SimPreset::CompoundInterestRule72
            .hud_title()
            .contains("F06"));

        assert!(check_tol(true, "ok").is_ok());
        assert!(check_tol(false, "bad").is_err());
        assert!(in_open_closed(1.0, 0.0, 2.0));
        assert!(!in_open_closed(0.0, 0.0, 2.0));
        assert!(in_closed(0.0, 0.0, 2.0));
        assert_eq!(fmt_fixed2(-12.345), "-12.35");
        assert_eq!(fmt_fixed2(f64::NAN), "NaN");
        assert_eq!(fmt_fixed3(-0.125), "-0.125");
        assert_eq!(fmt_fixed3(f64::NAN), "NaN");
        assert_eq!(fmt_fixed4(2.175), "2.1750");
        assert_eq!(fmt_fixed4(-1.0), "-1.0000");
        assert_eq!(fmt_fixed4(f64::INFINITY), "NaN");
        assert_eq!(quantize_4(0.12346), 0.1235);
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

        assert_eq!(parse_i32_decimal("2023"), Some(2023));
        assert_eq!(parse_i32_decimal("-12"), Some(-12));
        assert_eq!(parse_i32_decimal("+8"), Some(8));
        assert_eq!(parse_i32_decimal(""), None);
        assert_eq!(parse_i32_decimal("-"), None);
        assert_eq!(parse_i32_decimal("3.5"), None);
        assert_eq!(parse_i32_decimal("9999999999999"), None);

        let kv = parse_kv_pairs("# hdr\n\nyear=2023\nlambda=1.6000\n").unwrap();
        assert_eq!(kv.len(), 2);
        assert!(reject_unknown_keys(&kv, &["year", "lambda"]).is_ok());
        assert!(reject_unknown_keys(&kv, &["year"]).is_err());
        assert!(parse_kv_pairs("bad").is_err());
        assert!(parse_kv_pairs("=1").is_err());
        assert!(parse_kv_pairs("k=").is_err());
        assert!(parse_kv_pairs("k=1\nk=2").is_err());
        assert!(req_i32(&[], "missing").is_err());
        assert!(req_f64(&[], "missing").is_err());

        for s in [
            b"" as &[u8],
            b"a",
            b"ab",
            b"abc",
            b"\xfb\xff",
            b"year=2023\n",
        ] {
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
