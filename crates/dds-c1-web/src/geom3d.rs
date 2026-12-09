//! Procedural 3D architectural geometry builders for lit WebGL2 scenes.
//!
//! Covers beveled prisms, smooth spheres, cylindrical pillars, radial columns,
//! terrain quads, Bezier conduits, and Sovereign studio floor grids.

use std::f32::consts::{PI, TAU};

use crate::math3d::{lerp_rgb, SceneBatch, Vec3, AMBER, BORDER, ELEV, TEXT_PRIMARY};

/// Push a studio reference floor grid centered symmetrically at `(0, y, 0)` with amber origin axes.
pub fn push_studio_grid(batch: &mut SceneBatch, y: f32, half_x: f32, half_z: f32, step: f32) {
    let nx = (half_x / step + 0.001).floor() as i32;
    for i in -nx..=nx {
        let x = (i as f32) * step;
        let col = if i == 0 {
            [AMBER[0], AMBER[1], AMBER[2], 0.34]
        } else {
            [BORDER[0], BORDER[1], BORDER[2], 0.55]
        };
        batch.push_line(Vec3::new(x, y, -half_z), Vec3::new(x, y, half_z), col);
    }
    let nz = (half_z / step + 0.001).floor() as i32;
    for i in -nz..=nz {
        let z = (i as f32) * step;
        let col = if i == 0 {
            [AMBER[0], AMBER[1], AMBER[2], 0.34]
        } else {
            [BORDER[0], BORDER[1], BORDER[2], 0.55]
        };
        batch.push_line(Vec3::new(-half_x, y, z), Vec3::new(half_x, y, z), col);
    }
    // Subtle obsidian floor slab underneath the grid for studio depth grounding.
    let n = Vec3::new(0.0, 1.0, 0.0);
    let fl = [ELEV[0], ELEV[1], ELEV[2], 0.42];
    let p00 = Vec3::new(-half_x, y - 0.015, -half_z);
    let p10 = Vec3::new(half_x, y - 0.015, -half_z);
    let p11 = Vec3::new(half_x, y - 0.015, half_z);
    let p01 = Vec3::new(-half_x, y - 0.015, half_z);
    batch.push_glass_tri(p00, p10, p11, n, fl);
    batch.push_glass_tri(p00, p11, p01, n, fl);
}

/// Push a 6-face outward-normal lit 3D box (either solid or translucent glass) plus optional edge rim.
pub fn push_box_lit(
    batch: &mut SceneBatch,
    center: Vec3,
    half: Vec3,
    rgb: [f32; 3],
    alpha: f32,
    edge_alpha: f32,
) {
    let x0 = center.x - half.x;
    let x1 = center.x + half.x;
    let y0 = center.y - half.y;
    let y1 = center.y + half.y;
    let z0 = center.z - half.z;
    let z1 = center.z + half.z;

    let c000 = Vec3::new(x0, y0, z0);
    let c100 = Vec3::new(x1, y0, z0);
    let c110 = Vec3::new(x1, y1, z0);
    let c010 = Vec3::new(x0, y1, z0);
    let c001 = Vec3::new(x0, y0, z1);
    let c101 = Vec3::new(x1, y0, z1);
    let c111 = Vec3::new(x1, y1, z1);
    let c011 = Vec3::new(x0, y1, z1);

    let top_rgb = lerp_rgb(rgb, TEXT_PRIMARY, 0.22);
    let side_rgba = [rgb[0], rgb[1], rgb[2], alpha];
    let top_rgba = [top_rgb[0], top_rgb[1], top_rgb[2], alpha];
    let faces = [
        (c001, c101, c111, c011, Vec3::new(0.0, 0.0, 1.0), side_rgba),
        (c100, c000, c010, c110, Vec3::new(0.0, 0.0, -1.0), side_rgba),
        (c101, c100, c110, c111, Vec3::new(1.0, 0.0, 0.0), side_rgba),
        (c000, c001, c011, c010, Vec3::new(-1.0, 0.0, 0.0), side_rgba),
        (c011, c111, c110, c010, Vec3::new(0.0, 1.0, 0.0), top_rgba),
        (c000, c100, c101, c001, Vec3::new(0.0, -1.0, 0.0), side_rgba),
    ];

    for (a, b, c, d, norm, col) in faces {
        if alpha >= 0.98 {
            batch.push_solid_tri(a, b, c, norm, col);
            batch.push_solid_tri(a, c, d, norm, col);
        } else {
            batch.push_glass_tri(a, b, c, norm, col);
            batch.push_glass_tri(a, c, d, norm, col);
        }
    }

    if edge_alpha > 0.01 {
        let rim = lerp_rgb(rgb, TEXT_PRIMARY, 0.45);
        let ec = [rim[0], rim[1], rim[2], edge_alpha];
        let edges = [
            (c011, c111),
            (c111, c110),
            (c110, c010),
            (c010, c011),
            (c001, c011),
            (c101, c111),
            (c100, c110),
            (c000, c010),
        ];
        for (p, q) in edges {
            batch.push_line(p, q, ec);
        }
    }
}

