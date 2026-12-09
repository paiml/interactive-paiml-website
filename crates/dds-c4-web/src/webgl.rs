//! Lit 4-pass WebGL2 renderer for `dds-c4-web` (`wasm32` only).
//!
//! Renders solid PBR-inspired lit meshes (`depth_mask(true)`), translucent glass volumes,
//! luminous architectural lines, and radial bokeh particles, with `preserveDrawingBuffer: true`
//! and full `alpha=1` transparent background support for `SIM-BRIDGE-001`.

use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlContextAttributes,
    WebGlProgram, WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

use crate::math3d::{bounded_canvas_dims, Camera3D, SceneBatch, OBSIDIAN, VERTEX_FLOATS};
use crate::shaders::{FRAGMENT_SHADER, VERTEX_SHADER};

/// WebGL2 lit renderer owning one unified ES 3.00 program, VAO, and dynamic VBO.
pub struct WebGl2Renderer {
    gl: Gl,
    program: WebGlProgram,
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
    u_vp: Option<WebGlUniformLocation>,
    u_eye: Option<WebGlUniformLocation>,
    u_point_size: Option<WebGlUniformLocation>,
    u_mode: Option<WebGlUniformLocation>,
    u_alpha_mode: Option<WebGlUniformLocation>,
    alpha_mode: bool,
    override_size: Option<(u32, u32)>,
}

impl WebGl2Renderer {
    /// Acquire a WebGL2 context (`preserveDrawingBuffer: true`, `antialias: true`, `alpha: alpha_mode`).
    pub fn new(canvas: &HtmlCanvasElement, alpha_mode: bool) -> Result<Self, String> {
        let attrs = WebGlContextAttributes::new();
        attrs.set_preserve_drawing_buffer(true);
        attrs.set_antialias(true);
        attrs.set_alpha(alpha_mode);
        attrs.set_depth(true);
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
        let u_vp = gl.get_uniform_location(&program, "u_vp");
        let u_eye = gl.get_uniform_location(&program, "u_eye");
        let u_point_size = gl.get_uniform_location(&program, "u_point_size");
        let u_mode = gl.get_uniform_location(&program, "u_mode");
        let u_alpha_mode = gl.get_uniform_location(&program, "u_alpha_mode");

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
        gl.vertex_attrib_pointer_with_i32(0, 3, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 3, Gl::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_with_i32(2, 4, Gl::FLOAT, false, stride, 24);
        gl.bind_vertex_array(None);

        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LEQUAL);
        gl.enable(Gl::BLEND);

        Ok(Self {
            gl,
            program,
            vao,
            vbo,
            u_vp,
            u_eye,
            u_point_size,
            u_mode,
            u_alpha_mode,
            alpha_mode,
            override_size: None,
        })
    }

    /// Override physical backing-store resolution (`0` restores responsive sizing).
    pub fn set_override_size(&mut self, width: u32, height: u32) {
        self.override_size = if width > 0 && height > 0 {
            Some((width, height))
        } else {
            None
        };
    }

    fn sync_viewport(&self, canvas: &HtmlCanvasElement, dpr: f64) -> (f32, f32) {
        let (w, h, scale) = if let Some((ow, oh)) = self.override_size {
            let cw = ow.clamp(1, 4096);
            let ch = oh.clamp(1, 4096);
            (cw, ch, (f64::from(cw) / 960.0).clamp(1.0, 2.0))
        } else {
            let rect = canvas.get_bounding_client_rect();
            bounded_canvas_dims(rect.width(), rect.height(), dpr)
        };
        if canvas.width() != w {
            canvas.set_width(w);
        }
        if canvas.height() != h {
            canvas.set_height(h);
        }
        self.gl.viewport(0, 0, w as i32, h as i32);
        ((w as f32) / (h.max(1) as f32), scale as f32)
    }

