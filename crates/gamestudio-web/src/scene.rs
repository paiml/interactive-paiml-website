//! Unified pure-Rust 2D Ortho & 3D Perspective clip-space + clipped NDC line scene builder.
//! Emits ONE shared vertex format (`[x, y, z, w, r, g, b, a]`) used by both WebGL2 and Canvas2D.

use std::f32::consts::TAU;

use crate::contracts::{evaluate_all, ContractStatus};
use crate::engine::Engine;
use crate::spec::{
    Physics, Projection, Topology, ARENA_HALF, BALL_RADIUS, BOSS_RADIUS, PADDLE_HALF_H,
    PADDLE_HALF_W, PLAYER_RADIUS,
};

/// Floats per vertex (`x, y, z, w, r, g, b, a`).
pub const VERTEX_FLOATS: usize = 8;
const NEAR: f32 = 0.25;
const FAR: f32 = 80.0;

/// Resolved design-token RGBA palette (zero hard-coded competing hexes).
#[derive(Clone, Copy, Debug)]
pub struct Palette {
    pub bg_ground: [f32; 4],
    pub bg_surface: [f32; 4],
    pub border_subtle: [f32; 4],
    pub text_primary: [f32; 4],
    pub accent: [f32; 4],
    pub green: [f32; 4],
    pub blue: [f32; 4],
    pub coral: [f32; 4],
}

impl Palette {
    /// Fallback obsidian + amber numeric palette if CSS variables are unavailable.
    pub fn default_obsidian() -> Self {
        Self {
            bg_ground: [0.039, 0.039, 0.039, 1.0],
            bg_surface: [0.063, 0.063, 0.063, 1.0],
            border_subtle: [0.180, 0.169, 0.141, 1.0],
            text_primary: [0.922, 0.906, 0.867, 1.0],
            accent: [1.000, 0.690, 0.000, 1.0],
            green: [0.420, 0.851, 0.408, 1.0],
            blue: [0.486, 0.769, 1.000, 1.0],
            coral: [1.000, 0.365, 0.231, 1.0],
        }
    }
}

/// Interactive camera inspect offset (used for mouse orbit & wheel zoom in 3D Perspective).
#[derive(Clone, Copy, Debug)]
pub struct CameraOffset {
    pub yaw_offset: f32,
    pub pitch: f32,
    pub pull_back: f32,
}

impl Default for CameraOffset {
    fn default() -> Self {
        Self {
            yaw_offset: 0.0,
            pitch: -0.05,
            pull_back: 0.0,
        }
    }
}

impl CameraOffset {
    pub fn orbit(&mut self, dx: f32, dy: f32) {
        if dx.is_finite() {
            self.yaw_offset += dx * 0.008;
        }
        if dy.is_finite() {
            self.pitch = (self.pitch - dy * 0.006).clamp(-0.9, 0.7);
        }
    }

    pub fn zoom(&mut self, delta_y: f32) {
        if delta_y.is_finite() {
            self.pull_back = (self.pull_back + delta_y * 0.015).clamp(0.0, 14.0);
        }
    }
}

/// Unified render batch consumed by the single WebGL2 context or initial-mount Canvas2D fallback.
#[derive(Clone, Debug, Default)]
pub struct SceneBatch {
    pub tris_clip: Vec<f32>,
    pub lines_ndc: Vec<f32>,
    pub hud_lines_ndc: Vec<f32>,
}

impl SceneBatch {
    pub fn new() -> Self {
        Self {
            tris_clip: Vec::with_capacity(2048),
            lines_ndc: Vec::with_capacity(4096),
            hud_lines_ndc: Vec::with_capacity(1024),
        }
    }

    pub fn clear(&mut self) {
        self.tris_clip.clear();
        self.lines_ndc.clear();
        self.hud_lines_ndc.clear();
    }

    fn push_vert(buf: &mut Vec<f32>, p: [f32; 4], c: [f32; 4]) {
        buf.extend_from_slice(&[p[0], p[1], p[2], p[3], c[0], c[1], c[2], c[3]]);
    }

