//! WebGL2 renderer for 3D glowing DAG nodes, packet pulses, and edge ribbons (`wasm32` only).

use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlContextAttributes,
    WebGlProgram, WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

use crate::dag::{
    capped_dpr, generate_uv_sphere, AgentsController, INSTANCE_FLOATS, RIBBON_VERTEX_FLOATS,
    SPHERE_VERTEX_FLOATS,
};
use crate::shaders::{
    NODE_FRAGMENT_SHADER, NODE_VERTEX_SHADER, RIBBON_FRAGMENT_SHADER, RIBBON_VERTEX_SHADER,
};

/// WebGL2 renderer owning compiled programs, VAOs, and dynamic buffers.
pub struct WebGl2Renderer {
    gl: Gl,
    node_program: WebGlProgram,
    node_vao: WebGlVertexArrayObject,
    node_inst_vbo: WebGlBuffer,
    sphere_index_count: i32,
    u_node_vp: Option<WebGlUniformLocation>,
    u_node_eye: Option<WebGlUniformLocation>,
    ribbon_program: WebGlProgram,
    ribbon_vao: WebGlVertexArrayObject,
    ribbon_buf: WebGlBuffer,
    u_ribbon_vp: Option<WebGlUniformLocation>,
}

impl WebGl2Renderer {
    /// Acquire WebGL2 context (with antialias) and initialize shaders/VAOs.
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let attrs = WebGlContextAttributes::new();
        attrs.set_preserve_drawing_buffer(true);
        let context = canvas
            .get_context_with_context_options("webgl2", &attrs)
            .map_err(|e| format!("getContext('webgl2') threw: {e:?}"))?
            .ok_or_else(|| "WebGL2 context unavailable".to_string())?;
        let gl = context
            .dyn_into::<Gl>()
            .map_err(|_| "context is not WebGl2RenderingContext".to_string())?;

        if gl.is_context_lost() {
            return Err("WebGL2 context is already lost".to_string());
        }

        let node_program = link_program(&gl, NODE_VERTEX_SHADER, NODE_FRAGMENT_SHADER)?;
        let ribbon_program = link_program(&gl, RIBBON_VERTEX_SHADER, RIBBON_FRAGMENT_SHADER)?;

        let u_node_vp = gl.get_uniform_location(&node_program, "u_view_proj");
        let u_node_eye = gl.get_uniform_location(&node_program, "u_eye_pos");
        let u_ribbon_vp = gl.get_uniform_location(&ribbon_program, "u_view_proj");

        let (node_vao, node_inst_vbo, sphere_index_count) = build_sphere_vao(&gl)?;
        let (ribbon_vao, ribbon_buf) = build_ribbon_vao(&gl)?;

        gl.enable(Gl::DEPTH_TEST);
        gl.depth_func(Gl::LEQUAL);

