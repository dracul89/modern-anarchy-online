// The scene's meshes, sky, the guessed water sheet, blob shadows, shells and backdrops (after `globals.wgsl`).
struct Part {
    // Direct3D's row-vector matrix, uploaded as it is: read as columns it
    // is the same transform for column vectors.
    model: mat4x4<f32>,
    colour: vec4<f32>,
    // x: 1 when the part has a texture (alpha-tested); y: 1 to ignore the
    // texture's alpha; z: 1 to draw it without the area's fog (a mesh under the space effect); w: 1 when its texture is
    // ice (the client's own ice, `ice_on`).
    flags: vec4<f32>,
    // Where the part was the last frame (its model matrix then), and x: 1 when it animates in ways the matrices don't show.
    previous_model: mat4x4<f32>,
    motion: vec4<f32>,
    // rgb: an emissive colour added to the lighting (a highlight effect on a character); a: the part's alpha.
    tint: vec4<f32>,
    // The material's blending: x: above 0 when its pixels are blended by the texture's alpha (drawn after the opaque
    // parts); y: its own alpha test's reference, under 0 without one; z: its opacity.
    blend: vec4<f32>,
    // A plant's foot (world, Z up) and its height over it (`sway_of`); w 0 for a part that is not a plant.
    sway: vec4<f32>,
}

// A part's texture; the frame's parts, one record for each drawn (a draw's instances are records that follow one another:
// the instance index is the record's); the sun's shadow map.
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;
@group(2) @binding(0) var<storage, read> parts: array<Part>;
@group(3) @binding(0) var shadow_map: texture_depth_2d;
@group(3) @binding(1) var shadow_samp: sampler_comparison;

struct VertexIn {
    @location(0) position: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    // A baked colour (a room's light map); alpha 0 when there is none.
    @location(3) colour: vec4<f32>,
}

struct VertexOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) world: vec3<f32>,
    // The point now and the last frame, through the unjittered views (the motion buffer).
    @location(3) now: vec4<f32>,
    @location(4) before: vec4<f32>,
    @location(5) colour: vec4<f32>,
    // The part's record.
    @location(6) @interpolate(flat) part: u32,
    // The emissive light (a room's light map and the original's zone lights) as the vertex is lit: what of it shows
    // under the clamp of the vertex's light, as Direct3D 7 lit by the vertex and clamped there (`vertex_emissive`).
    @location(7) emissive: vec3<f32>,
}

// The ambient light on a surface facing `n`, before the client's own storms and water change it: the area's ambient
// light is added as the original's `AddAmbientLight` adds it, each channel at its maximum; under the scripts' light,
// D3D's ambient with the area's kept as a floor.
fn base_ambient(n: vec3<f32>) -> vec3<f32> {
    if scripted() {
        return max(globals.script_ambient.rgb, globals.ambient.rgb);
    }
    return max(mix(vec3<f32>(0.34, 0.32, 0.30), vec3<f32>(0.60, 0.66, 0.76), n.z * 0.5 + 0.5) * day(), globals.ambient.rgb);
}

// A vertex's emissive light: its baked colour (a room's light map, `VisualRoom_t`'s emissive material source) and the
// original's zone lights, clamped with the ambient light as Direct3D 7 clamped a vertex's light before blending it
// across the triangle. (Clamped by the pixel instead, a room's large one-colour-a-vertex triangles show as pale wedges
// where the sum reaches white.) The part the clamp leaves of it over the ambient light.
fn vertex_emissive(colour: vec4<f32>, world: vec3<f32>, normal: vec3<f32>) -> vec3<f32> {
    let n = normalize(normal);
    let seen = select(n, -n, dot(n, globals.eye.xyz - world) < 0.0);
    let ambient = base_ambient(n);
    let lit = colour.rgb * colour.a + zone_light(world, seen);
    return max(min(ambient + lit, vec3<f32>(1.0)) - ambient, vec3<f32>(0.0));
}