/// Push an architectural vertical data bar from `y0` to `y1` centered at `(x, z)`.
#[allow(clippy::too_many_arguments)]
pub fn push_bar_lit(
    batch: &mut SceneBatch,
    x: f32,
    z: f32,
    width: f32,
    depth: f32,
    y0: f32,
    y1: f32,
    rgb: [f32; 3],
) {
    let h = (y1 - y0).max(0.02);
    let cy = y0 + h * 0.5;
    push_box_lit(
        batch,
        Vec3::new(x, cy, z),
        Vec3::new(width * 0.5, h * 0.5, depth * 0.5),
        rgb,
        1.0,
        0.55,
    );
}

/// Push a smooth UV-sphere with exact outward surface normals for studio lighting.
pub fn push_sphere_lit(
    batch: &mut SceneBatch,
    center: Vec3,
    radius: f32,
    stacks: usize,
    slices: usize,
    rgb: [f32; 3],
    alpha: f32,
) {
    let rgba = [rgb[0], rgb[1], rgb[2], alpha];
    for st in 0..stacks {
        let phi0 = PI * (st as f32) / (stacks as f32) - PI * 0.5;
        let phi1 = PI * ((st + 1) as f32) / (stacks as f32) - PI * 0.5;
        for sl in 0..slices {
            let th0 = TAU * (sl as f32) / (slices as f32);
            let th1 = TAU * ((sl + 1) as f32) / (slices as f32);

            let n00 = sphere_dir(phi0, th0);
            let n10 = sphere_dir(phi0, th1);
            let n11 = sphere_dir(phi1, th1);
            let n01 = sphere_dir(phi1, th0);

            let p00 = center.add(n00.scale(radius));
            let p10 = center.add(n10.scale(radius));
            let p11 = center.add(n11.scale(radius));
            let p01 = center.add(n01.scale(radius));

            if alpha >= 0.98 {
                batch.push_solid_tri_smooth(p00, n00, p10, n10, p11, n11, rgba);
                batch.push_solid_tri_smooth(p00, n00, p11, n11, p01, n01, rgba);
            } else {
                let n = n00.add(n11).normalize_or(n00);
                batch.push_glass_tri(p00, p10, p11, n, rgba);
                batch.push_glass_tri(p00, p11, p01, n, rgba);
            }
        }
    }
}

/// Unit sphere direction from latitude `phi` and longitude `theta` (radians).
#[must_use]
pub fn sphere_dir(phi: f32, theta: f32) -> Vec3 {
    let cp = phi.cos();
    Vec3::new(cp * theta.sin(), phi.sin(), cp * theta.cos())
}

