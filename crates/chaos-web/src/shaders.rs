//! Minimal GLSL ES 3.00 shaders for `chaos-web` 3D WebGL2 orbital and dynamical scenes.

/// Vertex shader transforming `[x, y, z, r, g, b, a]` vertices by `u_vp`.
pub const VERTEX_SHADER: &str = r"#version 300 es
precision mediump float;
layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_col;
uniform mat4 u_vp;
uniform float u_point_size;
out vec4 v_col;
void main() {
    gl_Position = u_vp * vec4(a_pos, 1.0);
    gl_PointSize = u_point_size;
    v_col = a_col;
}
";

/// Fragment shader rendering crisp solid lines/triangles or circular glowing points.
pub const FRAGMENT_SHADER: &str = r"#version 300 es
precision mediump float;
uniform float u_point_mode;
in vec4 v_col;
out vec4 frag_col;
void main() {
    if (u_point_mode > 0.5) {
        vec2 c = gl_PointCoord * 2.0 - 1.0;
        float r2 = dot(c, c);
        if (r2 > 1.0) discard;
        float a = smoothstep(1.0, 0.15, r2) * v_col.a;
        frag_col = vec4(v_col.rgb, a);
    } else {
        frag_col = v_col;
    }
}
";
