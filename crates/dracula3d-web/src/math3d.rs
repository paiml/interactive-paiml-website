//! Pure-Rust 3D right-handed view/projection math, camera-space near-plane
//! clipping, dynamic CSS palette resolution, and compact telemetry formatting.

/// Minimum supported `HiDPI` device pixel ratio.
pub const MIN_DPR: f64 = 1.0;

/// Maximum supported `HiDPI` device pixel ratio.
pub const MAX_DPR: f64 = 2.0;

/// Perspective near plane distance (`Contract 4`).
pub const NEAR_PLANE: f32 = 0.25;

/// Perspective far plane distance (`Contract 4`).
pub const FAR_PLANE: f32 = 80.0;

/// Edge depth bias applied in clip space (`z_clip - EDGE_BIAS * w_clip`) to avoid Z-fighting.
pub const EDGE_BIAS: f32 = 1e-3;

/// Floats per vertex (`x_clip, y_clip, z_clip, w_clip, r, g, b, a`).
pub const VERTEX_FLOATS: usize = 8;

/// Branchless panic-free `f32` clamp into `[lo, hi]` (avoids pulling `core::fmt` float debug into WASM).
#[must_use]
pub fn clamp_f32(v: f32, lo: f32, hi: f32) -> f32 {
    if !v.is_finite() || v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Branchless panic-free `f64` clamp into `[lo, hi]`.
#[must_use]
pub fn clamp_f64(v: f64, lo: f64, hi: f64) -> f64 {
    if !v.is_finite() || v < lo {
        lo
    } else if v > hi {
        hi
    } else {
        v
    }
}

/// Clamp `devicePixelRatio` into `[1.0, 2.0]`, guarding non-finite inputs.
#[must_use]
pub fn capped_dpr(dpr: f64) -> f64 {
    clamp_f64(dpr, MIN_DPR, MAX_DPR)
}

/// Compute bounded physical canvas `(width, height, dpr_scale)` from a CSS rect and `dpr`.
#[must_use]
pub fn bounded_canvas_dims(rect_w: f64, rect_h: f64, dpr: f64) -> (u32, u32, f64) {
    let scale = capped_dpr(dpr);
    let rw = if rect_w.is_finite() && rect_w > 0.0 {
        rect_w
    } else {
        640.0
    };
    let rh = if rect_h.is_finite() && rect_h > 0.0 {
        rect_h
    } else {
        360.0
    };
    let w = clamp_f64((rw * scale).round(), 1.0, 4096.0) as u32;
    let h = clamp_f64((rh * scale).round(), 1.0, 4096.0) as u32;
    (w, h, scale)
}

/// Dynamic site palette resolved at mount time via `getComputedStyle`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Palette {
    pub bg: [f32; 3],
    pub grid: [f32; 3],
    pub accent: [f32; 3],
    pub green: [f32; 3],
    pub blue: [f32; 3],
    pub coral: [f32; 3],
    pub ink: [f32; 3],
}

impl Default for Palette {
    fn default() -> Self {
        Self {
            bg: [0.039, 0.039, 0.039],
            grid: [0.180, 0.169, 0.141],
            accent: [1.0, 0.690, 0.0],
            green: [0.420, 0.851, 0.408],
            blue: [0.486, 0.769, 1.0],
            coral: [1.0, 0.365, 0.231],
            ink: [0.922, 0.906, 0.867],
        }
    }
}

impl Palette {
    /// Update slot `0..=6` (`bg, grid, accent, green, blue, coral, ink`) from a CSS color string.
    pub fn apply_css_slot(&mut self, slot: usize, raw: &str) -> bool {
        let Some(rgb) = parse_css_color(raw) else {
            return false;
        };
        let mut slots = [
            &mut self.bg,
            &mut self.grid,
            &mut self.accent,
            &mut self.green,
            &mut self.blue,
            &mut self.coral,
            &mut self.ink,
        ];
        let Some(target) = slots.get_mut(slot) else {
            return false;
        };
        **target = rgb;
        true
    }
}

