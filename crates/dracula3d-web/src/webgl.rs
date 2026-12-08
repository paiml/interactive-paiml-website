//! WebGL2 opaque pillar depth-prepass + biased wireframe renderer and
//! `Canvas2D` painter-ordered fallback (`wasm32` only).

use wasm_bindgen::JsCast;
use web_sys::{
    CanvasRenderingContext2d, HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer,
    WebGlContextAttributes, WebGlProgram, WebGlShader, WebGlVertexArrayObject,
};

use crate::math3d::{bounded_canvas_dims, rgba_css, Palette, VERTEX_FLOATS};
use crate::scene::{C2dPrim, SceneBatch};
use crate::shaders::{FRAGMENT_SHADER, VERTEX_SHADER};

/// Unified renderer holding either a WebGL2 context or a `Canvas2D` fallback context.
pub enum ActiveRenderer {
    WebGl2(WebGl2Renderer),
    Canvas2d(Canvas2dRenderer),
}

impl ActiveRenderer {
    /// Initialize WebGL2 if available; fall back to `Canvas2D` if `getContext("webgl2")` returns null.
    #[must_use]
    pub fn init(canvas: &HtmlCanvasElement) -> Option<Self> {
        WebGl2Renderer::new(canvas).map_or_else(
            || Canvas2dRenderer::new(canvas).map(Self::Canvas2d),
            |gl| Some(Self::WebGl2(gl)),
        )
    }

    pub fn mark_context_lost(&mut self) {
        if let Self::WebGl2(gl) = self {
            gl.mark_context_lost();
        }
    }

    #[must_use]
    pub fn sync_viewport(&self, canvas: &HtmlCanvasElement, dpr: f64) -> (f32, u32, u32) {
        let rect = canvas.get_bounding_client_rect();
        let (w, h, _) = bounded_canvas_dims(rect.width(), rect.height(), dpr);
        if canvas.width() != w {
            canvas.set_width(w);
        }
        if canvas.height() != h {
            canvas.set_height(h);
        }
        if let Self::WebGl2(gl) = self {
            gl.gl.viewport(0, 0, w as i32, h as i32);
        }
        ((w as f32) / (h.max(1) as f32), w, h)
    }

    #[must_use]
    pub fn render(&self, palette: &Palette, w: u32, h: u32, batch: &SceneBatch) -> bool {
        match self {
            Self::WebGl2(gl) => gl.render(palette, batch),
            Self::Canvas2d(c2d) => c2d.render(palette, w, h, batch),
        }
    }
}

/// WebGL2 renderer with opaque pillar depth prepass and unclipped 2D HUD slice.
pub struct WebGl2Renderer {
    gl: Gl,
    program: WebGlProgram,
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
    context_lost: bool,
}

impl WebGl2Renderer {
    #[must_use]
    pub fn new(canvas: &HtmlCanvasElement) -> Option<Self> {
        let attrs = WebGlContextAttributes::new();
        attrs.set_preserve_drawing_buffer(true);
        let ctx = canvas
            .get_context_with_context_options("webgl2", &attrs)
            .ok()??;
        let gl = ctx.dyn_into::<Gl>().ok()?;
        if gl.is_context_lost() {
            return None;
        }
        let program = link_program(&gl, VERTEX_SHADER, FRAGMENT_SHADER)?;
        let Some(vao) = gl.create_vertex_array() else {
            gl.delete_program(Some(&program));
            return None;
        };
        let Some(vbo) = gl.create_buffer() else {
            gl.delete_vertex_array(Some(&vao));
            gl.delete_program(Some(&program));
            return None;
        };

        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
        let stride = (VERTEX_FLOATS * 4) as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 4, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 4, Gl::FLOAT, false, stride, 16);
        gl.bind_vertex_array(None);

        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);
        gl.depth_func(Gl::LEQUAL);

        Some(Self {
            gl,
            program,
            vao,
            vbo,
            context_lost: false,
        })
    }

    pub fn mark_context_lost(&mut self) {
        self.context_lost = true;
    }

    #[must_use]
    pub fn render(&self, palette: &Palette, batch: &SceneBatch) -> bool {
        if self.context_lost || self.gl.is_context_lost() {
            return false;
        }
        self.gl
            .clear_color(palette.bg[0], palette.bg[1], palette.bg[2], 1.0);
        self.gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);
        self.gl.use_program(Some(&self.program));
        self.gl.bind_vertex_array(Some(&self.vao));
        self.gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.vbo));

        self.gl.enable(Gl::DEPTH_TEST);
        self.gl.depth_mask(true);
        self.draw_slice(&batch.triangles_clip, Gl::TRIANGLES);
        self.draw_slice(&batch.lines_clip, Gl::LINES);

        self.gl.disable(Gl::DEPTH_TEST);
        self.gl.depth_mask(false);
        self.draw_slice(&batch.hud_triangles, Gl::TRIANGLES);
        self.draw_slice(&batch.hud_lines, Gl::LINES);

        self.gl.depth_mask(true);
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

impl Drop for WebGl2Renderer {
    fn drop(&mut self) {
        if !self.context_lost && !self.gl.is_context_lost() {
            self.gl.delete_buffer(Some(&self.vbo));
            self.gl.delete_vertex_array(Some(&self.vao));
            self.gl.delete_program(Some(&self.program));
        }
    }
}