    pub fn push_tri_clip(&mut self, a: [f32; 4], b: [f32; 4], c: [f32; 4], col: [f32; 4]) {
        Self::push_vert(&mut self.tris_clip, a, col);
        Self::push_vert(&mut self.tris_clip, b, col);
        Self::push_vert(&mut self.tris_clip, c, col);
    }

    pub fn push_line_ndc(&mut self, a: [f32; 3], b: [f32; 3], col: [f32; 4]) {
        Self::push_vert(&mut self.lines_ndc, [a[0], a[1], a[2], 1.0], col);
        Self::push_vert(&mut self.lines_ndc, [b[0], b[1], b[2], 1.0], col);
    }

    pub fn push_hud_line(&mut self, ax: f32, ay: f32, bx: f32, by: f32, col: [f32; 4]) {
        Self::push_vert(&mut self.hud_lines_ndc, [ax, ay, 0.0, 1.0], col);
        Self::push_vert(&mut self.hud_lines_ndc, [bx, by, 0.0, 1.0], col);
    }
}

/// Clamp canvas pixel dimensions with bounded HiDPI DPR `[1.0, 2.0]`.
pub fn bounded_canvas_dims(css_w: f64, css_h: f64, raw_dpr: f64) -> (u32, u32, f64) {
    let dpr = if raw_dpr.is_finite() && raw_dpr > 0.0 {
        raw_dpr.clamp(1.0, 2.0)
    } else {
        1.0
    };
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
        (w * dpr).round().clamp(1.0, 2560.0) as u32,
        (h * dpr).round().clamp(1.0, 1440.0) as u32,
        dpr,
    )
}

fn world_shift(v: f32, topology: Topology) -> f32 {
    if topology == Topology::FlatTorus {
        v - ARENA_HALF
    } else {
        v
    }
}

#[derive(Clone, Copy)]
struct Cam3D {
    eye: [f32; 3],
    right: [f32; 3],
    up: [f32; 3],
    fwd: [f32; 3],
    gx: f32,
    gy: f32,
    a: f32,
    b: f32,
}

impl Cam3D {
    fn from_engine(e: &Engine, off: CameraOffset, aspect: f32) -> Self {
        let px = world_shift(e.px, e.spec.topology);
        let pz = world_shift(e.pz, e.spec.topology);
        let yaw = e.yaw + off.yaw_offset;
        let cp = off.pitch.cos();
        let fwd = [cp * yaw.cos(), off.pitch.sin(), cp * yaw.sin()];
        // World up = (0, 1, 0); right = normalize(fwd x world_up)
        let rx_raw = -fwd[2];
        let rz_raw = fwd[0];
        let rmag = (rx_raw * rx_raw + rz_raw * rz_raw).sqrt().max(1e-6);
        let right = [rx_raw / rmag, 0.0, rz_raw / rmag];
        let up = [
            right[1] * fwd[2] - right[2] * fwd[1],
            right[2] * fwd[0] - right[0] * fwd[2],
            right[0] * fwd[1] - right[1] * fwd[0],
        ];
        let eye = [
            px - fwd[0] * off.pull_back,
            1.45 + off.pull_back * 0.35,
            pz - fwd[2] * off.pull_back,
        ];
        let safe_aspect = if aspect.is_finite() && aspect > 0.1 {
            aspect
        } else {
            16.0 / 9.0
        };
        let fov = 58.0_f32.to_radians();
        let gy = 1.0 / (fov * 0.5).tan();
        let gx = gy / safe_aspect;
        let nf = 1.0 / (NEAR - FAR);
        Self {
            eye,
            right,
            up,
            fwd,
            gx,
            gy,
            a: (FAR + NEAR) * nf,
            b: 2.0 * FAR * NEAR * nf,
        }
    }

