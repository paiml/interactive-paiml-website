//! HiDPI Canvas2D renderer (`wasm32` only): draws the two panels a model describes.

use wasm_bindgen::JsCast;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::common::{bounded_canvas_dims, Palette, Rgb, ARENA_H, ARENA_W};
use crate::model::{Ink, Line, Panel};
use crate::sim::FinancePack09Controller;

const FONT_HUD: &str = "600 11px ui-monospace, SFMono-Regular, Menlo, monospace";
const FONT_PANEL: &str = "600 10px ui-monospace, SFMono-Regular, Menlo, monospace";
const PANEL_X: f64 = 24.0;
const PANEL_W: f64 = 592.0;

pub struct Canvas2dRenderer {
    ctx: CanvasRenderingContext2d,
    pal: Palette,
}

/// Data-to-pixel mapping of one plot area.
struct Plot {
    x: (f64, f64),
    y: (f64, f64),
    rect: (f64, f64, f64, f64),
}

fn fraction(v: f64, range: (f64, f64)) -> f64 {
    ((v - range.0) / (range.1 - range.0)).clamp(0.0, 1.0)
}

impl Plot {
    fn px(&self, x: f64) -> f64 {
        self.rect.0 + fraction(x, self.x) * self.rect.2
    }

    fn py(&self, y: f64) -> f64 {
        self.rect.1 + (1.0 - fraction(y, self.y)) * self.rect.3
    }
}

impl Canvas2dRenderer {
    pub fn new(canvas: &HtmlCanvasElement, pal: Palette) -> Option<Self> {
        let ctx = canvas.get_context("2d").ok()??.dyn_into().ok()?;
        Some(Self { ctx, pal })
    }

    fn ink(&self, ink: Ink) -> Rgb {
        [
            (Ink::Accent, self.pal.accent),
            (Ink::Green, self.pal.green),
            (Ink::Blue, self.pal.blue),
            (Ink::Coral, self.pal.coral),
            (Ink::Muted, self.pal.text_muted),
        ]
        .into_iter()
        .find(|(name, _)| *name == ink)
        .map_or(self.pal.text_primary, |(_, rgb)| rgb)
    }

    fn prepare_canvas(&self, canvas: &HtmlCanvasElement, dpr: f64) {
        let rect = canvas.get_bounding_client_rect();
        let (pw, ph, _) = bounded_canvas_dims(rect.width(), rect.height(), dpr);
        if canvas.width() != pw {
            canvas.set_width(pw);
        }
        if canvas.height() != ph {
            canvas.set_height(ph);
        }
        let (sx, sy) = (f64::from(pw) / ARENA_W, f64::from(ph) / ARENA_H);
        let _ = self.ctx.set_transform(sx, 0.0, 0.0, sy, 0.0, 0.0);
        self.ctx.set_line_join("round");
        self.ctx.set_fill_style_str(&self.pal.bg_ground.css_rgb());
        self.ctx.fill_rect(0.0, 0.0, ARENA_W, ARENA_H);
    }

    fn frame(&self, fill: Rgb, x: f64, y: f64, w: f64, h: f64) {
        self.ctx.set_fill_style_str(&fill.css_rgb());
        self.ctx.fill_rect(x, y, w, h);
        self.ctx
            .set_stroke_style_str(&self.pal.border_subtle.css_rgb());
        self.ctx.set_line_width(1.0);
        self.ctx.stroke_rect(x, y, w, h);
    }

    fn text(&self, color: Rgb, s: &str, x: f64, y: f64) {
        self.ctx.set_fill_style_str(&color.css_rgb());
        let _ = self.ctx.fill_text(s, x, y);
    }

    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &FinancePack09Controller) {
        self.prepare_canvas(canvas, dpr);
        self.frame(
            self.pal.bg_surface,
            8.0,
            8.0,
            ARENA_W - 16.0,
            ARENA_H - 16.0,
        );
        let [top, bottom] = ctrl.panels();
        self.draw_panel(&top, 48.0, 168.0);
        self.draw_panel(&bottom, 224.0, 102.0);
        self.draw_hud(ctrl);
    }

    fn draw_panel(&self, panel: &Panel, top: f64, h: f64) {
        self.frame(self.pal.bg_ground, PANEL_X, top, PANEL_W, h);
        // Captions under the plot need a line of their own.
        let foot = if panel.labels.is_empty() { 40.0 } else { 52.0 };
        let plot = Plot {
            x: panel.x,
            y: panel.y,
            rect: (PANEL_X + 10.0, top + 22.0, PANEL_W - 20.0, h - foot),
        };
        for b in &panel.bars {
            let (x0, x1) = (plot.px(b.x0), plot.px(b.x1));
            let (base, y) = (plot.py(b.base), plot.py(b.y));
            self.ctx.set_fill_style_str(&self.ink(b.ink).css_rgb());
            self.ctx
                .fill_rect(x0, y.min(base), x1 - x0, (y - base).abs().max(1.0));
        }
        for line in &panel.lines {
            self.draw_line(&plot, line);
        }
        for &(ink, x, y) in &panel.marks {
            self.ctx.set_fill_style_str(&self.ink(ink).css_rgb());
            self.ctx
                .fill_rect(plot.px(x) - 3.5, plot.py(y) - 3.5, 7.0, 7.0);
        }
        self.ctx.set_font(FONT_PANEL);
        self.ctx.set_text_align("left");
        let x = PANEL_X + 10.0;
        self.text(self.pal.text_primary, &panel.title, x, top + 14.0);
        self.text(self.pal.text_muted, panel.legend, x, top + h - 5.0);
        self.ctx.set_text_align("center");
        for (x, label) in &panel.labels {
            self.text(self.pal.text_primary, label, plot.px(*x), top + h - 19.0);
        }
        self.ctx.set_text_align("left");
    }

    fn draw_line(&self, plot: &Plot, line: &Line) {
        self.ctx.set_stroke_style_str(&self.ink(line.ink).css_rgb());
        self.ctx.set_line_width(line.width);
        self.ctx.begin_path();
        for &(x, y) in &line.pts {
            self.ctx.line_to(plot.px(x), plot.py(y));
        }
        self.ctx.stroke();
    }

    fn draw_hud(&self, ctrl: &FinancePack09Controller) {
        self.ctx.set_font(FONT_HUD);
        self.text(self.pal.accent, ctrl.model.hud, 24.0, 32.0);
        self.ctx.set_text_align("right");
        self.text(
            self.pal.text_muted,
            ctrl.scenario_label(),
            ARENA_W - 24.0,
            32.0,
        );
        self.ctx.set_text_align("left");
        let inv = ctrl.invariant_text();
        let status = if inv.starts_with("OK:") {
            self.pal.green
        } else {
            self.pal.coral
        };
        self.text(status, &inv, 24.0, ARENA_H - 18.0);
    }
}