    fn set_standard_blend(&self) {
        self.gl.blend_func_separate(
            Gl::SRC_ALPHA,
            Gl::ONE_MINUS_SRC_ALPHA,
            Gl::ONE,
            Gl::ONE_MINUS_SRC_ALPHA,
        );
    }

    fn set_glow_blend(&self) {
        self.gl
            .blend_func_separate(Gl::SRC_ALPHA, Gl::ONE, Gl::ONE, Gl::ONE_MINUS_SRC_ALPHA);
    }

    /// Execute the 4-pass lit WebGL2 render.
    pub fn render(
        &self,
        canvas: &HtmlCanvasElement,
        dpr: f64,
        camera: &Camera3D,
        batch: &SceneBatch,
    ) -> bool {
        if self.gl.is_context_lost() {
            return false;
        }
        let (aspect, scale) = self.sync_viewport(canvas, dpr);
        let vp = camera.view_proj_matrix(aspect);
        let eye = camera.eye_position();

        if self.alpha_mode {
            self.gl.clear_color(0.0, 0.0, 0.0, 0.0);
        } else {
            self.gl
                .clear_color(OBSIDIAN[0], OBSIDIAN[1], OBSIDIAN[2], 1.0);
        }
        self.gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);

        self.gl.use_program(Some(&self.program));
        self.gl
            .uniform_matrix4fv_with_f32_array(self.u_vp.as_ref(), false, &vp);
        self.gl.uniform3f(self.u_eye.as_ref(), eye.x, eye.y, eye.z);
        self.gl.uniform1f(
            self.u_alpha_mode.as_ref(),
            if self.alpha_mode { 1.0 } else { 0.0 },
        );
        self.gl.bind_vertex_array(Some(&self.vao));
        self.gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.vbo));

        self.set_standard_blend();
        self.draw_slice(&batch.solid_tris, Gl::TRIANGLES, 1.0, 0.0, true);
        self.draw_slice(&batch.glass_tris, Gl::TRIANGLES, 1.0, 0.0, false);
        self.draw_slice(&batch.lines, Gl::LINES, 1.0, 1.0, false);

        self.set_glow_blend();
        self.draw_slice(
            &batch.points,
            Gl::POINTS,
            (batch.point_size * scale).clamp(3.0, 32.0),
            2.0,
            false,
        );

        self.gl.depth_mask(true);
        self.gl.bind_vertex_array(None);
        true
    }

    fn draw_slice(
        &self,
        data: &[f32],
        mode: u32,
        point_size: f32,
        shader_mode: f32,
        depth_write: bool,
    ) {
        let verts = (data.len() / VERTEX_FLOATS) as i32;
        if verts <= 0 {
            return;
        }
        self.gl.depth_mask(depth_write);
        self.gl.uniform1f(self.u_point_size.as_ref(), point_size);
        self.gl.uniform1f(self.u_mode.as_ref(), shader_mode);
        let arr = js_sys::Float32Array::from(data);
        self.gl
            .buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &arr, Gl::DYNAMIC_DRAW);
        self.gl.draw_arrays(mode, 0, verts);
    }
}

impl Drop for WebGl2Renderer {
    fn drop(&mut self) {
        if !self.gl.is_context_lost() {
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
    let ok = gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false);
    if ok {
        Ok(shader)
    } else {
        let log = gl.get_shader_info_log(&shader).unwrap_or_default();
        gl.delete_shader(Some(&shader));
        let mut msg = String::from("shader compile failed: ");
        msg.push_str(&log);
        Err(msg)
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

    let ok = gl
        .get_program_parameter(&program, Gl::LINK_STATUS)
        .as_bool()
        .unwrap_or(false);
    if ok {
        Ok(program)
    } else {
        let log = gl.get_program_info_log(&program).unwrap_or_default();
        gl.delete_program(Some(&program));
        let mut msg = String::from("program link failed: ");
        msg.push_str(&log);
        Err(msg)
    }
}
