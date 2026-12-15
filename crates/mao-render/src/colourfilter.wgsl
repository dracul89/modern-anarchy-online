// The colour filter over the finished picture (`colourfilter.rs`): every pixel's colour through one matrix, in linear
// light. `flags.x` is 1 when the picture's format is not an sRGB one, so the values read are the screen's own and have
// to be made linear here and put back.
struct Filter {
    r: vec4<f32>,
    g: vec4<f32>,
    b: vec4<f32>,
    flags: vec4<f32>,
}

@group(0) @binding(0) var picture: texture_2d<f32>;
@group(0) @binding(1) var<uniform> look: Filter;

@vertex
fn vs_filter(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn to_screen(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - vec3<f32>(0.055), c * 12.92, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs_filter(@builtin(position) at: vec4<f32>) -> @location(0) vec4<f32> {
    let texel = textureLoad(picture, vec2<i32>(at.xy), 0);
    var c = texel.rgb;
    if look.flags.x > 0.5 {
        c = to_linear(c);
    }
    c = clamp(vec3<f32>(dot(look.r.xyz, c), dot(look.g.xyz, c), dot(look.b.xyz, c)), vec3<f32>(0.0), vec3<f32>(1.0));
    if look.flags.x > 0.5 {
        c = to_screen(c);
    }
    return vec4<f32>(c, texel.a);
}
