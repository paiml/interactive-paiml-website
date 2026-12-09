//! Procedural 3D scene geometry builder for WebGL2.
//!
//! Emits interleaved `(x, y, z, r, g, b, a)` vertices for triangle meshes
//! (nodes, targets, packets) and line segments (floor grid, routing edges).

use crate::math3d::Vec3;
use crate::sim::{AzHealth, LoadBalancerSim, PacketPhase, AZ_COUNT, TARGETS_PER_AZ};

/// Color palette from `site/content/tokens.toml` (Obsidian + Amber Gold + Green + Coral).
pub const COLOR_AMBER: [f32; 4] = [1.0, 176.0 / 255.0, 0.0, 1.0]; // #ffb000
pub const COLOR_EMERALD: [f32; 4] = [107.0 / 255.0, 217.0 / 255.0, 104.0 / 255.0, 1.0]; // #6bd968
pub const COLOR_CRIMSON: [f32; 4] = [1.0, 93.0 / 255.0, 59.0 / 255.0, 1.0]; // #ff5d3b
pub const COLOR_GRID: [f32; 4] = [46.0 / 255.0, 43.0 / 255.0, 36.0 / 255.0, 0.55]; // #2e2b24
pub const COLOR_PACKET_GLOW: [f32; 4] = [1.0, 0.84, 0.35, 1.0];

/// Interleaved float count per vertex: `x, y, z, r, g, b, a`.
pub const FLOATS_PER_VERTEX: usize = 7;

/// Triangle and line buffers produced each frame from simulation state.
#[derive(Debug, Default)]
pub struct SceneGeometry {
    pub triangles: Vec<f32>,
    pub lines: Vec<f32>,
}

impl SceneGeometry {
    #[must_use]
    pub fn new() -> Self {
        Self {
            triangles: Vec::with_capacity(8192),
            lines: Vec::with_capacity(2048),
        }
    }

    pub fn clear(&mut self) {
        self.triangles.clear();
        self.lines.clear();
    }

    /// Rebuilds the full 3D AWS Load Balancer scene from `sim`.
    pub fn build(&mut self, sim: &LoadBalancerSim) {
        self.clear();
        self.push_floor_grid();
        self.push_routing_edges(sim);
        self.push_alb_node(sim);
        self.push_az_and_target_nodes(sim);
        self.push_packets(sim);
    }

    fn push_vertex(buf: &mut Vec<f32>, p: Vec3, c: [f32; 4]) {
        buf.extend_from_slice(&[p.x, p.y, p.z, c[0], c[1], c[2], c[3]]);
    }

    fn push_line(&mut self, a: Vec3, b: Vec3, color: [f32; 4]) {
        Self::push_vertex(&mut self.lines, a, color);
        Self::push_vertex(&mut self.lines, b, color);
    }

    fn push_tri(&mut self, a: Vec3, b: Vec3, c: Vec3, color: [f32; 4]) {
        Self::push_vertex(&mut self.triangles, a, color);
        Self::push_vertex(&mut self.triangles, b, color);
        Self::push_vertex(&mut self.triangles, c, color);
    }

    fn push_floor_grid(&mut self) {
        let y = -1.95_f32;
        let extent = 4.8_f32;
        for i in -4..=4 {
            let offset = (i as f32) * 1.2;
            self.push_line(
                Vec3::new(-extent, y, offset),
                Vec3::new(extent, y, offset),
                COLOR_GRID,
            );
            self.push_line(
                Vec3::new(offset, y, -extent),
                Vec3::new(offset, y, extent),
                COLOR_GRID,
            );
        }
    }

    fn push_routing_edges(&mut self, sim: &LoadBalancerSim) {
        for az_idx in 0..AZ_COUNT {
            let az = sim.azs[az_idx];
            let edge_color = match az.health {
                AzHealth::Healthy => [COLOR_AMBER[0], COLOR_AMBER[1], COLOR_AMBER[2], 0.45],
                AzHealth::Tripped => [COLOR_CRIMSON[0], COLOR_CRIMSON[1], COLOR_CRIMSON[2], 0.22],
            };
            self.push_line(sim.alb_position, az.position, edge_color);

            let sub_color = match az.health {
                AzHealth::Healthy => [COLOR_EMERALD[0], COLOR_EMERALD[1], COLOR_EMERALD[2], 0.42],
                AzHealth::Tripped => [COLOR_CRIMSON[0], COLOR_CRIMSON[1], COLOR_CRIMSON[2], 0.18],
            };
            for local in 0..TARGETS_PER_AZ {
                let target = sim.targets[az_idx * TARGETS_PER_AZ + local];
                self.push_line(az.position, target.position, sub_color);
            }
        }
    }

    fn push_alb_node(&mut self, sim: &LoadBalancerSim) {
        let pulse = 1.0 + 0.08 * ((sim.sim_time as f32) * 3.5).sin();
        self.push_octahedron(sim.alb_position, 0.48 * pulse, COLOR_AMBER);
    }

