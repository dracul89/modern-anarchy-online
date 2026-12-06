// FSR 3.1's temporal upscaler, ported to WGSL from AMD's FidelityFX SDK 2.4.0 (upscalers/fsr3, the 32-bit paths). Each pass
// below is one of the SDK's, under its name; what differs is said where it does:
// - the scene's exposure is 1 (the client does not give one), so the luma pyramid shrinks to the half-size farthest depth the
//   later passes read; the shading-change pyramid is three plain halvings, not the single-pass downsampler;
// - the colour comes in as the window shows it (tone-mapped): the SDK's HDR option is off;
// - the previous frame's nearest depth is kept in a buffer of u32 (WGSL has no atomics on textures), stored inverted so that
//   a cleared 0 reads as the far plane;
// - the motion buffer is the client's (`taa.wgsl`): the move since the last frame (now - before) with 1 in alpha where a mesh
//   was drawn; where none was (the sky), the move is the camera's, found from the depth as the temporal anti-aliasing does.
//
// Copyright (C) 2026 Advanced Micro Devices, Inc.
//
// Permission is hereby granted, free of charge, to any person obtaining a copy of this software and associated documentation
// files(the "Software"), to deal in the Software without restriction, including without limitation the rights to use, copy,
// modify, merge, publish, distribute, sublicense, and /or sell copies of the Software, and to permit persons to whom the
// Software is furnished to do so, subject to the following conditions :
//
// The above copyright notice and this permission notice shall be included in all copies or substantial portions of the
// Software.
//
// THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO THE
// WARRANTIES OF MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT.IN NO EVENT SHALL THE AUTHORS OR
// COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE,
// ARISING FROM, OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE SOFTWARE.

struct Params {
    // This frame's view and projection undone (unjittered) and the last frame's: the sky's move.
    inverse_vp: mat4x4<f32>,
    previous_vp: mat4x4<f32>,
    render_size: vec2<f32>,
    upscale_size: vec2<f32>,
    // x, y: FSR's device-to-view depth factors (view depth = y / (depth - x)).
    device_to_view: vec4<f32>,
    // The projection's jitter this frame and the last, in pixels of the scene as drawn.
    jitter: vec2<f32>,
    previous_jitter: vec2<f32>,
    frame_index: f32,
    jitter_phases: f32,
    // The reactive mask: the motion buffer's "animates of itself" mark (the characters) times this.
    reactive_scale: f32,
    // 1 when the history is to be started afresh.
    reset: f32,
}

@group(0) @binding(0) var<uniform> params: Params;
@group(0) @binding(1) var linear_clamp: sampler;
@group(0) @binding(2) var input_color: texture_2d<f32>;
@group(0) @binding(3) var input_motion: texture_2d<f32>;
@group(0) @binding(4) var input_depth: texture_depth_2d;
@group(0) @binding(5) var dilated_mv_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(6) var dilated_mv: texture_2d<f32>;
@group(0) @binding(7) var dilated_depth_out: texture_storage_2d<r32float, write>;
@group(0) @binding(8) var dilated_depth: texture_2d<f32>;
@group(0) @binding(9) var<storage, read_write> previous_depth: array<atomic<u32>>;
@group(0) @binding(10) var farthest_out: texture_storage_2d<r32float, write>;
@group(0) @binding(11) var farthest: texture_2d<f32>;
@group(0) @binding(12) var luma_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(13) var luma_now: texture_2d<f32>;
@group(0) @binding(14) var luma_before: texture_2d<f32>;
@group(0) @binding(15) var farthest_half_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(16) var farthest_half: texture_2d<f32>;
@group(0) @binding(17) var shading_mip_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(18) var shading_mip_in: texture_2d<f32>;
@group(0) @binding(19) var shading_mip0: texture_2d<f32>;
@group(0) @binding(20) var shading_mip1: texture_2d<f32>;
@group(0) @binding(21) var shading_mip2: texture_2d<f32>;
@group(0) @binding(22) var shading_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(23) var shading: texture_2d<f32>;
@group(0) @binding(24) var accumulation_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(25) var accumulation_before: texture_2d<f32>;
@group(0) @binding(26) var masks_out: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(27) var masks: texture_2d<f32>;
@group(0) @binding(28) var new_locks_out: texture_storage_2d<r32float, write>;
@group(0) @binding(29) var new_locks: texture_storage_2d<r32float, read_write>;
@group(0) @binding(30) var luma_history_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(31) var luma_history_before: texture_2d<f32>;
@group(0) @binding(32) var instability_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(33) var instability: texture_2d<f32>;
@group(0) @binding(34) var history_out: texture_storage_2d<rgba16float, write>;
@group(0) @binding(35) var history_before: texture_2d<f32>;

