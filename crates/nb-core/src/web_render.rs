//! Shared Canvas2D `PlotIr` painter + optional `ImageData` DP heatmap for all `nb-pack-*-web` crates.

use gg_core::{PlotCmd, PlotIr, TextAlign};
use js_sys::Array;
#[cfg(feature = "pack06")]
use wasm_bindgen::Clamped;
use wasm_bindgen::{JsCast, JsValue};
#[cfg(feature = "pack06")]
use web_sys::ImageData;
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::colab::NotebookController;

fn sync_canvas_size(canvas: &HtmlCanvasElement, width: f64, height: f64, scale: f64) {
    let pw = (width * scale).round() as u32;
    let ph = (height * scale).round() as u32;
    if canvas.width() != pw {
        canvas.set_width(pw);
    }
    if canvas.height() != ph {
        canvas.set_height(ph);
    }
}

fn paint_overlays(ctx: &CanvasRenderingContext2d, ctrl: &NotebookController) {
    #[cfg(feature = "pack06")]
    if let Some((hw, hh, rgba)) = &ctrl.frame.heatmap_rgba {
        if let Ok(img) = ImageData::new_with_u8_clamped_array_and_sh(Clamped(rgba), *hw, *hh) {
            let _ = ctx.put_image_data(&img, 60.0, 62.0);
        }
    }
    if let Some((x0, y0, x1, y1)) = ctrl.brush_rect {
        ctx.save();
        ctx.set_fill_style_str("rgba(255,176,0,0.14)");
        ctx.set_stroke_style_str("#ffb000");
        ctx.set_line_width(1.2);
        ctx.fill_rect(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
        ctx.stroke_rect(x0.min(x1), y0.min(y1), (x1 - x0).abs(), (y1 - y0).abs());
        ctx.restore();
    }
    if let Some((hx, hy)) = ctrl.hover {
        paint_crosshair(ctx, hx, hy, ctrl);
    }
}

/// Paint `ctrl.frame.plot` and optional `ImageData` heatmap onto `canvas`.
pub fn paint_canvas(canvas: &HtmlCanvasElement, dpr: f64, ctrl: &NotebookController) {
    let scale = gg_core::clamp_f64(dpr, 1.0, 3.0);
    sync_canvas_size(canvas, ctrl.width, ctrl.height, scale);
    let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>() else {
        return;
    };
    let _ = ctx.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
    ctx.clear_rect(0.0, 0.0, ctrl.width, ctrl.height);
    if ctrl.outputs_cleared {
        return;
    }
    ctx.save();
    let _ = ctx.translate(ctrl.pan_x, ctrl.pan_y);
    let _ = ctx.scale(ctrl.zoom, ctrl.zoom);
    paint_plot_ir(&ctx, &ctrl.frame.plot);
    ctx.restore();
    paint_overlays(&ctx, ctrl);
}

fn paint_rect(
    ctx: &CanvasRenderingContext2d,
    r: [f64; 4],
    fill: Option<gg_core::Color>,
    stroke: Option<gg_core::Color>,
    stroke_width: f64,
) {
    if let Some(c) = fill {
        ctx.set_fill_style_str(&c.to_css());
        ctx.fill_rect(r[0], r[1], r[2], r[3]);
    }
    if let Some(c) = stroke {
        ctx.set_stroke_style_str(&c.to_css());
        ctx.set_line_width(stroke_width);
        ctx.stroke_rect(r[0], r[1], r[2], r[3]);
    }
}

fn paint_circle(
    ctx: &CanvasRenderingContext2d,
    cx: f64,
    cy: f64,
    r: f64,
    fill: gg_core::Color,
    stroke: Option<gg_core::Color>,
) {
    ctx.begin_path();
    let _ = ctx.arc(cx, cy, r, 0.0, core::f64::consts::TAU);
    ctx.set_fill_style_str(&fill.to_css());
    ctx.fill();
    if let Some(c) = stroke {
        ctx.set_stroke_style_str(&c.to_css());
        ctx.set_line_width(1.0);
        ctx.stroke();
    }
}

fn paint_text(
    ctx: &CanvasRenderingContext2d,
    x: f64,
    y: f64,
    text: &str,
    color: gg_core::Color,
    size: f64,
    align: TextAlign,
) {
    ctx.set_fill_style_str(&color.to_css());
    let mut font = String::with_capacity(16);
    crate::colab::push_u32(&mut font, size.round().max(1.0) as u32);
    font.push_str("px monospace");
    ctx.set_font(&font);
    ctx.set_text_align(match align {
        TextAlign::Start => "left",
        TextAlign::Center => "center",
        TextAlign::End => "right",
    });
    let _ = ctx.fill_text(text, x, y);
}

fn paint_plot_ir(ctx: &CanvasRenderingContext2d, ir: &PlotIr) {
    let dash_arr = Array::new();
    dash_arr.push(&JsValue::from_f64(4.0));
    dash_arr.push(&JsValue::from_f64(3.0));
    let empty_dash = Array::new();
    let mut dash_on = false;
    for cmd in &ir.cmds {
        if let PlotCmd::Line { dashed, .. } = cmd {
            if *dashed != dash_on {
                let _ = ctx.set_line_dash(if *dashed { &dash_arr } else { &empty_dash });
                dash_on = *dashed;
            }
        }
        paint_cmd(ctx, cmd);
    }
}

fn paint_cmd(ctx: &CanvasRenderingContext2d, cmd: &PlotCmd) {
    if paint_clip(ctx, cmd) || paint_geom(ctx, cmd) {
        return;
    }
    paint_mark(ctx, cmd);
}

fn paint_geom(ctx: &CanvasRenderingContext2d, cmd: &PlotCmd) -> bool {
    match cmd {
        PlotCmd::Rect {
            x,
            y,
            w,
            h,
            fill,
            stroke,
            stroke_width,
        } => {
            paint_rect(ctx, [*x, *y, *w, *h], *fill, *stroke, *stroke_width);
            true
        }
        PlotCmd::Line {
            x1,
            y1,
            x2,
            y2,
            stroke,
            width,
            ..
        } => {
            ctx.set_stroke_style_str(&stroke.to_css());
            ctx.set_line_width(*width);
            ctx.begin_path();
            ctx.move_to(*x1, *y1);
            ctx.line_to(*x2, *y2);
            ctx.stroke();
            true
        }
        _ => false,
    }
}

fn paint_mark(ctx: &CanvasRenderingContext2d, cmd: &PlotCmd) {
    match cmd {
        PlotCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
        } => paint_circle(ctx, *cx, *cy, *r, *fill, *stroke),
        PlotCmd::Text {
            x,
            y,
            text,
            color,
            size,
            align,
        } => paint_text(ctx, *x, *y, text, *color, *size, *align),
        _ => {}
    }
}

