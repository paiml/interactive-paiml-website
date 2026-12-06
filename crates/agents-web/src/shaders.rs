//! WebGL2 GLSL ES 3.00 shaders for 3D glowing DAG nodes, packet pulses, and
//! camera-facing directed edge ribbons.

/// Instanced 3D node & packet-pulse vertex shader (GLSL ES 3.00).
pub const NODE_VERTEX_SHADER: &str = r"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec3 a_normal;
layout(location = 2) in vec3 a_inst_offset;
layout(location = 3) in float a_inst_radius;
layout(location = 4) in vec4 a_inst_color;

uniform mat4 u_view_proj;

out vec3 v_normal;
out vec3 v_world_pos;
out vec4 v_color;

void main() {
    vec3 world = a_inst_offset + a_position * a_inst_radius;
    v_normal = normalize(a_normal);
    v_world_pos = world;
    v_color = a_inst_color;
    gl_Position = u_view_proj * vec4(world, 1.0);
}
";

/// Instanced 3D node & packet-pulse fragment shader with Fresnel rim glow.
pub const NODE_FRAGMENT_SHADER: &str = r"#version 300 es
precision highp float;

uniform vec3 u_eye_pos;

in vec3 v_normal;
in vec3 v_world_pos;
in vec4 v_color;

out vec4 frag_color;

vec3 safe_norm(vec3 v, vec3 fb) {
    float len = length(v);
    return len > 1e-6 ? (v / len) : fb;
}

void main() {
    vec3 n = safe_norm(v_normal, vec3(0.0, 1.0, 0.0));
    vec3 vdir = safe_norm(u_eye_pos - v_world_pos, vec3(0.0, 0.0, 1.0));
    vec3 ldir = safe_norm(vec3(2.0, 3.5, 4.0), vec3(0.0, 1.0, 0.0));

    float ndotl = max(dot(n, ldir), 0.0);
    float rim = pow(clamp(1.0 - max(dot(n, vdir), 0.0), 0.0, 1.0), 2.4);
    float glow = clamp(v_color.a, 0.0, 1.0);

    vec3 shaded = v_color.rgb * (0.28 + 0.72 * ndotl) + v_color.rgb * (0.55 * rim);
    vec3 final_rgb = mix(shaded, v_color.rgb * (1.05 + 0.35 * rim), glow);
    frag_color = vec4(final_rgb, 1.0);
}
";

/// Directed DAG edge triangle-strip ribbon vertex shader (GLSL ES 3.00).
pub const RIBBON_VERTEX_SHADER: &str = r"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_position;
layout(location = 1) in vec4 a_color_alpha;

uniform mat4 u_view_proj;

out vec4 v_color_alpha;

void main() {
    v_color_alpha = a_color_alpha;
    gl_Position = u_view_proj * vec4(a_position, 1.0);
}
";

/// Directed DAG edge triangle-strip ribbon fragment shader (GLSL ES 3.00).
pub const RIBBON_FRAGMENT_SHADER: &str = r"#version 300 es
precision highp float;

in vec4 v_color_alpha;

out vec4 frag_color;

void main() {
    frag_color = v_color_alpha;
}
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_shaders_declare_es300_highp() {
        for src in [
            NODE_VERTEX_SHADER,
            NODE_FRAGMENT_SHADER,
            RIBBON_VERTEX_SHADER,
            RIBBON_FRAGMENT_SHADER,
        ] {
            assert!(src.starts_with("#version 300 es\n"));
            assert!(src.contains("precision highp float;"));
            assert!(src.contains("void main()"));
        }
    }
}
