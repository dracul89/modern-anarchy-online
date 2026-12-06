// The liquid surfaces as the original's `VisualLiquid_t` draws them (DisplaySystem FUN_1003f3db and its passes, ported in
// `AnarchyReimagined`'s `dropin/displaysystem/src/fxliquid.rs`), after `globals.wgsl`. Each surface's triangles carry
// their type's colour (`mao_formats::liquid::colour`); the passes texture them by their world place:
//
// - water (layer 0): `water5.png` over 40-unit tiles, drifting with the flow phase, lit by the water light (the vertex
//   colour as the diffuse, the scene's ambient through the material's default white ambient, a white specular of 0.505
//   at power 10); then a second pass of the same
//   texture rippling down the slopes, blended `1 − α` over `α` (so a flat sheet shows a fifth of it);
// - toxic (layer 2): `toxicwater.png` over 12-unit tiles, unlit, in the vertex colour; a second pass stepping down the
//   slopes by their signs;
// - lava (layer 1): the water texture over 8-unit tiles in the vertex colour (red, opaque); then `env_lava2.png` twice,
//   over 75 and 250 units, drifting, its alpha the product of both (the original's camera-space projection comes to the
//   same world tiling);
// - the wide water (layer 4): the water texture over 160-unit tiles, lit the same without the specular (the (0.2, 0.3, 0.4)
//   ambient tint its Randy material carries never reaches Direct3D: `RViewPort_t::SetMaterial` sends only the alpha, the
//   emissive, the specular and the power, so every liquid's material ambient is the default white).
//
// The frame block's wave offsets (`GameWaveCurve0..15`) are 0 in every script, so the waves they would add are left out.

struct Liquid {
    // rgb: the water light's diffuse colour (its brightest channel as grey, `set_light(brightest)`).
    light: vec4<f32>,
    // rgb: the light's specular colour (the water light times the scripts' `SpecularLightIntensity`).
    specular: vec4<f32>,
    // xyz: the way to the light (world, Z up).
    to_light: vec4<f32>,
    // rgb: the ambient light.
    ambient: vec4<f32>,
    // x: the water's flow phase; y, z, w: the water, toxic and lava ripple phases.
    phases: vec4<f32>,
    // x, y: the lava texture's two drifts.
    drift: vec4<f32>,
    // x: which pass (see `fs_liquid`).
    which: vec4<u32>,
    // x, y: the picture's size in pixels; z: the camera's tilt (its forward's up component): the refraction pass; w: the surfaces'
    // raise (0.2 with the camera under a liquid).
    screen: vec4<f32>,
    // The modern water (pass 8, `fs_water_modern`): the frame's view and projection inverted (a pixel and its depth back to
    // the world), and x: the seconds the renderer has run, y: how strong the waves are (1 as made).
    inverse: mat4x4<f32>,
    modern: vec4<f32>,
}

@group(1) @binding(0) var<uniform> liquid: Liquid;
@group(1) @binding(1) var water_tex: texture_2d<f32>;
@group(1) @binding(2) var toxic_tex: texture_2d<f32>;
@group(1) @binding(3) var lava_tex: texture_2d<f32>;
@group(1) @binding(4) var liquid_samp: sampler;
// The picture so far (the renderer's screen copy), clamped and unfiltered.
@group(1) @binding(5) var screen_tex: texture_2d<f32>;
@group(1) @binding(6) var screen_samp: sampler;
// The modern water's: the frame's depth as it stood before the liquids (a copy, one sample a pixel), and the client's own
// noise (`noise.rs`: the normal in rgb, the height in alpha).
@group(1) @binding(7) var depth_tex: texture_2d<f32>;
@group(1) @binding(8) var noise_tex: texture_2d<f32>;

struct LiquidOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) colour: vec4<f32>,
}

@vertex
fn vs_liquid(@location(0) position: vec3<f32>, @location(1) normal: vec3<f32>, @location(2) colour: vec4<f32>) -> LiquidOut {
    var out: LiquidOut;
    // (the surfaces raised while the camera is under a liquid: `VisualLiquid_t`'s frame moved up 0.2)
    let raised = vec3<f32>(position.xy, position.z + liquid.screen.w);
    out.world = raised;
    out.clip = globals.view_proj * vec4<f32>(raised, 1.0);
    out.normal = normal;
    out.colour = colour;
    return out;
}

