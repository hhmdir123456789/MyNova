// Vertex shader
@vertex
fn vs_main(@builtin(vertex_index) vertex_index: u32) -> @builtin(position) vec4<f32> {
    let positions = array<vec2<f32>, 3>(
        vec2(-1.0, -1.0),
        vec2(3.0, -1.0),
        vec2(-1.0, 3.0)
    );
    let pos = positions[vertex_index];
    return vec4(pos, 0.0, 1.0);
}

// Fragment shader
@group(0) @binding(0)
var t_diffuse: texture_2d<f32>;

@fragment
fn fs_main(@builtin(position) coord: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = coord.xy / vec2(textureDimensions(t_diffuse));
    return textureSample(t_diffuse, textureSampler(t_diffuse), uv);
}
