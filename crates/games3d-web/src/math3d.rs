//! Shared 3D math, quaternion SO(3) integrator, clip-space near-plane clipping,
//! dynamic CSS palette parsing, and phosphor wireframe line batching.

/// Minimum supported `HiDPI` device pixel ratio.
pub const MIN_DPR: f64 = 1.0;

/// Maximum supported `HiDPI` device pixel ratio.
pub const MAX_DPR: f64 = 2.0;

/// Floats per vertex (`x, y, z, w, r, g, b, a`).
pub const VERTEX_FLOATS: usize = 8;

/// Clamp `devicePixelRatio` to `[1.0, 2.0]`, guarding non-finite inputs.
#[must_use]
pub fn capped_dpr(dpr: f64) -> f64 {
    if dpr.is_finite() {
        dpr.clamp(MIN_DPR, MAX_DPR)
    } else {
        MIN_DPR
    }
}

/// Compute bounded physical canvas `(width, height, dpr_scale)` from CSS rect and `dpr`.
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
    let w = (rw * scale).round().clamp(1.0, 4096.0) as u32;
    let h = (rh * scale).round().clamp(1.0, 4096.0) as u32;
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
        match slot {
            0 => self.bg = rgb,
            1 => self.grid = rgb,
            2 => self.accent = rgb,
            3 => self.green = rgb,
            4 => self.blue = rgb,
            5 => self.coral = rgb,
            6 => self.ink = rgb,
            _ => return false,
        }
        true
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

/// Format non-negative `v` with 2 decimal places (`x.yy`) using integer math.
#[must_use]
pub fn fmt_fixed2(v: f32) -> String {
    let clamped = if v.is_finite() && v >= 0.0 {
        v.min(99_999.0)
    } else {
        0.0
    };
    let hundredths = (clamped * 100.0).round() as u32;
    format!("{}.{:02}", hundredths / 100, hundredths % 100)
}

/// Format non-negative `v` in compact scientific form (`d.de+n` / `d.de-n`) using integer math.
#[must_use]
pub fn fmt_sci1(v: f32) -> String {
    if !v.is_finite() || v <= 0.0 {
        return "0.0e0".into();
    }
    let mut m = v;
    let mut exp = 0_i32;
    while m >= 10.0 && exp < 38 {
        m *= 0.1;
        exp += 1;
    }
    while m < 1.0 && exp > -38 {
        m *= 10.0;
        exp -= 1;
    }
    let tenths = ((m * 10.0).round() as u32).clamp(10, 99);
    format!("{}.{}e{exp}", tenths / 10, tenths % 10)
}

/// Parse CSS hex (`#rgb`, `#rrggbb`, `#rrggbbaa`) or `rgb(...)` / `rgba(...)` strings.
#[must_use]
pub fn parse_css_color(raw: &str) -> Option<[f32; 3]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        let b = hex.as_bytes();
        return match b.len() {
            3 => Some([
                f32::from(hex_nibble(b[0])? * 17) / 255.0,
                f32::from(hex_nibble(b[1])? * 17) / 255.0,
                f32::from(hex_nibble(b[2])? * 17) / 255.0,
            ]),
            6 | 8 => Some([
                f32::from(hex_byte(b[0], b[1])?) / 255.0,
                f32::from(hex_byte(b[2], b[3])?) / 255.0,
                f32::from(hex_byte(b[4], b[5])?) / 255.0,
            ]),
            _ => None,
        };
    }
    let inner = s
        .strip_prefix("rgba(")
        .or_else(|| s.strip_prefix("rgb("))?
        .strip_suffix(')')?;
    let mut chans = [0.0_f32; 3];
    let mut count = 0usize;
    for tok in inner.split([',', ' ', '/']) {
        let trimmed = tok.trim();
        if trimmed.is_empty() {
            continue;
        }
        if count < 3 {
            chans[count] = parse_u8_channel(trimmed)?;
        }
        count += 1;
    }
    (count >= 3).then_some(chans)
}

/// Deterministic 64-bit xorshift PRNG.
#[derive(Clone, Debug)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Create a seeded generator (maps `0` to a golden-ratio constant).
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
    pub fn vadd(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    #[must_use]
    pub fn vsub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }

    #[must_use]
    pub fn scale(self, s: f32) -> Self {
        Self::new(self.x * s, self.y * s, self.z * s)
    }

    #[must_use]
    pub fn dot(self, o: Self) -> f32 {
        self.x * o.x + self.y * o.y + self.z * o.z
    }

    #[must_use]
    pub fn cross(self, o: Self) -> Self {
        Self::new(
            self.y * o.z - self.z * o.y,
            self.z * o.x - self.x * o.z,
            self.x * o.y - self.y * o.x,
        )
    }

    #[must_use]
    pub fn len(self) -> f32 {
        self.dot(self).sqrt()
    }

    #[must_use]
    pub fn normalize_or(self, fallback: Self) -> Self {
        let l = self.len();
        if l.is_finite() && l > 1e-6 {
            self.scale(1.0 / l)
        } else {
            fallback
        }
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
    pub fn lerp(self, o: Self, t: f32) -> Self {
        Self::new(
            self.x + (o.x - self.x) * t,
            self.y + (o.y - self.y) * t,
            self.z + (o.z - self.z) * t,
            self.w + (o.w - self.w) * t,
        )
    }

    #[must_use]
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite() && self.z.is_finite() && self.w.is_finite()
    }
}

