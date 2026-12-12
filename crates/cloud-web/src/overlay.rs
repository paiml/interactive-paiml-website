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
    /// Title text; empty when the canvas is too narrow to carry it.
    pub title: &'static str,
    /// Canvas pixels per 1080p design pixel.
    pub scale: f32,
    pub title_x: f32,
    pub title_y: f32,
    pub title_px: f32,
    /// Says a lesson skin is illustrative; empty on the lab itself.
    pub note: &'static str,
    pub note_y: f32,
    pub note_px: f32,
    pub pills: Vec<DiegeticPill>,
}

/// Sizing of the overlay for one canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverlayStyle {
    /// Canvas pixels per 1080p design pixel.
    pub scale: f32,
    /// Narrow canvas: zone labels only, the page already prints title and metrics.
    pub compact: bool,
}

impl OverlayStyle {
    /// Below this CSS width the title and spotlight pill no longer fit side by side.
    const COMPACT_CSS_WIDTH: f32 = 600.0;
    /// Smallest scale that keeps the 22px pill font at or above 11 CSS pixels.
    const LEGIBLE_SCALE: f32 = 0.5;

    /// Fixed-size video stage, scaled by height alone.
    #[must_use]
    pub fn cinema(height: f32) -> Self {
        Self {
            scale: (height / 1080.0).clamp(0.45, 2.0),
            compact: false,
        }
    }