// A plant's sway in the wind at a point of it (world, Z up) at `t` on the caller's clock: the client's own look
// (`Scene::plant_wind`; the original's plants stand still). The plant leans along the wind, more as the wind is
// stronger (its push grows as the square of the speed, a gale's held), and swings back and forth about the lean and a
// little across it; nothing moves at its foot and the top the most (as the square of the share of the height: a trunk
// bends). A tall tree swings slowly and a little for its height, a bush or grass quickly and more; the leaves flutter.
// Each plant keeps its own time (its foot picks the phase), and the gusts run over the ground with the wind, so that
// neighbours bow one after the other.
fn plant_sway(p: vec3<f32>, sway: vec4<f32>, t: f32) -> vec3<f32> {
    let wind = globals.sway.xy;
    let speed = length(wind);
    if sway.w <= 0.0 || speed < 0.01 {
        return vec3<f32>(0.0);
    }
    let way = wind / speed;
    let across = vec2<f32>(-way.y, way.x);
    let height = sway.w;
    let up = clamp((p.z - sway.z) / height, 0.0, 1.0);
    let force = min(speed / 14.0, 1.4);
    let push = force * force;
    // (the plant's own phase, from where it stands; the gusts' wave, travelling along the wind at about its speed)
    let seed = fract(sin(dot(sway.xy, vec2<f32>(12.9898, 78.233))) * 43758.5453);
    let along = dot(sway.xy, way);
    let wave = t - along / max(speed, 2.0);
    let gust = 0.65 + 0.35 * sin(wave * 0.83) * sin(wave * 0.31 + 1.3);
    let hz = mix(0.22, 1.3, 1.0 / (1.0 + 0.18 * height)) * (0.85 + 0.3 * seed);
    let phase = 6.2832 * (t * hz + seed);
    let swing = sin(phase) + 0.3 * sin(2.13 * phase + 1.7);
    // (how far the top reaches: a share of the height, larger for a small plant)
    let reach = height * mix(0.04, 0.14, 1.0 / (1.0 + 0.25 * height)) * up * up;
    let lean = reach * (push * gust * (0.7 + 0.3 * swing) + 0.25 * force * swing);
    let side = reach * 0.25 * force * sin(phase * 0.71 + 2.0);
    let bent = way * lean + across * side;
    // (bent, the point comes down a little: the stem keeps its length)
    let drop = dot(bent, bent) / (2.0 * max(up * height, 0.1));
    // the leaves' flutter, high in the plant, a few centimetres
    let flutter = 0.035 * force * gust * smoothstep(0.15, 0.8, up);
    let f = sin(t * 9.0 + dot(p, vec3<f32>(1.7, 2.3, 1.1))) * sin(t * 5.3 + dot(p, vec3<f32>(-2.1, 0.7, 1.9)));
    return vec3<f32>(bent + across * (f * flutter), -drop + 0.5 * f * flutter);
}

@vertex
fn vs_main(v: VertexIn, @builtin(instance_index) instance: u32) -> VertexOut {
    return vertex(v, instance, true);
}

// The meshes for the sun's shadow map: the plants at rest (the map is kept while the eye stays near).
@vertex
fn vs_still(v: VertexIn, @builtin(instance_index) instance: u32) -> VertexOut {
    return vertex(v, instance, false);
}

fn vertex(v: VertexIn, instance: u32, swaying: bool) -> VertexOut {
    var out: VertexOut;
    let model = parts[instance].model;
    let previous_model = parts[instance].previous_model;
    let flags = parts[instance].flags;
    var world = (model * vec4<f32>(v.position, 1.0)).xyz;
    var before = (previous_model * vec4<f32>(v.position, 1.0)).xyz;
    let sway = parts[instance].sway;
    if swaying && sway.w > 0.0 {
        world = world + plant_sway(world, sway, globals.sway.z);
        before = before + plant_sway(before, sway, globals.sway.w);
    }
    out.part = instance;
    out.clip = globals.view_proj * vec4<f32>(world, 1.0);
    out.now = globals.current_vp * vec4<f32>(world, 1.0);
    out.before = globals.previous_vp * vec4<f32>(before, 1.0);
    out.uv = v.uv;
    out.normal = (model * vec4<f32>(v.normal, 0.0)).xyz;
    out.world = world;
    out.colour = v.colour;
    out.emissive = vertex_emissive(v.colour, world, out.normal);
    return out;
}