fn paint_clip(ctx: &CanvasRenderingContext2d, cmd: &PlotCmd) -> bool {
    match cmd {
        PlotCmd::ClipPush { x, y, w, h } => {
            ctx.save();
            ctx.begin_path();
            ctx.rect(*x, *y, *w, *h);
            ctx.clip();
            true
        }
        PlotCmd::ClipPop => {
            ctx.restore();
            true
        }
        _ => false,
    }
}

fn paint_crosshair(ctx: &CanvasRenderingContext2d, hx: f64, hy: f64, ctrl: &NotebookController) {
    ctx.save();
    ctx.set_stroke_style_str("rgba(255,176,0,0.45)");
    ctx.set_line_width(1.0);
    ctx.begin_path();
    ctx.move_to(hx, 0.0);
    ctx.line_to(hx, ctrl.height);
    ctx.move_to(0.0, hy);
    ctx.line_to(ctrl.width, hy);
    ctx.stroke();

    let label = ctrl.crosshair_text();
    let box_w = ((label.len() as f64) * 6.4 + 14.0).min(ctrl.width - 12.0);
    let bx = if hx + box_w + 10.0 > ctrl.width {
        (hx - box_w - 8.0).max(4.0)
    } else {
        hx + 8.0
    };
    let by = (hy - 24.0).max(6.0);
    ctx.set_fill_style_str("#161616");
    ctx.set_stroke_style_str("#ffb000");
    ctx.fill_rect(bx, by, box_w, 20.0);
    ctx.stroke_rect(bx, by, box_w, 20.0);
    ctx.set_fill_style_str("#ebe7dd");
    ctx.set_font("10px monospace");
    ctx.set_text_align("left");
    let _ = ctx.fill_text(&label, bx + 6.0, by + 13.0);
    ctx.restore();
}