    fn to_cam(self, p: [f32; 3]) -> [f32; 3] {
        let d = [p[0] - self.eye[0], p[1] - self.eye[1], p[2] - self.eye[2]];
        let xc = d[0] * self.right[0] + d[1] * self.right[1] + d[2] * self.right[2];
        let yc = d[0] * self.up[0] + d[1] * self.up[1] + d[2] * self.up[2];
        let zc = -(d[0] * self.fwd[0] + d[1] * self.fwd[1] + d[2] * self.fwd[2]);
        [xc, yc, zc]
    }

    fn to_clip(self, p: [f32; 3]) -> [f32; 4] {
        let c = self.to_cam(p);
        [
            c[0] * self.gx,
            c[1] * self.gy,
            c[2] * self.a + self.b,
            -c[2],
        ]
    }

    fn push_clipped_line(&self, batch: &mut SceneBatch, a: [f32; 3], b: [f32; 3], col: [f32; 4]) {
        let mut ca = self.to_cam(a);
        let mut cb = self.to_cam(b);
        let limit = -NEAR;
        if ca[2] > limit && cb[2] > limit {
            return;
        }
        if ca[2] > limit {
            let t = (limit - ca[2]) / (cb[2] - ca[2]);
            ca = [
                ca[0] + (cb[0] - ca[0]) * t,
                ca[1] + (cb[1] - ca[1]) * t,
                limit,
            ];
        } else if cb[2] > limit {
            let t = (limit - cb[2]) / (ca[2] - cb[2]);
            cb = [
                cb[0] + (ca[0] - cb[0]) * t,
                cb[1] + (ca[1] - cb[1]) * t,
                limit,
            ];
        }
        let wa = (-ca[2]).max(1e-5);
        let wb = (-cb[2]).max(1e-5);
        let ax = (ca[0] * self.gx) / wa;
        let ay = (ca[1] * self.gy) / wa;
        let az = ((ca[2] * self.a + self.b) / wa) - 0.001;
        let bx = (cb[0] * self.gx) / wb;
        let by = (cb[1] * self.gy) / wb;
        let bz = ((cb[2] * self.a + self.b) / wb) - 0.001;
        batch.push_line_ndc([ax, ay, az], [bx, by, bz], col);
    }
}

/// Build unified 2D/3D `SceneBatch` for `engine`.
pub fn build_scene(
    engine: &Engine,
    pal: &Palette,
    aspect: f32,
    cam_off: CameraOffset,
    batch: &mut SceneBatch,
) {
    batch.clear();
    let safe_aspect = if aspect.is_finite() && aspect > 0.1 {
        aspect
    } else {
        16.0 / 9.0
    };
    match engine.spec.projection {
        Projection::Ortho2D => build_2d_scene(engine, pal, safe_aspect, batch),
        Projection::Perspective3D => build_3d_scene(engine, pal, safe_aspect, cam_off, batch),
    }
    build_hud(engine, pal, safe_aspect, batch);
}

fn ortho_map(wx: f32, wz: f32, aspect: f32) -> (f32, f32) {
    let half_z = 13.6;
    let half_x = half_z * aspect;
    (wx / half_x, -wz / half_z)
}

fn push_2d_line(
    batch: &mut SceneBatch,
    ax: f32,
    az: f32,
    bx: f32,
    bz: f32,
    aspect: f32,
    col: [f32; 4],
) {
    let (nx0, ny0) = ortho_map(ax, az, aspect);
    let (nx1, ny1) = ortho_map(bx, bz, aspect);
    batch.push_line_ndc([nx0, ny0, 0.0], [nx1, ny1, 0.0], col);
}

