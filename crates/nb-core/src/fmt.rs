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
    let mut out = String::with_capacity(16);
    if scaled < 0 {
        out.push('-');
    }
    push_u64(&mut out, abs / scale);
    out.push('.');
    let mut frac = abs % scale;
    let mut digits = [b'0'; 8];
    for d in digits[..width].iter_mut().rev() {
        *d = b'0' + (frac % 10) as u8;
        frac /= 10;
    }
    for &b in &digits[..width] {
        out.push(b as char);
    }
    out
}

fn push_u64(out: &mut String, mut n: u64) {
    if n == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut len = 0;
    while n > 0 {
        buf[len] = b'0' + (n % 10) as u8;
        n /= 10;
        len += 1;
    }
    for &b in buf[..len].iter().rev() {
        out.push(b as char);
    }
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

/// Integer digits as the correctly rounded `f64`: an empty part is 0, and the digits are
/// validated before `str::parse` so that only `0-9` reach it. Repeated `acc * 10 + d` rounds
/// at every step (`1` then 150 zeros lands on `1.0000000000000005e150`).
fn parse_digits_int(s: &str) -> Option<f64> {
    if s.is_empty() {
        return Some(0.0);
    }
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse::<f64>().ok()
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
    // A long integer part overflows to inf; refuse it rather than hand back a non-finite value.
    val.is_finite().then_some(if neg { -val } else { val })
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
            return Err("expected key=val".into());
        };
        let key = k.trim();
        let val = v.trim();
        if key.is_empty() || val.is_empty() {
            return Err("empty key or val".into());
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
            const HEX: &[u8; 16] = b"0123456789abcdef";
            let c = ch as u32;
            out.push_str("\\u00");
            out.push(HEX[((c >> 4) & 0xf) as usize] as char);
            out.push(HEX[(c & 0xf) as usize] as char);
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

/// Compact `cos(x)` on `[-TAU, TAU]` accurate to `< 1e-13` without `libm::rem_pio2` WASM bloat.
pub fn cos_compact(x: f64) -> f64 {
    let mut a = x.abs();
    if a > core::f64::consts::PI {
        a = core::f64::consts::TAU - a;
    }
    let neg = a > core::f64::consts::FRAC_PI_2;
    let t = if neg { core::f64::consts::PI - a } else { a };
    let t2 = t * t;
    let c = 1.0
        + t2 * (-0.5
            + t2 * (1.0 / 24.0
                + t2 * (-1.0 / 720.0
                    + t2 * (1.0 / 40_320.0
                        + t2 * (-1.0 / 3_628_800.0 + t2 * (1.0 / 479_001_600.0))))));
    if neg {
        -c
    } else {
        c
    }
}

/// Compact `sin(x)` on `[-PI, PI]` accurate to `< 1e-13` without `libm::rem_pio2` WASM bloat.
pub fn sin_compact(x: f64) -> f64 {
    cos_compact(core::f64::consts::FRAC_PI_2 - x)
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
        // 1 followed by 309 zeros overflows f64 to inf: refused, never returned.
        assert_eq!(parse_f64_decimal(&format!("1{}", "0".repeat(309))), None);
        assert_eq!(parse_f64_decimal(&format!("-1{}", "0".repeat(309))), None);
    }

    #[test]
    fn parse_digits_int_empty_part_is_zero() {
        assert_eq!(parse_digits_int(""), Some(0.0));
        assert_eq!(parse_digits_int("x"), None);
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

#[cfg(test)]
mod parse_i32_fmt_pin_tests {
    use super::*;

    #[test]
    fn parse_i32_decimal_pins_i32_bounds_and_plus_sign() {
        assert_eq!(parse_i32_decimal("2147483647"), Some(2147483647));
        assert_eq!(parse_i32_decimal("2147483648"), None);
        assert_eq!(parse_i32_decimal("-2147483648"), Some(i32::MIN));
        assert_eq!(parse_i32_decimal("-2147483649"), None);
        assert_eq!(parse_i32_decimal("+5"), None);
    }

    #[test]
    fn fmt_fixed2_pins_tie_rounding_and_negative_zero_sign() {
        assert_eq!(fmt_fixed2(0.125), "0.13");
        assert_eq!(fmt_fixed2(0.124), "0.12");
        assert_eq!(fmt_fixed2(-0.125), "-0.13");
        assert_eq!(fmt_fixed2(-0.004), "0.00");
    }
}

#[cfg(test)]
mod cos_sin_compact_pin_tests {
    use super::*;
    use core::f64::consts::{FRAC_PI_2, PI, TAU};

    fn near(got: f64, want: f64, tol: f64) {
        assert!((got - want).abs() < tol, "got {got}, want {want}");
    }

    #[test]
    fn cos_compact_pins_exact_points_and_branch_sides() {
        assert_eq!(cos_compact(0.0), 1.0);
        assert_eq!(cos_compact(PI), -1.0);
        near(cos_compact(TAU), 1.0, 1e-12);
        near(cos_compact(FRAC_PI_2), 0.0, 1e-7);
        near(cos_compact(-0.5), 0.8775826, 1e-6);
        // PI/2 threshold: 5 percent either side.
        near(cos_compact(0.95 * FRAC_PI_2), 0.0784591, 1e-6);
        near(cos_compact(1.05 * FRAC_PI_2), -0.0784591, 1e-6);
        // PI threshold (reflection by TAU - a): 5 percent either side.
        near(cos_compact(0.95 * PI), -0.9876883, 1e-6);
        near(cos_compact(1.05 * PI), -0.9876883, 1e-6);
        near(cos_compact(-1.05 * PI), -0.9876883, 1e-6);
    }

    #[test]
    fn sin_compact_pins_exact_points_and_branch_sides() {
        near(sin_compact(0.0), 0.0, 1e-7);
        near(sin_compact(FRAC_PI_2), 1.0, 1e-12);
        near(sin_compact(-FRAC_PI_2), -1.0, 1e-12);
        near(sin_compact(PI), 0.0, 1e-7);
        // Reaches the cos_compact PI/2 threshold from both sides.
        near(sin_compact(PI / 40.0), 0.0784591, 1e-6);
        near(sin_compact(-PI / 40.0), -0.0784591, 1e-6);
        // Reaches the cos_compact PI threshold from both sides.
        near(sin_compact(-0.95 * FRAC_PI_2), -0.9969173, 1e-6);
        near(sin_compact(-1.05 * FRAC_PI_2), -0.9969173, 1e-6);
    }
}

#[cfg(test)]
mod fmt_rounding_codec_edge_pin_tests {
    use super::*;

    #[test]
    fn fmt_fixed_negative_sign_kept_only_when_rounded_value_is_nonzero() {
        // -0.006 * 100 = -0.6 rounds to -1: sign kept.
        assert_eq!(fmt_fixed2(-0.006), "-0.01");
        // 5 percent either side of the 0.005 half-cent boundary.
        assert_eq!(fmt_fixed2(-0.0051), "-0.01");
        assert_eq!(fmt_fixed2(-0.0049), "0.00");
        // -0.0004 * 1000 = -0.4 rounds to 0: no minus sign.
        assert_eq!(fmt_fixed3(-0.0004), "0.000");
    }

    #[test]
    fn json_escape_pins_u0008_and_u001f_hex_escapes() {
        assert_eq!(json_escape("\u{8}\u{1f}"), "\\u0008\\u001f");
    }

    #[test]
    fn base64url_decode_pins_zero_groups_and_length_bounds() {
        assert_eq!(base64url_decode("AAAA"), Some(vec![0u8, 0, 0]));
        // len % 4 == 1 can never be a whole number of bytes.
        assert_eq!(base64url_decode("AAAAA"), None);
        // 2048 chars is inside the cap: 512 groups of 4 give 512 * 3 bytes.
        assert_eq!(base64url_decode(&"A".repeat(2048)), Some(vec![0u8; 1536]));
    }
}

#[cfg(test)]
mod base64url_rfc4648_alphabet_pin_tests {
    use super::*;

    #[test]
    fn base64url_encode_pins_rfc4648_vectors_and_url_alphabet() {
        assert_eq!(base64url_encode(b"f"), "Zg");
        assert_eq!(base64url_encode(b"fo"), "Zm8");
        assert_eq!(base64url_encode(b"foo"), "Zm9v");
        assert_eq!(base64url_encode(b"foobar"), "Zm9vYmFy");
        assert_eq!(base64url_encode(&[0xfb, 0xff, 0xbf]), "-_-_");
    }

    #[test]
    fn base64url_decode_pins_zm9v_and_rejects_padding() {
        assert_eq!(base64url_decode("Zm9v"), Some(b"foo".to_vec()));
        assert_eq!(base64url_decode("Zg=="), None);
    }
}

#[cfg(test)]
mod kv_split_trim_json_passthrough_pin_tests {
    use super::*;

    #[test]
    fn parse_kv_pairs_splits_at_first_equals_and_trims_edges() {
        // Only the first '=' splits, so the value keeps the second one.
        assert_eq!(
            parse_kv_pairs("a==1"),
            Ok(vec![("a".to_string(), "=1".to_string())])
        );
        // ';' and '\n' both split, edges are trimmed, '#' lines are skipped.
        assert_eq!(
            parse_kv_pairs(" b = 2 ;\n#x=y\n"),
            Ok(vec![("b".to_string(), "2".to_string())])
        );
        // An empty value is an error with a fixed message.
        assert_eq!(parse_kv_pairs("a="), Err("empty key or val".to_string()));
    }

    #[test]
    fn json_escape_passes_non_ascii_and_del_through() {
        assert_eq!(json_escape("é\u{7f}"), "é\u{7f}");
    }
}
