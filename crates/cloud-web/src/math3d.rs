//! Minimal 3D vector, matrix, projection, and cinema orbital camera math.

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

/// Smooth Pixar-style cubic ease-in-out curve on `t in [0, 1]`.
#[must_use]
pub fn ease_in_out_cubic(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0);
    if x < 0.5 {
        4.0 * x * x * x
    } else {
        1.0 - (-2.0 * x + 2.0).powi(3) * 0.5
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

    /// Transforms a 4D homogeneous vector `self * v`.
    #[must_use]
    pub fn mul_vec4(self, v: [f32; 4]) -> [f32; 4] {
        let mut out = [0.0_f32; 4];
        for (row, slot) in out.iter_mut().enumerate() {
            *slot = self.m[row] * v[0]
                + self.m[4 + row] * v[1]
                + self.m[8 + row] * v[2]
                + self.m[12 + row] * v[3];
        }
        out
    }
}

/// Smooth eased camera transition between two orbital poses.
#[derive(Debug, Clone, Copy)]
pub struct CameraTween {
    pub from_yaw: f32,
    pub from_pitch: f32,
    pub from_dist: f32,
    pub to_yaw: f32,
    pub to_pitch: f32,
    pub to_dist: f32,
    pub elapsed_s: f32,
    pub duration_s: f32,
}

/// Interactive orbital camera with cinema lens, eased dolly, and living hold.
#[derive(Debug, Clone, Copy)]
pub struct OrbitCamera {
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub target: Vec3,
    pub fov_y_rad: f32,
    pub auto_orbit_speed: f32,
    pub cinema_mode: bool,
    pub base_yaw: f32,
    pub base_dist: f32,
    pub breathe_t: f32,
    pub tween: Option<CameraTween>,
}

impl OrbitCamera {
    /// Interactive web default camera (grounded, zero cropped cubes).
    #[must_use]
    pub const fn new() -> Self {
        Self {
            yaw: 0.58,
            pitch: 0.37,
            distance: 11.4,
            target: Vec3::new(0.0, -0.15, 0.0),
            fov_y_rad: 0.64,
            auto_orbit_speed: 0.16,
            cinema_mode: false,
            base_yaw: 0.58,
            base_dist: 11.4,
            breathe_t: 0.0,
            tween: None,
        }
    }

    /// Pixar educational cinema camera (`?canvas_only=1`): telephoto `35.5 deg` lens,
    /// zero screensaver spin, subtle living breath, clean 3-AZ silhouette separation,
    /// and bottom 210px Coursera caption safe zone.
    #[must_use]
    pub const fn cinema() -> Self {
        Self {
            yaw: 0.26,
            pitch: 0.42,
            distance: 14.4,
            target: Vec3::new(0.0, -0.78, 0.0),
            fov_y_rad: 0.62,
            auto_orbit_speed: 0.0,
            cinema_mode: true,
            base_yaw: 0.26,
            base_dist: 14.4,
            breathe_t: 0.0,
            tween: None,
        }
    }

    /// Starts a smooth cubic-eased dolly/orbit move over `duration_s` seconds.
    pub fn animate_to(&mut self, yaw: f32, pitch: f32, distance: f32, duration_s: f32) {
        if !yaw.is_finite() || !pitch.is_finite() || !distance.is_finite() {
            return;
        }
        let clamped_pitch = pitch.clamp(-0.25, 1.25);
        let clamped_dist = distance.clamp(4.5, 18.0);
        if !duration_s.is_finite() || duration_s <= 0.01 {
            self.yaw = wrap_angle(yaw);
            self.pitch = clamped_pitch;
            self.distance = clamped_dist;
            self.base_yaw = self.yaw;
            self.base_dist = clamped_dist;
            self.tween = None;
            return;
        }
        self.tween = Some(CameraTween {
            from_yaw: self.yaw,
            from_pitch: self.pitch,
            from_dist: self.distance,
            to_yaw: yaw,
            to_pitch: clamped_pitch,
            to_dist: clamped_dist,
            elapsed_s: 0.0,
            duration_s,
        });
    }

    /// Advances smooth auto-orbit, eased cinema tween, or subtle breathing hold.
    pub fn tick(&mut self, dt: f32, dragging: bool) {
        if dragging || !dt.is_finite() {
            return;
        }
        let step = dt.clamp(0.0, 0.2);
        if let Some(mut tw) = self.tween {
            tw.elapsed_s += step;
            let k = ease_in_out_cubic(tw.elapsed_s / tw.duration_s);
            self.yaw = tw.from_yaw + (tw.to_yaw - tw.from_yaw) * k;
            self.pitch = tw.from_pitch + (tw.to_pitch - tw.from_pitch) * k;
            self.distance = tw.from_dist + (tw.to_dist - tw.from_dist) * k;
            if tw.elapsed_s >= tw.duration_s {
                self.yaw = wrap_angle(tw.to_yaw);
                self.base_yaw = self.yaw;
                self.base_dist = tw.to_dist;
                self.breathe_t = 0.0;
                self.tween = None;
            } else {
                self.tween = Some(tw);
            }
            return;
        }
        if self.cinema_mode {
            self.breathe_t += step;
            self.yaw = self.base_yaw + 0.10 * (self.breathe_t * 0.42).sin();
            self.distance = self.base_dist - 0.18 * (self.breathe_t * 0.28).sin();
        } else {
            self.yaw = wrap_angle(self.yaw + self.auto_orbit_speed * step);
        }
    }