// How much of the sun reaches a point: 1 in the light, 0 in shadow (a soft
// 3x3 comparison, the point nudged along its normal against acne).
fn shadow_at(world: vec3<f32>, n: vec3<f32>) -> f32 {
    if globals.params.x < 0.5 {
        return 1.0;
    }
    let sun = normalize(globals.light.xyz);
    let facing = select(-1.0, 1.0, dot(n, sun) >= 0.0);
    let p = world + n * (facing * globals.params.y * 2.0);
    let clip = globals.light_vp * vec4<f32>(p, 1.0);
    let uv = vec2<f32>(clip.x * 0.5 + 0.5, 0.5 - clip.y * 0.5);
    let step = 1.0 / f32(textureDimensions(shadow_map).x);
    var sum = 0.0;
    for (var i = -1; i <= 1; i = i + 1) {
        for (var j = -1; j <= 1; j = j + 1) {
            sum = sum + textureSampleCompareLevel(shadow_map, shadow_samp, uv + vec2<f32>(f32(i), f32(j)) * step, clip.z - 0.0005);
        }
    }
    let lit = sum / 9.0;
    // Outside the map there are no shadows; they fade out towards its edge.
    let edge = max(abs(clip.x), abs(clip.y));
    let inside = 1.0 - smoothstep(0.85, 1.0, edge);
    return mix(1.0, lit, inside * select(0.0, 1.0, clip.z > 0.0 && clip.z < 1.0));
}

// The depth-only pass: plants cut out as they are in the main pass.
@fragment
fn fs_shadow(in: VertexOut) {
    let flags = parts[in.part].flags;
    if flags.x > 0.5 && flags.y < 0.5 {
        let t = textureSampleLevel(tex, samp, in.uv, 0.0);
        // (a blended part casts its shadow where it is at least half there; an unblended one where its alpha test
        // passes, and whole when it has none)
        let blend = parts[in.part].blend;
        let cut = select(blend.y, 0.5, blend.x > 0.5);
        if cut >= 0.0 && t.a < cut {
            discard;
        }
    }
}

@fragment
fn fs_main(in: VertexOut) -> @location(0) vec4<f32> {
    return shade(in);
}

struct SceneOut {
    @location(0) colour: vec4<f32>,
    // rg: the move since the last frame in texture coordinates; b: 1 for a part animating of itself; a: 1 (a mesh is here).
    @location(1) motion: vec4<f32>,
}

// The mesh with its motion (the temporal anti-aliasing's pass).
@fragment
fn fs_main_motion(in: VertexOut) -> SceneOut {
    var out: SceneOut;
    out.colour = shade(in);
    let now = in.now.xy / in.now.w;
    let before = in.before.xy / in.before.w;
    out.motion = vec4<f32>((now - before) * vec2<f32>(0.5, -0.5), parts[in.part].motion.x, 1.0);
    return out;
}

// The check of the faces' sense (`MAO_CULL=show`): a face that would have been left out is painted magenta.
fn shown(colour: vec4<f32>, front: bool) -> vec4<f32> {
    if front {
        return colour;
    }
    return vec4<f32>(1.0, 0.0, 1.0, max(colour.a, 0.6));
}

@fragment
fn fs_main_show(in: VertexOut, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return shown(shade(in), front);
}

@fragment
fn fs_main_motion_show(in: VertexOut, @builtin(front_facing) front: bool) -> SceneOut {
    var out: SceneOut;
    out.colour = shown(shade(in), front);
    out.motion = vec4<f32>(0.0, 0.0, parts[in.part].motion.x, 1.0);
    return out;
}

// Inside a playfield of rooms under the client's own lighting: the share of the original's light kept, so the lamps'
// pools show on it. (The original's light is taken whole, clamped as it clamps it: a room's light map runs past white
// over most of a floor, and the clamp is what hides its large one-colour-a-vertex triangles; scaling the map before the
// clamp brought them out as dark wedges, 2026-12-05.)
const INDOOR_BASE: f32 = 0.8;

