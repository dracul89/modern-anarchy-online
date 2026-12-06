// The client's own bloom and eye adaptation (`Renderer::modern_bloom`, the "Bloom and exposure" setting): the scene is drawn
// in floating point (light brighter than white kept), then
// - the eye's adaptation: the scene's brightness metered (a log average, weighted to the middle of the view, on a 64 x 64
//   picture halved to one pixel), and the exposure moved toward what suits it, quickly toward darker and slowly toward
//   brighter, as eyes do; it brightens a dark place and tones down a glaring one, a part of the way only;
// - the bloom: what is brighter than white after the exposure glows round itself, through a chain of halved pictures
//   (a 13-tap downsample, the first with a soft threshold and weighted against single bright pixels) added back up
//   (a 3 x 3 tent at each level);
// - the tone map: the exposed scene with its glow, kept as it is up to 0.8 and rolled off softly above, so that light
//   brighter than white fades to white instead of clipping (the brightest burning toward white); everything the original
//   drew within its range is shown unchanged at an exposure of 1.
// Every pass is one triangle over its target.

struct Post {
    // xy: one texel of `source` (1 / its width and height); zw: one pixel of the target.
    texel: vec4<f32>,
    // The pass's own values (see each).
    params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> post: Post;
@group(0) @binding(1) var source: texture_2d<f32>;
@group(0) @binding(2) var other: texture_2d<f32>;
@group(0) @binding(3) var exposure_map: texture_2d<f32>;
@group(0) @binding(4) var samp: sampler;

@vertex
fn vs_post(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, 1.0 - y * 2.0, 0.0, 1.0);
}