fn push_2d_quad(
    batch: &mut SceneBatch,
    center: [f32; 2],
    half: [f32; 2],
    aspect: f32,
    fill: [f32; 4],
    stroke: [f32; 4],
) {
    let (cx, cz) = (center[0], center[1]);
    let (hx, hz) = (half[0], half[1]);
    let (x0, y0) = ortho_map(cx - hx, cz - hz, aspect);
    let (x1, y1) = ortho_map(cx + hx, cz + hz, aspect);
    let a = [x0, y0, 0.1, 1.0];
    let b = [x1, y0, 0.1, 1.0];
    let c = [x1, y1, 0.1, 1.0];
    let d = [x0, y1, 0.1, 1.0];
    batch.push_tri_clip(a, b, c, fill);
    batch.push_tri_clip(a, c, d, fill);
    push_2d_line(batch, cx - hx, cz - hz, cx + hx, cz - hz, aspect, stroke);
    push_2d_line(batch, cx + hx, cz - hz, cx + hx, cz + hz, aspect, stroke);
    push_2d_line(batch, cx + hx, cz + hz, cx - hx, cz + hz, aspect, stroke);
    push_2d_line(batch, cx - hx, cz + hz, cx - hx, cz - hz, aspect, stroke);
}

fn push_2d_ring(
    batch: &mut SceneBatch,
    cx: f32,
    cz: f32,
    r: f32,
    segs: usize,
    aspect: f32,
    col: [f32; 4],
) {
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        push_2d_line(
            batch,
            cx + r * a0.cos(),
            cz + r * a0.sin(),
            cx + r * a1.cos(),
            cz + r * a1.sin(),
            aspect,
            col,
        );
    }
}