const FP16_MIN: f32 = 6.10e-05;
const FP16_MAX: f32 = 65504.0;
const EPSILON: f32 = 6.10e-05;
const FP32_MAX: f32 = 3.402823466e+38;
const FP32_MIN: f32 = 1.175494351e-38;
const BILINEAR_WEIGHT_THRESHOLD: f32 = 6.10e-04;
const AVERAGE_LANCZOS_WEIGHT_PER_FRAME: f32 = 0.74 / 16.0;
const LOCK_THRESHOLD: f32 = 1.0;
const LOCK_MAX: f32 = 2.0;
const ACCUMULATION_ADDED_PER_FRAME: f32 = 1.0 / 3.0;
const MIN_DISOCCLUSION_ACCUMULATION: f32 = -1.0 / 3.0;

// ---- common (ffx_fsr3upscaler_common.h) ----

fn render_size() -> vec2<i32> {
    return vec2<i32>(params.render_size);
}

fn upscale_size() -> vec2<i32> {
    return vec2<i32>(params.upscale_size);
}

fn shading_change_size() -> vec2<i32> {
    return vec2<i32>(params.render_size * 0.5);
}

fn reconstructed_depth_mv_px_threshold(nearest_m: f32) -> f32 {
    return mix(0.25, 0.75, saturate(nearest_m / 100.0));
}

fn velocity_4k(mv: vec2<f32>) -> f32 {
    return length(mv * vec2<f32>(3840.0, 2160.0));
}

fn min_divided_by_max(a: f32, b: f32, on_zero: f32) -> f32 {
    let m = max(a, b);
    return select(on_zero, min(a, b) / m, m != 0.0);
}

fn ycocg_to_rgb(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(c.x + c.y - c.z, c.x + c.z, c.x - c.y - c.z);
}

fn rgb_to_ycocg(c: vec3<f32>) -> vec3<f32> {
    return vec3<f32>(0.25 * c.r + 0.5 * c.g + 0.25 * c.b, 0.5 * c.r - 0.5 * c.b, -0.25 * c.r + 0.5 * c.g - 0.25 * c.b);
}

fn rgb_to_luma(c: vec3<f32>) -> f32 {
    return dot(c, vec3<f32>(0.2126, 0.7152, 0.0722));
}

fn is_uv_inside(uv: vec2<f32>) -> bool {
    return uv.x >= 0.0 && uv.x <= 1.0 && uv.y >= 0.0 && uv.y <= 1.0;
}

fn clamp_load(p: vec2<i32>, offset: vec2<i32>, size: vec2<i32>) -> vec2<i32> {
    return clamp(p + offset, vec2<i32>(0), size - 1);
}

fn clamp_uv(uv: vec2<f32>, texture_size: vec2<i32>, resource_size: vec2<i32>) -> vec2<f32> {
    let at = uv * vec2<f32>(texture_size);
    return clamp(at, vec2<f32>(0.5), vec2<f32>(texture_size) - 0.5) / vec2<f32>(resource_size);
}

fn is_on_screen(p: vec2<i32>, size: vec2<i32>) -> bool {
    return all(vec2<u32>(p) < vec2<u32>(size));
}

fn hr_pos_from_lr_pos(p: vec2<i32>) -> vec2<i32> {
    let jittered = vec2<f32>(p) + 0.5 - params.jitter;
    return vec2<i32>(floor(jittered / params.render_size * params.upscale_size));
}

fn view_depth(device_depth: f32) -> f32 {
    return params.device_to_view.y / (device_depth - params.device_to_view.x);
}

struct Bilinear {
    base: vec2<i32>,
    weights: vec4<f32>,
}

fn bilinear_data(uv: vec2<f32>, size: vec2<i32>) -> Bilinear {
    let at = uv * vec2<f32>(size) - 0.5;
    let f = fract(at);
    return Bilinear(vec2<i32>(floor(at)), vec4<f32>((1.0 - f.x) * (1.0 - f.y), f.x * (1.0 - f.y), (1.0 - f.x) * f.y, f.x * f.y));
}

fn bilinear_offset(i: i32) -> vec2<i32> {
    return vec2<i32>(i & 1, i >> 1);
}

// The client's motion buffer as FSR's: the uv offset to where the point was a frame ago.
fn load_input_motion(p: vec2<i32>) -> vec2<f32> {
    let moved = textureLoad(input_motion, p, 0);
    if moved.a > 0.5 {
        return -moved.xy;
    }
    let uv = (vec2<f32>(p) + 0.5) / params.render_size;
    let d = textureLoad(input_depth, p, 0);
    let world = params.inverse_vp * vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, d, 1.0);
    let before = params.previous_vp * vec4<f32>(world.xyz / world.w, 1.0);
    let before_uv = vec2<f32>(before.x / before.w * 0.5 + 0.5, 0.5 - before.y / before.w * 0.5);
    return before_uv - uv;
}