/// Column-major 4x4 matrix.
#[derive(Clone, Copy, Debug)]
pub struct Mat4 {
    pub m: [f32; 16],
}

impl Mat4 {
    /// Standard OpenGL right-handed perspective projection matrix.
    #[must_use]
    pub fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> Self {
        let safe_aspect = if aspect.is_finite() && aspect > 0.05 {
            aspect
        } else {
            16.0 / 9.0
        };
        let f = 1.0 / (fovy * 0.5).tan();
        let nf = 1.0 / (near - far);
        Self {
            m: [
                f / safe_aspect,
                0.0,
                0.0,
                0.0,
                0.0,
                f,
                0.0,
                0.0,
                0.0,
                0.0,
                (far + near) * nf,
                -1.0,
                0.0,
                0.0,
                2.0 * far * near * nf,
                0.0,
            ],
        }
    }

    /// View matrix built from orthonormal camera `(right, up, forward)` at `eye`.
    #[must_use]
    pub fn from_basis(eye: Vec3, right: Vec3, up: Vec3, fwd: Vec3) -> Self {
        Self {
            m: [
                right.x,
                up.x,
                -fwd.x,
                0.0,
                right.y,
                up.y,
                -fwd.y,
                0.0,
                right.z,
                up.z,
                -fwd.z,
                0.0,
                -right.dot(eye),
                -up.dot(eye),
                fwd.dot(eye),
                1.0,
            ],
        }
    }

    /// Multiply `self * rhs`.
    #[must_use]
    pub fn mmul(self, rhs: Self) -> Self {
        let mut out = [0.0_f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                out[col * 4 + row] = self.m[row] * rhs.m[col * 4]
                    + self.m[4 + row] * rhs.m[col * 4 + 1]
                    + self.m[8 + row] * rhs.m[col * 4 + 2]
                    + self.m[12 + row] * rhs.m[col * 4 + 3];
            }
        }
        Self { m: out }
    }

    /// Transform a 3D point `(p.x, p.y, p.z, 1.0)` into homogeneous clip space.
    #[must_use]
    pub fn transform_point(self, p: Vec3) -> Vec4 {
        Vec4::new(
            self.m[0] * p.x + self.m[4] * p.y + self.m[8] * p.z + self.m[12],
            self.m[1] * p.x + self.m[5] * p.y + self.m[9] * p.z + self.m[13],
            self.m[2] * p.x + self.m[6] * p.y + self.m[10] * p.z + self.m[14],
            self.m[3] * p.x + self.m[7] * p.y + self.m[11] * p.z + self.m[15],
        )
    }
}

