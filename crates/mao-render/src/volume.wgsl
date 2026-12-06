// The client's own volumetric fog and light shafts (`Renderer::modern_fog`; not in the original, whose fog is a colour
// faded in by the distance alone): a thin mist lying in the low ground, lit by the sun where the sun reaches it and dark
// where something stands between, so the sunlight shows as shafts through the trees, past the buildings and round the
// characters; brightest looking towards the sun, and a little of the sky's light everywhere in it.
//
// After the scene is drawn, each pixel's way from the eye to what it shows (the depth copy, `depthcopy.wgsl`; out to
// `look.w` for the sky) is walked in `STEPS` steps (short near the eye, long far off), each step's start moved by a per-pixel pattern that turns each frame
// (the anti-aliasing blends it away). At each step the mist's density by its height over the ground round the eye, and
// whether the sun reaches the point (the shadow map, the meshes' own, `shadow_at` in `mesh.wgsl`; beyond the map the sun
// reaches everything): the light it scatters towards the eye is added, dimmed by the mist between, and the picture behind
// is dimmed by the whole way. Out: the scattered light, and in alpha what of the picture is left (blended as
// `light + picture × alpha`).

struct Volume {
    // the frame's (jittered) view and projection undone, a pixel's depth back to the world
    inverse: mat4x4<f32>,
    // width, height, the frame (the pattern's turn), the renderer's seconds
    info: vec4<f32>,
    // the mist's density at the ground (per metre), how fast it thins upwards (metres to a third), the ground's height
    // round the eye (world Z), how far the sky's pixels are walked
    look: vec4<f32>,
    // the sun's share (0 at night and under a full overcast), the sky light's share, how much forward the sun's light
    // scatters (the phase's g), the debugging view (1: the scattered light alone; 2: the walk's length by 100 m in red, the
    // depth in green, the sky in blue)
    light: vec4<f32>,
}

@group(1) @binding(0) var<uniform> u: Volume;
@group(1) @binding(1) var depth: texture_2d<f32>;
@group(2) @binding(0) var shadow_map: texture_depth_2d;
@group(2) @binding(1) var shadow_samp: sampler_comparison;

const STEPS: i32 = 32;

@vertex
fn vs_full(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    return vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 0.0, 1.0);
}

// Whether the sun reaches a point: one comparison in the shadow map (1 outside it, fading towards its edge).
fn sunlit(world: vec3<f32>) -> f32 {
    if globals.params.x < 0.5 {
        return 1.0;
    }
    let clip = globals.light_vp * vec4<f32>(world, 1.0);
    let uv = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    let lit = textureSampleCompareLevel(shadow_map, shadow_samp, uv, clip.z - 0.001);
    let edge = max(abs(clip.x), abs(clip.y));
    let inside = 1.0 - smoothstep(0.85, 1.0, edge);
    return mix(1.0, lit, inside * select(0.0, 1.0, clip.z > 0.0 && clip.z < 1.0));
}

// The mist's density at a height (world Z): thickest on the ground round the eye, thinning upwards, with a little left
// high up so the shafts show from above too.
fn density(z: f32) -> f32 {
    let over = max(z - u.look.z, 0.0);
    return u.look.x * (exp(-over / u.look.y) + 0.12);
}

// Henyey-Greenstein's phase: how much of the light scatters by the angle (its cosine) between its way and the eye's.
fn phase(cos_angle: f32, g: f32) -> f32 {
    let gg = g * g;
    return (1.0 - gg) / (4.0 * 3.14159265 * pow(max(1.0 + gg - 2.0 * g * cos_angle, 1.0e-4), 1.5));
}

@fragment
fn fs_volume(@builtin(position) position: vec4<f32>) -> @location(0) vec4<f32> {
    let at = vec2<i32>(position.xy);
    let d = textureLoad(depth, at, 0).r;
    let ndc = vec2<f32>((f32(at.x) + 0.5) / u.info.x * 2.0 - 1.0, 1.0 - (f32(at.y) + 0.5) / u.info.y * 2.0);
    let sky = d >= 0.99999;
    let far = u.inverse * vec4<f32>(ndc, select(d, 0.9999, sky), 1.0);
    let eye = globals.eye.xyz;
    let to = far.xyz / far.w - eye;
    var length_to = length(to);
    let way = to / max(length_to, 1.0e-4);
    if sky {
        length_to = u.look.w;
    }
    length_to = min(length_to, u.look.w);
    if u.light.w > 1.5 {
        return vec4<f32>(vec3<f32>(length_to / 100.0, d, f32(sky)), 0.0);
    }
    // (the walk's start moved by a pattern over the pixels, turned each frame)
    let jitter = fract(52.9829189 * fract(dot(position.xy + vec2<f32>(u.info.z * 5.588238, u.info.z * 3.1), vec2<f32>(0.06711056, 0.00583715))));
    // The light the mist scatters: the sun's (the scripts' when they light the world, the storms' and the clouds' taking
    // their share) and the sky's.
    let sun_dir = normalize(globals.light.xyz);
    var sun_colour = vec3<f32>(0.60, 0.56, 0.48) * day();
    var sky_colour = shown_to_light(globals.horizon.rgb) * 0.5 + max(globals.ambient.rgb, vec3<f32>(0.0)) * 0.5;
    if scripted() {
        sun_colour = globals.script_sun.rgb;
        sky_colour = max(globals.script_ambient.rgb, globals.ambient.rgb);
    }
    if storm_on() {
        sun_colour = sun_colour * storm_sun();
        sky_colour = storm_ambient(sky_colour);
    }
    let cos_angle = dot(way, sun_dir);
    let sun_phase = mix(phase(cos_angle, u.light.z), 1.0 / (4.0 * 3.14159265), 0.25) * 4.0 * 3.14159265;
    let sun_light = sun_colour * u.light.x * sun_phase;
    let sky_light = sky_colour * u.light.y;
    var left = 1.0;
    var light = vec3<f32>(0.0);
    // (the steps crowd near the eye, where the shafts are thin and the shadow map is: the i-th ends at the square of
    // its share of the way)
    for (var i = 0; i < STEPS; i = i + 1) {
        let a = f32(i) / f32(STEPS);
        let b = f32(i + 1) / f32(STEPS);
        let start = a * a * length_to;
        let step = b * b * length_to - start;
        let t = start + jitter * step;
        let p = eye + way * t;
        let sigma = density(p.z);
        let through = exp(-sigma * step);
        // (the light scattered within the step, of which `left` reaches the eye; integrated over the step as the mist
        // takes its own share)
        let scattered = (sun_light * sunlit(p) + sky_light) * (1.0 - through);
        light = light + scattered * left;
        left = left * through;
        if left < 0.01 {
            break;
        }
    }
    if u.light.w > 0.5 {
        return vec4<f32>(light, 0.0);
    }
    return vec4<f32>(light, left);
}