/// Push a lit 3D radial prism growing from `base` along unit `axis` (used for globe league towers).
pub fn push_radial_pillar(
    batch: &mut SceneBatch,
    base: Vec3,
    axis: Vec3,
    radius: f32,
    height: f32,
    sides: usize,
    rgb: [f32; 3],
) {
    let up = axis.normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let ref_v = if up.y.abs() < 0.9 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let t1 = up.cross(ref_v).normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let t2 = up.cross(t1).normalize_or(Vec3::new(0.0, 0.0, 1.0));
    let tip = base.add(up.scale(height.max(0.03)));
    let side_col = [rgb[0], rgb[1], rgb[2], 1.0];
    let cap_rgb = lerp_rgb(rgb, TEXT_PRIMARY, 0.35);
    let cap_col = [cap_rgb[0], cap_rgb[1], cap_rgb[2], 1.0];
    let rim_col = [cap_rgb[0], cap_rgb[1], cap_rgb[2], 0.85];

    for i in 0..sides {
        let a0 = TAU * (i as f32) / (sides as f32);
        let a1 = TAU * ((i + 1) as f32) / (sides as f32);
        let d0 = t1.scale(a0.cos()).add(t2.scale(a0.sin()));
        let d1 = t1.scale(a1.cos()).add(t2.scale(a1.sin()));
        let b0 = base.add(d0.scale(radius));
        let b1 = base.add(d1.scale(radius));
        let u0 = tip.add(d0.scale(radius * 0.82));
        let u1 = tip.add(d1.scale(radius * 0.82));
        batch.push_solid_tri_smooth(b0, d0, b1, d1, u1, d1, side_col);
        batch.push_solid_tri_smooth(b0, d0, u1, d1, u0, d0, side_col);
        batch.push_solid_tri(tip, u0, u1, up, cap_col);
        batch.push_line(u0, u1, rim_col);
    }
}

/// Push a flat circle ring in the plane orthogonal to `axis`.
pub fn push_ring(
    batch: &mut SceneBatch,
    center: Vec3,
    axis: Vec3,
    radius: f32,
    segs: usize,
    rgba: [f32; 4],
) {
    let up = axis.normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let ref_v = if up.y.abs() < 0.9 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(1.0, 0.0, 0.0)
    };
    let t1 = up.cross(ref_v).normalize_or(Vec3::new(1.0, 0.0, 0.0));
    let t2 = up.cross(t1).normalize_or(Vec3::new(0.0, 0.0, 1.0));
    for i in 0..segs {
        let a0 = TAU * (i as f32) / (segs as f32);
        let a1 = TAU * ((i + 1) as f32) / (segs as f32);
        let p0 = center.add(t1.scale(a0.cos() * radius).add(t2.scale(a0.sin() * radius)));
        let p1 = center.add(t1.scale(a1.cos() * radius).add(t2.scale(a1.sin() * radius)));
        batch.push_line(p0, p1, rgba);
    }
}

/// Push a smooth quadratic Bezier arc between `a` and `b` lifted by `control_offset`.
pub fn push_bezier_arc(
    batch: &mut SceneBatch,
    a: Vec3,
    b: Vec3,
    control: Vec3,
    segs: usize,
    rgba: [f32; 4],
) {
    let mut prev = a;
    for i in 1..=segs {
        let t = (i as f32) / (segs as f32);
        let omt = 1.0 - t;
        let p = a
            .scale(omt * omt)
            .add(control.scale(2.0 * omt * t))
            .add(b.scale(t * t));
        batch.push_line(prev, p, rgba);
        prev = p;
    }
}