// The client's own ice (`Renderer::modern_liquids`: `globals.detail.z` 1 outdoors, 2 in a playfield of rooms) on a part whose
// texture is ice (`flags.w`): a glossy sheet. What is round it is mirrored by Fresnel (the sky outdoors, the light round it
// in rooms), the light glints sharp off it, its body is a little bluer and lit through, and its grain glitters where the
// light catches it, near the eye. `bent` is the normal tilted by the texture's own bumps ([`ice_normal`]).
// `alpha` is the part's own (a see-through sheet of ice mirrors as much as a solid one: the mirror is added to it), and
// `added` whether the original adds it to the picture (a sheen laid over ground that shows the ice): it is then drawn
// blended (`Renderer::draw`), the original's sheen and the mirror laid over the ground under it by the mirror's share
// (or more, so the colour stays within white).
fn ice_on(colour: vec3<f32>, alpha: f32, added: bool, world: vec3<f32>, bent: vec3<f32>, sun: vec3<f32>, sun_colour: vec3<f32>, ambient: vec3<f32>, shadow: f32) -> vec4<f32> {
    let to_eye = globals.eye.xyz - world;
    let eye_distance = length(to_eye);
    let v = to_eye / max(eye_distance, 1e-4);
    let facing = clamp(dot(bent, v), 0.0, 1.0);
    let fresnel = 0.04 + 0.96 * pow(1.0 - facing, 5.0);
    let r = reflect(-v, bent);
    var around = ambient * 1.15;
    if globals.detail.z < 1.5 {
        let t = clamp(abs(r.z), 0.0, 1.0) * 0.5 + 0.5;
        var sky = mix(globals.horizon.rgb, globals.zenith.rgb, pow(t, 0.8)) * day();
        if scripted() {
            sky = shown_to_light(globals.horizon.rgb);
        }
        around = mix(ambient, sky, 0.75);
    }
    // (its body: a cold blue, and the light that comes through it from round about)
    let body = colour * vec3<f32>(0.66, 0.8, 0.98) + ambient * vec3<f32>(0.02, 0.06, 0.12);
    let mirror = fresnel * 0.85;
    // (the light's glint: sharp, and a broad sheen)
    let h = normalize(sun + v);
    let nh = max(dot(bent, h), 0.0);
    var shine = sun_colour * shadow * (pow(nh, 420.0) * 2.5 + pow(nh, 22.0) * 0.3);
    // (the glitter: a few of its grains, each turned its own way, catching the light; near the eye only)
    let near = 1.0 - smoothstep(8.0, 40.0, eye_distance);
    if near > 0.0 {
        let cell = floor(world * 9.0);
        let g = water_hash(cell.xy + vec2<f32>(cell.z * 17.0, cell.z * 5.0));
        let g2 = water_hash(cell.yx + vec2<f32>(cell.z * 3.0, 11.0));
        let turned = normalize(bent + (vec3<f32>(g.x, g.y, g2.x) - vec3<f32>(0.5)) * 0.9);
        let catch_ = pow(max(dot(turned, h), 0.0), 300.0) * step(0.6, g2.y);
        shine = shine + sun_colour * shadow * catch_ * 6.0 * near;
    }
    if added {
        // (the ground under it darkened and turned a little blue, as deep clear ice shows what is under it)
        let deep = 0.42;
        let over = (colour * alpha + ambient * vec3<f32>(0.02, 0.05, 0.1)) * (1.0 - mirror) + around * mirror + shine;
        let share = max(mirror + deep * (1.0 - mirror), max(over.r, max(over.g, over.b)));
        return vec4<f32>(over / max(share, 0.001), share);
    }
    // (blended as a whole: the body by its own alpha, the mirror and the glint over it)
    let covered = max(alpha + mirror * (1.0 - alpha), clamp(max(shine.r, max(shine.g, shine.b)), 0.0, 1.0));
    return vec4<f32>((body * alpha * (1.0 - mirror) + around * mirror + shine) / max(covered, 0.001), covered);
}

// A normal tilted by a texture's bumps: the slope of `bright` (the texture's brightness, as the screen's x and y step it) across
// the surface, as a height `depth` metres for a brightness of 1 (the surface's gradient from the screen's derivatives).
fn ice_normal(n: vec3<f32>, dx: vec3<f32>, dy: vec3<f32>, bright: vec2<f32>, depth: f32) -> vec3<f32> {
    let r1 = cross(dy, n);
    let r2 = cross(n, dx);
    let det = dot(dx, r1);
    if abs(det) < 1e-12 {
        return n;
    }
    let grad = sign(det) * (bright.x * r1 + bright.y * r2);
    return normalize(abs(det) * n - grad * depth);
}

