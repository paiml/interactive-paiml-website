//! Lightweight 3D math, orbital camera, scene batch, and Sovereign Stack palette constants.

/// Maximum `HiDPI` device pixel ratio.
pub const MAX_DPR: f64 = 2.0;

/// Minimum `HiDPI` device pixel ratio.
pub const MIN_DPR: f64 = 1.0;

/// Number of `f32` components per colored 3D vertex (`x, y, z, r, g, b, a`).
pub const VERTEX_FLOATS: usize = 7;

/// Obsidian `#0a0a0a` background RGB.
pub const OBSIDIAN: [f32; 3] = [0.039, 0.039, 0.039];
/// Border `#2e2b24` subtle grid RGB.
pub const BORDER: [f32; 3] = [0.180, 0.169, 0.141];
/// Amber `#ffb000` accent RGB.
pub const AMBER: [f32; 3] = [1.0, 0.690, 0.0];
/// Emerald `#6bd968` accent RGB.
pub const EMERALD: [f32; 3] = [0.420, 0.851, 0.408];
/// Sky blue `#7cc4ff` accent RGB.
pub const BLUE: [f32; 3] = [0.486, 0.769, 1.0];
/// Coral `#ff5d3b` accent RGB.
pub const CORAL: [f32; 3] = [1.0, 0.365, 0.231];

/// Clamp browser `devicePixelRatio` into `[1.0, 2.0]`, guarding non-finite inputs.
#[must_use]
pub fn capped_dpr(dpr: f64) -> f64 {
    if dpr.is_finite() {
        dpr.clamp(MIN_DPR, MAX_DPR)
    } else {
        MIN_DPR
    }
}

/// Compute bounded physical canvas `(width, height, scale)` from a CSS rect and `dpr`.
///
/// Falls back to `640.0 x 360.0` when `rect_w` or `rect_h` is non-finite or non-positive.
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

/// Deterministic 64-bit xorshift PRNG.
#[derive(Clone, Debug)]
pub struct Xorshift64 {
    state: u64,
}

impl Xorshift64 {
    /// Create a generator from a seed (maps `0` to a non-zero constant).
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

    /// Return the next pseudo-random `u64`.
    pub fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.state = x;
        x
    }

    /// Return a uniform `f32` in `[0.0, 1.0)`.
    pub fn next_f32(&mut self) -> f32 {
        let bits = (self.next_u64() >> 40) as u32;
        (bits as f32) * (1.0 / 16_777_216.0)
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
    pub fn minus(self, o: Self) -> Self {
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

/// Interactive 3D orbital camera with guarded yaw, pitch, and distance.
#[derive(Clone, Debug)]
pub struct Camera3D {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub min_dist: f32,
    pub max_dist: f32,
    pub target: Vec3,
}

impl Camera3D {
    #[must_use]
    pub fn new(yaw: f32, pitch: f32, distance: f32, target: Vec3) -> Self {
        Self {
            yaw,
            pitch: pitch.clamp(-1.35, 1.35),
            distance: distance.clamp(1.2, 20.0),
            min_dist: 1.2,
            max_dist: 20.0,
            target,
        }
    }

    /// Orbit camera by `(d_yaw, d_pitch)` radians, ignoring non-finite deltas.
    pub fn orbit(&mut self, d_yaw: f32, d_pitch: f32) {
        if d_yaw.is_finite() {
            self.yaw = (self.yaw + d_yaw).rem_euclid(std::f32::consts::TAU);
        }
        if d_pitch.is_finite() {
            self.pitch = (self.pitch + d_pitch).clamp(-1.35, 1.35);
        }
    }

    /// Zoom camera multiplicatively, ignoring non-finite or non-positive factors.
    pub fn zoom(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance * factor).clamp(self.min_dist, self.max_dist);
        }
    }

    /// Camera eye position in world space.
    #[must_use]
    pub fn eye_position(&self) -> Vec3 {
        let cp = self.pitch.cos();
        Vec3::new(
            self.target.x + self.distance * cp * self.yaw.sin(),
            self.target.y + self.distance * self.pitch.sin(),
            self.target.z + self.distance * cp * self.yaw.cos(),
        )
    }

    /// Column-major 4x4 perspective * lookAt matrix.
    #[must_use]
    pub fn view_proj_matrix(&self, aspect: f32) -> [f32; 16] {
        let safe_aspect = if aspect.is_finite() && aspect > 0.05 {
            aspect
        } else {
            16.0 / 9.0
        };
        let eye = self.eye_position();
        let proj = perspective(45.0_f32.to_radians(), safe_aspect, 0.05, 120.0);
        let view = look_at(eye, self.target, Vec3::new(0.0, 1.0, 0.0));
        mul_mat4(&proj, &view)
    }
}

