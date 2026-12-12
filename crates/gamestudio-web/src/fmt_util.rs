//! Zero-dependency manual byte, integer, float, and JSON formatters.
//! Keeps `core::fmt` float formatting tables out of the `wasm32` binary.

/// Append an unsigned 32-bit decimal integer to `out`.
pub fn push_u32(out: &mut String, mut val: u32) {
    if val == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 10];
    let mut i = 0;
    while val > 0 {
        buf[i] = b'0' + (val % 10) as u8;
        val /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        out.push(buf[i] as char);
    }
}

/// Append an unsigned 64-bit decimal integer to `out`.
pub fn push_u64(out: &mut String, mut val: u64) {
    if val == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0u8; 20];
    let mut i = 0;
    while val > 0 {
        buf[i] = b'0' + (val % 10) as u8;
        val /= 10;
        i += 1;
    }
    while i > 0 {
        i -= 1;
        out.push(buf[i] as char);
    }
}

/// Append a fixed-precision float with `decimals` digits (`1..=4`) without `core::fmt`.
pub fn push_f32_fixed(out: &mut String, val: f32, decimals: u8) {
    if !val.is_finite() {
        out.push_str("0.0");
        return;
    }
    let d = decimals.clamp(1, 4);
    let scale = match d {
        1 => 10.0_f64,
        2 => 100.0_f64,
        3 => 1000.0_f64,
        _ => 10000.0_f64,
    };
    let scaled = (f64::from(val) * scale).round();
    if scaled < 0.0 {
        out.push('-');
    }
    let mag = scaled.abs() as u64;
    let div = scale as u64;
    let int_part = (mag / div) as u32;
    let frac_part = (mag % div) as u32;
    push_u32(out, int_part);
    out.push('.');
    let mut pow = (div / 10) as u32;
    while pow > 0 {
        out.push((b'0' + ((frac_part / pow) % 10) as u8) as char);
        pow /= 10;
    }
}

/// Append a JSON-escaped double-quoted string to `out`.
pub fn push_json_str(out: &mut String, s: &str) {
    out.push('"');
    for b in s.bytes() {
        match b {
            b'"' => out.push_str("\\\""),
            b'\\' => out.push_str("\\\\"),
            b'\n' => out.push_str("\\n"),
            b'\r' => out.push_str("\\r"),
            b'\t' => out.push_str("\\t"),
            0..=0x1f => out.push(' '),
            _ => out.push(b as char),
        }
    }
    out.push('"');
}

/// Parse a simple decimal integer `0..=255` without `core::str::FromStr` bloat.
pub fn parse_u8_simple(s: &str) -> Option<u8> {
    let t = s.trim().as_bytes();
    if t.is_empty() {
        return None;
    }
    let mut acc = 0u16;
    for &b in t {
        if !b.is_ascii_digit() {
            return None;
        }
        acc = acc * 10 + u16::from(b - b'0');
        if acc > 255 {
            return None;
        }
    }
    Some(acc as u8)
}

/// Parse a simple decimal float (`[-+]?[0-9]+(\.[0-9]+)?`) without `core::num::dec2flt`.
pub fn parse_f32_simple(s: &str) -> Option<f32> {
    let mut bytes = s.trim().as_bytes();
    if bytes.is_empty() {
        return None;
    }
    let sign = if bytes[0] == b'-' {
        bytes = &bytes[1..];
        -1.0f64
    } else if bytes[0] == b'+' {
        bytes = &bytes[1..];
        1.0f64
    } else {
        1.0f64
    };
    if bytes.is_empty() {
        return None;
    }
    let mut val = 0.0f64;
    let mut frac = 0.1f64;
    let mut seen_dot = false;
    let mut seen_digit = false;
    for &b in bytes {
        if b == b'.' && !seen_dot {
            seen_dot = true;
        } else if b.is_ascii_digit() {
            seen_digit = true;
            let d = f64::from(b - b'0');
            if seen_dot {
                val += d * frac;
                frac *= 0.1;
            } else {
                val = val * 10.0 + d;
            }
        } else {
            return None;
        }
    }
    seen_digit.then_some((sign * val) as f32)
}

/// Encode bytes as lowercase hexadecimal string.
pub fn hex_encode(bytes: &[u8]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(bytes.len() * 2);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_ints_floats_json_and_hex() {
        let mut s = String::new();
        push_u32(&mut s, 0);
        s.push(',');
        push_u32(&mut s, 4207);
        s.push(',');
        push_u64(&mut s, 0);
        s.push(',');
        push_u64(&mut s, 202_691);
        assert_eq!(s, "0,4207,0,202691");

        let mut f = String::new();
        push_f32_fixed(&mut f, f32::NAN, 2);
        f.push('|');
        push_f32_fixed(&mut f, -3.456, 2);
        f.push('|');
        push_f32_fixed(&mut f, 1.05, 3);
        f.push('|');
        push_f32_fixed(&mut f, 0.25, 1);
        f.push('|');
        push_f32_fixed(&mut f, 2.5, 4);
        assert_eq!(f, "0.0|-3.46|1.050|0.3|2.5000");

        let mut j = String::new();
        push_json_str(&mut j, "a\"b\\c\n\r\t\x01d");
        assert_eq!(j, "\"a\\\"b\\\\c\\n\\r\\t d\"");
        assert_eq!(hex_encode(&[0x0f, 0xa5]), "0fa5");
        assert_eq!(parse_u8_simple(" 42 "), Some(42));
        assert_eq!(parse_u8_simple(""), None);
        assert_eq!(parse_u8_simple("300"), None);
        assert_eq!(parse_u8_simple("x"), None);
        assert_eq!(parse_f32_simple("1.25"), Some(1.25));
        assert_eq!(parse_f32_simple("-2"), Some(-2.0));
        assert_eq!(parse_f32_simple("+0.5"), Some(0.5));
        assert_eq!(parse_f32_simple(""), None);
        assert_eq!(parse_f32_simple("-"), None);
        assert_eq!(parse_f32_simple("1.2.3"), None);
    }
}

#[cfg(test)]
mod parse_u8_upper_bound_pins {
    use super::*;

    #[test]
    fn parse_u8_simple_pins_upper_boundary() {
        assert_eq!(parse_u8_simple("255"), Some(255));
        assert_eq!(parse_u8_simple("256"), None);
        assert_eq!(parse_u8_simple("243"), Some(243));
        assert_eq!(parse_u8_simple("268"), None);
    }
}

#[cfg(test)]
mod push_f32_fixed_decimals_floor_pins {
    use super::*;

    #[test]
    fn push_f32_fixed_decimals_zero_floor_and_round_half_away() {
        // decimals 0 clamps to 1: 2.25 * 10 = 22.5, round() gives 23 (away from zero).
        let mut low = String::new();
        push_f32_fixed(&mut low, 2.25, 0);
        assert_eq!(low, "2.3");
        // decimals 9 gives "1.5000". The upper clamp is not observable: 4 and 9 both hit the
        // `_ => 10000.0` arm, so this case does not pin the ceiling clamp.
        let mut high = String::new();
        push_f32_fixed(&mut high, 1.5, 9);
        assert_eq!(high, "1.5000");
    }
}
