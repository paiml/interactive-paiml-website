//! Hermetic build script: precomputes a 64-entry OKLCh perceptual color LUT at compile time
//! so WASM bundles never execute runtime `cbrt`/`sin`/`cos`/`powf` for continuous color scales.

use std::env;
use std::fs;
use std::path::Path;

fn srgb_encode(c: f64) -> u8 {
    let clamped = c.clamp(0.0, 1.0);
    let enc = if clamped <= 0.003_130_8 {
        12.92 * clamped
    } else {
        1.055 * clamped.powf(1.0 / 2.4) - 0.055
    };
    (enc * 255.0).round().clamp(0.0, 255.0) as u8
}

fn oklch_to_rgb(l: f64, c: f64, h_deg: f64) -> [u8; 3] {
    let h_rad = h_deg.to_radians();
    let a = c * h_rad.cos();
    let b = c * h_rad.sin();

    let l_ = l + 0.396_337_777_4 * a + 0.215_803_757_3 * b;
    let m_ = l - 0.105_561_345_8 * a - 0.063_854_172_8 * b;
    let s_ = l - 0.089_484_177_5 * a - 1.291_485_548_0 * b;

    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;

    let r = 4.076_741_662_1 * l3 - 3.307_711_591_3 * m3 + 0.230_969_929_2 * s3;
    let g = -1.268_438_004_6 * l3 + 2.609_757_401_1 * m3 - 0.341_319_396_5 * s3;
    let bl = -0.004_196_086_3 * l3 - 0.703_418_614_7 * m3 + 1.707_614_701_0 * s3;

    [srgb_encode(r), srgb_encode(g), srgb_encode(bl)]
}

fn main() {
    println!("cargo:rerun-if-changed=build.rs");
    let out_dir = env::var("OUT_DIR").expect("OUT_DIR");
    let mut src = String::from(
        "/// Precomputed 64-entry OKLCh perceptual ramp (obsidian -> teal -> amber-gold).\n",
    );
    src.push_str("pub const OKLCH_LUT: [[u8; 3]; 64] = [\n");
    for i in 0..64 {
        let t = i as f64 / 63.0;
        let l = 0.22 + 0.63 * t;
        let c = 0.05 + 0.12 * (4.0 * t * (1.0 - t)).max(0.25);
        let h = 250.0 - 175.0 * t;
        let [r, g, b] = oklch_to_rgb(l, c, h);
        src.push_str(&format!("    [{r}, {g}, {b}],\n"));
    }
    src.push_str("];\n");
    fs::write(Path::new(&out_dir).join("oklch_lut.rs"), src).expect("write oklch_lut.rs");
}