fn load_reactive(p: vec2<i32>) -> f32 {
    return textureLoad(input_motion, p, 0).b * params.reactive_scale;
}

fn previous_depth_index(p: vec2<i32>) -> u32 {
    return u32(p.y) * u32(params.render_size.x) + u32(p.x);
}

fn load_previous_depth(p: vec2<i32>) -> f32 {
    let v = atomicLoad(&previous_depth[previous_depth_index(p)]);
    return select(bitcast<f32>(~v), 1.0, v == 0u);
}

// ---- prepare inputs (ffx_fsr3upscaler_prepare_inputs.h) ----

@compute @workgroup_size(8, 8)
fn prepare_inputs(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = render_size();
    let p = vec2<i32>(id.xy);
    if !is_on_screen(p, size) {
        return;
    }
    // FindDepthExtents
    var offsets = array<vec2<i32>, 9>(vec2<i32>(0, 0), vec2<i32>(1, 0), vec2<i32>(0, 1), vec2<i32>(0, -1), vec2<i32>(-1, 0), vec2<i32>(-1, 1), vec2<i32>(1, 1), vec2<i32>(-1, -1), vec2<i32>(1, -1));
    var nearest = textureLoad(input_depth, p, 0);
    var nearest_at = p;
    var farthest_depth = nearest;
    for (var i = 1; i < 9; i++) {
        let q = p + offsets[i];
        if is_on_screen(q, size) {
            let d = textureLoad(input_depth, q, 0);
            if d < nearest {
                farthest_depth = max(farthest_depth, d);
                nearest_at = q;
                nearest = d;
            }
        }
    }
    // DilateMotionVector (motion vectors at the scene's size)
    let mv = load_input_motion(nearest_at);
    // ReconstructPrevDepth
    {
        let nearest_m = min(view_depth(nearest), FP16_MAX);
        let threshold = reconstructed_depth_mv_px_threshold(nearest_m);
        let small_dropped = mv * f32(velocity_4k(mv) > threshold);
        let uv = (vec2<f32>(p) + 0.5) / params.render_size;
        let b = bilinear_data(uv + small_dropped, size);
        let stored = ~bitcast<u32>(nearest);
        for (var i = 0; i < 4; i++) {
            if b.weights[i] > BILINEAR_WEIGHT_THRESHOLD {
                let at = b.base + bilinear_offset(i);
                if is_on_screen(at, size) {
                    atomicMax(&previous_depth[previous_depth_index(at)], stored);
                }
            }
        }
    }
    textureStore(dilated_mv_out, p, vec4<f32>(mv, 0.0, 0.0));
    textureStore(dilated_depth_out, p, vec4<f32>(nearest, 0.0, 0.0, 0.0));
    textureStore(farthest_out, p, vec4<f32>(min(view_depth(farthest_depth), FP16_MAX), 0.0, 0.0, 0.0));
    let luma = rgb_to_luma(max(vec3<f32>(0.0), textureLoad(input_color, p, 0).rgb));
    textureStore(luma_out, p, vec4<f32>(luma, 0.0, 0.0, 0.0));
}

// ---- the luma pyramid's first level: the farthest depth at half size (ffx_fsr3upscaler_luma_pyramid.h) ----

@compute @workgroup_size(8, 8)
fn farthest_depth_half(@builtin(global_invocation_id) id: vec3<u32>) {
    let half = vec2<i32>(textureDimensions(farthest_half_out));
    let h = vec2<i32>(id.xy);
    if !is_on_screen(h, half) {
        return;
    }
    let size = render_size();
    var sum = 0.0;
    for (var i = 0; i < 4; i++) {
        sum += textureLoad(farthest, clamp_load(h * 2, bilinear_offset(i), size), 0).r;
    }
    textureStore(farthest_half_out, h, vec4<f32>(sum * 0.25));
}

// ---- the shading-change pyramid (ffx_fsr3upscaler_shading_change_pyramid.h) ----

fn sort5(s: ptr<function, array<f32, 5>>) {
    var pairs = array<vec2<i32>, 9>(vec2<i32>(0, 3), vec2<i32>(1, 4), vec2<i32>(0, 2), vec2<i32>(1, 3), vec2<i32>(0, 1), vec2<i32>(2, 4), vec2<i32>(1, 2), vec2<i32>(3, 4), vec2<i32>(2, 3));
    for (var k = 0; k < 9; k++) {
        let i = pairs[k].x;
        let j = pairs[k].y;
        let low = min((*s)[i], (*s)[j]);
        (*s)[j] = max((*s)[i], (*s)[j]);
        (*s)[i] = low;
    }
}

