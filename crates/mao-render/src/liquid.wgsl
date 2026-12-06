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

// ---- The client's own lava and toxic liquid (`Renderer::modern_liquids`, with pass 8's uniform) ----
//
// Not the original's: each is drawn as a body rather than a tinted sheet. The lava is molten rock: a crust of cooling
// plates, dark and cracked, drifting on a glowing flow that shows through the cracks between them and wells up where they
// part, its heat pulsing slowly across it; a falling sheet runs bright and fast, and the rock glows where the lava meets it.
// Its light is its own, as bright by night as by day (and past white for the glow round it). The toxic liquid is a thick
// sludge in its type's colour: slow swirls of scum over a faintly glowing body, bubbles swelling and bursting, an oily
// sheen, the sky mirrored by Fresnel and a crust of scum where it meets the bank. Neither is drawn with the camera under a
// liquid (the original's way then).

// A net of plates: cells whose middles wander slowly. x: how far the point is from the edge between its nearest two cells
// (twice or so the distance: a crack where it is small); yz: the nearest cell's two random numbers.
fn hot_plates(p: vec2<f32>, t: f32) -> vec3<f32> {
    let cell = floor(p);
    let f = p - cell;
    var d1 = 9.0;
    var d2 = 9.0;
    var id = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let o = vec2<f32>(f32(i), f32(j));
            let h = water_hash(cell + o);
            let wander = 0.22 * sin(vec2<f32>(t * 0.13, t * 0.11) * (0.5 + h) + 6.2832 * h.yx);
            let d = length(o + vec2<f32>(0.5) + (h - vec2<f32>(0.5)) * 0.55 + wander - f);
            if d < d1 {
                d2 = d1;
                d1 = d;
                id = h;
            } else if d < d2 {
                d2 = d;
            }
        }
    }
    return vec3<f32>(d2 - d1, id);
}

// Molten rock's colour by its heat (0 cold, 1 white-hot): a dull red through orange to yellow-white, as hot iron glows.
fn lava_heat(t: f32) -> vec3<f32> {
    let k = clamp(t, 0.0, 1.0);
    let dull = vec3<f32>(0.32, 0.025, 0.0);
    let red = vec3<f32>(0.95, 0.16, 0.01);
    let orange = vec3<f32>(1.0, 0.48, 0.06);
    let yellow = vec3<f32>(1.0, 0.86, 0.45);
    if k < 0.35 {
        return dull * (k / 0.35);
    }
    if k < 0.6 {
        return mix(dull, red, (k - 0.35) / 0.25);
    }
    if k < 0.85 {
        return mix(red, orange, (k - 0.6) / 0.25);
    }
    return mix(orange, yellow, (k - 0.85) / 0.15);
}

// How much liquid lies behind a pixel along the eye's line (from the depth copy), and the copy's word on it: x the
// thickness, y 1 when something was drawn there.
fn hot_thickness(pixel: vec2<f32>, eye_distance: f32) -> vec2<f32> {
    let behind = modern_world_at(vec2<i32>(pixel));
    if behind.w >= 1.0 {
        return vec2<f32>(400.0, 0.0);
    }
    return vec2<f32>(max(distance(behind.xyz, globals.eye.xyz) - eye_distance, 0.0), 1.0);
}

