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
    // The client's own lightning light (`Scene::flash`): rgb the flash's light (its colour times its strength now), w 1
    // while one is lit; and its place (world, Z up) with w how far its direct light carries.
    flash: vec4<f32>,
    flash_at: vec4<f32>,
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
    // The client's own underwater look (`Renderer::modern_underwater`): x the surface's height over the eye (as drawn,
    // raised), y 1 while the camera is under water and the look is on, z how far one sees through the water (metres),
    // w how strongly the sunlight shows through it (the day's light, 0 to 1).
    water: vec4<f32>,
    // rgb: the light the water itself scatters back where the sun is full on it (its colour); w: a debugging view
    // (`MAO_UNDERWATER_DEBUG`: 1 the caustics, 2 no shafts, 3 the shafts alone, 4 no water between the eye and the world).
    medium: vec4<f32>,
    // This frame's view and projection without the jitter, inverted (a sky pixel's way into the world).
    inverse_vp: mat4x4<f32>,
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

// A lightning strike's light on a surface (the client's own, `Scene::flash`): the whole sky lit, from above, on
// everything; and the strike's own light from where it struck, fading with the distance. (No shadows: a roof does not
// keep it out.)
fn flash_light(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    if globals.flash.w < 0.5 {
        return vec3<f32>(0.0);
    }
    let to = globals.flash_at.xyz - world;
    let d = length(to);
    let l = to / max(d, 0.001);
    let x = d / globals.flash_at.w;
    let near = 1.0 / (1.0 + x * x);
    let sky = (n.z * 0.5 + 0.5) * 0.35;
    let direct = (abs(dot(n, l)) * 0.75 + 0.25) * near;
    return globals.flash.rgb * (sky + direct);
}

