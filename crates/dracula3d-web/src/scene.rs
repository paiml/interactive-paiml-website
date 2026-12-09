//! Pure-Rust 3D Gothic Nave + Dracula Boss scene builder, camera-space near-plane
//! clipping (`Contract 4`), painter-ordered `Canvas2D` primitives, and unclipped 2D HUD.

use crate::game::{DraculaGame, GameState, BEAM_FLASH_DURATION};
use crate::math3d::{
    clamp_f32, clip_polygon_cam, clip_segment_cam, CameraFps, Palette, Vec3, Vec4, EDGE_BIAS,
    NEAR_PLANE,
};
use crate::physics::{ARENA_HALF, BOSS_RADIUS, PILLARS, PILLAR_RADIUS};

const EYE_HEIGHT: f32 = 1.65;
const PILLAR_HEIGHT: f32 = 5.2;
const WALL_HEIGHT: f32 = 6.2;

#[derive(Clone, Copy)]
pub(crate) struct LineStyle {
    rgb: [f32; 3],
    alpha: f32,
    bg: bool,
    bias_depth: f32,
}

impl LineStyle {
    pub(crate) const fn fg(rgb: [f32; 3], alpha: f32, bias_depth: f32) -> Self {
        Self {
            rgb,
            alpha,
            bg: false,
            bias_depth,
        }
    }

    pub(crate) const fn bg(rgb: [f32; 3], alpha: f32) -> Self {
        Self {
            rgb,
            alpha,
            bg: true,
            bias_depth: 0.0,
        }
    }
}

/// Painter-ordered `Canvas2D` primitive projected into NDC (`[-1, 1]^2`).
#[derive(Clone, Debug)]
pub enum C2dPrim {
    BgLine {
        a: [f32; 2],
        b: [f32; 2],
        rgb: [f32; 3],
        alpha: f32,
    },
    Poly {
        depth: f32,
        pts: Vec<[f32; 2]>,
        rgb: [f32; 3],
        alpha: f32,
    },
    Line {
        depth: f32,
        a: [f32; 2],
        b: [f32; 2],
        rgb: [f32; 3],
        alpha: f32,
    },
}

/// Complete clip-space + 2D HUD + `Canvas2D` fallback batch emitted by `build_scene`.
#[derive(Default, Debug)]
pub struct SceneBatch {
    /// Opaque `--bg-ground` 4D clip-space triangles (`GL_TRIANGLES`, `DEPTH_TEST` on).
    pub triangles_clip: Vec<f32>,
    /// Biased 4D clip-space 3D wireframe lines (`GL_LINES`, `DEPTH_TEST` on).
    pub lines_clip: Vec<f32>,
    /// Unclipped 2D NDC triangles (`DEPTH_TEST` off).
    pub hud_triangles: Vec<f32>,
    /// Unclipped 2D NDC lines (`DEPTH_TEST` off).
    pub hud_lines: Vec<f32>,
    /// Painter-sorted `Canvas2D` fallback geometry + HUD overlay.
    pub c2d_3d: Vec<C2dPrim>,
}

impl SceneBatch {
    #[must_use]
    pub fn new() -> Self {
        Self {
            triangles_clip: Vec::with_capacity(2048),
            lines_clip: Vec::with_capacity(8192),
            hud_triangles: Vec::with_capacity(1024),
            hud_lines: Vec::with_capacity(2048),
            c2d_3d: Vec::with_capacity(1024),
        }
    }

    pub fn clear(&mut self) {
        self.triangles_clip.clear();
        self.lines_clip.clear();
        self.hud_triangles.clear();
        self.hud_lines.clear();
        self.c2d_3d.clear();
    }

    fn push_clip_vert(buf: &mut Vec<f32>, v: Vec4, rgb: [f32; 3], alpha: f32) {
        buf.extend_from_slice(&[v.x, v.y, v.z, v.w, rgb[0], rgb[1], rgb[2], alpha]);
    }

    pub(crate) fn emit_3d_line(&mut self, cam: &CameraFps, a: Vec3, b: Vec3, style: LineStyle) {
        let ca = cam.world_to_cam(a);
        let cb = cam.world_to_cam(b);
        let Some((pa, pb)) = clip_segment_cam(ca, cb) else {
            return;
        };
        let mut va = cam.cam_to_clip(pa);
        let mut vb = cam.cam_to_clip(pb);
        let ndc_a = va.to_ndc();
        let ndc_b = vb.to_ndc();
        va.z = (va.z - EDGE_BIAS * va.w).max(-va.w);
        vb.z = (vb.z - EDGE_BIAS * vb.w).max(-vb.w);
        Self::push_clip_vert(&mut self.lines_clip, va, style.rgb, style.alpha);
        Self::push_clip_vert(&mut self.lines_clip, vb, style.rgb, style.alpha);

        if style.bg {
            self.c2d_3d.push(C2dPrim::BgLine {
                a: ndc_a,
                b: ndc_b,
                rgb: style.rgb,
                alpha: style.alpha,
            });
        } else {
            let depth = 0.5 * (-pa.z - pb.z) - style.bias_depth;
            self.c2d_3d.push(C2dPrim::Line {
                depth,
                a: ndc_a,
                b: ndc_b,
                rgb: style.rgb,
                alpha: style.alpha,
            });
        }
    }

