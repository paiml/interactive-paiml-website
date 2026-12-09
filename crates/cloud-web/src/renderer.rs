//! Multi-pass Pixar-style WebGL2 Cinema renderer for `cloud-web`.
//!
//! 5 ultra-lean GPU passes (zero external textures, zero FBOs):
//! - Pass 0: Dithered radial Obsidian studio cyclorama (`prog_backdrop`)
//! - Pass 1: Anti-aliased `fwidth()` radial-fading studio floor + concentric rings (`prog_floor`)
//! - Pass 2: Soft radial ambient-occlusion contact shadow discs (`prog_fx` alpha blend)
//! - Pass 3: Linear-space 3-point PBR-lite + Fresnel rim + depth mist + ACES filmic (`prog_lit`)
//! - Pass 4: Additive thick camera-aligned luminous conduit ribbons + emissive halos (`prog_fx`)

#![cfg(target_arch = "wasm32")]

use crate::geometry::{SceneGeometry, FLOATS_PER_VERTEX, FLOOR_Y};
use crate::math3d::{Mat4, Vec3};
use js_sys::Float32Array;
use wasm_bindgen::JsCast;
use web_sys::{
    HtmlCanvasElement, WebGl2RenderingContext as Gl, WebGlBuffer, WebGlContextAttributes,
    WebGlProgram, WebGlShader, WebGlUniformLocation, WebGlVertexArrayObject,
};

const BACKDROP_VERT: &str = r"#version 300 es
out vec2 v_uv;
void main() {
    vec2 pos[3] = vec2[3](vec2(-1.0, -1.0), vec2(3.0, -1.0), vec2(-1.0, 3.0));
    vec2 p = pos[gl_VertexID];
    v_uv = p * 0.5 + 0.5;
    gl_Position = vec4(p, 0.999, 1.0);
}
";

const BACKDROP_FRAG: &str = r"#version 300 es
precision highp float;
in vec2 v_uv;
out vec4 out_color;
void main() {
    vec2 p = (v_uv - vec2(0.5, 0.56)) * vec2(1.7778, 1.0);
    float r = length(p);
    vec3 center_pool = vec3(0.094, 0.086, 0.075);
    vec3 mid_ground  = vec3(0.039, 0.039, 0.039);
    vec3 corner_dark = vec3(0.020, 0.020, 0.022);
    vec3 col = mix(center_pool, mid_ground, smoothstep(0.0, 0.55, r));
    col = mix(col, corner_dark, smoothstep(0.55, 1.15, r));
    float noise = fract(sin(dot(gl_FragCoord.xy, vec2(12.9898, 78.233))) * 43758.5453);
    col += (noise - 0.5) / 255.0;
    out_color = vec4(col, 1.0);
}
";

const FLOOR_VERT: &str = r"#version 300 es
precision highp float;
uniform mat4 u_mvp;
uniform float u_floor_y;
out vec3 v_world_pos;
void main() {
    vec2 corners[6] = vec2[6](
        vec2(-14.0, -14.0), vec2(14.0, -14.0), vec2(14.0, 14.0),
        vec2(-14.0, -14.0), vec2(14.0, 14.0),  vec2(-14.0, 14.0)
    );
    vec2 xz = corners[gl_VertexID];
    vec3 world = vec3(xz.x, u_floor_y, xz.y);
    v_world_pos = world;
    gl_Position = u_mvp * vec4(world, 1.0);
}
";

const FLOOR_FRAG: &str = r"#version 300 es
precision highp float;
in vec3 v_world_pos;
out vec4 out_color;
void main() {
    vec2 xz = v_world_pos.xz;
    float dist = length(xz);
    float radial_fade = 1.0 - smoothstep(2.8, 8.8, dist);
    if (radial_fade <= 0.001) discard;

    vec2 coord = xz / 1.2;
    vec2 grid = abs(fract(coord - 0.5) - 0.5) / max(fwidth(coord), vec2(0.0001));
    float line = 1.0 - min(min(grid.x, grid.y), 1.0);

    float fw_d = max(fwidth(dist) * 1.8, 0.025);
    float ring_az  = 1.0 - smoothstep(0.0, fw_d, abs(dist - 2.45));
    float ring_tgt = 1.0 - smoothstep(0.0, fw_d, abs(dist - 3.37));
    float rings = max(ring_az, ring_tgt);

    vec3 grid_col = vec3(0.24, 0.22, 0.18);
    vec3 ring_col = vec3(0.65, 0.48, 0.14);
    float alpha = (line * 0.34 + rings * 0.30) * radial_fade;
    vec3 col = mix(grid_col, ring_col, clamp(rings, 0.0, 1.0));
    out_color = vec4(col, alpha);
}
";