fn perspective(fovy: f32, aspect: f32, near: f32, far: f32) -> [f32; 16] {
    let f = 1.0 / (fovy * 0.5).tan();
    let nf = 1.0 / (near - far);
    [
        f / aspect,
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
    ]
}

fn look_at(eye: Vec3, center: Vec3, up: Vec3) -> [f32; 16] {
    let f = center.minus(eye).normalize_or(Vec3::new(0.0, 0.0, -1.0));
    let s = f.cross(up).normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let u = s.cross(f);
    [
        s.x,
        u.x,
        -f.x,
        0.0,
        s.y,
        u.y,
        -f.y,
        0.0,
        s.z,
        u.z,
        -f.z,
        0.0,
        -s.dot(eye),
        -u.dot(eye),
        f.dot(eye),
        1.0,
    ]
}

fn mul_mat4(a: &[f32; 16], b: &[f32; 16]) -> [f32; 16] {
    let mut out = [0.0_f32; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = a[row] * b[col * 4]
                + a[4 + row] * b[col * 4 + 1]
                + a[8 + row] * b[col * 4 + 2]
                + a[12 + row] * b[col * 4 + 3];
        }
    }
    out
}

/// Draw batch of colored 3D primitives emitted by math visualizers.
#[derive(Default, Debug)]
pub struct SceneBatch {
    /// Triangle vertices (`x, y, z, r, g, b, a`).
    pub triangles: Vec<f32>,
    /// Line segment vertices (`x, y, z, r, g, b, a`).
    pub lines: Vec<f32>,
    /// Glowing point vertices (`x, y, z, r, g, b, a`).
    pub points: Vec<f32>,
    /// Base point size in CSS pixels (scaled by DPR in renderer).
    pub point_size: f32,
}

impl SceneBatch {
    #[must_use]
    pub fn new() -> Self {
        Self {
            triangles: Vec::with_capacity(2048),
            lines: Vec::with_capacity(4096),
            points: Vec::with_capacity(2048),
            point_size: 8.0,
        }
    }

    pub fn clear(&mut self) {
        self.triangles.clear();
        self.lines.clear();
        self.points.clear();
    }

    pub fn push_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, rgb: [f32; 3], alpha: f32) {
        push_v(&mut self.triangles, a, rgb, alpha);
        push_v(&mut self.triangles, b, rgb, alpha);
        push_v(&mut self.triangles, c, rgb, alpha);
    }

    pub fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, rgb: [f32; 3], alpha: f32) {
        self.push_tri(a, b, c, rgb, alpha);
        self.push_tri(a, c, d, rgb, alpha);
    }

    pub fn push_line(&mut self, a: Vec3, b: Vec3, rgb: [f32; 3], alpha: f32) {
        push_v(&mut self.lines, a, rgb, alpha);
        push_v(&mut self.lines, b, rgb, alpha);
    }

    pub fn push_point(&mut self, p: Vec3, rgb: [f32; 3], alpha: f32) {
        push_v(&mut self.points, p, rgb, alpha);
    }
}

