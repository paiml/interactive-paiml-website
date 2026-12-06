//! Minimalist GLSL ES 3.00 shaders for shared WebGL2 phosphor-vector wireframe rendering.

/// Vertex shader consuming pre-clipped clip-space coordinates and RGBA vertex colors.
pub const VERTEX_SHADER: &str = r"#version 300 es
precision highp float;

layout(location = 0) in vec4 a_pos;
layout(location = 1) in vec4 a_color;

uniform float u_point_size;

out vec4 v_color;

void main() {
    gl_Position = a_pos;
    gl_PointSize = u_point_size;
    v_color = a_color;
}
";

/// Fragment shader rendering crisp wireframe lines/glow quads and radial phosphor points.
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
        float glow = exp(-r2 * 12.0);
        frag_color = vec4(v_color.rgb * (0.7 + 0.6 * glow), v_color.a * glow);
    } else {
        frag_color = v_color;
    }
}
";