const LIT_VERT: &str = r"#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec4 a_color;
layout(location = 3) in float a_emissive;
uniform mat4 u_mvp;
out vec3 v_world_pos;
out vec3 v_normal;
out vec4 v_color;
out float v_emissive;
void main() {
    v_world_pos = a_pos;
    v_normal = a_normal;
    v_color = a_color;
    v_emissive = a_emissive;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
";

const LIT_FRAG: &str = r"#version 300 es
precision highp float;
in vec3 v_world_pos;
in vec3 v_normal;
in vec4 v_color;
in float v_emissive;
uniform vec3 u_eye_pos;
uniform vec3 u_rim_tint;
out vec4 out_color;

vec3 aces_approx(vec3 x) {
    return clamp((x * (2.51 * x + 0.03)) / (x * (2.43 * x + 0.59) + 0.14), 0.0, 1.0);
}

void main() {
    vec3 N = normalize(v_normal);
    vec3 V = normalize(u_eye_pos - v_world_pos);
    vec3 albedo = pow(max(v_color.rgb, vec3(0.0)), vec3(2.2));

    vec3 L_key = normalize(vec3(0.55, 0.82, 0.42));
    vec3 C_key = vec3(1.08, 1.00, 0.90);
    float diff_key = max(dot(N, L_key), 0.0);
    vec3 H_key = normalize(L_key + V);
    float spec_key = pow(max(dot(N, H_key), 0.0), 42.0) * 0.38;

    vec3 L_fill = normalize(vec3(-0.65, 0.30, -0.45));
    vec3 C_fill = vec3(0.20, 0.28, 0.42);
    float diff_fill = max(dot(N, L_fill), 0.0);

    float hemi = 0.5 + 0.5 * N.y;
    vec3 ambient = mix(vec3(0.055, 0.048, 0.040), vec3(0.085, 0.095, 0.115), hemi);

    float fresnel = pow(1.0 - max(dot(N, V), 0.0), 3.0);
    float rim_mask = smoothstep(-0.2, 0.8, N.y + 0.4);
    vec3 rim = u_rim_tint * fresnel * rim_mask * 0.55;

    vec3 lit = albedo * (ambient + C_key * diff_key + C_fill * diff_fill)
             + C_key * spec_key
             + rim
             + albedo * (v_emissive * 1.35);

    float eye_dist = length(u_eye_pos - v_world_pos);
    float fog = smoothstep(13.5, 22.0, eye_dist) * 0.45;
    vec3 fog_col = vec3(0.012, 0.012, 0.012);
    lit = mix(lit, fog_col, fog);

    vec3 mapped = aces_approx(lit);
    out_color = vec4(pow(mapped, vec3(1.0 / 2.2)), v_color.a);
}
";

const FX_VERT: &str = r"#version 300 es
precision highp float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_uv;
layout(location = 2) in vec4 a_color;
layout(location = 3) in float a_mode;
uniform mat4 u_mvp;
out vec3 v_uv;
out vec4 v_color;
out float v_mode;
void main() {
    v_uv = a_uv;
    v_color = a_color;
    v_mode = a_mode;
    gl_Position = u_mvp * vec4(a_pos, 1.0);
}
";

const FX_FRAG: &str = r"#version 300 es
precision highp float;
in vec3 v_uv;
in vec4 v_color;
in float v_mode;
uniform float u_time;
out vec4 out_color;
void main() {
    if (v_mode < 0.5) {
        // Soft radial disc (used for both contact shadows and additive halo sprites)
        float r = length(v_uv.xy);
        float falloff = exp(-3.4 * r * r) * smoothstep(1.0, 0.65, r);
        if (falloff <= 0.002) discard;
        out_color = vec4(v_color.rgb, v_color.a * falloff);
    } else {
        // Camera-aligned luminous 3D conduit ribbon with directional light pulse
        float edge = 1.0 - smoothstep(0.15, 1.0, abs(v_uv.y));
        float speed = v_uv.z;
        float wave = 0.5 + 0.5 * sin((v_uv.x * 9.0 - u_time * speed * 3.8));
        float pulse = 0.52 + 0.48 * pow(wave, 3.0);
        float alpha = v_color.a * edge * pulse;
        if (alpha <= 0.003) discard;
        out_color = vec4(v_color.rgb * (0.95 + 0.45 * pulse), alpha);
    }
}
";

/// Multi-pass Pixar WebGL2 Cinema renderer.
pub struct WebGlRenderer {
    gl: Gl,
    prog_backdrop: WebGlProgram,
    prog_floor: WebGlProgram,
    floor_mvp_loc: WebGlUniformLocation,
    floor_y_loc: WebGlUniformLocation,
    prog_lit: WebGlProgram,
    lit_mvp_loc: WebGlUniformLocation,
    lit_eye_loc: WebGlUniformLocation,
    lit_rim_loc: WebGlUniformLocation,
    prog_fx: WebGlProgram,
    fx_mvp_loc: WebGlUniformLocation,
    fx_time_loc: WebGlUniformLocation,
    empty_vao: WebGlVertexArrayObject,
    vao: WebGlVertexArrayObject,
    vbo: WebGlBuffer,
}

impl WebGlRenderer {
    /// Initializes WebGL2 context and compiles all 4 cinema shader programs.
    pub fn new(canvas: &HtmlCanvasElement) -> Result<Self, String> {
        let attrs = WebGlContextAttributes::new();
        attrs.set_alpha(false);
        attrs.set_preserve_drawing_buffer(true);
        attrs.set_antialias(true);
        let gl: Gl = canvas
            .get_context_with_context_options("webgl2", &attrs)
            .map_err(|_| "webgl2 context request failed")?
            .ok_or("webgl2 not supported")?
            .dyn_into::<Gl>()
            .map_err(|_| "failed to cast webgl2 context")?;

        let prog_backdrop = build_program(&gl, BACKDROP_VERT, BACKDROP_FRAG)?;
        let prog_floor = build_program(&gl, FLOOR_VERT, FLOOR_FRAG)?;
        let prog_lit = build_program(&gl, LIT_VERT, LIT_FRAG)?;
        let prog_fx = build_program(&gl, FX_VERT, FX_FRAG)?;

        let floor_mvp_loc = uniform(&gl, &prog_floor, "u_mvp")?;
        let floor_y_loc = uniform(&gl, &prog_floor, "u_floor_y")?;
        let lit_mvp_loc = uniform(&gl, &prog_lit, "u_mvp")?;
        let lit_eye_loc = uniform(&gl, &prog_lit, "u_eye_pos")?;
        let lit_rim_loc = uniform(&gl, &prog_lit, "u_rim_tint")?;
        let fx_mvp_loc = uniform(&gl, &prog_fx, "u_mvp")?;
        let fx_time_loc = uniform(&gl, &prog_fx, "u_time")?;

        let empty_vao = gl.create_vertex_array().ok_or("create empty VAO failed")?;
        let vao = gl.create_vertex_array().ok_or("create VAO failed")?;
        let vbo = gl.create_buffer().ok_or("create VBO failed")?;

        gl.bind_vertex_array(Some(&vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&vbo));
        let stride = (FLOATS_PER_VERTEX * 4) as i32;
        gl.enable_vertex_attrib_array(0);
        gl.vertex_attrib_pointer_with_i32(0, 3, Gl::FLOAT, false, stride, 0);
        gl.enable_vertex_attrib_array(1);
        gl.vertex_attrib_pointer_with_i32(1, 3, Gl::FLOAT, false, stride, 12);
        gl.enable_vertex_attrib_array(2);
        gl.vertex_attrib_pointer_with_i32(2, 4, Gl::FLOAT, false, stride, 24);
        gl.enable_vertex_attrib_array(3);
        gl.vertex_attrib_pointer_with_i32(3, 1, Gl::FLOAT, false, stride, 40);
        gl.bind_vertex_array(None);

        Ok(Self {
            gl,
            prog_backdrop,
            prog_floor,
            floor_mvp_loc,
            floor_y_loc,
            prog_lit,
            lit_mvp_loc,
            lit_eye_loc,
            lit_rim_loc,
            prog_fx,
            fx_mvp_loc,
            fx_time_loc,
            empty_vao,
            vao,
            vbo,
        })
    }

    /// Renders all 5 Pixar Cinema passes cleanly onto `width x height`.
    #[allow(clippy::too_many_arguments)]
    pub fn render(
        &self,
        width: i32,
        height: i32,
        mvp: &Mat4,
        eye_pos: Vec3,
        rim_tint: [f32; 3],
        time_s: f32,
        geom: &SceneGeometry,
    ) {
        let gl = &self.gl;
        gl.viewport(0, 0, width, height);
        gl.depth_mask(true);
        gl.clear_color(0.039, 0.039, 0.039, 1.0);
        gl.clear(Gl::COLOR_BUFFER_BIT | Gl::DEPTH_BUFFER_BIT);

        // Pass 0: Dithered Obsidian Studio Cyclorama
        gl.disable(Gl::DEPTH_TEST);
        gl.depth_mask(false);
        gl.disable(Gl::BLEND);
        gl.disable(Gl::CULL_FACE);
        gl.use_program(Some(&self.prog_backdrop));
        gl.bind_vertex_array(Some(&self.empty_vao));
        gl.draw_arrays(Gl::TRIANGLES, 0, 3);

        // Pass 1: Anti-aliased fwidth() Radial-Fading Studio Floor
        gl.enable(Gl::DEPTH_TEST);
        gl.depth_mask(false);
        gl.enable(Gl::BLEND);
        gl.blend_func_separate(Gl::SRC_ALPHA, Gl::ONE_MINUS_SRC_ALPHA, Gl::ZERO, Gl::ONE);
        gl.use_program(Some(&self.prog_floor));
        gl.uniform_matrix4fv_with_f32_array(Some(&self.floor_mvp_loc), false, &mvp.m);
        gl.uniform1f(Some(&self.floor_y_loc), FLOOR_Y);
        gl.bind_vertex_array(Some(&self.empty_vao));
        gl.draw_arrays(Gl::TRIANGLES, 0, 6);

        // Bind geometry VAO/VBO for passes 2-4
        gl.bind_vertex_array(Some(&self.vao));
        gl.bind_buffer(Gl::ARRAY_BUFFER, Some(&self.vbo));

        // Pass 2: Soft Radial Contact Shadows on Floor
        if !geom.shadow_quads.is_empty() {
            gl.use_program(Some(&self.prog_fx));
            gl.uniform_matrix4fv_with_f32_array(Some(&self.fx_mvp_loc), false, &mvp.m);
            gl.uniform1f(Some(&self.fx_time_loc), time_s);
            self.draw_buffer(&geom.shadow_quads, Gl::TRIANGLES);
        }

        // Pass 3: Opaque Lit 3D Props (3-Point PBR-Lite + Fresnel Rim + ACES Filmic)
        if !geom.lit_triangles.is_empty() {
            gl.depth_mask(true);
            gl.disable(Gl::BLEND);
            gl.use_program(Some(&self.prog_lit));
            gl.uniform_matrix4fv_with_f32_array(Some(&self.lit_mvp_loc), false, &mvp.m);
            gl.uniform3f(Some(&self.lit_eye_loc), eye_pos.x, eye_pos.y, eye_pos.z);
            gl.uniform3f(
                Some(&self.lit_rim_loc),
                rim_tint[0],
                rim_tint[1],
                rim_tint[2],
            );
            self.draw_buffer(&geom.lit_triangles, Gl::TRIANGLES);
        }

        // Pass 4: Additive Luminous Conduit Ribbons & Emissive Halos
        if !geom.fx_quads.is_empty() {
            gl.depth_mask(false);
            gl.enable(Gl::BLEND);
            gl.blend_func_separate(Gl::SRC_ALPHA, Gl::ONE, Gl::ZERO, Gl::ONE);
            gl.use_program(Some(&self.prog_fx));
            gl.uniform_matrix4fv_with_f32_array(Some(&self.fx_mvp_loc), false, &mvp.m);
            gl.uniform1f(Some(&self.fx_time_loc), time_s);
            self.draw_buffer(&geom.fx_quads, Gl::TRIANGLES);
        }

        gl.depth_mask(true);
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

fn uniform(gl: &Gl, prog: &WebGlProgram, name: &str) -> Result<WebGlUniformLocation, String> {
    gl.get_uniform_location(prog, name)
        .ok_or_else(|| format!("missing uniform {name}"))
}

fn build_program(gl: &Gl, vert_src: &str, frag_src: &str) -> Result<WebGlProgram, String> {
    let vert = compile_shader(gl, Gl::VERTEX_SHADER, vert_src)?;
    let frag = match compile_shader(gl, Gl::FRAGMENT_SHADER, frag_src) {
        Ok(s) => s,
        Err(err) => {
            gl.delete_shader(Some(&vert));
            return Err(err);
        }
    };
    let prog = link_program(gl, &vert, &frag);
    gl.delete_shader(Some(&vert));
    gl.delete_shader(Some(&frag));
    prog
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
        self.gl.delete_vertex_array(Some(&self.empty_vao));
        self.gl.delete_program(Some(&self.prog_fx));
        self.gl.delete_program(Some(&self.prog_lit));
        self.gl.delete_program(Some(&self.prog_floor));
        self.gl.delete_program(Some(&self.prog_backdrop));
    }
}