fn push_v(buf: &mut Vec<f32>, p: Vec3, rgb: [f32; 3], alpha: f32) {
    if p.is_finite() {
        buf.extend_from_slice(&[p.x, p.y, p.z, rgb[0], rgb[1], rgb[2], alpha]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dpr_and_dims_guard_non_finite_inputs() {
        assert!((capped_dpr(0.5) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(1.75) - 1.75).abs() < 1e-12);
        assert!((capped_dpr(4.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(-1.0) - 1.0).abs() < 1e-12);

        assert_eq!(bounded_canvas_dims(f64::NAN, 0.0, 2.0), (1280, 720, 2.0));
        assert_eq!(bounded_canvas_dims(960.0, 540.0, 1.5), (1440, 810, 1.5));
    }

    #[test]
    fn camera_and_batch_stay_finite() {
        let mut cam = Camera3D::new(0.3, 0.4, 3.6, Vec3::default());
        cam.orbit(f32::NAN, f32::INFINITY);
        cam.orbit(0.2, -0.1);
        cam.zoom(-1.0);
        cam.zoom(f32::NAN);
        cam.zoom(1.1);
        let vp = cam.view_proj_matrix(0.0);
        assert!(vp.iter().all(|v| v.is_finite()));
        let vp_ok = cam.view_proj_matrix(16.0 / 9.0);
        assert!(vp_ok.iter().all(|v| v.is_finite()));
        assert_eq!(
            Vec3::default().normalize_or(Vec3::new(0.0, 1.0, 0.0)),
            Vec3::new(0.0, 1.0, 0.0)
        );

        let mut rng = Xorshift64::new(0);
        let sample = rng.next_f32();
        assert!((0.0..1.0).contains(&sample));

        let mut batch = SceneBatch::new();
        let p0 = Vec3::new(0.0, 0.0, 0.0);
        let p1 = Vec3::new(1.0, 0.0, 0.0);
        let p2 = Vec3::new(1.0, 1.0, 0.0);
        let p3 = Vec3::new(0.0, 1.0, 0.0);
        batch.push_quad(p0, p1, p2, p3, AMBER, 0.8);
        batch.push_line(p0, p2, BLUE, 0.9);
        batch.push_point(Vec3::new(f32::NAN, 0.0, 0.0), CORAL, 1.0);
        batch.push_point(p1, EMERALD, 1.0);
        assert_eq!(batch.triangles.len(), 6 * VERTEX_FLOATS);
        assert_eq!(batch.lines.len(), 2 * VERTEX_FLOATS);
        assert_eq!(batch.points.len(), VERTEX_FLOATS);
        batch.clear();
        assert!(batch.triangles.is_empty());
    }
}

#[cfg(test)]
mod zoom_clamp_pins {
    use super::*;

    fn cam_at(distance: f32) -> Camera3D {
        Camera3D::new(0.0, 0.0, distance, Vec3::default())
    }

    #[test]
    fn zoom_ceiling_20_five_percent_either_side_and_at() {
        let mut inside = cam_at(4.0);
        inside.zoom(4.75);
        assert!((inside.distance - 19.0).abs() < 1e-4);
        let mut at = cam_at(4.0);
        at.zoom(5.0);
        assert!((at.distance - 20.0).abs() < 1e-4);
        let mut over = cam_at(4.0);
        over.zoom(5.25);
        assert!((over.distance - 20.0).abs() < 1e-4);
    }

    #[test]
    fn zoom_floor_1_2_five_percent_either_side_and_at() {
        let mut under = cam_at(4.0);
        under.zoom(0.285);
        assert!((under.distance - 1.2).abs() < 1e-4);
        let mut at = cam_at(4.0);
        at.zoom(0.3);
        assert!((at.distance - 1.2).abs() < 1e-4);
        let mut inside = cam_at(4.0);
        inside.zoom(0.315);
        assert!((inside.distance - 1.26).abs() < 1e-4);
    }

    #[test]
    fn zoom_zero_factor_leaves_distance_unchanged() {
        let mut cam = cam_at(4.0);
        cam.zoom(0.0);
        assert!((cam.distance - 4.0).abs() < 1e-6);
    }
}
