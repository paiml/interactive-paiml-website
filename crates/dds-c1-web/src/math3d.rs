//! Lightweight 3D math, orbital camera, Sovereign Obsidian + Amber-Gold tokens, and scene batch.

/// Maximum `HiDPI` device pixel ratio.
pub const MAX_DPR: f64 = 2.0;

/// Minimum `HiDPI` device pixel ratio.
pub const MIN_DPR: f64 = 1.0;

/// Floats per vertex: `pos(3) + norm(3) + rgba(4) = 10`.
pub const VERTEX_FLOATS: usize = 10;

/// Sovereign AI Stack `site/content/tokens.toml` exact RGB palette.
pub const OBSIDIAN: [f32; 3] = [0.039, 0.039, 0.039]; // #0a0a0a
pub const SURFACE: [f32; 3] = [0.063, 0.063, 0.063]; // #101010
pub const ELEV: [f32; 3] = [0.086, 0.086, 0.086]; // #161616
pub const BORDER: [f32; 3] = [0.180, 0.169, 0.141]; // #2e2b24
pub const TEXT_PRIMARY: [f32; 3] = [0.922, 0.906, 0.867]; // #ebe7dd
pub const TEXT_MUTED: [f32; 3] = [0.604, 0.584, 0.541]; // #9a958a
pub const AMBER: [f32; 3] = [1.000, 0.690, 0.000]; // #ffb000
pub const EMERALD: [f32; 3] = [0.420, 0.851, 0.408]; // #6bd968
pub const BLUE: [f32; 3] = [0.486, 0.769, 1.000]; // #7cc4ff
pub const CORAL: [f32; 3] = [1.000, 0.365, 0.231]; // #ff5d3b

/// Linearly blend two RGB triples by `t` clamped to `[0.0, 1.0]`.
#[must_use]
pub fn lerp_rgb(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let u = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * u,
        a[1] + (b[1] - a[1]) * u,
        a[2] + (b[2] - a[2]) * u,
    ]
}

/// Smooth cubic ease-out `1 - (1 - t)^3`.
#[must_use]
pub fn ease_out_cubic(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - u * u * u
}