// A lightning strike's light in the sky, looking along `dir`: the clouds lit all over, brighter overhead, and a glow
// round where it struck.
fn sky_flash(dir: vec3<f32>) -> vec3<f32> {
    if globals.flash.w < 0.5 {
        return vec3<f32>(0.0);
    }
    let toward = normalize(globals.flash_at.xyz - globals.eye.xyz);
    let facing = max(dot(dir, toward), 0.0);
    let glow = 0.55 * pow(facing, 3.0) + 0.8 * pow(facing, 24.0);
    let up = clamp(dir.z * 1.5 + 0.4, 0.0, 1.0);
    return globals.flash.rgb * (0.35 * up + glow);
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

// ---- The client's own underwater look (`Renderer::modern_underwater`) ----
//
// The water between the eye and what it sees takes the light away channel by channel (the red within a few metres, the
// blue last) and glows with its own colour where the sun reaches into it; the sunlight comes down dimmer the deeper it
// goes, rippled by the waves into a moving net of caustics on whatever it falls on, and lights the water itself in
// shafts that slant down the sun's way.

fn under_water() -> bool {
    return globals.water.y > 0.5;
}

// The way to the sun from under the water: its light bent steeper at the surface (Snell's law, water at 1.33).
fn sun_in_water() -> vec3<f32> {
    let l = normalize(vec3<f32>(globals.light.xy, max(globals.light.z, 0.15)));
    let h = l.xy / 1.33;
    return vec3<f32>(h, sqrt(max(1.0 - dot(h, h), 0.0)));
}

// How fast the water takes the light along a line, per metre and channel: after `water.z` metres a twentieth of the green
// is left, less of the red, a little more of the blue.
fn water_extinction() -> vec3<f32> {
    return vec3<f32>(2.4, 1.0, 0.75) * (3.0 / max(globals.water.z, 1.0));
}

// How deep a point lies under the surface.
fn water_depth(p: vec3<f32>) -> f32 {
    return max(globals.water.x - p.z, 0.0);
}

// The sunlight left at a depth: it comes down the slanting way, scattered as it goes, so it dims slower than a line of sight.
fn light_at_depth(depth: f32) -> vec3<f32> {
    return exp(-water_extinction() * 0.35 * depth / max(sun_in_water().z, 0.5));
}

// The water's own colour at a depth: the light it scatters back, dimmed as the light that reaches it is (a little kept at
// night and in the deeps, the moon's and the sky's).
fn water_glow(depth: f32) -> vec3<f32> {
    return globals.medium.rgb * (light_at_depth(depth) * globals.water.w + vec3<f32>(0.05));
}

// A pixel's own fraction, for the steps of the shafts: the steps' banding becomes a fine grain the temporal anti-aliasing
// smooths away (white, so it shows no pattern without it).
fn water_grain(pixel: vec2<f32>) -> f32 {
    return water_hash(floor(pixel)).x;
}

// Two numbers 0..1 for a whole-numbered point: integer mixing (the PCG family's two-dimensional step), cheaper than
// trigonometry.
fn water_hash(p: vec2<f32>) -> vec2<f32> {
    var v = bitcast<vec2<u32>>(vec2<i32>(p)) * 1664525u + vec2<u32>(1013904223u);
    v.x = v.x + v.y * 1664525u;
    v.y = v.y + v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    v.x = v.x + v.y * 1664525u;
    v.y = v.y + v.x * 1664525u;
    v = v ^ (v >> vec2<u32>(16u));
    return vec2<f32>(v >> vec2<u32>(8u)) / 16777216.0;
}

// A net of light: bright threads along the edges between cells whose middles wander slowly (where the light the waves
// bend gathers). `sharpness` is how thin the threads are.
fn caustic_net(p: vec2<f32>, t: f32, sharpness: f32) -> f32 {
    let cell = floor(p);
    let f = p - cell;
    var d1 = 9.0;
    var d2 = 9.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let o = vec2<f32>(f32(i), f32(j));
            let h = water_hash(cell + o);
            let wander = sin(vec2<f32>(t * (0.7 + 0.5 * h.y), t * (0.6 + 0.5 * h.x)) + 6.2832 * h + vec2<f32>(0.0, 1.5708));
            let d = length(o + vec2<f32>(0.5) + 0.38 * wander - f);
            if d < d1 {
                d2 = d1;
                d1 = d;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    return exp(-(d2 - d1) * sharpness);
}

// Where the light reaching a point came in through the surface: back up the sun's way.
fn water_entry(p: vec3<f32>) -> vec2<f32> {
    let s = sun_in_water();
    return p.xy + s.xy / s.z * water_depth(p);
}

// The caustics on a point: how much of the sun's light falls there, about 1 on average. Two nets drift across each other
// where its light came in; deeper down they blur out (the light from the waves' many slopes overlaps), and far from the
// eye they fade to their average (they would only shimmer).
fn caustics(p: vec3<f32>) -> f32 {
    let t = globals.player.w;
    let entry = water_entry(p);
    let a = caustic_net(entry * 0.6, t * 0.9, 7.0);
    let b = caustic_net(entry * 0.83 + vec2<f32>(17.3, 5.1), 3.0 - t * 0.7, 7.0);
    let net = min(0.45 + (a * 0.55 + a * b * 1.6) * 3.2, 3.0);
    let clear = exp(-water_depth(p) / 30.0) * (1.0 - smoothstep(20.0, 60.0, distance(p, globals.eye.xyz)));
    return mix(1.0, net, clear);
}

// How strongly the shafts show against the water's glow.
const SHAFT_GAIN: f32 = 0.25;

// The light shafts along a line of sight `dir` as far as `reach`: the sunlight the water scatters toward the eye, marched in
// eight steps over the nearest 40 metres, each lit by the soft net where its light came in, dimmed by its depth and by the
// water between it and the eye; strongest looking toward the sun (the water scatters forward).
fn light_shafts(dir: vec3<f32>, reach: f32, grain: f32) -> vec3<f32> {
    let eye = globals.eye.xyz;
    let length_ = min(reach, 40.0);
    let dt = length_ / 8.0;
    let ext = water_extinction();
    let t = globals.player.w;
    var sum = vec3<f32>(0.0);
    for (var i = 0; i < 8; i = i + 1) {
        let along = dt * (f32(i) + grain);
        let p = eye + dir * along;
        if p.z > globals.water.x {
            break;
        }
        let entry = water_entry(p);
        let beam = smoothstep(0.45, 0.95, caustic_net(entry * 0.11, t * 0.3, 4.0));
        sum = sum + beam * light_at_depth(water_depth(p)) * exp(-ext * along);
    }
    if globals.medium.w > 1.5 && globals.medium.w < 2.5 {
        return vec3<f32>(0.0);
    }
    let toward = max(dot(dir, sun_in_water()), 0.0);
    let phase = 0.12 + 2.0 * pow(toward, 4.0);
    return sum * dt * globals.medium.rgb * globals.water.w * phase * SHAFT_GAIN;
}

// A colour seen through the water from the eye: what survives of it, the water's glow in its place, and the shafts on top.
fn through_water(colour: vec3<f32>, world: vec3<f32>, grain: f32) -> vec3<f32> {
    let eye = globals.eye.xyz;
    let d = distance(world, eye);
    let dir = (world - eye) / max(d, 1e-4);
    var kept = exp(-water_extinction() * d);
    if globals.medium.w > 3.5 {
        kept = vec3<f32>(1.0);
    } else if globals.medium.w > 2.5 {
        return light_shafts(dir, d, grain);
    }
    let glow = water_glow(water_depth(eye + dir * min(d * 0.5, globals.water.z * 0.3)));
    return colour * kept + glow * (vec3<f32>(1.0) - kept) + light_shafts(dir, d, grain);
}

// The water as far as the eye sees along `dir` (where nothing stands): its glow and the shafts.
fn water_beyond(dir: vec3<f32>, grain: f32) -> vec3<f32> {
    let glow = water_glow(water_depth(globals.eye.xyz + dir * globals.water.z * 0.3));
    return glow + light_shafts(dir, 1.0e6, grain);
}