fn shade(in: VertexOut) -> vec4<f32> {
    let flags = parts[in.part].flags;
    // (the surface's steps across the screen, for the modern ice's bumps)
    let world_dx = dpdx(in.world);
    let world_dy = dpdy(in.world);
    var bright = 0.0;
    let blend = parts[in.part].blend;
    let tint = parts[in.part].tint;
    var base = parts[in.part].colour;
    // Baked light in the texture's alpha (flags.y = 2): added to the lighting, as the original's texture stages add it to the
    // diffuse before the colour is multiplied in.
    var baked = 0.0;
    // (a blended material's alpha is its texture's, times its opacity: Direct3D's default alpha stage, texture times
    // diffuse; it is cut by its own alpha test, as an unblended one is, which without one is drawn whole (plants are
    // given a test at a half by `blend_of`). This client's own: a pixel
    // that would show nothing, alpha under 0.02, is not drawn either, so that it writes no depth; the original writes
    // it, and what is drawn behind it later is hidden by nothing.)
    var alpha = tint.a;
    if flags.x > 0.5 {
        let t = textureSampleBias(tex, samp, in.uv, globals.detail.x);
        if blend.x > 0.5 {
            // (the client's own ice added to the picture is kept where its texture is clear: its mirror shows there)
            if t.a < max(blend.y, 0.02) && !(flags.w > 0.5 && globals.detail.z > 0.5 && blend.x > 1.5) {
                discard;
            }
            alpha = alpha * t.a;
        } else if blend.y >= 0.0 && t.a < blend.y && flags.y < 0.5 {
            discard;
        }
        if flags.y > 1.5 {
            baked = t.a;
        }
        base = vec4<f32>(base.rgb * t.rgb, 1.0);
        bright = dot(t.rgb, vec3<f32>(0.3, 0.59, 0.11));
    }
    let bright_steps = vec2<f32>(dpdx(bright), dpdy(bright));
    if blend.x > 0.5 {
        alpha = alpha * blend.z;
    }
    let n = normalize(in.normal);
    // (the client's own storms, `globals.wgsl`: the rain wets what it falls on, darker)
    // (the normal turned to the eye: the meshes' winding is not relied on, so a floor's may point down)
    let seen = select(n, -n, dot(n, globals.eye.xyz - in.world) < 0.0);
    var wet = vec2<f32>(0.0);
    if globals.storm.x > 0.001 && !under_water() {
        wet = rain_wetness(in.world, seen);
        base = vec4<f32>(base.rgb * (1.0 - 0.4 * wet.x - 0.4 * wet.y), base.a);
    }
    // Lit from both sides: the winding of the original's meshes isn't
    // relied on. Sky light from above, a warmer bounce from below, and a sun.
    let sun = normalize(globals.light.xyz);
    // (under the scripts' light, one-sided as Direct3D's: their night light shines up from under the horizon and lights nothing)
    let facing = select(abs(dot(n, sun)), max(dot(n, sun), 0.0), scripted());
    let shadow = shadow_at(in.world, n);
    let diffuse = facing * shadow;
    let d = day();
    // The area's ambient light is added as the original's `AddAmbientLight` adds it: each channel at its maximum.
    var ambient = base_ambient(n);
    var sun_colour = vec3<f32>(0.60, 0.56, 0.48) * d;
    // (the scripts' light: D3D's ambient plus the ground light by how the normal faces it, the area's ambient kept as a floor)
    if scripted() {
        sun_colour = globals.script_sun.rgb;
    }
    // (the client's own storms: the sun's light taken by the rain's clouds and the dust, the sky's tinted)
    if storm_on() {
        sun_colour = sun_colour * storm_sun();
        ambient = storm_ambient(ambient);
    }
    // (the client's own storm skies: the cloud deck's shadows crossing the ground, and the light an overcast takes)
    if clouds_on() && !under_water() {
        sun_colour = sun_colour * (1.0 - cloud_shade(in.world));
        ambient = ambient * (1.0 - 0.22 * globals.clouds.x * globals.clouds.x);
    }
    // (under the water, the client's own look: the sun's and the sky's light dimmed by the water they come down through;
    // the sun's is rippled into caustics after the clamp below, so they show on ground the original's light already
    // brightens to white)
    var caustic = 0.0;
    if under_water() {
        let down = light_at_depth(water_depth(in.world));
        sun_colour = sun_colour * 1.3 * down;
        ambient = ambient * mix(vec3<f32>(0.25), vec3<f32>(0.8), down);
        caustic = caustics(in.world) - 1.0;
    }
    // A room's light map (its vertex colour, alpha 1) is the emissive term: the original's rooms take their emissive colour
    // from the vertex (`VisualRoom_t`'s state D3DRENDERSTATE_EMISSIVEMATERIALSOURCE = COLOR1), added to the lit colour.
    // (a highlight effect's emissive colour is added the same way: the original sets the frame's emissive material colour)
    // (the original's zone lights, its Direct3D point lights, come with it: `vertex_emissive`)
    let emissive = in.emissive + tint.rgb;
    var colour = base.rgb * min(ambient + sun_colour * diffuse + vec3<f32>(baked) + emissive, vec3<f32>(1.0));
    // (the client's own lighting: the lamps' light on top, allowed a little past white so a lamp's pool shows on a lit floor)
    // The original's light is the floor (clamped as the original clamps it); inside a playfield of rooms it is lowered a
    // little so the lamps' pools stand out from it.
    if globals.lighting.z > 0.5 && globals.lighting.x > 0.5 {
        var lit = min(ambient + sun_colour * diffuse + vec3<f32>(baked) + emissive, vec3<f32>(1.0));
        if globals.lighting.y > 0.5 {
            lit = lit * INDOOR_BASE;
        }
        colour = base.rgb * min(lit + lamp_light(in.world, n), vec3<f32>(1.6));
    }
    colour = max(colour + max(base.rgb, vec3<f32>(0.12)) * sun_colour * diffuse * caustic, vec3<f32>(0.0));
    // (a lightning strike's light, the client's own: added past the original's clamp so it shows on lit ground too;
    // under water dimmed by the water it comes down through)
    var flash = flash_light(in.world, n);
    if under_water() {
        flash = flash * light_at_depth(water_depth(in.world));
    }
    colour = colour + base.rgb * flash;
    // (the client's own glow, `Renderer::modern_bloom`: a texture's own light, its lit windows and signs, shines past white
    // so the glow round it shows, most at night)
    if globals.detail.y > 0.0 {
        colour = colour + base.rgb * smoothstep(0.5, 1.0, baked) * globals.detail.y * mix(1.0, 0.33, globals.ambient.w);
    }
    // (the client's own storms: the wet gloss, the puddles' rings and the splashes; sand streaming over the ground)
    if storm_on() && !under_water() {
        if wet.x > 0.0 {
            colour = rain_on(colour, in.world, seen, wet);
        }
        colour = mix(colour, globals.storm_haze.rgb * 1.2, sand_streams(in.world, seen));
    }
    // (the client's own ice, `ice_on`)
    if flags.w > 0.5 && globals.detail.z > 0.5 {
        let ice = ice_on(colour, alpha, blend.x > 1.5, in.world, ice_normal(seen, world_dx, world_dy, bright_steps, 0.025), sun, sun_colour, ambient, shadow);
        colour = ice.rgb;
        alpha = ice.a;
    }
    // The gathered fog (`VisualFog_t`: the area's fogs and the effect scripts' atmosphere) fades the distance into its
    // colour, linearly as Direct3D's did; with none the world is drawn clear to the far plane.
    let far = globals.horizon.w;
    let near = globals.eye.w;
    let fog = clamp((distance(in.world, globals.eye.xyz) - near) / max(far - near, 1.0), 0.0, 1.0);
    let amount = fog * globals.fog.w * (1.0 - flags.z);
    colour = fogged_by(colour, amount);
    // (the fog itself lit by a strike: the rain's haze flashes with it)
    colour = colour + globals.flash.rgb * 0.3 * amount * globals.flash.w;
    // (the client's own storms: their haze between the eye and the surface)
    if storm_on() && !under_water() && flags.z < 0.5 {
        let to = in.world - globals.eye.xyz;
        let haze = storm_haze(to / max(length(to), 0.001), length(to));
        colour = mix(colour, haze.rgb, haze.a);
    }
    if under_water() {
        colour = through_water(colour, in.world, water_grain(in.clip.xy));
        if globals.medium.w > 0.5 && globals.medium.w < 1.5 {
            colour = vec3<f32>(caustics(in.world) / 3.0) * light_at_depth(water_depth(in.world));
        } else if globals.medium.w > 4.5 && globals.medium.w < 5.5 {
            colour = sun_colour * diffuse;
        } else if globals.medium.w > 5.5 {
            colour = ambient;
        }
    }
    return vec4<f32>(colour, alpha);
}

