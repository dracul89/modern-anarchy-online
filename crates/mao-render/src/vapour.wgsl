// The modern smoke and steam (after `globals.wgsl`): the client's own look for the sprites of the original's smoke streams
// (`_GfxControlSmoke_t`), its spreading smoke (`_GfxControlGlobalSmoke_t`) and the vents' steam, drawn from the same
// sprites: each keeps the place, size, colour, alpha and frame of its sheet the original's data give it. What is new: the
// sprite is a puff of the client's noise (`noise.rs`) worn thinner as it ages, rounded and lit by the sun and the sky as a
// ball of vapour would be (steam bright where the sun shines through it), faded where it meets the ground or a wall (no
// hard edge where the sheet cuts through them) and as it nears the camera, and faded into the fog as the world is.
//
// The sprites arrive as `particle.wgsl`'s do, with a fifth word: x the kind (1 smoke, 2 steam), y the sprite's age as a
// share of its life, z a number of its own (0..1) to tell it from its neighbours.

struct Vapour {
    // The frame's view and projection inverted: a pixel and its depth back to the world.
    inverse: mat4x4<f32>,
    // x: the seconds the renderer has run.
    params: vec4<f32>,
}

@group(1) @binding(0) var sheet: texture_2d<f32>;
@group(1) @binding(1) var samp: sampler;
@group(2) @binding(0) var depth_tex: texture_2d<f32>;
@group(2) @binding(1) var noise_tex: texture_2d<f32>;
@group(2) @binding(2) var noise_samp: sampler;
@group(2) @binding(3) var<uniform> vapour: Vapour;

struct In {
    @builtin(vertex_index) corner: u32,
    @location(0) centre: vec4<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) rect: vec4<f32>,
    @location(3) right: vec4<f32>,
    @location(4) up: vec4<f32>,
    @location(5) puff: vec4<f32>,
}

struct Out {
    @builtin(position) position: vec4<f32>,
    @location(0) offset: vec2<f32>,
    @location(1) colour: vec4<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) world: vec3<f32>,
    @location(4) puff: vec4<f32>,
    // x: 1 for a soft dot (no sheet); y: the sprite's half size (world units), how deep it is taken to be.
    @location(5) shape: vec2<f32>,
}

// A camera-facing quad its width across and its height up, turned in its plane by its spin (as `vs_particle` draws
// a billboard), and turned a little more as it ages, each its own way.
@vertex
fn vs_vapour(in: In) -> Out {
    var corners = array<vec2<f32>, 6>(vec2(-1.0, -1.0), vec2(1.0, -1.0), vec2(-1.0, 1.0), vec2(-1.0, 1.0), vec2(1.0, -1.0), vec2(1.0, 1.0));
    let c = corners[in.corner];
    let tall = select(in.centre.w, in.up.w, in.up.w > 0.0);
    let q = vec2(c.x * in.centre.w, c.y * tall);
    let cs = cos(in.right.w);
    let sn = sin(in.right.w);
    let turned = vec2(q.x * cs + q.y * sn, q.y * cs - q.x * sn);
    let world = in.centre.xyz + (globals.right.xyz * turned.x + globals.up.xyz * turned.y) * 0.5;
    var out: Out;
    out.position = globals.view_proj * vec4(world, 1.0);
    out.offset = c;
    out.colour = in.colour;
    out.uv = in.rect.xy + vec2(c.x * 0.5 + 0.5, 0.5 - c.y * 0.5) * in.rect.zw;
    out.world = world;
    out.puff = in.puff;
    out.shape = vec2(select(0.0, 1.0, in.rect.z == 0.0), max(min(in.centre.w, tall) * 0.5, 0.05));
    return out;
}

// How far the eye is from what the picture shows at a pixel (none drawn there: very far).
fn scene_distance(pixel: vec2<i32>) -> f32 {
    let size = vec2<i32>(textureDimensions(depth_tex));
    let p = clamp(pixel, vec2<i32>(0), size - vec2<i32>(1));
    let d = textureLoad(depth_tex, p, 0).r;
    if d >= 1.0 {
        return 1.0e6;
    }
    let ndc = vec2<f32>((f32(p.x) + 0.5) / f32(size.x) * 2.0 - 1.0, 1.0 - (f32(p.y) + 0.5) / f32(size.y) * 2.0);
    let w = vapour.inverse * vec4<f32>(ndc, d, 1.0);
    return distance(w.xyz / w.w, globals.eye.xyz);
}

