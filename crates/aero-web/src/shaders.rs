//! Compact GLSL ES 3.00 shaders for unified WebGL2 3D primitives (triangles, lines, glowing points).

/// Vertex shader transforming colored 3D vertices by `u_vp`.
pub const VERTEX_SHADER: &str = r"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec4 a_color;

uniform mat4 u_vp;
uniform float u_point_size;

out vec4 v_color;

void main() {
    gl_Position = u_vp * vec4(a_pos, 1.0);
    gl_PointSize = u_point_size;
    v_color = a_color;
}
";

/// Fragment shader rendering crisp solid/alpha geometry and radial-glow points.
pub const FRAGMENT_SHADER: &str = r"#version 300 es
precision highp float;

in vec4 v_color;
uniform float u_point_mode;

out vec4 frag_color;

void main() {
    if (u_point_mode > 0.5) {
        vec2 d = gl_PointCoord - vec2(0.5);
        float r2 = dot(d, d);
        if (r2 > 0.25) {
            discard;
        }
        float glow = exp(-r2 * 14.0);
        frag_color = vec4(v_color.rgb * (0.65 + 0.65 * glow), v_color.a * glow);
    } else {
        frag_color = v_color;
    }
}
";
