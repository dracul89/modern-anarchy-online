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
    // x: the textures' mip bias (the logarithm of the drawing scale: 0 at the window's size, -1 at a half); y: how far past
    // white a texture's own light shines (`Renderer::modern_bloom`, so the glow finds it), 0 without.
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
    // The client's own storms (`Scene::storm`): x how hard it rains (0 to 1), y how thick the blown dust is, zw the wind
    // over the ground (world x and y, metres a second).
    storm: vec4<f32>,
    // rgb: the storm's haze colour (as light, lit by the day); w: the ground's height round the eye.
    storm_haze: vec4<f32>,
    // The client's own storm skies (`Storm::clouds`): x how much of the sky the cloud deck covers (0 for none), y its base
    // (world Z), zw how far the wind aloft has carried it (metres).
    clouds: vec4<f32>,
    // The wind in the plants (`Scene::plant_wind`, the client's own): xy the wind over the ground (world x and y, metres a
    // second), z the caller's clock now (seconds), w that clock the last frame. All 0 without it: the plants stand still.
    sway: vec4<f32>,
    // The original's zone lights (`zone_light`): x how many are given.
    zone_count: vec4<f32>,
    // Three entries each: the place (world, Z up) and the range; the colour; Direct3D's attenuation numbers.
    zone_lights: array<vec4<f32>, 48>,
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