    pub(crate) fn emit_opaque_quad(&mut self, cam: &CameraFps, quad: [Vec3; 4], rgb: [f32; 3]) {
        let cam_pts = [
            cam.world_to_cam(quad[0]),
            cam.world_to_cam(quad[1]),
            cam.world_to_cam(quad[2]),
            cam.world_to_cam(quad[3]),
        ];
        let clipped = clip_polygon_cam(&cam_pts);
        if clipped.len() < 3 {
            return;
        }
        let mut ndc_pts = Vec::with_capacity(clipped.len());
        let mut clip_verts = Vec::with_capacity(clipped.len());
        let mut sum_depth = 0.0_f32;
        for &p in &clipped {
            let v = cam.cam_to_clip(p);
            sum_depth += -p.z;
            ndc_pts.push(v.to_ndc());
            clip_verts.push(v);
        }
        for i in 1..(clip_verts.len() - 1) {
            Self::push_clip_vert(&mut self.triangles_clip, clip_verts[0], rgb, 1.0);
            Self::push_clip_vert(&mut self.triangles_clip, clip_verts[i], rgb, 1.0);
            Self::push_clip_vert(&mut self.triangles_clip, clip_verts[i + 1], rgb, 1.0);
        }
        self.c2d_3d.push(C2dPrim::Poly {
            depth: sum_depth / (clipped.len() as f32),
            pts: ndc_pts,
            rgb,
            alpha: 1.0,
        });
    }

    fn emit_hud_line(&mut self, ax: f32, ay: f32, bx: f32, by: f32, rgb: [f32; 3], alpha: f32) {
        let va = Vec4::new(ax, ay, 0.0, 1.0);
        let vb = Vec4::new(bx, by, 0.0, 1.0);
        Self::push_clip_vert(&mut self.hud_lines, va, rgb, alpha);
        Self::push_clip_vert(&mut self.hud_lines, vb, rgb, alpha);
    }

    pub(crate) fn emit_hud_rect(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        rgb: [f32; 3],
        alpha: f32,
    ) {
        let a = Vec4::new(x0, y0, 0.0, 1.0);
        let b = Vec4::new(x1, y0, 0.0, 1.0);
        let c = Vec4::new(x1, y1, 0.0, 1.0);
        let d = Vec4::new(x0, y1, 0.0, 1.0);
        for v in [a, b, c, a, c, d] {
            Self::push_clip_vert(&mut self.hud_triangles, v, rgb, alpha);
        }
    }

    pub(crate) fn emit_hud_box_outline(
        &mut self,
        x0: f32,
        y0: f32,
        x1: f32,
        y1: f32,
        rgb: [f32; 3],
        alpha: f32,
    ) {
        self.emit_hud_line(x0, y0, x1, y0, rgb, alpha);
        self.emit_hud_line(x1, y0, x1, y1, rgb, alpha);
        self.emit_hud_line(x1, y1, x0, y1, rgb, alpha);
        self.emit_hud_line(x0, y1, x0, y0, rgb, alpha);
    }
}

/// `aspect`, or 16:9 when it is unusable.
pub(crate) fn safe_aspect(aspect: f32) -> f32 {
    if aspect.is_finite() && aspect > 0.05 {
        aspect
    } else {
        16.0 / 9.0
    }
}

/// Painter-sort `Canvas2D` primitives far-to-near using compact insertion sort
/// (avoids pulling ~20 KB of `core::slice::driftsort` into wasm32).
pub(crate) fn painter_sort(prims: &mut [C2dPrim]) {
    for i in 1..prims.len() {
        let mut j = i;
        while j > 0 && prim_sort_key(&prims[j - 1]) < prim_sort_key(&prims[j]) {
            prims.swap(j - 1, j);
            j -= 1;
        }
    }
}

/// Populate `batch` for `game` using `pal` and viewport `aspect`.
pub fn build_scene(game: &DraculaGame, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    batch.clear();
    let eye = Vec3::new(game.player_x, EYE_HEIGHT, game.player_z);
    let safe_aspect = safe_aspect(aspect);
    let cam = CameraFps::new(eye, game.player_yaw, safe_aspect);

    emit_nave_architecture(&cam, pal, batch);
    emit_blood_moon(&cam, game.elapsed, batch);
    emit_pillars(&cam, pal, batch);
    emit_relics(game, &cam, pal, batch);
    emit_bats(game, &cam, pal, batch);
    emit_dracula(game, &cam, pal, batch);
    emit_beam(game, &cam, pal, batch);

    painter_sort(&mut batch.c2d_3d);

    emit_crosshair_and_bars(game, pal, safe_aspect, batch);
    emit_mini_radar(game, pal, safe_aspect, batch);
}