@fragment
fn fs_lava_modern(in: LiquidOut) -> @location(0) vec4<f32> {
    let time = liquid.modern.x;
    let surface = normalize(in.normal);
    let xy = in.world.xy;
    let eye_distance = distance(globals.eye.xyz, in.world);
    // The flow: the whole sheet creeping, down a slope running, faster the steeper; the net bent by slow noise so the
    // plates are no grid.
    let steep = clamp((1.0 - surface.z) * 2.5, 0.0, 1.0);
    var down = vec2<f32>(0.0);
    if surface.z < 0.9999 {
        down = slope(surface);
    }
    let creep = vec2<f32>(time * 0.05, time * 0.032) + down * time * (0.3 + 3.0 * steep);
    let wide = vec2<f32>(storm_fbm(xy * 0.017 + vec2<f32>(time * 0.006, 0.0)), storm_fbm(xy * 0.017 + vec2<f32>(8.4, time * 0.005))) - vec2<f32>(0.5);
    let warp = vec2<f32>(storm_fbm(xy * 0.06 + wide * 2.0 + vec2<f32>(time * 0.012, 0.0)), storm_fbm(xy * 0.06 + wide * 2.0 + vec2<f32>(3.1, time * 0.01))) - vec2<f32>(0.5);
    let p = (xy - creep) / 5.2 + warp * 1.6 + wide * 4.0;
    let plates = hot_plates(p, time);
    let fine = hot_plates(p * 2.9 + vec2<f32>(7.3, 1.9), time * 1.4);
    // The heat under the crust: wide slow swells of it, and a slower pulse through the whole.
    let swell = storm_fbm(xy * 0.022 + wide * 1.5 + vec2<f32>(time * 0.018, -time * 0.013));
    let pulse = 0.5 + 0.5 * sin(time * 0.6 + swell * 7.0);
    // (the cracks between the plates, wider where it is hotter and brighter along some of their length; the fine cracks
    // across the plates, fainter; some plates melted through: the open pools; rivers of it winding through the crust; a
    // falling sheet nearly all molten)
    let crack = (1.0 - smoothstep(0.0, 0.04 + 0.2 * swell * swell, plates.x)) * mix(0.55, 1.0, storm_noise(p * 1.3 + vec2<f32>(time * 0.05, 0.0)));
    let hairline = (1.0 - smoothstep(0.0, 0.04, fine.x)) * 0.4 * smoothstep(0.35, 0.65, swell);
    let open = smoothstep(0.74, 0.95, swell * 0.7 + plates.y * 0.45);
    let river = smoothstep(0.6, 0.74, storm_fbm(xy * 0.012 + wide * 1.2 + creep * 0.004));
    var molten = max(max(crack, hairline * (1.0 - open)), max(max(open, river), steep * 0.9));
    // (far off the net would only shimmer: it fades to its average)
    let far = smoothstep(90.0, 420.0, eye_distance);
    molten = mix(molten, 0.32 + 0.2 * swell, far);
    // The bank: where the lava meets the rock (little of it behind the surface) a hot seam, and the edge blended in.
    let behind = hot_thickness(in.clip.xy, eye_distance);
    let bank = (1.0 - smoothstep(0.0, 0.9, behind.x)) * behind.y;
    // (the molten rock's own streaks, drawn out along its flow: cooler skins and hotter threads)
    let along = select(normalize(vec2<f32>(0.05, 0.032)), down, steep > 0.05);
    let across = vec2<f32>(-along.y, along.x);
    let streak = storm_fbm(vec2<f32>(dot(xy - creep * 1.6, along) * 0.09, dot(xy, across) * 0.6) + wide * 3.0);
    let heat = clamp(molten * (0.62 + 0.38 * pulse) * mix(1.0, 0.72 + 0.5 * streak, smoothstep(0.5, 1.0, molten) * (1.0 - far)) + bank * 0.35, 0.0, 1.0);
    // The crust: dark rock, rough, lit as rock is by the light and the ambient, and warmed by the heat under it near
    // the cracks.
    let grain = textureSample(noise_tex, liquid_samp, xy / 2.3 - creep * 0.3);
    let tilt = (grain.xyz * 2.0 - 1.0).xy * 0.45 * (1.0 - far);
    let n = normalize(surface + vec3<f32>(tilt, 0.0));
    let rock = vec3<f32>(0.034, 0.029, 0.028) * (0.45 + 1.1 * grain.a * grain.a);
    let l = normalize(liquid.to_light.xyz);
    let lit_rock = rock * (liquid.ambient.rgb + liquid.light.rgb * max(dot(n, l), 0.0)) * 1.2;
    let v = normalize(globals.eye.xyz - in.world);
    let sheen = liquid.specular.rgb * pow(max(dot(n, normalize(l + v)), 0.0), 30.0) * 0.06;
    // (a plate's edges red with the heat under them, and the crust thinner and warmer where the flow below is hotter)
    let edge = clamp(1.0 - plates.x * 3.0, 0.0, 1.0);
    let warm = lava_heat(0.45) * (edge * edge * 0.45 + smoothstep(0.45, 0.8, swell) * 0.06) * (0.6 + 0.4 * pulse);
    let crust = lit_rock + sheen + warm * (1.0 - far);
    // The glow: past white with the client's glow on (`detail.y`), so the hottest of it blooms.
    let gain = select(1.0, 1.9, globals.detail.y > 0.0);
    let glow = lava_heat(heat) * gain * (0.7 + 0.6 * heat);
    let cover = smoothstep(0.05, 0.6, heat);
    var colour = mix(crust, glow, cover);
    // (the fog takes the glow less than the rock: the glow shines through it)
    let lit_fog = fogged(colour, in.world);
    colour = mix(lit_fog, max(lit_fog, glow * cover * 0.6), 0.5);
    return vec4<f32>(colour, smoothstep(0.0, 0.1, behind.x));
}