fn build_2d_scene(engine: &Engine, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    let topo = engine.spec.topology;
    // Arena floor grid
    for k in (-12..=12).step_by(4) {
        let kf = k as f32;
        push_2d_line(
            batch,
            kf,
            -ARENA_HALF,
            kf,
            ARENA_HALF,
            aspect,
            pal.border_subtle,
        );
        push_2d_line(
            batch,
            -ARENA_HALF,
            kf,
            ARENA_HALF,
            kf,
            aspect,
            pal.border_subtle,
        );
    }
    let border_col = if topo == Topology::FlatTorus {
        pal.blue
    } else {
        pal.accent
    };
    push_2d_line(
        batch,
        -ARENA_HALF,
        -ARENA_HALF,
        ARENA_HALF,
        -ARENA_HALF,
        aspect,
        border_col,
    );
    push_2d_line(
        batch,
        ARENA_HALF,
        -ARENA_HALF,
        ARENA_HALF,
        ARENA_HALF,
        aspect,
        border_col,
    );
    push_2d_line(
        batch,
        ARENA_HALF,
        ARENA_HALF,
        -ARENA_HALF,
        ARENA_HALF,
        aspect,
        border_col,
    );
    push_2d_line(
        batch,
        -ARENA_HALF,
        ARENA_HALF,
        -ARENA_HALF,
        -ARENA_HALF,
        aspect,
        border_col,
    );

    // Pillars
    for p in engine.spec.pillars() {
        let px = world_shift(p.x, topo);
        let pz = world_shift(p.z, topo);
        push_2d_ring(batch, px, pz, p.r, 8, aspect, pal.blue);
        push_2d_line(
            batch,
            px - p.r * 0.5,
            pz,
            px + p.r * 0.5,
            pz,
            aspect,
            pal.border_subtle,
        );
        push_2d_line(
            batch,
            px,
            pz - p.r * 0.5,
            px,
            pz + p.r * 0.5,
            aspect,
            pal.border_subtle,
        );
    }

    // Relics
    for r in &engine.relics {
        if r.active {
            let rx = world_shift(r.x, topo);
            let rz = world_shift(r.z, topo);
            push_2d_ring(batch, rx, rz, 0.7, 4, aspect, pal.accent);
        }
    }

    // Entities
    if engine.spec.physics == Physics::SweptElastic {
        let lpz = world_shift(engine.pz, topo);
        let rpz = world_shift(engine.ai_paddle_z, topo);
        push_2d_quad(
            batch,
            [-9.5, lpz],
            [PADDLE_HALF_W, PADDLE_HALF_H],
            aspect,
            pal.bg_surface,
            pal.green,
        );
        push_2d_quad(
            batch,
            [9.5, rpz],
            [PADDLE_HALF_W, PADDLE_HALF_H],
            aspect,
            pal.bg_surface,
            pal.blue,
        );
        let bx = world_shift(engine.ball_x as f32, topo);
        let bz = world_shift(engine.ball_z as f32, topo);
        push_2d_ring(batch, bx, bz, BALL_RADIUS, 12, aspect, pal.accent);
        push_2d_line(
            batch,
            bx,
            bz,
            bx + (engine.ball_vx as f32) * 0.08,
            bz + (engine.ball_vz as f32) * 0.08,
            aspect,
            pal.coral,
        );
    } else {
        let px = world_shift(engine.px, topo);
        let pz = world_shift(engine.pz, topo);
        let nose_x = px + engine.yaw.cos() * PLAYER_RADIUS * 1.6;
        let nose_z = pz + engine.yaw.sin() * PLAYER_RADIUS * 1.6;
        let l_ang = engine.yaw + 2.4;
        let r_ang = engine.yaw - 2.4;
        let lx = px + l_ang.cos() * PLAYER_RADIUS;
        let lz = pz + l_ang.sin() * PLAYER_RADIUS;
        let rx = px + r_ang.cos() * PLAYER_RADIUS;
        let rz = pz + r_ang.sin() * PLAYER_RADIUS;
        push_2d_line(batch, nose_x, nose_z, lx, lz, aspect, pal.green);
        push_2d_line(batch, lx, lz, rx, rz, aspect, pal.green);
        push_2d_line(batch, rx, rz, nose_x, nose_z, aspect, pal.green);

        if engine.spec.boss_phases > 0 && engine.boss_hp > 0 {
            let bx = world_shift(engine.bx, topo);
            let bz = world_shift(engine.bz, topo);
            let boss_col = if engine.charge >= engine.spec.relics_per_phase {
                pal.accent
            } else {
                pal.coral
            };
            push_2d_ring(batch, bx, bz, BOSS_RADIUS, 8, aspect, boss_col);
        }
        for h in &engine.hazards {
            let hx = world_shift(h.x, topo);
            let hz = world_shift(h.z, topo);
            push_2d_line(batch, hx - 0.35, hz - 0.25, hx, hz + 0.1, aspect, pal.coral);
            push_2d_line(batch, hx, hz + 0.1, hx + 0.35, hz - 0.25, aspect, pal.coral);
        }
        if engine.beam_timer > 0.0 {
            let ex = world_shift(engine.beam_end_x, topo);
            let ez = world_shift(engine.beam_end_z, topo);
            push_2d_line(batch, px, pz, ex, ez, aspect, pal.accent);
        }
    }
}