fn prim_sort_key(p: &C2dPrim) -> f32 {
    match p {
        C2dPrim::BgLine { .. } => 1e6,
        C2dPrim::Poly { depth, .. } | C2dPrim::Line { depth, .. } => *depth,
    }
}

fn emit_nave_ribs(cam: &CameraFps, pal: &Palette, batch: &mut SceneBatch) {
    for idx in -2_i32..=2 {
        let span = (idx as f32) * 6.0;
        let col = if idx.abs() == 2 { pal.blue } else { pal.grid };
        let rib = LineStyle::bg(col, 0.65);
        let arch = LineStyle::bg(pal.grid, 0.55);
        batch.emit_3d_line(
            cam,
            Vec3::new(-ARENA_HALF, 0.0, span),
            Vec3::new(-ARENA_HALF, WALL_HEIGHT, span),
            rib,
        );
        batch.emit_3d_line(
            cam,
            Vec3::new(ARENA_HALF, 0.0, span),
            Vec3::new(ARENA_HALF, WALL_HEIGHT, span),
            rib,
        );
        batch.emit_3d_line(
            cam,
            Vec3::new(-ARENA_HALF, WALL_HEIGHT, span),
            Vec3::new(0.0, WALL_HEIGHT + 2.1, span),
            arch,
        );
        batch.emit_3d_line(
            cam,
            Vec3::new(ARENA_HALF, WALL_HEIGHT, span),
            Vec3::new(0.0, WALL_HEIGHT + 2.1, span),
            arch,
        );
    }
}

fn emit_nave_architecture(cam: &CameraFps, pal: &Palette, batch: &mut SceneBatch) {
    let grid = LineStyle::bg(pal.grid, 0.7);
    for idx in -3..=3 {
        let g = (idx as f32) * 4.0;
        batch.emit_3d_line(
            cam,
            Vec3::new(-ARENA_HALF, 0.0, g),
            Vec3::new(ARENA_HALF, 0.0, g),
            grid,
        );
        batch.emit_3d_line(
            cam,
            Vec3::new(g, 0.0, -ARENA_HALF),
            Vec3::new(g, 0.0, ARENA_HALF),
            grid,
        );
    }
    emit_nave_ribs(cam, pal, batch);
    let trim = LineStyle::bg(pal.blue, 0.55);
    for &z in &[-ARENA_HALF, ARENA_HALF] {
        for &y in &[0.0, WALL_HEIGHT] {
            batch.emit_3d_line(
                cam,
                Vec3::new(-ARENA_HALF, y, z),
                Vec3::new(ARENA_HALF, y, z),
                trim,
            );
        }
    }
    for &x in &[-ARENA_HALF, ARENA_HALF] {
        batch.emit_3d_line(
            cam,
            Vec3::new(x, WALL_HEIGHT, -ARENA_HALF),
            Vec3::new(x, WALL_HEIGHT, ARENA_HALF),
            trim,
        );
    }
}

fn emit_pillars(cam: &CameraFps, pal: &Palette, batch: &mut SceneBatch) {
    let corners: [(f32, f32); 8] = core::array::from_fn(|k| {
        let ang = (k as f32) * (std::f32::consts::TAU / 8.0) + (std::f32::consts::PI / 8.0);
        (PILLAR_RADIUS * ang.cos(), PILLAR_RADIUS * ang.sin())
    });
    let ring_s = LineStyle::fg(pal.blue, 0.85, 0.03);
    let post_s = LineStyle::fg(pal.ink, 0.72, 0.03);

    for &(cx, cz) in &PILLARS {
        for k in 0..8 {
            let next = (k + 1) % 8;
            let p0 = Vec3::new(cx + corners[k].0, 0.0, cz + corners[k].1);
            let p1 = Vec3::new(cx + corners[next].0, 0.0, cz + corners[next].1);
            let p2 = Vec3::new(cx + corners[next].0, PILLAR_HEIGHT, cz + corners[next].1);
            let p3 = Vec3::new(cx + corners[k].0, PILLAR_HEIGHT, cz + corners[k].1);

            batch.emit_opaque_quad(cam, [p0, p1, p2, p3], pal.bg);
            batch.emit_3d_line(cam, p0, p1, ring_s);
            batch.emit_3d_line(cam, p3, p2, ring_s);
            batch.emit_3d_line(cam, p0, p3, post_s);
        }
    }
}

