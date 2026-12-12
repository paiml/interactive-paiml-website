//! Lightweight 3D math, quaternion orientation, orbital camera, DPR guards, and Sovereign Stack palette.

/// Maximum `HiDPI` device pixel ratio.
pub const MAX_DPR: f64 = 2.0;

/// Minimum `HiDPI` device pixel ratio.
pub const MIN_DPR: f64 = 1.0;

/// Number of `f32` components per colored 3D vertex (`x, y, z, r, g, b, a`).
pub const VERTEX_FLOATS: usize = 7;

/// Obsidian `#0a0a0a` background RGB.
pub const OBSIDIAN: [f32; 3] = [0.039, 0.039, 0.039];
/// Amber `#ffb000` accent RGB.
pub const AMBER: [f32; 3] = [1.0, 0.690, 0.0];
/// Blue `#7cc4ff` accent RGB.
pub const CYAN: [f32; 3] = [0.486, 0.769, 1.0];
/// Green `#6bd968` accent RGB.
pub const EMERALD: [f32; 3] = [0.420, 0.851, 0.408];
/// Coral `#ff5d3b` accent RGB.
pub const CORAL: [f32; 3] = [1.0, 0.365, 0.231];
/// Light ivory `#ebe7dd` RGB.
pub const IVORY: [f32; 3] = [0.922, 0.906, 0.867];