// One cell's bubble on the toxic liquid at `t`: x how much of its dome is under the point (0 to 1, its top 1), y the ring
// it leaves bursting, z the dome's slope across the point (for its glint), as the point's way from the bubble's middle.
fn toxic_bubble(p: vec2<f32>, t: f32) -> vec4<f32> {
    let cell = floor(p);
    let f = p - cell;
    var dome = 0.0;
    var ring = 0.0;
    var away = vec2<f32>(0.0);
    for (var j = -1; j <= 1; j = j + 1) {
        for (var i = -1; i <= 1; i = i + 1) {
            let o = vec2<f32>(f32(i), f32(j));
            let h = water_hash(cell + o);
            let h2 = water_hash(cell + o + vec2<f32>(17.0, 31.0));
            // (each its own life: 2.5 to 6.5 seconds, a third of them quiet)
            let life = 2.5 + 4.0 * h2.x;
            let age = fract(t / life + h.x);
            if h2.y < 0.33 {
                continue;
            }
            let middle = o + vec2<f32>(0.2) + h * 0.6;
            let to = f - middle;
            let d = length(to);
            let most = 0.16 + 0.22 * h2.y;
            // (it swells for most of its life, then bursts: a ring spreading and fading)
            let grown = most * smoothstep(0.0, 0.8, age);
            if age < 0.8 && d < grown {
                let k = d / max(grown, 0.001);
                let height = sqrt(max(1.0 - k * k, 0.0));
                if height > dome {
                    dome = height;
                    away = to / max(d, 0.001) * k;
                }
            } else if age >= 0.8 {
                let burst = (age - 0.8) / 0.2;
                let r = most * (1.0 + burst * 1.6);
                ring = max(ring, (1.0 - smoothstep(0.0, 0.05, abs(d - r))) * (1.0 - burst));
            }
        }
    }
    return vec4<f32>(dome, ring, away);
}