fn emit_relics(game: &DraculaGame, cam: &CameraFps, pal: &Palette, batch: &mut SceneBatch) {
    let top_s = LineStyle::fg(pal.accent, 0.95, 0.0);
    let bot_s = LineStyle::fg(pal.green, 0.90, 0.0);
    for (idx, &(rx, rz)) in game.relic_pos.iter().enumerate() {
        if !game.relic_alive[idx] {
            continue;
        }
        let bob = 1.05 + 0.18 * (game.elapsed * 2.5 + (idx as f32) * 2.1).sin();
        let spin = game.elapsed * 2.2 + (idx as f32);
        let r = 0.42;
        let top = Vec3::new(rx, bob + 0.55, rz);
        let bot = Vec3::new(rx, bob - 0.55, rz);
        let mut ring = [Vec3::default(); 4];
        for (k, slot) in ring.iter_mut().enumerate() {
            let a = spin + (k as f32) * std::f32::consts::FRAC_PI_2;
            *slot = Vec3::new(rx + r * a.cos(), bob, rz + r * a.sin());
        }
        for k in 0..4 {
            let n = (k + 1) % 4;
            batch.emit_3d_line(cam, ring[k], ring[n], top_s);
            batch.emit_3d_line(cam, top, ring[k], top_s);
            batch.emit_3d_line(cam, bot, ring[k], bot_s);
        }
    }
}

fn emit_bats(game: &DraculaGame, cam: &CameraFps, pal: &Palette, batch: &mut SceneBatch) {
    let wing_s = LineStyle::fg(pal.coral, 0.95, 0.0);
    let head_s = LineStyle::fg(pal.accent, 0.85, 0.0);
    for (idx, b) in game.bats.iter().enumerate() {
        let flap = 0.22 * (game.elapsed * 15.0 + (idx as f32)).sin();
        let y = 1.35 + 0.1 * (game.elapsed * 6.0 + (idx as f32)).cos();
        let vlen = b.vx.hypot(b.vz).max(1e-4);
        let (rx, rz) = (-b.vz / vlen, b.vx / vlen);
        let (fx, fz) = (b.vx / vlen, b.vz / vlen);
        let body = Vec3::new(b.x, y, b.z);
        let head = Vec3::new(b.x + fx * 0.28, y + 0.05, b.z + fz * 0.28);
        let wl = Vec3::new(b.x - rx * 0.45, y + flap, b.z - rz * 0.45);
        let wr = Vec3::new(b.x + rx * 0.45, y + flap, b.z + rz * 0.45);
        batch.emit_3d_line(cam, wl, body, wing_s);
        batch.emit_3d_line(cam, body, wr, wing_s);
        batch.emit_3d_line(cam, wl, head, head_s);
        batch.emit_3d_line(cam, wr, head, head_s);
    }
}

const SPOOKY_CLOAK: [f32; 3] = [0.10, 0.05, 0.14];
const SPOOKY_CRIMSON: [f32; 3] = [0.84, 0.08, 0.14];
const SPOOKY_EYE_GLOW: [f32; 3] = [1.00, 0.06, 0.08];
const SPOOKY_PALE_SKIN: [f32; 3] = [0.88, 0.85, 0.90];
const SPOOKY_FANG: [f32; 3] = [0.98, 0.97, 0.96];
const SPOOKY_BLOOD_MOON: [f32; 3] = [0.76, 0.09, 0.12];
const SPOOKY_AURA: [f32; 3] = [0.58, 0.10, 0.72];

fn emit_blood_moon(cam: &CameraFps, elapsed: f32, batch: &mut SceneBatch) {
    let cx = 0.0_f32;
    let cy = 6.2_f32;
    let cz = -13.6_f32;
    let pulse = 1.0 + 0.06 * (elapsed * 2.2).sin();
    let r = 1.65 * pulse;
    batch.emit_opaque_quad(
        cam,
        [
            Vec3::new(cx - r, cy - r * 0.85, cz),
            Vec3::new(cx + r, cy - r * 0.85, cz),
            Vec3::new(cx + r, cy + r * 0.85, cz),
            Vec3::new(cx - r, cy + r * 0.85, cz),
        ],
        SPOOKY_BLOOD_MOON,
    );
    let halo = LineStyle::fg(SPOOKY_CRIMSON, 0.82, 0.0);
    for k in 0..16 {
        let a0 = (k as f32) * (std::f32::consts::TAU / 16.0);
        let a1 = ((k + 1) as f32) * (std::f32::consts::TAU / 16.0);
        let hr = r * 1.32;
        batch.emit_3d_line(
            cam,
            Vec3::new(cx + hr * a0.cos(), cy + hr * a0.sin(), cz + 0.05),
            Vec3::new(cx + hr * a1.cos(), cy + hr * a1.sin(), cz + 0.05),
            halo,
        );
    }
}

fn dracula_basis(game: &DraculaGame) -> (Vec3, Vec3, Vec3, f32) {
    let hover = 0.22 * (game.elapsed * 3.0).sin();
    let (sy, cy) = game.boss_yaw.sin_cos();
    let right = Vec3::new(cy, 0.0, sy);
    let fwd = Vec3::new(-sy, 0.0, cy);
    let origin = Vec3::new(game.boss_x, hover, game.boss_z);
    (origin, right, fwd, 0.28 * (game.elapsed * 5.2).sin())
}

