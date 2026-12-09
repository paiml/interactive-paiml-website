//! Pure-Rust 3D-to-2D screen-space anchor projection and diegetic label layout.
//!
//! Enforces the Pixar Technical Director's 5-Anchor Budget, minimum `22px`
//! readability floor, depth-based opacity attenuation, strict Coursera caption
//! safe-zone clamping (`y <= 845px`), and deterministic 2-pass AABB overlap
//! resolution.

use crate::math3d::{Mat4, Vec3};
use crate::sim::{AzHealth, LoadBalancerSim, AZ_COUNT};
use crate::skin::{ChampionPromotion, StageSkin, StageSkinId};

/// Horizontal action-safe inset at 1080p (`5%` of `1920`).
pub const SAFE_MARGIN_X: f32 = 96.0;
/// Top action-safe inset at 1080p (below top HUD title + spotlight row).
pub const SAFE_MIN_Y: f32 = 126.0;
/// Hard lower bound for all pills and leaders (`210px` clear for Coursera captions).
pub const SAFE_MAX_Y: f32 = 845.0;
/// Minimum vertical clearance enforced between overlapping pills.
pub const OVERLAP_GAP_PX: f32 = 12.0;

/// Projected 2D screen anchor derived from a 3D world point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ProjectedAnchor {
    pub sx: f32,
    pub sy: f32,
    /// `0.0` = near foreground, `1.0` = far background.
    pub depth_t: f32,
}

/// Visual role of a projected diegetic callout pill.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PillRole {
    HeroCore,
    Tier2Zone,
    SpotlightMetric,
}

/// Positioned diegetic callout pill ready for 2D canvas rendering.
#[derive(Debug, Clone)]
pub struct DiegeticPill {
    pub role: PillRole,
    pub text: String,
    pub anchor_x: f32,
    pub anchor_y: f32,
    pub box_x: f32,
    pub box_y: f32,
    pub box_w: f32,
    pub box_h: f32,
    pub font_px: f32,
    pub opacity: f32,
    pub depth_t: f32,
    pub border_hex: &'static str,
    pub draw_leader: bool,
}

/// Complete per-frame 2D diegetic overlay specification.
#[derive(Debug, Clone)]
pub struct OverlayLayout {
    pub title: &'static str,
    pub title_x: f32,
    pub title_y: f32,
    pub title_px: f32,
    pub pills: Vec<DiegeticPill>,
}

/// Projects a 3D world coordinate through `mvp` onto a `width x height` canvas.
#[must_use]
pub fn project_world_to_screen(
    mvp: &Mat4,
    world: Vec3,
    width: f32,
    height: f32,
) -> Option<ProjectedAnchor> {
    let clip = mvp.mul_vec4([world.x, world.y, world.z, 1.0]);
    if !clip[3].is_finite() || clip[3] <= 0.001 {
        return None;
    }
    let inv_w = 1.0 / clip[3];
    let ndc_x = clip[0] * inv_w;
    let ndc_y = clip[1] * inv_w;
    if !ndc_x.is_finite() || !ndc_y.is_finite() {
        return None;
    }
    let sx = (ndc_x * 0.5 + 0.5) * width;
    let sy = (0.5 - ndc_y * 0.5) * height;
    let depth_t = ((clip[3] - 8.5) / 8.0).clamp(0.0, 1.0);
    Some(ProjectedAnchor { sx, sy, depth_t })
}

/// Computes the 5-Anchor diegetic overlay layout for the current frame.
#[must_use]
pub fn build_overlay_layout(
    sim: &LoadBalancerSim,
    skin: &StageSkin,
    promo: &ChampionPromotion,
    mvp: &Mat4,
    width: f32,
    height: f32,
) -> OverlayLayout {
    let bounds = SafeBounds::for_viewport(width, height);
    let mut pills = Vec::with_capacity(5);
    if let Some(hero) = build_hero_pill(sim, skin, mvp, bounds) {
        pills.push(hero);
    }
    let tier2_labels = skin.effective_tier2_labels(promo);
    push_tier2_pills(&mut pills, sim, skin, promo, &tier2_labels, mvp, bounds);
    pills.push(build_spotlight_pill(
        sim,
        skin,
        promo,
        &tier2_labels,
        bounds,
    ));
    resolve_overlaps(
        &mut pills,
        bounds.y_min,
        bounds.y_max,
        OVERLAP_GAP_PX * bounds.scale,
    );
    OverlayLayout {
        title: skin.beat_title,
        title_x: bounds.x_min,
        title_y: 82.0 * bounds.scale,
        title_px: 42.0 * bounds.scale,
        pills,
    }
}