fn minimum_difference(set0_in: array<f32, 5>, set1_in: array<f32, 5>) -> f32 {
    var set0 = set0_in;
    var set1 = set1_in;
    sort5(&set0);
    sort5(&set1);
    var min_diff = FP16_MAX - 1.0;
    var a = 0;
    var b = 0;
    let largest = min(set0[4], set1[4]);
    if largest > FP32_MIN {
        for (var i = 0; i < 5 && min_diff < FP16_MAX; i++) {
            var diff = set0[min(a, 4)] - set1[min(b, 4)];
            if abs(diff) > FP16_MIN {
                diff = sign(diff) * (1.0 - min_divided_by_max(set0[min(a, 4)], set1[min(b, 4)], 0.0));
                min_diff = select(min_diff, diff, abs(diff) < abs(min_diff));
                a += i32(set0[min(a, 4)] < set1[min(b, 4)]);
                b += i32(set0[min(a, 4)] >= set1[min(b, 4)]);
            } else {
                min_diff = FP16_MAX;
            }
        }
    }
    return min_diff * f32(min_diff < FP16_MAX - 1.0);
}

fn luma_difference(p: vec2<i32>) -> f32 {
    let size = render_size();
    let uv = (vec2<f32>(p) + 0.5) / params.render_size;
    let mv = textureLoad(dilated_mv, p, 0).xy;
    var offsets = array<vec2<i32>, 5>(vec2<i32>(0, 0), vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(0, -1), vec2<i32>(0, 1));
    let base_now = vec2<i32>(floor((uv + params.jitter / params.render_size) * params.render_size));
    var now: array<f32, 5>;
    for (var i = 0; i < 5; i++) {
        now[i] = max(textureLoad(luma_now, clamp_load(base_now, offsets[i], size), 0).r, EPSILON);
    }
    let reprojected = uv + params.previous_jitter / params.render_size + mv;
    if !is_uv_inside(reprojected) {
        return 0.0;
    }
    let base_before = vec2<i32>(floor(reprojected * params.render_size));
    var before: array<f32, 5>;
    for (var i = 0; i < 5; i++) {
        before[i] = max(textureLoad(luma_before, clamp_load(base_before, offsets[i], size), 0).r, EPSILON);
    }
    return minimum_difference(now, before);
}

// The pyramid's first level: the signed difference and its sign, each the mean of four.
@compute @workgroup_size(8, 8)
fn shading_change_mip0(@builtin(global_invocation_id) id: vec3<u32>) {
    let out_size = vec2<i32>(textureDimensions(shading_mip_out));
    let h = vec2<i32>(id.xy);
    if !is_on_screen(h, out_size) {
        return;
    }
    var sum = vec2<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        let diff = luma_difference(clamp_load(h * 2, bilinear_offset(i), render_size()));
        sum += vec2<f32>(diff, select(0.0, sign(diff), diff != 0.0));
    }
    textureStore(shading_mip_out, h, vec4<f32>(sum * 0.25, 0.0, 0.0));
}

// The next levels: means of four.
@compute @workgroup_size(8, 8)
fn shading_change_down(@builtin(global_invocation_id) id: vec3<u32>) {
    let out_size = vec2<i32>(textureDimensions(shading_mip_out));
    let h = vec2<i32>(id.xy);
    if !is_on_screen(h, out_size) {
        return;
    }
    let in_size = vec2<i32>(textureDimensions(shading_mip_in));
    var sum = vec2<f32>(0.0);
    for (var i = 0; i < 4; i++) {
        sum += textureLoad(shading_mip_in, clamp_load(h * 2, bilinear_offset(i), in_size), 0).xy;
    }
    textureStore(shading_mip_out, h, vec4<f32>(sum * 0.25, 0.0, 0.0));
}

// ---- shading change (ffx_fsr3upscaler_shading_change.h) ----

@compute @workgroup_size(8, 8)
fn shading_change_pass(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = shading_change_size();
    let p = vec2<i32>(id.xy);
    if !is_on_screen(p, size) {
        return;
    }
    let uv = (vec2<f32>(p) + 0.5) / vec2<f32>(size) + params.jitter / params.render_size;
    let mip_uv = clamp_uv(uv, size, vec2<i32>(textureDimensions(shading_mip0)));
    let s0 = textureSampleLevel(shading_mip0, linear_clamp, mip_uv, 0.0).xy;
    let s1 = textureSampleLevel(shading_mip1, linear_clamp, mip_uv, 0.0).xy;
    let s2 = textureSampleLevel(shading_mip2, linear_clamp, mip_uv, 0.0).xy;
    var change = 0.0;
    for (var k = 0; k < 3; k++) {
        var s = s0;
        if k == 1 {
            s = s1;
        } else if k == 2 {
            s = s2;
        }
        let v = abs(s.x * s.y);
        if v > 0.0 {
            change = max(change, v);
        }
    }
    textureStore(shading_out, p, vec4<f32>(saturate(change)));
}