struct SkyOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) height: f32,
    // The pixel's place on the screen (-1 to 1 both ways), for its way into the world.
    @location(1) ndc: vec2<f32>,
}

// One triangle over the whole screen.
@vertex
fn vs_sky(@builtin(vertex_index) index: u32) -> SkyOut {
    var out: SkyOut;
    let x = f32((index << 1u) & 2u);
    let y = f32(index & 2u);
    out.clip = vec4<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0, 1.0, 1.0);
    out.height = y * 2.0 - 1.0;
    out.ndc = vec2<f32>(x * 2.0 - 1.0, y * 2.0 - 1.0);
    return out;
}

@fragment
fn fs_sky(in: SkyOut) -> @location(0) vec4<f32> {
    let far = globals.inverse_vp * vec4<f32>(in.ndc, 0.5, 1.0);
    let dir = normalize(far.xyz / far.w - globals.eye.xyz);
    // (under the water, the client's own look: no sky, the water as far as the eye sees)
    if under_water() {
        return vec4<f32>(water_beyond(dir, water_grain(in.clip.xy)), 1.0);
    }
    let t = clamp(in.height * 0.5 + 0.5, 0.0, 1.0);
    // An area's fog hides the horizon in its colour (the lower half of the screen is at or under it), thinning towards the
    // zenith; the sky above is the day's.
    var sky = mix(globals.horizon.rgb, globals.zenith.rgb, pow(t, 0.8)) * day();
    // (under the effect scripts the sky is their domes; what shows between them is the haze colour they gave, as the
    // original's frame is cleared to the fog's colour)
    if scripted() {
        sky = shown_to_light(globals.horizon.rgb);
    }
    // (a lightning strike lights the sky, the client's own)
    sky = sky + sky_flash(dir);
    var light = fogged_by(sky, globals.fog.w * (1.0 - smoothstep(0.5, 1.0, t))) + globals.flash.rgb * 0.3 * globals.fog.w * globals.flash.w;
    // (the client's own storms: their haze over the sky, the sun's way glowing through it)
    if storm_on() {
        let haze = storm_sky_haze(dir);
        light = mix(light, haze.rgb, haze.a);
    }
    // (backdrops follow: the picture holds the light's square roots until they are drawn, `particle.wgsl`)
    if globals.zenith.w > 0.5 {
        return vec4<f32>(sqrt(max(light, vec3<f32>(0.0))), 1.0);
    }
    return vec4<f32>(light, 1.0);
}

