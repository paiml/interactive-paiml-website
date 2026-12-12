//! 3D camera, scene batch, deterministic PRNG, and Obsidian+Amber-Gold palette for `chaos-web`.

use std::f32::consts::PI;

pub const VERTEX_FLOATS: usize = 7;
pub const MIN_DPR: f64 = 1.0;
pub const MAX_DPR: f64 = 2.0;

pub const OBSIDIAN: [f32; 4] = [0.039, 0.039, 0.039, 1.0];
pub const AMBER_GOLD: [f32; 4] = [1.0, 0.690, 0.0, 1.0];
pub const CYAN: [f32; 4] = [0.486, 0.769, 1.0, 1.0];
pub const EMERALD: [f32; 4] = [0.420, 0.851, 0.408, 1.0];
pub const CORAL: [f32; 4] = [1.0, 0.365, 0.231, 1.0];
pub const BORDER_DIM: [f32; 4] = [0.180, 0.169, 0.141, 0.85];
pub const INK_LIGHT: [f32; 4] = [0.922, 0.906, 0.867, 1.0];

/// Clamp DPR to `[1.0, 2.0]` for sharp HiDPI canvases without GPU/memory blowup.
#[must_use]
pub fn capped_dpr(raw: f64) -> f64 {
    if raw.is_finite() && raw > 0.0 {
        raw.clamp(MIN_DPR, MAX_DPR)
    } else {
        MIN_DPR
    }
}