fn build_3d_scene(
    engine: &Engine,
    pal: &Palette,
    aspect: f32,
    cam_off: CameraOffset,
    batch: &mut SceneBatch,
) {
    let cam = Cam3D::from_engine(engine, cam_off, aspect);
    let topo = engine.spec.topology;

    // Floor perspective grid
    for k in (-12..=12).step_by(4) {
        let kf = k as f32;
        cam.push_clipped_line(
            batch,
            [kf, 0.0, -ARENA_HALF],
            [kf, 0.0, ARENA_HALF],
            pal.border_subtle,
        );
        cam.push_clipped_line(
            batch,
            [-ARENA_HALF, 0.0, kf],
            [ARENA_HALF, 0.0, kf],
            pal.border_subtle,
        );
    }
    // Arena boundary walls (lower & upper rail)
    for y in [0.0, 2.4] {
        cam.push_clipped_line(
            batch,
            [-ARENA_HALF, y, -ARENA_HALF],
            [ARENA_HALF, y, -ARENA_HALF],
            pal.accent,
        );
        cam.push_clipped_line(
            batch,
            [ARENA_HALF, y, -ARENA_HALF],
            [ARENA_HALF, y, ARENA_HALF],
            pal.accent,
        );
        cam.push_clipped_line(
            batch,
            [ARENA_HALF, y, ARENA_HALF],
            [-ARENA_HALF, y, ARENA_HALF],
            pal.accent,
        );
        cam.push_clipped_line(
            batch,
            [-ARENA_HALF, y, ARENA_HALF],
            [-ARENA_HALF, y, -ARENA_HALF],
            pal.accent,
        );
    }

    // 4 or 2 Octagonal Stone Pillars with opaque bg_ground depth-prepass faces
    for p in engine.spec.pillars() {
        let px = world_shift(p.x, topo);
        let pz = world_shift(p.z, topo);
        push_3d_pillar(&cam, batch, px, pz, p.r, 5.2, pal);
    }

    // Relics (rotating golden diamonds)
    let spin = (engine.steps as f32) * 0.06;
    for r in &engine.relics {
        if r.active {
            let rx = world_shift(r.x, topo);
            let rz = world_shift(r.z, topo);
            push_3d_octahedron(&cam, batch, [rx, 1.1, rz], 0.55, spin, pal.accent);
        }
    }

    // Boss / Elastic Ball
    if engine.spec.physics == Physics::SweptElastic {
        let bx = world_shift(engine.ball_x as f32, topo);
        let bz = world_shift(engine.ball_z as f32, topo);
        push_3d_octahedron(
            &cam,
            batch,
            [bx, 0.8, bz],
            BALL_RADIUS * 1.4,
            spin,
            pal.accent,
        );
    } else if engine.spec.boss_phases > 0 && engine.boss_hp > 0 {
        let bx = world_shift(engine.bx, topo);
        let bz = world_shift(engine.bz, topo);
        let col = if engine.charge >= engine.spec.relics_per_phase {
            pal.accent
        } else {
            pal.coral
        };
        push_3d_octahedron(&cam, batch, [bx, 1.5, bz], BOSS_RADIUS, -spin * 0.8, col);
    }

    for h in &engine.hazards {
        let hx = world_shift(h.x, topo);
        let hz = world_shift(h.z, topo);
        cam.push_clipped_line(batch, [hx - 0.35, 1.3, hz], [hx, 1.55, hz], pal.coral);
        cam.push_clipped_line(batch, [hx, 1.55, hz], [hx + 0.35, 1.3, hz], pal.coral);
    }

    if engine.beam_timer > 0.0 {
        let px = world_shift(engine.px, topo);
        let pz = world_shift(engine.pz, topo);
        let ex = world_shift(engine.beam_end_x, topo);
        let ez = world_shift(engine.beam_end_z, topo);
        cam.push_clipped_line(batch, [px, 1.0, pz], [ex, 1.2, ez], pal.accent);
    }
}

fn push_3d_pillar(
    cam: &Cam3D,
    batch: &mut SceneBatch,
    cx: f32,
    cz: f32,
    r: f32,
    h: f32,
    pal: &Palette,
) {
    let segs = 8usize;
    for i in 0..segs {
        let a0 = (i as f32 / segs as f32) * TAU;
        let a1 = ((i + 1) as f32 / segs as f32) * TAU;
        let p0_b = [cx + r * a0.cos(), 0.0, cz + r * a0.sin()];
        let p1_b = [cx + r * a1.cos(), 0.0, cz + r * a1.sin()];
        let p0_t = [p0_b[0], h, p0_b[2]];
        let p1_t = [p1_b[0], h, p1_b[2]];

        // Depth-prepass opaque face in clip space so behind-pillar lines are occluded
        let c0b = cam.to_clip(p0_b);
        let c1b = cam.to_clip(p1_b);
        let c1t = cam.to_clip(p1_t);
        let c0t = cam.to_clip(p0_t);
        batch.push_tri_clip(c0b, c1b, c1t, pal.bg_ground);
        batch.push_tri_clip(c0b, c1t, c0t, pal.bg_ground);

        cam.push_clipped_line(batch, p0_b, p1_b, pal.blue);
        cam.push_clipped_line(batch, p0_t, p1_t, pal.blue);
        cam.push_clipped_line(batch, p0_b, p0_t, pal.border_subtle);
    }
}

