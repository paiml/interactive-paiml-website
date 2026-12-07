//! 256-entry OKLab-interpolated Viridis, Cividis, and symmetric RdBu LUTs
//! with explicit `NA` (`f32::NAN`) preservation (never clamping `NaN` to `0.0`).

/// Supported colorblind-safe palettes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaletteKind {
    Viridis,
    Cividis,
    RdBu,
}

/// Value-to-`[0, 1]` normalization scales with explicit `NA` handling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Scale {
    Linear { min: f32, max: f32 },
    RobustLinear { p2: f32, p98: f32 },
    Log1p { min: f32, max: f32 },
    Diverging { pivot: f32, half_span: f32 },
}

impl Scale {
    /// Normalize a finite value into `[0.0, 1.0]`.
    /// Returns `None` for `NaN` or `±Inf` so `NA` cells render with diagonal hatching.
    pub fn normalize(self, value: f32) -> Option<f32> {
        if !value.is_finite() {
            return None;
        }
        let t = match self {
            Self::Linear { min, max } => linear_norm(value, min, max),
            Self::RobustLinear { p2, p98 } => linear_norm(value, p2, p98),
            Self::Log1p { min, max } => {
                let lo = min.max(0.0).ln_1p();
                let hi = max.max(min.max(0.0)).ln_1p();
                linear_norm(value.max(0.0).ln_1p(), lo, hi)
            }
            Self::Diverging { pivot, half_span } => {
                let span = half_span.abs().max(1e-6);
                0.5 + 0.5 * ((value - pivot) / span)
            }
        };
        Some(t.clamp(0.0, 1.0))
    }
}

fn linear_norm(value: f32, min: f32, max: f32) -> f32 {
    let span = max - min;
    if span.abs() < 1e-9 {
        0.5
    } else {
        (value - min) / span
    }
}

/// Precomputed 256-entry RGBA lookup table interpolated in perceptual OKLab space.
#[derive(Debug, Clone)]
pub struct ColorLut {
    pub kind: PaletteKind,
    pub entries: [[u8; 4]; 256],
}

impl ColorLut {
    /// Build a 256-entry OKLab-interpolated LUT for the requested palette.
    pub fn build(kind: PaletteKind) -> Self {
        let stops: &[[u8; 3]] = match kind {
            PaletteKind::Viridis => &[
                [68, 1, 84],
                [59, 82, 139],
                [33, 145, 140],
                [94, 201, 98],
                [253, 231, 37],
            ],
            PaletteKind::Cividis => &[
                [0, 32, 76],
                [49, 73, 108],
                [108, 114, 118],
                [172, 161, 112],
                [253, 234, 69],
            ],
            PaletteKind::RdBu => &[
                [33, 102, 172],
                [103, 169, 207],
                [247, 247, 247],
                [239, 138, 98],
                [178, 24, 43],
            ],
        };
        let lab_stops: Vec<[f64; 3]> = stops.iter().map(|&rgb| srgb_to_oklab(rgb)).collect();
        let segs = (lab_stops.len() - 1) as f64;
        let mut entries = [[0u8; 4]; 256];
        for (i, slot) in entries.iter_mut().enumerate() {
            let pos = (i as f64 / 255.0) * segs;
            let idx = (pos.floor() as usize).min(lab_stops.len() - 2);
            let frac = pos - idx as f64;
            let a = lab_stops[idx];
            let b = lab_stops[idx + 1];
            let lab = [
                a[0] + (b[0] - a[0]) * frac,
                a[1] + (b[1] - a[1]) * frac,
                a[2] + (b[2] - a[2]) * frac,
            ];
            let rgb = oklab_to_srgb(lab);
            *slot = [rgb[0], rgb[1], rgb[2], 255];
        }
        Self { kind, entries }
    }

    /// Sample an RGBA color for a normalized `t` in `[0, 1]`, preserving `None` for `NA`.
    pub fn sample(&self, t: Option<f32>) -> Option<[u8; 4]> {
        let t = t?;
        let idx = ((t.clamp(0.0, 1.0) * 255.0).round() as usize).min(255);
        Some(self.entries[idx])
    }

    /// Convenience helper combining `Scale::normalize` and `ColorLut::sample`.
    pub fn map_value(&self, scale: Scale, value: f32) -> Option<[u8; 4]> {
        self.sample(scale.normalize(value))
    }
}