fn dracula_pt(origin: Vec3, right: Vec3, fwd: Vec3, u: f32, y: f32, v: f32) -> Vec3 {
    Vec3::new(
        origin.x + right.x * u + fwd.x * v,
        origin.y + y,
        origin.z + right.z * u + fwd.z * v,
    )
}

fn emit_dracula_cloak(
    cam: &CameraFps,
    origin: Vec3,
    right: Vec3,
    fwd: Vec3,
    flap: f32,
    vuln: bool,
    batch: &mut SceneBatch,
) {
    let inner_col = if vuln {
        SPOOKY_EYE_GLOW
    } else {
        SPOOKY_CRIMSON
    };
    let trim_col = if vuln { SPOOKY_FANG } else { SPOOKY_CRIMSON };
    let span = 1.25 + flap;
    // Filled obsidian torso + blood-crimson inner cape lining.
    let torso = [
        dracula_pt(origin, right, fwd, -0.52, 0.22, 0.02),
        dracula_pt(origin, right, fwd, 0.52, 0.22, 0.02),
        dracula_pt(origin, right, fwd, 0.62, 2.18, 0.02),
        dracula_pt(origin, right, fwd, -0.62, 2.18, 0.02),
    ];
    batch.emit_opaque_quad(cam, torso, SPOOKY_CLOAK);

    let wing_l = [
        dracula_pt(origin, right, fwd, -span, 0.55, -0.18),
        dracula_pt(origin, right, fwd, -0.46, 0.28, 0.0),
        dracula_pt(origin, right, fwd, -0.58, 2.22, 0.0),
        dracula_pt(origin, right, fwd, -span * 0.92, 1.85, -0.12),
    ];
    let wing_r = [
        dracula_pt(origin, right, fwd, 0.46, 0.28, 0.0),
        dracula_pt(origin, right, fwd, span, 0.55, -0.18),
        dracula_pt(origin, right, fwd, span * 0.92, 1.85, -0.12),
        dracula_pt(origin, right, fwd, 0.58, 2.22, 0.0),
    ];
    batch.emit_opaque_quad(cam, wing_l, inner_col);
    batch.emit_opaque_quad(cam, wing_r, inner_col);

    // High spiked Dracula gothic collar behind the pale visage.
    let collar = [
        dracula_pt(origin, right, fwd, -0.55, 2.15, -0.12),
        dracula_pt(origin, right, fwd, 0.55, 2.15, -0.12),
        dracula_pt(origin, right, fwd, 0.72, 3.05, -0.18),
        dracula_pt(origin, right, fwd, -0.72, 3.05, -0.18),
    ];
    batch.emit_opaque_quad(cam, collar, SPOOKY_CLOAK);

    let edge = LineStyle::fg(trim_col, 0.98, 0.0);
    for (a, b) in [
        (collar[0], collar[3]),
        (collar[1], collar[2]),
        (collar[3], dracula_pt(origin, right, fwd, 0.0, 2.82, -0.16)),
        (collar[2], dracula_pt(origin, right, fwd, 0.0, 2.82, -0.16)),
        (wing_l[0], wing_l[3]),
        (wing_r[1], wing_r[2]),
    ] {
        batch.emit_3d_line(cam, a, b, edge);
    }
}

fn emit_dracula_face(
    cam: &CameraFps,
    origin: Vec3,
    right: Vec3,
    fwd: Vec3,
    elapsed: f32,
    batch: &mut SceneBatch,
) {
    // Pale vampire skull/head with dark widow's peak.
    let head = [
        dracula_pt(origin, right, fwd, -0.26, 2.24, 0.08),
        dracula_pt(origin, right, fwd, 0.26, 2.24, 0.08),
        dracula_pt(origin, right, fwd, 0.28, 2.84, 0.08),
        dracula_pt(origin, right, fwd, -0.28, 2.84, 0.08),
    ];
    batch.emit_opaque_quad(cam, head, SPOOKY_PALE_SKIN);

    let hair = [
        dracula_pt(origin, right, fwd, -0.28, 2.72, 0.11),
        dracula_pt(origin, right, fwd, 0.0, 2.62, 0.11),
        dracula_pt(origin, right, fwd, 0.28, 2.72, 0.11),
        dracula_pt(origin, right, fwd, 0.0, 2.90, 0.11),
    ];
    batch.emit_opaque_quad(cam, hair, SPOOKY_CLOAK);

    // Piercing glowing blood-red eyes (pulsing) + twin white fangs.
    let eye_pulse = 0.85 + 0.15 * (elapsed * 7.0).sin();
    let eye_col = [
        SPOOKY_EYE_GLOW[0] * eye_pulse,
        SPOOKY_EYE_GLOW[1],
        SPOOKY_EYE_GLOW[2],
    ];
    for side in [-1.0_f32, 1.0_f32] {
        let ex = side * 0.11;
        let eye = [
            dracula_pt(origin, right, fwd, ex - 0.055, 2.53, 0.13),
            dracula_pt(origin, right, fwd, ex + 0.055, 2.53, 0.13),
            dracula_pt(origin, right, fwd, ex + 0.045, 2.60, 0.13),
            dracula_pt(origin, right, fwd, ex - 0.045, 2.60, 0.13),
        ];
        batch.emit_opaque_quad(cam, eye, eye_col);

        let fx = side * 0.075;
        batch.emit_3d_line(
            cam,
            dracula_pt(origin, right, fwd, fx, 2.39, 0.14),
            dracula_pt(origin, right, fwd, fx * 0.85, 2.27, 0.14),
            LineStyle::fg(SPOOKY_FANG, 1.0, 0.0),
        );
    }
    batch.emit_3d_line(
        cam,
        dracula_pt(origin, right, fwd, -0.12, 2.38, 0.13),
        dracula_pt(origin, right, fwd, 0.12, 2.38, 0.13),
        LineStyle::fg(SPOOKY_CRIMSON, 0.95, 0.0),
    );
}