// The client's own storm skies: the cloud deck over the sky and its backdrops, with the storm's haze in front of it (the
// haze is already over what is behind, so only what the deck hides of it is put back: premultiplied, `storm_clouds`).
@fragment
fn fs_storm_clouds(in: SkyOut) -> @location(0) vec4<f32> {
    let far = globals.inverse_vp * vec4<f32>(in.ndc, 0.5, 1.0);
    let dir = normalize(far.xyz / far.w - globals.eye.xyz);
    let c = storm_clouds(dir);
    if c.a <= 0.0 {
        discard;
    }
    // (the area's fog low over the horizon, as on the sky)
    let t = clamp(in.height * 0.5 + 0.5, 0.0, 1.0);
    let fogged = fogged_by(c.rgb / c.a, globals.fog.w * (1.0 - smoothstep(0.5, 1.0, t)));
    var rgb = fogged * c.a;
    // (the rain's haze, thinner over the deck than over the open sky: its curtains hang below the cloud, which shows dark
    // through them)
    if storm_on() {
        let haze = storm_sky_haze(dir);
        let h = haze.a * 0.55;
        rgb = rgb * (1.0 - h) + haze.rgb * h * c.a;
    }
    return vec4<f32>(rgb, c.a);
}

struct WaterOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    // (0: the sheet has one kind of water)
    @location(1) kind: f32,
}

// The water's box as two triangles at its level.
@vertex
fn vs_water(@builtin(vertex_index) index: u32) -> WaterOut {
    var corners = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0));
    let c = corners[index];
    let xy = mix(globals.rect.xy, globals.rect.zw, c);
    var out: WaterOut;
    out.world = vec3<f32>(xy, globals.params.z);
    out.clip = globals.view_proj * vec4<f32>(out.world, 1.0);
    out.kind = 0.0;
    return out;
}

