//! Minimal WebGL2 renderer for the 3D AWS Load Balancer scene.

#![cfg(target_arch = "wasm32")]

use crate::geometry::{SceneGeometry, FLOATS_PER_VERTEX};
use crate::math3d::Mat4;
use js_sys::Float32Array;
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlContextAttributes,
    WebGlProgram, WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

const VERTEX_SHADER_SRC: &str = r"#version 300 es
precision mediump float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_color;
uniform mat4 u_mvp;
out vec4 v_color;
void main() {
    gl_Position = u_mvp * vec4(a_pos, 1.0);
    v_color = a_color;
}
";

const FRAGMENT_SHADER_SRC: &str = r"#version 300 es
precision mediump float;
in vec4 v_color;
out vec4 out_color;
void main() {
    out_color = v_color;
}
";

/// WebGL2 pipeline holding shader program, VAO, and dynamic VBO.
pub struct WebGlRenderer {
    gl: Gl,
    program: WebGlProgram,
    mvp_loc: WebGlUniformLocation,
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
}

impl WebGlRenderer {
    /// Initializes WebGL2 context and compiles shaders for `canvas`.
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let attrs = WebGlContextAttributes::new();
        attrs.set_preserve_drawing_buffer(true);
        let gl: Gl = canvas
            .get_context_with_context_options("webgl2", &attrs)
            .map_err(|_| "webgl2 context request failed")?
            .ok_or("webgl2 not supported")?
            .dyn_into::<Gl>()
            .map_err(|_| "failed to cast webgl2 context")?;

        let vert = compile_shader(&gl, Gl::VERTEX_SHADER, VERTEX_SHADER_SRC)?;
        let frag = match compile_shader(&gl, Gl::FRAGMENT_SHADER, FRAGMENT_SHADER_SRC) {
            Ok(shader) => shader,
            Err(err) => {
                gl.delete_shader(Some(&vert));
                return Err(err);
            }
        };
        let program_res = link_program(&gl, &vert, &frag);
        gl.delete_shader(Some(&vert));
        gl.delete_shader(Some(&frag));
        let program = program_res?;

        let mvp_loc = match gl.get_uniform_location(&program, "u_mvp") {
            Some(loc) => loc,
            None => {
                gl.delete_program(Some(&program));
                return Err("missing u_mvp uniform".into());
            }
        };

        let vao = match gl.create_vertex_array() {
            Some(v) => v,
            None => {
                gl.delete_program(Some(&program));
                return Err("failed to create VAO".into());
            }
        };
        let vbo = match gl.create_buffer() {
            Some(b) => b,
            None => {
                gl.delete_vertex_array(Some(&vao));
                gl.delete_program(Some(&program));
                return Err("failed to create VBO".into());
            }
        };

        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));

        let stride = (FLOATS_PER_VERTEX * 4) as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 3, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 4, Gl::FLOAT, false, stride, 12);
        gl.bind_vertex_array(None);

        gl.enable(Gl::DEPTH_TEST);
        gl.enable(Gl::BLEND);
        gl.blend_func(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA);

        Ok(Self {
            gl,
            program,
            mvp_loc,
            vao,
            vbo,
        })
    }

    /// Renders `geom` using `mvp` onto the current viewport.
    pub fn render(&self, width: i32, height: i32, mvp: &Mat4, geom: &SceneGeometry) {
        let gl = &self.gl;
        gl.viewport(0, 0, width, height);
        // Obsidian #0a0a0a clear background.
        gl.clear_color(0.039, 0.039, 0.039, 1.0);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);

        gl.use_program(Some(&self.program));
        gl.uniform_matrix4fv_with_f32_array(Some(&self.mvp_loc), false, &mvp.m);
        gl.bind_vertex_array(Some(&self.vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.vbo));

        if !geom.lines.is_empty() {
            self.draw_buffer(&geom.lines, Gl::LINES);
        }
        if !geom.triangles.is_empty() {
            self.draw_buffer(&geom.triangles, Gl::TRIANGLES);
        }

        gl.bind_vertex_array(None);
    }

    fn draw_buffer(&self, data: &[f32], mode: u32) {
        let count = (data.len() / FLOATS_PER_VERTEX) as i32;
        if count == 0 {
            return;
        }
        // SAFETY: `view` does not outlive `data` and no WASM allocations occur before upload.
        unsafe {
            let view = Float32Array::view(data);
            self.gl
                .buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &view, Gl::DYNAMIC_DRAW);
        }
        self.gl.draw_arrays(mode, 0, count);
    }
}

fn compile_shader(gl: &Gl, kind: u32, src: &str) -> Result<WebGlShader, String> {
    let shader = gl.create_shader(kind).ok_or("create_shader failed")?;
    gl.shader_source(&shader, src);
    gl.compile_shader(&shader);
    let ok = gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false);
    if ok {
        Ok(shader)
    } else {
        let log = gl
            .get_shader_info_log(&shader)
            .unwrap_or_else(|| "shader compile error".into());
        gl.delete_shader(Some(&shader));
        Err(log)
    }
}

fn link_program(gl: &Gl, vert: &WebGlShader, frag: &WebGlShader) -> Result<WebGlProgram, String> {
    let program = gl.create_program().ok_or("create_program failed")?;
    gl.attach_shader(&program, vert);
    gl.attach_shader(&program, frag);
    gl.link_program(&program);
    let ok = gl
        .get_program_parameter(&program, Gl::LINK_STATUS)
        .as_bool()
        .unwrap_or(false);
    if ok {
        Ok(program)
    } else {
        let log = gl
            .get_program_info_log(&program)
            .unwrap_or_else(|| "program link error".into());
        gl.delete_program(Some(&program));
        Err(log)
    }
}

impl Drop for WebGlRenderer {
    fn drop(&mut self) {
        self.gl.delete_buffer(Some(&self.vbo));
        self.gl.delete_vertex_array(Some(&self.vao));
        self.gl.delete_program(Some(&self.program));
    }
}