// The original's zone lights on a surface (`VisualMesh_t::SetLight`'s Direct3D point lights): each its colour by how
// the face turns to it, falling as 1 / (a0 + a1 d + a2 d²), out to its range. Direct3D 7 lit by the vertex; this by the
// pixel. Added with the rest of the original's light, before its clamp.
fn zone_light(world: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    var sum = vec3<f32>(0.0);
    let count = u32(globals.zone_count.x);
    for (var i = 0u; i < count; i = i + 1u) {
        let place = globals.zone_lights[3u * i];
        let to_light = place.xyz - world;
        let d = length(to_light);
        if d >= place.w {
            continue;
        }
        let a = globals.zone_lights[3u * i + 2u];
        let fall = 1.0 / max(a.x + a.y * d + a.z * d * d, 0.001);
        let facing = max(dot(n, to_light / max(d, 0.001)), 0.0);
        sum = sum + globals.zone_lights[3u * i + 1u].rgb * fall * facing;
    }
    return sum;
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
// The storm noise's cells (`noise::cells`), for `storm_noise`.
@group(0) @binding(1) var storm_cells: texture_2d<f32>;
@group(0) @binding(2) var storm_cells_sampler: sampler;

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

// ---- The client's own storms (`Scene::storm`) ----
//
// Rain wets what it falls on (darker, glossy, puddles in the low places, rings and splashes near the eye where the drops
// land) and hangs a grey haze in drifting curtains; blown dust (a sand storm, the dust storm, fallout) hangs a haze that
// is thickest at the ground, billows as the wind drives it and streams over the ground in snakes of sand. Both take the
// sun's light away and colour what is left.

fn storm_on() -> bool {
    return globals.storm.x > 0.001 || globals.storm.y > 0.001;
}

// Smooth noise 0..1 over whole-numbered cells, and three octaves of it. The cells' values are the storm noise's texels
// (`noise::cells`, repeating every 256 cells): read with the linear filter at the cell's corner moved by the smoothed
// fraction, one read blends the four corners as `mix(mix(a, b, u.x), mix(c, d, u.x), u.y)` would. (Until 2026-12-06 the
// four corners were hashed here, per pixel: a storm's haze, cloud shadows, puddles and deck took 6 ms a frame at 2560
// by 1440 on an integrated card.)
fn storm_noise(p: vec2<f32>) -> f32 {
    let i = floor(p);
    let f = p - i;
    let u = f * f * (3.0 - 2.0 * f);
    // (the cell taken round the 256 first, so a far place keeps its precision)
    let cell = i - 256.0 * floor(i / 256.0);
    return textureSampleLevel(storm_cells, storm_cells_sampler, (cell + u + 0.5) / 256.0, 0.0).r;
}

fn storm_fbm(p: vec2<f32>) -> f32 {
    return storm_noise(p) * 0.55 + storm_noise(p * 2.13 + vec2<f32>(5.2, 1.3)) * 0.3 + storm_noise(p * 4.37 + vec2<f32>(1.7, 9.2)) * 0.15;
}

// How much haze lies along `d` metres from the eye the way `dir` in a layer `k` thick a metre at the ground, thinning
// upward by e every `h` metres (the integral of the layer's density along the line).
fn storm_depth(k: f32, h: f32, dir: vec3<f32>, d: f32) -> f32 {
    let h0 = globals.eye.z - globals.storm_haze.w;
    let start = exp(-clamp(h0, -5.0, 2000.0) / h);
    let rise = dir.z * d;
    if abs(rise) < 0.01 * h {
        return k * start * d;
    }
    let end = exp(-clamp(h0 + rise, -5.0, 2000.0) / h);
    return k * h * d / rise * (start - end);
}

// The dust's two layers (a thick one low down that the wind drags along the ground, a thinner one reaching high) and the
// rain's, how much of each lies along a line of sight.
fn storm_dust_depth(dir: vec3<f32>, d: f32) -> f32 {
    let dust = globals.storm.y;
    return storm_depth(dust * 0.016, 14.0, dir, d) + storm_depth(dust * 0.006, 220.0, dir, d);
}

fn storm_rain_depth(dir: vec3<f32>, d: f32) -> f32 {
    return storm_depth(globals.storm.x * 0.0065, 170.0, dir, d);
}

// The haze's colour looking along `dir`: its own, lit, brighter toward the sun (it scatters the light forward).
fn storm_haze_colour(dir: vec3<f32>) -> vec3<f32> {
    let toward = max(dot(dir, normalize(globals.light.xyz)), 0.0);
    let glow = 1.0 + (0.45 * pow(toward, 4.0) + 0.7 * pow(toward, 32.0)) * globals.ambient.w;
    return globals.storm_haze.rgb * glow;
}

// The storm between the eye and a point `d` away along `dir`: rgb the haze's colour, a how much of the point it hides.
// The haze drifts with the wind: billows of dust and curtains of rain, sampled halfway along the line and at its end.
fn storm_haze(dir: vec3<f32>, d: f32) -> vec4<f32> {
    let t = globals.player.w;
    let drift = globals.storm.zw * t;
    let reach = min(d, 260.0);
    // (the points' heights skew the noise, so a column of the screen does not share one value; far off, where many billows
    // lie along the line, they even out)
    let m = globals.eye.xyz + dir * reach * 0.5;
    let e = globals.eye.xyz + dir * reach;
    let mid = m.xy - drift + vec2<f32>(m.z * 1.7, -m.z * 1.3);
    let end = e.xy - drift + vec2<f32>(e.z * 1.7, -e.z * 1.3);
    let even = smoothstep(120.0, 500.0, d);
    let billow = mix(0.2 + 1.6 * smoothstep(0.2, 0.8, storm_fbm(mid * 0.022) * 0.5 + storm_fbm(end * 0.03 + vec2<f32>(3.1, 7.7)) * 0.5), 1.0, even);
    let curtains = mix(0.55 + 0.9 * storm_fbm(vec2<f32>((mid.x + mid.y) * 0.025, t * 0.04 + m.z * 0.01)), 1.0, even);
    let depth = storm_dust_depth(dir, d) * billow + storm_rain_depth(dir, d) * curtains;
    return vec4<f32>(storm_haze_colour(dir), 1.0 - exp(-depth));
}

// The storm looking at the sky along `dir` (no billows: the sky's draws and backdrops agree with one another).
fn storm_sky_haze(dir: vec3<f32>) -> vec4<f32> {
    let depth = storm_dust_depth(dir, 1.0e5) + storm_rain_depth(dir, 1.0e5);
    return vec4<f32>(storm_haze_colour(dir), 1.0 - exp(-depth));
}

// The sun's light as the storm lets it through: the rain's clouds take most of it, the dust more and tints the rest.
fn storm_sun() -> vec3<f32> {
    let haze = globals.storm_haze.rgb;
    let hue = haze / max(max(haze.r, max(haze.g, haze.b)), 0.001);
    return (1.0 - 0.6 * globals.storm.x) * mix(vec3<f32>(1.0), hue, globals.storm.y) * (1.0 - 0.7 * globals.storm.y);
}

// The sky's light as the storm lets it through: tinted by the dust, a little dimmer under the rain.
fn storm_ambient(ambient: vec3<f32>) -> vec3<f32> {
    let haze = globals.storm_haze.rgb;
    let hue = haze / max(max(haze.r, max(haze.g, haze.b)), 0.001);
    let level = dot(ambient, vec3<f32>(0.3, 0.55, 0.15));
    return mix(ambient, level * hue * 1.15, 0.65 * globals.storm.y) * (1.0 - 0.15 * globals.storm.x);
}

// How wet a surface is: x the whole (what faces up soaked, walls a little), y the puddles (the low, flat places).
fn rain_wetness(world: vec3<f32>, n: vec3<f32>) -> vec2<f32> {
    let rain = globals.storm.x;
    let up = smoothstep(0.35, 0.85, n.z);
    // (puddles lie only on the flat, and are not drawn far off, where they would read as patches of snow)
    let flat_ = smoothstep(0.93, 0.98, n.z) * (1.0 - smoothstep(35.0, 90.0, distance(world, globals.eye.xyz)));
    let puddle = smoothstep(0.56, 0.66, storm_fbm(world.xy * 0.3)) * flat_ * smoothstep(0.25, 0.8, rain);
    return vec2<f32>(rain * mix(0.4, 1.0, up), puddle);
}

// The drops landing round a point (on a flat surface): xy the tilt of the rings they spread in, z the splashes' light.
// One drop a cell of a third of a metre in a little under a second, fewer in lighter rain.
fn rain_drops(p: vec2<f32>, t: f32) -> vec3<f32> {
    let g = p * 3.0;
    let c = floor(g);
    var tilt = vec2<f32>(0.0);
    var splash = 0.0;
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let o = c + vec2<f32>(f32(i), f32(j));
            let h = water_hash(o);
            let h2 = water_hash(o + vec2<f32>(31.0, 17.0));
            if h2.x > globals.storm.x * 1.1 {
                continue;
            }
            let rate = 0.9 + 0.5 * h2.x;
            let age = fract(t * rate + h2.y);
            let off = g - (o + h);
            let r = length(off);
            let x = (r - age * 1.1) / 0.09;
            let ring = exp(-x * x) * (1.0 - age) * (1.0 - age);
            tilt = tilt + off / max(r, 0.001) * ring;
            splash = splash + exp(-r * r / 0.04) * (1.0 - smoothstep(0.0, 0.12, age));
        }
    }
    return vec3<f32>(tilt, splash);
}