fn srgb_u8_to_linear(c: u8) -> f64 {
    let x = f64::from(c) / 255.0;
    if x <= 0.04045 {
        x / 12.92
    } else {
        ((x + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb_u8(x: f64) -> u8 {
    let x = x.clamp(0.0, 1.0);
    let s = if x <= 0.003_130_8 {
        12.92 * x
    } else {
        1.055 * x.powf(1.0 / 2.4) - 0.055
    };
    (s.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn srgb_to_oklab(rgb: [u8; 3]) -> [f64; 3] {
    let r = srgb_u8_to_linear(rgb[0]);
    let g = srgb_u8_to_linear(rgb[1]);
    let b = srgb_u8_to_linear(rgb[2]);

    let l = (0.412_221_470_8 * r + 0.536_332_536_3 * g + 0.051_445_992_9 * b).cbrt();
    let m = (0.211_903_498_2 * r + 0.680_699_545_1 * g + 0.107_396_956_6 * b).cbrt();
    let s = (0.088_302_461_9 * r + 0.281_718_837_6 * g + 0.629_978_700_5 * b).cbrt();

    [
        0.210_454_255_3 * l + 0.793_617_785_0 * m - 0.004_072_046_8 * s,
        1.977_998_495_1 * l - 2.428_592_205_0 * m + 0.450_593_709_9 * s,
        0.025_904_037_1 * l + 0.782_771_766_2 * m - 0.808_675_766_0 * s,
    ]
}

fn oklab_to_srgb(lab: [f64; 3]) -> [u8; 3] {
    let l_ = lab[0] + 0.396_337_777_4 * lab[1] + 0.215_803_757_3 * lab[2];
    let m_ = lab[0] - 0.105_561_345_8 * lab[1] - 0.063_854_172_8 * lab[2];
    let s_ = lab[0] - 0.089_484_177_5 * lab[1] - 1.291_485_548_0 * lab[2];

    let l = l_ * l_ * l_;
    let m = m_ * m_ * m_;
    let s = s_ * s_ * s_;

    let r = 4.076_741_662_1 * l - 3.307_711_591_3 * m + 0.230_969_929_2 * s;
    let g = -1.268_438_004_6 * l + 2.609_757_401_1 * m - 0.341_319_396_5 * s;
    let b = -0.004_196_086_3 * l - 0.703_418_614_7 * m + 1.707_614_701_0 * s;

    [
        linear_to_srgb_u8(r),
        linear_to_srgb_u8(g),
        linear_to_srgb_u8(b),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_preserves_nan_and_inf_as_none() {
        let scales = [
            Scale::Linear {
                min: 0.0,
                max: 100.0,
            },
            Scale::RobustLinear {
                p2: 10.0,
                p98: 90.0,
            },
            Scale::Log1p {
                min: 0.0,
                max: 1000.0,
            },
            Scale::Diverging {
                pivot: 0.0,
                half_span: 2.5,
            },
        ];
        for s in scales {
            assert_eq!(s.normalize(f32::NAN), None);
            assert_eq!(s.normalize(f32::INFINITY), None);
            assert_eq!(s.normalize(f32::NEG_INFINITY), None);
        }
        // Degenerate zero-span returns 0.5
        assert_eq!(
            Scale::Linear { min: 5.0, max: 5.0 }.normalize(5.0),
            Some(0.5)
        );
        // Diverging pivot maps to exact 0.5
        let div = Scale::Diverging {
            pivot: 0.0,
            half_span: 2.0,
        };
        assert_eq!(div.normalize(0.0), Some(0.5));
        assert_eq!(div.normalize(-2.0), Some(0.0));
        assert_eq!(div.normalize(2.0), Some(1.0));
        // Log1p preserves 0.0 as valid 0.0, distinct from NA
        let log = Scale::Log1p {
            min: 0.0,
            max: 100.0,
        };
        assert_eq!(log.normalize(0.0), Some(0.0));
        assert!(log.normalize(10.0).expect("valid") > 0.4);
    }

    #[test]
    fn oklab_luts_build_and_sample_cleanly() {
        for kind in [
            PaletteKind::Viridis,
            PaletteKind::Cividis,
            PaletteKind::RdBu,
        ] {
            let lut = ColorLut::build(kind);
            assert_eq!(lut.kind, kind);
            assert_eq!(lut.sample(None), None);
            let lo = lut.sample(Some(0.0)).expect("lo");
            let mid = lut.sample(Some(0.5)).expect("mid");
            let hi = lut.sample(Some(1.0)).expect("hi");
            assert_eq!(lo[3], 255);
            assert_eq!(mid[3], 255);
            assert_eq!(hi[3], 255);
            assert_ne!(lo, hi);
        }
        // RdBu midpoint is near neutral white [247, 247, 247]
        let rdbu = ColorLut::build(PaletteKind::RdBu);
        let neutral = rdbu
            .map_value(
                Scale::Diverging {
                    pivot: 0.0,
                    half_span: 2.0,
                },
                0.0,
            )
            .expect("neutral");
        assert!(neutral[0] > 235 && neutral[1] > 235 && neutral[2] > 235);
        assert_eq!(
            rdbu.map_value(
                Scale::Diverging {
                    pivot: 0.0,
                    half_span: 2.0,
                },
                f32::NAN
            ),
            None
        );
        // Exercise low-luminance sRGB branch
        assert_eq!(linear_to_srgb_u8(0.001), 3);
    }
}