fn emit_dracula(game: &DraculaGame, cam: &CameraFps, pal: &Palette, batch: &mut SceneBatch) {
    if game.state == GameState::Vanished {
        emit_vanish_sunburst(game, cam, pal, batch);
        return;
    }

    let vuln = game.charge == 3;
    let (origin, right, fwd, flap) = dracula_basis(game);
    emit_dracula_cloak(cam, origin, right, fwd, flap, vuln, batch);
    emit_dracula_face(cam, origin, right, fwd, game.elapsed, batch);

    let ring_col = if vuln { SPOOKY_EYE_GLOW } else { SPOOKY_AURA };
    let ring_s = LineStyle::fg(ring_col, 0.88, 0.0);
    let ring_y = 0.18 + origin.y * 0.4;
    for k in 0..12 {
        let a0 = game.elapsed * 1.4 + (k as f32) * (std::f32::consts::TAU / 12.0);
        let a1 = game.elapsed * 1.4 + ((k + 1) as f32) * (std::f32::consts::TAU / 12.0);
        let p0 = Vec3::new(
            origin.x + BOSS_RADIUS * a0.cos(),
            ring_y,
            origin.z + BOSS_RADIUS * a0.sin(),
        );
        let p1 = Vec3::new(
            origin.x + BOSS_RADIUS * a1.cos(),
            ring_y,
            origin.z + BOSS_RADIUS * a1.sin(),
        );
        batch.emit_3d_line(cam, p0, p1, ring_s);
    }
}

fn emit_vanish_sunburst(
    game: &DraculaGame,
    cam: &CameraFps,
    pal: &Palette,
    batch: &mut SceneBatch,
) {
    let t = game.end_timer;
    let center = Vec3::new(game.boss_x, 1.5, game.boss_z);
    let radius = 0.8 + t * 4.2;
    for k in 0..16 {
        let a = t * 2.2 + (k as f32) * (std::f32::consts::TAU / 16.0);
        let elev = ((k as f32) * 1.7 + t * 3.0).sin() * 0.7;
        let tip = Vec3::new(
            center.x + radius * a.cos(),
            (center.y + radius * elev).max(0.1),
            center.z + radius * a.sin(),
        );
        let col = if k % 2 == 0 { pal.accent } else { pal.coral };
        batch.emit_3d_line(cam, center, tip, LineStyle::fg(col, 0.95, 0.0));
    }
    let pulse_r = 0.5 + ((t * 1.8) % 1.0) * 5.0;
    let ring_s = LineStyle::fg(pal.green, 0.9, 0.0);
    for k in 0..12 {
        let a0 = -t * 1.5 + (k as f32) * (std::f32::consts::TAU / 12.0);
        let a1 = -t * 1.5 + ((k + 1) as f32) * (std::f32::consts::TAU / 12.0);
        let p0 = Vec3::new(
            center.x + pulse_r * a0.cos(),
            1.4,
            center.z + pulse_r * a0.sin(),
        );
        let p1 = Vec3::new(
            center.x + pulse_r * a1.cos(),
            1.4,
            center.z + pulse_r * a1.sin(),
        );
        batch.emit_3d_line(cam, p0, p1, ring_s);
    }
}