#[derive(Debug, Clone, Copy)]
struct SafeBounds {
    width: f32,
    height: f32,
    scale: f32,
    x_min: f32,
    x_max: f32,
    y_min: f32,
    y_max: f32,
}

impl SafeBounds {
    fn for_viewport(width: f32, height: f32) -> Self {
        let scale = (height / 1080.0).clamp(0.45, 2.0);
        Self {
            width,
            height,
            scale,
            x_min: SAFE_MARGIN_X * scale,
            x_max: width - SAFE_MARGIN_X * scale,
            y_min: SAFE_MIN_Y * scale,
            y_max: (SAFE_MAX_Y * scale).min(height - 32.0 * scale),
        }
    }
}

fn build_hero_pill(
    sim: &LoadBalancerSim,
    skin: &StageSkin,
    mvp: &Mat4,
    b: SafeBounds,
) -> Option<DiegeticPill> {
    let hero_world = sim.alb_position + Vec3::new(0.0, 0.45, 0.0);
    let proj = project_world_to_screen(mvp, hero_world, b.width, b.height)?;
    let font_px = 26.0 * b.scale;
    let text = skin.core_label.to_string();
    let (bw, bh) = estimate_pill_size(&text, font_px, b.scale);
    let bx = (proj.sx + 132.0 * b.scale).clamp(b.x_min, (b.x_max - bw).max(b.x_min));
    let by = (proj.sy - bh * 0.15 + 16.0 * b.scale).clamp(b.y_min, (b.y_max - bh).max(b.y_min));
    Some(DiegeticPill {
        role: PillRole::HeroCore,
        text,
        anchor_x: proj.sx,
        anchor_y: proj.sy,
        box_x: bx,
        box_y: by,
        box_w: bw,
        box_h: bh,
        font_px,
        opacity: 1.0,
        depth_t: 0.0,
        border_hex: skin.accent_hex,
        draw_leader: true,
    })
}

fn tier2_border_hex(
    health: AzHealth,
    skin: &StageSkin,
    promo: &ChampionPromotion,
    idx: usize,
) -> &'static str {
    if health == AzHealth::Tripped {
        "#ff5d3b"
    } else if skin.id == StageSkinId::UcModelRegistry && idx == promo.target_az {
        skin.accent_hex
    } else {
        skin.secondary_hex
    }
}