// Premultiplied: the colour already times its alpha; the alpha is how much of what is behind it hides (steam hides less
// than it adds: it glows a little).
@fragment
fn fs_vapour(in: Out) -> @location(0) vec4<f32> {
    let steam = in.puff.x > 1.5;
    let age = clamp(in.puff.y, 0.0, 1.0);
    let seed = in.puff.z;
    let time = vapour.params.x;
    // The sprite's own shape: its sheet's frame as the original draws it (or a soft dot).
    let texel = textureSample(sheet, samp, in.uv);
    let r2 = dot(in.offset, in.offset);
    let dot_alpha = select(0.0, pow(1.0 - min(r2, 1.0), 2.0), r2 < 1.0);
    let sheet_alpha = select(texel.a, dot_alpha, in.shape.x > 0.5);
    let sheet_rgb = select(texel.rgb, vec3<f32>(1.0), in.shape.x > 0.5);
    // The puff: two octaves of noise in the sprite's own turned frame, drifting slowly as it ages, wearing its edges away
    // more the older it is.
    let angle = seed * 6.2832 + age * (seed - 0.5) * 2.5;
    let rot = mat2x2<f32>(cos(angle), sin(angle), -sin(angle), cos(angle));
    let p = rot * in.offset;
    let base = vec2<f32>(seed * 17.0, seed * 31.0);
    let n1 = textureSample(noise_tex, noise_samp, base + p * 0.22 + vec2<f32>(0.0, age * 0.12 + time * 0.01));
    let n2 = textureSample(noise_tex, noise_samp, base * 1.7 + p * 0.5 - vec2<f32>(age * 0.2, 0.0));
    let n = n1.a * 0.65 + n2.a * 0.35;
    let ball = clamp(1.0 - r2, 0.0, 1.0);
    // (steam worn less: its glow is in its core)
    let wear = select(0.25 + age * 0.3, 0.06 + age * 0.22, steam);
    let puff = smoothstep(wear, wear + 0.4, n * 0.75 + ball * 0.55);
    // (as dense overall as the original's sprite: the worn puff made up to its mean)
    var alpha = clamp(in.colour.a * sheet_alpha * puff * select(1.25, 1.75, steam), 0.0, 1.0);
    // Soft where it meets what is drawn (the ground, a wall, the stack it leaves), and away as it nears the eye.
    let frag_distance = distance(in.world, globals.eye.xyz);
    let behind = scene_distance(vec2<i32>(in.position.xy));
    let soft = clamp((behind - frag_distance) / max(in.shape.y * 0.8, 0.25), 0.0, 1.0);
    let near = clamp((frag_distance - 0.6) / 2.0, 0.0, 1.0);
    alpha = alpha * soft * near;
    // The light: the puff rounded like a ball (its normal from the quad's place, bent by the noise), lit by the sun and the
    // sky as the meshes are, then taken relative to the light a flat sprite facing the eye would have: the puff is as bright
    // overall as the original's sprite (its colour is the original's), only shaded across itself, lighter where the sun
    // meets it and darker under it. Steam also forward-scatters the sun (bright when the eye looks towards the sun
    // through it).
    let v = normalize(globals.eye.xyz - in.world);
    let bump = (n1.xy * 2.0 - 1.0) * 0.6;
    let lean = in.offset + bump;
    let z = sqrt(clamp(1.0 - dot(in.offset, in.offset) * 0.7, 0.05, 1.0));
    let normal = normalize(globals.right.xyz * lean.x + globals.up.xyz * lean.y + v * z);
    let sun = normalize(globals.light.xyz);
    let d = day();
    var ambient = max(mix(vec3<f32>(0.34, 0.32, 0.30), vec3<f32>(0.60, 0.66, 0.76), normal.z * 0.5 + 0.5) * d, globals.ambient.rgb);
    var flat_ambient = max(vec3<f32>(0.47, 0.49, 0.53) * d, globals.ambient.rgb);
    var sun_colour = vec3<f32>(0.60, 0.56, 0.48) * d;
    if scripted() {
        ambient = max(globals.script_ambient.rgb, globals.ambient.rgb);
        flat_ambient = ambient;
        sun_colour = globals.script_sun.rgb;
    }
    let wrap = pow(clamp(dot(normal, sun) * 0.5 + 0.5, 0.0, 1.0), 1.5);
    let flat_wrap = pow(clamp(dot(v, sun) * 0.5 + 0.5, 0.0, 1.0), 1.5);
    // (thicker in the middle: a little darker there, as light gets less far in)
    let thick = 1.0 - 0.3 * ball * select(1.0, 0.3, steam);
    var light = ambient * (0.8 + 0.2 * normal.z) + sun_colour * wrap * thick;
    let reference = flat_ambient + sun_colour * flat_wrap;
    var shade = clamp(light / max(reference, vec3<f32>(0.05)), vec3<f32>(0.45), vec3<f32>(1.6));
    if steam {
        let through = pow(clamp(dot(-v, sun), 0.0, 1.0), 6.0);
        shade = shade + through * 0.8;
    }
    // The colour: the sprite's (the original's colour times its sheet).
    let albedo = clamp(sheet_rgb * in.colour.rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let far = globals.horizon.w;
    let near_fog = globals.eye.w;
    let fog = clamp((frag_distance - near_fog) / max(far - near_fog, 1.0), 0.0, 1.0) * globals.fog.w;
    let colour = fogged_by(albedo * shade, fog);
    // (steam is added as the original adds it, hiding a little of what is behind; smoke is laid over)
    let hides = select(alpha, alpha * 0.3, steam);
    return vec4<f32>(colour * alpha, hides);
}