// ---- prepare reactivity (ffx_fsr3upscaler_prepare_reactivity.h) ----

fn disocclusion(uv: vec2<f32>, mv_in: vec2<f32>, depth_view: f32) -> f32 {
    let size = render_size();
    let nearest_m = min(depth_view, FP16_MAX);
    let mv = mv_in * f32(velocity_4k(mv_in) > reconstructed_depth_mv_px_threshold(nearest_m));
    let b = bilinear_data(uv + mv, size);
    var amount = 0.0;
    var weight_sum = 0.0;
    var potential = true;
    for (var i = 0; i < 4 && potential; i++) {
        let at = clamp_load(b.base, bilinear_offset(i), size);
        let w = b.weights[i];
        if w > BILINEAR_WEIGHT_THRESHOLD {
            let before = view_depth(load_previous_depth(at));
            let difference = depth_view - before;
            potential = potential && difference > FP32_MIN;
            if potential {
                let half_viewport = length(params.render_size * 0.5);
                let required = 1.37e-05 * half_viewport * max(depth_view, before);
                amount += saturate(required / difference) * w;
                weight_sum += w;
            }
        }
    }
    return select(0.0, saturate(1.0 - amount / weight_sum), potential && weight_sum > 0.0);
}

fn motion_divergence(uv: vec2<f32>, mv: vec2<f32>, depth: f32) -> f32 {
    let size = render_size();
    let at = clamp(vec2<i32>((uv + mv) * params.render_size), vec2<i32>(0), size - 1);
    let reprojected_depth = textureLoad(dilated_depth, at, 0).r;
    let reprojected_mv = textureLoad(dilated_mv, at, 0).xy;
    let velocity = velocity_4k(mv);
    if velocity <= 0.0 {
        return 0.0;
    }
    let distance_factor = min_divided_by_max(view_depth(reprojected_depth), view_depth(depth), 0.0);
    let velocity_factor = saturate(velocity / 10.0);
    return (1.0 - saturate(velocity_4k(reprojected_mv) / velocity)) * distance_factor * velocity_factor;
}

fn thin_feature_confidence(p: vec2<i32>) -> f32 {
    let size = render_size();
    var offsets = array<vec2<i32>, 9>(vec2<i32>(0, 0), vec2<i32>(-1, -1), vec2<i32>(0, -1), vec2<i32>(1, -1), vec2<i32>(-1, 0), vec2<i32>(1, 0), vec2<i32>(-1, 1), vec2<i32>(0, 1), vec2<i32>(1, 1));
    var samples: array<f32, 9>;
    var luma_min = FP32_MAX;
    var luma_max = FP32_MIN;
    for (var i = 0; i < 9; i++) {
        samples[i] = textureLoad(luma_now, clamp_load(p, offsets[i], size), 0).r;
        luma_min = min(luma_min, samples[i]);
        luma_max = max(luma_max, samples[i]);
    }
    // (all alike: no ridge; the SDK reaches the same by dividing by zero)
    if luma_max - luma_min <= 0.0 {
        return 0.0;
    }
    var dissimilar_min = FP32_MAX;
    var dissimilar_max = 0.0;
    var pattern = 1u;
    for (var i = 1; i < 9; i++) {
        if abs(samples[i] - samples[0]) / (luma_max - luma_min) < 0.9 {
            pattern |= 1u << u32(i);
        } else {
            dissimilar_min = min(dissimilar_min, samples[i]);
            dissimilar_max = max(dissimilar_max, samples[i]);
        }
    }
    if !(samples[0] > dissimilar_max || samples[0] < dissimilar_min) {
        return 0.0;
    }
    var rejections = array<u32, 4>((1u << 1u) | (1u << 2u) | (1u << 4u) | 1u, (1u << 2u) | (1u << 3u) | (1u << 5u) | 1u, (1u << 4u) | (1u << 6u) | (1u << 7u) | 1u, (1u << 5u) | (1u << 7u) | (1u << 8u) | 1u);
    for (var i = 0; i < 4; i++) {
        if (pattern & rejections[i]) == rejections[i] {
            return 0.0;
        }
    }
    return 1.0 - luma_min / luma_max;
}