fn emit_beam(game: &DraculaGame, cam: &CameraFps, pal: &Palette, batch: &mut SceneBatch) {
    if game.beam_flash_timer <= 0.0 {
        return;
    }
    let alpha = clamp_f32(game.beam_flash_timer / BEAM_FLASH_DURATION, 0.1, 1.0);
    let (fx, fz) = game.player_forward();
    let dist = game.beam_hit_dist.max(NEAR_PLANE + 0.1);
    let start = Vec3::new(game.player_x + fx * 0.35, 1.25, game.player_z + fz * 0.35);
    let end = Vec3::new(game.player_x + fx * dist, 1.55, game.player_z + fz * dist);
    let col = if game.beam_hit_boss {
        pal.accent
    } else {
        pal.green
    };
    batch.emit_3d_line(cam, start, end, LineStyle::fg(col, alpha, 0.05));
    batch.emit_3d_line(
        cam,
        Vec3::new(start.x, start.y + 0.06, start.z),
        end,
        LineStyle::fg(pal.ink, alpha * 0.85, 0.05),
    );
}

fn emit_crosshair(game: &DraculaGame, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    let locked = game.reticle_locked_on_boss();
    let cross_col = if game.charge == 3 && locked {
        pal.coral
    } else if game.charge == 3 {
        pal.accent
    } else {
        pal.ink
    };
    let rx = 0.035 / aspect;
    let ry = 0.035;
    batch.emit_hud_line(-rx, 0.0, -rx * 0.35, 0.0, cross_col, 0.95);
    batch.emit_hud_line(rx * 0.35, 0.0, rx, 0.0, cross_col, 0.95);
    batch.emit_hud_line(0.0, -ry, 0.0, -ry * 0.35, cross_col, 0.95);
    batch.emit_hud_line(0.0, ry * 0.35, 0.0, ry, cross_col, 0.95);
    if locked && game.charge == 3 {
        let d = 0.055;
        let dx = d / aspect;
        batch.emit_hud_line(0.0, d, dx, 0.0, pal.accent, 0.95);
        batch.emit_hud_line(dx, 0.0, 0.0, -d, pal.accent, 0.95);
        batch.emit_hud_line(0.0, -d, -dx, 0.0, pal.accent, 0.95);
        batch.emit_hud_line(-dx, 0.0, 0.0, d, pal.accent, 0.95);
    }
}

fn emit_charge_and_boss_bars(game: &DraculaGame, pal: &Palette, batch: &mut SceneBatch) {
    let bar_w = 0.42;
    let seg_w = bar_w / 3.0;
    let charge_col = if game.charge == 3 {
        pal.accent
    } else {
        pal.green
    };
    for i in 0..3_u8 {
        let x0 = -0.5 * bar_w + f32::from(i) * seg_w + 0.008;
        let x1 = x0 + seg_w - 0.016;
        if i < game.charge {
            batch.emit_hud_rect(x0, -0.90, x1, -0.84, charge_col, 0.9);
        }
        batch.emit_hud_box_outline(x0, -0.90, x1, -0.84, pal.ink, 0.85);
    }
    for i in 0..3_u8 {
        let x0 = -0.92 + f32::from(i) * 0.14;
        let x1 = x0 + 0.125;
        if i < game.boss_hp {
            batch.emit_hud_rect(x0, 0.85, x1, 0.91, pal.coral, 0.9);
        }
        batch.emit_hud_box_outline(x0, 0.85, x1, 0.91, pal.ink, 0.85);
    }
}

fn emit_life_pips(game: &DraculaGame, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    for i in 0..3_u8 {
        let hx = -0.90 + f32::from(i) * 0.07;
        let hy = 0.77;
        let col = if i < game.lives { pal.green } else { pal.grid };
        let dx = 0.024 / aspect;
        let dy = 0.024;
        let fill = if i < game.lives { 0.9 } else { 0.0 };
        batch.emit_hud_rect(
            hx - dx * 0.6,
            hy - dy * 0.6,
            hx + dx * 0.6,
            hy + dy * 0.6,
            col,
            fill,
        );
        batch.emit_hud_box_outline(hx - dx, hy - dy, hx + dx, hy + dy, col, 0.95);
    }
}

fn emit_crosshair_and_bars(game: &DraculaGame, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    emit_crosshair(game, pal, aspect, batch);
    emit_charge_and_boss_bars(game, pal, batch);
    emit_life_pips(game, pal, aspect, batch);
}

