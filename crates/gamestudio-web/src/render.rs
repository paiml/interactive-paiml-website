//! Single unified WebGL2 renderer (2D Ortho + 3D Perspective + HUD) with
//! `webglcontextlost`/`webglcontextrestored` recovery and initial-mount Canvas2D fallback.

use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, Element, HtmlCanvasElement, WebGl2RenderingContext as Gl,
    WebGlBuffer, WebGlContextAttributes, WebGlProgram, WebGlShader, WebGlVertexArrayObject, Window,
};

use crate::fmt_util::{parse_u8_simple, push_u32};
use crate::scene::{bounded_canvas_dims, Palette, SceneBatch, VERTEX_FLOATS};

const VERTEX_SHADER: &str = r"#version 300 es
precision mediump float;
layout(location = 0) in vec4 a_pos;
layout(location = 1) in vec4 a_col;
out vec4 v_col;
void main() {
    gl_Position = a_pos;
    v_col = a_col;
}
";

const FRAGMENT_SHADER: &str = r"#version 300 es
precision mediump float;
in vec4 v_col;
out vec4 frag_col;
void main() {
    frag_col = v_col;
}
";

pub struct WebGl2State {
    gl: Gl,
    program: WebGlProgram,
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
}

impl WebGl2State {
    fn from_canvas(canvas: &HtmlCanvasElement) -> Result<Option<Self>, ()> {
        let attrs = WebGlContextAttributes::new();
        attrs.set_preserve_drawing_buffer(true);
        let Ok(Some(ctx)) = canvas.get_context_with_context_options("webgl2", &attrs) else {
            return Ok(None);
        };
        let Ok(gl) = ctx.dyn_into::<Gl>() else {
            return Ok(None);
        };
        if gl.is_context_lost() {
            return Err(());
        }
        Self::init_gl(gl).map(Some)
    }

    fn init_gl(gl: Gl) -> Result<Self, ()> {
        let program = link_program(&gl, VERTEX_SHADER, FRAGMENT_SHADER)?;
        let vao = gl.create_vertex_array().ok_or(())?;
        let vbo = gl.create_buffer().ok_or(())?;
        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
        let stride = (VERTEX_FLOATS * 4) as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 4, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 4, Gl::FLOAT, false, stride, 16);
        gl.bind_vertex_array(None);
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LEQUAL);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
        Ok(Self {
            gl,
            program,
            vao,
            vbo,
        })
    }

    fn render(&self, w: u32, h: u32, pal: &Palette, batch: &SceneBatch) -> bool {
        if self.gl.is_context_lost() {
            return false;
        }
        self.gl.viewport(0, 0, w as i32, h as i32);
        let bg = pal.bg_ground;
        self.gl.clear_color(bg[0], bg[1], bg[2], 1.0);
        self.gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
        self.gl.use_program(Some(&self.program));
        self.gl.bind_vertex_array(Some(&self.vao));
        self.gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.vbo));

        self.gl.enable(Gl::DEPTH_TEST);
        self.draw_slice(&batch.tris_clip, Gl::TRIANGLES);
        self.draw_slice(&batch.lines_ndc, Gl::LINES);
        self.gl.disable(Gl::DEPTH_TEST);
        self.draw_slice(&batch.hud_lines_ndc, Gl::LINES);
        self.gl.enable(Gl::DEPTH_TEST);
        self.gl.bind_vertex_array(None);
        true
    }

    fn draw_slice(&self, data: &[f32], mode: u32) {
        let verts = (data.len() / VERTEX_FLOATS) as i32;
        if verts <= 0 {
            return;
        }
        let arr = js_sys::Float32Array::from(data);
        self.gl
            .buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &arr, Gl::DYNAMIC_DRAW);
        self.gl.draw_arrays(mode, 0, verts);
    }
}

impl Drop for WebGl2State {
    fn drop(&mut self) {
        if !self.gl.is_context_lost() {
            self.gl.delete_buffer(Some(&self.vbo));
            self.gl.delete_vertex_array(Some(&self.vao));
            self.gl.delete_program(Some(&self.program));
        }
    }
}

/// Single canvas renderer bound permanently on initial mount.
pub enum Renderer {
    WebGl2(Option<WebGl2State>),
    Canvas2d(CanvasRenderingContext2d),
}

impl Renderer {
    /// Mount once on initial load (`webgl2` primary, `2d` fallback ONLY if `getContext("webgl2")` returns `null`).
    pub fn mount(canvas: &HtmlCanvasElement) -> Option<Self> {
        match WebGl2State::from_canvas(canvas) {
            Ok(Some(gl)) => Some(Self::WebGl2(Some(gl))),
            Err(()) => Some(Self::WebGl2(None)),
            Ok(None) => {
                let ctx = canvas
                    .get_context("2d")
                    .ok()
                    .flatten()?
                    .dyn_into::<CanvasRenderingContext2d>()
                    .ok()?;
                Some(Self::Canvas2d(ctx))
            }
        }
    }