// The characters' blob shadows: coloured triangles on the ground.
struct BlobOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) colour: vec4<f32>,
}

@vertex
fn vs_blob(@location(0) position: vec3<f32>, @location(1) colour: vec4<f32>) -> BlobOut {
    var out: BlobOut;
    out.clip = globals.view_proj * vec4<f32>(position, 1.0);
    out.colour = colour;
    return out;
}

@fragment
fn fs_blob(in: BlobOut) -> @location(0) vec4<f32> {
    return in.colour;
}

// The waves at a point: two crossing swells and a ripple (the fine ones
// scaled by `detail`). x: the height; yz: its slope along x and y.
fn wave(p: vec2<f32>, t: f32, detail: f32) -> vec3<f32> {
    let a = 0.9 * p.x + 1.3 * t;
    let b = 1.1 * p.y - t + 0.3 * p.x;
    let c = 2.3 * (p.x + p.y) + 2.1 * t;
    let d = 3.7 * (p.x - p.y) - 2.7 * t;
    let h = 0.5 * sin(a) + 0.5 * sin(b) + detail * (0.25 * sin(c) + 0.15 * sin(d));
    let dx = 0.45 * cos(a) + 0.15 * cos(b) + detail * (0.575 * cos(c) + 0.555 * cos(d));
    let dy = 0.55 * cos(b) + detail * (0.575 * cos(c) - 0.555 * cos(d));
    return vec3<f32>(h, dx, dy);
}

@fragment
fn fs_water(in: WaterOut) -> @location(0) vec4<f32> {
    let t = globals.player.w;
    let dist = distance(in.world, globals.eye.xyz);
    // The fine ripples fade with distance (they would only shimmer).
    let detail = 1.0 - smoothstep(10.0, 45.0, dist);
    let w = wave(in.world.xy, t, detail);
    let h = w.x;
    // Past a while even the swells would alias: the surface flattens into a mirror.
    let calm = 1.0 - smoothstep(30.0, 220.0, dist);
    let n = normalize(vec3<f32>(-w.y, -w.z, 0.0) * (0.12 * calm) + vec3<f32>(0.0, 0.0, 1.0));
    let view = normalize(globals.eye.xyz - in.world);
    let fresnel = 0.04 + 0.96 * pow(1.0 - max(dot(n, view), 0.0), 5.0);
    let r = reflect(-view, n);
    let d = day();
    let sky = mix(globals.horizon.rgb, globals.zenith.rgb, pow(clamp(r.z, 0.0, 1.0), 0.6)) * d;
    // The liquid's colours by its layer (the type over two): water, toxic, lava, the fourth.
    let layer = u32(in.kind + 0.5) / 2u;
    var deep = vec3<f32>(0.03, 0.20, 0.27);
    var shallow = vec3<f32>(0.10, 0.42, 0.45);
    if layer == 1u {
        deep = vec3<f32>(0.05, 0.22, 0.06);
        shallow = vec3<f32>(0.16, 0.45, 0.10);
    } else if layer == 2u {
        deep = vec3<f32>(0.45, 0.08, 0.0);
        shallow = vec3<f32>(0.9, 0.35, 0.05);
    } else if layer == 3u {
        deep = vec3<f32>(0.18, 0.14, 0.08);
        shallow = vec3<f32>(0.32, 0.26, 0.16);
    }
    deep = deep * d;
    shallow = shallow * d;
    var colour = mix(mix(deep, shallow, 0.5 + 0.5 * h * 0.5), sky, fresnel);
    let sun = normalize(globals.light.xyz);
    colour = colour + vec3<f32>(1.0, 0.92, 0.75) * d * pow(max(dot(r, sun), 0.0), 140.0) * 1.5;
    let far = globals.horizon.w;
    let near = globals.eye.w;
    let fog = clamp((distance(in.world, globals.eye.xyz) - near) / max(far - near, 1.0), 0.0, 1.0);
    let amount = fog * globals.fog.w;
    colour = fogged_by(colour, amount);
    if storm_on() {
        let to = in.world - globals.eye.xyz;
        let haze = storm_haze(to / max(length(to), 0.001), length(to));
        colour = mix(colour, haze.rgb, haze.a);
    }
    return vec4<f32>(colour, mix(0.62, 0.94, fresnel));
}