@compute @workgroup_size(8, 8)
fn prepare_reactivity(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = render_size();
    let p = vec2<i32>(id.xy);
    if !is_on_screen(p, size) {
        return;
    }
    let uv = (vec2<f32>(p) + 0.5) / params.render_size;
    let mv = textureLoad(dilated_mv, p, 0).xy;
    let depth = textureLoad(dilated_depth, p, 0).r;
    let disoccluded = disocclusion(uv, mv, view_depth(depth));
    // DilateReactiveMasks, ComputeShadingChange
    var reactive = 0.0;
    for (var y = -1; y <= 1; y++) {
        for (var x = -1; x <= 1; x++) {
            reactive = max(reactive, load_reactive(clamp_load(p, vec2<i32>(x, y), size)));
        }
    }
    let half = shading_change_size();
    let change_uv = clamp_uv(uv - params.jitter / params.render_size, half, vec2<i32>(textureDimensions(shading)));
    let change = max(reactive, saturate(textureSampleLevel(shading, linear_clamp, change_uv, 0.0).r));
    let final_reactive = motion_divergence(uv, mv, depth);
    // UpdateAccumulation
    var accumulation = 0.0;
    let reprojected = uv + mv;
    if is_uv_inside(reprojected) && params.reset < 0.5 {
        accumulation = saturate(textureSampleLevel(accumulation_before, linear_clamp, clamp_uv(reprojected, size, size), 0.0).r);
    }
    accumulation = mix(accumulation, 0.0, change);
    accumulation = mix(accumulation, min(MIN_DISOCCLUSION_ACCUMULATION, accumulation), disoccluded);
    accumulation *= f32(round(accumulation * 100.0) > 1.0);
    textureStore(accumulation_out, p, vec4<f32>(saturate(accumulation + ACCUMULATION_ADDED_PER_FRAME)));
    textureStore(masks_out, p, vec4<f32>(final_reactive, disoccluded, change, accumulation));
    let lock = thin_feature_confidence(p);
    if lock > 0.01 {
        let at = hr_pos_from_lr_pos(p);
        if is_on_screen(at, upscale_size()) {
            textureStore(new_locks_out, at, vec4<f32>(lock, 0.0, 0.0, 0.0));
        }
    }
}

// ---- luma instability (ffx_fsr3upscaler_luma_instability.h) ----

@compute @workgroup_size(8, 8)
fn luma_instability(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = render_size();
    let p = vec2<i32>(id.xy);
    if !is_on_screen(p, size) {
        return;
    }
    var history = vec4<f32>(0.0);
    var factor = 0.0;
    let mv = textureLoad(dilated_mv, p, 0).xy;
    let uv = (vec2<f32>(p) + 0.5) / params.render_size;
    let uv_now = uv + params.jitter / params.render_size;
    let reprojected = uv + params.previous_jitter / params.render_size + mv;
    if is_uv_inside(reprojected) {
        let m = textureSampleLevel(masks, linear_clamp, clamp_uv(uv_now, size, size), 0.0);
        let reactive = saturate(m.x);
        let disoccluded = saturate(m.y);
        let change = saturate(m.z);
        if saturate(m.w) > 0.9 {
            let now = textureSampleLevel(luma_now, linear_clamp, clamp_uv(uv_now, size, size), 0.0).r;
            history = textureSampleLevel(luma_history_before, linear_clamp, clamp_uv(reprojected, size, size), 0.0);
            // ComputeLumaInstabilityFactor
            var instability_now = 0.0;
            let diffs0 = now - history.x;
            let similarity0 = min_divided_by_max(now, history.x, 1.0);
            var most_similar = similarity0;
            if similarity0 < 1.0 {
                for (var i = 1; i <= 3; i++) {
                    if sign(diffs0) == sign(now - history[i]) {
                        most_similar = max(most_similar, min_divided_by_max(now, history[i], 0.0));
                    }
                }
                instability_now = f32(most_similar > similarity0);
            }
            history = vec4<f32>(now, history.x, history.y, history.z);
            factor = instability_now * f32(history.w != 0.0);
            factor *= (1.0 - saturate(velocity_4k(mv) / 20.0)) * (1.0 - disoccluded) * (1.0 - reactive) * (1.0 - change);
        }
    }
    textureStore(luma_history_out, p, history);
    textureStore(instability_out, p, vec4<f32>(factor));
}

// ---- accumulate (ffx_fsr3upscaler_accumulate.h, _upsample.h, _reproject.h, _sample.h) ----

fn lanczos2(x_in: f32) -> f32 {
    let x = min(abs(x_in), 2.0);
    let pi = 3.141592653589793;
    if abs(x) < EPSILON {
        return 1.0;
    }
    return (sin(pi * x) / (pi * x)) * (sin(0.5 * pi * x) / (0.5 * pi * x));
}