    pub fn lose_webgl(&mut self) {
        if let Self::WebGl2(slot) = self {
            *slot = None;
        }
    }

    pub fn restore_webgl(&mut self, canvas: &HtmlCanvasElement) {
        if let Self::WebGl2(slot) = self {
            *slot = WebGl2State::from_canvas(canvas).ok().flatten();
        }
    }

    /// Resize backing store cleanly with bounded HiDPI DPR and render `batch`.
    pub fn draw(
        &self,
        canvas: &HtmlCanvasElement,
        dpr: f64,
        pal: &Palette,
        batch: &SceneBatch,
    ) -> bool {
        let rect = canvas.get_bounding_client_rect();
        let css_w = if rect.width() >= 32.0 {
            rect.width()
        } else {
            640.0
        };
        let css_h = if rect.height() >= 32.0 {
            rect.height()
        } else {
            360.0
        };
        let (pw, ph, scale) = bounded_canvas_dims(css_w, css_h, dpr);
        if canvas.width() != pw {
            canvas.set_width(pw);
        }
        if canvas.height() != ph {
            canvas.set_height(ph);
        }
        match self {
            Self::WebGl2(Some(gl)) => gl.render(pw, ph, pal, batch),
            Self::WebGl2(None) => false,
            Self::Canvas2d(ctx) => {
                draw_canvas2d(ctx, css_w, css_h, scale, pal, batch);
                true
            }
        }
    }
}

fn rgba_css(c: [f32; 4]) -> String {
    let mut s = String::with_capacity(24);
    s.push_str("rgba(");
    push_u32(&mut s, (c[0].clamp(0.0, 1.0) * 255.0).round() as u32);
    s.push(',');
    push_u32(&mut s, (c[1].clamp(0.0, 1.0) * 255.0).round() as u32);
    s.push(',');
    push_u32(&mut s, (c[2].clamp(0.0, 1.0) * 255.0).round() as u32);
    s.push(',');
    if c[3] >= 0.99 {
        s.push('1');
    } else {
        s.push_str("0.85");
    }
    s.push(')');
    s
}

fn draw_canvas2d(
    ctx: &CanvasRenderingContext2d,
    w: f64,
    h: f64,
    scale: f64,
    pal: &Palette,
    batch: &SceneBatch,
) {
    let _ = ctx.set_transform(scale, 0.0, 0.0, scale, 0.0, 0.0);
    ctx.set_fill_style_str(&rgba_css(pal.bg_ground));
    ctx.fill_rect(0.0, 0.0, w, h);

    // Fill 2D-safe clipped triangles (w > 0.25)
    for tri in batch.tris_clip.as_chunks::<24>().0 {
        let w0 = tri[3];
        let w1 = tri[VERTEX_FLOATS + 3];
        let w2 = tri[VERTEX_FLOATS * 2 + 3];
        if w0 <= 0.25 || w1 <= 0.25 || w2 <= 0.25 {
            continue;
        }
        let x0 = ((f64::from(tri[0] / w0) * 0.5) + 0.5) * w;
        let y0 = (0.5 - f64::from(tri[1] / w0) * 0.5) * h;
        let x1 = ((f64::from(tri[VERTEX_FLOATS] / w1) * 0.5) + 0.5) * w;
        let y1 = (0.5 - f64::from(tri[VERTEX_FLOATS + 1] / w1) * 0.5) * h;
        let x2 = ((f64::from(tri[VERTEX_FLOATS * 2] / w2) * 0.5) + 0.5) * w;
        let y2 = (0.5 - f64::from(tri[VERTEX_FLOATS * 2 + 1] / w2) * 0.5) * h;
        let col = [tri[4], tri[5], tri[6], tri[7]];
        ctx.set_fill_style_str(&rgba_css(col));
        ctx.begin_path();
        ctx.move_to(x0, y0);
        ctx.line_to(x1, y1);
        ctx.line_to(x2, y2);
        ctx.close_path();
        ctx.fill();
    }

    draw_ndc_lines(ctx, w, h, &batch.lines_ndc, 1.5);
    draw_ndc_lines(ctx, w, h, &batch.hud_lines_ndc, 1.5);
}