/// Smoothstep `3t^2 - 2t^3`.
#[must_use]
pub fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let span = edge1 - edge0;
    if span.abs() < 1e-6 {
        return if x >= edge1 { 1.0 } else { 0.0 };
    }
    let u = ((x - edge0) / span).clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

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
#[must_use]
pub fn bounded_canvas_dims(rect_w: f64, rect_h: f64, dpr: f64) -> (u32, u32, f64) {
    let scale = capped_dpr(dpr);
    let rw = if rect_w.is_finite() && rect_w > 0.0 {
        rect_w
    } else {
        960.0
    };
    let rh = if rect_h.is_finite() && rect_h > 0.0 {
        rect_h
    } else {
        540.0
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
    #[allow(clippy::should_implement_trait)]
    pub fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }

    #[must_use]
    #[allow(clippy::should_implement_trait)]
    pub fn sub(self, o: Self) -> Self {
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
    pub fn lerp(self, o: Self, t: f32) -> Self {
        let u = t.clamp(0.0, 1.0);
        Self::new(
            self.x + (o.x - self.x) * u,
            self.y + (o.y - self.y) * u,
            self.z + (o.z - self.z) * u,
        )
    }
}

/// Minimum orbital camera distance (world units), shared by `Camera3D` and `setParams`.
pub const CAMERA_MIN_DISTANCE: f32 = 1.6;

/// Maximum orbital camera distance (world units), shared by `Camera3D` and `setParams`.
pub const CAMERA_MAX_DISTANCE: f32 = 28.0;

/// Interactive 3D orbital camera with guarded yaw, pitch, and distance.
#[derive(Clone, Debug)]
pub struct Camera3D {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
    pub fov_deg: f32,
}

impl Camera3D {
    #[must_use]
    pub fn new(yaw: f32, pitch: f32, distance: f32, target: Vec3) -> Self {
        Self {
            yaw,
            pitch: pitch.clamp(-1.35, 1.35),
            distance: distance.clamp(CAMERA_MIN_DISTANCE, CAMERA_MAX_DISTANCE),
            target,
            fov_deg: 42.0,
        }
    }

    /// Orbit camera by `(d_yaw, d_pitch)` radians.
    pub fn orbit(&mut self, d_yaw: f32, d_pitch: f32) {
        if d_yaw.is_finite() {
            self.yaw = (self.yaw + d_yaw).rem_euclid(std::f32::consts::TAU);
        }
        if d_pitch.is_finite() {
            self.pitch = (self.pitch + d_pitch).clamp(-1.35, 1.35);
        }
    }

    /// Zoom camera multiplicatively.
    pub fn zoom(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance =
                (self.distance * factor).clamp(CAMERA_MIN_DISTANCE, CAMERA_MAX_DISTANCE);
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
        let proj = perspective(self.fov_deg.to_radians(), safe_aspect, 0.08, 120.0);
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
    let f = center.sub(eye).normalize_or(Vec3::new(0.0, 0.0, -1.0));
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

/// Multi-pass WebGL2 vertex buffer batch (solid lit meshes, translucent glass, crisp lines, bokeh particles).
#[derive(Clone, Debug, Default)]
pub struct SceneBatch {
    pub solid_tris: Vec<f32>,
    pub glass_tris: Vec<f32>,
    pub lines: Vec<f32>,
    pub points: Vec<f32>,
    pub point_size: f32,
}

impl SceneBatch {
    #[must_use]
    pub fn new() -> Self {
        Self {
            solid_tris: Vec::with_capacity(24_000),
            glass_tris: Vec::with_capacity(4_000),
            lines: Vec::with_capacity(8_000),
            points: Vec::with_capacity(12_000),
            point_size: 8.0,
        }
    }

    pub fn clear(&mut self) {
        self.solid_tris.clear();
        self.glass_tris.clear();
        self.lines.clear();
        self.points.clear();
        self.point_size = 8.0;
    }

    pub fn push_solid_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, norm: Vec3, rgba: [f32; 4]) {
        push_vert(&mut self.solid_tris, a, norm, rgba);
        push_vert(&mut self.solid_tris, b, norm, rgba);
        push_vert(&mut self.solid_tris, c, norm, rgba);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn push_solid_tri_smooth(
        &mut self,
        a: Vec3,
        na: Vec3,
        b: Vec3,
        nb: Vec3,
        c: Vec3,
        nc: Vec3,
        rgba: [f32; 4],
    ) {
        push_vert(&mut self.solid_tris, a, na, rgba);
        push_vert(&mut self.solid_tris, b, nb, rgba);
        push_vert(&mut self.solid_tris, c, nc, rgba);
    }

    pub fn push_glass_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, norm: Vec3, rgba: [f32; 4]) {
        push_vert(&mut self.glass_tris, a, norm, rgba);
        push_vert(&mut self.glass_tris, b, norm, rgba);
        push_vert(&mut self.glass_tris, c, norm, rgba);
    }

    pub fn push_line(&mut self, a: Vec3, b: Vec3, rgba: [f32; 4]) {
        let z = Vec3::new(0.0, 1.0, 0.0);
        push_vert(&mut self.lines, a, z, rgba);
        push_vert(&mut self.lines, b, z, rgba);
    }

    pub fn push_point(&mut self, p: Vec3, rgba: [f32; 4]) {
        let z = Vec3::new(0.0, 1.0, 0.0);
        push_vert(&mut self.points, p, z, rgba);
    }

    #[must_use]
    pub fn total_vertices(&self) -> usize {
        (self.solid_tris.len() + self.glass_tris.len() + self.lines.len() + self.points.len())
            / VERTEX_FLOATS
    }
}

fn push_vert(dst: &mut Vec<f32>, p: Vec3, n: Vec3, rgba: [f32; 4]) {
    dst.extend_from_slice(&[
        p.x, p.y, p.z, n.x, n.y, n.z, rgba[0], rgba[1], rgba[2], rgba[3],
    ]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn math3d_camera_and_batch_invariants() {
        assert_eq!(capped_dpr(f64::NAN), MIN_DPR);
        assert_eq!(capped_dpr(4.0), MAX_DPR);
        assert_eq!(bounded_canvas_dims(-1.0, 0.0, 1.0), (960, 540, 1.0));
        assert_eq!(bounded_canvas_dims(1920.0, 1080.0, 1.0), (1920, 1080, 1.0));

        let c = lerp_rgb(OBSIDIAN, AMBER, 0.5);
        assert!(c[0] > 0.4 && c[1] > 0.3);
        assert!((ease_out_cubic(1.0) - 1.0).abs() < 1e-6);
        assert_eq!(smoothstep(1.0, 1.0, 0.5), 0.0);
        assert_eq!(smoothstep(1.0, 1.0, 1.5), 1.0);
        assert!((smoothstep(0.0, 1.0, 0.5) - 0.5).abs() < 1e-6);

        let v0 = Vec3::new(0.0, 0.0, 0.0);
        let up = Vec3::new(0.0, 1.0, 0.0);
        assert_eq!(v0.normalize_or(up), up);
        assert_eq!(up.add(v0), up);
        assert_eq!(v0.lerp(up, 0.5), Vec3::new(0.0, 0.5, 0.0));

        let mut cam = Camera3D::new(0.5, 0.3, 8.0, v0);
        cam.orbit(0.2, 0.1);
        cam.orbit(f32::NAN, f32::INFINITY);
        cam.zoom(1.1);
        cam.zoom(-1.0);
        let m_ok = cam.view_proj_matrix(16.0 / 9.0);
        let m_bad = cam.view_proj_matrix(f32::NAN);
        assert!(m_ok.iter().all(|x| x.is_finite()));
        assert!(m_bad.iter().all(|x| x.is_finite()));

        let mut batch = SceneBatch::new();
        batch.push_solid_tri(
            v0,
            up,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            [1.0; 4],
        );
        batch.push_solid_tri_smooth(v0, up, up, up, Vec3::new(1.0, 0.0, 0.0), up, [1.0; 4]);
        batch.push_glass_tri(
            v0,
            up,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 0.0, 1.0),
            [1.0; 4],
        );
        batch.push_line(v0, up, [1.0; 4]);
        batch.push_point(up, [1.0; 4]);
        assert_eq!(batch.total_vertices(), 12);
        batch.clear();
        assert_eq!(batch.total_vertices(), 0);
    }
}

#[cfg(test)]
mod math3d_canvas_dims_pins {
    use super::*;

    #[test]
    fn bounded_canvas_dims_pins_4096_cap_and_dpr_bounds() {
        let (w, h, scale) = bounded_canvas_dims(4262.0, 1080.0, 1.0);
        assert_eq!((w, h), (4096, 1080));
        assert!((scale - 1.0).abs() < 1e-9);

        let (w, h, scale) = bounded_canvas_dims(3932.0, 1080.0, 1.0);
        assert_eq!((w, h), (3932, 1080));
        assert!((scale - 1.0).abs() < 1e-9);

        let (w, h, scale) = bounded_canvas_dims(1920.0, 1080.0, 2.08);
        assert_eq!((w, h), (3840, 2160));
        assert!((scale - 2.0).abs() < 1e-9);

        let (w, h, scale) = bounded_canvas_dims(1920.0, 1080.0, 1.92);
        assert_eq!((w, h), (3686, 2074));
        assert!((scale - 1.92).abs() < 1e-9);
    }
}
