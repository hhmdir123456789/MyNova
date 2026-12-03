//! 纹理渲染着色器

struct VertexOutput {
    @builtin(position) position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};

struct Uniforms {
    texture_width: f32,
    texture_height: f32,
    window_width: f32,
    window_height: f32,
};

@group(0) @binding(0)
var<uniform> uniforms: Uniforms;

@group(0) @binding(1)
var my_texture: texture_2d<f32>;
@group(0) @binding(2)
var my_sampler: sampler;

@vertex
fn vs_main(
    @builtin(vertex_index) vertex_index: u32,
) -> VertexOutput {
    let tex_w = uniforms.texture_width;
    let tex_h = uniforms.texture_height;
    let win_w = uniforms.window_width;
    let win_h = uniforms.window_height;
    
    // 生成 4 个顶点 (0,0), (1,0), (0,1), (1,1)
    let x = f32(i32(vertex_index) % 2);
    let y = f32(i32(vertex_index) / 2 % 2);
    
    // 计算位置：从左上角开始显示纹理
    let pos_x = -1.0 + (x * tex_w / win_w) * 2.0;
    let pos_y = 1.0 - (y * tex_h / win_h) * 2.0;
    
    // UV 坐标：纹理坐标系 y 轴向下，所以我们直接用 x 和 y
    // 这样纹理的 (0,0) 对应左上角，(1,1) 对应右下角
    let uv_x = x;
    let uv_y = y;
    
    var output: VertexOutput;
    output.position = vec4(pos_x, pos_y, 0.0, 1.0);
    output.uv = vec2(uv_x, uv_y);
    return output;
}

@fragment
fn fs_main(in: VertexOutput) -> @location(0) vec4<f32> {
    // 直接采样纹理
    return textureSample(my_texture, my_sampler, in.uv);
}