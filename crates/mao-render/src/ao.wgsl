// The client's own ambient occlusion (not in the original): the corners, creases and the ground under things darkened by
// how much of the scene closes around each point, worked out from the frame's depth after the opaque meshes.
//
// `fs_shade` finds each pixel's place from the depth copy (`depthcopy.wgsl`), its normal from its neighbours, and samples
// a spiral of points around it on the screen, out to `radius` units in the world: each point above the surface, and
// within the radius, shades by the cosine it makes with the normal. The spiral turns per pixel (a 4x4 pattern) and per
// frame, which the anti-aliasing then blends away; `fs_apply` blurs the 4x4 pattern out where the depth agrees and
// multiplies the picture by the result.

struct Ao {
    // the frame's (jittered) projection undone, to places relative to the eye
    inverse: mat4x4<f32>,
    // width, height, pixels per unit at unit distance, the frame
    info: vec4<f32>,
    // radius, strength, distance the shading starts to fade, distance it is gone
    look: vec4<f32>,
}

@group(0) @binding(0) var<uniform> u: Ao;
@group(0) @binding(1) var depth: texture_2d<f32>;
@group(0) @binding(2) var shade: texture_2d<f32>;

const SAMPLES: i32 = 12;
const TURNS: f32 = 3.0;

@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

fn clamped(at: vec2<i32>) -> vec2<i32> {
    return clamp(at, vec2<i32>(0), vec2<i32>(u.info.xy) - 1);
}

// The place a pixel shows, relative to the eye.
fn place(at: vec2<i32>) -> vec3<f32> {
    let d = textureLoad(depth, at, 0).r;
    let ndc = vec2<f32>((f32(at.x) + 0.5) / u.info.x * 2.0 - 1.0, 1.0 - (f32(at.y) + 0.5) / u.info.y * 2.0);
    let c = u.inverse * vec4<f32>(ndc, d, 1.0);
    return c.xyz / c.w;
}

@fragment
fn fs_shade(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(position.xy);
    let d = textureLoad(depth, at, 0).r;
    // (the sky: nothing to shade, and far away for the blur)
    if d >= 0.99999 {
        return vec4<f32>(1.0, 1.0e4, 0.0, 0.0);
    }
    let p = place(at);
    let dist = length(p);
    let radius = u.look.x;
    let fade = smoothstep(u.look.z, u.look.w, dist);
    let pixels = min(radius * u.info.z / dist, 96.0);
    if fade >= 1.0 || pixels < 1.5 {
        return vec4<f32>(1.0, dist, 0.0, 0.0);
    }
    // The normal: across to whichever neighbour on each side lies nearer in depth (an edge then doesn't bend it).
    let r = place(clamped(at + vec2<i32>(1, 0)));
    let l = place(clamped(at - vec2<i32>(1, 0)));
    let b = place(clamped(at + vec2<i32>(0, 1)));
    let t = place(clamped(at - vec2<i32>(0, 1)));
    let across = select(p - l, r - p, abs(length(r) - dist) < abs(length(l) - dist));
    let down = select(p - t, b - p, abs(length(b) - dist) < abs(length(t) - dist));
    var n = normalize(cross(across, down));
    if dot(n, p) > 0.0 {
        n = -n;
    }
    // (a 4x4 interleaved pattern of turns, moved on each frame)
    let cell = (at.x & 3) + (at.y & 3) * 4;
    var order = array<f32, 16>(0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0);
    let spin = (order[cell] + 0.5) / 16.0 * 6.2831853 + u.info.w * 2.3999632;
    let bias = 0.002 * dist + 0.02;
    var sum = 0.0;
    for (var i = 0; i < SAMPLES; i = i + 1) {
        let s = (f32(i) + 0.5) / f32(SAMPLES);
        let a = s * TURNS * 6.2831853 + spin;
        let reach = s * pixels;
        let q = place(clamped(at + vec2<i32>(round(vec2<f32>(cos(a), sin(a)) * reach))));
        let v = q - p;
        let vv = dot(v, v);
        let within = max(0.0, 1.0 - vv / (radius * radius));
        sum += max(0.0, (dot(v, n) - bias) / sqrt(vv + 1.0e-4)) * within;
    }
    let ao = clamp(1.0 - u.look.y * sum / f32(SAMPLES), 0.0, 1.0);
    return vec4<f32>(mix(ao, 1.0, fade), dist, 0.0, 0.0);
}

// The 4x4 pattern blurred out where the depth agrees, as the factor the picture is multiplied by.
@fragment
fn fs_apply(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(position.xy);
    let here = textureLoad(shade, at, 0).rg;
    if here.y >= 1.0e4 {
        return vec4<f32>(1.0);
    }
    var total = 0.0;
    var weight = 0.0;
    for (var y = -2; y < 2; y = y + 1) {
        for (var x = -2; x < 2; x = x + 1) {
            let s = textureLoad(shade, clamped(at + vec2<i32>(x, y)), 0).rg;
            let w = max(0.0, 1.0 - abs(s.y - here.y) / (0.04 * here.y + 0.05));
            total += s.x * w;
            weight += w;
        }
    }
    let ao = select(here.x, total / weight, weight > 1.0e-3);
    return vec4<f32>(ao, ao, ao, 1.0);
}