fn draw_ndc_lines(ctx: &CanvasRenderingContext2d, w: f64, h: f64, lines: &[f32], width: f64) {
    ctx.set_line_width(width);
    for seg in lines.as_chunks::<16>().0 {
        let x0 = ((f64::from(seg[0]) * 0.5) + 0.5) * w;
        let y0 = (0.5 - f64::from(seg[1]) * 0.5) * h;
        let x1 = ((f64::from(seg[VERTEX_FLOATS]) * 0.5) + 0.5) * w;
        let y1 = (0.5 - f64::from(seg[VERTEX_FLOATS + 1]) * 0.5) * h;
        let col = [seg[4], seg[5], seg[6], seg[7]];
        ctx.set_stroke_style_str(&rgba_css(col));
        ctx.begin_path();
        ctx.move_to(x0, y0);
        ctx.line_to(x1, y1);
        ctx.stroke();
    }
}

/// Read CSS design-token colors via `getComputedStyle(root)` with numeric fallbacks.
pub fn resolve_palette(window: &Window, root: &Element) -> Palette {
    let mut pal = Palette::default_obsidian();
    let Ok(Some(style)) = window.get_computed_style(root) else {
        return pal;
    };
    let read_var = |name: &str, fallback: [f32; 4]| -> [f32; 4] {
        style
            .get_property_value(name)
            .ok()
            .and_then(|v| parse_css_color(&v))
            .unwrap_or(fallback)
    };
    pal.bg_ground = read_var("--bg-ground", pal.bg_ground);
    pal.bg_surface = read_var("--bg-surface", pal.bg_surface);
    pal.border_subtle = read_var("--border-subtle", pal.border_subtle);
    pal.text_primary = read_var("--text-primary", pal.text_primary);
    pal.accent = read_var("--accent", pal.accent);
    pal.green = read_var("--green", pal.green);
    pal.blue = read_var("--blue", pal.blue);
    pal.coral = read_var("--coral", pal.coral);
    pal
}

fn hex_nibble(b: u8) -> Option<u8> {
    match b {
        b'0'..=b'9' => Some(b - b'0'),
        b'a'..=b'f' => Some(b - b'a' + 10),
        b'A'..=b'F' => Some(b - b'A' + 10),
        _ => None,
    }
}

fn hex_byte(hi: u8, lo: u8) -> Option<u8> {
    Some((hex_nibble(hi)? << 4) | hex_nibble(lo)?)
}

fn parse_css_color(raw: &str) -> Option<[f32; 4]> {
    let s = raw.trim();
    if let Some(hex) = s.strip_prefix('#') {
        if let [r0, r1, g0, g1, b0, b1] = *hex.as_bytes() {
            let r = hex_byte(r0, r1)?;
            let g = hex_byte(g0, g1)?;
            let b = hex_byte(b0, b1)?;
            return Some([
                f32::from(r) / 255.0,
                f32::from(g) / 255.0,
                f32::from(b) / 255.0,
                1.0,
            ]);
        }
    }
    if let Some(inner) = s.strip_prefix("rgb(").and_then(|v| v.strip_suffix(')')) {
        let mut parts = inner.split(',');
        let r = parse_u8_simple(parts.next()?)?;
        let g = parse_u8_simple(parts.next()?)?;
        let b = parse_u8_simple(parts.next()?)?;
        return Some([
            f32::from(r) / 255.0,
            f32::from(g) / 255.0,
            f32::from(b) / 255.0,
            1.0,
        ]);
    }
    None
}

fn compile_shader(gl: &Gl, kind: u32, source: &str) -> Result<WebGlShader, ()> {
    let shader = gl.create_shader(kind).ok_or(())?;
    gl.shader_source(&shader, source);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        gl.delete_shader(Some(&shader));
        Err(())
    }
}

fn link_program(gl: &Gl, vert_src: &str, frag_src: &str) -> Result<WebGlProgram, ()> {
    let vs = compile_shader(gl, Gl::VERTEX_SHADER, vert_src)?;
    let Ok(fs) = compile_shader(gl, Gl::FRAGMENT_SHADER, frag_src) else {
        gl.delete_shader(Some(&vs));
        return Err(());
    };
    let Some(program) = gl.create_program() else {
        gl.delete_shader(Some(&vs));
        gl.delete_shader(Some(&fs));
        return Err(());
    };
    gl.attach_shader(&program, &vs);
    gl.attach_shader(&program, &fs);
    gl.link_program(&program);
    gl.detach_shader(&program, &vs);
    gl.detach_shader(&program, &fs);
    gl.delete_shader(Some(&vs));
    gl.delete_shader(Some(&fs));
    if gl
        .get_program_parameter(&program, Gl::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(program)
    } else {
        gl.delete_program(Some(&program));
        Err(())
    }
}