// A slope's ripple direction (FUN_10005229): the normal's horizontal part made a thousand times larger, the whole made unit.
fn slope(n: vec3<f32>) -> vec2<f32> {
    return normalize(vec3<f32>(n.x * 1000.0, n.y * 1000.0, n.z)).xy;
}

// The toxic ripple's step along an axis: the normal's component past 0.2 either way.
fn step_sign(c: f32) -> f32 {
    if c > 0.2 {
        return 1.0;
    }
    if c < -0.2 {
        return -1.0;
    }
    return 0.0;
}

// Direct3D's lit colour for a liquid vertex: the ambient light on the material's tint, the water light on the vertex
// colour by the slope it meets, clamped; the specular is added after the texture.
fn lit(normal: vec3<f32>, colour: vec3<f32>) -> vec3<f32> {
    let n = normalize(normal);
    let l = normalize(liquid.to_light.xyz);
    let diffuse = liquid.light.rgb * colour * max(dot(n, l), 0.0);
    return clamp(liquid.ambient.rgb + diffuse, vec3<f32>(0.0), vec3<f32>(1.0));
}

fn glint(world: vec3<f32>, normal: vec3<f32>, strength: f32, shininess: f32) -> vec3<f32> {
    let n = normalize(normal);
    let l = normalize(liquid.to_light.xyz);
    let v = normalize(globals.eye.xyz - world);
    let h = normalize(l + v);
    return liquid.specular.rgb * strength * pow(max(dot(n, h), 0.0), shininess);
}

// The area's fog, as the meshes have it.
fn fogged(colour: vec3<f32>, world: vec3<f32>) -> vec3<f32> {
    let far = globals.horizon.w;
    let near = globals.eye.w;
    let fog = clamp((distance(world, globals.eye.xyz) - near) / max(far - near, 1.0), 0.0, 1.0);
    let amount = fog * globals.fog.w;
    // (the client's own storms: their haze too)
    if storm_on() && !under_water() {
        let to = world - globals.eye.xyz;
        let haze = storm_haze(to / max(length(to), 0.001), length(to));
        return mix(fogged_by(colour, amount), haze.rgb, haze.a);
    }
    return fogged_by(colour, amount);
}

@fragment
fn fs_liquid(in: LiquidOut) -> @location(0) vec4<f32> {
    let p = liquid.which.x;
    let xy = in.world.xy;
    let n = normalize(in.normal);
    var rgb = vec3<f32>(0.0);
    var alpha = 0.0;
    if p == 0u || p == 1u || p == 4u {
        // the water's two passes (0: flowing, 1: rippling down the slopes) and the wide water (4)
        var uv = xy / 40.0;
        if p == 0u {
            uv = uv + vec2<f32>(liquid.phases.x, -liquid.phases.x);
        } else if p == 1u {
            if n.z < 0.9999 {
                uv = uv - liquid.phases.y * slope(n);
            }
        } else {
            uv = xy / 160.0;
        }
        let tex = textureSample(water_tex, liquid_samp, uv);
        var spec = vec3<f32>(0.0);
        if p != 4u {
            spec = glint(in.world, n, 0.505, 10.0);
        }
        rgb = tex.rgb * lit(n, in.colour.rgb) + spec;
        alpha = tex.a * in.colour.a;
    } else if p == 2u || p == 3u {
        // the toxic liquid's two passes: still, then stepping down the slopes by their signs
        var uv = xy / 12.0;
        if p == 3u && n.z < 0.9 {
            uv = uv - liquid.phases.z * vec2<f32>(step_sign(n.x), step_sign(n.y));
        }
        let tex = textureSample(toxic_tex, liquid_samp, uv);
        rgb = tex.rgb * in.colour.rgb;
        alpha = tex.a * in.colour.a;
    } else if p == 7u {
        // The water's refraction (FUN_1003b9c9): the picture so far sampled at the fragment's own screen place mirrored top to
        // bottom and shifted by the camera's lean (1.414 times its tilt), so the water shows what stands above the horizon;
        // blended by a band about the mirror line, `1 - |5 (t - base)|` squared (nothing under 0.2) and times `(1 - |tilt|)²`,
        // so it is strongest with the camera level and gone looking straight down. (The frame block's wave offsets that
        // wobble the place are 0 in every script.)
        let px = in.clip.x / liquid.screen.x;
        let py = in.clip.y / liquid.screen.y;
        let tilt = liquid.screen.z;
        let c = 1.0 - abs(tilt);
        let lean = tilt * 1.414;
        let base = 0.5 - lean * 0.5;
        let t = 1.0 - py;
        let s = 1.0 - abs((t - base) * 5.0);
        var band = 0.0;
        if s > 0.2 {
            band = s * s * c * c;
        }
        rgb = textureSample(screen_tex, screen_samp, vec2<f32>(px, t + lean)).rgb;
        alpha = band;
    } else if p == 5u {
        // the lava's base: the water texture in the vertex colour, as opaque as the colour
        let tex = textureSample(water_tex, liquid_samp, xy / 8.0);
        rgb = tex.rgb * in.colour.rgb;
        alpha = in.colour.a;
    } else {
        // the lava's glow: its texture at two scales, the alpha of both
        let near = textureSample(lava_tex, liquid_samp, vec2<f32>(xy.x / 75.0 + liquid.drift.x, xy.y / 75.0));
        let far = textureSample(lava_tex, liquid_samp, vec2<f32>(xy.x / 250.0, xy.y / 250.0 + liquid.drift.y));
        rgb = near.rgb;
        alpha = near.a * far.a;
    }
    return vec4<f32>(fogged(rgb, in.world), alpha);
}

