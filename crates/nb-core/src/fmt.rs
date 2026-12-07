//! Zero-`core::fmt::float` fixed-point formatters/parsers, `key=val` parser,
//! `json_escape()`, and `base64url` codec for compact `#nb=` URL hashes.

/// Format finite `f64` to 2 decimal places without `core::fmt::float`.
pub fn fmt_fixed2(v: f64) -> String {
    fmt_scaled(v, 100, 2)
}

/// Format finite `f64` to 3 decimal places without `core::fmt::float`.
pub fn fmt_fixed3(v: f64) -> String {
    fmt_scaled(v, 1000, 3)
}

/// Format finite `f64` to 4 decimal places without `core::fmt::float`.
pub fn fmt_fixed4(v: f64) -> String {
    fmt_scaled(v, 10_000, 4)
}

fn fmt_scaled(v: f64, scale: u64, width: usize) -> String {
    if !v.is_finite() {
        return "NaN".into();
    }
    let scaled = (v * (scale as f64)).round() as i64;
    let abs = scaled.unsigned_abs();
    let sign = if scaled < 0 { "-" } else { "" };
    format!("{sign}{}.{:0width$}", abs / scale, abs % scale)
}

fn strip_sign(raw: &str) -> Option<(bool, &str)> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let (neg, rest) = s.strip_prefix('-').map_or((false, s), |r| (true, r));
    (!rest.is_empty()).then_some((neg, rest))
}

/// Parse a decimal `i32` without `core::str::FromStr` float/locale overhead.
pub fn parse_i32_decimal(raw: &str) -> Option<i32> {
    let (neg, digits) = strip_sign(raw)?;
    let mut acc: i64 = 0;
    for b in digits.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add(i64::from(b - b'0'))?;
        if acc > i64::from(i32::MAX) + 1 {
            return None;
        }
    }
    i32::try_from(if neg { -acc } else { acc }).ok()
}

fn parse_digits_int(s: &str) -> Option<f64> {
    let mut acc = 0.0;
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc * 10.0 + f64::from(b - b'0');
    }
    Some(acc)
}

fn parse_digits_frac(s: &str) -> Option<f64> {
    let mut acc = 0.0;
    let mut div = 1.0;
    for b in s.bytes() {
        if !b.is_ascii_digit() {
            return None;
        }
        div *= 10.0;
        acc += f64::from(b - b'0') / div;
    }
    Some(acc)
}

/// Parse a decimal `f64` without `core::str::FromStr` (`dec2flt` tables).
pub fn parse_f64_decimal(raw: &str) -> Option<f64> {
    let (neg, rest) = strip_sign(raw)?;
    let (int_s, frac_s) = rest.split_once('.').unwrap_or((rest, ""));
    if int_s.is_empty() && frac_s.is_empty() {
        return None;
    }
    let val = parse_digits_int(int_s)? + parse_digits_frac(frac_s)?;
    Some(if neg { -val } else { val })
}

/// Parse newline- or semicolon-delimited `key=val` parameter specs.
pub fn parse_kv_pairs(spec: &str) -> Result<Vec<(String, String)>, String> {
    let mut out = Vec::new();
    for raw_line in spec.split(['\n', ';']) {
        let line = raw_line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let Some((k, v)) = line.split_once('=') else {
            return Err(format!("expected key=val, got '{line}'"));
        };
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() || val.is_empty() {
            return Err(format!("empty key or val in '{line}'"));
        }
        out.push((key.to_string(), val.to_string()));
    }
    Ok(out)
}

const JSON_ESCAPES: &[(char, &str)] = &[
    ('"', "\\\""),
    ('\\', "\\\\"),
    ('\n', "\\n"),
    ('\r', "\\r"),
    ('\t', "\\t"),
];

/// Escape a string for safe JSON string literal emission (RFC 8259).
pub fn json_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for ch in s.chars() {
        if let Some(&(_, esc)) = JSON_ESCAPES.iter().find(|&&(k, _)| k == ch) {
            out.push_str(esc);
        } else if (ch as u32) < 0x20 {
            out.push_str(&format!("\\u{:04x}", ch as u32));
        } else {
            out.push(ch);
        }
    }
    out
}