/// Compute bounded pixel canvas dimensions `(w, h, scale)`.
#[must_use]
pub fn bounded_canvas_dims(css_w: f64, css_h: f64, raw_dpr: f64) -> (u32, u32, f64) {
    let scale = capped_dpr(raw_dpr);
    let w = if css_w.is_finite() && css_w >= 1.0 {
        css_w
    } else {
        640.0
    };
    let h = if css_h.is_finite() && css_h >= 1.0 {
        css_h
    } else {
        360.0
    };
    (
        (w * scale).round().clamp(1.0, 2560.0) as u32,
        (h * scale).round().clamp(1.0, 1440.0) as u32,
        scale,
    )
}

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
    pub fn norm(self) -> f32 {
        self.dot(self).sqrt()
    }

    #[must_use]
    pub fn normalize(self) -> Self {
        let n = self.norm();
        if n > 1e-8 {
            self.scale(1.0 / n)
        } else {
            Self::new(0.0, 1.0, 0.0)
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Camera3D {
    pub target: Vec3,
    pub yaw: f32,
    pub pitch: f32,
    pub distance: f32,
    pub fov_rad: f32,
}

impl Camera3D {
    #[must_use]
    pub const fn new(target: Vec3, yaw: f32, pitch: f32, distance: f32) -> Self {
        Self {
            target,
            yaw,
            pitch,
            distance,
            fov_rad: 45.0 * PI / 180.0,
        }
    }

    pub fn orbit(&mut self, d_yaw: f32, d_pitch: f32) {
        if d_yaw.is_finite() {
            self.yaw += d_yaw;
        }
        if d_pitch.is_finite() {
            self.pitch = (self.pitch + d_pitch).clamp(-1.42, 1.42);
        }
    }

    pub fn zoom(&mut self, factor: f32) {
        if factor.is_finite() && factor > 0.0 {
            self.distance = (self.distance * factor).clamp(1.2, 60.0);
        }
    }

    #[must_use]
    pub fn view_proj_matrix(&self, aspect: f32) -> [f32; 16] {
        let cp = self.pitch.cos();
        let eye = Vec3::new(
            self.target.x + self.distance * cp * self.yaw.sin(),
            self.target.y + self.distance * self.pitch.sin(),
            self.target.z + self.distance * cp * self.yaw.cos(),
        );
        let f = self.target.vsub(eye).normalize();
        let s = f.cross(Vec3::new(0.0, 1.0, 0.0)).normalize();
        let u = s.cross(f);
        let view = [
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
        ];
        let a = if aspect.is_finite() && aspect > 0.05 {
            aspect
        } else {
            16.0 / 9.0
        };
        let g = 1.0 / (self.fov_rad * 0.5).tan();
        let (near, far) = (0.08f32, 180.0f32);
        let nf = 1.0 / (near - far);
        let proj = [
            g / a,
            0.0,
            0.0,
            0.0,
            0.0,
            g,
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
        ];
        let mut out = [0.0f32; 16];
        for c in 0..4 {
            for r in 0..4 {
                out[c * 4 + r] = proj[r] * view[c * 4]
                    + proj[4 + r] * view[c * 4 + 1]
                    + proj[8 + r] * view[c * 4 + 2]
                    + proj[12 + r] * view[c * 4 + 3];
            }
        }
        out
    }
}

#[derive(Clone, Debug, Default)]
pub struct SceneBatch {
    pub lines: Vec<f32>,
    pub points: Vec<f32>,
    pub point_size: f32,
}

impl SceneBatch {
    #[must_use]
    pub fn new() -> Self {
        Self {
            lines: Vec::with_capacity(2048),
            points: Vec::with_capacity(256),
            point_size: 7.0,
        }
    }

    pub fn clear(&mut self) {
        self.lines.clear();
        self.points.clear();
    }

    pub fn push_line(&mut self, a: Vec3, b: Vec3, col: [f32; 4]) {
        self.lines.extend_from_slice(&[
            a.x, a.y, a.z, col[0], col[1], col[2], col[3], b.x, b.y, b.z, col[0], col[1], col[2],
            col[3],
        ]);
    }

    pub fn push_point(&mut self, p: Vec3, col: [f32; 4]) {
        self.points
            .extend_from_slice(&[p.x, p.y, p.z, col[0], col[1], col[2], col[3]]);
    }

    pub fn push_ring(&mut self, center: Vec3, radius: f32, segs: usize, col: [f32; 4]) {
        for i in 0..segs {
            let a0 = (i as f32 / segs as f32) * std::f32::consts::TAU;
            let a1 = ((i + 1) as f32 / segs as f32) * std::f32::consts::TAU;
            self.push_line(
                Vec3::new(
                    center.x + radius * a0.cos(),
                    center.y,
                    center.z + radius * a0.sin(),
                ),
                Vec3::new(
                    center.x + radius * a1.cos(),
                    center.y,
                    center.z + radius * a1.sin(),
                ),
                col,
            );
        }
    }
}

#[cfg(test)]
mod cm_580_geometry_pins {
    use super::*;

    fn zoomed(factor: f32) -> f32 {
        let mut cam = Camera3D::new(Vec3::default(), 0.0, 0.0, 10.0);
        cam.zoom(factor);
        cam.distance
    }

    #[test]
    fn cross_is_right_handed_and_zero_normalizes_to_up() {
        let c = Vec3::new(1.0, 2.0, 3.0).cross(Vec3::new(4.0, 5.0, 6.0));
        assert!((c.x + 3.0).abs() < 1e-5 && (c.y - 6.0).abs() < 1e-5);
        assert!((c.z + 3.0).abs() < 1e-5);
        assert!((Vec3::default().normalize().y - 1.0).abs() < 1e-5);
    }

    #[test]
    fn zoom_clamps_floor_and_ceiling() {
        assert!((zoomed(0.0) - 10.0).abs() < 1e-5);
        assert!((zoomed(0.115) - 1.2).abs() < 1e-5);
        assert!((zoomed(0.125) - 1.25).abs() < 1e-5);
        assert!((zoomed(5.8) - 58.0).abs() < 1e-4);
        assert!((zoomed(6.2) - 60.0).abs() < 1e-5);
    }

    #[test]
    fn push_ring_zero_segments_adds_nothing_one_segment_closes_turn() {
        let mut none = SceneBatch::new();
        none.push_ring(Vec3::default(), 1.0, 0, CYAN);
        assert!(none.lines.is_empty());
        let mut one = SceneBatch::new();
        one.push_ring(Vec3::default(), 1.0, 1, CYAN);
        assert_eq!(one.lines.len(), 14);
        assert!((one.lines[0] - 1.0).abs() < 1e-5 && one.lines[2].abs() < 1e-5);
        assert!((one.lines[7] - 1.0).abs() < 1e-5 && one.lines[9].abs() < 1e-5);
    }
}
#[cfg(test)]
mod ipw_629_orbit_pins {
    use super::*;
    #[test]
    fn orbit_clamps_pitch_to_1_42_and_adds_yaw() {
        let mut cam = Camera3D::new(Vec3::default(), 0.0, 0.0, 10.0);
        cam.orbit(0.25, 2.0);
        assert!((cam.yaw - 0.25).abs() < 1e-6 && (cam.pitch - 1.42).abs() < 1e-6);
        cam.orbit(0.0, -3.0);
        assert!((cam.yaw - 0.25).abs() < 1e-6 && (cam.pitch + 1.42).abs() < 1e-6);
    }
    #[test]
    fn orbit_pitch_within_5_percent_of_bound() {
        let mut cam = Camera3D::new(Vec3::default(), 0.0, 0.0, 10.0);
        cam.orbit(0.0, 1.40);
        assert!((cam.pitch - 1.40).abs() < 1e-6);
        cam.orbit(0.0, 0.05);
        assert!((cam.pitch - 1.42).abs() < 1e-6);
    }
    #[test]
    fn orbit_pitch_within_5_percent_of_lower_bound() {
        let mut inside = Camera3D::new(Vec3::default(), 0.0, 0.0, 10.0);
        inside.orbit(0.0, -1.40);
        assert!((inside.pitch + 1.40).abs() < 1e-6);
        let mut outside = Camera3D::new(Vec3::default(), 0.0, 0.0, 10.0);
        outside.orbit(0.0, -1.45);
        assert!((outside.pitch + 1.42).abs() < 1e-6);
    }
}
#[cfg(test)]
mod ipw_715_canvas_dims_pins {
    use super::*;

    #[test]
    fn bounded_canvas_dims_caps_width_and_height_at_dpr_one() {
        let (width, height, _scale) = bounded_canvas_dims(2432.0, 1368.0, 1.0);
        assert_eq!(width, 2432);
        assert_eq!(height, 1368);
        let (capped_width, capped_height, _scale) = bounded_canvas_dims(2688.0, 1512.0, 1.0);
        assert_eq!(capped_width, 2560);
        assert_eq!(capped_height, 1440);
    }

    #[test]
    fn bounded_canvas_dims_css_fallback_within_5_percent_of_one() {
        let (below_width, _, _) = bounded_canvas_dims(0.95, 360.0, 1.0);
        assert_eq!(below_width, 640);
        let (above_width, _, _) = bounded_canvas_dims(1.05, 360.0, 1.0);
        assert_eq!(above_width, 1);
        let (_, below_height, _) = bounded_canvas_dims(640.0, 0.95, 1.0);
        assert_eq!(below_height, 360);
    }
}