/// Unit quaternion representing $\text{SO}(3)$ orientation without Euler gimbal lock.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub w: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Quat {
    /// Identity rotation.
    #[must_use]
    pub const fn identity() -> Self {
        Self {
            w: 1.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
    }

    /// Quaternion Hamilton product `self * o`.
    #[must_use]
    pub fn qmul(self, o: Self) -> Self {
        Self {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }

    /// Quaternion norm `||q||`.
    #[must_use]
    pub fn norm(self) -> f32 {
        (self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z).sqrt()
    }

    /// Conjugate (inverse for unit quaternions).
    #[must_use]
    pub const fn conjugate(self) -> Self {
        Self {
            w: self.w,
            x: -self.x,
            y: -self.y,
            z: -self.z,
        }
    }

    /// Normalize quaternion, falling back to identity on degenerate norm.
    #[must_use]
    pub fn normalize(self) -> Self {
        let n = self.norm();
        if n.is_finite() && n > 1e-8 {
            let inv = 1.0 / n;
            Self {
                w: self.w * inv,
                x: self.x * inv,
                y: self.y * inv,
                z: self.z * inv,
            }
        } else {
            Self::identity()
        }
    }

    /// Exponential map `exp(0.5 * omega * dt)` in `SU(2)`.
    #[must_use]
    pub fn exp_half_omega_dt(omega: Vec3, dt: f32) -> Self {
        let half = omega.scale(0.5 * dt);
        let phi = half.len();
        if phi > 1e-4 {
            let s = phi.sin() / phi;
            Self {
                w: phi.cos(),
                x: half.x * s,
                y: half.y * s,
                z: half.z * s,
            }
        } else {
            let p2 = phi * phi;
            let s = 1.0 - p2 / 6.0;
            Self {
                w: 1.0 - 0.5 * p2,
                x: half.x * s,
                y: half.y * s,
                z: half.z * s,
            }
        }
    }

    /// Integrate `q * exp(0.5 * omega * dt)` and return `(renormalized_q, pre_renorm_drift)`.
    #[must_use]
    pub fn step_so3(self, omega: Vec3, dt: f32) -> (Self, f32) {
        let dq = Self::exp_half_omega_dt(omega, dt);
        let raw = self.qmul(dq);
        let drift = (raw.norm() - 1.0).abs();
        (raw.normalize(), drift)
    }

    /// Rotate vector `v` by unit quaternion `self`.
    #[must_use]
    pub fn rotate(self, v: Vec3) -> Vec3 {
        let qv = Vec3::new(self.x, self.y, self.z);
        let t = qv.cross(v).scale(2.0);
        v.vadd(t.scale(self.w)).vadd(qv.cross(t))
    }

    /// Orthonormal camera basis `(right, up, fwd)` rotated by `self`.
    #[must_use]
    pub fn to_basis(self) -> (Vec3, Vec3, Vec3) {
        (
            self.rotate(Vec3::new(1.0, 0.0, 0.0)),
            self.rotate(Vec3::new(0.0, 1.0, 0.0)),
            self.rotate(Vec3::new(0.0, 0.0, -1.0)),
        )
    }

    /// Column-major 3x3 rotation matrix `R` for $\text{SO}(3)$ invariant checks.
    #[must_use]
    pub fn to_mat3(self) -> [[f32; 3]; 3] {
        let c0 = self.rotate(Vec3::new(1.0, 0.0, 0.0));
        let c1 = self.rotate(Vec3::new(0.0, 1.0, 0.0));
        let c2 = self.rotate(Vec3::new(0.0, 0.0, 1.0));
        [[c0.x, c0.y, c0.z], [c1.x, c1.y, c1.z], [c2.x, c2.y, c2.z]]
    }
}

/// Compute `max_ij |(R^T R - I)_ij|` for a 3x3 matrix.
#[must_use]
pub fn mat3_ortho_err(r: [[f32; 3]; 3]) -> f32 {
    let mut max_err = 0.0_f32;
    for i in 0..3 {
        for j in 0..3 {
            let dot = r[i][0] * r[j][0] + r[i][1] * r[j][1] + r[i][2] * r[j][2];
            let target = if i == j { 1.0 } else { 0.0 };
            max_err = max_err.max((dot - target).abs());
        }
    }
    max_err
}

/// Compute determinant `det(R)` for a 3x3 column-major matrix.
#[must_use]
pub fn mat3_det(r: [[f32; 3]; 3]) -> f32 {
    r[0][0] * (r[1][1] * r[2][2] - r[1][2] * r[2][1])
        - r[1][0] * (r[0][1] * r[2][2] - r[0][2] * r[2][1])
        + r[2][0] * (r[0][1] * r[1][2] - r[0][2] * r[1][1])
}

/// Clip a 4D clip-space line segment against the near plane `z_clip + w_clip >= 0`
/// (equivalently `z_cam <= -near`) strictly BEFORE NDC division.
#[must_use]
pub fn clip_segment_near_4d(a: Vec4, b: Vec4) -> Option<(Vec4, Vec4)> {
    if !a.is_finite() || !b.is_finite() {
        return None;
    }
    let da = a.z + a.w;
    let db = b.z + b.w;
    if da < 0.0 && db < 0.0 {
        return None;
    }
    if da >= 0.0 && db >= 0.0 {
        return Some((a, b));
    }
    let denom = da - db;
    let t = if denom.abs() > 1e-12 {
        (da / denom).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let mid = a.lerp(b, t);
    if da < 0.0 {
        Some((mid, b))
    } else {
        Some((a, mid))
    }
}

/// Shared draw batch for phosphor-vector lines, halo quads, and glowing points.
#[derive(Default, Debug)]
pub struct SceneBatch {
    pub triangles: Vec<f32>,
    pub lines: Vec<f32>,
    pub points: Vec<f32>,
    pub point_size: f32,
    pub aspect: f32,
    pub near_clipped: u32,
}

impl SceneBatch {
    #[must_use]
    pub fn new() -> Self {
        Self {
            triangles: Vec::with_capacity(4096),
            lines: Vec::with_capacity(4096),
            points: Vec::with_capacity(1024),
            point_size: 7.0,
            aspect: 16.0 / 9.0,
            near_clipped: 0,
        }
    }

    pub fn clear(&mut self, aspect: f32) {
        self.triangles.clear();
        self.lines.clear();
        self.points.clear();
        self.near_clipped = 0;
        self.aspect = if aspect.is_finite() && aspect > 0.05 {
            aspect
        } else {
            16.0 / 9.0
        };
    }

    fn push_v4(buf: &mut Vec<f32>, p: Vec4, rgb: [f32; 3], alpha: f32) {
        buf.extend_from_slice(&[p.x, p.y, p.z, p.w, rgb[0], rgb[1], rgb[2], alpha]);
    }

    fn push_halo_quad(&mut self, pa: Vec4, pb: Vec4, rgb: [f32; 3], alpha: f32) {
        if pa.w <= 1e-4 || pb.w <= 1e-4 {
            return;
        }
        let (ax, ay) = (pa.x / pa.w, pa.y / pa.w);
        let (bx, by) = (pb.x / pb.w, pb.y / pb.w);
        let (dx, dy) = ((bx - ax) * self.aspect, by - ay);
        let len = dx.hypot(dy);
        if len < 1e-4 || !len.is_finite() {
            return;
        }
        let hw = 0.0055_f32;
        let ox = (-dy / len) / self.aspect * hw;
        let oy = (dx / len) * hw;
        let (oax, oay) = (ox * pa.w, oy * pa.w);
        let (obx, oby) = (ox * pb.w, oy * pb.w);
        let a0 = Vec4::new(pa.x - oax, pa.y - oay, pa.z, pa.w);
        let a1 = Vec4::new(pa.x + oax, pa.y + oay, pa.z, pa.w);
        let b1 = Vec4::new(pb.x + obx, pb.y + oby, pb.z, pb.w);
        let b0 = Vec4::new(pb.x - obx, pb.y - oby, pb.z, pb.w);
        let ha = alpha * 0.22;
        Self::push_v4(&mut self.triangles, a0, rgb, ha);
        Self::push_v4(&mut self.triangles, a1, rgb, ha);
        Self::push_v4(&mut self.triangles, b1, rgb, ha);
        Self::push_v4(&mut self.triangles, a0, rgb, ha);
        Self::push_v4(&mut self.triangles, b1, rgb, ha);
        Self::push_v4(&mut self.triangles, b0, rgb, ha);
    }

    /// Clip a world-space segment against the near plane and emit core line + phosphor glow halo.
    pub fn push_world_line(
        &mut self,
        vp: &Mat4,
        a: Vec3,
        b: Vec3,
        rgb: [f32; 3],
        alpha: f32,
        glow: bool,
    ) {
        let ca = vp.transform_point(a);
        let cb = vp.transform_point(b);
        let Some((pa, pb)) = clip_segment_near_4d(ca, cb) else {
            self.near_clipped += 1;
            return;
        };
        if ca.z + ca.w < 0.0 || cb.z + cb.w < 0.0 {
            self.near_clipped += 1;
        }
        Self::push_v4(&mut self.lines, pa, rgb, alpha);
        Self::push_v4(&mut self.lines, pb, rgb, alpha);
        if glow {
            self.push_halo_quad(pa, pb, rgb, alpha);
        }
    }

    /// Emit a glowing world-space point if in front of the near plane.
    pub fn push_world_point(&mut self, vp: &Mat4, p: Vec3, rgb: [f32; 3], alpha: f32) {
        let c = vp.transform_point(p);
        if c.is_finite() && c.z + c.w >= 0.0 && c.w > 1e-4 {
            Self::push_v4(&mut self.points, c, rgb, alpha);
        }
    }

    /// Emit a 2D NDC HUD line segment with phosphor halo.
    pub fn push_hud_line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, rgb: [f32; 3], alpha: f32) {
        let pa = Vec4::new(x0, y0, -0.95, 1.0);
        let pb = Vec4::new(x1, y1, -0.95, 1.0);
        Self::push_v4(&mut self.lines, pa, rgb, alpha);
        Self::push_v4(&mut self.lines, pb, rgb, alpha);
        self.push_halo_quad(pa, pb, rgb, alpha);
    }

    /// Emit a 2D NDC HUD polyline rectangle.
    pub fn push_hud_rect(&mut self, x: f32, y: f32, w: f32, h: f32, rgb: [f32; 3], alpha: f32) {
        self.push_hud_line(x, y, x + w, y, rgb, alpha);
        self.push_hud_line(x + w, y, x + w, y + h, rgb, alpha);
        self.push_hud_line(x + w, y + h, x, y + h, rgb, alpha);
        self.push_hud_line(x, y + h, x, y, rgb, alpha);
    }

    /// Emit a crisp 7-segment vector digit (`0..=9`) in NDC coordinates (`rect = [x, y, w, h]`).
    pub fn push_hud_digit(&mut self, rect: [f32; 4], digit: u8, rgb: [f32; 3], alpha: f32) {
        const MASKS: [u8; 10] = [0x3F, 0x06, 0x5B, 0x4F, 0x66, 0x6D, 0x7D, 0x07, 0x7F, 0x6F];
        let [x, y, w, h] = rect;
        let mask = MASKS[usize::from(digit % 10)];
        let my = y + h * 0.5;
        let segs = [
            (x, y + h, x + w, y + h),
            (x + w, y + h, x + w, my),
            (x + w, my, x + w, y),
            (x, y, x + w, y),
            (x, my, x, y),
            (x, y + h, x, my),
            (x, my, x + w, my),
        ];
        for (bit, (x0, y0, x1, y1)) in segs.into_iter().enumerate() {
            if (mask & (1 << bit)) != 0 {
                self.push_hud_line(x0, y0, x1, y1, rgb, alpha);
            }
        }
    }

    /// Emit a non-negative integer left-aligned at `rect = [x, y, char_w, char_h]` in NDC.
    pub fn push_hud_number(&mut self, rect: [f32; 4], val: u32, rgb: [f32; 3], alpha: f32) {
        let [start_x, start_y, char_w, char_h] = rect;
        let mut digits = [0_u8; 10];
        let mut rem = val;
        let mut len = 0usize;
        loop {
            digits[len] = (rem % 10) as u8;
            len += 1;
            rem /= 10;
            if rem == 0 {
                break;
            }
        }
        for idx in 0..len {
            let digit = digits[len - 1 - idx];
            self.push_hud_digit(
                [
                    start_x + (idx as f32) * (char_w * 1.38),
                    start_y,
                    char_w,
                    char_h,
                ],
                digit,
                rgb,
                alpha,
            );
        }
    }

    /// Emit wireframe edges of an axis-aligned box shifted by `center`.
    pub fn push_wire_box(
        &mut self,
        vp: &Mat4,
        center: Vec3,
        half: Vec3,
        rgb: [f32; 3],
        alpha: f32,
    ) {
        let corners = [
            Vec3::new(center.x - half.x, center.y - half.y, center.z - half.z),
            Vec3::new(center.x + half.x, center.y - half.y, center.z - half.z),
            Vec3::new(center.x + half.x, center.y - half.y, center.z + half.z),
            Vec3::new(center.x - half.x, center.y - half.y, center.z + half.z),
            Vec3::new(center.x - half.x, center.y + half.y, center.z - half.z),
            Vec3::new(center.x + half.x, center.y + half.y, center.z - half.z),
            Vec3::new(center.x + half.x, center.y + half.y, center.z + half.z),
            Vec3::new(center.x - half.x, center.y + half.y, center.z + half.z),
        ];
        let edges = [
            (0, 1),
            (1, 2),
            (2, 3),
            (3, 0),
            (4, 5),
            (5, 6),
            (6, 7),
            (7, 4),
            (0, 4),
            (1, 5),
            (2, 6),
            (3, 7),
        ];
        for (a, b) in edges {
            self.push_world_line(vp, corners[a], corners[b], rgb, alpha, true);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpr_and_canvas_dims_clamp_invalid_values() {
        assert!((capped_dpr(0.5) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(1.5) - 1.5).abs() < 1e-12);
        assert!((capped_dpr(4.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-12);

        assert_eq!(bounded_canvas_dims(f64::NAN, -1.0, 2.0), (1280, 720, 2.0));
        assert_eq!(bounded_canvas_dims(960.0, 540.0, 1.5), (1440, 810, 1.5));
    }

    #[test]
    fn css_palette_parses_hex_rgb_and_rejects_bad_inputs() {
        let mut p = Palette::default();
        assert!(p.apply_css_slot(0, "#0c1224"));
        assert!(p.apply_css_slot(0, "#0C122F"));
        assert!(p.apply_css_slot(1, "#abc"));
        assert!(p.apply_css_slot(2, "#ffb000ff"));
        assert!(p.apply_css_slot(3, "rgb(107, 217, 104)"));
        assert!(p.apply_css_slot(4, "rgba(124, 196, 255, 0.8)"));
        assert!(p.apply_css_slot(5, "rgb(255 93 59 / 1.0)"));
        assert!(p.apply_css_slot(6, "#ebe7dd"));
        assert!(!p.apply_css_slot(7, "#ffffff"));
        assert!(!p.apply_css_slot(0, "invalid"));
        assert!(!p.apply_css_slot(0, "#12"));
        assert!(!p.apply_css_slot(0, "#gggggg"));
        assert!(!p.apply_css_slot(0, "rgb(1, 2)"));
        assert!(!p.apply_css_slot(0, "rgb(1, x, 3)"));
        assert!(p.apply_css_slot(0, "rgb(12.5, 200, 10)"));
        assert_eq!(fmt_fixed2(1.25), "1.25");
        assert_eq!(fmt_fixed2(-1.0), "0.00");
        assert_eq!(fmt_sci1(0.0), "0.0e0");
        assert_eq!(fmt_sci1(250.0), "2.5e2");
        assert_eq!(fmt_sci1(1.5e-5), "1.5e-5");
    }

    #[test]
    fn so3_quaternion_integrates_continuous_loops_without_gimbal_lock() {
        let mut q = Quat::identity();
        let omega = Vec3::new(1.7, 0.3, 0.9);
        let dt = 1.0 / 60.0;
        let mut max_drift = 0.0_f32;
        for _ in 0..600 {
            let (nq, drift) = q.step_so3(omega, dt);
            q = nq;
            max_drift = max_drift.max(drift);
            let r = q.to_mat3();
            assert!(mat3_ortho_err(r) < 1e-4);
            assert!((mat3_det(r) - 1.0).abs() < 1e-4);
        }
        assert!(max_drift < 1e-4);
        let (_, tiny_drift) = Quat::identity().step_so3(Vec3::new(1e-5, 0.0, 0.0), dt);
        assert!(tiny_drift < 1e-5);
        assert_eq!(
            Quat {
                w: 0.0,
                x: 0.0,
                y: 0.0,
                z: 0.0
            }
            .normalize(),
            Quat::identity()
        );
        let inv = q.conjugate();
        let v = Vec3::new(0.4, -0.7, 1.2);
        let round = inv.rotate(q.rotate(v));
        assert!(round.vsub(v).len() < 1e-4);
    }

    #[test]
    fn clip_space_near_plane_clips_before_ndc_division() {
        let proj = Mat4::perspective(60.0_f32.to_radians(), 16.0 / 9.0, 0.35, 100.0);
        let view = Mat4::from_basis(
            Vec3::default(),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
        );
        let vp = proj.mmul(view);

        // Segment crossing near plane z_cam = -0.35 (world z = +0.5 behind camera to z = -2.0 ahead).
        let ca = vp.transform_point(Vec3::new(0.2, 0.1, 0.5));
        let cb = vp.transform_point(Vec3::new(0.2, 0.1, -2.0));
        let (pa, pb) = clip_segment_near_4d(ca, cb).expect("partially visible");
        assert!((pa.z + pa.w).abs() < 1e-5);
        assert!(pa.w >= 0.35 - 1e-5);
        assert!(pb.z + pb.w >= 0.0);

        // Reverse order (front to back).
        let (pa2, pb2) = clip_segment_near_4d(cb, ca).expect("partially visible");
        assert!(pa2.z + pa2.w >= 0.0);
        assert!((pb2.z + pb2.w).abs() < 1e-5);

        // Both behind near plane -> culled.
        let behind_a = vp.transform_point(Vec3::new(0.0, 0.0, 1.0));
        let behind_b = vp.transform_point(Vec3::new(1.0, 0.0, -0.1));
        assert!(clip_segment_near_4d(behind_a, behind_b).is_none());
        assert!(clip_segment_near_4d(Vec4::new(f32::NAN, 0.0, 0.0, 1.0), behind_b).is_none());

        // Degenerate zero-denom boundary and tiny w halo skip.
        let flat_a = Vec4::new(0.0, 0.0, -5e-13, 0.0);
        let flat_b = Vec4::new(0.0, 0.0, 5e-13, 0.0);
        assert!(clip_segment_near_4d(flat_a, flat_b).is_some());
        assert!(Vec3::default().is_finite());
        let mut tiny_w = SceneBatch::new();
        tiny_w.push_halo_quad(
            Vec4::new(0.0, 0.0, 0.0, 1e-6),
            Vec4::new(1.0, 1.0, 0.0, 1.0),
            Palette::default().accent,
            1.0,
        );
        assert_eq!(tiny_w.triangles, [] as [f32; 0]);
    }

    #[test]
    fn batch_emits_wire_boxes_points_and_hud_numbers() {
        let mut rng = Xorshift64::new(0);
        let r = rng.range_f32(-1.0, 1.0);
        assert!((-1.0..1.0).contains(&r));
        assert_eq!(
            Vec3::default().normalize_or(Vec3::new(0.0, 1.0, 0.0)),
            Vec3::new(0.0, 1.0, 0.0)
        );
        let mut batch = SceneBatch::new();
        batch.clear(0.0);
        let proj = Mat4::perspective(60.0_f32.to_radians(), 0.0, 0.35, 100.0);
        batch.push_wire_box(
            &proj,
            Vec3::new(0.0, 0.0, -4.0),
            Vec3::new(0.5, 0.5, 0.5),
            Palette::default().green,
            1.0,
        );
        batch.push_world_line(
            &proj,
            Vec3::new(0.0, 0.0, 2.0),
            Vec3::new(0.0, 0.0, 1.0),
            Palette::default().coral,
            1.0,
            true,
        );
        // Zero-length projected line skips halo cleanly.
        batch.push_world_line(
            &proj,
            Vec3::new(0.0, 0.0, -4.0),
            Vec3::new(0.0, 0.0, -4.0),
            Palette::default().accent,
            1.0,
            true,
        );
        batch.push_world_point(
            &proj,
            Vec3::new(0.0, 0.0, -4.0),
            Palette::default().ink,
            1.0,
        );
        batch.push_world_point(&proj, Vec3::new(0.0, 0.0, 1.0), Palette::default().ink, 1.0);
        batch.push_hud_rect(-0.9, 0.7, 0.2, 0.1, Palette::default().accent, 1.0);
        batch.push_hud_number(
            [-0.85, 0.72, 0.03, 0.05],
            1_234_567_890,
            Palette::default().green,
            1.0,
        );
        assert_ne!(batch.lines, [] as [f32; 0]);
        assert_ne!(batch.triangles, [] as [f32; 0]);
        assert_eq!(batch.points.len(), VERTEX_FLOATS);
        assert!(batch.near_clipped >= 1);
    }

    #[test]
    fn quat_normalize_degenerate_and_unit_edges() {
        // Zero norm is not above 1e-8, so the identity fallback is returned.
        assert_eq!(
            Quat {
                w: 0.0,
                x: 0.0,
                y: 0.0,
                z: 0.0
            }
            .normalize(),
            Quat::identity()
        );
        // Norm 2 is exact in f32; inv = 0.5 gives (0, 0, 0, 1).
        assert_eq!(
            Quat {
                w: 0.0,
                x: 0.0,
                y: 0.0,
                z: 2.0
            }
            .normalize(),
            Quat {
                w: 0.0,
                x: 0.0,
                y: 0.0,
                z: 1.0
            }
        );
    }

    #[test]
    fn vec3_normalize_or_fallback_edges() {
        let fallback = Vec3::new(0.0, 0.0, 1.0);
        // Zero length returns the fallback.
        assert_eq!(Vec3::new(0.0, 0.0, 0.0).normalize_or(fallback), fallback);
        // Length 1e-7 is not above the 1e-6 threshold, so the fallback is returned.
        assert_eq!(Vec3::new(1e-7, 0.0, 0.0).normalize_or(fallback), fallback);
        // Length 2 is a normal input: (0, 0, 2) normalizes to (0, 0, 1), not the fallback.
        let other = Vec3::new(-1.0, -1.0, -1.0);
        assert_eq!(
            Vec3::new(0.0, 0.0, 2.0).normalize_or(other),
            Vec3::new(0.0, 0.0, 1.0)
        );
    }

    #[test]
    fn quat_to_basis_pins_identity_and_y_quarter_turn() {
        let close =
            |got: Vec3, want: Vec3| assert!(got.vsub(want).len() < 1e-6, "{got:?} != {want:?}");
        // Identity: basis is the canonical (right, up, fwd).
        let (r, u, f) = Quat::identity().to_basis();
        close(r, Vec3::new(1.0, 0.0, 0.0));
        close(u, Vec3::new(0.0, 1.0, 0.0));
        close(f, Vec3::new(0.0, 0.0, -1.0));
        // w = s, y = s with s = sqrt(0.5): a plus 90 degree turn about y.
        let s = 0.5_f32.sqrt();
        let (r, u, f) = Quat {
            w: s,
            x: 0.0,
            y: s,
            z: 0.0,
        }
        .to_basis();
        close(r, Vec3::new(0.0, 0.0, -1.0));
        close(u, Vec3::new(0.0, 1.0, 0.0));
        close(f, Vec3::new(-1.0, 0.0, 0.0));
    }
}

#[cfg(test)]
mod css_clamp_pins_494 {
    use super::*;

    fn near(got: [f32; 3], want: [f32; 3]) {
        for (g, w) in got.iter().zip(want.iter()) {
            assert!((g - w).abs() < 1e-6, "{got:?} != {want:?}");
        }
    }

    #[test]
    fn hex_white_rgb_channel_clamp_and_four_digit_reject() {
        // #fff: each nibble is 15 * 17 = 255, so every channel is 255 / 255 = 1.0.
        near(
            parse_css_color("#fff").expect("#fff parses"),
            [1.0, 1.0, 1.0],
        );
        // Four hex digits match neither the 3, 6 or 8 length arms, so it is rejected.
        assert_eq!(parse_css_color("#abcd"), None);
        // 254 sits one step under the 255 channel clamp: 254 / 255.
        near(
            parse_css_color("rgb(254, 0, 0)").expect("254 parses"),
            [254.0 / 255.0, 0.0, 0.0],
        );
        // 300 saturates at 255 inside parse_u8_channel, so red is exactly 1.0.
        near(
            parse_css_color("rgb(300, 0, 0)").expect("300 parses"),
            [1.0, 0.0, 0.0],
        );
    }

    #[test]
    fn fmt_fixed2_clamps_above_99999() {
        // Input above 99999.0 is clamped to 99999.0 before the two-decimal print.
        assert_eq!(fmt_fixed2(100_000.0), "99999.00");
    }
}

#[cfg(test)]
mod hud_digit_and_clear_pins_562 {
    use super::*;
    fn near(got: &[f32], want: &[f32]) {
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want.iter()) {
            assert!((g - w).abs() < 1e-5, "{got:?} != {want:?}");
        }
    }

    #[test]
    fn hud_digit_seven_segments_and_number_order() {
        let rgb = [0.5, 0.25, 0.125];
        let mut seven = SceneBatch::new();
        seven.push_hud_digit([0.0, 0.0, 1.0, 2.0], 7, rgb, 1.0);
        assert_eq!(seven.lines.len(), 48);
        near(&seven.lines[0..4], &[0.0, 2.0, -0.95, 1.0]);
        near(&seven.lines[8..12], &[1.0, 2.0, -0.95, 1.0]);
        near(&seven.lines[16..20], &[1.0, 2.0, -0.95, 1.0]);
        near(&seven.lines[32..36], &[1.0, 1.0, -0.95, 1.0]);
        let mut number = SceneBatch::new();
        number.push_hud_number([0.0, 0.0, 1.0, 1.0], 10, rgb, 1.0);
        assert_eq!(number.lines.len(), 128);
        near(&number.lines[32..34], &[1.38, 1.0]);
    }

    #[test]
    fn clear_aspect_fallback_is_strict_and_resets_near_clipped() {
        let mut batch = SceneBatch::new();
        batch.near_clipped = 3;
        batch.clear(-1.0);
        assert_eq!(batch.near_clipped, 0);
        assert!((batch.aspect - 16.0 / 9.0).abs() < 1e-5);
        batch.clear(2.0);
        assert!((batch.aspect - 2.0).abs() < 1e-5);
        batch.clear(0.05);
        assert!((batch.aspect - 16.0 / 9.0).abs() < 1e-5);
    }
}

#[cfg(test)]
mod clip_basis_pins_570 {
    use super::*;

    fn near(p: Vec4, want: [f32; 4]) {
        for (g, w) in [p.x, p.y, p.z, p.w].iter().zip(want.iter()) {
            assert!((g - w).abs() < 1e-6, "{p:?} != {want:?}");
        }
    }

    #[test]
    fn clip_point_and_basis_hand_values() {
        // da = 1, db = -1, so t = 0.5 and the clip point is (1, 0, -1, 1), in both orders.
        let front = Vec4::new(0.0, 0.0, 0.0, 1.0);
        let back = Vec4::new(2.0, 0.0, -2.0, 1.0);
        let (fwd_a, fwd_b) = clip_segment_near_4d(front, back).expect("front to back");
        near(fwd_a, [0.0, 0.0, 0.0, 1.0]);
        near(fwd_b, [1.0, 0.0, -1.0, 1.0]);
        let (rev_a, rev_b) = clip_segment_near_4d(back, front).expect("back to front");
        near(rev_a, [1.0, 0.0, -1.0, 1.0]);
        near(rev_b, [0.0, 0.0, 0.0, 1.0]);
        // Eye (0, 0, 4) looking down -z: origin maps to (0, 0, -4) and (1, 1, 0) to (1, 1, -4).
        let basis = Mat4::from_basis(
            Vec3::new(0.0, 0.0, 4.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 0.0, -1.0),
        );
        near(
            basis.transform_point(Vec3::new(0.0, 0.0, 0.0)),
            [0.0, 0.0, -4.0, 1.0],
        );
        near(
            basis.transform_point(Vec3::new(1.0, 1.0, 0.0)),
            [1.0, 1.0, -4.0, 1.0],
        );
        let scaled = [[2.0, 0.0, 0.0], [0.0, 3.0, 0.0], [0.0, 0.0, 4.0]];
        assert!((mat3_det(scaled) - 24.0).abs() < 1e-6);
        assert!((mat3_det([[0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]) + 1.0).abs() < 1e-6);
    }
}

#[cfg(test)]
mod halo_quad_corner_pins_598 {
    use super::*;

    fn near_slice(got: &[f32], want: &[f32]) {
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(want.iter()) {
            assert!((g - w).abs() < 1e-6, "{got:?} != {want:?}");
        }
    }

    #[test]
    fn halo_quad_horizontal_segment_exact_corners_and_alpha() {
        let rgb = [0.5, 0.25, 0.125];
        let mut batch = SceneBatch::new();
        batch.clear(1.0);
        batch.push_halo_quad(
            Vec4::new(0.0, 0.0, 0.0, 1.0),
            Vec4::new(1.0, 0.0, 0.0, 1.0),
            rgb,
            1.0,
        );
        // Unit-length horizontal segment, aspect 1.0: half width 0.0055 along y.
        // Triangles are (a0, a1, b1) and (a0, b1, b0); alpha is 1.0 * 0.22.
        let a0 = [0.0, -0.0055, 0.0, 1.0, 0.5, 0.25, 0.125, 0.22];
        let a1 = [0.0, 0.0055, 0.0, 1.0, 0.5, 0.25, 0.125, 0.22];
        let b1 = [1.0, 0.0055, 0.0, 1.0, 0.5, 0.25, 0.125, 0.22];
        let b0 = [1.0, -0.0055, 0.0, 1.0, 0.5, 0.25, 0.125, 0.22];
        assert_eq!(batch.triangles.len(), 48);
        near_slice(&batch.triangles[0..8], &a0);
        near_slice(&batch.triangles[8..16], &a1);
        near_slice(&batch.triangles[16..24], &b1);
        near_slice(&batch.triangles[24..32], &a0);
        near_slice(&batch.triangles[32..40], &b1);
        near_slice(&batch.triangles[40..48], &b0);
    }
}

#[cfg(test)]
mod fmt_fixed2_clamp_pins_780 {
    use super::*;

    #[test]
    fn fmt_fixed2_clamp_threshold_both_sides_of_99999() {
        // Below the 99_999.0 clamp: 94_999.0 * 100 = 9_499_900 is exact, so it prints unchanged.
        assert_eq!(fmt_fixed2(94_999.0), "94999.00");
        // Above the clamp: 104_998.0 is cut to 99_999.0, which prints as 99999.00.
        assert_eq!(fmt_fixed2(104_998.0), "99999.00");
    }
}