    /// Applies pointer drag deltas (in pixels), ignoring non-finite inputs.
    pub fn drag(&mut self, dx: f32, dy: f32) {
        if !dx.is_finite() || !dy.is_finite() {
            return;
        }
        self.tween = None;
        self.yaw = wrap_angle(self.yaw - dx * 0.008);
        self.pitch = (self.pitch + dy * 0.006).clamp(-0.25, 1.25);
        self.base_yaw = self.yaw;
    }

    /// Applies scroll wheel zoom delta, ignoring non-finite inputs.
    pub fn zoom(&mut self, delta_y: f32) {
        if !delta_y.is_finite() || delta_y == 0.0 {
            return;
        }
        self.tween = None;
        let factor = if delta_y > 0.0 { 1.08 } else { 0.92 };
        self.distance = (self.distance * factor).clamp(4.5, 18.0);
        self.base_dist = self.distance;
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
        let proj = Mat4::perspective(self.fov_y_rad, aspect, 0.1, 60.0);
        let view = Mat4::look_at(self.eye(), self.target, Vec3::new(0.0, 1.0, 0.0));
        proj.mul_mat4(view)
    }
}

/// The same angle within half a turn of zero, where `f32` is precise.
fn wrap_angle(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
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
    fn view_projection_and_vec4_produce_finite_entries() {
        let mut cam = OrbitCamera::default();
        cam.tick(0.5, false);
        cam.tick(f32::NAN, false);
        cam.drag(f32::NAN, 1.0);
        cam.zoom(0.0);
        cam.zoom(f32::INFINITY);
        let vp = cam.view_projection(16.0 / 9.0);
        assert!(vp.m.iter().all(|v| v.is_finite()));
        let clip = vp.mul_vec4([0.0, 0.0, 0.0, 1.0]);
        assert!(clip.iter().all(|v| v.is_finite()));
        assert!(clip[3] > 0.0);
        assert_eq!(
            Vec3::new(0.0, 0.0, 0.0).normalize(),
            Vec3::new(0.0, 1.0, 0.0)
        );
        let mid = Vec3::new(0.0, 0.0, 0.0).lerp(Vec3::new(2.0, 4.0, 6.0), 0.5);
        assert_eq!(mid, Vec3::new(1.0, 2.0, 3.0));
    }

    #[test]
    fn orbit_camera_ignores_non_finite_inputs() {
        for mut cam in [OrbitCamera::new(), OrbitCamera::cinema()] {
            let (yaw, pitch, distance) = (cam.yaw, cam.pitch, cam.distance);
            for bad in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
                cam.drag(bad, bad);
                cam.drag(1.0, bad);
                cam.drag(bad, 1.0);
                cam.tick(bad, false);
                cam.zoom(bad);
                cam.animate_to(bad, 0.4, 10.0, 0.5);
                cam.animate_to(0.4, bad, 10.0, 0.5);
                cam.animate_to(0.4, 0.4, bad, 0.5);
            }
            assert_eq!((cam.yaw, cam.pitch, cam.distance), (yaw, pitch, distance));
            assert!(cam.tween.is_none());
            assert!(cam.view_projection(1.5).m.iter().all(|v| v.is_finite()));
        }
    }

    /// Hours of auto-orbit, dragging or scripted moves must not grow the angle: a large `f32`
    /// loses the precision a smooth orbit needs.
    #[test]
    fn yaw_stays_within_one_turn() {
        let one_turn = std::f32::consts::PI + 1e-4;
        let mut cam = OrbitCamera::new();
        for _ in 0..1_000 {
            cam.tick(0.2, false);
            assert!(cam.yaw.abs() <= one_turn, "auto-orbit {}", cam.yaw);
        }
        for _ in 0..100 {
            cam.drag(-500.0, 0.0);
            assert!(cam.yaw.abs() <= one_turn, "drag {}", cam.yaw);
        }
        cam.animate_to(40.0, 0.4, 10.0, 0.0);
        assert!(cam.yaw.abs() <= one_turn, "jump {}", cam.yaw);
        cam.animate_to(40.0, 0.4, 10.0, 0.2);
        cam.tick(0.2, false);
        assert!(cam.yaw.abs() <= one_turn, "tween {}", cam.yaw);
        assert!((cam.yaw.sin() - 40.0_f32.sin()).abs() < 1e-3);
    }

    #[test]
    fn cinema_camera_breathes_and_tweens_smoothly() {
        let mut cam = OrbitCamera::cinema();
        let initial_yaw = cam.yaw;
        cam.tick(0.2, false);
        assert!((cam.yaw - initial_yaw).abs() > 1e-4);

        cam.animate_to(f32::NAN, 0.4, 10.0, 0.5);
        cam.animate_to(0.9, 0.4, 10.5, 0.0);
        assert!((cam.yaw - 0.9).abs() < 1e-5);
        assert!((cam.distance - 10.5).abs() < 1e-5);

        cam.animate_to(0.4, 0.35, 12.0, 0.4);
        cam.tick(0.2, false);
        assert!(cam.tween.is_some());
        cam.tick(0.2, false);
        assert!(cam.tween.is_none());
        assert!((cam.yaw - 0.4).abs() < 1e-4);
        assert!((cam.distance - 12.0).abs() < 1e-4);
        assert!((ease_in_out_cubic(0.25) - 0.0625).abs() < 1e-5);
        assert!((ease_in_out_cubic(0.75) - 0.9375).abs() < 1e-5);
    }
}
