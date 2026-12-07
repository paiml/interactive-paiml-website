//! PNG canvas screenshot analysis, SHA-256 frame hashing, and Base64 decoding.

use base64::engine::general_purpose::STANDARD;
use base64::Engine as _;
use png::{ColorType, Decoder, Transformations};
use sha2::{Digest, Sha256};
use std::collections::BTreeSet;
use std::io::Cursor;

/// Pixel diversity and hash analysis of a captured canvas PNG.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CanvasAnalysis {
    pub width: u32,
    pub height: u32,
    pub distinct_colors: usize,
    pub non_bg_pixels: usize,
    pub is_non_blank: bool,
    pub sha256: String,
}

/// Compute lowercase hex SHA-256 digest of `bytes`.
#[must_use]
pub fn sha256_hex(bytes: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    let digest = hasher.finalize();
    let mut out = String::with_capacity(64);
    for b in digest {
        use std::fmt::Write;
        let _ = write!(out, "{b:02x}");
    }
    out
}

/// Decode standard Base64 payload returned by CDP `Page.captureScreenshot`.
pub fn decode_base64(input: &str) -> Result<Vec<u8>, String> {
    STANDARD
        .decode(input.trim())
        .map_err(|e| format!("base64 decode failed: {e}"))
}

fn pixel_rgb(buf: &[u8], idx: usize, stride: usize) -> (u8, u8, u8) {
    if stride >= 3 {
        (buf[idx], buf[idx + 1], buf[idx + 2])
    } else {
        (buf[idx], buf[idx], buf[idx])
    }
}

/// Decode PNG bytes, measure RGB color diversity, and compute deterministic pixel SHA-256 hash.
pub fn analyze_png(png_bytes: &[u8]) -> Result<CanvasAnalysis, String> {
    let mut decoder = Decoder::new(Cursor::new(png_bytes));
    decoder.set_transformations(Transformations::EXPAND | Transformations::ALPHA);
    let mut reader = decoder
        .read_info()
        .map_err(|e| format!("invalid PNG header: {e}"))?;
    let mut buf = vec![0u8; reader.output_buffer_size()];
    let info = reader
        .next_frame(&mut buf)
        .map_err(|e| format!("invalid PNG frame: {e}"))?;
    let pixels = &buf[..info.buffer_size()];
    let stride = if info.color_type == ColorType::GrayscaleAlpha {
        2
    } else {
        4
    };
    let w = info.width;
    let h = info.height;
    let row_bytes = (w as usize) * stride;
    let bg = pixel_rgb(pixels, 0, stride);
    let mut distinct = BTreeSet::new();
    let mut non_bg = 0usize;
    for y in (0..h as usize).step_by(2) {
        for x in (0..w as usize).step_by(2) {
            let p = pixel_rgb(pixels, y * row_bytes + x * stride, stride);
            distinct.insert(p);
            let diff = u16::from(p.0.abs_diff(bg.0))
                + u16::from(p.1.abs_diff(bg.1))
                + u16::from(p.2.abs_diff(bg.2));
            if diff > 8 {
                non_bg += 1;
            }
        }
    }
    let sha256 = sha256_hex(pixels);
    let is_non_blank = w > 100 && h > 50 && distinct.len() >= 6 && non_bg >= 25;
    Ok(CanvasAnalysis {
        width: w,
        height: h,
        distinct_colors: distinct.len(),
        non_bg_pixels: non_bg,
        is_non_blank,
        sha256,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn encode_test_png(w: u32, h: u32, color_type: ColorType, data: &[u8]) -> Vec<u8> {
        let mut out = Vec::new();
        {
            let mut enc = png::Encoder::new(&mut out, w, h);
            enc.set_color(color_type);
            enc.set_depth(png::BitDepth::Eight);
            let mut writer = enc.write_header().unwrap();
            writer.write_image_data(data).unwrap();
        }
        out
    }

    #[test]
    fn decodes_base64_and_distinguishes_blank_vs_non_blank_pngs() {
        assert_eq!(decode_base64("YWJj").unwrap(), b"abc");
        assert!(decode_base64("!!!").is_err());

        // Blank 120x60 uniform PNG
        let blank_rgba = vec![10u8; 120 * 60 * 4];
        let blank_png = encode_test_png(120, 60, ColorType::Rgba, &blank_rgba);
        let a_blank = analyze_png(&blank_png).unwrap();
        assert!(!a_blank.is_non_blank);

        // Non-blank 120x60 PNG with 8 distinct bright stripes
        let mut rich_rgba = vec![0u8; 120 * 60 * 4];
        for y in 0..60 {
            for x in 0..120 {
                let idx = (y * 120 + x) * 4;
                if y < 20 {
                    let stripe = ((x / 2) % 8) as u8;
                    rich_rgba[idx] = 20 + stripe * 30;
                    rich_rgba[idx + 1] = 40 + stripe * 25;
                    rich_rgba[idx + 2] = 60 + stripe * 20;
                }
                rich_rgba[idx + 3] = 255;
            }
        }
        let rich_png = encode_test_png(120, 60, ColorType::Rgba, &rich_rgba);
        let a_rich = analyze_png(&rich_png).unwrap();
        assert!(a_rich.is_non_blank);
        assert_ne!(a_rich.sha256, a_blank.sha256);

        // Grayscale & RGB color types
        let gray_png = encode_test_png(4, 4, ColorType::Grayscale, &[128u8; 16]);
        assert!(!analyze_png(&gray_png).unwrap().is_non_blank);
        let ga_png = encode_test_png(4, 4, ColorType::GrayscaleAlpha, &[128u8; 32]);
        assert!(!analyze_png(&ga_png).unwrap().is_non_blank);
        let rgb_png = encode_test_png(4, 4, ColorType::Rgb, &[128u8; 48]);
        assert!(!analyze_png(&rgb_png).unwrap().is_non_blank);
        assert!(analyze_png(&rgb_png[..rgb_png.len() - 20]).is_err());

        assert!(analyze_png(b"not-a-png").is_err());
    }
}
