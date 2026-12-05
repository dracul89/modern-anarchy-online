// The frame's globals, shared by every scene shader (`mesh.wgsl`, `liquid.wgsl`); the Rust side is `Globals` in lib.rs.
struct Globals {
    view_proj: mat4x4<f32>,
    // The sun's view and projection (the shadow map's).
    light_vp: mat4x4<f32>,
    light: vec4<f32>,
    // xyz: the player (world, Z up); w: seconds since the renderer started.
    player: vec4<f32>,
    // xyz: the eye; w: where the area's fog starts.
    eye: vec4<f32>,
    // rgb: the sky at the horizon; w: where the area's fog ends.
    horizon: vec4<f32>,
    // rgb: the sky overhead; w: 1 when backdrops are drawn over the sky (it is written as they are, `particle.wgsl`).
    zenith: vec4<f32>,
    // x: 1 when shadows are drawn; y: a shadow texel in world units;
    // z: the water's level; w: 1 when there is water.
    params: vec4<f32>,
    // The water's box: min x, min y, max x, max y.
    rect: vec4<f32>,
    // The camera's right and up (world, Z up), for sprites that face it.
    right: vec4<f32>,
    up: vec4<f32>,
    // rgb: the area's ambient light (kept per channel at its maximum against the sky light); w: the day's intensity.
    ambient: vec4<f32>,
    // rgb: the fog's colour; w: 1 when the area has a fog (not scaled by the day: it was scaled by the fog light already), 0
    // for none.
    fog: vec4<f32>,
    // The effect scripts' lighting (the environment light's): rgb the ground light's colour, w 1 when it is given; and the
    // ambient light's colour.
    script_sun: vec4<f32>,
    script_ambient: vec4<f32>,
    // For the motion buffer (temporal anti-aliasing): this frame's view and projection without the jitter, and the last frame's.
    current_vp: mat4x4<f32>,
    previous_vp: mat4x4<f32>,
    // x: the textures' mip bias (the logarithm of the drawing scale: 0 at the window's size, -1 at a half).
    detail: vec4<f32>,
    // The client's own lighting (`Renderer::modern_lighting`): x the lamps in `lights`, y 1 inside a playfield of rooms,
    // z 1 when the lamps light the scene, w how much of their light shows.
    lighting: vec4<f32>,
    // The lamps, two entries each: the place (world, Z up) and the reach; the colour and the strength.
    lights: array<vec4<f32>, 64>,
}

// The lamps' light at a point with that normal (the client's own lighting): each fades smoothly from its middle to its
// reach, and lights a face turned to it (either side: the meshes' winding is not relied on) more than one edge-on, a
// little wrapped round so nothing goes flat black beside a lamp.
// How bright a lamp is at its own place, against the white a lit surface is drawn at.
const LAMP_GAIN: f32 = 2.0;
const LAMP_TOP: f32 = 0.9;

fn lamp_light(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let count = u32(globals.lighting.x);
    for (var i = 0u; i < count; i = i + 1u) {
        let place = globals.lights[2u * i];
        let colour = globals.lights[2u * i + 1u];
        let to_lamp = place.xyz - world;
        let d = length(to_lamp);
        if d >= place.w {
            continue;
        }
        let x = d / place.w;
        let fall = (1.0 - x * x) * (1.0 - x * x) / (1.0 + 4.0 * x * x);
        let l = to_lamp / max(d, 0.001);
        let facing = abs(dot(n, l)) * 0.5 + 0.5;
        sum = sum + colour.rgb * colour.w * fall * facing;
    }
    // (many lamps in reach, a lit corridor's row of them, add up to a glow, not to white: a soft limit at LAMP_TOP)
    let light = sum * globals.lighting.w * LAMP_GAIN;
    return LAMP_TOP * (vec3<f32>(1.0) - exp(-light / LAMP_TOP));
}

// Whether the effect scripts light the world (their colours already follow the day).
fn scripted() -> bool {
    return globals.script_sun.w > 0.5;
}

// The day's light: the sky light, the sun and the sky keep a fifth at night so the world stays visible (the original's
// night comes from its own night sky and lights, which are not ported).
fn day() -> f32 {
    return mix(0.2, 1.0, globals.ambient.w);
}

// The fog's colour: the gathered `VisualFog_t` fog's (the area's fogs and the effect scripts' atmosphere; with none the
// world is clear to the far plane, and `fog.w` is 0).
fn fog_colour() -> vec3<f32> {
    return globals.fog.rgb;
}

// A colour as shown (the game's own numbers, what Direct3D wrote to the screen) and the light the renderer works in:
// the sRGB curve both ways.
fn shown_to_light(c: vec3<f32>) -> vec3<f32> {
    let x = max(c, vec3<f32>(0.0));
    return select(pow((x + 0.055) / 1.055, vec3<f32>(2.4)), x / 12.92, x <= vec3<f32>(0.04045));
}

fn light_to_shown(c: vec3<f32>) -> vec3<f32> {
    let x = max(c, vec3<f32>(0.0));
    return select(1.055 * pow(x, vec3<f32>(1.0 / 2.4)) - 0.055, x * 12.92, x <= vec3<f32>(0.0031308));
}

// A colour faded into the fog by `amount`, as Direct3D did it: the fog's colour is a colour as shown, and the two are
// mixed as shown colours. (Mixed as light, and the fog's numbers taken for light, a fog of two fifths over dark land came
// out a pale grey nearly as bright as the full fog: the far land and the Shadowlands' sky were washed out.)
fn fogged_by(colour: vec3<f32>, amount: f32) -> vec3<f32> {
    if amount <= 0.0 {
        return colour;
    }
    return shown_to_light(mix(light_to_shown(colour), fog_colour(), amount));
}

@group(0) @binding(0) var<uniform> globals: Globals;