const B64_ENC: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// Encode bytes using unpadded RFC 4648 `base64url` (for `#nb=` URL hashes).
pub fn base64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let b0 = u32::from(chunk[0]);
        let b1 = u32::from(*chunk.get(1).unwrap_or(&0));
        let b2 = u32::from(*chunk.get(2).unwrap_or(&0));
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ENC[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_ENC[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ENC[((triple >> 6) & 0x3f) as usize] as char);
        }
        if chunk.len() > 2 {
            out.push(B64_ENC[(triple & 0x3f) as usize] as char);
        }
    }
    out
}

fn b64_val(b: u8) -> Option<u32> {
    B64_ENC.iter().position(|&c| c == b).map(|i| i as u32)
}

/// Decode unpadded `base64url` with strict allowlist validation (rejects any non-`base64url` char).
pub fn base64url_decode(s: &str) -> Option<Vec<u8>> {
    if s.len() > 2048 || s.len() % 4 == 1 {
        return None;
    }
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity((bytes.len() * 3) / 4);
    let mut i = 0;
    while i < bytes.len() {
        let v0 = b64_val(bytes[i])?;
        let v1 = b64_val(bytes[i + 1])?;
        out.push(((v0 << 2) | (v1 >> 4)) as u8);
        if i + 2 < bytes.len() {
            let v2 = b64_val(bytes[i + 2])?;
            out.push((((v1 & 0x0f) << 4) | (v2 >> 2)) as u8);
            if i + 3 < bytes.len() {
                let v3 = b64_val(bytes[i + 3])?;
                out.push((((v2 & 0x03) << 6) | v3) as u8);
            }
        }
        i += 4;
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fixed_point_format_and_parse_work() {
        assert_eq!(fmt_fixed2(-1.25), "-1.25");
        assert_eq!(fmt_fixed3(0.5), "0.500");
        assert_eq!(fmt_fixed4(f64::NAN), "NaN");

        assert_eq!(parse_i32_decimal(" -42 "), Some(-42));
        assert_eq!(parse_i32_decimal(""), None);
        assert_eq!(parse_i32_decimal("-"), None);
        assert_eq!(parse_i32_decimal("12a"), None);
        assert_eq!(parse_i32_decimal("999999999999"), None);

        assert!((parse_f64_decimal("-3.125").unwrap() + 3.125).abs() < 1e-9);
        assert_eq!(parse_f64_decimal(""), None);
        assert_eq!(parse_f64_decimal("."), None);
        assert_eq!(parse_f64_decimal("a.2"), None);
        assert_eq!(parse_f64_decimal("1.2.3"), None);
    }

    #[test]
    fn kv_json_and_base64url_roundtrip() {
        let pairs = parse_kv_pairs("# comment\na=1; b=2.5\n").expect("kv");
        assert_eq!(pairs.len(), 2);
        assert!(parse_kv_pairs("bad_line").is_err());
        assert!(parse_kv_pairs("=1").is_err());

        assert_eq!(
            json_escape("a\"b\\c\n\r\t\x01"),
            "a\\\"b\\\\c\\n\\r\\t\\u0001"
        );

        for msg in [
            b"" as &[u8],
            b"a",
            b"ab",
            b"abc",
            b"view=1;outlier_y3=12.74",
        ] {
            let enc = base64url_encode(msg);
            assert_eq!(base64url_decode(&enc).unwrap(), msg);
        }
        assert!(base64url_decode("a").is_none());
        assert!(base64url_decode("bad!").is_none());
        assert!(base64url_decode(&"A".repeat(2049)).is_none());
        // Exercise `-` and `_` decoding paths
        let raw = [0xfb_u8, 0xff, 0xbf];
        assert_eq!(base64url_decode(&base64url_encode(&raw)).unwrap(), raw);
    }
}
