//! Shared minimalist WebGL2 wireframe shader/line-batch renderer (`wasm32` only).
//! Zero 3D LUTs, zero `RGBA16F` FBOs; guards context loss cleanly without `gl.delete_*` on lost contexts.

use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlContextAttributes,
    WebGlProgram, WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

use crate::math3d::{bounded_canvas_dims, Palette, SceneBatch, VERTEX_FLOATS};
use crate::shaders::{FRAGMENT_SHADER, VERTEX_SHADER};

/// Minimalist shared WebGL2 wireframe renderer.
pub struct WebGl2Renderer {
    gl: Gl,
    program: WebGlProgram,
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
    u_point_size: Option<WebGlUniformLocation>,
    u_point_mode: Option<WebGlUniformLocation>,
    context_lost: bool,
}

impl WebGl2Renderer {
    /// Acquire a WebGL2 context and compile/link the unified wireframe shader program.
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let attrs = WebGlContextAttributes::new();
        attrs.set_preserve_drawing_buffer(true);
        let ctx = canvas
            .get_context_with_context_options("webgl2", &attrs)
            .map_err(|_| "getContext('webgl2') failed".to_string())?
            .ok_or_else(|| "WebGL2 context unavailable".to_string())?;
        let gl = ctx
            .dyn_into::<Gl>()
            .map_err(|_| "context is not WebGl2RenderingContext".to_string())?;

        if gl.is_context_lost() {
            return Err("WebGL2 context lost".to_string());
        }

        let program = link_program(&gl, VERTEX_SHADER, FRAGMENT_SHADER)?;
        let u_point_size = gl.get_uniform_location(&program, "u_point_size");
        let u_point_mode = gl.get_uniform_location(&program, "u_point_mode");

        let Some(vao) = gl.create_vertex_array() else {
            gl.delete_program(Some(&program));
            return Err("create_vertex_array failed".to_string());
        };
        let Some(vbo) = gl.create_buffer() else {
            gl.delete_vertex_array(Some(&vao));
            gl.delete_program(Some(&program));
            return Err("create_buffer failed".to_string());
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
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE);

        Ok(Self {
            gl,
            program,
            vao,
            vbo,
            u_point_size,
            u_point_mode,
            context_lost: false,
        })
    }

    /// Flag context loss so `Drop` skips `gl.delete_*`.
    pub fn mark_context_lost(&mut self) {
        self.context_lost = true;
    }

    /// Resize physical `HiDPI` backing store to bounded canvas dimensions and return `(aspect, dpr_scale)`.
    pub fn sync_viewport(&self, canvas: &HtmlCanvasElement, dpr: f64) -> (f32, f32) {
        let rect = canvas.get_bounding_client_rect();
        let (w, h, scale) = bounded_canvas_dims(rect.width(), rect.height(), dpr);
        if canvas.width() != w {
            canvas.set_width(w);
        }
        if canvas.height() != h {
            canvas.set_height(h);
        }
        self.gl.viewport(0, 0, w as i32, h as i32);
        ((w as f32) / (h.max(1) as f32), scale as f32)
    }

    /// Clear background using resolved CSS palette and draw phosphor glow halos, vector lines, and points.
    pub fn render(&self, palette: &Palette, scale: f32, batch: &SceneBatch) -> bool {
        if self.context_lost || self.gl.is_context_lost() {
            return false;
        }

        self.gl
            .clear_color(palette.bg[0], palette.bg[1], palette.bg[2], 1.0);
        self.gl.clear(Gl::COLOR_BUFFER_BIT);

        self.gl.use_program(Some(&self.program));
        self.gl.bind_vertex_array(Some(&self.vao));
        self.gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.vbo));

        self.draw_slice(&batch.triangles, Gl::TRIANGLES, 1.0, 0.0);
        self.draw_slice(&batch.lines, Gl::LINES, 1.0, 0.0);
        self.draw_slice(
            &batch.points,
            Gl::POINTS,
            (batch.point_size * scale).clamp(2.0, 20.0),
            1.0,
        );

        self.gl.bind_vertex_array(None);
        true
    }

    fn draw_slice(&self, data: &[f32], mode: u32, point_size: f32, point_mode: f32) {
        let verts = (data.len() / VERTEX_FLOATS) as i32;
        if verts <= 0 {
            return;
        }
        self.gl.uniform1f(self.u_point_size.as_ref(), point_size);
        self.gl.uniform1f(self.u_point_mode.as_ref(), point_mode);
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

fn compile_shader(gl: &Gl, kind: u32, source: &str) -> Result<WebGlShader, String> {
    let shader = gl
        .create_shader(kind)
        .ok_or_else(|| "create_shader failed".to_string())?;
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
        Err("shader compile failed".to_string())
    }
}

fn link_program(gl: &Gl, vert_src: &str, frag_src: &str) -> Result<WebGlProgram, String> {
    let vs = compile_shader(gl, Gl::VERTEX_SHADER, vert_src)?;
    let fs = match compile_shader(gl, Gl::FRAGMENT_SHADER, frag_src) {
        Ok(s) => s,
        Err(e) => {
            gl.delete_shader(Some(&vs));
            return Err(e);
        }
    };
    let Some(program) = gl.create_program() else {
        gl.delete_shader(Some(&vs));
        gl.delete_shader(Some(&fs));
        return Err("create_program failed".to_string());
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
        Err("program link failed".to_string())
    }
}
