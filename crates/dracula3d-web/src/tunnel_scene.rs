//! Scene builder for Plumbline Survey: conduit ribs, bulkhead walls, probe, plumb mark and HUD.

use crate::math3d::{CameraFps, Palette, Vec3};
use crate::scene::{painter_sort, safe_aspect, LineStyle, SceneBatch};
use crate::tunnel::{Bulkhead, Phase, TunnelGame, BULKHEADS, HALF_H, HALF_W, HULL};

const CAMERA_LAG: f32 = 3.2;
const RIB_SPACING: f32 = 3.5;
const RIBS: usize = 14;
const VISIBLE_BULKHEADS: usize = 3;
const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];

type Rgb = [f32; 3];

/// Camera, palette and output for one frame.
struct Pen<'a> {
    cam: CameraFps,
    pal: &'a Palette,
    batch: &'a mut SceneBatch,
}

/// Axis-aligned rectangle facing the camera at depth `z`.
#[derive(Clone, Copy)]
struct Frame {
    cx: f32,
    cy: f32,
    hx: f32,
    hy: f32,
    z: f32,
}

impl Frame {
    fn corners(&self) -> [Vec3; 4] {
        CORNERS.map(|(sx, sy)| Vec3::new(self.cx + sx * self.hx, self.cy + sy * self.hy, self.z))
    }
}

impl Pen<'_> {
    fn outline(&mut self, frame: Frame, style: LineStyle) {
        let c = frame.corners();
        for k in 0..4 {
            self.batch
                .emit_3d_line(&self.cam, c[k], c[(k + 1) % 4], style);
        }
    }

    fn panel(&mut self, (x0, x1): (f32, f32), (y0, y1): (f32, f32), z: f32, rgb: Rgb) {
        let quad = Frame {
            cx: f32::midpoint(x0, x1),
            cy: f32::midpoint(y0, y1),
            hx: (x1 - x0) * 0.5,
            hy: (y1 - y0) * 0.5,
            z,
        }
        .corners();
        self.batch.emit_opaque_quad(&self.cam, quad, rgb);
    }

    fn conduit(&mut self, dist: f32) {
        let first = (dist / RIB_SPACING).floor() * RIB_SPACING;
        let far = -(first + RIBS as f32 * RIB_SPACING);
        let rib = LineStyle::bg(self.pal.grid, 0.75);
        for k in 0..RIBS {
            let frame = Frame {
                cx: 0.0,
                cy: 0.0,
                hx: HALF_W,
                hy: HALF_H,
                z: -(first + k as f32 * RIB_SPACING),
            };
            self.outline(frame, rib);
        }
        let rail = LineStyle::bg(self.pal.blue, 0.45);
        for (sx, sy) in CORNERS {
            let (x, y) = (sx * HALF_W, sy * HALF_H);
            self.batch.emit_3d_line(
                &self.cam,
                Vec3::new(x, y, -dist + CAMERA_LAG),
                Vec3::new(x, y, far),
                rail,
            );
        }
    }

    /// Four wall panels around the aperture, then its rim.
    fn bulkhead(&mut self, b: &Bulkhead, z: f32) {
        let wall = mix(self.pal.bg, self.pal.grid, 0.5);
        let (x0, x1) = (b.cx - b.hx, b.cx + b.hx);
        let (y0, y1) = (b.cy - b.hy, b.cy + b.hy);
        self.panel((-HALF_W, x0), (-HALF_H, HALF_H), z, wall);
        self.panel((x1, HALF_W), (-HALF_H, HALF_H), z, wall);
        self.panel((x0, x1), (-HALF_H, y0), z, wall);
        self.panel((x0, x1), (y1, HALF_H), z, wall);
        let rim = if b.slot {
            self.pal.blue
        } else {
            self.pal.accent
        };
        let frame = Frame {
            cx: b.cx,
            cy: b.cy,
            hx: b.hx,
            hy: b.hy,
            z,
        };
        self.outline(frame, LineStyle::fg(rim, 0.95, 0.06));
    }

    /// The probe's outline projected onto the next bulkhead: green when it will fit.
    fn plumb_mark(&mut self, game: &TunnelGame, b: &Bulkhead, z: f32) {
        let r = game.radius();
        let rgb = if b.clears(game.x, game.y, r) {
            self.pal.green
        } else {
            self.pal.coral
        };
        let frame = Frame {
            cx: game.x,
            cy: game.y,
            hx: r,
            hy: r,
            z,
        };
        self.outline(frame, LineStyle::fg(rgb, 0.9, 0.08));
    }

    fn probe(&mut self, game: &TunnelGame) {
        let r = game.radius();
        let style = LineStyle::fg(self.probe_rgb(game), 1.0, 0.1);
        let waist = Frame {
            cx: game.x,
            cy: game.y,
            hx: r,
            hy: r,
            z: -game.dist,
        };
        self.outline(waist, style);
        for tip_z in [0.9, -0.5] {
            let tip = Vec3::new(game.x, game.y, waist.z - tip_z);
            for corner in waist.corners() {
                self.batch.emit_3d_line(&self.cam, corner, tip, style);
            }
        }
    }

    fn probe_rgb(&self, game: &TunnelGame) -> Rgb {
        if game.flash <= 0.0 {
            self.pal.ink
        } else if game.scraped {
            self.pal.coral
        } else {
            self.pal.green
        }
    }

    fn hud(&mut self, game: &TunnelGame) {
        for i in 0..HULL {
            let x = -0.94 + i as f32 * 0.07;
            let alpha = if i < game.hull { 0.95 } else { 0.18 };
            self.batch
                .emit_hud_rect(x, 0.86, x + 0.05, 0.92, self.pal.coral, alpha);
        }
        let done = game.next as f32 / BULKHEADS as f32;
        self.batch
            .emit_hud_rect(-0.6, -0.93, -0.6 + 1.2 * done, -0.89, self.pal.accent, 0.9);
        self.batch
            .emit_hud_box_outline(-0.6, -0.93, 0.6, -0.89, self.pal.grid, 0.9);
        let banner = match game.phase() {
            Phase::Flying => return,
            Phase::Surveyed => self.pal.green,
            Phase::Scuttled => self.pal.coral,
        };
        self.batch
            .emit_hud_box_outline(-0.5, -0.4, 0.5, 0.4, banner, 0.95);
    }
}

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    core::array::from_fn(|i| a[i] + (b[i] - a[i]) * t)
}

