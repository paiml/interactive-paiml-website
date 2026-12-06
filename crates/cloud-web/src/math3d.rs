//! Minimal 3D vector, matrix, and orbital camera math.

/// 3-component floating point vector.
#[derive(Debug, Clone, Copy, PartialEq)]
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
    pub fn normalize(self) -> Self {
        let len = self.dot(self).sqrt();
        if len > 1e-6 {
            self.scale(1.0 / len)
        } else {
            Self::new(0.0, 1.0, 0.0)
        }
    }

    #[must_use]
    pub fn lerp(self, o: Self, t: f32) -> Self {
        let c = t.clamp(0.0, 1.0);
        Self::new(
            self.x + (o.x - self.x) * c,
            self.y + (o.y - self.y) * c,
            self.z + (o.z - self.z) * c,
        )
    }
}

impl std::ops::Add for Vec3 {
    type Output = Self;

    fn add(self, o: Self) -> Self {
        Self::new(self.x + o.x, self.y + o.y, self.z + o.z)
    }
}

impl std::ops::Sub for Vec3 {
    type Output = Self;

    fn sub(self, o: Self) -> Self {
        Self::new(self.x - o.x, self.y - o.y, self.z - o.z)
    }
}

/// Column-major 4x4 matrix suitable for WebGL2 uniforms.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Mat4 {
    pub m: [f32; 16],
}

impl Mat4 {
    /// Perspective projection matrix (right-handed, clip z in `[-1, 1]`).
    #[must_use]
    pub fn perspective(fov_y_rad: f32, aspect: f32, near: f32, far: f32) -> Self {
        let f = 1.0 / (fov_y_rad * 0.5).tan();
        let nf = 1.0 / (near - far);
        let a = aspect.max(0.1);
        Self {
            m: [
                f / a,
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

    /// Right-handed look-at view matrix.
    #[must_use]
    pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Self {
        let z = (eye - target).normalize();
        let x = up.cross(z).normalize();
        let y = z.cross(x);
        Self {
            m: [
                x.x,
                y.x,
                z.x,
                0.0,
                x.y,
                y.y,
                z.y,
                0.0,
                x.z,
                y.z,
                z.z,
                0.0,
                -x.dot(eye),
                -y.dot(eye),
                -z.dot(eye),
                1.0,
            ],
        }
    }

    /// Matrix multiplication `self * rhs`.
    #[must_use]
    pub fn mul_mat4(self, rhs: Self) -> Self {
        let mut out = [0.0_f32; 16];
        for col in 0..4 {
            for row in 0..4 {
                let mut sum = 0.0;
                for k in 0..4 {
                    sum += self.m[k * 4 + row] * rhs.m[col * 4 + k];
                }
                out[col * 4 + row] = sum;
            }
        }
        Self { m: out }
    }
}

/// Interactive orbital camera with smooth auto-orbit, drag, and zoom.
#[derive(Debug, Clone, Copy)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
    pub auto_orbit_speed: f32,
}

impl OrbitCamera {
    #[must_use]
    pub const fn new() -> Self {
        Self {
            yaw: 0.65,
            pitch: 0.42,
            distance: 9.2,
            target: Vec3::new(0.0, 0.25, 0.0),
            auto_orbit_speed: 0.22,
        }
    }

    /// Advances smooth auto-orbit when not dragging.
    pub fn tick(&mut self, dt: f32, dragging: bool) {
        if !dragging && dt.is_finite() {
            self.yaw += self.auto_orbit_speed * dt.clamp(0.0, 0.2);
        }
    }

    /// Applies pointer drag deltas (in pixels), ignoring non-finite inputs.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.yaw -= dx * 0.008;
        self.pitch = (self.pitch + dy * 0.006).clamp(-0.25, 1.25);
    }

    /// Applies scroll wheel zoom delta, ignoring non-finite inputs.
    pub fn zoom(&mut self, delta_y: f32) {
        if !delta_y.is_finite() || delta_y == 0.0 {
            return;
        }
        let factor = if delta_y > 0.0 { 1.08 } else { 0.92 };
        self.distance = (self.distance * factor).clamp(4.5, 18.0);
    }

    /// Computes camera eye world position.
    #[must_use]
    pub fn eye(&self) -> Vec3 {
        let cp = self.pitch.cos();
        let x = self.distance * cp * self.yaw.sin();
        let y = self.distance * self.pitch.sin();
        let z = self.distance * cp * self.yaw.cos();
        self.target + Vec3::new(x, y, z)
    }

    /// Computes combined projection * view matrix.
    #[must_use]
    pub fn view_projection(&self, aspect: f32) -> Mat4 {
        let proj = Mat4::perspective(0.75, aspect, 0.1, 60.0);
        let view = Mat4::look_at(self.eye(), self.target, Vec3::new(0.0, 1.0, 0.0));
        proj.mul_mat4(view)
    }
}

impl Default for OrbitCamera {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn orbit_camera_clamps_pitch_and_distance() {
        let mut cam = OrbitCamera::new();
        cam.drag(0.0, 10_000.0);
        assert!((cam.pitch - 1.25).abs() < 1e-5);
        cam.drag(0.0, -10_000.0);
        assert!((cam.pitch + 0.25).abs() < 1e-5);

        for _ in 0..50 {
            cam.zoom(-100.0);
        }
        assert!(cam.distance >= 4.5);
        for _ in 0..50 {
            cam.zoom(100.0);
        }
        assert!(cam.distance <= 18.0);
    }

    #[test]
    fn view_projection_produces_finite_entries() {
        let mut cam = OrbitCamera::new();
        cam.tick(0.5, false);
        let vp = cam.view_projection(16.0 / 9.0);
        assert!(vp.m.iter().all(|v| v.is_finite()));
    }

    #[test]
    fn orbit_camera_ignores_non_finite_inputs() {
        let mut cam = OrbitCamera::new();
        let initial_yaw = cam.yaw;
        let initial_pitch = cam.pitch;
        let initial_dist = cam.distance;

        cam.drag(f32::NAN, f32::NAN);
        cam.drag(f32::INFINITY, f32::NEG_INFINITY);
        cam.tick(f32::NAN, false);
        cam.tick(f32::INFINITY, false);
        cam.zoom(f32::NAN);
        cam.zoom(f32::INFINITY);

        assert_eq!(cam.yaw, initial_yaw);
        assert_eq!(cam.pitch, initial_pitch);
        assert_eq!(cam.distance, initial_dist);
        assert!(cam.view_projection(1.5).m.iter().all(|v| v.is_finite()));
    }
}
