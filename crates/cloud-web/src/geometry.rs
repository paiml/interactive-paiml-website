//! Procedural 3D cinema geometry builder for WebGL2.
//!
//! Emits 11-float interleaved vertices `(x, y, z, nx, ny, nz, r, g, b, a, emissive)`
//! across three cleanly layered buffers:
//! - `shadow_quads` (Pass 2: soft radial AO contact shadows on `FLOOR_Y = -1.60`)
//! - `lit_triangles` (Pass 3: chamfered pillars, hero core + obsidian orbital ring,
//!   faceted AZ diamonds, and skin-specific 3D payload silhouettes)
//! - `fx_quads` (Pass 4: additive thick camera-aligned 3D conduit ribbons with
//!   directional light pulses + soft emissive halo sprites)

use crate::math3d::Vec3;
use crate::sim::{AzHealth, LoadBalancerSim, PacketPhase, RequestPacket, AZ_COUNT, TARGETS_PER_AZ};
use crate::skin::{ChampionPromotion, PayloadShape, StageSkin, StageSkinId};
use std::f32::consts::TAU;

/// Obsidian studio floor elevation — backend pillars seat directly on `FLOOR_Y`.
pub const FLOOR_Y: f32 = -1.60;
/// Contact shadow elevation slightly above floor to prevent z-fighting.
const SHADOW_Y: f32 = FLOOR_Y + 0.004;

/// Core semantic palette from `site/content/tokens.toml` (Obsidian + Amber Gold + Green + Coral).
pub const COLOR_AMBER: [f32; 4] = [1.0, 176.0 / 255.0, 0.0, 1.0]; // #ffb000
pub const COLOR_EMERALD: [f32; 4] = [107.0 / 255.0, 217.0 / 255.0, 104.0 / 255.0, 1.0]; // #6bd968
pub const COLOR_CRIMSON: [f32; 4] = [1.0, 93.0 / 255.0, 59.0 / 255.0, 1.0]; // #ff5d3b
pub const COLOR_OBSIDIAN_METAL: [f32; 4] = [0.15, 0.14, 0.125, 1.0];
pub const COLOR_ARCHIVED: [f32; 4] = [0.34, 0.36, 0.40, 1.0];

/// Interleaved float count per vertex: `pos(3) + normal(3) + color(4) + emissive(1)`.
pub const FLOATS_PER_VERTEX: usize = 11;

/// Layered vertex buffers produced each frame from simulation state + lesson skin.
#[derive(Debug, Default)]
pub struct SceneGeometry {
    /// Pass 2: soft radial ambient-occlusion contact shadow quads on `FLOOR_Y`.
    pub shadow_quads: Vec<f32>,
    /// Pass 3: opaque PBR-lit 3D props with true outward surface normals.
    pub lit_triangles: Vec<f32>,
    /// Pass 4: additive luminous conduit ribbons and soft radial halo sprites.
    pub fx_quads: Vec<f32>,
}