fn push_3d_octahedron(
    cam: &Cam3D,
    batch: &mut SceneBatch,
    c: [f32; 3],
    r: f32,
    angle: f32,
    col: [f32; 4],
) {
    let top = [c[0], c[1] + r, c[2]];
    let bot = [c[0], c[1] - r, c[2]];
    let mut ring = [[0.0f32; 3]; 4];
    for (i, slot) in ring.iter_mut().enumerate() {
        let a = angle + (i as f32) * std::f32::consts::FRAC_PI_2;
        *slot = [c[0] + r * a.cos(), c[1], c[2] + r * a.sin()];
    }
    for i in 0..4 {
        let next = (i + 1) % 4;
        cam.push_clipped_line(batch, top, ring[i], col);
        cam.push_clipped_line(batch, bot, ring[i], col);
        cam.push_clipped_line(batch, ring[i], ring[next], col);
    }
}

fn build_hud(engine: &Engine, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    // Unclipped 2D mini-radar in top-right corner + crosshair in 3D mode
    let rx = 0.78;
    let ry = 0.74;
    let rw = 0.16 / aspect.max(1.0) * 1.4;
    let rh = 0.18;
    batch.push_hud_line(rx - rw, ry - rh, rx + rw, ry - rh, pal.border_subtle);
    batch.push_hud_line(rx + rw, ry - rh, rx + rw, ry + rh, pal.border_subtle);
    batch.push_hud_line(rx + rw, ry + rh, rx - rw, ry + rh, pal.border_subtle);
    batch.push_hud_line(rx - rw, ry + rh, rx - rw, ry - rh, pal.border_subtle);

    let topo = engine.spec.topology;
    let map_x = |wx: f32| rx + (world_shift(wx, topo) / ARENA_HALF) * rw * 0.9;
    let map_y = |wz: f32| ry - (world_shift(wz, topo) / ARENA_HALF) * rh * 0.9;
    let px = map_x(engine.px);
    let py = map_y(engine.pz);
    batch.push_hud_line(px - 0.015, py, px + 0.015, py, pal.green);
    batch.push_hud_line(px, py - 0.02, px, py + 0.02, pal.green);

    for p in engine.spec.pillars() {
        let qx = map_x(p.x);
        let qy = map_y(p.z);
        batch.push_hud_line(qx - 0.01, qy - 0.01, qx + 0.01, qy + 0.01, pal.blue);
    }

    if engine.spec.projection == Projection::Perspective3D {
        batch.push_hud_line(-0.02, 0.0, 0.02, 0.0, pal.text_primary);
        batch.push_hud_line(0.0, -0.035, 0.0, 0.035, pal.text_primary);
    }

    // Contract health bar indicator in bottom-left HUD
    let results = evaluate_all(engine);
    let has_violation = results
        .iter()
        .any(|r| r.status == ContractStatus::Violation);
    let bar_col = if has_violation { pal.coral } else { pal.green };
    batch.push_hud_line(-0.92, -0.88, -0.62, -0.88, bar_col);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::spec::{GameSpec, TemplateId};

    #[test]
    fn scene_builds_2d_3d_and_near_plane_clips() {
        let pal = Palette::default_obsidian();
        let mut batch = SceneBatch::new();
        let (w, h, dpr) = bounded_canvas_dims(960.0, 540.0, 2.5);
        assert_eq!((w, h, dpr), (1920, 1080, 2.0));
        assert_eq!(
            bounded_canvas_dims(f64::NAN, -1.0, f64::NAN),
            (640, 360, 1.0)
        );

        let mut off = CameraOffset::default();
        off.orbit(10.0, -5.0);
        off.zoom(100.0);
        off.orbit(f32::NAN, f32::NAN);
        off.zoom(f32::NAN);
        assert!(off.pull_back > 0.0);

        for tpl in [
            TemplateId::ElasticDuel,
            TemplateId::TorusHunter,
            TemplateId::PillarBoss3d,
            TemplateId::BlankSandbox,
        ] {
            let mut eng = Engine::new(GameSpec::from_template(tpl), false);
            eng.beam_timer = 0.1;
            build_scene(&eng, &pal, 16.0 / 9.0, off, &mut batch);
            assert!(!batch.lines_ndc.is_empty());
            assert!(!batch.hud_lines_ndc.is_empty());
            assert!(batch.lines_ndc.iter().all(|v| v.is_finite()));
            assert!(batch.tris_clip.iter().all(|v| v.is_finite()));
        }

        // Near-plane clipping edge cases (behind camera vs straddling near plane)
        let eng3 = Engine::new(GameSpec::from_template(TemplateId::PillarBoss3d), false);
        let cam = Cam3D::from_engine(&eng3, CameraOffset::default(), 16.0 / 9.0);
        let mut clip_b = SceneBatch::new();
        let behind_a = [
            cam.eye[0] - cam.fwd[0] * 2.0,
            1.0,
            cam.eye[2] - cam.fwd[2] * 2.0,
        ];
        let behind_b = [
            cam.eye[0] - cam.fwd[0] * 4.0,
            1.0,
            cam.eye[2] - cam.fwd[2] * 4.0,
        ];
        let front = [
            cam.eye[0] + cam.fwd[0] * 4.0,
            1.0,
            cam.eye[2] + cam.fwd[2] * 4.0,
        ];
        cam.push_clipped_line(&mut clip_b, behind_a, behind_b, pal.accent);
        assert!(clip_b.lines_ndc.is_empty());
        cam.push_clipped_line(&mut clip_b, behind_a, front, pal.accent);
        cam.push_clipped_line(&mut clip_b, front, behind_a, pal.accent);
        assert_eq!(clip_b.lines_ndc.len(), 4 * VERTEX_FLOATS);
        assert!(clip_b.lines_ndc.iter().all(|v| v.is_finite()));

        // Aspect fallback, 2D pillars + charged boss, and 3D SweptElastic + charged boss
        let mut spec_2d_pillar = GameSpec::from_template(TemplateId::TorusHunter);
        spec_2d_pillar.topology = Topology::GothicNave4Pillars;
        spec_2d_pillar.boss_phases = 2;
        spec_2d_pillar.relics_per_phase = 1;
        let mut eng_2d = Engine::new(spec_2d_pillar, false);
        eng_2d.charge = 1;
        build_scene(&eng_2d, &pal, f32::NAN, off, &mut batch);
        eng_2d.relics[0].active = false;
        build_scene(&eng_2d, &pal, f32::NAN, off, &mut batch);
        assert!(!batch.lines_ndc.is_empty());

        let mut spec_3d_elastic = GameSpec::from_template(TemplateId::ElasticDuel);
        spec_3d_elastic.projection = Projection::Perspective3D;
        let eng_3d_el = Engine::new(spec_3d_elastic, false);
        let cam_zero = Cam3D::from_engine(&eng_3d_el, off, 0.0);
        assert!(cam_zero.fwd[0].is_finite());
        build_scene(&eng_3d_el, &pal, 16.0 / 9.0, off, &mut batch);
        assert!(!batch.lines_ndc.is_empty());

        let mut eng_3d_charged =
            Engine::new(GameSpec::from_template(TemplateId::PillarBoss3d), false);
        eng_3d_charged.charge = eng_3d_charged.spec.relics_per_phase;
        eng_3d_charged.relics[0].active = false;
        build_scene(&eng_3d_charged, &pal, 16.0 / 9.0, off, &mut batch);
        assert!(!batch.tris_clip.is_empty());

        eng_3d_charged.boss_hp = 0;
        build_scene(&eng_3d_charged, &pal, 16.0 / 9.0, off, &mut batch);
    }
}