// ---- The modern water (pass 8): the client's own look, drawn from the same surfaces, colours, light and flow ----
//
// Not the original's: the water is a body, not a tinted sheet. What lies under it is seen through it (the picture so far,
// bent by the waves) and fades into the water's own colour with the depth it is seen through (the type's colour as the
// colour that survives: each channel absorbed by how little of it the colour has, as strongly as its alpha says); the
// sky and what stands round it are mirrored in it (traced across the picture so far, else the sky's colour), more so at a
// grazing look; the water light glints off the waves; and a line of foam marks the shallows. The waves are the client's
// noise in three layers, the finest two drifting with the original's flow phase; a falling sheet (a waterfall) keeps the
// original's texture running down it as white water. The camera under a liquid is drawn the original's way.

// The world's place behind a pixel (its depth from the copy; none drawn there: the far plane).
fn modern_world_at(pixel: vec2<i32>) -> vec4<f32> {
    let size = vec2<i32>(textureDimensions(depth_tex));
    let p = clamp(pixel, vec2<i32>(0), size - vec2<i32>(1));
    let d = textureLoad(depth_tex, p, 0).r;
    let ndc = vec2<f32>((f32(p.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(p.y) + 0.5) / f32(size.y) * 2.0);
    let w = liquid.inverse * vec4<f32>(ndc, d, 1.0);
    return vec4<f32>(w.xyz / w.w, d);
}

// A world point on the screen: its pixel (xy, unclamped) and its depth (z); w < 0 behind the camera.
fn modern_project(p: vec3<f32>) -> vec4<f32> {
    let c = globals.view_proj * vec4<f32>(p, 1.0);
    let size = vec2<f32>(textureDimensions(depth_tex));
    let ndc = c.xyz / c.w;
    return vec4<f32>((ndc.x * 0.5 + 0.5) * size.x, (0.5 - ndc.y * 0.5) * size.y, ndc.z, c.w);
}

// The sky's colour the way `dir` looks (the sky pass's gradient; under the scripts their haze), faded as the sky is.
fn modern_sky(dir: vec3<f32>) -> vec3<f32> {
    let t = clamp(dir.z, 0.0, 1.0) * 0.5 + 0.5;
    var sky = mix(globals.horizon.rgb, globals.zenith.rgb, pow(t, 0.8)) * day();
    if scripted() {
        sky = shown_to_light(globals.horizon.rgb);
    }
    // (the client's own storms: the sky mirrored under their haze)
    if storm_on() {
        let haze = storm_sky_haze(vec3<f32>(dir.xy, max(dir.z, 0.02)));
        return mix(fogged_by(sky, globals.fog.w * (1.0 - smoothstep(0.5, 1.0, t))), haze.rgb, haze.a);
    }
    return fogged_by(sky, globals.fog.w * (1.0 - smoothstep(0.5, 1.0, t)));
}

// The reflection along `dir` from `origin`: marched across the picture so far in even steps of a few pixels (the ray's
// world place found again for each, the picture being its perspective), the hit refined by halves; a miss is the picture's
// sky where the ray's far end shows sky, else the sky's colour. `wobble` moves the place the mirror is read from (the fine
// waves: they ripple the mirrored picture rather than scatter each pixel's ray). w: 1 traced, 2 the picture's sky, 3 the
// sky's colour.
fn modern_reflection(origin: vec3<f32>, dir: vec3<f32>, jitter: f32, wobble: vec2<f32>) -> vec4<f32> {
    let size = vec2<f32>(textureDimensions(depth_tex));
    let c0 = globals.view_proj * vec4<f32>(origin, 1.0);
    let towards = globals.view_proj * vec4<f32>(dir, 0.0);
    // (as far as 600 units, kept in front of the eye)
    var length_ = 600.0;
    if towards.w < 0.0 {
        length_ = min(length_, (c0.w - 0.3) / -towards.w);
    }
    let c1 = c0 + towards * length_;
    let a = vec2<f32>((c0.x / c0.w * 0.5 + 0.5) * size.x, (0.5 - c0.y / c0.w * 0.5) * size.y);
    let b = vec2<f32>((c1.x / c1.w * 0.5 + 0.5) * size.x, (0.5 - c1.y / c1.w * 0.5) * size.y);
    let count = i32(clamp(distance(a, b) / 5.0, 4.0, 40.0));
    var before = 0.0;
    var hit = -1.0;
    var last = 0.0;
    for (var i = 1; i <= count; i = i + 1) {
        // (an even share of the way across the screen, as a share of the ray's length: perspective-correct)
        let f = min((f32(i) - 1.0 + jitter) / f32(count) + 0.5 / f32(count), 1.0);
        let t = (f / c1.w) / ((1.0 - f) / c0.w + f / c1.w);
        let pixel = mix(a, b, f);
        if pixel.x < 0.0 || pixel.y < 0.0 || pixel.x >= size.x || pixel.y >= size.y {
            break;
        }
        let p = origin + dir * (length_ * t);
        let behind = modern_world_at(vec2<i32>(pixel));
        let ray = distance(p, globals.eye.xyz);
        if behind.w < 1.0 {
            let scene = distance(behind.xyz, globals.eye.xyz);
            // (passed behind what the picture shows there, by less than a thick thing's depth: the step's length or so)
            if ray > scene && ray - scene < max(abs(ray - last) * 1.5, max(1.0, scene * 0.03)) {
                hit = f;
                break;
            }
        }
        before = f;
        last = ray;
    }
    if hit > 0.0 {
        var lo = before;
        var hi = hit;
        for (var k = 0; k < 6; k = k + 1) {
            let mid = (lo + hi) * 0.5;
            let t = (mid / c1.w) / ((1.0 - mid) / c0.w + mid / c1.w);
            let p = origin + dir * (length_ * t);
            let behind = modern_world_at(vec2<i32>(mix(a, b, mid)));
            if behind.w < 1.0 && distance(p, globals.eye.xyz) > distance(behind.xyz, globals.eye.xyz) {
                hi = mid;
            } else {
                lo = mid;
            }
        }
        let uv = mix(a, b, hi) / size + wobble;
        // (faded towards the picture's edges, where the trace runs out of picture, and towards the ray's far end)
        let edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
        let fade = smoothstep(0.0, 0.08, edge) * (1.0 - smoothstep(0.8, 1.0, hi));
        let traced = textureSampleLevel(screen_tex, screen_samp, clamp(uv, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
        return vec4<f32>(mix(modern_sky(dir), traced, fade), 1.0);
    }
    // (the sky as the picture has it, domes and clouds and all, where the ray's far end lands on sky; a far end past the
    // picture's edge takes the sky at the edge, eased towards the sky's colour the further past it lies)
    let far = modern_project(origin + dir * 3000.0);
    if far.w > 0.0 {
        let inside = clamp(far.xy, vec2<f32>(0.0), size - vec2<f32>(1.0));
        if modern_world_at(vec2<i32>(inside)).w >= 1.0 {
            let past = length(far.xy - inside) / size.y;
            let edge_sky = textureSampleLevel(screen_tex, screen_samp, clamp(inside / size + wobble, vec2<f32>(0.0), vec2<f32>(1.0)), 0.0).rgb;
            return vec4<f32>(mix(edge_sky, modern_sky(dir), clamp(past * 0.5, 0.0, 0.6)), 2.0);
        }
    }
    return vec4<f32>(modern_sky(dir), 3.0);
}

@fragment
fn fs_water_modern(in: LiquidOut) -> @location(0) vec4<f32> {
    let time = liquid.modern.x;
    let surface = normalize(in.normal);
    let xy = in.world.xy;
    let to_eye = globals.eye.xyz - in.world;
    let eye_distance = length(to_eye);
    let v = to_eye / max(eye_distance, 1e-4);
    // The waves: the noise's normals in three layers, the two fine ones drifting with the original's flow (its phase is a
    // texture offset over 40-unit tiles) and across each other, the wide swell slowly; quieter with the distance.
    let flow = vec2<f32>(liquid.phases.x, -liquid.phases.x) * 40.0;
    let a = textureSample(noise_tex, liquid_samp, (xy + flow) / 13.0).xyz * 2.0 - 1.0;
    let b = textureSample(noise_tex, liquid_samp, (vec2<f32>(xy.y, -xy.x) - flow * 0.6 + vec2<f32>(time * 0.11, 0.0)) / 8.0).xyz * 2.0 - 1.0;
    let c = textureSample(noise_tex, liquid_samp, (xy + vec2<f32>(time * 0.25, time * 0.13)) / 70.0).xyz * 2.0 - 1.0;
    let foam_noise = textureSample(noise_tex, liquid_samp, (xy - flow * 1.5 + vec2<f32>(0.0, time * 0.05)) / 5.0).a;
    // (a falling sheet: the original's water texture running down its slope, as its rippling pass runs it, faster)
    let steep = clamp((1.0 - surface.z) * 2.0, 0.0, 1.0);
    var down = vec2<f32>(0.0);
    if surface.z < 0.9999 {
        down = slope(surface);
    }
    let fall_tex = textureSample(water_tex, liquid_samp, xy / 40.0 - liquid.phases.y * 4.0 * down).rgb;
    let calm = liquid.modern.y / (1.0 + eye_distance / 120.0);
    var tilt = (a.xy / max(a.z, 0.2) + b.xy / max(b.z, 0.2) * 0.7 + c.xy / max(c.z, 0.2) * 1.4) * 0.22 * calm;
    // (the client's own storms: the rain's rings spreading on the water near the eye, and the whole surface roughened)
    if globals.storm.x > 0.001 && surface.z > 0.9 {
        let near = 1.0 - smoothstep(12.0, 40.0, eye_distance);
        if near > 0.0 {
            tilt = tilt + rain_drops(xy, globals.player.w).xy * 0.5 * near;
        }
        tilt = tilt + b.xy * 0.25 * globals.storm.x;
    }
    // (the bent normal in the surface's own frame, so a falling sheet's waves lie along it)
    var across = cross(surface, vec3<f32>(0.0, 1.0, 0.0));
    if length(across) < 0.01 {
        across = vec3<f32>(1.0, 0.0, 0.0);
    }
    across = normalize(across);
    let along = cross(across, surface);
    let n = normalize(surface + across * tilt.x + along * tilt.y);

    // What lies behind the surface, and how much water the eye looks through to it.
    let pixel = vec2<i32>(in.clip.xy);
    let size = vec2<f32>(textureDimensions(depth_tex));
    let straight = modern_world_at(pixel);
    var thickness = 400.0;
    var depth_below = 400.0;
    if straight.w < 1.0 {
        thickness = max(distance(straight.xyz, globals.eye.xyz) - eye_distance, 0.0);
        depth_below = max(in.world.z - straight.z, 0.0);
    }
    // The refraction: the picture so far bent by the waves (less in the shallows), unless what lands there stands in front
    // of the water.
    let bend = n.xy * 0.035 * clamp(thickness / 3.0, 0.0, 1.0) * clamp(1.0 - eye_distance / 400.0, 0.2, 1.0);
    var uv = in.clip.xy / size + vec2<f32>(bend.x, -bend.y);
    var seen = modern_world_at(vec2<i32>(uv * size));
    if seen.w < 1.0 && distance(seen.xyz, globals.eye.xyz) < eye_distance {
        uv = in.clip.xy / size;
        seen = straight;
    }
    var through = 400.0;
    if seen.w < 1.0 {
        through = max(distance(seen.xyz, globals.eye.xyz) - eye_distance, 0.0);
    }
    let below = textureSampleLevel(screen_tex, screen_samp, uv, 0.0).rgb;
    // The water's body: the colour the original gives a deep sheet of it (its first pass: the water texture in the type's
    // colour, lit by the water light and the ambient), seen through more of it the deeper the eye looks; each channel
    // absorbed by how little of it the type's colour has (its hue), as strongly as the type is opaque.
    let tint = clamp(in.colour.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let hue = tint / max(max(tint.r, max(tint.g, tint.b)), 0.02);
    let density = 0.22 * (in.colour.a / 0.8);
    let survives = exp(-(vec3<f32>(1.15) - hue) * density * through);
    let l = normalize(liquid.to_light.xyz);
    let sheet = textureSample(water_tex, liquid_samp, xy / 40.0 + vec2<f32>(liquid.phases.x, -liquid.phases.x)).rgb;
    let body = sheet * lit(surface, tint);
    // (never quite clear: even the shallows keep a veil of the water's own colour)
    let veil = max(vec3<f32>(1.0) - survives, vec3<f32>(0.42));
    let refracted = below * (vec3<f32>(1.0) - veil) + body * veil;
    // The mirror: the reflected ray traced across the picture, weighted by Fresnel (Schlick's, water's 2% head-on).
    // (the mirror's ray off the swell and a little of the fine waves; the rest of the fine waves ripple where it is read)
    let smooth_n = normalize(surface + (across * tilt.x + along * tilt.y) * 0.3);
    let r = reflect(-v, smooth_n);
    let jitter = fract(textureLoad(noise_tex, vec2<i32>(in.clip.xy) % vec2<i32>(256), 0).a * 37.0) * 0.5;
    let wobble = vec2<f32>(tilt.x, -tilt.y) * 0.025 * clamp(1.0 - eye_distance / 300.0, 0.2, 1.0);
    let traced = modern_reflection(in.world + surface * 0.05, normalize(vec3<f32>(r.xy, abs(r.z))), jitter, wobble);
    let reflected = traced.rgb;
    let facing = clamp(dot(n, v), 0.0, 1.0);
    let fresnel = 0.02 + 0.98 * pow(1.0 - facing, 5.0);
    var colour = mix(refracted, reflected, fresnel);
    // The glint: the water light off the waves, a sharp sun and a broad sheen.
    let h = normalize(l + v);
    let nh = max(dot(n, h), 0.0);
    var glint = liquid.specular.rgb * (pow(nh, 700.0) * 3.0 + pow(nh, 90.0) * 0.3) * select(0.0, 1.0, l.z > -0.05);
    // (the client's own storms: the sun hidden by the rain's clouds or the dust)
    if storm_on() {
        glint = glint * storm_sun() * (1.0 - storm_sky_haze(normalize(globals.light.xyz)).a);
    }
    // (the client's own storm skies: the sun's glint gone under the cloud deck's shadow)
    if clouds_on() {
        glint = glint * (1.0 - cloud_shade(in.world));
    }
    // The foam: broken patches along the shallows, worn into the noise, and the white water down a falling sheet (the
    // original's texture running down it as streaks).
    let shallow = 1.0 - clamp(depth_below / 0.7, 0.0, 1.0);
    let shore = smoothstep(0.58, 0.78, foam_noise) * shallow * shallow * 0.7;
    let streaks = dot(fall_tex, vec3<f32>(0.333));
    let white = clamp(steep * (0.45 + streaks * 0.6), 0.0, 1.0);
    let foam = max(shore, white) * liquid.modern.y;
    let foam_lit = (liquid.ambient.rgb + liquid.light.rgb * max(dot(surface, l), 0.0) * 0.8) * mix(1.0, 0.8 + streaks * 0.4, steep);
    colour = mix(colour + glint * (1.0 - foam), foam_lit, foam * 0.9);
    let debug = liquid.modern.z;
    if debug > 0.5 && debug < 1.5 {
        colour = reflected;
    } else if debug > 1.5 && debug < 2.5 {
        colour = refracted;
    } else if debug > 2.5 && debug < 3.5 {
        colour = vec3<f32>(foam);
    } else if debug > 3.5 {
        colour = select(select(vec3<f32>(0.0, 0.0, 1.0), vec3<f32>(0.0, 1.0, 0.0), traced.w < 2.5), vec3<f32>(1.0, 0.0, 0.0), traced.w < 1.5);
    }
    // (the edge where the water meets the ground blended in over a few centimetres)
    let edge = smoothstep(0.0, 0.12, thickness);
    return vec4<f32>(fogged(colour, in.world), edge);
}

// The client's own underwater look (`Renderer::modern_underwater`, with pass 8's uniform): a water surface seen from below.
// The line of sight leaves the water bent away from the surface's normal (Snell's law, water at 1.33): within the circle
// where it still can (Snell's window) the sky shows, squeezed into it, with the sun; outside it the surface mirrors the
// water below (total internal reflection), the window's rim softened by Fresnel and rippled by the waves. Then the water
// between the surface and the eye, as everything under it is seen.
@fragment
fn fs_water_under(in: LiquidOut) -> @location(0) vec4<f32> {
    let time = liquid.modern.x;
    let xy = in.world.xy;
    let to_eye = globals.eye.xyz - in.world;
    let eye_distance = length(to_eye);
    let v = to_eye / max(eye_distance, 1e-4);
    // (the waves as the modern water has them from above, quieter further off)
    let flow = vec2<f32>(liquid.phases.x, -liquid.phases.x) * 40.0;
    let a = textureSample(noise_tex, liquid_samp, (xy + flow) / 13.0).xyz * 2.0 - 1.0;
    let b = textureSample(noise_tex, liquid_samp, (vec2<f32>(xy.y, -xy.x) - flow * 0.6 + vec2<f32>(time * 0.11, 0.0)) / 8.0).xyz * 2.0 - 1.0;
    let c = textureSample(noise_tex, liquid_samp, (xy + vec2<f32>(time * 0.25, time * 0.13)) / 70.0).xyz * 2.0 - 1.0;
    let calm = liquid.modern.y / (1.0 + eye_distance / 60.0);
    let tilt = (a.xy / max(a.z, 0.2) + b.xy / max(b.z, 0.2) * 0.7 + c.xy / max(c.z, 0.2) * 1.4) * 0.22 * calm;
    var surface = normalize(in.normal);
    if surface.z < 0.0 {
        surface = -surface;
    }
    let n = normalize(surface + vec3<f32>(tilt, 0.0));
    // The water below, mirrored: its glow looking down from the surface.
    let mirrored = water_glow(water_depth(in.world) + globals.water.z * 0.3);
    var colour = mirrored;
    let out = refract(-v, -n, 1.33);
    if dot(out, out) > 0.0 {
        let up = normalize(out);
        // (Schlick's Fresnel by the angle in the air: all mirror at the window's rim)
        let fresnel = 0.02 + 0.98 * pow(1.0 - clamp(dot(up, n), 0.0, 1.0), 5.0);
        let l = normalize(liquid.to_light.xyz);
        let toward = max(dot(up, l), 0.0);
        let sun = liquid.specular.rgb * (pow(toward, 900.0) * 24.0 + pow(toward, 30.0) * 0.6) * select(0.0, 1.0, l.z > -0.05);
        colour = mix(modern_sky(up) + sun, mirrored, fresnel);
    }
    return vec4<f32>(through_water(colour, in.world, water_grain(in.clip.xy)), 1.0);
}