/// Painter-ordered `Canvas2D` fallback when `getContext("webgl2")` returns `null`.
pub struct Canvas2dRenderer {
    ctx: CanvasRenderingContext2d,
}

impl Canvas2dRenderer {
    #[must_use]
    pub fn new(canvas: &HtmlCanvasElement) -> Option<Self> {
        let raw = canvas.get_context("2d").ok()??;
        let ctx = raw.dyn_into::<CanvasRenderingContext2d>().ok()?;
        Some(Self { ctx })
    }

    fn draw_c2d_prim(&self, prim: &C2dPrim, fw: f64, fh: f64) {
        let to_px = |ndc: [f32; 2]| -> (f64, f64) {
            (
                (f64::from(ndc[0]) * 0.5 + 0.5) * fw,
                (0.5 - f64::from(ndc[1]) * 0.5) * fh,
            )
        };
        match prim {
            C2dPrim::BgLine { a, b, rgb, alpha }
            | C2dPrim::Line {
                a, b, rgb, alpha, ..
            } => {
                let (ax, ay) = to_px(*a);
                let (bx, by) = to_px(*b);
                self.ctx.set_stroke_style_str(&rgba_css(*rgb, *alpha));
                self.ctx.begin_path();
                self.ctx.move_to(ax, ay);
                self.ctx.line_to(bx, by);
                self.ctx.stroke();
            }
            C2dPrim::Poly {
                pts, rgb, alpha, ..
            } => {
                if pts.len() < 3 {
                    return;
                }
                self.ctx.set_fill_style_str(&rgba_css(*rgb, *alpha));
                self.ctx.begin_path();
                let (x0, y0) = to_px(pts[0]);
                self.ctx.move_to(x0, y0);
                for &p in &pts[1..] {
                    let (px, py) = to_px(p);
                    self.ctx.line_to(px, py);
                }
                self.ctx.close_path();
                self.ctx.fill();
            }
        }
    }

    fn draw_hud_prims(&self, batch: &SceneBatch, fw: f64, fh: f64) {
        const TRI_FLOATS: usize = VERTEX_FLOATS * 3;
        const LINE_FLOATS: usize = VERTEX_FLOATS * 2;
        let to_px = |ndc: [f32; 2]| -> (f64, f64) {
            (
                (f64::from(ndc[0]) * 0.5 + 0.5) * fw,
                (0.5 - f64::from(ndc[1]) * 0.5) * fh,
            )
        };
        for tri in batch.hud_triangles.as_chunks::<TRI_FLOATS>().0 {
            let rgb = [tri[4], tri[5], tri[6]];
            self.ctx.set_fill_style_str(&rgba_css(rgb, tri[7]));
            self.ctx.begin_path();
            let (x0, y0) = to_px([tri[0], tri[1]]);
            let (x1, y1) = to_px([tri[VERTEX_FLOATS], tri[VERTEX_FLOATS + 1]]);
            let (x2, y2) = to_px([tri[VERTEX_FLOATS * 2], tri[VERTEX_FLOATS * 2 + 1]]);
            self.ctx.move_to(x0, y0);
            self.ctx.line_to(x1, y1);
            self.ctx.line_to(x2, y2);
            self.ctx.close_path();
            self.ctx.fill();
        }
        for seg in batch.hud_lines.as_chunks::<LINE_FLOATS>().0 {
            let (ax, ay) = to_px([seg[0], seg[1]]);
            let (bx, by) = to_px([seg[VERTEX_FLOATS], seg[VERTEX_FLOATS + 1]]);
            self.ctx
                .set_stroke_style_str(&rgba_css([seg[4], seg[5], seg[6]], seg[7]));
            self.ctx.begin_path();
            self.ctx.move_to(ax, ay);
            self.ctx.line_to(bx, by);
            self.ctx.stroke();
        }
    }

    #[must_use]
    pub fn render(&self, palette: &Palette, w: u32, h: u32, batch: &SceneBatch) -> bool {
        let fw = f64::from(w.max(1));
        let fh = f64::from(h.max(1));
        self.ctx.set_fill_style_str(&rgba_css(palette.bg, 1.0));
        self.ctx.fill_rect(0.0, 0.0, fw, fh);
        self.ctx.set_line_width(1.4);
        for prim in &batch.c2d_3d {
            self.draw_c2d_prim(prim, fw, fh);
        }
        self.draw_hud_prims(batch, fw, fh);
        true
    }
}

fn compile_shader(gl: &Gl, kind: u32, source: &str) -> Option<WebGlShader> {
    let shader = gl.create_shader(kind)?;
    gl.shader_source(&shader, source);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Some(shader)
    } else {
        gl.delete_shader(Some(&shader));
        None
    }
}

fn link_program(gl: &Gl, vert_src: &str, frag_src: &str) -> Option<WebGlProgram> {
    let vs = compile_shader(gl, Gl::VERTEX_SHADER, vert_src)?;
    let Some(fs) = compile_shader(gl, Gl::FRAGMENT_SHADER, frag_src) else {
        gl.delete_shader(Some(&vs));
        return None;
    };
    let Some(program) = gl.create_program() else {
        gl.delete_shader(Some(&vs));
        gl.delete_shader(Some(&fs));
        return None;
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
        Some(program)
    } else {
        gl.delete_program(Some(&program));
        None
    }
}