fn emit_mini_radar(game: &DraculaGame, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    let rad_half_y = 0.22;
    let rad_half_x = rad_half_y / aspect;
    let radar_x = 0.93 - rad_half_x;
    let radar_y = 0.71;
    batch.emit_hud_rect(
        radar_x - rad_half_x,
        radar_y - rad_half_y,
        radar_x + rad_half_x,
        radar_y + rad_half_y,
        pal.bg,
        0.85,
    );
    batch.emit_hud_box_outline(
        radar_x - rad_half_x,
        radar_y - rad_half_y,
        radar_x + rad_half_x,
        radar_y + rad_half_y,
        pal.blue,
        0.9,
    );
    let to_radar = |wx: f32, wz: f32| -> (f32, f32) {
        (
            radar_x + (wx / ARENA_HALF) * rad_half_x,
            radar_y - (wz / ARENA_HALF) * rad_half_y,
        )
    };
    for &(cx, cz) in &PILLARS {
        let (rx, ry) = to_radar(cx, cz);
        let prx = (PILLAR_RADIUS / ARENA_HALF) * rad_half_x;
        let pry = (PILLAR_RADIUS / ARENA_HALF) * rad_half_y;
        batch.emit_hud_box_outline(rx - prx, ry - pry, rx + prx, ry + pry, pal.blue, 0.8);
    }
    for (idx, &(rx_w, rz_w)) in game.relic_pos.iter().enumerate() {
        if game.relic_alive[idx] {
            let (rx, ry) = to_radar(rx_w, rz_w);
            let d = 0.014;
            batch.emit_hud_rect(
                rx - d / aspect,
                ry - d,
                rx + d / aspect,
                ry + d,
                pal.accent,
                0.95,
            );
        }
    }
    if game.state != GameState::Vanished {
        let (bx, by) = to_radar(game.boss_x, game.boss_z);
        let col = if game.charge == 3 {
            pal.coral
        } else {
            pal.blue
        };
        let d = 0.018;
        batch.emit_hud_rect(bx - d / aspect, by - d, bx + d / aspect, by + d, col, 0.95);
    }
    let (px, py) = to_radar(game.player_x, game.player_z);
    let (fx, fz) = game.player_forward();
    batch.emit_hud_line(
        px,
        py,
        px + (fx * 0.045) / aspect,
        py - fz * 0.045,
        pal.green,
        1.0,
    );
    let pd = 0.013;
    batch.emit_hud_rect(
        px - pd / aspect,
        py - pd,
        px + pd / aspect,
        py + pd,
        pal.green,
        1.0,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai::InputState;
    use crate::math3d::VERTEX_FLOATS;

    #[test]
    fn scene_emits_opaque_pillars_biased_lines_and_unclipped_hud() {
        let mut game = DraculaGame::new(202_691, false);
        let pal = Palette::default();
        let mut batch = SceneBatch::new();

        build_scene(&game, &pal, 16.0 / 9.0, &mut batch);
        assert_ne!(batch.triangles_clip, [] as [f32; 0]);
        assert_ne!(batch.lines_clip, [] as [f32; 0]);
        assert_ne!(batch.hud_triangles, [] as [f32; 0]);
        assert_ne!(batch.hud_lines, [] as [f32; 0]);
        assert!(batch.c2d_3d.len() > 10);

        for chunk in batch.triangles_clip.as_chunks::<VERTEX_FLOATS>().0 {
            assert!(chunk[3] >= NEAR_PLANE - 1e-5);
            assert!((chunk[0] / chunk[3]).is_finite());
        }
        for chunk in batch.lines_clip.as_chunks::<VERTEX_FLOATS>().0 {
            assert!(chunk[3] >= NEAR_PLANE - 1e-5);
            assert!((chunk[0] / chunk[3]).is_finite());
        }

        game.charge = 1;
        game.relics_collected = 1;
        game.relics_active = 2;
        game.bats.push(crate::game::ShadowBat {
            x: 0.0,
            z: 2.0,
            vx: 0.0,
            vz: 4.0,
        });
        game.player_yaw = std::f32::consts::PI;
        build_scene(&game, &pal, 16.0 / 9.0, &mut batch);

        game.charge = 3;
        game.relics_collected = 3;
        game.relics_active = 0;
        game.relic_alive = [false; 3];
        game.boss_x = 0.0;
        game.boss_z = -5.0;
        game.player_x = 0.0;
        game.player_z = 8.0;
        // Charge == 3 unlocked reticle (facing away -> pillars behind camera clip < 3) + miss beam.
        game.player_yaw = std::f32::consts::PI;
        game.beam_cooldown = 0.0;
        game.step_fixed(InputState {
            thrust: 0,
            turn: 0,
            fire: true,
        });
        assert!(!game.beam_hit_boss);
        build_scene(&game, &pal, 16.0 / 9.0, &mut batch);
        game.beam_cooldown = 0.0;
        // Charge == 3 locked reticle before firing.
        game.player_yaw = 0.0;
        build_scene(&game, &pal, 16.0 / 9.0, &mut batch);
        game.step_fixed(InputState {
            thrust: 0,
            turn: 0,
            fire: true,
        });
        build_scene(&game, &pal, 0.0, &mut batch);
        assert_ne!(batch.hud_lines, [] as [f32; 0]);

        game.boss_hp = 1;
        game.charge = 3;
        game.relics_collected = 3;
        game.relics_active = 0;
        game.relic_alive = [false; 3];
        game.beam_cooldown = 0.0;
        game.step_fixed(InputState {
            thrust: 0,
            turn: 0,
            fire: true,
        });
        assert_eq!(game.state, GameState::Vanished);
        game.step_fixed(InputState::default());
        build_scene(&game, &pal, 16.0 / 9.0, &mut batch);
        assert_ne!(batch.lines_clip, [] as [f32; 0]);
    }
}