        Ok(Self {
            gl,
            node_program,
            node_vao,
            node_inst_vbo,
            sphere_index_count,
            u_node_vp,
            u_node_eye,
            ribbon_program,
            ribbon_vao,
            ribbon_buf,
            u_ribbon_vp,
        })
    }

    fn sync_viewport(&self, canvas: &HtmlCanvasElement, dpr: f64) -> f32 {
        let scale = capped_dpr(dpr);
        let rect = canvas.get_bounding_client_rect();
        let w = (rect.width().max(1.0) * scale).round().max(1.0) as u32;
        let h = (rect.height().max(1.0) * scale).round().max(1.0) as u32;
        if canvas.width() != w {
            canvas.set_width(w);
        }
        if canvas.height() != h {
            canvas.set_height(h);
        }
        self.gl.viewport(0, 0, w as i32, h as i32);
        (w as f32) / (h as f32)
    }

    /// Render opaque 3D nodes & pulses first, then translucent directed edge ribbons.
    pub fn render(&self, canvas: &HtmlCanvasElement, dpr: f64, ctrl: &AgentsController) {
        if self.gl.is_context_lost() {
            return;
        }
        let aspect = self.sync_viewport(canvas, dpr);
        let vp = ctrl.camera().view_proj_matrix(aspect);
        let eye = ctrl.camera().eye_position();

        // Obsidian #0a0a0a ground.
        self.gl.clear_color(0.039, 0.039, 0.039, 1.0);
        self.gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);

        // 1. Opaque instanced nodes & packet pulses.
        let instances = ctrl.build_instances();
        let count = (instances.len() / INSTANCE_FLOATS) as i32;
        if count > 0 {
            self.gl.depth_mask(true);
            self.gl.disable(Gl::BLEND);
            self.gl.use_program(Some(&self.node_program));
            self.gl
                .uniform_matrix4fv_with_f32_array(self.u_node_vp.as_ref(), false, &vp);
            self.gl
                .uniform3f(self.u_node_eye.as_ref(), eye[0], eye[1], eye[2]);
            self.gl.bind_vertex_array(Some(&self.node_vao));
            self.gl
                .bind_buffer(Gl::ARRAY_BUFFER, Some(&self.node_inst_vbo));
            let arr = js_sys::Float32Array::from(instances.as_slice());
            self.gl
                .buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &arr, Gl::DYNAMIC_DRAW);
            self.gl.draw_elements_instanced_with_i32(
                Gl::TRIANGLES,
                self.sphere_index_count,
                Gl::UNSIGNED_SHORT,
                0,
                count,
            );
            self.gl.bind_vertex_array(None);
        }

        // 2. Translucent directed edge ribbons.
        let edges = ctrl.build_edges();
        if edges.vertex_count() > 0 {
            self.gl.depth_mask(false);
            self.gl.enable(Gl::BLEND);
            self.gl.blend_func_separate(
                Gl::SRC_ALPHA,
                Gl::ONE_MINUS_SRC_ALPHA,
                Gl::ONE,
                Gl::ONE_MINUS_SRC_ALPHA,
            );
            self.gl.use_program(Some(&self.ribbon_program));
            self.gl
                .uniform_matrix4fv_with_f32_array(self.u_ribbon_vp.as_ref(), false, &vp);
            self.gl.bind_vertex_array(Some(&self.ribbon_vao));
            self.gl
                .bind_buffer(Gl::ARRAY_BUFFER, Some(&self.ribbon_buf));
            let arr = js_sys::Float32Array::from(edges.vertices.as_slice());
            self.gl
                .buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &arr, Gl::DYNAMIC_DRAW);
            self.gl
                .draw_arrays(Gl::TRIANGLES, 0, edges.vertex_count() as i32);
            self.gl.depth_mask(true);
            self.gl.bind_vertex_array(None);
        }
    }
}

fn build_sphere_vao(gl: &Gl) -> Result<(WebGlVertexArrayObject, WebGlBuffer, i32), String> {
    let mesh = generate_uv_sphere(14, 22);
    let vao = gl
        .create_vertex_array()
        .ok_or_else(|| "create sphere VAO failed".to_string())?;
    gl.bind_vertex_array(Some(&vao));

    let vbo = gl
        .create_buffer()
        .ok_or_else(|| "create sphere VBO failed".to_string())?;
    gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
    let v_arr = js_sys::Float32Array::from(mesh.vertices.as_slice());
    gl.buffer_data_with_array_buffer_view(Gl::ARRAY_BUFFER, &v_arr, Gl::STATIC_DRAW);

    let ebo = gl
        .create_buffer()
        .ok_or_else(|| "create sphere EBO failed".to_string())?;
    gl.bind_buffer(Gl::ELEMENT_ARRAY_BUFFER, Some(&ebo));
    let i_arr = js_sys::Uint16Array::from(mesh.indices.as_slice());
    gl.buffer_data_with_array_buffer_view(Gl::ELEMENT_ARRAY_BUFFER, &i_arr, Gl::STATIC_DRAW);

    let v_stride = (SPHERE_VERTEX_FLOATS * std::mem::size_of::<f32>()) as i32;
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_with_i32(0, 3, Gl::FLOAT, false, v_stride, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_with_i32(
        1,
        3,
        Gl::FLOAT,
        false,
        v_stride,
        3 * std::mem::size_of::<f32>() as i32,
    );

    let inst_vbo = gl
        .create_buffer()
        .ok_or_else(|| "create instance VBO failed".to_string())?;
    gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&inst_vbo));
    let i_stride = (INSTANCE_FLOATS * std::mem::size_of::<f32>()) as i32;
    gl.enable_vertex_attrib_array(2);
    gl.vertex_attrib_pointer_with_i32(2, 3, Gl::FLOAT, false, i_stride, 0);
    gl.vertex_attrib_divisor(2, 1);
    gl.enable_vertex_attrib_array(3);
    gl.vertex_attrib_pointer_with_i32(
        3,
        1,
        Gl::FLOAT,
        false,
        i_stride,
        3 * std::mem::size_of::<f32>() as i32,
    );
    gl.vertex_attrib_divisor(3, 1);
    gl.enable_vertex_attrib_array(4);
    gl.vertex_attrib_pointer_with_i32(
        4,
        4,
        Gl::FLOAT,
        false,
        i_stride,
        4 * std::mem::size_of::<f32>() as i32,
    );
    gl.vertex_attrib_divisor(4, 1);
    gl.bind_vertex_array(None);

    Ok((vao, inst_vbo, mesh.indices.len() as i32))
}