    fn push_az_and_target_nodes(&mut self, sim: &LoadBalancerSim) {
        for az_idx in 0..AZ_COUNT {
            let az = sim.azs[az_idx];
            let az_color = match az.health {
                AzHealth::Healthy => COLOR_EMERALD,
                AzHealth::Tripped => COLOR_CRIMSON,
            };
            self.push_octahedron(az.position, 0.34, az_color);

            for local in 0..TARGETS_PER_AZ {
                let target = sim.targets[az_idx * TARGETS_PER_AZ + local];
                let load_ratio = ((target.in_flight as f32) / 6.0).clamp(0.0, 1.0);
                let height = 0.22 + 0.42 * load_ratio;
                let color = match az.health {
                    AzHealth::Tripped => COLOR_CRIMSON,
                    AzHealth::Healthy => blend_color(COLOR_EMERALD, COLOR_AMBER, load_ratio),
                };
                self.push_box(target.position, Vec3::new(0.24, height, 0.24), color);
            }
        }
    }

    fn push_packets(&mut self, sim: &LoadBalancerSim) {
        for pkt in &sim.packets {
            let pos = sim.packet_world_pos(pkt);
            let color = match pkt.phase {
                PacketPhase::AlbToAz => COLOR_PACKET_GLOW,
                PacketPhase::AzToTarget => COLOR_AMBER,
                PacketPhase::Processing => COLOR_EMERALD,
            };
            self.push_octahedron(pos, 0.095, color);
        }
    }

    fn push_octahedron(&mut self, center: Vec3, radius: f32, base: [f32; 4]) {
        let top = center + Vec3::new(0.0, radius, 0.0);
        let bot = center + Vec3::new(0.0, -radius, 0.0);
        let ring = [
            center + Vec3::new(radius, 0.0, 0.0),
            center + Vec3::new(0.0, 0.0, radius),
            center + Vec3::new(-radius, 0.0, 0.0),
            center + Vec3::new(0.0, 0.0, -radius),
        ];
        let bright = shade_color(base, 1.15);
        let dark = shade_color(base, 0.68);
        for i in 0..4 {
            let next = (i + 1) % 4;
            let shade_top = if i % 2 == 0 { bright } else { base };
            let shade_bot = if i % 2 == 0 { base } else { dark };
            self.push_tri(top, ring[i], ring[next], shade_top);
            self.push_tri(bot, ring[next], ring[i], shade_bot);
        }
    }

    fn push_box(&mut self, base_center: Vec3, half: Vec3, base: [f32; 4]) {
        let y0 = base_center.y - 0.22;
        let y1 = y0 + half.y * 2.0;
        let x0 = base_center.x - half.x;
        let x1 = base_center.x + half.x;
        let z0 = base_center.z - half.z;
        let z1 = base_center.z + half.z;

        let v = [
            Vec3::new(x0, y0, z0),
            Vec3::new(x1, y0, z0),
            Vec3::new(x1, y0, z1),
            Vec3::new(x0, y0, z1),
            Vec3::new(x0, y1, z0),
            Vec3::new(x1, y1, z0),
            Vec3::new(x1, y1, z1),
            Vec3::new(x0, y1, z1),
        ];
        let top_c = shade_color(base, 1.15);
        let side_a = base;
        let side_b = shade_color(base, 0.72);

        self.push_quad(v[4], v[5], v[6], v[7], top_c);
        self.push_quad(v[3], v[2], v[6], v[7], side_a);
        self.push_quad(v[1], v[0], v[4], v[5], side_a);
        self.push_quad(v[2], v[1], v[5], v[6], side_b);
        self.push_quad(v[0], v[3], v[7], v[4], side_b);
    }

    fn push_quad(&mut self, a: Vec3, b: Vec3, c: Vec3, d: Vec3, color: [f32; 4]) {
        self.push_tri(a, b, c, color);
        self.push_tri(a, c, d, color);
    }
}

fn shade_color(c: [f32; 4], factor: f32) -> [f32; 4] {
    [
        (c[0] * factor).min(1.0),
        (c[1] * factor).min(1.0),
        (c[2] * factor).min(1.0),
        c[3],
    ]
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
    fn scene_geometry_builds_valid_vertex_buffers() {
        let mut sim = LoadBalancerSim::new(42);
        for _ in 0..50 {
            sim.step(0.02);
        }
        let mut geom = SceneGeometry::new();
        geom.build(&sim);

        assert!(!geom.triangles.is_empty());
        assert!(!geom.lines.is_empty());
        assert_eq!(geom.triangles.len() % (FLOATS_PER_VERTEX * 3), 0);
        assert_eq!(geom.lines.len() % (FLOATS_PER_VERTEX * 2), 0);
        assert!(geom.triangles.iter().all(|v| v.is_finite()));
        assert!(geom.lines.iter().all(|v| v.is_finite()));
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
        assert_eq!(to_u8(COLOR_GRID), [0x2e, 0x2b, 0x24]); // #2e2b24
    }
}