/// Format normalized `[r, g, b]` (`0.0..=1.0`) and `alpha` as `rgba(r,g,b,a)` CSS string.
#[must_use]
pub fn rgba_css(rgb: [f32; 3], alpha: f32) -> String {
    let ch = |v: f32| -> u8 { (clamp_f32(v, 0.0, 1.0) * 255.0).round() as u8 };
    let a = clamp_f32(alpha, 0.0, 1.0);
    let mut out = String::with_capacity(28);
    out.push_str("rgba(");
    push_u32(&mut out, u32::from(ch(rgb[0])));
    out.push(',');
    push_u32(&mut out, u32::from(ch(rgb[1])));
    out.push(',');
    push_u32(&mut out, u32::from(ch(rgb[2])));
    out.push(',');
    push_fixed2(&mut out, a);
    out.push(')');
    out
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

fn parse_u8_channel(s: &str) -> Option<f32> {
    let mut val = 0_u32;
    let mut saw_digit = false;
    for &b in s.as_bytes() {
        if b == b'.' {
            break;
        }
        if !b.is_ascii_digit() {
            return None;
        }
        saw_digit = true;
        val = (val * 10 + u32::from(b - b'0')).min(255);
    }
    saw_digit.then_some((val as f32) / 255.0)
}

fn parse_hex3(b: &[u8]) -> Option<[f32; 3]> {
    Some([
        f32::from(hex_nibble(b[0])? * 17) / 255.0,
        f32::from(hex_nibble(b[1])? * 17) / 255.0,
        f32::from(hex_nibble(b[2])? * 17) / 255.0,
    ])
}

fn parse_hex6(b: &[u8]) -> Option<[f32; 3]> {
    Some([
        f32::from(hex_byte(b[0], b[1])?) / 255.0,
        f32::from(hex_byte(b[2], b[3])?) / 255.0,
        f32::from(hex_byte(b[4], b[5])?) / 255.0,
    ])
}

fn parse_hex_color(hex: &str) -> Option<[f32; 3]> {
    let b = hex.as_bytes();
    match b.len() {
        3 => parse_hex3(b),
        6 | 8 => parse_hex6(b),
        _ => None,
    }
}

fn parse_rgb_color(s: &str) -> Option<[f32; 3]> {
    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let mut chans = [0.0_f32; 3];
    let mut count = 0usize;
    for tok in inner
        .split([',', ' ', '/'])
        .map(str::trim)
        .filter(|t| !t.is_empty())
    {
        if count < 3 {
            chans[count] = parse_u8_channel(tok)?;
        }
        count += 1;
    }
    (count >= 3).then_some(chans)
}

/// Parse CSS hex (`#rgb`, `#rrggbb`, `#rrggbbaa`) or `rgb(...)` / `rgba(...)` strings.
#[must_use]
pub fn parse_css_color(raw: &str) -> Option<[f32; 3]> {
    let s = raw.trim();
    s.strip_prefix('#')
        .map_or_else(|| parse_rgb_color(s), parse_hex_color)
}

/// Format a `u64` in decimal without pulling `core::fmt::num` tables.
#[must_use]
pub fn fmt_u64(mut v: u64) -> String {
    if v == 0 {
        return "0".to_string();
    }
    let mut buf = [0_u8; 20];
    let mut n = 0usize;
    while v > 0 {
        buf[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    let mut out = String::with_capacity(n);
    while n > 0 {
        n -= 1;
        out.push(buf[n] as char);
    }
    out
}

/// Append a `u32` in decimal without pulling heavy formatting tables.
pub fn push_u32(out: &mut String, mut v: u32) {
    if v == 0 {
        out.push('0');
        return;
    }
    let mut buf = [0_u8; 10];
    let mut n = 0usize;
    while v > 0 {
        buf[n] = b'0' + (v % 10) as u8;
        v /= 10;
        n += 1;
    }
    while n > 0 {
        n -= 1;
        out.push(buf[n] as char);
    }
}

/// Append non-negative `v` formatted as `x.yy` using integer arithmetic.
pub fn push_fixed2(out: &mut String, v: f32) {
    let clamped = if v.is_finite() && v >= 0.0 {
        v.min(99_999.0)
    } else {
        0.0
    };
    let hundredths = (clamped * 100.0).round() as u32;
    let whole = hundredths / 100;
    let frac = hundredths % 100;
    push_u32(out, whole);
    out.push('.');
    out.push((b'0' + (frac / 10) as u8) as char);
    out.push((b'0' + (frac % 10) as u8) as char);
}

/// Format non-negative `v` with 2 decimal places (`x.yy`).
#[must_use]
pub fn fmt_fixed2(v: f32) -> String {
    let mut out = String::with_capacity(10);
    push_fixed2(&mut out, v);
    out
}

/// Deterministic 64-bit xorshift PRNG.
#[derive(Clone, Debug)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Create a seeded generator (maps `0` to a non-zero golden-ratio constant).
    #[must_use]
    pub fn new(seed: u64) -> Self {
        Self {
            state: if seed == 0 {
                0x9E37_79B9_7F4A_7C15
            } else {
                seed
            },
        }
    }

    /// Generate next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Generate uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) * (1.0 / 16_777_216.0)
    }

    /// Generate uniform `f32` in `[lo, hi)`.
    pub fn range_f32(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

/// 3D vector helper.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Vec3 {
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32) -> Self {
        Self { x, y, z }
    }

    #[must_use]
    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
        )
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite()
    }
}