    /// Live page canvas of `width x height` bitmap pixels at device pixel ratio `dpr`.
    #[must_use]
    pub fn interactive(width: f32, height: f32, dpr: f32) -> Self {
        let dpr = if dpr.is_finite() {
            dpr.clamp(1.0, 4.0)
        } else {
            1.0
        };
        Self {
            scale: (height / 1080.0).clamp(Self::LEGIBLE_SCALE * dpr, 2.0),
            compact: width / dpr < Self::COMPACT_CSS_WIDTH,
        }
    }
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
    (width, height): (f32, f32),
    style: OverlayStyle,
) -> OverlayLayout {
    let bounds = SafeBounds::for_viewport(width, height, style);
    let mut pills = Vec::with_capacity(5);
    if let Some(hero) = build_hero_pill(sim, skin, mvp, bounds) {
        pills.push(hero);
    }
    let tier2_labels = skin.effective_tier2_labels(promo);
    push_tier2_pills(&mut pills, sim, skin, promo, &tier2_labels, mvp, bounds);
    if !style.compact {
        pills.push(build_spotlight_pill(
            sim,
            skin,
            promo,
            &tier2_labels,
            bounds,
        ));
    }
    resolve_overlaps(
        &mut pills,
        bounds.y_min,
        bounds.y_max,
        OVERLAP_GAP_PX * bounds.scale,
    );
    OverlayLayout {
        title: if style.compact { "" } else { skin.beat_title },
        scale: bounds.scale,
        title_x: bounds.x_min,
        title_y: 82.0 * bounds.scale,
        title_px: 42.0 * bounds.scale,
        note: skin.disclaimer(),
        note_y: if style.compact {
            height - 9.0 * bounds.scale
        } else {
            116.0 * bounds.scale
        },
        note_px: 22.0 * bounds.scale,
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
    fn for_viewport(width: f32, height: f32, style: OverlayStyle) -> Self {
        let scale = style.scale;
        let (margin_x, min_y) = if style.compact {
            (16.0, 16.0)
        } else {
            (SAFE_MARGIN_X, SAFE_MIN_Y)
        };
        Self {
            width,
            height,
            scale,
            x_min: margin_x * scale,
            x_max: width - margin_x * scale,
            y_min: min_y * scale,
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
            skin.format_spotlight(sim.measured_p99_ms(), promo),
            skin.accent_hex,
        )
    };
    let spot_font = 24.0 * b.scale;
    let (sw, sh) = estimate_pill_size(&spot_text, spot_font, b.scale);
    let sx = (b.x_max - sw).max(b.x_min);
    let top = 44.0 * b.scale;
    let sy = (56.0 * b.scale).clamp(top, (b.y_max - sh).max(top));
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
            let layout = build_overlay_layout(
                &sim,
                &skin,
                &promo,
                &vp,
                (1920.0, 1080.0),
                OverlayStyle::cinema(1080.0),
            );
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
        let full = OverlayStyle::cinema(1080.0);
        let alert = build_overlay_layout(&sim, &rust_skin, &promo, &vp, (1920.0, 1080.0), full);
        let spot = alert
            .pills
            .iter()
            .find(|p| p.role == PillRole::SpotlightMetric)
            .expect("spotlight pill");
        assert!(spot.text.contains("TRIPPED"));
        assert_eq!(spot.border_hex, "#ff5d3b");

        // Zero matrix -> projections return None, only spotlight pill emitted.
        let zero = Mat4 { m: [0.0; 16] };
        let empty = build_overlay_layout(&sim, &rust_skin, &promo, &zero, (1920.0, 1080.0), full);
        assert_eq!(empty.pills.len(), 1);
    }

    /// On a phone the labels stay readable (11 CSS px) and inside the canvas at every camera
    /// angle; the title and spotlight, which the page prints anyway, are dropped.
    #[test]
    fn phone_overlay_is_legible_inside_the_canvas_and_never_overlaps() {
        let sim = LoadBalancerSim::new(6010);
        let promo = ChampionPromotion::new();
        let skin = StageSkin::default();
        for (css_w, css_h) in [(328.0_f32, 220.0_f32), (358.0, 220.0), (398.0, 224.0)] {
            let (w, h, dpr) = (css_w * 2.0, css_h * 2.0, 2.0);
            let style = OverlayStyle::interactive(w, h, dpr);
            assert!(style.compact);
            let mut cam = OrbitCamera::new();
            for _ in 0..40 {
                cam.tick(0.2, false);
                cam.yaw += 0.15;
                let vp = cam.view_projection(w / h);
                let layout = build_overlay_layout(&sim, &skin, &promo, &vp, (w, h), style);
                assert!(layout.title.is_empty());
                assert_eq!(layout.pills.len(), 4);
                for (i, p) in layout.pills.iter().enumerate() {
                    assert!(p.font_px / dpr >= 11.0 - 1e-3, "{} CSS px", p.font_px / dpr);
                    assert!(p.box_x >= 0.0 && p.box_x + p.box_w <= w, "{}", p.text);
                    assert!(p.box_y >= 0.0 && p.box_y + p.box_h <= h, "{}", p.text);
                    for q in &layout.pills[i + 1..] {
                        assert!(!boxes_overlap(p, q, 0.0), "{} / {}", p.text, q.text);
                    }
                }
            }
        }
    }

    #[test]
    fn desktop_overlay_keeps_title_and_spotlight_apart() {
        let style = OverlayStyle::interactive(960.0, 540.0, 1.0);
        assert!(!style.compact);
        assert_eq!(style.scale, 0.5);
        assert_eq!(OverlayStyle::cinema(100.0).scale, 0.45);
        let sim = LoadBalancerSim::new(6010);
        let vp = OrbitCamera::new().view_projection(16.0 / 9.0);
        let layout = build_overlay_layout(
            &sim,
            &StageSkin::default(),
            &ChampionPromotion::new(),
            &vp,
            (960.0, 540.0),
            style,
        );
        assert_eq!(layout.title, "AWS ALB · Multi-AZ");
        let spot = layout.pills.last().expect("spotlight");
        assert_eq!(spot.role, PillRole::SpotlightMetric);
        assert!(spot.box_x > 480.0);
    }

    /// `?skin=` is public, so every lesson skin says on screen that it is illustrative, at
    /// desktop and phone sizes, clear of the labels.
    #[test]
    fn every_lesson_skin_is_marked_illustrative() {
        let sim = LoadBalancerSim::new(6010);
        let promo = ChampionPromotion::new();
        for (w, h, dpr) in [(1160.0, 652.0, 1.0), (700.0, 394.0, 2.0)] {
            let style = OverlayStyle::interactive(w, h, dpr);
            let vp = OrbitCamera::new().view_projection(w / h);
            for name in [
                "aws-alb",
                "jar",
                "gateway",
                "uc",
                "pmat",
                "bpe",
                "control-plane",
            ] {
                let skin = StageSkin::from_query(name);
                let layout = build_overlay_layout(&sim, &skin, &promo, &vp, (w, h), style);
                let marked = layout.note.starts_with("Illustrative");
                assert_eq!(marked, name != "aws-alb", "{name}");
                assert!(layout.note_px >= 11.0 * dpr && layout.note_y < h);
                let top = layout.note_y - layout.note_px;
                for p in &layout.pills {
                    let left_half = p.box_x < w * 0.5;
                    let clear = p.box_y >= layout.note_y || p.box_y + p.box_h <= top;
                    assert!(
                        clear || !left_half,
                        "{name} {w}: {} {} {} note {top}",
                        p.text,
                        p.box_y,
                        p.box_h
                    );
                }
            }
        }
    }

    #[test]
    fn tiny_canvases_and_odd_pixel_ratios_never_panic() {
        let sim = LoadBalancerSim::new(6010);
        let vp = OrbitCamera::new().view_projection(1.0);
        for dpr in [f32::NAN, 0.0, 0.5, 1.0, 4.0, 9.0] {
            for (w, h) in [(1.0, 1.0), (640.0, 40.0), (900.0, 60.0), (4000.0, 90.0)] {
                let style = OverlayStyle::interactive(w, h, dpr);
                for skin in [StageSkin::default(), StageSkin::from_query("uc")] {
                    let promo = ChampionPromotion::new();
                    let layout = build_overlay_layout(&sim, &skin, &promo, &vp, (w, h), style);
                    assert!(layout.scale.is_finite());
                }
            }
        }
    }

    #[test]
    fn spotlight_shows_a_dash_until_a_request_completes() {
        let mut sim = LoadBalancerSim::new(6010);
        let vp = OrbitCamera::cinema().view_projection(16.0 / 9.0);
        let spot = |sim: &LoadBalancerSim| {
            let layout = build_overlay_layout(
                sim,
                &StageSkin::default(),
                &ChampionPromotion::new(),
                &vp,
                (1920.0, 1080.0),
                OverlayStyle::cinema(1080.0),
            );
            layout.pills.last().expect("spotlight").text.clone()
        };
        assert_eq!(spot(&sim), "p99 —");
        while sim.total_completed == 0 {
            assert_eq!(spot(&sim), "p99 —");
            sim.step(0.02);
        }
        assert_eq!(spot(&sim), format!("p99 {:.0} ms", sim.p99_ms()));
        assert!(sim.p99_ms() > 0.0);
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

#[cfg(test)]
mod compact_and_depth_edges {
    use super::*;
    fn clip_w_mat(w: f32) -> Mat4 {
        Mat4 {
            m: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, w,
            ],
        }
    }

    fn depth_at(w: f32) -> f32 {
        project_world_to_screen(&clip_w_mat(w), Vec3::new(0.0, 0.0, 0.0), 1920.0, 1080.0)
            .expect("clip w above guard")
            .depth_t
    }

    #[test]
    fn compact_flips_between_599_and_601_css_px_at_dpr_1() {
        assert!(OverlayStyle::interactive(599.0, 540.0, 1.0).compact);
        assert!(!OverlayStyle::interactive(600.0, 540.0, 1.0).compact);
        assert!(!OverlayStyle::interactive(601.0, 540.0, 1.0).compact);
    }

    #[test]
    fn compact_dpr_clamps_to_one_and_four() {
        assert!(OverlayStyle::interactive(595.0, 540.0, 0.5).compact);
        assert!(!OverlayStyle::interactive(605.0, 540.0, 0.5).compact);
        assert!(!OverlayStyle::interactive(2402.0, 540.0, 5.0).compact);
        assert!(OverlayStyle::interactive(2398.0, 540.0, 5.0).compact);
    }

    #[test]
    fn depth_t_is_clamped_below_8_5_and_ramps_to_one_at_16_5() {
        assert!(depth_at(8.0).abs() < 1e-6);
        assert!(depth_at(8.5).abs() < 1e-6);
        assert!((depth_at(12.5) - 0.5).abs() < 1e-6);
        assert!((depth_at(16.5) - 1.0).abs() < 1e-6);
        assert!((depth_at(17.0) - 1.0).abs() < 1e-6);
    }

    #[test]
    fn clip_w_guard_rejects_0_001_and_accepts_0_00102_and_0_002() {
        let origin = Vec3::new(0.0, 0.0, 0.0);
        assert!(project_world_to_screen(&clip_w_mat(0.001), origin, 1920.0, 1080.0).is_none());
        assert!(project_world_to_screen(&clip_w_mat(0.00102), origin, 1920.0, 1080.0).is_some());
        assert!(project_world_to_screen(&clip_w_mat(0.002), origin, 1920.0, 1080.0).is_some());
    }
}
