//! Canvas2D `PlotIr` painter + in-canvas hover crosshair tooltip + brush marquee (`wasm32`).

use gg_core::{PlotCmd, PlotIr, TextAlign};
use js_sys::Array;
use wasm_bindgen::{JsCast, JsValue};
use web_sys::{CanvasRenderingContext2d, HtmlCanvasElement};

use crate::controller::NotebookController;

/// Paint `ctrl.frame.plot` onto `canvas` with HiDPI DPR scaling, zoom/pan, crosshair, and brush.
pub fn paint_canvas(canvas: &HtmlCanvasElement, dpr: f64, ctrl: &NotebookController) {
    let scale = gg_core::clamp_f64(dpr, 1.0, 3.0);
    let pw = (ctrl.width * scale).round() as u32;
    let ph = (ctrl.height * scale).round() as u32;
    if canvas.width() != pw {
        canvas.set_width(pw);
    }
    if canvas.height() != ph {
        canvas.set_height(ph);
    }
    let Ok(Some(ctx_obj)) = canvas.get_context("2d") else {
        return;
    };
    let Ok(ctx) = ctx_obj.dyn_into::<CanvasRenderingContext2d>() else {
        return;
    };
    let _ = ctx.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
    ctx.clear_rect(0.0, 0.0, ctrl.width, ctrl.height);

    ctx.save();
    let _ = ctx.translate(ctrl.pan_x, ctrl.pan_y);
    let _ = ctx.scale(ctrl.zoom, ctrl.zoom);
    paint_plot_ir(&ctx, &ctrl.frame.plot);
    ctx.restore();

    if let Some((x0, y0, x1, y1)) = ctrl.brush_rect {
        ctx.save();
        ctx.set_fill_style_str("rgba(255,176,0,0.14)");
        ctx.set_stroke_style_str("#ffb000");
        ctx.set_line_width(1.2);
        let rx = x0.min(x1);
        let ry = y0.min(y1);
        let rw = (x1 - x0).abs();
        let rh = (y1 - y0).abs();
        ctx.fill_rect(rx, ry, rw, rh);
        ctx.stroke_rect(rx, ry, rw, rh);
        ctx.restore();
    }

    if let Some((hx, hy)) = ctrl.hover {
        paint_crosshair(&ctx, hx, hy, ctrl);
    }
}

fn paint_plot_ir(ctx: &CanvasRenderingContext2d, ir: &PlotIr) {
    let dash_arr = Array::new();
    dash_arr.push(&JsValue::from_f64(4.0));
    dash_arr.push(&JsValue::from_f64(3.0));
    let empty_dash = Array::new();
    for cmd in &ir.cmds {
        paint_cmd(ctx, cmd, &dash_arr, &empty_dash);
    }
}

fn paint_cmd(ctx: &CanvasRenderingContext2d, cmd: &PlotCmd, dash_arr: &Array, empty_dash: &Array) {
    paint_shape_cmd(ctx, cmd, dash_arr, empty_dash);
    paint_meta_cmd(ctx, cmd);
}

#[allow(clippy::too_many_arguments)]
fn paint_rect(
    ctx: &CanvasRenderingContext2d,
    x: f64,
    y: f64,
    w: f64,
    h: f64,
    fill: Option<gg_core::Color>,
    stroke: Option<gg_core::Color>,
    stroke_width: f64,
) {
    if let Some(c) = fill {
        ctx.set_fill_style_str(&c.to_css());
        ctx.fill_rect(x, y, w, h);
    }
    if let Some(c) = stroke {
        ctx.set_stroke_style_str(&c.to_css());
        ctx.set_line_width(stroke_width);
        ctx.stroke_rect(x, y, w, h);
    }
}

#[allow(clippy::too_many_arguments)]
fn paint_line(
    ctx: &CanvasRenderingContext2d,
    x1: f64,
    y1: f64,
    x2: f64,
    y2: f64,
    stroke: gg_core::Color,
    width: f64,
    dash: &Array,
) {
    let _ = ctx.set_line_dash(dash);
    ctx.set_stroke_style_str(&stroke.to_css());
    ctx.set_line_width(width);
    ctx.begin_path();
    ctx.move_to(x1, y1);
    ctx.line_to(x2, y2);
    ctx.stroke();
}

fn paint_shape_cmd(
    ctx: &CanvasRenderingContext2d,
    cmd: &PlotCmd,
    dash_arr: &Array,
    empty_dash: &Array,
) {
    match cmd {
        PlotCmd::Rect {
            x,
            y,
            w,
            h,
            fill,
            stroke,
            stroke_width,
        } => paint_rect(ctx, *x, *y, *w, *h, *fill, *stroke, *stroke_width),
        PlotCmd::Line {
            x1,
            y1,
            x2,
            y2,
            stroke,
            width,
            dashed,
        } => paint_line(
            ctx,
            *x1,
            *y1,
            *x2,
            *y2,
            *stroke,
            *width,
            if *dashed { dash_arr } else { empty_dash },
        ),
        PlotCmd::Circle {
            cx,
            cy,
            r,
            fill,
            stroke,
        } => paint_circle(ctx, *cx, *cy, *r, *fill, *stroke),
        PlotCmd::Text { .. } | PlotCmd::ClipPush { .. } | PlotCmd::ClipPop => {}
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
    ctx.set_font(&format!("{}px monospace", size.round() as i32));
    ctx.set_text_align(match align {
        TextAlign::Start => "left",
        TextAlign::Center => "center",
        TextAlign::End => "right",
    });
    let _ = ctx.fill_text(text, x, y);
}

fn paint_meta_cmd(ctx: &CanvasRenderingContext2d, cmd: &PlotCmd) {
    match cmd {
        PlotCmd::Text {
            x,
            y,
            text,
            color,
            size,
            align,
        } => paint_text(ctx, *x, *y, text, *color, *size, *align),
        PlotCmd::ClipPush { x, y, w, h } => {
            ctx.save();
            ctx.begin_path();
            ctx.rect(*x, *y, *w, *h);
            ctx.clip();
        }
        PlotCmd::ClipPop => ctx.restore(),
        PlotCmd::Rect { .. } | PlotCmd::Line { .. } | PlotCmd::Circle { .. } => {}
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