/// 4D homogeneous clip-space vector.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vec4 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
    pub w: f32,
}

impl Vec4 {
    #[must_use]
    pub const fn new(x: f32, y: f32, z: f32, w: f32) -> Self {
        Self { x, y, z, w }
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }

    /// Perspective division producing finite NDC `(x_ndc, y_ndc)`.
    #[must_use]
    pub fn to_ndc(self) -> [f32; 2] {
        let inv_w = 1.0 / self.w.max(1e-6);
        [self.x * inv_w, self.y * inv_w]
    }
}

/// Right-handed first-person camera (`forward = -Z_cam`, `near = 0.25`, `far = 80.0`).
#[derive(Clone, Copy, Debug)]
pub struct CameraFps {
    pub eye: Vec3,
    pub fwd_x: f32,
    pub fwd_z: f32,
    pub right_x: f32,
    pub right_z: f32,
    pub scale_x: f32,
    pub scale_y: f32,
    pub p_z: f32,
    pub p_wz: f32,
}

impl CameraFps {
    /// Construct camera basis & projection factors from `(eye, yaw, aspect)`.
    #[must_use]
    pub fn new(eye: Vec3, yaw: f32, aspect: f32) -> Self {
        let safe_aspect = if aspect.is_finite() && aspect > 0.05 {
            aspect
        } else {
            16.0 / 9.0
        };
        let (sy, cy) = yaw.sin_cos();
        let fwd_x = sy;
        let fwd_z = -cy;
        // right = fwd x (0, 1, 0) = (cy, 0, sy), so det([right, up, -fwd]) == +1.
        let right_x = cy;
        let right_z = sy;
        let f = 1.0 / (60.0_f32.to_radians() * 0.5).tan();
        let nf = 1.0 / (NEAR_PLANE - FAR_PLANE);
        Self {
            eye,
            fwd_x,
            fwd_z,
            right_x,
            right_z,
            scale_x: f / safe_aspect,
            scale_y: f,
            p_z: (FAR_PLANE + NEAR_PLANE) * nf,
            p_wz: 2.0 * FAR_PLANE * NEAR_PLANE * nf,
        }
    }

