//! Minimalist GLSL ES 3.00 shaders for clip-space opaque prepass and wireframe rendering.

/// Vertex shader consuming pre-clipped 4D clip-space coordinates and RGBA vertex colors.
pub const VERTEX_SHADER: &str = r"#version 300 es
precision highp float;

layout(location = 0) in vec4 a_pos;
layout(location = 1) in vec4 a_color;

out vec4 v_color;

void main() {
    gl_Position = a_pos;
    v_color = a_color;
}
";

/// Fragment shader outputting interpolated vertex colors.
pub const FRAGMENT_SHADER: &str = r"#version 300 es
precision highp float;

in vec4 v_color;
out vec4 frag_color;

void main() {
    frag_color = v_color;
}
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shaders_are_valid_es300_sources() {
        assert!(VERTEX_SHADER.starts_with("#version 300 es"));
        assert!(VERTEX_SHADER.contains("gl_Position = a_pos;"));
        assert!(FRAGMENT_SHADER.starts_with("#version 300 es"));
        assert!(FRAGMENT_SHADER.contains("frag_color = v_color;"));
    }
}