fn luminance(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

// The exposure now (written by `fs_adapt`).
fn exposure() -> f32 {
    return textureLoad(exposure_map, vec2<i32>(0, 0), 0).x;
}

fn tap(uv: vec2<f32>, dx: f32, dy: f32) -> vec3<f32> {
    return textureSampleLevel(source, samp, uv + vec2<f32>(dx, dy) * post.texel.xy, 0.0).rgb;
}

// The 13-tap downsample (a 6 x 6 footprint of the source as five overlapping 4 x 4 boxes, the centre one weighted most):
// `karis` weights each box against its brightness, so that a single bright pixel cannot flicker as a big blob.
fn downsample(uv: vec2<f32>, karis: bool) -> vec3<f32> {
    let a = tap(uv, -2.0, -2.0);
    let b = tap(uv, 0.0, -2.0);
    let c = tap(uv, 2.0, -2.0);
    let d = tap(uv, -2.0, 0.0);
    let e = tap(uv, 0.0, 0.0);
    let f = tap(uv, 2.0, 0.0);
    let g = tap(uv, -2.0, 2.0);
    let h = tap(uv, 0.0, 2.0);
    let i = tap(uv, 2.0, 2.0);
    let j = tap(uv, -1.0, -1.0);
    let k = tap(uv, 1.0, -1.0);
    let l = tap(uv, -1.0, 1.0);
    let m = tap(uv, 1.0, 1.0);
    var boxes = array<vec3<f32>, 5>((j + k + l + m) * 0.25, (a + b + d + e) * 0.25, (b + c + e + f) * 0.25, (d + e + g + h) * 0.25, (e + f + h + i) * 0.25);
    let shares = array<f32, 5>(0.5, 0.125, 0.125, 0.125, 0.125);
    var sum = vec3<f32>(0.0);
    var weight = 0.0;
    for (var n = 0; n < 5; n = n + 1) {
        var w = shares[n];
        if karis {
            w = w / (1.0 + luminance(boxes[n]));
        }
        sum = sum + boxes[n] * w;
        weight = weight + w;
    }
    return sum / weight;
}

// The first bloom level (half the scene's size): the scene exposed, what is over the threshold kept (params x the
// threshold, y the soft knee's width).
@fragment
fn fs_prefilter(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy * post.texel.zw;
    let c = min(downsample(uv, true) * exposure(), vec3<f32>(64.0));
    let bright = max(c.r, max(c.g, c.b));
    let threshold = post.params.x;
    let knee = post.params.y;
    let soft = clamp(bright - threshold + knee, 0.0, 2.0 * knee);
    let kept = max(soft * soft / (4.0 * knee + 1.0e-4), bright - threshold) / max(bright, 1.0e-4);
    return vec4<f32>(c * kept, 1.0);
}

// A bloom level from the one above it.
@fragment
fn fs_down(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return vec4<f32>(downsample(pos.xy * post.texel.zw, false), 1.0);
}

// A level added onto the next larger one (the target, blended by adding): a 3 x 3 tent over the smaller level, params x its
// weight.
@fragment
fn fs_up(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy * post.texel.zw;
    var sum = tap(uv, 0.0, 0.0) * 4.0;
    sum = sum + (tap(uv, -1.0, 0.0) + tap(uv, 1.0, 0.0) + tap(uv, 0.0, -1.0) + tap(uv, 0.0, 1.0)) * 2.0;
    sum = sum + tap(uv, -1.0, -1.0) + tap(uv, 1.0, -1.0) + tap(uv, -1.0, 1.0) + tap(uv, 1.0, 1.0);
    return vec4<f32>(sum / 16.0 * post.params.x, 1.0);
}

// The meter's picture (64 x 64): x the logarithm of the scene's brightness times the pixel's weight, y the weight (the
// middle of the view counts most: what one looks at), from four taps of the scene in the pixel's square.
@fragment
fn fs_luma(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy * post.texel.zw;
    let q = post.texel.zw * 0.25;
    let c = (textureSampleLevel(source, samp, uv + vec2<f32>(-q.x, -q.y), 0.0).rgb + textureSampleLevel(source, samp, uv + vec2<f32>(q.x, -q.y), 0.0).rgb + textureSampleLevel(source, samp, uv + vec2<f32>(-q.x, q.y), 0.0).rgb + textureSampleLevel(source, samp, uv + vec2<f32>(q.x, q.y), 0.0).rgb) * 0.25;
    let l = log2(max(luminance(c), 1.0e-3));
    let d = (uv - vec2<f32>(0.5, 0.55)) * vec2<f32>(1.6, 2.0);
    let w = 0.25 + exp(-dot(d, d) * 2.5);
    return vec4<f32>(l * w, w, 0.0, 1.0);
}

// The meter's picture halved: one sample at the corner the four source pixels share is their average.
@fragment
fn fs_luma_down(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    return textureSampleLevel(source, samp, pos.xy * post.texel.zw, 0.0);
}

// The exposure moved on (one pixel): `source` the last one, `other` the meter's one pixel. params: x the seconds since
// the last frame, y 1 to take the new exposure at once (the first frame), z the brightness the eye takes as middling, w
// how much of the way the eye goes (0 none, 1 all).
@fragment
fn fs_adapt(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let metered = textureLoad(other, vec2<i32>(0, 0), 0);
    let average = exp2(metered.x / max(metered.y, 1.0e-6));
    let wanted = clamp(pow(post.params.z / max(average, 1.0e-3), post.params.w), 0.85, 1.3);
    var was = textureLoad(source, vec2<i32>(0, 0), 0).x;
    if post.params.y > 0.5 || !(was > 0.0 && was < 10.0) {
        was = wanted;
    }
    // (toward darker within half a second, toward brighter over a few: the eye's quick and slow adaptations)
    let time = select(2.5, 0.5, wanted < was);
    let now = was + (wanted - was) * (1.0 - exp(-post.params.x / time));
    return vec4<f32>(now, average, wanted, 1.0);
}

// The frame: the scene exposed, its glow added (params x the glow's strength), rolled off above 0.8.
@fragment
fn fs_tonemap(@builtin(position) pos: vec4<f32>) -> @location(0) vec4<f32> {
    let uv = pos.xy * post.texel.zw;
    let e = exposure();
    var c = textureSampleLevel(source, samp, uv, 0.0).rgb * e;
    c = max(c + textureSampleLevel(other, samp, uv, 0.0).rgb * post.params.x, vec3<f32>(0.0));
    let peak = max(c.r, max(c.g, c.b));
    let knee = 0.8;
    if peak > knee {
        let rolled = knee + (1.0 - knee) * (1.0 - exp(-(peak - knee) / (1.0 - knee)));
        c = c * (rolled / peak);
        // (the brightest burn toward white, as a light too bright to see its colour)
        c = mix(c, vec3<f32>(rolled), smoothstep(1.5, 8.0, peak) * 0.7);
    }
    return vec4<f32>(c, 1.0);
}