    /// Transform world-space point into right-handed camera coordinates (`forward = -Z_cam`).
    #[must_use]
    pub fn world_to_cam(&self, p: Vec3) -> Vec3 {
        let dx = p.x - self.eye.x;
        let dy = p.y - self.eye.y;
        let dz = p.z - self.eye.z;
        Vec3::new(
            dx * self.right_x + dz * self.right_z,
            dy,
            -(dx * self.fwd_x + dz * self.fwd_z),
        )
    }

    /// Project camera-space point (`z_cam <= -NEAR_PLANE`) into 4D homogeneous clip space.
    #[must_use]
    pub fn cam_to_clip(&self, c: Vec3) -> Vec4 {
        Vec4::new(
            self.scale_x * c.x,
            self.scale_y * c.y,
            self.p_z * c.z + self.p_wz,
            -c.z,
        )
    }
}

/// Clip a 3D camera-space segment against `z_cam <= -NEAR_PLANE` before perspective division.
#[must_use]
pub fn clip_segment_cam(a: Vec3, b: Vec3) -> Option<(Vec3, Vec3)> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let za = a.z;
    let zb = b.z;
    let limit = -NEAR_PLANE;
    let in_a = za <= limit;
    let in_b = zb <= limit;
    match (in_a, in_b) {
        (true, true) => Some((a, b)),
        (false, false) => None,
        (true, false) => {
            let t = (limit - za) / (zb - za);
            Some((a, a.lerp(b, t)))
        }
        (false, true) => {
            let t = (limit - za) / (zb - za);
            Some((a.lerp(b, t), b))
        }
    }
}

/// Sutherland-Hodgman clip a camera-space polygon against `z_cam <= -NEAR_PLANE`.
#[must_use]
pub fn clip_polygon_cam(poly: &[Vec3]) -> Vec<Vec3> {
    if poly.len() < 3 {
        return Vec::new();
    }
    let limit = -NEAR_PLANE;
    let mut out = Vec::with_capacity(poly.len() + 2);
    let mut prev = poly[poly.len() - 1];
    let mut prev_in = prev.z <= limit;
    for &cur in poly {
        let cur_in = cur.z <= limit;
        if cur_in != prev_in {
            let t = (limit - prev.z) / (cur.z - prev.z);
            out.push(prev.lerp(cur, t));
        }
        if cur_in {
            out.push(cur);
        }
        prev = cur;
        prev_in = cur_in;
    }
    out
}