@fragment
fn fs_toxic_modern(in: LiquidOut) -> @location(0) vec4<f32> {
    let time = liquid.modern.x;
    let surface = normalize(in.normal);
    let xy = in.world.xy;
    let eye_distance = distance(globals.eye.xyz, in.world);
    let v = normalize(globals.eye.xyz - in.world);
    let tint = clamp(in.colour.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let hue = tint / max(max(tint.r, max(tint.g, tint.b)), 0.02);
    // The sludge: slow swirls (the noise bent by itself), heavy waves.
    let flow = vec2<f32>(liquid.phases.x, -liquid.phases.x) * 12.0;
    let warp = vec2<f32>(storm_fbm(xy * 0.09 + vec2<f32>(time * 0.02, 0.0)), storm_fbm(xy * 0.09 + vec2<f32>(5.2, -time * 0.017))) - vec2<f32>(0.5);
    let swirl = storm_fbm(xy * 0.16 + warp * 3.0 + flow * 0.05);
    let a = textureSample(noise_tex, liquid_samp, (xy + flow) / 9.0 + warp * 0.2).xyz * 2.0 - 1.0;
    let far = smoothstep(60.0, 300.0, eye_distance);
    var tilt = a.xy / max(a.z, 0.3) * 0.05 * (1.0 - far);
    // The bubbles, near enough to see them.
    var bubble = vec4<f32>(0.0);
    if eye_distance < 70.0 {
        bubble = toxic_bubble(xy / 1.7 + warp, time);
        bubble = bubble * (1.0 - smoothstep(40.0, 70.0, eye_distance));
        tilt = tilt + bubble.zw * 0.9;
    }
    let n = normalize(surface + vec3<f32>(tilt, 0.0));
    // The body: dark sludge in the type's hue, its scum lighter and yellowed, glowing faintly of itself (more seen by
    // night), lit by the light and the ambient.
    let l = normalize(liquid.to_light.xyz);
    let deep = hue * vec3<f32>(0.04, 0.07, 0.025) + vec3<f32>(0.012, 0.01, 0.0);
    let scum = mix(hue * 0.22, vec3<f32>(0.26, 0.23, 0.05), 0.55);
    let body = mix(deep, scum, smoothstep(0.48, 0.8, swirl) * 0.85);
    let light = liquid.ambient.rgb + liquid.light.rgb * max(dot(n, l), 0.0);
    let gain = select(1.0, 1.5, globals.detail.y > 0.0);
    let glow = hue * (0.03 + 0.06 * smoothstep(0.3, 0.7, swirl)) * gain * mix(1.0, 0.35, globals.ambient.w);
    var colour = body * light * 0.8 + glow;
    // (a bubble's skin: the sludge thinned and lighter over its dome; its burst ring a lighter scum)
    colour = mix(colour, scum * light * 1.3 + glow, bubble.x * bubble.x * 0.5 + bubble.y * 0.6);
    // (and a dark line round its foot)
    colour = colour * (1.0 - smoothstep(0.0, 0.35, bubble.x) * (1.0 - smoothstep(0.35, 0.7, bubble.x)) * 0.5);
    // The oily sheen: the colours of a thin film, shifting with the swirls and the angle it is seen at.
    let facing = clamp(dot(n, v), 0.0, 1.0);
    let film = swirl * 2.3 + facing * 1.7 + time * 0.03;
    let rainbow = vec3<f32>(0.5) + 0.5 * cos(6.2832 * (vec3<f32>(film) + vec3<f32>(0.0, 0.33, 0.67)));
    colour = colour + rainbow * 0.09 * smoothstep(0.5, 0.75, swirl) * (1.0 - far) * (0.3 + 0.7 * max(dot(surface, l), 0.0)) * (liquid.ambient.rgb + liquid.light.rgb);
    // The mirror: the sky by Fresnel, and the light's glint off the waves and the bubbles.
    let fresnel = 0.03 + 0.97 * pow(1.0 - facing, 5.0);
    let r = reflect(-v, n);
    colour = mix(colour, modern_sky(normalize(vec3<f32>(r.xy, abs(r.z)))), fresnel * 0.4);
    let nh = max(dot(n, normalize(l + v)), 0.0);
    colour = colour + liquid.specular.rgb * (pow(nh, 220.0) * 1.4 + pow(nh, 40.0) * 0.12) * select(0.0, 1.0, l.z > -0.05);
    // The bank: a crust of scum where it meets the ground, broken by the noise, and the edge blended in.
    let behind = hot_thickness(in.clip.xy, eye_distance);
    let shallow = (1.0 - smoothstep(0.0, 0.6, behind.x)) * behind.y;
    let crust = smoothstep(0.35, 0.6, storm_noise(xy * 1.7) * 0.6 + shallow * 0.7) * shallow;
    colour = mix(colour, scum * light * 1.2, crust * 0.8);
    return vec4<f32>(fogged(colour, in.world), smoothstep(0.0, 0.1, behind.x) * max(in.colour.a, 0.9));
}