impl SceneGeometry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            shadow_quads: Vec::with_capacity(2048),
            lit_triangles: Vec::with_capacity(24_576),
            fx_quads: Vec::with_capacity(8192),
        }
    }

    pub fn clear(&mut self) {
        self.shadow_quads.clear();
        self.lit_triangles.clear();
        self.fx_quads.clear();
    }

    /// Backwards-compatible default build using the neutral `AwsAlb` skin and cinema eye.
    pub fn build(&mut self, sim: &LoadBalancerSim) {
        let skin = StageSkin::default();
        let promo = ChampionPromotion::new();
        self.build_cinema(sim, &skin, Vec3::new(6.4, 4.2, 9.6), &promo);
    }

    /// Rebuilds the complete multi-pass 3D cinema scene for `sim` and `skin`.
    pub fn build_cinema(
        &mut self,
        sim: &LoadBalancerSim,
        skin: &StageSkin,
        eye_pos: Vec3,
        promo: &ChampionPromotion,
    ) {
        self.clear();
        self.push_contact_shadows(sim);
        self.push_conduit_ribbons(sim, skin, eye_pos, promo);
        self.push_hero_core(sim, skin, eye_pos);
        self.push_az_and_target_nodes(sim, skin, eye_pos, promo);
        self.push_packets(sim, skin, eye_pos);
        if skin.id == StageSkinId::UcModelRegistry {
            self.push_champion_ring(sim, skin, eye_pos, promo);
        }
    }

    fn push_vertex(buf: &mut Vec<f32>, p: Vec3, n: Vec3, c: [f32; 4], emissive: f32) {
        buf.extend_from_slice(&[
            p.x, p.y, p.z, n.x, n.y, n.z, c[0], c[1], c[2], c[3], emissive,
        ]);
    }

    fn push_lit_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 4], emissive: f32) {
        let n = (b - a).cross(c - a).normalize();
        Self::push_vertex(&mut self.lit_triangles, a, n, color, emissive);
        Self::push_vertex(&mut self.lit_triangles, b, n, color, emissive);
        Self::push_vertex(&mut self.lit_triangles, c, n, color, emissive);
    }

    fn push_lit_quad(
        &mut self,
        a: Vec3,
        b: Vec3,
        c: Vec3,
        d: Vec3,
        color: [f32; 4],
        emissive: f32,
    ) {
        self.push_lit_tri(a, b, c, color, emissive);
        self.push_lit_tri(a, c, d, color, emissive);
    }

    /// Emits a soft radial quad in `shadow_quads` (`a_normal.xy` holds local UV `[-1, 1]`).
    fn push_floor_shadow_disc(&mut self, center_xz: Vec3, radius: f32, alpha: f32) {
        let y = SHADOW_Y;
        let col = [0.0, 0.0, 0.0, alpha];
        let p0 = Vec3::new(center_xz.x - radius, y, center_xz.z - radius);
        let p1 = Vec3::new(center_xz.x + radius, y, center_xz.z - radius);
        let p2 = Vec3::new(center_xz.x + radius, y, center_xz.z + radius);
        let p3 = Vec3::new(center_xz.x - radius, y, center_xz.z + radius);
        let u0 = Vec3::new(-1.0, -1.0, 0.0);
        let u1 = Vec3::new(1.0, -1.0, 0.0);
        let u2 = Vec3::new(1.0, 1.0, 0.0);
        let u3 = Vec3::new(-1.0, 1.0, 0.0);
        Self::push_vertex(&mut self.shadow_quads, p0, u0, col, 0.0);
        Self::push_vertex(&mut self.shadow_quads, p1, u1, col, 0.0);
        Self::push_vertex(&mut self.shadow_quads, p2, u2, col, 0.0);
        Self::push_vertex(&mut self.shadow_quads, p0, u0, col, 0.0);
        Self::push_vertex(&mut self.shadow_quads, p2, u2, col, 0.0);
        Self::push_vertex(&mut self.shadow_quads, p3, u3, col, 0.0);
    }

    /// Emits a camera-facing radial additive halo sprite (`emissive = 0.0` marks radial mode).
    fn push_halo_sprite(&mut self, center: Vec3, eye_pos: Vec3, radius: f32, color: [f32; 4]) {
        let fwd = (eye_pos - center).normalize();
        let right = Vec3::new(0.0, 1.0, 0.0)
            .cross(fwd)
            .normalize()
            .scale(radius);
        let up = fwd.cross(right).normalize().scale(radius);
        let p0 = center - right - up;
        let p1 = center + right - up;
        let p2 = center + right + up;
        let p3 = center - right + up;
        let u0 = Vec3::new(-1.0, -1.0, 0.0);
        let u1 = Vec3::new(1.0, -1.0, 0.0);
        let u2 = Vec3::new(1.0, 1.0, 0.0);
        let u3 = Vec3::new(-1.0, 1.0, 0.0);
        Self::push_vertex(&mut self.fx_quads, p0, u0, color, 0.0);
        Self::push_vertex(&mut self.fx_quads, p1, u1, color, 0.0);
        Self::push_vertex(&mut self.fx_quads, p2, u2, color, 0.0);
        Self::push_vertex(&mut self.fx_quads, p0, u0, color, 0.0);
        Self::push_vertex(&mut self.fx_quads, p2, u2, color, 0.0);
        Self::push_vertex(&mut self.fx_quads, p3, u3, color, 0.0);
    }

    /// Emits a thick camera-aligned 3D conduit ribbon (`emissive = 1.0` marks beam mode,
    /// `a_normal.x` = longitudinal `t in [0, 1]`, `a_normal.y` = across `[-1, 1]`, `a_normal.z` = pulse speed).
    fn push_beam_quad(
        &mut self,
        a: Vec3,
        b: Vec3,
        eye_pos: Vec3,
        half_width: f32,
        color: [f32; 4],
        pulse_speed: f32,
    ) {
        let mid = a.lerp(b, 0.5);
        let dir = b - a;
        let view = eye_pos - mid;
        let side = dir.cross(view).normalize().scale(half_width);
        let p0 = a - side;
        let p1 = a + side;
        let p2 = b + side;
        let p3 = b - side;
        let n0 = Vec3::new(0.0, -1.0, pulse_speed);
        let n1 = Vec3::new(0.0, 1.0, pulse_speed);
        let n2 = Vec3::new(1.0, 1.0, pulse_speed);
        let n3 = Vec3::new(1.0, -1.0, pulse_speed);
        Self::push_vertex(&mut self.fx_quads, p0, n0, color, 1.0);
        Self::push_vertex(&mut self.fx_quads, p1, n1, color, 1.0);
        Self::push_vertex(&mut self.fx_quads, p2, n2, color, 1.0);
        Self::push_vertex(&mut self.fx_quads, p0, n0, color, 1.0);
        Self::push_vertex(&mut self.fx_quads, p2, n2, color, 1.0);
        Self::push_vertex(&mut self.fx_quads, p3, n3, color, 1.0);
    }

    fn push_contact_shadows(&mut self, sim: &LoadBalancerSim) {
        // Wide soft pool under Tier-1 apex core
        self.push_floor_shadow_disc(sim.alb_position, 1.15, 0.34);
        for az_idx in 0..AZ_COUNT {
            let az = sim.azs[az_idx];
            self.push_floor_shadow_disc(az.position, 0.72, 0.36);
            for local in 0..TARGETS_PER_AZ {
                let target = sim.targets[az_idx * TARGETS_PER_AZ + local];
                self.push_floor_shadow_disc(target.position, 0.54, 0.72);
            }
        }
    }

    fn push_conduit_ribbons(
        &mut self,
        sim: &LoadBalancerSim,
        skin: &StageSkin,
        eye_pos: Vec3,
        promo: &ChampionPromotion,
    ) {
        for az_idx in 0..AZ_COUNT {
            let az = sim.azs[az_idx];
            let dimmed_uc = skin.id == StageSkinId::UcModelRegistry && az_idx != promo.target_az;
            let (edge_color, pulse_speed) = conduit_style(az.health, dimmed_uc, skin, true);
            self.push_beam_quad(
                sim.alb_position,
                az.position,
                eye_pos,
                0.032,
                edge_color,
                pulse_speed,
            );
            let (sub_color, sub_pulse) = conduit_style(az.health, dimmed_uc, skin, false);
            for local in 0..TARGETS_PER_AZ {
                let target = sim.targets[az_idx * TARGETS_PER_AZ + local];
                let tgt_top = Vec3::new(target.position.x, FLOOR_Y + 0.35, target.position.z);
                self.push_beam_quad(az.position, tgt_top, eye_pos, 0.022, sub_color, sub_pulse);
            }
        }
    }

    fn push_hero_core(&mut self, sim: &LoadBalancerSim, skin: &StageSkin, eye_pos: Vec3) {
        let t = sim.sim_time as f32;
        let pulse = 1.0 + 0.055 * (t * 3.2).sin();
        self.push_octahedron(sim.alb_position, 0.44 * pulse, skin.primary_color, 0.72);
        // Counter-rotating dark-obsidian architectural ring framing the hero centerpiece
        self.push_orbital_ring(
            sim.alb_position,
            0.70,
            0.055,
            -t * 0.55,
            0.32,
            COLOR_OBSIDIAN_METAL,
            0.08,
        );
        self.push_halo_sprite(
            sim.alb_position,
            eye_pos,
            1.05 * pulse,
            [
                skin.primary_color[0],
                skin.primary_color[1],
                skin.primary_color[2],
                0.24,
            ],
        );
    }

    fn push_az_and_target_nodes(
        &mut self,
        sim: &LoadBalancerSim,
        skin: &StageSkin,
        eye_pos: Vec3,
        promo: &ChampionPromotion,
    ) {
        for az_idx in 0..AZ_COUNT {
            self.push_single_az(sim, skin, eye_pos, promo, az_idx);
        }
    }

    fn push_single_az(
        &mut self,
        sim: &LoadBalancerSim,
        skin: &StageSkin,
        eye_pos: Vec3,
        promo: &ChampionPromotion,
        az_idx: usize,
    ) {
        let az = sim.azs[az_idx];
        let is_uc = skin.id == StageSkinId::UcModelRegistry;
        let is_uc_champ = is_uc && az_idx == promo.target_az;
        let is_uc_dim = is_uc && !is_uc_champ;
        let (az_color, az_emissive) = az_node_style(az.health, is_uc_champ, is_uc_dim, skin);
        self.push_octahedron(az.position, 0.34, az_color, az_emissive);
        self.push_halo_sprite(
            az.position,
            eye_pos,
            0.62,
            [az_color[0], az_color[1], az_color[2], 0.16],
        );
        for local in 0..TARGETS_PER_AZ {
            let target = sim.targets[az_idx * TARGETS_PER_AZ + local];
            let load_ratio = ((target.in_flight as f32) / 6.0).clamp(0.0, 1.0);
            let height = (0.38 + 0.72 * load_ratio) * skin.target_height_scale;
            let (body_col, cap_col, cap_emissive) =
                pillar_style(az.health, is_uc_dim, load_ratio, skin);
            self.push_chamfered_pillar(
                Vec3::new(target.position.x, FLOOR_Y, target.position.z),
                0.26,
                height,
                0.035,
                body_col,
                cap_col,
                cap_emissive,
            );
        }
    }

    fn push_packets(&mut self, sim: &LoadBalancerSim, skin: &StageSkin, eye_pos: Vec3) {
        for pkt in &sim.packets {
            let pos = sim.packet_world_pos(pkt);
            let dir = packet_direction(sim, pkt);
            let (c1, c2) = packet_colors(pkt.phase, skin);
            self.push_payload_mesh(skin.payload_shape, pos, dir, c1, c2);
            self.push_halo_sprite(pos, eye_pos, 0.34, [c1[0], c1[1], c1[2], 0.32]);
        }
    }

    fn push_payload_mesh(
        &mut self,
        shape: PayloadShape,
        pos: Vec3,
        dir: Vec3,
        c1: [f32; 4],
        c2: [f32; 4],
    ) {
        match shape {
            PayloadShape::HexPrism => self.push_hex_prism(pos, 0.15, 0.18, c1, 0.55),
            PayloadShape::TwinRingCapsule => self.push_twin_capsule(pos, 0.14, c1, c2, 0.55),
            PayloadShape::AerodynamicChevron => self.push_chevron_dart(pos, dir, 0.165, c1, 0.65),
            PayloadShape::TokenBlock => self.push_token_block(pos, 0.15, c1, c2, 0.62),
            PayloadShape::ChampionRing => self.push_octahedron(pos, 0.135, c1, 0.65),
        }
    }

    fn push_champion_ring(
        &mut self,
        sim: &LoadBalancerSim,
        skin: &StageSkin,
        eye_pos: Vec3,
        promo: &ChampionPromotion,
    ) {
        let positions = [
            sim.azs[0].position,
            sim.azs[1].position,
            sim.azs[2].position,
        ];
        let ring_pos = promo.ring_world_pos(positions);
        let t = sim.sim_time as f32;
        let glow = 1.05 + promo.lock_flash * 0.95;
        let radius = 0.52 + promo.lock_flash * 0.08;
        self.push_orbital_ring(
            ring_pos,
            radius,
            0.06,
            t * 1.4,
            0.18,
            skin.primary_color,
            glow,
        );
        self.push_halo_sprite(
            ring_pos,
            eye_pos,
            0.95 + promo.lock_flash * 0.45,
            [
                skin.primary_color[0],
                skin.primary_color[1],
                skin.primary_color[2],
                0.28 + promo.lock_flash * 0.32,
            ],
        );
    }

    fn push_octahedron(&mut self, center: Vec3, radius: f32, color: [f32; 4], emissive: f32) {
        let top = center + Vec3::new(0.0, radius, 0.0);
        let bot = center + Vec3::new(0.0, -radius, 0.0);
        let ring = [
            center + Vec3::new(radius, 0.0, 0.0),
            center + Vec3::new(0.0, 0.0, radius),
            center + Vec3::new(-radius, 0.0, 0.0),
            center + Vec3::new(0.0, 0.0, -radius),
        ];
        for i in 0..4 {
            let next = (i + 1) % 4;
            // Counter-clockwise outward winding
            self.push_lit_tri(top, ring[next], ring[i], color, emissive);
            self.push_lit_tri(bot, ring[i], ring[next], color, emissive);
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn push_chamfered_pillar(
        &mut self,
        floor_center: Vec3,
        half_w: f32,
        height: f32,
        bevel: f32,
        body_col: [f32; 4],
        cap_col: [f32; 4],
        cap_emissive: f32,
    ) {
        let y0 = floor_center.y;
        let y_bevel = y0 + (height - bevel).max(0.08);
        let y1 = y0 + height.max(0.12);
        let b = half_w;
        let ib = (half_w - bevel).max(0.08);

        let bot = [
            Vec3::new(floor_center.x - b, y0, floor_center.z - b),
            Vec3::new(floor_center.x + b, y0, floor_center.z - b),
            Vec3::new(floor_center.x + b, y0, floor_center.z + b),
            Vec3::new(floor_center.x - b, y0, floor_center.z + b),
        ];
        let mid = [
            Vec3::new(floor_center.x - b, y_bevel, floor_center.z - b),
            Vec3::new(floor_center.x + b, y_bevel, floor_center.z - b),
            Vec3::new(floor_center.x + b, y_bevel, floor_center.z + b),
            Vec3::new(floor_center.x - b, y_bevel, floor_center.z + b),
        ];
        let top = [
            Vec3::new(floor_center.x - ib, y1, floor_center.z - ib),
            Vec3::new(floor_center.x + ib, y1, floor_center.z - ib),
            Vec3::new(floor_center.x + ib, y1, floor_center.z + ib),
            Vec3::new(floor_center.x - ib, y1, floor_center.z + ib),
        ];

        // 4 vertical side walls + 4 45-deg top bevel faces (outward CCW winding)
        for i in 0..4 {
            let next = (i + 1) % 4;
            self.push_lit_quad(bot[next], bot[i], mid[i], mid[next], body_col, 0.06);
            self.push_lit_quad(
                mid[next],
                mid[i],
                top[i],
                top[next],
                cap_col,
                cap_emissive * 0.45,
            );
        }
        // Emissive top status cap
        self.push_lit_quad(top[0], top[3], top[2], top[1], cap_col, cap_emissive);
    }

    #[allow(clippy::too_many_arguments)]
    fn push_orbital_ring(
        &mut self,
        center: Vec3,
        radius: f32,
        thickness: f32,
        yaw_angle: f32,
        tilt: f32,
        color: [f32; 4],
        emissive: f32,
    ) {
        const SEGS: usize = 16;
        let inner = (radius - thickness).max(0.05);
        let outer = radius + thickness;
        let half_h = thickness * 0.55;
        let (ct, st) = (tilt.cos(), tilt.sin());
        let rot = |p: Vec3| -> Vec3 {
            let (cy, sy) = (yaw_angle.cos(), yaw_angle.sin());
            let rx = p.x * cy - p.z * sy;
            let rz = p.x * sy + p.z * cy;
            let ty = p.y * ct - rz * st;
            let tz = p.y * st + rz * ct;
            center + Vec3::new(rx, ty, tz)
        };
        for i in 0..SEGS {
            let a0 = (i as f32) * (TAU / SEGS as f32);
            let a1 = ((i + 1) % SEGS) as f32 * (TAU / SEGS as f32);
            let (c0, s0) = (a0.cos(), a0.sin());
            let (c1, s1) = (a1.cos(), a1.sin());
            let it0 = rot(Vec3::new(inner * c0, half_h, inner * s0));
            let ot0 = rot(Vec3::new(outer * c0, half_h, outer * s0));
            let ot1 = rot(Vec3::new(outer * c1, half_h, outer * s1));
            let it1 = rot(Vec3::new(inner * c1, half_h, inner * s1));
            let ob0 = rot(Vec3::new(outer * c0, -half_h, outer * s0));
            let ob1 = rot(Vec3::new(outer * c1, -half_h, outer * s1));
            self.push_lit_quad(it0, it1, ot1, ot0, color, emissive);
            self.push_lit_quad(ot0, ot1, ob1, ob0, color, emissive * 0.7);
        }
    }

    fn push_hex_prism(
        &mut self,
        center: Vec3,
        radius: f32,
        height: f32,
        color: [f32; 4],
        emissive: f32,
    ) {
        let hh = height * 0.5;
        let top_c = center + Vec3::new(0.0, hh, 0.0);
        let bot_c = center + Vec3::new(0.0, -hh, 0.0);
        for i in 0..6 {
            let a0 = (i as f32) * (TAU / 6.0);
            let a1 = ((i + 1) % 6) as f32 * (TAU / 6.0);
            let t0 = center + Vec3::new(radius * a0.cos(), hh, radius * a0.sin());
            let t1 = center + Vec3::new(radius * a1.cos(), hh, radius * a1.sin());
            let b0 = center + Vec3::new(radius * a0.cos(), -hh, radius * a0.sin());
            let b1 = center + Vec3::new(radius * a1.cos(), -hh, radius * a1.sin());
            self.push_lit_tri(top_c, t1, t0, color, emissive);
            self.push_lit_tri(bot_c, b0, b1, color, emissive * 0.7);
            self.push_lit_quad(b0, b1, t1, t0, color, emissive);
        }
    }

    fn push_twin_capsule(
        &mut self,
        center: Vec3,
        r: f32,
        c1: [f32; 4],
        c2: [f32; 4],
        emissive: f32,
    ) {
        self.push_octahedron(
            center + Vec3::new(0.0, r * 0.45, 0.0),
            r * 0.82,
            c1,
            emissive,
        );
        self.push_octahedron(
            center - Vec3::new(0.0, r * 0.45, 0.0),
            r * 0.82,
            c2,
            emissive,
        );
    }

    fn push_chevron_dart(
        &mut self,
        center: Vec3,
        dir: Vec3,
        len: f32,
        color: [f32; 4],
        emissive: f32,
    ) {
        let f = dir.normalize();
        let ref_up = if f.y.abs() > 0.92 {
            Vec3::new(1.0, 0.0, 0.0)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        };
        let r = f.cross(ref_up).normalize().scale(len * 0.55);
        let u = r.cross(f).normalize().scale(len * 0.45);
        let tip = center + f.scale(len);
        let tail = center - f.scale(len * 0.65);
        let wing_l = center - r;
        let wing_r = center + r;
        let dorsal = center + u;
        let ventral = center - u;
        self.push_lit_tri(tip, wing_l, dorsal, color, emissive);
        self.push_lit_tri(tip, dorsal, wing_r, color, emissive);
        self.push_lit_tri(tip, wing_r, ventral, color, emissive);
        self.push_lit_tri(tip, ventral, wing_l, color, emissive);
        self.push_lit_tri(tail, dorsal, wing_l, color, emissive * 0.7);
        self.push_lit_tri(tail, wing_r, dorsal, color, emissive * 0.7);
        self.push_lit_tri(tail, ventral, wing_r, color, emissive * 0.7);
        self.push_lit_tri(tail, wing_l, ventral, color, emissive * 0.7);
    }

    fn push_token_block(
        &mut self,
        center: Vec3,
        r: f32,
        c1: [f32; 4],
        c2: [f32; 4],
        emissive: f32,
    ) {
        self.push_chamfered_pillar(
            center - Vec3::new(r * 0.65, r * 0.55, 0.0),
            r * 0.52,
            r * 1.1,
            0.02,
            c1,
            c1,
            emissive,
        );
        self.push_chamfered_pillar(
            center + Vec3::new(r * 0.65, -r * 0.55, 0.0),
            r * 0.52,
            r * 1.1,
            0.02,
            c2,
            c2,
            emissive,
        );
    }
}

fn conduit_style(
    health: AzHealth,
    dimmed_uc: bool,
    skin: &StageSkin,
    primary_leg: bool,
) -> ([f32; 4], f32) {
    if health == AzHealth::Tripped {
        let a = if primary_leg { 0.28 } else { 0.20 };
        let spd = if primary_leg { -1.8 } else { -1.4 };
        return (
            [COLOR_CRIMSON[0], COLOR_CRIMSON[1], COLOR_CRIMSON[2], a],
            spd,
        );
    }
    if dimmed_uc {
        let a = if primary_leg { 0.24 } else { 0.18 };
        let spd = if primary_leg { 0.5 } else { 0.4 };
        let c = skin.secondary_color;
        return ([c[0], c[1], c[2], a], spd);
    }
    let (c, a, spd) = if primary_leg {
        (skin.primary_color, 0.78, 1.6)
    } else {
        (skin.secondary_color, 0.68, 1.4)
    };
    ([c[0], c[1], c[2], a], spd)
}

fn az_node_style(
    health: AzHealth,
    is_uc_champ: bool,
    is_uc_dim: bool,
    skin: &StageSkin,
) -> ([f32; 4], f32) {
    if health == AzHealth::Tripped {
        (COLOR_CRIMSON, 0.55)
    } else if is_uc_champ {
        (skin.primary_color, 0.50)
    } else if is_uc_dim {
        (COLOR_ARCHIVED, 0.08)
    } else {
        (skin.secondary_color, 0.32)
    }
}

fn pillar_style(
    health: AzHealth,
    is_uc_dim: bool,
    load_ratio: f32,
    skin: &StageSkin,
) -> ([f32; 4], [f32; 4], f32) {
    if health == AzHealth::Tripped {
        (COLOR_CRIMSON, COLOR_CRIMSON, 0.85)
    } else if is_uc_dim {
        (COLOR_ARCHIVED, skin.secondary_color, 0.15)
    } else {
        let base = blend_color(skin.secondary_color, skin.primary_color, load_ratio);
        (base, base, 0.85)
    }
}

fn packet_direction(sim: &LoadBalancerSim, pkt: &RequestPacket) -> Vec3 {
    match pkt.phase {
        PacketPhase::AlbToAz => (sim.azs[pkt.az_idx].position - sim.alb_position).normalize(),
        PacketPhase::AzToTarget => {
            (sim.targets[pkt.target_idx].position - sim.azs[pkt.az_idx].position).normalize()
        }
        PacketPhase::Processing => Vec3::new(0.0, 1.0, 0.0),
    }
}

fn packet_colors(phase: PacketPhase, skin: &StageSkin) -> ([f32; 4], [f32; 4]) {
    match phase {
        PacketPhase::AlbToAz => (skin.payload_primary, skin.payload_secondary),
        PacketPhase::AzToTarget => (skin.payload_secondary, skin.payload_primary),
        PacketPhase::Processing => (skin.secondary_color, skin.primary_color),
    }
}

fn blend_color(a: [f32; 4], b: [f32; 4], t: f32) -> [f32; 4] {
    let k = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * k,
        a[1] + (b[1] - a[1]) * k,
        a[2] + (b[2] - a[2]) * k,
        a[3] + (b[3] - a[3]) * k,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scene_geometry_builds_valid_11_float_buffers_for_all_skins() {
        let mut sim = LoadBalancerSim::new(42);
        for _ in 0..80 {
            sim.step(0.02);
        }
        let mut geom = SceneGeometry::new();
        geom.build(&sim);
        assert!(!geom.lit_triangles.is_empty());
        assert!(!geom.shadow_quads.is_empty());
        assert!(!geom.fx_quads.is_empty());

        let mut promo = ChampionPromotion::new();
        promo.trigger_promote();
        promo.step(0.30);
        let eye = Vec3::new(6.4, 4.2, 9.6);

        for id in [
            StageSkinId::AwsAlb,
            StageSkinId::AwsAlbJar,
            StageSkinId::AwsAlbPython,
            StageSkinId::AwsAlbRust,
            StageSkinId::DatabricksAiGateway,
            StageSkinId::UcModelRegistry,
        ] {
            let skin = StageSkin::for_id(id);
            geom.build_cinema(&sim, &skin, eye, &promo);
            assert_eq!(geom.lit_triangles.len() % (FLOATS_PER_VERTEX * 3), 0);
            assert_eq!(geom.shadow_quads.len() % (FLOATS_PER_VERTEX * 3), 0);
            assert_eq!(geom.fx_quads.len() % (FLOATS_PER_VERTEX * 3), 0);
            assert!(geom.lit_triangles.iter().all(|v| v.is_finite()));
            assert!(geom.shadow_quads.iter().all(|v| v.is_finite()));
            assert!(geom.fx_quads.iter().all(|v| v.is_finite()));
        }

        // Also cover tripped AZ branch in ribbons + nodes + chevron vertical axis.
        sim.toggle_az_failover(2);
        geom.build_cinema(
            &sim,
            &StageSkin::for_id(StageSkinId::AwsAlbRust),
            eye,
            &promo,
        );
        assert!(!geom.fx_quads.is_empty());
    }

    #[test]
    fn palette_matches_sovereign_tokens_toml() {
        let to_u8 = |c: [f32; 4]| -> [u8; 3] {
            [
                (c[0] * 255.0).round() as u8,
                (c[1] * 255.0).round() as u8,
                (c[2] * 255.0).round() as u8,
            ]
        };
        assert_eq!(to_u8(COLOR_AMBER), [0xff, 0xb0, 0x00]); // #ffb000
        assert_eq!(to_u8(COLOR_EMERALD), [0x6b, 0xd9, 0x68]); // #6bd968
        assert_eq!(to_u8(COLOR_CRIMSON), [0xff, 0x5d, 0x3b]); // #ff5d3b
    }
}
