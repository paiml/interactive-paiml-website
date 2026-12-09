//! Broadcast-grade GLSL ES 3.00 shaders for WebGL2 lit 3D data volumes, glass planes,
//! crisp luminous lines, and depth-attenuated bokeh particles (Obsidian + Amber-Gold studio).

/// Vertex shader consuming `(a_pos: vec3, a_norm: vec3, a_color: vec4)` and projecting via `u_vp`.
pub const VERTEX_SHADER: &str = r"#version 300 es
precision highp float;

layout(location = 0) in vec3 a_pos;
layout(location = 1) in vec3 a_norm;
layout(location = 2) in vec4 a_color;

uniform mat4 u_vp;
uniform float u_point_size;

out vec3 v_world;
out vec3 v_norm;
out vec4 v_color;
out float v_depth;

void main() {
    vec4 clip = u_vp * vec4(a_pos, 1.0);
    gl_Position = clip;
    v_world = a_pos;
    v_norm = a_norm;
    v_color = a_color;
    v_depth = clip.w;
    gl_PointSize = clamp(u_point_size * (5.2 / max(1.2, clip.w)), 2.5, 34.0);
}
";

/// Fragment shader with two-point studio lighting, Blinn-Phong specular, Fresnel rim glow,
/// atmospheric obsidian depth fog, luminous line pass, and soft radial bokeh particles.
pub const FRAGMENT_SHADER: &str = r"#version 300 es
precision highp float;

in vec3 v_world;
in vec3 v_norm;
in vec4 v_color;
in float v_depth;

uniform vec3 u_eye;
uniform float u_mode;
uniform float u_alpha_mode;

out vec4 frag_color;

void main() {
    if (u_mode > 1.5) {
        vec2 d = gl_PointCoord - vec2(0.5);
        float r2 = dot(d, d);
        if (r2 > 0.25) {
            discard;
        }
        float halo = exp(-r2 * 10.5);
        float core = exp(-r2 * 38.0);
        vec3 col = v_color.rgb * (0.75 + 0.55 * halo) + vec3(1.0, 0.94, 0.80) * (0.45 * core);
        frag_color = vec4(col, v_color.a * halo);
        return;
    }

    if (u_mode > 0.5) {
        float fog = clamp((v_depth - 6.0) / 28.0, 0.0, 0.55) * (1.0 - u_alpha_mode);
        vec3 col = mix(v_color.rgb * 1.08, vec3(0.039, 0.039, 0.039), fog);
        frag_color = vec4(col, v_color.a);
        return;
    }

    float nlen = length(v_norm);
    vec3 N = nlen > 0.001 ? (v_norm / nlen) : vec3(0.0, 1.0, 0.0);
    vec3 V = normalize(u_eye - v_world);
    if (dot(N, V) < 0.0) {
        N = -N;
    }

    vec3 L1 = normalize(vec3(0.55, 0.88, 0.45));
    vec3 L2 = normalize(vec3(-0.68, 0.32, -0.52));
    vec3 H1 = normalize(L1 + V);

    float diff1 = max(dot(N, L1), 0.0);
    float diff2 = max(dot(N, L2), 0.0);
    float spec = pow(max(dot(N, H1), 0.0), 34.0);
    float fresnel = pow(1.0 - max(dot(N, V), 0.0), 2.6);
    float hemi = 0.5 + 0.5 * N.y;

    vec3 ambient = mix(vec3(0.08, 0.08, 0.09), vec3(0.22, 0.21, 0.19), hemi);
    vec3 key_tint = vec3(1.00, 0.96, 0.88);
    vec3 fill_tint = vec3(0.52, 0.72, 0.96);

    vec3 lit = v_color.rgb * (ambient + key_tint * (0.82 * diff1) + fill_tint * (0.28 * diff2));
    lit += key_tint * (0.26 * spec);
    lit += mix(v_color.rgb, vec3(1.0, 0.76, 0.25), 0.45) * (0.34 * fresnel);

    float fog = clamp((v_depth - 8.5) / 26.0, 0.0, 0.48) * (1.0 - u_alpha_mode);
    vec3 final_rgb = mix(lit, vec3(0.039, 0.039, 0.039), fog);
    frag_color = vec4(final_rgb, v_color.a);
}
";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shaders_declare_es300_and_lighting_uniforms() {
        assert!(VERTEX_SHADER.starts_with("#version 300 es"));
        assert!(VERTEX_SHADER.contains("u_vp"));
        assert!(VERTEX_SHADER.contains("a_norm"));
        assert!(FRAGMENT_SHADER.starts_with("#version 300 es"));
        assert!(FRAGMENT_SHADER.contains("u_eye"));
        assert!(FRAGMENT_SHADER.contains("u_mode"));
        assert!(FRAGMENT_SHADER.contains("u_alpha_mode"));
        assert!(FRAGMENT_SHADER.contains("fresnel"));
    }
}
