// The frame's depth copied to a plain texture (one value a pixel, the first sample where the frame is multisampled), for
// the modern water and vapour to read while the frame goes on being drawn with its depth.

@group(0) @binding(0) var depth_one: texture_depth_2d;
@group(0) @binding(1) var depth_many: texture_depth_multisampled_2d;

@vertex
fn vs_copy(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

@fragment
fn fs_copy_one(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureLoad(depth_one, vec2<i32>(at.xy), 0), 0.0, 0.0, 0.0);
}

@fragment
fn fs_copy_many(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(textureLoad(depth_many, vec2<i32>(at.xy), 0), 0.0, 0.0, 0.0);
}