/// Wrap angle difference into `[-PI, PI)`.
#[must_use]
pub fn wrap_pi(a: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (a + PI).rem_euclid(TAU) - PI
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpr_and_canvas_dims_handle_edge_cases() {
        assert!((capped_dpr(0.5) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(1.5) - 1.5).abs() < 1e-12);
        assert!((capped_dpr(5.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-12);
        assert_eq!(bounded_canvas_dims(f64::NAN, -2.0, 2.0), (1280, 720, 2.0));
        assert_eq!(bounded_canvas_dims(960.0, 540.0, 1.5), (1440, 810, 1.5));
        assert!((clamp_f32(-1.0, 0.0, 1.0) - 0.0).abs() < 1e-6);
        assert!((clamp_f32(2.0, 0.0, 1.0) - 1.0).abs() < 1e-6);
        assert!((clamp_f32(0.4, 0.0, 1.0) - 0.4).abs() < 1e-6);
    }

    #[test]
    fn palette_parses_hex_and_rgb_without_brand_literals() {
        let mut pal = Palette::default();
        assert!(pal.apply_css_slot(0, "rgb(10.5, 10, 10)"));
        assert!(pal.apply_css_slot(1, "#2e2b24"));
        assert!(pal.apply_css_slot(2, "#AaF"));
        assert!(pal.apply_css_slot(3, "rgba(107, 217, 104, 0.9)"));
        assert!(pal.apply_css_slot(4, "#7cc4ffff"));
        assert!(pal.apply_css_slot(5, "rgb(255 93 59 / 1)"));
        assert!(pal.apply_css_slot(6, "#ebe7dd"));
        assert!(!pal.apply_css_slot(7, "#111"));
        assert!(!pal.apply_css_slot(0, "not-a-color"));
        assert!(!pal.apply_css_slot(0, "#12345"));
        assert!(!pal.apply_css_slot(0, "#zz9"));
        assert!(!pal.apply_css_slot(0, "rgb(12a, 0, 0)"));
        assert!(!pal.apply_css_slot(0, "rgb(10, 20)"));

        let css = rgba_css([1.0, 0.5, 0.0], 0.75);
        assert_eq!(css, "rgba(255,128,0,0.75)");
        assert_eq!(fmt_fixed2(0.0), "0.00");
        assert_eq!(fmt_fixed2(f32::NAN), "0.00");
        assert_eq!(fmt_fixed2(12.345), "12.35");
        assert_eq!(fmt_u64(0), "0");
        assert_eq!(fmt_u64(12345), "12345");

        let mut rng = Xorshift64::new(0);
        let r = rng.range_f32(-2.0, 3.0);
        assert!((-2.0..3.0).contains(&r));
    }

    #[test]
    fn right_handed_camera_and_clipping_stay_finite() {
        let cam = CameraFps::new(Vec3::new(0.0, 1.65, 0.0), 0.0, 0.0);
        let det = cam.right_x * (-cam.fwd_z) - cam.right_z * (-cam.fwd_x);
        assert!((det - 1.0).abs() < 1e-6);

        let cam_ok = CameraFps::new(Vec3::new(0.0, 1.65, 0.0), 0.0, 16.0 / 9.0);
        let front = cam_ok.world_to_cam(Vec3::new(1.0, 1.65, -4.0));
        assert!(front.z <= -NEAR_PLANE);
        let clip = cam_ok.cam_to_clip(front);
        assert!(clip.is_finite());
        assert!((clip.w - 4.0).abs() < 1e-6);
        let ndc = clip.to_ndc();
        assert!(ndc[0].is_finite() && ndc[1].is_finite());

        // Segment crossing near plane z_cam = -0.25.
        let a = Vec3::new(-1.0, 0.0, -2.0);
        let b = Vec3::new(1.0, 0.0, 1.0);
        let (ca, cb) = clip_segment_cam(a, b).expect("clipped");
        assert!((ca.z + 2.0).abs() < 1e-6);
        assert!((cb.z + NEAR_PLANE).abs() < 1e-5);
        let (cb2, ca2) = clip_segment_cam(b, a).expect("reversed clipped");
        assert!((cb2.z + NEAR_PLANE).abs() < 1e-5);
        assert!((ca2.z + 2.0).abs() < 1e-6);
        assert!(clip_segment_cam(Vec3::new(0.0, 0.0, 0.5), Vec3::new(1.0, 0.0, 1.0)).is_none());
        assert!(clip_segment_cam(Vec3::new(f32::NAN, 0.0, -1.0), b).is_none());

        // Polygon crossing near plane stays cleanly clipped with z_cam <= -NEAR_PLANE.
        let clipped_poly = clip_polygon_cam(&[
            Vec3::new(-1.0, -1.0, -2.0),
            Vec3::new(1.0, -1.0, -2.0),
            Vec3::new(1.0, 1.0, 1.0),
            Vec3::new(-1.0, 1.0, 1.0),
        ]);
        assert_eq!(clipped_poly.len(), 4);
        for v in &clipped_poly {
            assert!(v.z <= -NEAR_PLANE + 1e-5);
        }
        assert_eq!(clip_polygon_cam(&[a, b]), [] as [Vec3; 0]);

        assert!((wrap_pi(3.5 * std::f32::consts::PI) + 0.5 * std::f32::consts::PI).abs() < 1e-5);
        assert!((wrap_pi(-3.5 * std::f32::consts::PI) - 0.5 * std::f32::consts::PI).abs() < 1e-5);
    }
}