fn lanczos2_approx_sq(x2_in: f32) -> f32 {
    let x2 = min(x2_in, 4.0);
    let a = (2.0 / 5.0) * x2 - 1.0;
    let b = (1.0 / 4.0) * x2 - 1.0;
    return ((25.0 / 16.0) * a * a - (25.0 / 16.0 - 1.0)) * (b * b);
}

// The last frame's upscaled colour at `uv`: Lanczos 2 over 4 x 4 texels, kept within the middle four (the SDK's reference
// reprojection sampler).
fn history_sample(uv: vec2<f32>) -> vec4<f32> {
    let size = upscale_size();
    var at = uv * params.upscale_size - 0.5;
    let f = fract(at);
    at = clamp(at, vec2<f32>(0.0), vec2<f32>(size - 1));
    let base = vec2<i32>(floor(at));
    let wx = vec4<f32>(lanczos2(-1.0 - f.x), lanczos2(-f.x), lanczos2(1.0 - f.x), lanczos2(2.0 - f.x));
    let wy = vec4<f32>(lanczos2(-1.0 - f.y), lanczos2(-f.y), lanczos2(1.0 - f.y), lanczos2(2.0 - f.y));
    var rows = array<vec4<f32>, 4>();
    var ring_min = vec4<f32>(FP32_MAX);
    var ring_max = vec4<f32>(-FP32_MAX);
    for (var j = 0; j < 4; j++) {
        var row = vec4<f32>(0.0);
        for (var i = 0; i < 4; i++) {
            let q = clamp(base + vec2<i32>(i - 1, j - 1), vec2<i32>(1), size - 2);
            let c = textureLoad(history_before, q, 0);
            row += c * wx[i];
            if (i == 1 || i == 2) && (j == 1 || j == 2) {
                ring_min = min(ring_min, c);
                ring_max = max(ring_max, c);
            }
        }
        rows[j] = row / (wx.x + wx.y + wx.z + wx.w);
    }
    let c = (rows[0] * wy.x + rows[1] * wy.y + rows[2] * wy.z + rows[3] * wy.w) / (wy.x + wy.y + wy.z + wy.w);
    return clamp(c, ring_min, ring_max);
}