/// Clamp browser `devicePixelRatio` into `[1.0, 2.0]`, guarding non-finite or non-positive inputs.
#[must_use]
pub fn capped_dpr(dpr: f64) -> f64 {
    if dpr.is_finite() && dpr > 0.0 {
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
    pub fn plus(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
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
    pub fn len_sq(self) -> f32 {
        self.dot(self)
    }

    #[must_use]
    pub fn len(self) -> f32 {
        self.len_sq().sqrt()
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

/// Unit quaternion for gimbal-lock-free 3D rigid-body rotation.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Quat {
    pub w: f32,
    pub x: f32,
    pub y: f32,
    pub z: f32,
}

impl Default for Quat {
    fn default() -> Self {
        Self::IDENTITY
    }
}

impl Quat {
    pub const IDENTITY: Self = Self {
        w: 1.0,
        x: 0.0,
        y: 0.0,
        z: 0.0,
    };

    /// Construct normalized quaternion from axis and angle (radians).
    #[must_use]
    pub fn from_axis_angle(axis: Vec3, angle_rad: f32) -> Self {
        let n = axis.normalize_or(Vec3::new(0.0, 1.0, 0.0));
        let half = angle_rad * 0.5;
        let s = half.sin();
        Self {
            w: half.cos(),
            x: n.x * s,
            y: n.y * s,
            z: n.z * s,
        }
        .normalized()
    }

    /// Return unit-length quaternion, falling back to identity on invalid values.
    #[must_use]
    pub fn normalized(self) -> Self {
        let n2 = self.w * self.w + self.x * self.x + self.y * self.y + self.z * self.z;
        if !n2.is_finite() || n2 < 1e-12 {
            return Self::IDENTITY;
        }
        let inv = 1.0 / n2.sqrt();
        Self {
            w: self.w * inv,
            x: self.x * inv,
            y: self.y * inv,
            z: self.z * inv,
        }
    }

    /// Integrate angular velocity vector `omega` (rad/s) over `dt` seconds.
    #[must_use]
    pub fn integrate(self, omega: Vec3, dt: f32) -> Self {
        if !omega.is_finite() || !dt.is_finite() {
            return self;
        }
        let mag = omega.len();
        if mag < 1e-7 {
            return self;
        }
        let dq = Self::from_axis_angle(omega, mag * dt);
        dq.compose(self).normalized()
    }

    #[must_use]
    pub fn compose(self, o: Self) -> Self {
        Self {
            w: self.w * o.w - self.x * o.x - self.y * o.y - self.z * o.z,
            x: self.w * o.x + self.x * o.w + self.y * o.z - self.z * o.y,
            y: self.w * o.y - self.x * o.z + self.y * o.w + self.z * o.x,
            z: self.w * o.z + self.x * o.y - self.y * o.x + self.z * o.w,
        }
    }

    /// Rotate a 3D vector by this unit quaternion.
    #[must_use]
    pub fn rotate(self, v: Vec3) -> Vec3 {
        let qv = Vec3::new(self.x, self.y, self.z);
        let t = qv.cross(v).scale(2.0);
        v.plus(t.scale(self.w)).plus(qv.cross(t))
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

    /// Rotate camera by delta yaw/pitch radians (ignores non-finite inputs).
    pub fn orbit(&mut self, d_yaw: f32, d_pitch: f32) {
        if d_yaw.is_finite() {
            self.yaw = (self.yaw + d_yaw).rem_euclid(std::f32::consts::TAU);
        }
        if d_pitch.is_finite() {
            self.pitch = (self.pitch + d_pitch).clamp(-1.35, 1.35);
        }
    }

    /// Zoom camera by multiplicative factor (ignores non-finite or non-positive inputs).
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

/// Draw batch of colored 3D primitives emitted by 3D simulations.
#[derive(Default, Debug)]
pub struct SceneBatch {
    /// Triangle vertices (`x, y, z, r, g, b, a`).
    pub triangles: Vec<f32>,
    /// Line segment vertices (`x, y, z, r, g, b, a`).
    pub lines: Vec<f32>,
    /// Glowing point vertices (`x, y, z, r, g, b, a`).
    pub points: Vec<f32>,
    /// Point size in physical pixels (scaled by DPR in renderer).
    pub point_size: f32,
}

impl SceneBatch {
    #[must_use]
    pub fn new() -> Self {
        Self {
            triangles: Vec::with_capacity(4096),
            lines: Vec::with_capacity(4096),
            points: Vec::with_capacity(1024),
            point_size: 7.5,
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

    pub fn push_line(&mut self, a: Vec3, b: Vec3, rgb: [f32; 3], alpha: f32) {
        push_v(&mut self.lines, a, rgb, alpha);
        push_v(&mut self.lines, b, rgb, alpha);
    }

    pub fn push_point(&mut self, p: Vec3, rgb: [f32; 3], alpha: f32) {
        push_v(&mut self.points, p, rgb, alpha);
    }

    /// Push a compact wireframe + shaded octahedron node at `center` with radius `r`.
    pub fn push_octahedron(&mut self, center: Vec3, r: f32, rgb: [f32; 3], alpha: f32) {
        let px = center.plus(Vec3::new(r, 0.0, 0.0));
        let nx = center.plus(Vec3::new(-r, 0.0, 0.0));
        let py = center.plus(Vec3::new(0.0, r, 0.0));
        let ny = center.plus(Vec3::new(0.0, -r, 0.0));
        let pz = center.plus(Vec3::new(0.0, 0.0, r));
        let nz = center.plus(Vec3::new(0.0, 0.0, -r));
        let top_c = [rgb[0] * 0.95, rgb[1] * 0.95, rgb[2] * 0.95];
        let bot_c = [rgb[0] * 0.60, rgb[1] * 0.60, rgb[2] * 0.60];
        for (a, b) in [(px, pz), (pz, nx), (nx, nz), (nz, px)] {
            self.push_tri(py, a, b, top_c, alpha);
            self.push_tri(ny, b, a, bot_c, alpha);
        }
    }

    /// Push a wireframe box over `[min, max]`.
    pub fn push_wire_box(&mut self, min: Vec3, max: Vec3, rgb: [f32; 3], alpha: f32) {
        let c = [
            Vec3::new(min.x, min.y, min.z),
            Vec3::new(max.x, min.y, min.z),
            Vec3::new(max.x, max.y, min.z),
            Vec3::new(min.x, max.y, min.z),
            Vec3::new(min.x, min.y, max.z),
            Vec3::new(max.x, min.y, max.z),
            Vec3::new(max.x, max.y, max.z),
            Vec3::new(min.x, max.y, max.z),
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
        for (i, j) in edges {
            self.push_line(c[i], c[j], rgb, alpha);
        }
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
    fn capped_dpr_and_bounded_dims_guard_bad_inputs() {
        assert!((capped_dpr(0.5) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(1.5) - 1.5).abs() < 1e-12);
        assert!((capped_dpr(3.0) - 2.0).abs() < 1e-12);
        assert!((capped_dpr(-1.0) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(f64::NAN) - 1.0).abs() < 1e-12);
        assert!((capped_dpr(f64::INFINITY) - 1.0).abs() < 1e-12);
        assert_eq!(bounded_canvas_dims(f64::NAN, 0.0, 2.0), (1280, 720, 2.0));
        assert_eq!(bounded_canvas_dims(800.0, 400.0, 1.5), (1200, 600, 1.5));
    }

    #[test]
    fn camera_and_quaternion_preserve_norms_and_finiteness() {
        let mut cam = Camera3D::new(0.4, 0.3, 4.0, Vec3::default());
        cam.orbit(f32::NAN, f32::INFINITY);
        cam.zoom(-2.0);
        cam.zoom(f32::NAN);
        let vp = cam.view_proj_matrix(0.0);
        assert!(vp.iter().all(|v| v.is_finite()));
        let vp2 = cam.view_proj_matrix(16.0 / 9.0);
        assert!(vp2.iter().all(|v| v.is_finite()));
        let fb = Vec3::default().normalize_or(Vec3::new(0.0, 1.0, 0.0));
        assert!((fb.y - 1.0).abs() < 1e-6);

        let v = Vec3::new(1.0, 0.0, 0.0);
        let q = Quat::from_axis_angle(Vec3::new(0.0, 0.0, 1.0), std::f32::consts::FRAC_PI_2);
        let r = q.rotate(v);
        assert!(r.x.abs() < 1e-5 && (r.y - 1.0).abs() < 1e-5 && r.z.abs() < 1e-5);
        let q_bad = Quat {
            w: 0.0,
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }
        .normalized();
        assert_eq!(q_bad, Quat::IDENTITY);
        let q2 = Quat::default().integrate(Vec3::new(0.0, 1.0, 0.0), 0.1);
        assert!((q2.w * q2.w + q2.x * q2.x + q2.y * q2.y + q2.z * q2.z - 1.0).abs() < 1e-5);
        let q3 = q2.integrate(Vec3::new(f32::NAN, 0.0, 0.0), 0.1);
        assert_eq!(q2, q3);
        let q4 = q2.integrate(Vec3::new(0.0, 0.0, 0.0), 0.1);
        assert_eq!(q2, q4);

        let mut batch = SceneBatch::new();
        batch.push_octahedron(Vec3::default(), 0.2, AMBER, 1.0);
        batch.push_wire_box(
            Vec3::new(-1.0, 0.0, -1.0),
            Vec3::new(1.0, 1.0, 1.0),
            CYAN,
            0.5,
        );
        batch.push_point(Vec3::new(f32::NAN, 0.0, 0.0), CORAL, 1.0);
        assert_eq!(batch.triangles.len(), 8 * 3 * VERTEX_FLOATS);
        assert_eq!(batch.lines.len(), 12 * 2 * VERTEX_FLOATS);
        assert!(batch.points.is_empty());
    }
}

#[cfg(test)]
mod canvas_dims_pin_tests {
    use super::*;

    #[test]
    fn bounded_canvas_dims_pins_cap_floor_and_round_tie() {
        // Width 6000 (3000 * 2.0) is clamped down to the 4096 cap.
        assert_eq!(bounded_canvas_dims(3000.0, 100.0, 2.0), (4096, 200, 2.0));
        // Width 4000 (2000 * 2.0) is below the cap and passes through.
        assert_eq!(bounded_canvas_dims(2000.0, 100.0, 2.0), (4000, 200, 2.0));
        // Height 0.4 rounds to 0 and is floored up to 1.
        assert_eq!(bounded_canvas_dims(800.0, 0.4, 1.0), (800, 1, 1.0));
        // Exact tie 100.5 rounds half away from zero, so it goes up to 101.
        assert_eq!(bounded_canvas_dims(100.5, 100.5, 1.0), (101, 101, 1.0));
        // Samples 0.01 each side of the .5 tie round to 100 and 101.
        assert_eq!(bounded_canvas_dims(100.49, 100.51, 1.0), (100, 101, 1.0));
    }

    #[test]
    fn normalize_or_pins_one_micro_threshold() {
        let fallback = Vec3::new(0.0, 1.0, 0.0);
        // Length 0.95e-6 is below the 1e-6 threshold, so the fallback is returned.
        assert_eq!(
            Vec3::new(0.95e-6, 0.0, 0.0).normalize_or(fallback),
            fallback
        );
        // Length 1.05e-6 is above the threshold, so the vector is normalized to unit x.
        let n = Vec3::new(1.05e-6, 0.0, 0.0).normalize_or(fallback);
        assert!((n.x - 1.0).abs() < 1e-5);
        assert!(n.y.abs() < 1e-12 && n.z.abs() < 1e-12);
    }
}

#[cfg(test)]
mod camera_clamp_pin_tests {
    use super::*;
    use std::f32::consts::TAU;

    fn near(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() < tol
    }

    fn at(pitch: f32, distance: f32) -> Camera3D {
        Camera3D::new(0.0, pitch, distance, Vec3::default())
    }

    fn zoomed(factor: f32) -> f32 {
        let mut cam = at(0.0, 4.0);
        cam.zoom(factor);
        cam.distance
    }

    #[test]
    fn new_clamps_pitch_at_1_35() {
        assert!(near(at(1.36, 4.0).pitch, 1.35, 1e-6));
        assert!(near(at(1.34, 4.0).pitch, 1.34, 1e-6));
        assert!(near(at(-1.36, 4.0).pitch, -1.35, 1e-6));
    }

    #[test]
    fn new_clamps_distance_between_1_2_and_20() {
        assert!(near(at(0.0, 1.19).distance, 1.2, 1e-6));
        assert!(near(at(0.0, 1.21).distance, 1.21, 1e-6));
        assert!(near(at(0.0, 20.5).distance, 20.0, 1e-6));
        assert!(near(at(0.0, 19.5).distance, 19.5, 1e-6));
    }

    #[test]
    fn orbit_clamps_pitch_at_1_35_both_signs() {
        let mut up = at(0.0, 4.0);
        up.orbit(0.0, 1.36);
        assert!(near(up.pitch, 1.35, 1e-6));
        let mut down = at(0.0, 4.0);
        down.orbit(0.0, -1.36);
        assert!(near(down.pitch, -1.35, 1e-6));
    }

    #[test]
    fn orbit_wraps_yaw_into_tau() {
        let mut neg = at(0.0, 4.0);
        neg.orbit(-0.1, 0.0);
        assert!(near(neg.yaw, TAU - 0.1, 1e-4));
        let mut over = at(0.0, 4.0);
        over.orbit(TAU + 0.1, 0.0);
        assert!(near(over.yaw, 0.1, 1e-4));
    }

    #[test]
    fn zoom_clamps_distance_between_1_2_and_20() {
        assert!(near(zoomed(0.25), 1.2, 1e-6));
        assert!(near(zoomed(4.9), 19.6, 1e-5));
        assert!(near(zoomed(5.1), 20.0, 1e-6));
        assert!(near(zoomed(0.0), 4.0, 1e-6));
    }
}

#[cfg(test)]
mod quat_camera_guard_pin_tests {
    use super::*;

    #[test]
    fn quat_normalized_pins_one_micro_norm_threshold() {
        // n2 = x * x = 9.025e-13 is below 1e-12, so the identity is returned.
        let low = Quat {
            w: 0.0,
            x: 0.95e-6,
            y: 0.0,
            z: 0.0,
        }
        .normalized();
        assert_eq!(low, Quat::IDENTITY);
        // n2 = 1.1025e-12 is above 1e-12, so x is normalized to 1.0 and w stays 0.
        let high = Quat {
            w: 0.0,
            x: 1.05e-6,
            y: 0.0,
            z: 0.0,
        }
        .normalized();
        assert!((high.x - 1.0).abs() < 1e-5);
        assert!(high.w.abs() < 1e-12);
    }

    #[test]
    fn view_proj_aspect_guard_pins_0_05_fallback_and_inverse_scale() {
        let cam = Camera3D::new(0.4, 0.3, 4.0, Vec3::default());
        let fallback = cam.view_proj_matrix(16.0 / 9.0);
        // 0.05 is not above the 0.05 guard, so the 16/9 fallback is used.
        assert_eq!(cam.view_proj_matrix(0.05), fallback);
        // Element 0 is (f / aspect) * view[0] with view[0] = cos(0.4) > 0,
        // so it scales exactly as 1 / aspect.
        let expect = (16.0 / 9.0) / 0.051;
        let ratio = cam.view_proj_matrix(0.051)[0] / fallback[0];
        assert!((ratio - expect).abs() < 1e-3 * expect);
    }
}

#[cfg(test)]
mod eye_and_compose_order_pin_tests {
    use super::*;
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_6};

    fn close(a: f32, b: f32, tol: f32) -> bool {
        (a - b).abs() < tol
    }

    fn q(w: f32, x: f32, y: f32, z: f32) -> Quat {
        Quat { w, x, y, z }
    }

    #[test]
    fn eye_position_pins_pitch_and_yaw_axes() {
        // yaw 0, pitch PI/6: x = 1, y = 2 + 4 sin(PI/6) = 4, z = 3 + 4 cos(PI/6) = 6.4641016.
        let up = Camera3D::new(0.0, FRAC_PI_6, 4.0, Vec3::new(1.0, 2.0, 3.0));
        let e = up.eye_position();
        assert!(close(e.x, 1.0, 1e-5) && close(e.y, 4.0, 1e-5) && close(e.z, 6.464_101_6, 1e-5));
        // yaw PI/2, pitch 0: x = 4 sin(PI/2) = 4, y = 0, z = 4 cos(PI/2) is near 0.
        let side = Camera3D::new(FRAC_PI_2, 0.0, 4.0, Vec3::default());
        let s = side.eye_position();
        assert!(close(s.x, 4.0, 1e-5) && close(s.y, 0.0, 1e-5) && close(s.z, 0.0, 1e-5));
    }

    #[test]
    fn quat_compose_pins_noncommuting_order() {
        // a = (s, 0, s, 0), b = (s, s, 0, 0) with s = sqrt(1/2); both products are unit.
        let s = 0.5_f32.sqrt();
        let a = q(s, 0.0, s, 0.0);
        let b = q(s, s, 0.0, 0.0);
        let ab = a.compose(b);
        assert!(close(ab.w, 0.5, 1e-6) && close(ab.x, 0.5, 1e-6));
        assert!(close(ab.y, 0.5, 1e-6) && close(ab.z, -0.5, 1e-6));
        let ba = b.compose(a);
        assert!(close(ba.w, 0.5, 1e-6) && close(ba.x, 0.5, 1e-6));
        assert!(close(ba.y, 0.5, 1e-6) && close(ba.z, 0.5, 1e-6));
    }
}

#[cfg(test)]
mod octahedron_shade_pin_tests {
    use super::*;

    fn assert_vertex(buf: &[f32], start: usize, expect: [f32; VERTEX_FLOATS]) {
        for (i, want) in expect.iter().enumerate() {
            assert!((buf[start + i] - want).abs() < 1e-5, "float {}", start + i);
        }
    }
    #[test]
    fn push_octahedron_pins_face_colors_and_alpha() {
        let mut batch = SceneBatch::new();
        batch.push_octahedron(Vec3::default(), 1.0, AMBER, 0.5);
        // Triangle 1: apex py = (0, 1, 0), top colour AMBER * 0.95, alpha 0.5.
        assert_vertex(&batch.triangles, 0, [0.0, 1.0, 0.0, 0.95, 0.6555, 0.0, 0.5]);
        // Triangle 2 starts at float 21: apex ny = (0, -1, 0), bottom colour AMBER * 0.60.
        assert_vertex(&batch.triangles, 21, [0.0, -1.0, 0.0, 0.6, 0.414, 0.0, 0.5]);
    }
}

#[cfg(test)]
mod look_at_perspective_cross_pin_tests {
    use super::*;

    fn near_vec(got: Vec3, want: Vec3) {
        assert!(got.minus(want).len() < 1e-6);
    }

    fn near_mat(got: [f32; 16], want: [f32; 16]) {
        assert!(got.iter().zip(want).all(|(g, w)| (g - w).abs() < 1e-6));
    }

    #[test]
    #[rustfmt::skip]
    fn look_at_and_perspective_pin_exact_matrices() {
        // Eye (0,0,4) at origin: f = (0,0,-1), s = (1,0,0), u = (0,1,0), translation (0,0,-4).
        let view = look_at(Vec3::new(0.0, 0.0, 4.0), Vec3::default(), Vec3::new(0.0, 1.0, 0.0));
        near_mat(view, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, -4.0, 1.0]);
        // fovy PI/2 gives f = 1; near 1 and far 3 give nf = -0.5, so [10] = -2 and [14] = -3.
        let proj = perspective(std::f32::consts::FRAC_PI_2, 1.0, 1.0, 3.0);
        near_mat(proj, [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, -2.0, -1.0, 0.0, 0.0, -3.0, 0.0]);
    }

    #[test]
    fn vec3_cross_dot_and_len_pin_hand_values() {
        let a = Vec3::new(1.0, 2.0, 3.0);
        let b = Vec3::new(4.0, 5.0, 6.0);
        // Cross (2*6 - 3*5, 3*4 - 1*6, 1*5 - 2*4) = (-3, 6, -3); dot 4 + 10 + 18 = 32.
        near_vec(a.cross(b), Vec3::new(-3.0, 6.0, -3.0));
        assert!((a.dot(b) - 32.0).abs() < 1e-6);
        // len_sq = 4 + 9 + 36 = 49, so len = 7.
        assert!((Vec3::new(2.0, 3.0, 6.0).len() - 7.0).abs() < 1e-6);
        // Right-handed: x cross y is z.
        let ax = Vec3::new(1.0, 0.0, 0.0);
        let ay = Vec3::new(0.0, 1.0, 0.0);
        near_vec(ax.cross(ay), Vec3::new(0.0, 0.0, 1.0));
    }
}

#[cfg(test)]
mod wire_box_point_layout_pin_tests {
    use super::*;

    fn assert_floats(buf: &[f32], start: usize, expect: [f32; VERTEX_FLOATS]) {
        for (i, want) in expect.iter().enumerate() {
            assert!((buf[start + i] - want).abs() < 1e-5, "float {}", start + i);
        }
    }

    #[test]
    fn push_wire_box_and_push_point_pin_vertex_layout() {
        let mut batch = SceneBatch::new();
        batch.push_wire_box(Vec3::default(), Vec3::new(1.0, 1.0, 1.0), CYAN, 0.5);
        assert_floats(&batch.lines, 0, [0.0, 0.0, 0.0, 0.486, 0.769, 1.0, 0.5]);
        assert_floats(&batch.lines, 7, [1.0, 0.0, 0.0, 0.486, 0.769, 1.0, 0.5]);
        assert_floats(&batch.lines, 112, [0.0, 0.0, 0.0, 0.486, 0.769, 1.0, 0.5]);
        assert_floats(&batch.lines, 119, [0.0, 0.0, 1.0, 0.486, 0.769, 1.0, 0.5]);
        let mut pts = SceneBatch::new();
        pts.push_point(Vec3::new(2.0, 3.0, 4.0), CORAL, 1.0);
        assert_floats(&pts.points, 0, [2.0, 3.0, 4.0, 1.0, 0.365, 0.231, 1.0]);
    }
}