/// Populate `batch` for `game` using `pal` and viewport `aspect`.
pub fn build_tunnel_scene(game: &TunnelGame, pal: &Palette, aspect: f32, batch: &mut SceneBatch) {
    batch.clear();
    let eye = Vec3::new(game.x * 0.6, game.y * 0.6 + 0.35, CAMERA_LAG - game.dist);
    let mut pen = Pen {
        cam: CameraFps::new(eye, 0.0, safe_aspect(aspect)),
        pal,
        batch,
    };
    pen.conduit(game.dist);
    let ahead = game.course.iter().enumerate().skip(game.next);
    for (i, b) in ahead.take(VISIBLE_BULKHEADS) {
        let z = -TunnelGame::bulkhead_at(i);
        pen.bulkhead(b, z);
        if i == game.next {
            pen.plumb_mark(game, b, z);
        }
    }
    pen.probe(game);
    painter_sort(&mut pen.batch.c2d_3d);
    pen.hud(game);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::math3d::VERTEX_FLOATS;
    use crate::scene::C2dPrim;

    fn has_rgb(buf: &[f32], rgb: Rgb) -> bool {
        buf.chunks(VERTEX_FLOATS).any(|v| v[4..7] == rgb)
    }

    fn draw(game: &TunnelGame) -> SceneBatch {
        let mut batch = SceneBatch::new();
        build_tunnel_scene(game, &Palette::default(), 16.0 / 9.0, &mut batch);
        batch
    }

    #[test]
    fn frame_draws_conduit_walls_probe_and_hud_back_to_front() {
        let game = TunnelGame::new(202_812, true);
        let pal = Palette::default();
        let b = draw(&game);
        for (name, rgb) in [
            ("ribs", pal.grid),
            ("rails", pal.blue),
            ("rim", pal.accent),
            ("probe", pal.ink),
        ] {
            assert!(has_rgb(&b.lines_clip, rgb), "{name}");
        }
        assert!(has_rgb(&b.triangles_clip, mix(pal.bg, pal.grid, 0.5)));
        assert!(has_rgb(&b.hud_triangles, pal.coral));
        let finite = |buf: &[f32]| buf.iter().all(|v| v.is_finite());
        assert!(finite(&b.lines_clip) && finite(&b.triangles_clip));
        let first_poly = b
            .c2d_3d
            .iter()
            .position(|p| matches!(p, C2dPrim::Poly { .. }));
        let last_bg = b
            .c2d_3d
            .iter()
            .rposition(|p| matches!(p, C2dPrim::BgLine { .. }));
        assert!(first_poly > last_bg);
    }

    #[test]
    fn plumb_mark_turns_from_coral_to_green_when_aligned() {
        let pal = Palette::default();
        let mut game = TunnelGame::new(202_812, false);
        let goal = game.course[0];
        (game.x, game.y) = (goal.cx, goal.cy);
        assert!(has_rgb(&draw(&game).lines_clip, pal.green));
        game.x = goal.cx - 2.0;
        let off = draw(&game);
        assert!(has_rgb(&off.lines_clip, pal.coral));
        assert!(!has_rgb(&off.lines_clip, pal.green));
    }

    #[test]
    fn probe_flashes_and_banner_marks_the_end_of_a_run() {
        let pal = Palette::default();
        let mut game = TunnelGame::new(202_812, false);
        game.next = BULKHEADS;
        game.flash = 0.2;
        let won = draw(&game);
        assert!(has_rgb(&won.lines_clip, pal.green));
        assert!(has_rgb(&won.hud_lines, pal.green));
        game.hull = 0;
        game.scraped = true;
        let lost = draw(&game);
        assert!(has_rgb(&lost.lines_clip, pal.coral));
        assert!(has_rgb(&lost.hud_lines, pal.coral));
    }
}