@compute @workgroup_size(8, 8)
fn accumulate(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = render_size();
    let p = vec2<i32>(id.xy);
    if !is_on_screen(p, upscale_size()) {
        return;
    }
    // InitPassData
    let hr_uv = (vec2<f32>(p) + 0.5) / params.upscale_size;
    let lr_uv_jittered = hr_uv + params.jitter / params.render_size;
    let lr_uv = clamp_uv(lr_uv_jittered, size, size);
    let mv = textureLoad(dilated_mv, clamp(vec2<i32>(hr_uv * params.render_size), vec2<i32>(0), size - 1), 0).xy;
    let velocity = velocity_4k(mv);
    let reprojected_uv = hr_uv + mv;
    let existing = is_uv_inside(reprojected_uv);
    let instability_factor = textureSampleLevel(instability, linear_clamp, clamp_uv(hr_uv, size, size), 0.0).r;
    let farthest_m = textureSampleLevel(farthest_half, linear_clamp, clamp_uv(lr_uv_jittered, size / 2, vec2<i32>(textureDimensions(farthest_half))), 0.0).r;
    let new_sample = !existing || params.frame_index == 0.0;
    let m = textureSampleLevel(masks, linear_clamp, lr_uv, 0.0);
    let reactive = saturate(m.x);
    let disoccluded = saturate(m.y);
    let change = saturate(m.z);
    var accumulation = saturate(m.w);
    accumulation *= f32(round(accumulation * 100.0) > 1.0);
    var upsampled = vec3<f32>(0.0);
    var upsampled_weight = 0.0;
    var history_colour = vec3<f32>(0.0);
    var history_weight = 1.0;
    var lock = 0.0;
    // ReprojectHistoryColor
    if existing && !new_sample {
        let h = history_sample(reprojected_uv);
        history_colour = rgb_to_ycocg(h.rgb);
        lock = h.w;
    }
    // UpdateLockStatus
    lock *= f32(!new_sample);
    let lifetime_decrease_factor = max(change, max(reactive, disoccluded));
    lock = max(0.0, lock - lifetime_decrease_factor * LOCK_MAX);
    let lock_contribution = saturate(saturate(lock - LOCK_THRESHOLD) * (LOCK_MAX - LOCK_THRESHOLD));
    let new_lock = textureLoad(new_locks, p).r * (1.0 - reactive);
    lock = clamp(lock + new_lock, 0.0, LOCK_MAX);
    lock = max(0.0, lock - (0.1 / params.jitter_phases) * (1.0 - lifetime_decrease_factor));
    lock *= f32(is_uv_inside(hr_uv - mv));
    // ComputeBaseAccumulationWeight
    history_weight = min(accumulation, mix(accumulation, 0.15, saturate(max(0.0, velocity) / 0.5)));
    // ComputeUpsampledColorAndWeight
    let downscale = params.render_size / params.upscale_size;
    let src_output = (vec2<f32>(p) + 0.5) * downscale;
    let src_input = vec2<i32>(floor(src_output));
    let src_unjittered = vec2<f32>(src_input) + 0.5 - params.jitter;
    let base_offset = src_unjittered - src_output;
    let flip = src_unjittered > src_output;
    let offset_tl = select(vec2<i32>(-1), vec2<i32>(-2), flip);
    let initial = accumulation == 0.0;
    let kernel_bias_max = min(1.99, 1.0 + (1.0 / downscale.x - 1.0));
    let kernel_bias_min = max(1.0, (1.0 + kernel_bias_max) * 0.3);
    let kernel_bias_weight = min(1.0 - disoccluded * 0.5, min(1.0 - change, saturate(history_weight * 5.0)));
    let kernel_bias = mix(kernel_bias_min, kernel_bias_max, kernel_bias_weight);
    var box_min = vec3<f32>(0.0);
    var box_max = vec3<f32>(0.0);
    var box_center = vec3<f32>(0.0);
    var box_vec = vec3<f32>(0.0);
    var box_weight = 0.0;
    for (var row = 0; row < 3; row++) {
        for (var col = 0; col < 3; col++) {
            let col_row = vec2<i32>(select(col, 3 - col, flip.x), select(row, 3 - row, flip.y));
            let src = src_input + offset_tl + col_row;
            let sample = rgb_to_ycocg(max(vec3<f32>(0.0), textureLoad(input_color, clamp_load(src, vec2<i32>(0), size), 0).rgb));
            let offset = base_offset + vec2<f32>(offset_tl + col_row);
            let on_screen = f32(is_on_screen(src, size));
            if !initial {
                let biased = offset * kernel_bias;
                let w = on_screen * lanczos2_approx_sq(dot(biased, biased));
                upsampled += sample * w;
                upsampled_weight += w;
            }
            let box_sample_weight = exp(-2.3 * dot(offset, offset)) * on_screen;
            if row == 0 && col == 0 {
                box_min = sample;
                box_max = sample;
                box_center = sample * box_sample_weight;
                box_vec = sample * sample * box_sample_weight;
                box_weight = box_sample_weight;
            } else {
                box_min = min(box_min, sample);
                box_max = max(box_max, sample);
                box_center += sample * box_sample_weight;
                box_vec += sample * sample * box_sample_weight;
                box_weight += box_sample_weight;
            }
        }
    }
    // RectificationBoxComputeVarianceBoxData
    box_weight = select(1.0, box_weight, abs(box_weight) > FP32_MIN);
    box_center /= box_weight;
    box_vec = sqrt(abs(box_vec / box_weight - box_center * box_center));
    upsampled_weight *= f32(upsampled_weight > EPSILON);
    if upsampled_weight > EPSILON {
        upsampled = clamp(upsampled / upsampled_weight, box_min, box_max);
        upsampled_weight *= AVERAGE_LANCZOS_WEIGHT_PER_FRAME;
    }
    if initial {
        upsampled = box_center;
        upsampled_weight = 1.0;
        history_weight = 0.0;
    }
    // RectifyHistory
    {
        let box_scale_t = max(saturate(velocity / 20.0), max(saturate(0.75 - farthest_m / 20.0), max(1.0 - accumulation, max(sqrt(reactive), change))));
        let scaled_box_vec = box_vec * vec3<f32>(1.7, 1.0, 1.0) * mix(3.0, 1.0, box_scale_t);
        let transformed = (history_colour - box_center) / max(scaled_box_vec, vec3<f32>(1.193e-7));
        if length(transformed) > 1.0 {
            let clamped = normalize(transformed) * scaled_box_vec + box_center;
            let history_contribution = max(instability_factor, lock_contribution) * accumulation * (1.0 - disoccluded);
            history_colour = mix(clamped, history_colour, saturate(history_contribution));
        }
    }
    // Accumulate
    history_weight *= f32(history_weight > FP16_MIN);
    history_weight = max(EPSILON, history_weight + upsampled_weight);
    let alpha = saturate(upsampled_weight / history_weight);
    let colour = max(ycocg_to_rgb(mix(history_colour, upsampled, alpha)), vec3<f32>(0.0));
    textureStore(history_out, p, vec4<f32>(colour, lock));
    textureStore(new_locks, p, vec4<f32>(0.0));
}