// The sky's light along `dir` (what a wet surface mirrors): the day's sky, under the storm's haze.
fn storm_sky_light(dir: vec3<f32>) -> vec3<f32> {
    var sky = mix(globals.horizon.rgb, globals.zenith.rgb, pow(clamp(dir.z, 0.0, 1.0), 0.8)) * day();
    if scripted() {
        sky = shown_to_light(globals.horizon.rgb) * 0.8;
    }
    let haze = storm_sky_haze(vec3<f32>(dir.xy, max(dir.z, 0.02)));
    return mix(sky, haze.rgb, haze.a);
}

// A surface's colour under the rain: its wet gloss mirroring the sky (strongest at grazing angles and in the puddles,
// whose rings tilt it), and the splashes. `colour` is lit; `wet` from `rain_wetness`.
fn rain_on(colour: vec3<f32>, world: vec3<f32>, n: vec3<f32>, wet: vec2<f32>) -> vec3<f32> {
    let to_eye = globals.eye.xyz - world;
    let dist = length(to_eye);
    let v = to_eye / max(dist, 0.001);
    let near = 1.0 - smoothstep(18.0, 45.0, dist);
    var drops = vec3<f32>(0.0);
    if near > 0.0 && n.z > 0.35 {
        drops = rain_drops(world.xy, globals.player.w) * near;
    }
    let flat_ = normalize(vec3<f32>(-drops.xy * 0.5, 1.0));
    let surface = normalize(mix(n, flat_, wet.y));
    let facing = max(dot(surface, v), 0.0);
    let fresnel = max(0.04 + 0.96 * pow(1.0 - facing, 5.0), 0.2 * wet.y);
    let gloss = clamp(wet.x * 0.6 + wet.y, 0.0, 1.0);
    let mirrored = storm_sky_light(reflect(-v, surface));
    let shine = fresnel * gloss;
    return colour * (1.0 - shine) + mirrored * shine + storm_haze_colour(-v) * (2.5 * min(drops.z, 1.0) + 0.6 * wet.y * min(length(drops.xy), 1.0)) * smoothstep(0.35, 0.85, n.z);
}