fn push_tier2_pills(
    pills: &mut Vec<DiegeticPill>,
    sim: &LoadBalancerSim,
    skin: &StageSkin,
    promo: &ChampionPromotion,
    labels: &[&'static str; 3],
    mvp: &Mat4,
    b: SafeBounds,
) {
    for (idx, label) in labels.iter().enumerate().take(AZ_COUNT) {
        let az = sim.azs[idx];
        let outward = Vec3::new(az.position.x, 0.0, az.position.z).normalize();
        let anchor = az.position + outward.scale(0.55) + Vec3::new(0.0, 0.28, 0.0);
        let Some(proj) = project_world_to_screen(mvp, anchor, b.width, b.height) else {
            continue;
        };
        let font_px = (24.0 - 2.0 * proj.depth_t) * b.scale;
        let text = (*label).to_string();
        let (bw, bh) = estimate_pill_size(&text, font_px, b.scale);
        let (raw_x, raw_y) = tier2_box_origin(proj, bw, bh, b);
        pills.push(DiegeticPill {
            role: PillRole::Tier2Zone,
            text,
            anchor_x: proj.sx,
            anchor_y: proj.sy,
            box_x: raw_x.clamp(b.x_min, (b.x_max - bw).max(b.x_min)),
            box_y: raw_y.clamp(b.y_min, (b.y_max - bh).max(b.y_min)),
            box_w: bw,
            box_h: bh,
            font_px,
            opacity: 1.0 - 0.22 * proj.depth_t,
            depth_t: proj.depth_t,
            border_hex: tier2_border_hex(az.health, skin, promo, idx),
            draw_leader: true,
        });
    }
}

fn tier2_box_origin(proj: ProjectedAnchor, bw: f32, bh: f32, b: SafeBounds) -> (f32, f32) {
    if proj.depth_t > 0.62 {
        (proj.sx + 92.0 * b.scale, proj.sy - bh - 16.0 * b.scale)
    } else if proj.sx >= b.width * 0.5 {
        (proj.sx + 26.0 * b.scale, proj.sy - bh * 0.5)
    } else {
        (proj.sx - bw - 26.0 * b.scale, proj.sy - bh * 0.5)
    }
}

fn build_spotlight_pill(
    sim: &LoadBalancerSim,
    skin: &StageSkin,
    promo: &ChampionPromotion,
    labels: &[&'static str; 3],
    b: SafeBounds,
) -> DiegeticPill {
    let tripped = sim
        .azs
        .iter()
        .enumerate()
        .find(|(_, az)| az.health == AzHealth::Tripped);
    let (spot_text, spot_border) = if let Some((idx, _)) = tripped {
        (format!("{} TRIPPED · Rerouting", labels[idx]), "#ff5d3b")
    } else {
        (
            skin.format_spotlight(sim.p99_ms(), sim.throughput_lambda(), promo),
            skin.accent_hex,
        )
    };
    let spot_font = 24.0 * b.scale;
    let (sw, sh) = estimate_pill_size(&spot_text, spot_font, b.scale);
    let sx = (b.x_max - sw).max(b.x_min);
    let sy = (56.0 * b.scale).clamp(44.0 * b.scale, b.y_max - sh);
    DiegeticPill {
        role: PillRole::SpotlightMetric,
        text: spot_text,
        anchor_x: sx,
        anchor_y: sy + sh * 0.5,
        box_x: sx,
        box_y: sy,
        box_w: sw,
        box_h: sh,
        font_px: spot_font,
        opacity: 1.0,
        depth_t: 0.0,
        border_hex: spot_border,
        draw_leader: false,
    }
}

fn estimate_pill_size(text: &str, font_px: f32, scale: f32) -> (f32, f32) {
    let char_w = font_px * 0.62;
    let pad_x = 24.0 * scale;
    let w = (text.chars().count() as f32) * char_w + pad_x * 2.0;
    let h = font_px * 1.72;
    (w, h)
}

fn boxes_overlap(a: &DiegeticPill, b: &DiegeticPill, gap: f32) -> bool {
    let x_over = a.box_x < b.box_x + b.box_w + gap && b.box_x < a.box_x + a.box_w + gap;
    let y_over = a.box_y < b.box_y + b.box_h + gap && b.box_y < a.box_y + a.box_h + gap;
    x_over && y_over
}

fn resolve_overlaps(pills: &mut [DiegeticPill], min_y: f32, max_y: f32, gap: f32) {
    for _pass in 0..2 {
        for i in 0..pills.len() {
            for j in (i + 1)..pills.len() {
                if !boxes_overlap(&pills[i], &pills[j], gap) {
                    continue;
                }
                let move_j = pills[j].depth_t >= pills[i].depth_t;
                let (stay, mover) = if move_j { (i, j) } else { (j, i) };
                let stay_mid = pills[stay].box_y + pills[stay].box_h * 0.5;
                let mov_mid = pills[mover].box_y + pills[mover].box_h * 0.5;
                let target_y = if mov_mid >= stay_mid {
                    pills[stay].box_y + pills[stay].box_h + gap
                } else {
                    pills[stay].box_y - pills[mover].box_h - gap
                };
                let max_top = (max_y - pills[mover].box_h).max(min_y);
                pills[mover].box_y = target_y.clamp(min_y, max_top);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math3d::OrbitCamera;

    #[test]
    fn projection_rejects_behind_camera_and_non_finite() {
        let cam = OrbitCamera::cinema();
        let vp = cam.view_projection(16.0 / 9.0);
        assert!(project_world_to_screen(&vp, Vec3::new(0.0, 0.0, 0.0), 1920.0, 1080.0).is_some());
        let behind = cam.eye() + (cam.eye() - cam.target).scale(2.0);
        assert!(project_world_to_screen(&vp, behind, 1920.0, 1080.0).is_none());
        let nan_mat = Mat4 { m: [f32::NAN; 16] };
        assert!(
            project_world_to_screen(&nan_mat, Vec3::new(0.0, 0.0, 0.0), 1920.0, 1080.0).is_none()
        );
        let inf_xy = Mat4 {
            m: [
                f32::INFINITY,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
                0.0,
                0.0,
                0.0,
                0.0,
                1.0,
            ],
        };
        assert!(
            project_world_to_screen(&inf_xy, Vec3::new(1.0, 0.0, 0.0), 1920.0, 1080.0).is_none()
        );
    }

    #[test]
    fn overlay_layout_respects_safe_zone_and_five_anchor_budget() {
        let mut sim = LoadBalancerSim::new(42);
        for _ in 0..40 {
            sim.step(0.02);
        }
        let cam = OrbitCamera::cinema();
        let vp = cam.view_projection(16.0 / 9.0);
        let promo = ChampionPromotion::new();

        for id in [
            StageSkinId::AwsAlbJar,
            StageSkinId::AwsAlbPython,
            StageSkinId::AwsAlbRust,
            StageSkinId::DatabricksAiGateway,
            StageSkinId::UcModelRegistry,
        ] {
            let skin = StageSkin::for_id(id);
            let layout = build_overlay_layout(&sim, &skin, &promo, &vp, 1920.0, 1080.0);
            assert_eq!(layout.pills.len(), 5);
            for p in &layout.pills {
                assert!(p.box_x >= SAFE_MARGIN_X - 0.1);
                assert!(p.box_x + p.box_w <= 1920.0 - SAFE_MARGIN_X + 0.1);
                assert!(p.box_y + p.box_h <= SAFE_MAX_Y + 0.1);
                assert!(p.font_px >= 22.0);
            }
        }

        // Verify tripped AZ switches spotlight pill to crimson alert text.
        sim.toggle_az_failover(2);
        let rust_skin = StageSkin::for_id(StageSkinId::AwsAlbRust);
        let alert = build_overlay_layout(&sim, &rust_skin, &promo, &vp, 1920.0, 1080.0);
        let spot = alert
            .pills
            .iter()
            .find(|p| p.role == PillRole::SpotlightMetric)
            .expect("spotlight pill");
        assert!(spot.text.contains("TRIPPED"));
        assert_eq!(spot.border_hex, "#ff5d3b");

        // Zero matrix -> projections return None, only spotlight pill emitted.
        let zero = Mat4 { m: [0.0; 16] };
        let empty = build_overlay_layout(&sim, &rust_skin, &promo, &zero, 1920.0, 1080.0);
        assert_eq!(empty.pills.len(), 1);
    }

    #[test]
    fn overlap_resolver_separates_colliding_pills() {
        let mut pills = vec![
            DiegeticPill {
                role: PillRole::Tier2Zone,
                text: "front".into(),
                anchor_x: 500.0,
                anchor_y: 400.0,
                box_x: 500.0,
                box_y: 400.0,
                box_w: 180.0,
                box_h: 40.0,
                font_px: 24.0,
                opacity: 1.0,
                depth_t: 0.2,
                border_hex: "#ffb000",
                draw_leader: true,
            },
            DiegeticPill {
                role: PillRole::Tier2Zone,
                text: "rear-below".into(),
                anchor_x: 520.0,
                anchor_y: 410.0,
                box_x: 520.0,
                box_y: 410.0,
                box_w: 180.0,
                box_h: 40.0,
                font_px: 22.0,
                opacity: 0.8,
                depth_t: 0.8,
                border_hex: "#6bd968",
                draw_leader: true,
            },
            DiegeticPill {
                role: PillRole::Tier2Zone,
                text: "rear-above".into(),
                anchor_x: 510.0,
                anchor_y: 392.0,
                box_x: 510.0,
                box_y: 392.0,
                box_w: 180.0,
                box_h: 40.0,
                font_px: 24.0,
                opacity: 1.0,
                depth_t: 0.9,
                border_hex: "#7cc4ff",
                draw_leader: true,
            },
        ];
        resolve_overlaps(&mut pills, SAFE_MIN_Y, SAFE_MAX_Y, OVERLAP_GAP_PX);
        assert!(!boxes_overlap(&pills[0], &pills[1], 1.0));
        assert!(pills
            .iter()
            .all(|p| p.box_y >= SAFE_MIN_Y && p.box_y + p.box_h <= SAFE_MAX_Y));
    }
}