fn build_ribbon_vao(gl: &Gl) -> Result<(WebGlVertexArrayObject, WebGlBuffer), String> {
    let vao = gl
        .create_vertex_array()
        .ok_or_else(|| "create ribbon VAO failed".to_string())?;
    gl.bind_vertex_array(Some(&vao));
    let vbo = gl
        .create_buffer()
        .ok_or_else(|| "create ribbon VBO failed".to_string())?;
    gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
    let stride = (RIBBON_VERTEX_FLOATS * std::mem::size_of::<f32>()) as i32;
    gl.enable_vertex_attrib_array(0);
    gl.vertex_attrib_pointer_with_i32(0, 3, Gl::FLOAT, false, stride, 0);
    gl.enable_vertex_attrib_array(1);
    gl.vertex_attrib_pointer_with_i32(
        1,
        4,
        Gl::FLOAT,
        false,
        stride,
        3 * std::mem::size_of::<f32>() as i32,
    );
    gl.bind_vertex_array(None);
    Ok((vao, vbo))
}

fn compile_shader(gl: &Gl, kind: u32, src: &str) -> Result<WebGlShader, String> {
    let shader = gl
        .create_shader(kind)
        .ok_or_else(|| "create_shader failed".to_string())?;
    gl.shader_source(&shader, src);
    gl.compile_shader(&shader);
    if gl
        .get_shader_parameter(&shader, Gl::COMPILE_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(shader)
    } else {
        let log = gl.get_shader_info_log(&shader).unwrap_or_default();
        gl.delete_shader(Some(&shader));
        Err(format!("shader compile failed: {log}"))
    }
}

fn link_program(gl: &Gl, vsrc: &str, fsrc: &str) -> Result<WebGlProgram, String> {
    let vs = compile_shader(gl, Gl::VERTEX_SHADER, vsrc)?;
    let fs = match compile_shader(gl, Gl::FRAGMENT_SHADER, fsrc) {
        Ok(shader) => shader,
        Err(err) => {
            gl.delete_shader(Some(&vs));
            return Err(err);
        }
    };
    let Some(prog) = gl.create_program() else {
        gl.delete_shader(Some(&vs));
        gl.delete_shader(Some(&fs));
        return Err("create_program failed".to_string());
    };
    gl.attach_shader(&prog, &vs);
    gl.attach_shader(&prog, &fs);
    gl.link_program(&prog);
    gl.delete_shader(Some(&vs));
    gl.delete_shader(Some(&fs));
    if gl
        .get_program_parameter(&prog, Gl::LINK_STATUS)
        .as_bool()
        .unwrap_or(false)
    {
        Ok(prog)
    } else {
        let log = gl.get_program_info_log(&prog).unwrap_or_default();
        gl.delete_program(Some(&prog));
        Err(format!("program link failed: {log}"))
    }
}