// Sand blown over the ground at a point: long streaks along the wind racing with it, on what faces up, near the eye.
fn sand_streams(world: vec3<f32>, n: vec3<f32>) -> f32 {
    let dust = globals.storm.y;
    if dust <= 0.001 {
        return 0.0;
    }
    let w = globals.storm.zw;
    let speed = length(w);
    let along = select(vec2<f32>(1.0, 0.0), w / speed, speed > 0.01);
    let across = vec2<f32>(-along.y, along.x);
    let t = globals.player.w;
    let u = dot(world.xy, along) - t * speed * 1.3;
    let v = dot(world.xy, across);
    let s = storm_noise(vec2<f32>(u * 0.2, v * 1.7)) * 0.6 + storm_noise(vec2<f32>(u * 0.45 + 4.0, v * 3.9)) * 0.4;
    // (in gusts: patches of the ground where it streams, drifting with the wind)
    let gust = smoothstep(0.4, 0.75, storm_noise((world.xy - w * t * 0.6) * 0.045));
    let streak = smoothstep(0.5, 0.85, s) * gust;
    let up = smoothstep(0.3, 0.75, n.z);
    let near = 1.0 - smoothstep(30.0, 110.0, distance(world, globals.eye.xyz));
    return streak * up * near * dust * 0.6;
}

// The client's own storm skies (`Scene::storm`'s clouds, the "Modern" storms setting): a deck of cloud over the sky that
// thickens with the weather's clouds and its rain, from broken cloud to a dark overcast, drifting with the wind aloft and
// slowly changing shape. Its undersides go dark where it is thick; its thin edges catch the sun; a lightning strike lights
// it from inside round the strike; ragged scud races under it in the rain; and its shadows cross the ground.

fn clouds_on() -> bool {
    return globals.clouds.x > 0.001;
}

// The deck's base over the eye (metres): never nearer than 150 above it, so a camera high in the air still looks up at it.
fn cloud_height() -> f32 {
    return max(globals.clouds.y - globals.eye.z, 150.0);
}

// Five octaves of noise, each turned against the last so no grid shows.
fn cloud_fbm(p: vec2<f32>) -> f32 {
    var q = p;
    var sum = 0.0;
    var weight = 0.5;
    var total = 0.0;
    for (var i = 0; i < 5; i = i + 1) {
        sum = sum + storm_noise(q) * weight;
        total = total + weight;
        q = vec2<f32>(q.x * 1.6 - q.y * 1.2, q.x * 1.2 + q.y * 1.6) + vec2<f32>(3.7, 1.9);
        weight = weight * 0.5;
    }
    return sum / total;
}

// The deck at a point of its base (world x and y, already carried by the wind): x how much cloud is there (0 to 1), y how
// thick it is (what darkens its underside).
fn cloud_density(xy: vec2<f32>, cover: f32) -> vec2<f32> {
    let t = globals.player.w;
    // (the clouds' size goes with the deck's height over the ground: a low deck's billows are smaller, so it looks as
    // broad overhead as a high one)
    let p = xy * (0.6 / max(globals.clouds.y - globals.storm_haze.w, 200.0));
    // (the shapes warped by a slower noise that itself drifts, so the clouds billow and change as they go)
    let warp = vec2<f32>(storm_fbm(p * 0.6 + vec2<f32>(t * 0.004, 1.3)), storm_fbm(p * 0.6 + vec2<f32>(7.1, -t * 0.003)));
    let n = cloud_fbm(p + (warp - 0.5) * 1.4);
    let edge = 0.62 - 0.6 * cover;
    let amount = smoothstep(edge, edge + 0.16, n);
    let thick = smoothstep(edge + 0.05, edge + 0.45, n) * (0.35 + 0.65 * cover);
    return vec2<f32>(amount, thick);
}

// How much of the sun's light the deck takes at a point of the world: its shadow (the deck where the sun's ray through
// the point meets it), a little even where the sky is clear of it overhead (the light it scatters away).
fn cloud_shade(world: vec3<f32>) -> f32 {
    if !clouds_on() {
        return 0.0;
    }
    let cover = globals.clouds.x;
    let sun = normalize(globals.light.xyz);
    let up = max(globals.clouds.y - world.z, 150.0);
    let along = sun.xy / max(sun.z, 0.15) * up;
    let d = cloud_density(world.xy + along + globals.clouds.zw, cover);
    return clamp(d.x * (0.55 + 0.4 * d.y) + 0.25 * cover * cover, 0.0, 0.92);
}