/// Push a lit terrain quad `(p00, p10, p11, p01)` with computed geometric normal + optional contour edge.
pub fn push_terrain_quad(
    batch: &mut SceneBatch,
    p00: Vec3,
    p10: Vec3,
    p11: Vec3,
    p01: Vec3,
    rgb: [f32; 3],
    wire_alpha: f32,
) {
    let n1 = p10
        .sub(p00)
        .cross(p11.sub(p00))
        .normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let n2 = p11
        .sub(p00)
        .cross(p01.sub(p00))
        .normalize_or(Vec3::new(0.0, 1.0, 0.0));
    let col = [rgb[0], rgb[1], rgb[2], 1.0];
    batch.push_solid_tri(p00, p10, p11, n1, col);
    batch.push_solid_tri(p00, p11, p01, n2, col);
    if wire_alpha > 0.01 {
        let w = lerp_rgb(rgb, TEXT_PRIMARY, 0.35);
        let wc = [w[0], w[1], w[2], wire_alpha];
        let lift = Vec3::new(0.0, 0.012, 0.0);
        batch.push_line(p00.add(lift), p10.add(lift), wc);
        batch.push_line(p00.add(lift), p01.add(lift), wc);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math3d::{BLUE, EMERALD};

    #[test]
    fn geometry_builders_emit_valid_lit_primitives() {
        let mut b = SceneBatch::new();
        push_studio_grid(&mut b, -1.0, 2.0, 2.0, 1.0);
        push_box_lit(
            &mut b,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.5, 0.5, 0.5),
            AMBER,
            1.0,
            0.5,
        );
        push_box_lit(
            &mut b,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.5, 0.5, 0.5),
            BLUE,
            0.35,
            0.0,
        );
        push_bar_lit(&mut b, 0.0, 0.0, 0.3, 0.3, 0.0, 1.5, EMERALD);
        push_sphere_lit(&mut b, Vec3::new(0.0, 0.0, 0.0), 1.0, 4, 6, BLUE, 1.0);
        push_sphere_lit(&mut b, Vec3::new(0.0, 0.0, 0.0), 1.1, 4, 6, BLUE, 0.2);
        push_radial_pillar(
            &mut b,
            Vec3::new(0.0, 1.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            0.1,
            0.8,
            6,
            AMBER,
        );
        push_radial_pillar(
            &mut b,
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            0.1,
            0.8,
            6,
            AMBER,
        );
        push_ring(
            &mut b,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            1.0,
            8,
            [1.0; 4],
        );
        push_ring(
            &mut b,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            1.0,
            8,
            [1.0; 4],
        );
        push_bezier_arc(
            &mut b,
            Vec3::new(-1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
            6,
            [1.0; 4],
        );
        push_terrain_quad(
            &mut b,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.5, 0.0),
            Vec3::new(1.0, 0.8, 1.0),
            Vec3::new(0.0, 0.2, 1.0),
            EMERALD,
            0.3,
        );
        push_terrain_quad(
            &mut b,
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 0.0),
            Vec3::new(1.0, 0.0, 1.0),
            Vec3::new(0.0, 0.0, 1.0),
            AMBER,
            0.0,
        );
        assert!(b.solid_tris.len() > 200);
        assert!(b.glass_tris.len() > 50);
        assert!(b.lines.len() > 50);
    }

    #[test]
    fn studio_grid_is_symmetric_and_marks_exact_origin_axes() {
        use crate::math3d::VERTEX_FLOATS;
        let mut b = SceneBatch::new();
        push_studio_grid(&mut b, -1.65, 4.4, 4.4, 0.8);
        let verts = b.lines.as_chunks::<VERTEX_FLOATS>().0;
        assert!(verts
            .iter()
            .any(|v| v[0].abs() < 1e-6 && (v[6] - AMBER[0]).abs() < 1e-4));
        assert!(verts
            .iter()
            .any(|v| v[2].abs() < 1e-6 && (v[6] - AMBER[0]).abs() < 1e-4));
        let (min_x, max_x) = verts
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v[0]), hi.max(v[0]))
            });
        let (min_z, max_z) = verts
            .iter()
            .fold((f32::INFINITY, f32::NEG_INFINITY), |(lo, hi), v| {
                (lo.min(v[2]), hi.max(v[2]))
            });
        assert!((min_x + max_x).abs() < 1e-5);
        assert!((min_z + max_z).abs() < 1e-5);
    }
}