// The colour of the deck's underside by day (as light): pale grey where thin, a slate grey where thick; darker in rain.
fn cloud_colour(thick: f32) -> vec3<f32> {
    let pale = vec3<f32>(0.56, 0.58, 0.62);
    let dark = vec3<f32>(0.085, 0.092, 0.11);
    let rain = globals.storm.x;
    return mix(pale, dark, clamp(thick * (0.8 + 0.4 * rain), 0.0, 1.0));
}

// The deck looking along `dir` from the eye: rgb its light (premultiplied by its alpha), a how much of what is behind it
// it hides.
fn storm_clouds(dir: vec3<f32>) -> vec4<f32> {
    if !clouds_on() || dir.z <= -0.02 {
        return vec4<f32>(0.0);
    }
    let cover = globals.clouds.x;
    let height = cloud_height();
    // (the base bends away toward the horizon as over a round world, so it meets the horizon a few kilometres off instead
    // of running flat out to nowhere)
    let up = max(dir.z, 0.0);
    let reach = height / (up + 0.045);
    let at = globals.eye.xy + dir.xy * reach;
    // (toward the horizon the deck's gaps close up, as a broken deck far off is seen edge on: an overcast shows no strip
    // of clear sky along the horizon)
    let edge_on = 1.0 - smoothstep(0.0, 0.12, up);
    var d = cloud_density(at + globals.clouds.zw, cover);
    d.x = mix(d.x, max(d.x, cover * cover), edge_on);
    if d.x <= 0.001 {
        return vec4<f32>(0.0);
    }
    let light = mix(0.035, 1.0, globals.ambient.w);
    var colour = cloud_colour(d.y) * light;
    // (the sun through the thin edges: a silver rim toward it, warm when it is low)
    let sun = normalize(globals.light.xyz);
    let toward = max(dot(dir, sun), 0.0);
    let thin = 1.0 - d.y;
    let rim = (0.25 * pow(toward, 3.0) + 1.1 * pow(toward, 14.0)) * thin * thin * (1.0 - d.x * 0.5) * globals.ambient.w * smoothstep(-0.05, 0.1, sun.z);
    let warm = mix(vec3<f32>(1.0, 0.62, 0.38), vec3<f32>(1.0, 0.96, 0.9), smoothstep(0.05, 0.4, sun.z));
    colour = colour + warm * rim;
    // (a lightning strike lights the deck from inside: most round the strike, the thick parts most, and a little all over)
    if globals.flash.w > 0.5 {
        let off = distance(at, globals.flash_at.xy) / (height * 1.3);
        colour = colour + globals.flash.rgb * (0.18 + 2.2 / (1.0 + off * off)) * (0.45 + 0.9 * d.y);
    }
    // (far off the deck goes into the sky's own haze at the horizon)
    let sky = mix(globals.horizon.rgb, globals.zenith.rgb, pow(clamp(dir.z, 0.0, 1.0), 0.8)) * day();
    let far = 1.0 - exp(-reach / 16000.0);
    colour = mix(colour, mix(sky, colour, 0.35), far * 0.8);
    var alpha = d.x * mix(0.82, 1.0, d.y) * smoothstep(-0.02, 0.01, dir.z);
    // (the ragged scud racing low under the deck in the rain, nearer and darker)
    let rain = globals.storm.x;
    if rain > 0.05 {
        let low = height * 0.6;
        let near_reach = low / (dir.z + 0.045);
        let near_at = globals.eye.xy + dir.xy * near_reach + globals.clouds.zw * 1.8 + vec2<f32>(913.0, -421.0);
        let s = smoothstep(0.55, 0.78, cloud_fbm(near_at * (0.5 / low))) * rain * 0.75 * smoothstep(0.0, 0.08, up);
        var scud = cloud_colour(1.0) * light * 0.8;
        if globals.flash.w > 0.5 {
            let off = distance(near_at - globals.clouds.zw * 1.8 - vec2<f32>(913.0, -421.0), globals.flash_at.xy) / (low * 1.3);
            scud = scud + globals.flash.rgb * 1.4 / (1.0 + off * off);
        }
        colour = mix(colour * alpha, scud, s);
        alpha = alpha + s * (1.0 - alpha);
        return vec4<f32>(colour, alpha);
    }
    return vec4<f32>(colour * alpha, alpha);
}
