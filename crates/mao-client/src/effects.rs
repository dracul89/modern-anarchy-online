//! Nano effects drawn as glowing sprites in the world (the renderer's particle pass). The templates come from `gfxtweak.bin`
//! (`mao_formats::gfx`); each effect class is played as its control in Gamecode plays it (the addresses are at each function).
//! A running buff's effect (kind 1001) pulses every few seconds (`pulses`); each pulse plays its two placeholders' rings
//! ([`ring`]: the cord ribbon `_GfxControlBuffPlaceHolder_t` lays as its point turns, of which the original only ever draws the
//! forward-spinning one).

use mao_formats::gfx::{colour_curve, curve, unpack_argb, BParticles, Cast, Cords, Deform, Emitter, Flare, Flare1, GlobalSmoke, Helix, Smoke, Sparks, Sprite, Stars, Visual, VolGrid};
use mao_formats::gfx::{EffectMesh, Nano, Shield, Shield2, ShockWave, Suns, Trail2, Tracer, Tracer1, Tracer3, Tracer5, VulcanRocks, Wreck};
use mao_render::{Particle, Shell, ShellVertex, NO_SPRITE};

/// The wind the effects are pushed by, Z up: the effect handler's wind (+0x24, Sparks) and its smoothed copy (+0x30, Smoke).
/// The viewer sets it every frame (`crate::wind`); still air until then.
static WIND: std::sync::Mutex<([f32; 3], [f32; 3])> = std::sync::Mutex::new(([0.0; 3], [0.0; 3]));

pub fn set_wind(now: [f32; 3], smooth: [f32; 3]) {
    if let Ok(mut w) = WIND.lock() {
        *w = (now, smooth);
    }
}

fn wind() -> ([f32; 3], [f32; 3]) {
    WIND.lock().map(|w| *w).unwrap_or(([0.0; 3], [0.0; 3]))
}

/// `GfxVisualSprite2Type0::ProcessSprites`'s push curve of a kind at the height fraction `t` (kinds 1 to 6; 5 and 6 also move
/// the sprite on their own, which the callers do).
fn push_curve(kind: i32, t: f32) -> f32 {
    match kind {
        1 | 5 => 1.0,
        2 | 6 => t,
        3 => t * t,
        4 => (t * t + t) * 0.5,
        _ => 0.0,
    }
}

/// The height fraction of a push: `(height - low) / (high - low)` held to 0..1 (0 when the two heights are the same).
fn push_fraction(height: f32, (low, high): (f32, f32)) -> f32 {
    if high == low {
        0.0
    } else {
        ((height - low) / (high - low)).clamp(0.0, 1.0)
    }
}

/// `_GfxControlTracer4_t`'s three cords at `time` seconds, wound round the line from `from` to `to` (world, Z up) as FUN_100ffa7b
/// winds them: each of the twenty links of a cord drawn as a sprite of the link's width. The original's random flips and jitter
/// are stood in for by a hash of the link.
pub fn cords_particles(c: &Cords, from: [f32; 3], to: [f32; 3], time: f32) -> Vec<Particle> {
    let axis = [to[0] - from[0], to[1] - from[1], to[2] - from[2]];
    let length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    if length < 0.01 {
        return Vec::new();
    }
    let dir = axis.map(|v| v / length);
    // a frame across the line: a perpendicular and the third axis
    let seed = if dir[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let p1 = cross(dir, seed);
    let n1 = (p1[0] * p1[0] + p1[1] * p1[1] + p1[2] * p1[2]).sqrt().max(1e-6);
    let p1 = p1.map(|v| v / n1);
    let p2 = cross(dir, p1);
    let colour = [c.colour[1], c.colour[2], c.colour[3], c.colour[0]];
    let mut out = Vec::with_capacity(60);
    for cord in 0..3u32 {
        // (the three cords' phases: a third of a turn apart, spinning together)
        let mut phase = cord as f32 * std::f32::consts::TAU / 3.0 + 12.56 * time;
        for k in 0..20u32 {
            let t = k as f32 * 0.05;
            let salt = cord * 1013 + k * 7919;
            let r = ((t * std::f32::consts::PI * 20.0 / 19.0).sin() + 0.2) * c.radius;
            let along = c.radius * 0.0 + t * 1.1 * length;
            let (ca, sa) = (phase.cos(), phase.sin());
            let mut p = [0.0f32; 3];
            for i in 0..3 {
                p[i] = from[i] + dir[i] * along + p1[i] * ca * r + p2[i] * sa * r;
            }
            if hash(salt, 3) < 0.25 {
                let j = r * 0.5;
                p[0] += (hash(salt, 4) * 2.0 - 1.0) * j;
                p[2] += (hash(salt, 5) * 2.0 - 1.0) * j;
            }
            out.push(sprite(c.material, 0.0, p, c.width, colour));
            // (the step's sign flips at random a quarter of the frames in the original; here per link)
            phase += if hash(salt, 6) < 0.25 { -0.314 } else { 0.314 };
        }
    }
    out
}

/// `_GfxControlDeformer_t`'s modes 1 and 3 on a body's skinned parts (its vertex callback FUN_100d776f), `age` seconds
/// since the hit (the control's time, +0xc); nothing once the deform is over. Mode 1 pushes each vertex along its normal by
/// `amplitude × sin²(phase) × strength`, the phase taken of the vertex's place in the body's frame and of
/// `t = frequency × age`: `((x + 13t) × 13 + (y − 11t) × 17 + 19tz) × 11 + t`, so the mesh ripples for the hit's duration.
/// Mode 3 pushes every vertex alike by `sin(age) × 0.05 × strength`.
pub fn deform_parts(parts: &mut [mao_formats::model::Part], d: &Deform, age: f32) {
    let strength = d.strength_at(age);
    if strength <= 0.0 {
        return;
    }
    let t = d.frequency * age;
    let swell = (age as f64).sin() as f32 * 0.05 * strength;
    for part in parts {
        for v in &mut part.vertices {
            let push = if d.mode == 3 {
                swell
            } else {
                let [x, y, z] = v.position.map(|c| c as f64);
                let t64 = t as f64;
                let s = ((((x + t64 * 13.0) * 13.0 + (y - t64 * 11.0) * 17.0 + z * t64 * 19.0) * 11.0) + t64).sin() as f32;
                s * s * d.amplitude * strength
            };
            for c in 0..3 {
                v.position[c] += v.normal[c] * push;
            }
        }
    }
}

/// `_GfxControlSparks_t`'s burst at `time` seconds after the hit, thrown from `origin` (world, Z up): word 31 sparks at once and
/// up to fifteen more over the first frames the gate lets through (FUN_100f24c8), each flying as FUN_100f1bbe throws it and
/// `GfxVisualSprite2Type0::ProcessSprites` moves it (its velocity pulled down by the gravity, its colour, sizes and frame run
/// at their rates). The original's random numbers are stood in for by a hash of the spark's number.
pub fn sparks_particles(s: &Sparks, origin: [f32; 3], time: f32) -> Vec<Particle> {
    let total = (s.count.max(0) + 15) as u32;
    let mut out = Vec::with_capacity(total as usize);
    // (the frames of the burst: the gate's mask thins them; a frame is a thirtieth)
    let frame = 1.0 / 30.0 * (s.gate.max(0) as f32 + 1.0);
    for k in 0..total {
        let salt = k.wrapping_mul(6353);
        let lerp = |(a, b): (f32, f32), r: f32| a + (b - a) * r;
        let born = if (k as i32) < s.count { 0.0 } else { (k as i32 - s.count) as f32 / 4.0 * frame };
        let age = time - born;
        let life = lerp(s.life, hash(salt, 1));
        if age < 0.0 || age > life {
            continue;
        }
        let t = age / life;
        let (az, el, speed) = (lerp(s.azimuth, hash(salt, 2)), lerp(s.elevation, hash(salt, 3)), lerp(s.speed, hash(salt, 4)) * s.scale);
        let v = [el.cos() * az.sin() * speed, el.cos() * az.cos() * speed, el.sin() * speed];
        let mut position = [origin[0] + v[0] * age, origin[1] + v[1] * age, origin[2] + v[2] * age + 0.5 * s.gravity * age * age];
        if s.push != 0 {
            // (the push of word 38: the wind times its curve of the spark's height above its birth, times its strength, added to its
            // place every frame; summed here over the spark's age in steps)
            let strength = (0.1 + 0.9 * hash(salt, 12)) * s.push_strength;
            let (now, _) = wind();
            let steps = 12;
            let mut weight = 0.0;
            for i in 0..steps {
                let tau = (i as f32 + 0.5) / steps as f32 * age;
                let height = v[2] * tau + 0.5 * s.gravity * tau * tau;
                weight += push_curve(s.push, push_fraction(height, s.push_heights)) * age / steps as f32;
            }
            for i in 0..3 {
                position[i] += now[i] * strength * weight;
            }
        }
        let colour = [1, 2, 3, 0].map(|c| lerp((s.colour_a[c], s.colour_b[c]), t));
        let size = lerp(s.width, t).max(lerp(s.height, t));
        out.push(sprite(s.material, t, position, size.max(0.0), [colour[0], colour[1], colour[2], colour[3]]));
    }
    out
}

/// `_GfxControlNano0_t`'s sprites `time` seconds in, its point at `path(τ)` (world, Z up) at each earlier time `τ` (still, or
/// dragged by a tracer), as FUN_100e6f76 makes them and `GfxVisualSprite2Type0::ProcessSprites` moves them: word 31 at once at
/// the start, then one each time `rate × τ` passes a whole number (while the duration, less the longest life, has not run out),
/// each laid at the point then; each flies at a heading and an angle over the level drawn from their ranges, at the speed drawn
/// from its range times word 32 (in the client's frame: the original turns the direction by the locator, here the world's),
/// lives a life drawn from its range, its width, height, colour (alpha, red, green, blue) and frame running from start to end
/// over it, pushed by the wind with its push kind. `stop` ends the making of new sprites early (a tracer's arrival), and `gone`
/// removes them all (the original deletes the emitter with its tracer). The `rand()` gate (word 24) is not played (zero in the
/// templates traced so far); the original's random numbers are hashes of the sprite's number.
pub fn nano_particles(n: &Nano, path: &dyn Fn(f32) -> [f32; 3], time: f32, stop: Option<f32>, colours: Option<([f32; 4], [f32; 4])>) -> Vec<Particle> {
    let mut out = Vec::new();
    if time < 0.0 {
        return out;
    }
    let lerp = |(a, b): (f32, f32), r: f32| a + (b - a) * r;
    let longest = n.life.0.max(n.life.1).max(0.01);
    let mut until = if n.duration >= 0.0 { n.duration - longest } else { f32::INFINITY };
    if let Some(s) = stop {
        until = until.min(s);
    }
    let (start, end) = colours.unwrap_or((n.start, n.end));
    let burst = n.burst.max(0) as u32;
    let rate = n.rate.max(0.0);
    // (the sprites alive now were born no more than the longest life ago)
    let first = if rate > 0.0 { ((time - longest).max(0.0) * rate).floor() as u32 } else { 0 };
    let last = if rate > 0.0 { (time.min(until).max(0.0) * rate).floor() as u32 } else { 0 };
    let born_at = |k: u32| if k < burst { 0.0 } else { (k - burst + 1) as f32 / rate.max(1e-6) };
    let made = (0..burst).chain((burst + first..burst + last.min(first + 600)).filter(|_| rate > 0.0));
    for k in made {
        let born = born_at(k);
        if born > until && k >= burst {
            continue;
        }
        let age = time - born;
        let salt = k.wrapping_mul(7703).wrapping_add(1007);
        let life = lerp(n.life, hash(salt, 1)).max(0.01);
        if age < 0.0 || age >= life {
            continue;
        }
        let t = age / life;
        let (az, el) = (lerp(n.heading, hash(salt, 2)), lerp(n.rise, hash(salt, 3)));
        let speed = lerp(n.speed, hash(salt, 4)) * n.scale;
        // (the original's local x, y up, z: cos a cos e, sin e, sin a cos e; the client's y is its z)
        let v = [az.cos() * el.cos() * speed, az.sin() * el.cos() * speed, el.sin() * speed];
        let origin = path(born);
        let mut position = [0, 1, 2].map(|i| origin[i] + v[i] * age);
        if n.push != 0 {
            let strength = (0.1 + 0.9 * hash(salt, 12)) * n.push_strength;
            let (now, _) = wind();
            let steps = 12;
            let mut weight = 0.0;
            for i in 0..steps {
                let tau = (i as f32 + 0.5) / steps as f32 * age;
                weight += push_curve(n.push, push_fraction(v[2] * tau, n.push_heights)) * age / steps as f32;
            }
            for i in 0..3 {
                position[i] += now[i] * strength * weight;
            }
        }
        let colour = [1, 2, 3, 0].map(|c| start[c] + (end[c] - start[c]) * t);
        let size = lerp(n.width, t).max(lerp(n.height, t));
        out.push(sprite(n.material, t, position, size.max(0.0), colour));
    }
    out
}

/// `_GfxControlTracer3_t`'s nano `age` seconds after the cast, dragged from `from` to `to` (world, Z up) as FUN_100ff754 moves
/// it (`speed` a second, at most five lengths of the line a second): its sprites laid along the way, coloured from the tracer's
/// colour to that colour clear; none once the point has arrived (the tracer ends and deletes its nano).
pub fn tracer3_particles(t: &Tracer3, from: [f32; 3], to: [f32; 3], age: f32) -> Vec<Particle> {
    let d = [0, 1, 2].map(|k| to[k] - from[k]);
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if length < 0.01 {
        return Vec::new();
    }
    let speed = t.speed.min(length * 5.0).max(1e-3);
    let arrival = length / speed;
    if age >= arrival {
        return Vec::new();
    }
    let path = |tau: f32| {
        let s = (speed * tau).min(length) / length;
        [0, 1, 2].map(|k| from[k] + d[k] * s)
    };
    let mut end = t.colour;
    end[0] = 0.0;
    nano_particles(&t.child, &path, age, Some(arrival), Some((t.colour, end)))
}

/// `_GfxControlStars_t`'s stars at `time` seconds into the effect, about `centre` (world, Z up: the attach point's place), as the
/// run function FUN_100f8491 moves them in modes 6 and 19 (see `mao_formats::gfx::Stars`). The original's `rand()` is stood in
/// for by a hash of the star's number and its generation, so a star keeps its colour and path from frame to frame.
pub fn stars_particles(s: &Stars, centre: [f32; 3], time: f32, stopped: bool) -> Vec<Particle> {
    const STARS: u32 = 128;
    let mut out = Vec::new();
    // The ring modes: every star alive on a ring that swells word 31 times over the duration.
    if s.mode == 7 || s.mode == 8 {
        let duration = if s.duration > 0.0 { s.duration } else { 4.0 };
        let frac = (s.swirl * time / duration).fract().max(0.0);
        let reach = frac.sqrt() * 2.0 * s.word30 as f32;
        let size = s.size * frac.sqrt() + s.radius;
        for k in 0..STARS {
            let a = k as f32 * std::f32::consts::TAU / STARS as f32;
            let salt = k.wrapping_mul(7919);
            let colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
            out.push(sprite(s.material, 0.0, [centre[0] + a.cos() * reach, centre[1] + a.sin() * reach, centre[2]], size.max(0.0), [colour[0], colour[1], colour[2], colour[3]]));
        }
        return out;
    }
    if s.mode == 22 {
        return stars_on_edges(s, centre, time, stopped);
    }
    if s.mode == 13 {
        return stars_ray(s, centre, time);
    }
    if s.mode == 1 {
        return stars_collapse(s, centre, time, stopped);
    }
    if s.mode == 9 {
        return stars_falling(s, centre, time, stopped);
    }
    if s.mode == 15 {
        // (no body known: a stand-in ring of eight points round the attach point, their normals outward)
        let turns = (0..8).map(|k| k as f32 * std::f32::consts::FRAC_PI_4);
        let points: Vec<[f32; 3]> = turns.clone().map(|a| [centre[0] + 0.25 * a.cos(), centre[1] + 0.25 * a.sin(), centre[2]]).collect();
        let normals: Vec<[f32; 3]> = turns.map(|a| [a.cos(), a.sin(), 0.0]).collect();
        return stars_off_body(s, &Body { points: &points, normals: &normals }, time);
    }
    // Mode 2 (`case 2`): all 128 stars from the start, each at a random point of the unit sphere, for 1.5 s; the sphere grows
    // to `√frac × 0.7 + 0.6`, the stars shrink by `(1 − frac) × word 28 × 20 / table[frame]`, their sheet frame
    // `(1 − frac) × 15` clamped to 1..15 (the odd stars one behind) and their colours random between the template's second
    // colour and a palette of eight (0x102c5ee8: pink, yellow, magenta, cyan, blue, green, red, mint): eight colours drawn
    // anew every frame (FUN_10108663, each channel at random in its range), star k taking the (k mod 8)th, so the stars
    // flicker. (The frames at 30 a second; the original's `rand()` stood in for by a hash of the frame.)
    if s.mode == 2 {
        const DURATION: f32 = 1.5;
        const DIVISORS: [f32; 16] = [10.0, 6.0, 7.0, 7.0, 9.0, 11.0, 16.0, 19.0, 22.0, 23.0, 24.0, 25.0, 26.0, 27.0, 28.0, 29.0];
        const PALETTE: [[f32; 3]; 8] = [[1.0, 0.7, 0.7], [1.0, 1.0, 0.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0], [1.0, 0.0, 0.0], [0.7, 1.0, 0.7]];
        if time < 0.0 || time >= DURATION {
            return out;
        }
        let frac = time / DURATION;
        let reach = frac.sqrt() * 0.7 + 0.6;
        let frame = (((1.0 - frac) * 15.0) as i32).clamp(1, 15);
        let size = (1.0 - frac) * s.size * 20.0 / DIVISORS[frame as usize];
        let drawn = (time * 30.0) as u32;
        let colours: [[f32; 4]; 8] = std::array::from_fn(|i| {
            let roll = |c: u32| hash(drawn.wrapping_mul(8).wrapping_add(i as u32), 0x5ee8 + c);
            let own = PALETTE[i];
            let [r, g, b] = [1, 2, 3].map(|c| own[c - 1] + (s.colour_b[c] - own[c - 1]) * roll(c as u32));
            [r, g, b, s.colour_a[0] + (s.colour_b[0] - s.colour_a[0]) * roll(0)]
        });
        for k in 0..STARS {
            let salt = k.wrapping_mul(7919);
            let (a, b, r) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6) * 2.0 - 1.0, hash(salt, 7).cbrt());
            let flat = (1.0 - b * b).sqrt();
            let p = [flat * a.cos() * r, flat * a.sin() * r, b * r];
            let [cr, cg, cb, alpha] = colours[k as usize & 7];
            let colour = [cr, cg, cb];
            let star_frame = (frame - (k as i32 & 1)).max(0) as f32 / 15.0;
            out.push(sprite(s.material, star_frame, [centre[0] + p[0] * reach, centre[1] + p[1] * reach, centre[2] + p[2] * reach], size.max(0.0), [colour[0], colour[1], colour[2], alpha]));
        }
        return out;
    }
    let spawn_per_frame: f32 = match s.mode {
        16 | 17 | 19 | 20 => 15.0,
        18 => 10.0,
        10 => 5.0,
        _ => 2.0,
    };
    let s = &Stars { life: if s.mode == 10 { s.size.max(0.1) } else { s.life }, ..s.clone() };
    // (the original bears that many a frame into its 128 slots while a slot is free: at 30 frames a second that is a birth every
    // `1 / (rate × 30)` seconds, so each slot is reborn every `128 / (rate × 30)` seconds, or as soon as it dies when that is
    // shorter than a life; `rate × 30 × life` are alive at most)
    let period = s.life.max(STARS as f32 / (spawn_per_frame * 30.0));
    for k in 0..STARS {
        // the star's births: every `period` seconds from its own stagger, each living `life` (mode 19: a random share)
        let stagger = k as f32 / STARS as f32 * period;
        if time < stagger {
            continue;
        }
        let generation = ((time - stagger) / period).floor();
        let born = stagger + generation * period;
        let age = time - born;
        let salt = k.wrapping_mul(7919).wrapping_add(generation as u32 * 104729);
        let life = if s.mode == 19 { s.life * (0.5 + 0.5 * hash(salt, 11)) } else { s.life };
        // (once stopped no star is born again: the first generation plays out)
        if age > life || (stopped && generation > 0.0) {
            continue;
        }
        let t = (age / life).clamp(0.0, 1.0);
        let mut colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
        if s.mode == 10 {
            // a random alpha, and (word 30) one channel of the colour per star
            colour[3] = hash(salt, 13);
            if s.word30 != 0 {
                let keep = k % 3;
                for (c, v) in colour.iter_mut().enumerate().take(3) {
                    if c != keep as usize {
                        *v = 0.0;
                    }
                }
            }
        }
        let (size, position) = match s.mode {
            6 | 11 => {
                let angle = hash(salt, 5) * std::f32::consts::TAU;
                let (sx, sy) = (angle.cos() * s.radius, angle.sin() * s.radius);
                // the velocity: across the radius, half a unit up, swirled on by word 31 over the star's life
                let swirl = s.swirl / 100.0;
                let (vx, vy) = (-sy, sx);
                let x = centre[0] + sx + vx * age + vx * swirl * age * age;
                let y = centre[1] + sy + vy * age + vy * swirl * age * age;
                let z = centre[2] + 0.5 * age;
                ((t + 0.2) * (1.0 - t * t) * s.size, [x, y, z])
            }
            5 => {
                // born on the circle 1.2 below the point, flying outward at the radius a second and pulled back toward the axis by
                // word 31 hundredths of its place a frame (`case 5`: an oscillation along the radius), the size of mode 6
                let angle = hash(salt, 5) * std::f32::consts::TAU;
                let mut p = [angle.cos() * s.radius, angle.sin() * s.radius];
                let mut v = p;
                let pull = s.swirl / 100.0;
                let frames = (age * 30.0).floor().min(600.0) as u32;
                for _ in 0..frames {
                    v[0] -= p[0] * pull;
                    v[1] -= p[1] * pull;
                    p[0] += v[0] / 30.0;
                    p[1] += v[1] / 30.0;
                }
                ((t + 0.2) * (1.0 - t * t) * s.size, [centre[0] + p[0], centre[1] + p[1], centre[2] - 1.2])
            }
            3 => {
                // `case 3`: born at a random point of the unit sphere about the point, its level parts times the radius (word
                // 29, +0x16d8) but not its height, moving level across the radius (the server's (z, 0, -x) times it); then each
                // frame its velocity pulled toward the point by a tenth of the way (0x10161850) and its place moved on by a
                // tenth of the velocity: it circles the point, bobbing about the point's height. Drawn from the frame after
                // its birth.
                let (a, b, r) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6) * 2.0 - 1.0, hash(salt, 7).cbrt());
                let flat = (1.0 - b * b).sqrt();
                let (ux, uy, uz) = (flat * a.cos() * r, flat * a.sin() * r, b * r);
                let mut p = [ux * s.radius, uy * s.radius, uz];
                let mut v = [uy * s.radius, -ux * s.radius, 0.0];
                let frames = (age * 30.0).floor().min(600.0) as u32;
                if frames == 0 {
                    continue;
                }
                for _ in 0..frames {
                    for c in 0..3 {
                        v[c] -= p[c] * 0.1;
                        p[c] += v[c] * 0.1;
                    }
                }
                ((t + 0.2) * (1.0 - t * t) * s.size, [centre[0] + p[0], centre[1] + p[1], centre[2] + p[2]])
            }
            4 => {
                // thrown from the point in a random direction at the radius a second, slowed 5% a frame, falling a tenth a frame
                let (a, b) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6) * 2.0 - 1.0);
                let flat = (1.0 - b * b).sqrt();
                let v = [flat * a.cos() * s.radius, flat * a.sin() * s.radius, b * s.radius];
                // (the frames at 30 a second: the slowed velocity's integral and the fall's)
                let frames = age * 30.0;
                let travelled = (1.0 - 0.95f32.powf(frames)) / (1.0 - 0.95) / 30.0;
                let fall = 0.1 * frames * (frames + 1.0) * 0.5 / 30.0;
                let position = [centre[0] + v[0] * travelled, centre[1] + v[1] * travelled, centre[2] + v[2] * travelled - fall];
                ((2.0 - t) * s.size, position)
            }
            17 => {
                // `case 0x11`: on the hit location's segment from its point to its second point (`d`, which is the 0.001 the
                // original adds to a zero one along x, the two points being the same), at a random fraction `f` along it and
                // `2f(1 - f)` out from it on the circle about it (FindPerpendicular's `u` and `w = u x d`: in the original's
                // Y-up frame (0, -0.707, -0.707) and (0, -0.707, 0.707)) at the angle `2f|d| + frac * 4 + word 29`, `frac` the
                // birth time over the duration (-1: the angle runs back at 4 rad/s): a spoke 0.5 long turning about x, which the
                // three templates' phases (0, 2.0, 4.1) make a pinwheel of; standing, sized `word 28 * (1 - (1 - 2a)^2)`.
                let f = hash(salt, 5);
                let frac = if s.duration > 0.0 { born / s.duration } else { -born };
                let angle = 2.0 * f * 0.001 + frac * 4.0 + s.radius;
                let reach = 2.0 * f * (1.0 - f);
                let (c, sn) = (angle.cos(), angle.sin());
                let h = std::f32::consts::FRAC_1_SQRT_2;
                // (Z up: the original's (x, y, z) is the client's (x, z, y))
                let (u, w) = ([0.0, -h, -h], [0.0, h, -h]);
                let ring = [0, 1, 2].map(|i| (w[i] * c + u[i] * sn) * reach);
                let w2 = 2.0 * t - 1.0;
                ((1.0 - w2 * w2) * s.size, [centre[0] + 0.001 * f + ring[0], centre[1] + ring[1], centre[2] + ring[2]])
            }
            20 => {
                // `case 0x14`: fifteen a frame born in the sphere about the hit location's point, standing, at the constant size;
                // (the second point the original slides toward over the duration is the same point, so there is no slide)
                let (a, b, r) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6) * 2.0 - 1.0, hash(salt, 7).cbrt() * s.radius);
                let flat = (1.0 - b * b).sqrt();
                (s.size, [centre[0] + flat * a.cos() * r, centre[1] + flat * a.sin() * r, centre[2] + b * r])
            }
            10 => {
                // standing on the sphere, swelling and shrinking
                let (a, b) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6) * 2.0 - 1.0);
                let flat = (1.0 - b * b).sqrt();
                let position = [centre[0] + flat * a.cos() * s.radius, centre[1] + flat * a.sin() * s.radius, centre[2] + b * s.radius];
                let w = 2.0 * t - 1.0;
                ((1.0 - w * w) * 2.0 * s.swirl + s.word11, position)
            }
            _ => {
                let (a, b, r) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6) * 2.0 - 1.0, hash(salt, 7).cbrt() * s.radius);
                let flat = (1.0 - b * b).sqrt();
                let position = [centre[0] + flat * a.cos() * r, centre[1] + flat * a.sin() * r, centre[2] + b * r];
                let w = 1.0 - 2.0 * t;
                ((1.0 - w * w) * s.size, position)
            }
        };
        // (mode 3 draws each star's colour anew every frame, FUN_10108663; a hash of the frame stands in for `rand()`)
        if s.mode == 3 {
            let drawn = (time * 30.0) as u32;
            colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt ^ drawn.wrapping_mul(0x9e37), c as u32));
        }
        let frame = match s.mode {
            4 => hash(salt, 9),
            10 => 0.0,
            // (mode 3: `15 - trunc((death - now) × 16 / life)`, 0 to 15)
            3 => (15 - ((1.0 - t) * 16.0) as i32).clamp(0, 15) as f32 / 15.0,
            // (the frame `15 - floor(a * 15.99)` of modes 16, 17 and 18, a the age over the life)
            16..=18 => (15 - ((t * 15.99) as i32).min(15)) as f32 / 15.0,
            _ => 1.0 - hash(salt, 9) * 0.25,
        };
        out.push(sprite(s.material, frame, position, size.max(0.0), [colour[0], colour[1], colour[2], colour[3]]));
    }
    out
}

/// Stars mode 9 (`case 9`): only every other slot, 64 stars, two a frame born on a random point of a level disc of the radius
/// (word 29) about the point, living word 30 ms. With `h = 0.5 - age * word 28` (0x10156f00) a star stands `h + 1.5`
/// (0x10161968) above its birth place, so it falls from 2 m at word 28 metres a second, and its size is word 11 plus, while `h`
/// is above 0, `h * word 31 / 100` (0x10156ec0): a large glow at the top shrinking to a small drop as it falls.
fn stars_falling(s: &Stars, centre: [f32; 3], time: f32, stopped: bool) -> Vec<Particle> {
    const STARS: u32 = 64;
    let mut out = Vec::new();
    let life = s.life.max(0.05);
    let period = life.max(STARS as f32 / (2.0f32 * 30.0)); // (each slot reborn every 128 / (rate × 30) s, or at its death)
    for k in 0..STARS {
        let stagger = k as f32 / STARS as f32 * period;
        if time < stagger {
            continue;
        }
        let generation = ((time - stagger) / period).floor();
        let age = time - stagger - generation * period;
        if age > life || (stopped && generation > 0.0) {
            continue;
        }
        let salt = k.wrapping_mul(7919).wrapping_add(generation as u32 * 104729);
        let (a, r) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6).sqrt() * s.radius);
        let h = 0.5 - age * s.size;
        let size = s.word11 + if h > 0.0 { h * s.swirl * 0.01 } else { 0.0 };
        let colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
        out.push(sprite(s.material, 0.0, [centre[0] + a.cos() * r, centre[1] + a.sin() * r, centre[2] + h + 1.5], size.max(0.0), colour));
    }
    out
}

/// Stars mode 1 (`case 1`): two a frame born at rest on a random point of the unit sphere about the point, each living 1.2 s
/// (0x1016de58) and pulled back by a damped spring: every frame the acceleration is `(point - p) - 2 v` (0x10159794), the
/// velocity gains a tenth of it and the star moves a tenth of its velocity (0x10161850). With `frac` its age over its life, its
/// frame is `15 - floor(frac * 15.99)` and its size `frac * 0.01 * table[frame]` (the table at 0x102c5f68: the templates' size
/// word is 0), its colour random between the two.
fn stars_collapse(s: &Stars, centre: [f32; 3], time: f32, stopped: bool) -> Vec<Particle> {
    const STARS: u32 = 128;
    const LIFE: f32 = 1.2;
    const TABLE: [f32; 16] = [8.0, 8.0, 8.0, 8.0, 8.0, 12.0, 16.0, 19.0, 22.0, 23.0, 24.0, 25.0, 26.0, 27.0, 28.0, 29.0];
    let mut out = Vec::new();
    let period = LIFE.max(STARS as f32 / (2.0f32 * 30.0)); // (each slot reborn every 128 / (rate × 30) s, or at its death)
    for k in 0..STARS {
        let stagger = k as f32 / STARS as f32 * period;
        if time < stagger {
            continue;
        }
        let generation = ((time - stagger) / period).floor();
        let age = time - stagger - generation * period;
        if age > LIFE || (stopped && generation > 0.0) {
            continue;
        }
        let salt = k.wrapping_mul(7919).wrapping_add(generation as u32 * 104729);
        let (a, b) = (hash(salt, 5) * std::f32::consts::TAU, hash(salt, 6) * 2.0 - 1.0);
        let flat = (1.0 - b * b).sqrt();
        let start = [flat * a.cos(), flat * a.sin(), b];
        // (the spring along the star's own line to the point: its distance from 1 at rest)
        let (mut x, mut v) = (1.0f32, 0.0f32);
        for _ in 0..(age * 30.0).floor().min(60.0) as u32 {
            let accel = -x - 2.0 * v;
            v += 0.1 * accel;
            x += 0.1 * v;
        }
        let frac = (age / LIFE).clamp(0.0, 1.0);
        let frame = 15 - ((frac * 15.99) as usize).min(15);
        let size = frac * 0.01 * TABLE[frame];
        let colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
        out.push(sprite(s.material, frame as f32 / 15.0, [centre[0] + start[0] * x, centre[1] + start[1] * x, centre[2] + start[2] * x], size, colour));
    }
    out
}

/// A cast effect to play: the caster's feet (world, Z up) and heading, the cast template, and how long the cast lasts (the
/// casting state machine deletes the effect when the cast ends: here the length of the cast animation the caster plays).
#[derive(Clone, Debug, PartialEq)]
pub struct CastShow {
    pub feet: [f32; 3],
    pub heading: f32,
    pub cast: Cast,
    pub length: f32,
}

/// A flare's streaks `t` seconds into its run, emitted at `at` (world, Z up), stopped (no more particles) at `stop`, as
/// `_GfxControlFlare_t` makes them (FUN_100ddc6d: up to `rate × elapsed` particles, FUN_100dd2eb each one) and
/// `GfxVisualFlareType0` moves them: particle `k` born at `(k + 1) / rate` with a life from words 34–35 and a velocity from the
/// two angles and the speed; over its life its head moves `head` times that velocity and its tail `tail` times it (both spread
/// over the life), its width and colour run from start to end. The streak is drawn as sprites from head to tail. `colours`
/// replace the flare's own (a Spell1 sets them from its words 10–17). The burst (word 31) is made at the start, when the
/// flare emits at all (FUN_100dd071 takes it off the count, so FUN_100ddc6d's first run makes it), before the rate's.
pub fn flare_particles(f: &Flare, at: [f32; 3], t: f32, stop: f32, colours: Option<([f32; 4], [f32; 4])>) -> Vec<Particle> {
    let mut out = Vec::new();
    let longest = f.life.0.max(f.life.1).max(0.05);
    let emitting = if f.duration >= 0.0 { (f.duration - longest).min(stop) } else { stop };
    let burst = if 0.0 < emitting { f.burst.max(0) as u32 } else { 0 };
    if (f.rate <= 0.0 && burst == 0) || t < 0.0 {
        return out;
    }
    let (ca, cb) = colours.unwrap_or((f.colour_a, f.colour_b));
    let lerp = |(a, b): (f32, f32), r: f32| a + (b - a) * r;
    let (made, first) = if f.rate > 0.0 { ((f.rate * t.min(emitting)).floor().max(0.0) as u32, ((t - longest).max(0.0) * f.rate).floor() as u32) } else { (0, 0) };
    let burst_left = if t < longest { burst.min(400) } else { 0 };
    let all = (0..burst_left).map(|k| (k, 0.0)).chain((first..made.min(first + 400)).map(|k| (burst + k, (k + 1) as f32 / f.rate)));
    for (k, born) in all {
        let salt = k.wrapping_mul(1005);
        let life = lerp(f.life, hash(salt, 1)).max(0.02);
        let age = t - born;
        if age < 0.0 || age >= life {
            continue;
        }
        let u = age / life;
        let (az, el, speed) = (lerp(f.azimuth, hash(salt, 2)), lerp(f.elevation, hash(salt, 3)), lerp(f.speed, hash(salt, 4)));
        let v = [el.cos() * az.cos() * speed, el.cos() * az.sin() * speed, el.sin() * speed];
        let head = [0, 1, 2].map(|i| at[i] + v[i] * f.head * u);
        let tail = [0, 1, 2].map(|i| at[i] + v[i] * f.tail * u);
        let width = lerp(f.width, u).max(0.0);
        let c = [1, 2, 3, 0].map(|i| ca[i] + (cb[i] - ca[i]) * u);
        for s in 0..3 {
            let w = s as f32 / 2.0;
            let p = [0, 1, 2].map(|i| head[i] + (tail[i] - head[i]) * w);
            out.push(sprite(f.material, u, p, width, c));
        }
    }
    out
}

/// One burst of a [`Flare1`] (FUN_100de65e): its streaks as (length, azimuth, elevation). Four rounds a quarter turn apart
/// (0x10168570), each of three streaks: half, three quarters and the whole length at 0.2π, 0.3π and 0.4π up (0x10156f00,
/// 0x10168ec8, 0x1016cdbc–0x1016cdb4), or with flag 0x1000 three quarters, 0.7 and the whole at 0, 0.1π and 0.425π
/// (0x10168fd0, 0x1016cdc4, 0x1016cdc0); then one of twice the length straight up (0x1016cdb0). With flag 0x800 each of
/// the twelve has its elevation and then its azimuth moved by a random amount between −0.2 and 0.2 (`rand × 0.4 − 0.2`,
/// 0x10168450, 0x10159ba8); `random` gives those draws in turn, each in [0, 1).
pub fn flare1_streaks(f: &Flare1, random: &mut dyn FnMut() -> f32) -> Vec<(f32, f32, f32)> {
    let l = f.length;
    let set: [(f32, f32); 3] = if f.flags & 0x1000 == 0 { [(l * 0.5, 0.628_318_55), (l * 0.75, 0.942_477_9), (l, 1.256_637_1)] } else { [(l * 0.75, 0.0), (l * 0.7, 0.314_159_27), (l, 1.335_177)] };
    let mut out = Vec::with_capacity(13);
    let mut az = 0.0f32;
    for _ in 0..4 {
        for &(length, el) in &set {
            if f.flags & 0x800 == 0 {
                out.push((length, az, el));
            } else {
                let el = random() * 0.4 - 0.2 + el;
                let a = random() * 0.4 - 0.2 + az;
                out.push((length, a, el));
            }
        }
        az += std::f32::consts::FRAC_PI_2;
    }
    out.push((l + l, az, std::f32::consts::FRAC_PI_2));
    out
}

/// When a [`Flare1`] has ended, in seconds from its start: its bursts come once no streak of it is alive, the delay later
/// (FUN_100def53), so burst `b` at `delay + b × (life + delay)`, and the control ends a life after its last burst
/// (FUN_100de65e), or at its duration (word 8, the control's end, FUN_100ddf10) if that is sooner.
pub fn flare1_end(f: &Flare1) -> f32 {
    let last = f.delay + (f.bursts.max(1) - 1) as f32 * (f.life + f.delay) + f.life;
    if f.duration >= 0.0 { last.min(f.duration) } else { last }
}

/// A [`Flare1`]'s streaks `t` seconds into its run, made at `at` (world, Z up), as `_GfxControlFlare1_t` makes them
/// (FUN_100def53, FUN_100de65e) and `GfxVisualFlareType0` moves them: each streak (FUN_100de366) along `(cos el cos az,
/// cos el sin az, sin el) × length` (up as in [`flare_particles`]), its two ends starting a quarter of their travel out
/// (0x101584f8, when its life is more than two frames, as it is here) and covering the rest over the life, the first end
/// travelling word 32 of that line and the second word 33 (flag 0x100 swaps them); its width from word 12 to 13 times word 35,
/// its colour from the first colour to the second, its frames through the material over the life. The streak is drawn as
/// sprites from one end to the other. `salt` makes the jitter of one effect its own.
pub fn flare1_particles(f: &Flare1, at: [f32; 3], t: f32, salt: u32) -> Vec<Particle> {
    let mut out = Vec::new();
    if t < 0.0 || t >= flare1_end(f) || f.life <= 0.0 {
        return out;
    }
    let lerp = |(a, b): (f32, f32), r: f32| a + (b - a) * r;
    let (first, second) = if f.flags & 0x100 == 0 { (f.head, f.tail) } else { (f.tail, f.head) };
    for burst in 0..f.bursts.max(1) as u32 {
        let born = f.delay + burst as f32 * (f.life + f.delay);
        let age = t - born;
        if age < 0.0 || age >= f.life {
            continue;
        }
        let u = age / f.life;
        let mut draw = 0u32;
        let mut random = || {
            draw += 1;
            hash(salt ^ burst.wrapping_mul(0x9e37), 0x1006 + draw)
        };
        let travel = 0.25 + 0.75 * u;
        let width = lerp(f.width, u).max(0.0) * f.length;
        let c = [1, 2, 3, 0].map(|i| f.colour_a[i] + (f.colour_b[i] - f.colour_a[i]) * u);
        for (length, az, el) in flare1_streaks(f, &mut random) {
            let d = [el.cos() * az.cos() * length, el.cos() * az.sin() * length, el.sin() * length];
            let one = [0, 1, 2].map(|i| at[i] + d[i] * first * travel);
            let two = [0, 1, 2].map(|i| at[i] + d[i] * second * travel);
            for s in 0..3 {
                let w = s as f32 / 2.0;
                out.push(sprite(f.material, u, [0, 1, 2].map(|i| one[i] + (two[i] - one[i]) * w), width, c));
            }
        }
    }
    out
}

/// `_GfxControlSpell1_t`'s cast effect `t` seconds after it began (see `mao_formats::gfx::Cast`): phase 1, the two hand flares
/// (words 27 and 28) emitting from word 18 until word 19 and deleted (with their particles) after word 20; phase 2, between
/// words 21 and 22, the line of quads between the hands (FUN_100f3d22 / FUN_100f3205: from each hand to the middle, the
/// quads `0.75 − c` to 0.25 wide, then from the middle back, 0.25 to `0.25 + 0.75 f`, `ftol(|span| × length × 50)` of them
/// between 2 and 50, each jittered by up to 0.01 of the line, in the first colour). All of it ends when the cast does
/// (`length`: the casting state machine deletes the effect). Phases 3 and 4 (the projectile and the impact) are not played:
/// no program names a template that has them.
#[cfg(test)]
pub fn cast_particles(c: &CastShow, t: f32) -> Vec<Particle> {
    cast_particles_on(c, t, &|_| None)
}

/// [`cast_particles`] with the places of the caster's attach points when its posed body is known (see [`body_place`]): the
/// Spell1's two hand locators are its left and right hand attractors (2001, 2000: FUN_100f331d's `FUN_10106be2` on the caster),
/// and each frame its run (FUN_100f3f59) takes their places and moves the hand parts there (FUN_100f2bab); the standing figures
/// of [`anchor`] only when the body is not known.
pub fn cast_particles_on(c: &CastShow, t: f32, place: &dyn Fn(i32) -> Option<[f32; 3]>) -> Vec<Particle> {
    let mut out = Vec::new();
    let s = &c.cast;
    if t < 0.0 || t >= c.length {
        return out;
    }
    let hand = |attach: i32| place(attach).unwrap_or_else(|| attach_point(attach, 0.0, c.feet, c.heading));
    let hands = [hand(2001), hand(2000)];
    let [start, stop, end] = [s.times[0], s.times[1], s.times[2]];
    if t >= start && t <= end {
        for (flare, hand) in s.flares.iter().zip(hands) {
            if let Some(f) = flare {
                out.extend(flare_particles(f, hand, t - start, stop - start, Some((s.colour_a, s.colour_b))));
            }
        }
    }
    let (from, to) = (s.times[3], s.times[4]);
    if t >= from && t <= to && to > from {
        let length = to - from;
        let half = length * 0.5;
        let into = t - from;
        let frame = (t * 30.0) as u32;
        let colour = [s.colour_a[1], s.colour_a[2], s.colour_a[3], s.colour_a[0]];
        let mut line = |a: f32, size_a: f32, b: f32, size_b: f32| {
            let d = [0, 1, 2].map(|i| hands[1][i] - hands[0][i]);
            let len = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
            let count = (((b - a) * len).abs() * 50.0) as i32;
            let count = if count < 0 { 2 } else { count.min(50) }.max(1);
            let steps = (count - 1).max(1) as f32;
            for k in 0..count {
                let u = k as f32 / steps;
                let frac = a + (b - a) * u + hash(k as u32 ^ frame.wrapping_mul(977), 0x1010) * 0.02 - 0.01;
                let p = [0, 1, 2].map(|i| hands[0][i] + d[i] * frac);
                out.push(sprite(s.material, 0.0, p, (size_a + (size_b - size_a) * u).max(0.0), colour));
            }
        };
        if into < half {
            let c = 0.5 * into / half;
            line(0.0, 0.75 - c, c, 0.25);
            line(1.0, 0.75 - c, 1.0 - c, 0.25);
        } else {
            let f = (into - half) / half;
            let size = f * 0.75 + 0.25;
            line(0.5 * f, 0.25, 0.5, size);
            line(1.0 - 0.5 * f, 0.25, 0.5, size);
        }
    }
    out
}

/// The colours of mode 0's suns (0x102c60a0, ARGB), their alpha held to 0xc0.
const SUN_COLOURS: [u32; 8] = [0xffffc0c0, 0xffffff00, 0xffff00ff, 0xff00ffff, 0xff0000ff, 0xff00ff00, 0xffff0000, 0xffc0ffc0];

/// `_GfxControlSuns_t`'s suns `time` seconds in, about `at` (world, Z up), as FUN_100fc425 places them (see
/// `mao_formats::gfx::Visual::Suns`). Mode 0 sets eight of the visual's sprites (0x28 bytes each, up to 0x140), sun k
/// turned `(k − 4) × time × 0.5` (0x10161ad0, 0x10156f00) in its plane.
pub fn suns_particles(s: &Suns, at: [f32; 3], time: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    if time < 0.0 || (s.duration > 0.0 && time >= s.duration) {
        return out;
    }
    match s.mode {
        0 => {
            let f = if s.duration > 0.0 { time / s.duration } else { 0.5 };
            let e = 2.0 * f - 1.0;
            let envelope = 1.0 - e.powi(4);
            for k in 0..8u32 {
                let c = SUN_COLOURS[(k & 7) as usize] & 0xc0ff_ffff;
                let channel = |shift: u32| ((c >> shift) & 0xff) as f32 / 255.0;
                let size = (k as f32 * s.step + s.size) * envelope;
                let mut p = sprite(s.material, 0.0, [at[0], at[1], at[2] + 2.0], size.max(0.0), [channel(16), channel(8), channel(0), channel(24)]);
                p.spin = (k as f32 - 4.0) * (time * 0.5);
                out.push(p);
            }
        }
        4 => {
            // (three a frame into the 32 slots: each slot reborn every 32 / (3 × 30) s, or at its death)
            let life = s.life.max(0.02);
            let period = life.max(32.0 / (3.0 * 30.0));
            for k in 0..32u32 {
                let stagger = k as f32 / 32.0 * period;
                if time < stagger {
                    continue;
                }
                let generation = ((time - stagger) / period).floor();
                let age = time - stagger - generation * period;
                if age >= life {
                    continue;
                }
                let salt = k.wrapping_mul(2005).wrapping_add(generation as u32 * 7919);
                let u = age / life;
                let frame = (15 - ((u * s.step) as i32).min(15)).max(0) as f32 / 15.0;
                let colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
                out.push(sprite(s.material, frame, at, s.size.max(0.0), colour));
            }
        }
        _ => {}
    }
    out
}

/// `_GfxControlElectra_t`'s quads (mode 1) `time` seconds in about `at` (world, Z up), as FUN_100d9de5 bears and places them (see
/// `mao_formats::gfx::Visual::Electra`): laid in the world, each a random turn of its two half-axes, not faded by its facing.
#[allow(clippy::too_many_arguments)]
fn electra_particles(material: i32, colour_a: [f32; 4], colour_b: [f32; 4], duration: f32, size: f32, out_to: f32, life: f32, at: [f32; 3], time: f32) -> Vec<Particle> {
    const SLOTS: u32 = 64;
    let mut out = Vec::new();
    if time < 0.0 || (duration > 0.0 && time >= duration) {
        return out;
    }
    let life = life.max(0.02);
    // (born at 28 / life a second, at most two a frame of the 64 slots: each reborn every `64 / rate` s, or at its death)
    let rate = (28.0 / life).min(2.0 * 30.0);
    let period = life.max(SLOTS as f32 / rate);
    let sheet = mao_formats::gfx::material(material).map(|_| material as u16).unwrap_or(NO_SPRITE);
    for k in 0..SLOTS {
        let stagger = k as f32 / SLOTS as f32 * period;
        if time < stagger {
            continue;
        }
        let generation = ((time - stagger) / period).floor();
        let age = time - stagger - generation * period;
        if age >= life || (duration > 0.0 && time - age > duration) {
            continue;
        }
        let salt = k.wrapping_mul(2006).wrapping_add(generation as u32 * 7919);
        let (a, b) = (hash(salt, 1) * std::f32::consts::TAU, hash(salt, 2) * 2.0 - 1.0);
        let flat = (1.0 - b * b).sqrt();
        // (the sphere stretched 1.5 up: the original's y is the client's z)
        let p = [at[0] + flat * a.cos() * out_to, at[1] + flat * a.sin() * out_to, at[2] + b * 1.5 * out_to];
        // (a random turn of the quad: two perpendicular half-axes)
        let (c, d) = (hash(salt, 3) * std::f32::consts::TAU, hash(salt, 4) * 2.0 - 1.0);
        let flat2 = (1.0 - d * d).sqrt();
        let n = [flat2 * c.cos(), flat2 * c.sin(), d];
        let helper = if n[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let cross = |u: [f32; 3], v: [f32; 3]| [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
        let unit = |v: [f32; 3]| {
            let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt().max(1e-6);
            v.map(|x| x / l)
        };
        let mut right = unit(cross(n, helper));
        let up = unit(cross(n, right));
        if hash(salt, 5) < 0.5 {
            right = right.map(|x| -x);
        }
        let u = age / life;
        let colour = [1, 2, 3, 0].map(|ch| colour_a[ch] + (colour_b[ch] - colour_a[ch]) * hash(salt, 10 + ch as u32));
        let rect = match mao_formats::gfx::material(material) {
            Some(_) => sprite(material, u, p, 1.0, colour).rect,
            None => [0.0; 4],
        };
        out.push(Particle::quad(p, right.map(|x| x * size), up.map(|x| x * size), colour, sheet, rect, false));
    }
    out
}

/// `_GfxControlSpiral_t`'s two strips `time` seconds in about `at` (world, Z up: the strips' foot), as FUN_100f4cb5 runs them and
/// `GfxVisualSpiral` (FUN_10021924) draws them (see `mao_formats::gfx::Visual::Coil`), each as sprites along its visible part, a
/// segment's length faded in from its black ends.
fn coil_particles(colour: [f32; 4], material: i32, duration: f32, at: [f32; 3], time: f32) -> Vec<Particle> {
    const SEGMENTS: f32 = 12.0;
    const SPAN: f32 = 6.28;
    let mut out = Vec::new();
    if time < 0.0 || duration <= 0.0 || time >= duration {
        return out;
    }
    let c = 2.0 * time / duration;
    let (start, end) = if c < 1.0 { (0.0, c) } else { (c - 1.0, 1.0) };
    if end <= start {
        return out;
    }
    let turn = time * 3.7;
    let rgb = [colour[1], colour[2], colour[3]];
    let pieces = ((end - start) * 48.0).ceil().max(1.0) as u32;
    for strip in 0..2 {
        let first = strip as f32 * SPAN / 2.0;
        for k in 0..=pieces {
            let p = start + (end - start) * k as f32 / pieces as f32;
            let angle = first + p * SPAN;
            let around = angle + turn;
            // (the band's middle: 0.3 a radian up, less half its 0.3)
            let height = 0.3 * angle - 0.15 - 0.3 * first;
            let edge = ((p - start).min(end - p) * SEGMENTS).clamp(0.0, 1.0);
            out.push(sprite(material, 0.0, [at[0] + 0.6 * around.cos(), at[1] + 0.6 * around.sin(), at[2] + height.max(0.0)], 0.3, [rgb[0], rgb[1], rgb[2], colour[0] * edge]));
        }
    }
    out
}

/// The waves of `GfxVisualPlasma` (its constructor, `gfxplasma.rs`): amplitudes, wavelengths (frequencies 6.28 over them) and
/// speeds.
const PLASMA_WAVES: [(f32, f32, f32); 4] = [(0.15, 0.2, -0.8), (0.3, 0.3, 1.0), (0.2, 0.4, 1.2), (0.1, 0.5, 0.7)];

/// `_GfxControlPlasma_t`'s band `time` seconds into it, from `at` (world, Z up), as FUN_100ec2e6 runs it and `GfxVisualPlasma`
/// (FUN_1001bbf2) draws it: 75 segments of 0.01 along x (the step between the hit location's two points is nothing, so the
/// draw's own 0.01), 0.2 across, all displaced by a tenth of `Σ amplitude × sin³((speed × time) × 6.28 / wavelength)` (the
/// distance along being 0 for every segment); its colour each frame a random pick between the two (FUN_10108663), added to the
/// scene; gone after its duration. The band lies along the world's x (the visual is placed, not turned) and is drawn as sprites
/// a tenth apart, displaced up (the original displaces it across the view).
fn plasma_particles(colour_a: [f32; 4], colour_b: [f32; 4], material: i32, duration: f32, at: [f32; 3], time: f32) -> Vec<Particle> {
    if time < 0.0 || (duration > 0.0 && time >= duration) {
        return Vec::new();
    }
    let sum: f32 = PLASMA_WAVES.iter().map(|&(amp, wave, speed)| amp * ((speed * time) * (6.28 / wave)).sin().powi(3)).sum();
    let frame = (time * 30.0) as u32;
    let pick = |c: usize| colour_a[c] + (colour_b[c] - colour_a[c]) * hash(frame, 0x2002 + c as u32);
    let colour = [pick(1), pick(2), pick(3), pick(0)];
    (0..8)
        .map(|k| {
            let along = k as f32 * 0.75 / 7.0;
            sprite(material, 0.0, [at[0] + along, at[1], at[2] + 0.1 * sum], 0.2, colour)
        })
        .collect()
}

/// `GfxVisualShield`'s shell `t` seconds into a `_GfxControlShield_t` (see `mao_formats::gfx::Shield`) over a character's whole
/// posed mesh (`surface`, world, Z up; `origin` its feet), as FUN_1001c94f builds its vertices: each pushed out along its normal,
/// its texture coordinates by the mapping, its colour the template's, its alpha the template's times the run's factor times
/// `sin²` of the fade (from a point or along an axis with flags 0x800 / 0x1000), shimmering with flag 0x2000. The mapping, the
/// point and the shimmer are taken in the model frame (Y up, its origin the feet, turned by the character's `heading`: the
/// dynel's own frame, [`Locator::feet`]).
pub fn shield_shell(s: &Shield, surface: &crate::blobshadow::Surface, origin: [f32; 3], heading: f32, t: f32) -> Option<Shell> {
    let (time, factor) = s.time(t)?;
    let n = surface.positions.len().min(surface.normals.len()).min(surface.uvs.len());
    if n == 0 || surface.indices.is_empty() {
        return None;
    }
    let channel = |shift: u32| ((s.colour >> shift) & 0xff) as f32 / 255.0;
    let (rgb, base) = ([channel(16), channel(8), channel(0)], channel(24) * factor);
    let (b, d) = (s.speed.0 * time, s.speed.1 * time);
    let axis = {
        let l = (s.axis[0] * s.axis[0] + s.axis[1] * s.axis[1] + s.axis[2] * s.axis[2]).sqrt();
        if l > 0.0 { s.axis.map(|c| c / l) } else { s.axis }
    };
    let frame = Locator::feet(origin, heading);
    let vertex = |i: usize| {
        let p = surface.positions[i];
        let nrm = surface.normals[i];
        let position = [0, 1, 2].map(|k| p[k] + nrm[k] * s.push);
        // (the model frame: x, y up, z)
        let m = frame.model([p[0] - origin[0], p[2] - origin[2], p[1] - origin[1]]);
        let uv0 = surface.uvs[i];
        let uv = match s.mapping {
            1 => [m[0].atan2(m[2]) * s.scale.0 / std::f32::consts::TAU + b, m[1] * s.scale.1 + b],
            2 => [m[0] * s.scale.0 + b, m[1] * s.scale.1 + d],
            _ => [(uv0[0] + b) * s.scale.0, (uv0[1] + d) * s.scale.1],
        };
        let q = if s.flags & 0x800 != 0 {
            let dv = [0, 1, 2].map(|k| m[k] - s.point[k]);
            let x = if s.flags & 0x1000 != 0 { dv[0] * axis[0] + dv[1] * axis[1] + dv[2] * axis[2] } else { (dv[0] * dv[0] + dv[1] * dv[1] + dv[2] * dv[2]).sqrt() };
            (s.fade * time - x * s.distance).clamp(0.0, s.most.max(0.0)).sin()
        } else {
            (s.fade * time).clamp(0.0, s.most.max(0.0)).sin()
        };
        let mut alpha = base * q * q;
        if s.flags & 0x2000 != 0 {
            let w = (10.0 * m[0] + 10.0 * m[1] + 10.0 * m[2] + 3.0 * time).sin();
            alpha *= w * w;
        }
        ShellVertex { position, uv, colour: [rgb[0], rgb[1], rgb[2], alpha] }
    };
    let vertices = surface.indices.iter().filter(|&&i| (i as usize) < n).map(|&i| vertex(i as usize)).collect();
    Some(Shell { sprite: s.material.max(0) as u16, additive: s.flags & 0x400 != 0, vertices })
}

/// The pulse of `GfxVisualShield2` (flag 0x800) at `q`: `sin(1.8q) × sin(2.3q) × cos(2.75q) × 0.1 + 0.5`.
fn shield2_pulse(q: f32) -> f32 {
    (q * 1.2 * 1.5).sin() * ((q * 2.3).sin() * (q * 1.1 * 2.5).cos()) * 0.1 + 0.5
}

/// `GfxVisualShield2`'s shell `t` seconds into a `GfxControlShield2_t` (see `mao_formats::gfx::Shield2`) over a character's
/// whole posed mesh (`surface`, world, Z up; `origin` its feet), as FUN_10111110 runs it and FUN_1001d569 fills its vertices:
/// the visual's time the fraction of the duration, the colour and push from their curves at it; each vertex pushed out along
/// its normal (word 9 1: by `sin²(2x + 3y + z + 30 time)` of it); its texture by the mapping (0 `(uv + speed × time) × scale`,
/// 1 round the up axis, 2 the position, 3–5 a random place a vertex); its alpha the colour's (0: pulsing with flag 0x800; 1
/// and 2 by the product of sines of the position and the time by the rate, 2 also by 1.5 the time); the colour and alpha
/// doubled (the states' `MODULATE2X`); drawn once a pass, each pass scaled one more step of the push (and lowered with flag
/// 0x1000). The model frame (Y up, its origin the feet) is turned by the character's `heading` ([`Locator::feet`]). Not
/// drawn: the EP03 mechs' meshes (word 20 from 0), the mesh's own material (flag 0x10000), the depth modes.
///
/// `surface` is the CAT mesh alone (`blobshadow::Posed::skin_surface`) and `scale` the scale it is drawn at: the original
/// fills the shell in the mesh's own measure (the push along the normals, the places the alpha's sines go by) and scales
/// it by the renderer's scale (FUN_1001dc74's `fill(.., renderer +0x78)`), so the shell of a body drawn at three times
/// its size stands three times as far off it. Until 2026-12-22 the push was a hundredth of a unit in the world whatever
/// the size, and the surface was every mesh of the character: with a helmet, pads and weapons a body went past the 1000
/// vertices of flag 0x40000 and had no shell at all.
pub fn shield2_shell(s: &Shield2, surface: &crate::blobshadow::Surface, scale: f32, origin: [f32; 3], heading: f32, t: f32) -> Option<Shell> {
    // (the run stops it two seconds before its duration and it fades out over those two: it ends at the duration)
    if s.mesh >= 0 || t < 0.0 || (s.duration > 0.0 && t >= s.duration) {
        return None;
    }
    let n = surface.positions.len().min(surface.normals.len()).min(surface.uvs.len());
    if n == 0 || surface.indices.is_empty() || (s.flags & 0x40000 != 0 && n > 1000) {
        return None;
    }
    let time = if s.duration > 0.0 { t / s.duration } else { 0.0 };
    let colour = s.colour_at(time);
    let push = s.push_at(time);
    let scale = if scale.is_finite() && scale > 1.0e-6 { scale } else { 1.0 };
    let channel = |shift: u32| ((colour >> shift) & 0xff) as f32 / 255.0;
    let rgb = [channel(16), channel(8), channel(0)].map(|c| 2.0 * c);
    let top = (colour >> 24) as f32;
    let (b, d) = (s.speed.0 * time, s.speed.1 * time);
    let pulse = if s.flags & 0x800 != 0 { shield2_pulse(s.rate * time * 10.0) } else { 1.0 };
    let tq = time * s.rate;
    let frame = Locator::feet(origin, heading);
    let vertex = |i: usize| {
        let p = surface.positions[i];
        let nrm = surface.normals[i];
        // (the model frame: x, y up, z)
        // (in the mesh's own measure)
        let [x, y, z] = frame.model([p[0] - origin[0], p[2] - origin[2], p[1] - origin[1]]).map(|c| c / scale);
        let out = match s.wobble {
            1 => (2.0 * x + 3.0 * y + z + 30.0 * time).sin().powi(2) * push,
            _ => push,
        };
        let position = [0, 1, 2].map(|k| p[k] + nrm[k] * out * scale);
        let uv0 = surface.uvs[i];
        let uv = match s.mapping {
            0 => [(uv0[0] + b) * s.scale.0, (uv0[1] + d) * s.scale.1],
            1 => [x.atan2(z) * (s.scale.0 / std::f32::consts::TAU) + b, y * s.scale.1 + d],
            2 => [x * s.scale.0 + b, y * s.scale.1 + d],
            // (modes 3 and 4 make a sphere map that the random place a vertex then overwrites)
            3..=5 => [(hash(i as u32, 3034) + b) * s.scale.0, (hash(i as u32, 3035) + d) * s.scale.1],
            _ => [0.0, 0.0],
        };
        let alpha = match s.alpha {
            0 => (top * pulse).clamp(0.0, 255.0).trunc(),
            1 | 2 => {
                let e1 = (((2.5 * y + 4.0 * x) + 3.0 * z + 1.1 * tq) * 2.5).cos();
                let e2 = (((3.0 * y + 2.5 * x) + 4.0 * z + tq) * 2.3).sin();
                let e3 = ((1.5 * z + (4.0 * y + 3.0 * x) + 1.2 * tq) * 1.5).sin();
                let mut w = e3 * (e2 * e1) * pulse;
                if s.alpha == 2 {
                    w *= time * 1.5;
                }
                (top * w).trunc().clamp(0.0, 255.0)
            }
            _ => 0.0,
        };
        ShellVertex { position, uv, colour: [rgb[0], rgb[1], rgb[2], 2.0 * alpha / 255.0] }
    };
    let posed: Vec<ShellVertex> = surface.indices.iter().filter(|&&i| (i as usize) < n).map(|&i| vertex(i as usize)).collect();
    let passes = s.passes.max(0);
    let mut vertices = Vec::with_capacity(posed.len() * passes as usize);
    for k in 0..passes {
        let step = k as f32 / passes as f32 * push;
        let lower = if s.flags & 0x1000 != 0 { step } else { 0.0 };
        vertices.extend(posed.iter().map(|v| {
            let mut v = *v;
            v.position = [0, 1, 2].map(|c| origin[c] + (v.position[c] - origin[c]) * (1.0 + step));
            v.position[2] -= lower * scale;
            v
        }));
    }
    if vertices.is_empty() {
        return None;
    }
    Some(Shell { sprite: s.material.max(0) as u16, additive: s.flags & 0x400 != 0, vertices })
}

/// Where a control is held: the frame its locator takes (FUN_10106591), a point and the frame's axes. At the dynel itself
/// (attach point 0) that is the dynel's own frame, the feet turned by the heading; at an attractor (2000–2023) the attractor's
/// frame on the posed body times the dynel's (FUN_1013be32 of the two, see [`Locator::attractor`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Locator {
    /// The frame's origin (world, Z up).
    pub origin: [f32; 3],
    /// The frame's axes as rows in the server's frame (Y up), of unit length.
    pub axes: [[f32; 3]; 3],
    /// The scale the frame carries (the body's scale on an attractor; 1 at the feet), which flag 0x200 grows the mesh by.
    pub scale: f32,
}

/// The attractors of locators 2000–2023, in order (the name table at 0x102c63f8 in Gamecode.dll that FUN_10105e6d reads).
pub const ATTRACTOR_NAMES: [&str; 24] = [
    "Attractor02_righthand",
    "Attractor03_lefthand",
    "Attractor01_head",
    "Attractor06_back",
    "Attractor05_leftshoulder",
    "Attractor04_rightshoulder",
    "Attractor07_special",
    "Attractor08_special",
    "Attractor09_special",
    "Attractor10_special",
    "Attractor11_special",
    "Attractor12_attack1",
    "Attractor13_attack2",
    "Attractor14_destroyed",
    "Attractor15_flare1_flash",
    "Attractor16_flare2_flash",
    "Attractor17_smoke75",
    "Attractor18_smoke50",
    "Attractor19_smoke25",
    "Attractor20_sparks50",
    "Attractor21_flames15",
    "Attractor22_flare1",
    "Attractor23_flare2",
    "Attractor30_beam",
];

/// The bones of locators 1000–1018, in order (the name table at 0x102c63a8 in Gamecode.dll that FUN_10105e6d reads).
pub const BONE_NAMES: [&str; 19] = [
    "Bip01 Pelvis_ac",
    "Bip01 Spine_ac",
    "Bip01 Spine1_ac",
    "Bip01 Spine2_ac",
    "Bip01 Spine3_ac",
    "Bip01 Neck_ac",
    "Bip01 Head_ac",
    "Bip01 L UpperArm_ac",
    "Bip01 R UpperArm_ac",
    "Bip01 L Forearm_ac",
    "Bip01 R Forearm_ac",
    "Bip01 L Thigh_ac",
    "Bip01 R Thigh_ac",
    "Bip01 L Calf_ac",
    "Bip01 R Calf_ac",
    "Bip01 L Foot_ac",
    "Bip01 R Foot_ac",
    "Bip01 L Hand_ac",
    "Bip01 R Hand_ac",
];

impl Locator {
    /// The dynel's own frame: its feet (world, Z up) facing `heading`.
    pub fn feet(feet: [f32; 3], heading: f32) -> Locator {
        let (sh, ch) = heading.sin_cos();
        Locator { origin: feet, axes: [[ch, 0.0, -sh], [0.0, 1.0, 0.0], [sh, 0.0, ch]], scale: 1.0 }
    }

    /// A frame given as a row-vector matrix in the server's frame (Y up): its rows made unit (their length the scale) and its
    /// translation the origin.
    pub fn from_matrix(m: &mao_formats::model::Matrix) -> Locator {
        let row = |i: usize| [m[4 * i], m[4 * i + 1], m[4 * i + 2]];
        let length = |r: [f32; 3]| (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
        let unit = |r: [f32; 3]| {
            let l = length(r);
            if l > 1e-9 { r.map(|c| c / l) } else { r }
        };
        Locator { origin: [m[12], m[14], m[13]], axes: [unit(row(0)), unit(row(1)), unit(row(2))], scale: length(row(0)).max(1e-6) }
    }

    /// The locator of attach point `attach` on a body whose attractors and bones (by name, their frames in the server's
    /// frame) are `attractors`, as FUN_10105e6d finds it: 1000–1018 the posed bone of that name (`BONE_NAMES`, the whole
    /// name as `RCATMesh_t::GetBoneMatrix` compares it), 2000–2023 the attractor of that name (`ATTRACTOR_NAMES`), either
    /// else the head's (`Attractor01_head`), else none (the control is then not shown). The weapon (3000) and the mesh's
    /// own attractors (3001) are not given here.
    pub fn attractor(attach: i32, attractors: &[(String, mao_formats::model::Matrix)]) -> Option<Locator> {
        let name = Self::attach_name(attach)?;
        let find = |wanted: &str| attractors.iter().find(|(n, _)| n == wanted).map(|(_, m)| Locator::from_matrix(m));
        find(name).or_else(|| find("Attractor01_head"))
    }

    /// [`Locator::attractor`] without the head's attractor standing in: the bone or attractor of the attach point's own
    /// name, or none. For the buff rings on a creature's body, which wrap the body where it has no such bone
    /// ([`BodyFit`]).
    pub fn named(attach: i32, attractors: &[(String, mao_formats::model::Matrix)]) -> Option<Locator> {
        let name = Self::attach_name(attach)?;
        attractors.iter().find(|(n, _)| n == name).map(|(_, m)| Locator::from_matrix(m))
    }

    /// The bone's or attractor's name an attach point stands for (`BONE_NAMES`, `ATTRACTOR_NAMES`).
    fn attach_name(attach: i32) -> Option<&'static str> {
        match attach {
            1000..=1018 => Some(BONE_NAMES[(attach - 1000) as usize]),
            _ => ATTRACTOR_NAMES.get(usize::try_from(attach.checked_sub(2000)?).ok()?).copied(),
        }
    }

    /// An offset `d` from the origin in the server's frame (Y up) in the frame's own axes.
    fn model(&self, d: [f32; 3]) -> [f32; 3] {
        self.axes.map(|a| a[0] * d[0] + a[1] * d[1] + a[2] * d[2])
    }

    fn shifted(&self, by: [f32; 3]) -> Locator {
        Locator { origin: [self.origin[0] + by[0], self.origin[1] + by[1], self.origin[2] + by[2]], ..*self }
    }
}

/// The trails a visual runs `t` seconds in for a dynel whose own frame is `at` (as [`visual_meshes`] finds the meshes): itself
/// at its locator, or those of a bundle's or a scatter's children.
pub fn visual_trails(v: &Visual, at: Locator, t: f32, attractors: &dyn Fn(i32) -> Option<Locator>) -> Vec<(Trail2, Locator, f32)> {
    match v {
        Visual::Trail2(trail) if trail.attach == 0 => vec![(trail.clone(), at, t)],
        Visual::Trail2(trail) => attractors(trail.attach).map(|place| (trail.clone(), place, t)).into_iter().collect(),
        Visual::Meta(children) => children.iter().filter(|c| t < pulse_timing(c).1).flat_map(|c| visual_trails(c, at, t, attractors)).collect(),
        Visual::Delayed(child, start) => if t >= *start && t - start < pulse_timing(child).1 { visual_trails(child, at, t - start, attractors) } else { Vec::new() },
        Visual::Scatter { child, children, looping } => {
            let life = pulse_timing(child).1.max(0.05);
            let round = children.iter().map(|c| c.0).fold(0.0, f32::max) + life;
            let t = if *looping { t.rem_euclid(round.max(0.05)) } else { t };
            children
                .iter()
                .filter(|(born, _)| t >= *born && t - born < life)
                .flat_map(|(born, by)| visual_trails(child, at.shifted(*by), t - born, &|attach| attractors(attach).map(|l| l.shifted(*by))))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The rock throwers a visual runs `t` seconds in about `feet` (world, Z up): itself (at the dynel itself; attach point 0), or a
/// bundle's or a scatter's children's.
pub fn visual_rocks(v: &Visual, feet: [f32; 3], t: f32) -> Vec<(VulcanRocks, [f32; 3], f32)> {
    match v {
        Visual::VulcanRocks(r) if r.attach == 0 => vec![(r.clone(), feet, t)],
        Visual::Meta(children) => children.iter().filter(|c| t < pulse_timing(c).1).flat_map(|c| visual_rocks(c, feet, t)).collect(),
        Visual::Delayed(child, start) => if t >= *start && t - start < pulse_timing(child).1 { visual_rocks(child, feet, t - start) } else { Vec::new() },
        Visual::Scatter { child, children, looping } => {
            let life = pulse_timing(child).1.max(0.05);
            let round = children.iter().map(|c| c.0).fold(0.0, f32::max) + life;
            let t = if *looping { t.rem_euclid(round.max(0.05)) } else { t };
            children
                .iter()
                .filter(|(born, _)| t >= *born && t - born < life)
                .flat_map(|(born, at)| visual_rocks(child, [feet[0] + at[0], feet[1] + at[1], feet[2] + at[2]], t - born))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The highlights a visual runs `t` seconds in, each with its own age: itself, or a bundle's children's (a sequencer's later
/// children from their starts). The original's run sets the body's frame from each in turn, so the last one listed is the one
/// seen when several run at once.
pub fn visual_highlights(v: &Visual, t: f32) -> Vec<(&mao_formats::gfx::Highlight, f32)> {
    match v {
        Visual::Highlight(h) => vec![(h, t)],
        Visual::Meta(children) => children.iter().filter(|c| t < pulse_timing(c).1).flat_map(|c| visual_highlights(c, t)).collect(),
        Visual::Delayed(child, start) => if t >= *start && t - start < pulse_timing(child).1 { visual_highlights(child, t - start) } else { Vec::new() },
        _ => Vec::new(),
    }
}

/// A rock of `_GfxControlVulcanRocks_t` at a moment: its mesh, where it is (world, Z up) and its turn (an axis and an angle).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rock {
    pub mesh: &'static str,
    pub at: [f32; 3],
    pub axis: [f32; 3],
    pub angle: f32,
}

/// How long the client keeps running a rock thrower (its rocks are gone once enough rest, usually well before).
pub const ROCKS_LAST: f32 = 10.0;

/// The step the client runs the rocks in (the original steps once a frame).
const ROCK_STEP: f32 = 1.0 / 30.0;

/// `_GfxControlVulcanRocks_t`'s rocks `t` seconds in (FUN_10103bc1), thrown from `from` (world, Z up) over the ground `ground`
/// (none indoors: the level of `from`), run from the start in steps of [`ROCK_STEP`] with a random sequence of `seed`; none
/// once the effect has ended (as many rocks at rest as word 20, unless word 23 + count says not to count them). Each try (word
/// 21 a second) picks a kind from the list (`floor(random × count)`) and, while there are fewer rocks than word 20 and the
/// kind has a mesh (`mao_formats::gfx::rock_mesh`), throws a rock at word 10 a second at a random heading and an angle over the
/// level between words 11 and 12, turning about a random axis from a random angle at `(random × 2π − π) × 8` radians a
/// second. Each step a rock falls at 9.8 a second a second and moves; below the ground it is set on it and its velocity
/// mirrored in the ground's normal and halved: up to four bounces while it is faster than 0.1 (each with a new turn), and
/// then it rests.
pub fn vulcan_rocks(r: &VulcanRocks, from: [f32; 3], t: f32, seed: u32, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Vec<Rock> {
    struct Live {
        rock: Rock,
        velocity: [f32; 3],
        rate: f32,
        bounces: i32,
        resting: bool,
    }
    let mut state = seed | 1;
    let mut random = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        (state >> 8) as f32 / (1u32 << 24) as f32
    };
    let floor = |x: f32, y: f32| ground(x, y).unwrap_or(from[2]);
    let normal = |x: f32, y: f32| {
        let (dx, dy) = ((floor(x + 0.25, y) - floor(x - 0.25, y)) / 0.5, (floor(x, y + 0.25) - floor(x, y - 0.25)) / 0.5);
        let l = (dx * dx + dy * dy + 1.0).sqrt();
        [-dx / l, -dy / l, 1.0 / l]
    };
    let most = r.most.max(0.0) as usize;
    let mut rocks: Vec<Live> = Vec::new();
    let mut tries = 0.0f32;
    let turn = |random: &mut dyn FnMut() -> f32| {
        let a = [random() * 2.0 - 1.0, random() * 2.0 - 1.0, random() * 2.0 - 1.0];
        let l = (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt();
        let axis = if l > 0.0 { a.map(|c| c / l) } else { [0.0, 0.0, 1.0] };
        (axis, random() * std::f32::consts::TAU - std::f32::consts::PI, (random() * std::f32::consts::TAU - std::f32::consts::PI) * 8.0)
    };
    let steps = (t / ROCK_STEP).floor() as i32;
    for step in 0..=steps {
        let now = step as f32 * ROCK_STEP;
        // (the tries due by now)
        while tries <= r.rate * now && !r.kinds.is_empty() {
            tries += 1.0;
            let kind = r.kinds[((random() * (r.kinds.len() as f32 - 0.0001)) as usize).min(r.kinds.len() - 1)];
            let Some(mesh) = mao_formats::gfx::rock_mesh(kind) else { continue };
            if rocks.len() >= most {
                continue;
            }
            let heading = random() * std::f32::consts::TAU;
            let rise = r.angles.0 + (r.angles.1 - r.angles.0) * random();
            let velocity = [heading.sin() * rise.cos() * r.speed, heading.cos() * rise.cos() * r.speed, rise.sin() * r.speed];
            let (axis, angle, rate) = turn(&mut random);
            rocks.push(Live { rock: Rock { mesh, at: from, axis, angle }, velocity, rate, bounces: 0, resting: false });
        }
        if step == steps {
            break;
        }
        for live in rocks.iter_mut().filter(|l| !l.resting) {
            live.velocity[2] -= ROCK_STEP * 9.8;
            live.rock.at = [0, 1, 2].map(|k| live.rock.at[k] + live.velocity[k] * ROCK_STEP);
            let level = floor(live.rock.at[0], live.rock.at[1]);
            if live.rock.at[2] < level {
                live.rock.at[2] = level;
                let n = normal(live.rock.at[0], live.rock.at[1]);
                let d = 2.0 * (live.velocity[0] * n[0] + live.velocity[1] * n[1] + live.velocity[2] * n[2]);
                live.velocity = [0, 1, 2].map(|k| (live.velocity[k] - n[k] * d) * 0.5);
                let speed = (live.velocity[0].powi(2) + live.velocity[1].powi(2) + live.velocity[2].powi(2)).sqrt();
                if live.bounces < 4 && speed >= 0.1 {
                    let (axis, angle, rate) = turn(&mut random);
                    (live.rock.axis, live.rock.angle, live.rate) = (axis, angle, rate);
                    live.bounces += 1;
                } else {
                    live.velocity = [0.0; 3];
                    live.rate = 0.0;
                    live.resting = true;
                }
            }
            live.rock.angle += live.rate * ROCK_STEP;
        }
        if !r.endless && most > 0 && rocks.iter().filter(|l| l.resting).count() >= most {
            return Vec::new();
        }
    }
    rocks.into_iter().map(|l| l.rock).collect()
}

/// A rock's mesh (`model`, Y up) as shells: turned about its axis, set at its place, white and opaque, its parts' textures by
/// `sheet` (`VisualTinyRock_t` draws it as a lit triangle mesh; here unlit).
pub fn rock_shells(rock: &Rock, model: &mao_formats::model::Model, sheet: &dyn Fn(u32, u32) -> u16) -> Vec<Shell> {
    let k = rock.axis;
    let (s, c) = rock.angle.sin_cos();
    let place = |p: [f32; 3]| {
        // (the model's Y up to the world's Z up, then the turn)
        let q = [p[0], p[2], p[1]];
        let dot = k[0] * q[0] + k[1] * q[1] + k[2] * q[2];
        let cross = [k[1] * q[2] - k[2] * q[1], k[2] * q[0] - k[0] * q[2], k[0] * q[1] - k[1] * q[0]];
        [0, 1, 2].map(|i| rock.at[i] + q[i] * c + cross[i] * s + k[i] * dot * (1.0 - c))
    };
    let parts: Vec<(usize, mao_formats::model::Matrix)> =
        if model.instances.is_empty() { (0..model.parts.len()).map(|i| (i, mao_formats::model::IDENTITY)).collect() } else { model.instances.clone() };
    let mut out = Vec::new();
    for (index, instance) in parts {
        let Some(part) = model.parts.get(index) else { continue };
        let w = mao_formats::model::multiply(&part.world, &instance);
        let at = |p: [f32; 3]| [0, 1, 2].map(|j| p[0] * w[j] + p[1] * w[4 + j] + p[2] * w[8 + j] + w[12 + j]);
        let sprite = part.material.textures.first().map_or(NO_SPRITE, |&(kind, instance)| sheet(kind, instance));
        let vertices: Vec<ShellVertex> =
            part.indices.iter().filter_map(|&i| part.vertices.get(i as usize)).map(|v| ShellVertex { position: place(at(v.position)), uv: v.uv, colour: [1.0; 4] }).collect();
        if !vertices.is_empty() {
            out.push(Shell { sprite, additive: false, vertices });
        }
    }
    out
}

/// One sample of a `GfxVisualTrail2`: a frame's origin and its x, y and z axes (the x and y scaled by the half-widths), in the
/// world (Z up), and its colour (ARGB).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TrailSample {
    pub at: [f32; 3],
    pub x: [f32; 3],
    pub y: [f32; 3],
    pub z: [f32; 3],
    pub colour: u32,
}

/// A running trail's samples (oldest first, at most the template's count), its head (`SetOrigin`), the time since the last
/// sample and the last step's time.
#[derive(Clone, Debug, Default)]
pub struct TrailState {
    pub samples: std::collections::VecDeque<TrailSample>,
    pub head: Option<TrailSample>,
    carry: f32,
    last: Option<f32>,
    seed: u32,
}

/// The client's sampling when the template samples every frame (word 12 at most 0): thirty a second, the original's rate at
/// thirty frames a second (its trails are as long as its frames are many).
const TRAIL_FRAME: f32 = 1.0 / 30.0;

impl TrailState {
    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_103_515_245).wrapping_add(12345);
        ((self.seed >> 8) & 0xffff) as f32 / 65535.0
    }

    /// A frame of `GfxControlTrail2_t`'s run (FUN_10115605 with `GfxVisualTrail2::Process`, FUN_1002d169) at `now` seconds,
    /// the effect `age` seconds in, its locator `place` and the dynel facing `forward` (world): with flag 0x1000 the samples
    /// blown along the head's z by `(thrust + random × fluctuate) × dt`; the locator's frame (plus the locator's offset words
    /// 1–3 along its axes) with its x axis scaled by the first width curve and its y by the second at the phase
    /// `fmod(rate × age, 1)`, coloured by the colour curve at it (flag 0x800: black when the head is more than 0.75 behind the
    /// oldest sample along `forward`); the head that frame, and a sample every word 12 seconds (or [`TRAIL_FRAME`]).
    pub fn step(&mut self, t: &Trail2, place: &Locator, age: f32, now: f32, forward: [f32; 3]) {
        let dt = self.last.map_or(0.0, |l| (now - l).clamp(0.0, 0.25));
        self.last = Some(now);
        let world = |v: [f32; 3]| [v[0], v[2], v[1]];
        if t.flags & 0x1000 != 0 {
            if let Some(head) = self.head {
                let push = (t.thrust + self.random() * (t.fluctuate)) * dt;
                for s in &mut self.samples {
                    s.at = [0, 1, 2].map(|k| s.at[k] + head.z[k] * push);
                }
            }
        }
        let phase = (t.rate * age).rem_euclid(1.0);
        let (a, b) = (mao_formats::gfx::key_curve(&t.widths.0, phase), mao_formats::gfx::key_curve(&t.widths.1, phase));
        // (the locator's rows carry its frame's scale: FUN_10106193 offsets along them, the run scales them by the curves)
        let axes = place.axes.map(|r| world(r).map(|c| c * place.scale));
        let at = [0, 1, 2].map(|k| place.origin[k] + axes[0][k] * t.place[0] + axes[1][k] * t.place[1] + axes[2][k] * t.place[2]);
        let mut colour = mao_formats::gfx::key_colour(&t.colours, phase);
        if t.flags & 0x800 != 0 {
            let oldest = self.samples.front().map_or(at, |s| s.at);
            let d = [0, 1, 2].map(|k| at[k] - oldest[k]);
            if d != [0.0; 3] && d[0] * forward[0] + d[1] * forward[1] + d[2] * forward[2] < -0.75 {
                colour = 0;
            }
        }
        let sample = TrailSample { at, x: axes[0].map(|c| c * a), y: axes[1].map(|c| c * b), z: world(place.axes[2]), colour };
        self.head = Some(sample);
        let every = if t.period > 0.0 { t.period } else { TRAIL_FRAME };
        let room = t.samples.max(1) as usize;
        if self.samples.is_empty() {
            self.samples.push_back(sample);
        }
        self.carry += dt;
        while self.carry >= every {
            self.samples.push_back(sample);
            while self.samples.len() > room {
                self.samples.pop_front();
            }
            self.carry -= every;
        }
    }

    /// `GfxVisualTrail2`'s ribbons (FUN_1002c918) as shells: through the samples, oldest first, and the head, four strips: across
    /// each frame's y, its x and both diagonals (`x + y`, `x − y`); the texture along them by the share of the samples taken
    /// (flag 0x400: across), the colours the samples', added (`SRCALPHA` onto the scene).
    pub fn shells(&self, t: &Trail2) -> Vec<Shell> {
        let Some(head) = self.head else { return Vec::new() };
        let room = t.samples.max(1) as usize;
        let mut points: Vec<TrailSample> = self.samples.iter().skip(self.samples.len().saturating_sub(room.saturating_sub(1))).copied().collect();
        points.push(head);
        if points.len() < 2 {
            return Vec::new();
        }
        let taken = (points.len() - 1) as f32;
        let add = |p: [f32; 3], q: [f32; 3], s: f32| [0, 1, 2].map(|k| p[k] + q[k] * s);
        let mut out = Vec::new();
        for pass in 0..4 {
            let mut strip = Vec::new();
            for (i, p) in points.iter().enumerate() {
                let (first, second) = match pass {
                    0 => (add(p.at, p.y, 1.0), add(p.at, p.y, -1.0)),
                    1 => (add(p.at, p.x, -1.0), add(p.at, p.x, 1.0)),
                    2 => (add(add(p.at, p.x, -1.0), p.y, 1.0), add(add(p.at, p.x, 1.0), p.y, -1.0)),
                    _ => (add(add(p.at, p.x, 1.0), p.y, 1.0), add(add(p.at, p.x, -1.0), p.y, -1.0)),
                };
                let f = i as f32 / taken;
                let colour = shell_colour(p.colour);
                for (k, position) in [first, second].into_iter().enumerate() {
                    let uv = if t.flags & 0x400 != 0 { [k as f32, f] } else { [f, k as f32] };
                    strip.push(ShellVertex { position, uv, colour });
                }
            }
            out.push(Shell { sprite: t.material.max(0) as u16, additive: true, vertices: strip_triangles(&strip) });
        }
        out
    }
}

/// An ARGB colour as the shell's red, green, blue and alpha.
fn shell_colour(c: u32) -> [f32; 4] {
    [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff, c >> 24].map(|x| x as f32 / 255.0)
}

/// `_GfxControlShockWave_t`'s rings and cones `t` seconds in about `feet` (world, Z up), as FUN_100ee525 runs them (see
/// `mao_formats::gfx::ShockWave`), as shells, `ground` the ground's height under a world point (none indoors: the feet's).
/// Ring k is born `k × interval` in and lives its life: at the fraction `f` of it, a strip of `segments` steps between the inner
/// and outer circles of the radii mixed from their born values to their end values (kept from below zero with flag 0x2000),
/// each point laid `lift` over the ground under it, coloured inside and outside by the colours mixed alike (`Color_t`'s `*` and
/// `+`), its texture round it (flag 0x1000: `u` the step's share of word 20, `v` 0 inside and word 21 outside) or by the
/// world's x and z; added with flag 0x800 (`GfxVisualGroundRing`'s source alpha onto the scene), else added as its colour
/// (one onto the inverse source colour, drawn here as added). The cones stand at the feet while rings are being born, cone k
/// `height` tall between a circle of `widths[0] + k × widths[2]` on the ground and one of `widths[1] × widths[3]^k + k ×
/// widths[2]` at the top, their alphas below and above by the time `c` into the current interval (`10c` both before 0.1; 1 and
/// `2 − 10c` to 0.2; then `1 − (c − 0.2) / 0.8` and 0), added (`GfxVisualCone` with its source alpha onto the scene), their
/// texture round them (flag 0x4000: up them). The ring's centre and the cones follow the feet (the original keeps a ring's
/// centre from its first frames).
pub fn shockwave_shells(s: &ShockWave, feet: [f32; 3], t: f32, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Vec<Shell> {
    let mut out = Vec::new();
    if t < 0.0 {
        return out;
    }
    let tau = std::f32::consts::TAU;
    let n = s.segments.max(1);
    let mix = |a: u32, b: u32, f: f32| {
        let (a, b) = (shell_colour(a), shell_colour(b));
        [0, 1, 2, 3].map(|k| (a[k] * (1.0 - f) + b[k] * f).clamp(0.0, 1.0))
    };
    for k in 0..s.rings.max(0) {
        let f = (t - s.interval * k as f32) / s.life;
        if !(0.0..=1.0).contains(&f) {
            continue;
        }
        let mut inner = s.radii[0] * (1.0 - f) + s.radii[2] * f;
        let mut outer = s.radii[1] * (1.0 - f) + s.radii[3] * f;
        if s.flags & 0x2000 != 0 {
            (inner, outer) = (inner.max(0.0), outer.max(0.0));
        }
        let (ci, co) = (mix(s.colours[0], s.colours[2], f), mix(s.colours[1], s.colours[3], f));
        let point = |j: i32, r: f32| {
            let angle = tau / n as f32 * j as f32;
            // (the original's ring is round its y axis: x cos, z sin; the client's y is the server's z)
            let (x, y) = (feet[0] + angle.cos() * r, feet[1] + angle.sin() * r);
            [x, y, ground(x, y).unwrap_or(feet[2]) + s.lift]
        };
        let uv = |j: i32, p: [f32; 3], outside: bool| {
            if s.flags & 0x1000 != 0 {
                [s.texture.0 / n as f32 * j as f32, if outside { s.texture.1 } else { 0.0 }]
            } else {
                [p[0] * s.texture.0, p[1] * s.texture.1]
            }
        };
        let mut strip = Vec::new();
        for j in 0..=n {
            let (a, b) = (point(j, inner), point(j, outer));
            strip.push(ShellVertex { position: a, uv: uv(j, a, false), colour: ci });
            strip.push(ShellVertex { position: b, uv: uv(j, b, true), colour: co });
        }
        let vertices = strip_triangles(&strip);
        // (without flag 0x800: one onto the inverse source colour, its alpha unused)
        let vertices = if s.flags & 0x800 != 0 { vertices } else { vertices.into_iter().map(|mut v| { v.colour[3] = 1.0; v }).collect() };
        out.push(Shell { sprite: s.ring_material.max(0) as u16, additive: true, vertices });
    }
    // the cones, while rings are being born
    if s.cones > 0 && s.interval > 0.0 {
        let phase = t / s.interval;
        if (phase.floor() as i32) < s.rings {
            let c = phase.rem_euclid(1.0);
            let (below, above) = if c < 0.1 {
                (10.0 * c, 10.0 * c)
            } else if c < 0.2 {
                (1.0, 2.0 - 10.0 * c)
            } else {
                ((1.0 - (c - 0.2) / 0.8).max(0.0), 0.0)
            };
            let colour = |c: u32, a: f32| {
                let mut v = shell_colour(c);
                v[3] *= a;
                v
            };
            let (cb, ca) = (colour(s.cone_colours[0], below), colour(s.cone_colours[1], above));
            let m = s.cone_segments.max(1);
            for k in 0..s.cones {
                let low = s.widths[0] + k as f32 * s.widths[2];
                let high = s.widths[1] * s.widths[3].powi(k) + k as f32 * s.widths[2];
                let mut strip = Vec::new();
                for j in 0..=m {
                    let angle = tau / m as f32 * j as f32;
                    let (cos, sin) = (angle.cos(), angle.sin());
                    let step = j as f32 / m as f32;
                    let (uv_low, uv_high) = if s.flags & 0x4000 != 0 {
                        ([0.0, step * s.cone_texture.1], [s.cone_texture.0, step * s.cone_texture.1])
                    } else {
                        ([step * s.cone_texture.0, 0.0], [step * s.cone_texture.0, s.cone_texture.1])
                    };
                    strip.push(ShellVertex { position: [feet[0] + cos * low, feet[1] + sin * low, feet[2]], uv: uv_low, colour: cb });
                    strip.push(ShellVertex { position: [feet[0] + cos * high, feet[1] + sin * high, feet[2] + s.height], uv: uv_high, colour: ca });
                }
                out.push(Shell { sprite: s.cone_material.max(0) as u16, additive: true, vertices: strip_triangles(&strip) });
            }
        }
    }
    out
}

/// `GfxControlTParticle_t`'s streaks `t` seconds in about `at` (world, Z up), as `GfxVisualTParticle` makes them (`tp_new`),
/// moves them (`tp_process`) and draws them (`tp_draw`), with the run's colours and widths (`TParticle::look`): kind 0 each at a
/// random point within the spread of the point, flying at a velocity drawn from its box and the lift along y, its tail its head
/// less its velocity times the drag; kind 1 from the point to a tail scattered within ±the spread, still; kind 2 on a ring of
/// the spread at a random height of up to 600, flying out at the box's x and z turned two radians on and its y; each two
/// crossed strips from the head to the tail (across the world's up and across that), the head's half width and colour at the
/// head, the tail's at the tail, the whole texture along it, added with flag 0x200. Kind 3 has its tails at its heads and draws
/// nothing. The original's random numbers are hashes of the streak's number; its frame turned by FUN_10112ff1 and moved by
/// FUN_100d6a3d is not played.
pub fn tparticle_shells(p: &mao_formats::gfx::TParticle, at: [f32; 3], t: f32) -> Vec<Shell> {
    let Some(((tail_colour, head_colour), (tail_width, head_width))) = p.look(t) else { return Vec::new() };
    if t < 0.0 || !matches!(p.kind, 0..=2) {
        return Vec::new();
    }
    let (tc, hc) = (shell_colour(tail_colour), shell_colour(head_colour));
    let lerp = |a: f32, b: f32, r: f32| a + (b - a) * r;
    // (the original's Y-up frame to the world's Z-up one)
    let world = |v: [f32; 3]| [at[0] + v[0], at[1] + v[2], at[2] + v[1]];
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l > 1e-6 { Some(v.map(|c| c / l)) } else { None }
    };
    let mut vertices = Vec::new();
    for k in 0..p.count.max(0) as u32 {
        let salt = k.wrapping_mul(3020).wrapping_add(17);
        let r = |s: u32| hash(salt, s);
        let (head, tail) = match p.kind {
            0 => {
                let dir = unit([2.0 * r(1) - 1.0, 2.0 * r(2) - 1.0, 2.0 * r(3) - 1.0]).unwrap_or([0.0; 3]);
                let p0 = dir.map(|c| c * p.spread * r(4));
                let v0 = [lerp(p.low[0], p.high[0], r(5)), lerp(p.low[1], p.high[1], r(6)), lerp(p.low[2], p.high[2], r(7))];
                let head = [p0[0] + v0[0] * t, p0[1] + v0[1] * t + 0.5 * p.lift * t * t, p0[2] + v0[2] * t];
                let v = [v0[0], v0[1] + p.lift * t, v0[2]];
                (head, [0, 1, 2].map(|i| head[i] - v[i] * p.drag))
            }
            1 => ([0.0; 3], [0, 1, 2].map(|i| (2.0 * r(10 + i as u32) - 1.0) * p.spread)),
            _ => {
                let a = r(1) * std::f32::consts::TAU;
                let p0 = [a.sin() * p.spread, r(2) * 600.0, a.cos() * p.spread];
                let v0 = [(a + 2.0).sin() * p.high[0], p.high[1], (a + 2.0).cos() * p.high[2]];
                let head = [p0[0] + v0[0] * t, p0[1] + v0[1] * t + 0.5 * p.lift * t * t, p0[2] + v0[2] * t];
                let v = [v0[0], v0[1] + p.lift * t, v0[2]];
                (head, [0, 1, 2].map(|i| head[i] - v[i] * p.drag))
            }
        };
        let (head, tail) = (world(head), world(tail));
        let Some(dir) = unit([0, 1, 2].map(|i| tail[i] - head[i])) else { continue };
        let side = unit(cross(dir, [0.0, 0.0, 1.0])).unwrap_or([1.0, 0.0, 0.0]);
        let up = unit(cross(side, dir)).unwrap_or([0.0, 0.0, 1.0]);
        let flipped = p.flags & 0x100 != 0;
        for across in [up, side] {
            let h = across.map(|c| c * head_width);
            let w = across.map(|c| c * tail_width);
            let v = |u: f32, v: f32| if flipped { [v, 1.0 - u] } else { [u, v] };
            let quad = [
                ShellVertex { position: [0, 1, 2].map(|i| head[i] - h[i]), uv: v(0.0, 0.0), colour: hc },
                ShellVertex { position: [0, 1, 2].map(|i| head[i] + h[i]), uv: v(0.0, 1.0), colour: hc },
                ShellVertex { position: [0, 1, 2].map(|i| tail[i] - w[i]), uv: v(1.0, 0.0), colour: tc },
                ShellVertex { position: [0, 1, 2].map(|i| tail[i] + w[i]), uv: v(1.0, 1.0), colour: tc },
            ];
            vertices.extend(strip_triangles(&quad));
        }
    }
    if vertices.is_empty() {
        return Vec::new();
    }
    vec![Shell { sprite: p.material.max(0) as u16, additive: p.flags & 0x200 != 0, vertices }]
}

/// `GfxVisualCone`'s strip (displaysystem `gfxcone.rs` `build`) about `foot` (world, Z up): `segments` steps round between a
/// circle of `below` on the foot's level and one of `above` `height` over it, turned `turn` about the up axis, coloured
/// `colours` (below, above), its texture round it by `texture.0` and up by `texture.1` (or, `upward`, the other way).
#[allow(clippy::too_many_arguments)]
fn cone_vertices(foot: [f32; 3], segments: i32, below: f32, above: f32, height: f32, turn: f32, colours: ([f32; 4], [f32; 4]), texture: (f32, f32), upward: bool) -> Vec<ShellVertex> {
    let m = segments.max(1);
    let mut strip = Vec::new();
    for j in 0..=m {
        let angle = std::f32::consts::TAU / m as f32 * j as f32 + turn;
        let (cos, sin) = (angle.cos(), angle.sin());
        let step = j as f32 / m as f32;
        let (low, high) = if upward { ([0.0, step * texture.1], [texture.0, step * texture.1]) } else { ([step * texture.0, 0.0], [step * texture.0, texture.1]) };
        strip.push(ShellVertex { position: [foot[0] + cos * below, foot[1] + sin * below, foot[2]], uv: low, colour: colours.0 });
        strip.push(ShellVertex { position: [foot[0] + cos * above, foot[1] + sin * above, foot[2] + height], uv: high, colour: colours.1 });
    }
    strip_triangles(&strip)
}

/// `GfxControlGroundGrid_t`'s grid `t` seconds in about `at` (world, Z up), as FUN_1010e704 lays its points and
/// `GfxVisualGroundGrid::Update` (displaysystem `gfxground.rs` `grid_update`, `grid_point`) colours them: an n by n grid of
/// `spacing` steps centred on the point (turned at random with flag 0x20000), each point `lift` over the ground under it; its
/// alpha the colour's times its fade with the distance from the centre (`1 − d`: a diamond for fade mode 1, round for 2, none
/// otherwise) and (0x4000) the wave `(sin((32 d + phase) / 2) + 1) / 2`, lifted by half the wave with 0x2000; its texture its
/// place in the grid (centred with 0x8000) times the scales plus the offsets, both moving at their rates; the whole faded in
/// over word 14 and out over the last word 15 of the duration; added with 0x200 unless 0x400. The phase is the wave's rate
/// times the time.
pub fn groundgrid_shells(g: &mao_formats::gfx::GroundGrid, at: [f32; 3], t: f32, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Vec<Shell> {
    let n = g.points.clamp(0, 256);
    if t < 0.0 || n < 2 || (g.duration > 0.0 && t >= g.duration) {
        return Vec::new();
    }
    let fade_out_from = g.duration - g.fade.1;
    let fade = if t < g.fade.0 {
        t / g.fade.0.max(1e-6)
    } else if g.duration > 0.0 && t >= fade_out_from {
        1.0 - (t - fade_out_from) / g.fade.1.max(1e-6)
    } else {
        1.0
    };
    let half = (n - 1) as f32 * g.spacing * 0.5;
    let turn = if g.flags & 0x20000 != 0 { hash(0x3030, 1) * std::f32::consts::TAU } else { 0.0 };
    let (s, c) = turn.sin_cos();
    let colour = shell_colour(g.colour);
    let (su, sv) = (g.scale.0 + g.scale_rate.0 * t, g.scale.1 + g.scale_rate.1 * t);
    let (ou, ov) = (g.offset.0 + g.offset_rate.0 * t, g.offset.1 + g.offset_rate.1 * t);
    let phase = g.wave * t;
    let shift = if g.flags & 0x8000 != 0 { -((n - 1) as f32) * 0.5 } else { 0.0 };
    let halfn = n as f32 * 0.5;
    let point = |i: i32, j: i32| -> ShellVertex {
        // (the original's x along j, z along i, turned about its y; the client's y is its z)
        let (x, z) = (j as f32 * g.spacing - half, i as f32 * g.spacing - half);
        let (x, z) = (x * c + z * s, -x * s + z * c);
        let (wx, wy) = (at[0] + x, at[1] + z);
        let d = match g.fade_mode {
            2 => {
                let hn = (n - 1) as f32 * 0.5;
                ((i as f32 - hn).powi(2) + (j as f32 - hn).powi(2)).sqrt() / hn
            }
            1 => ((j as f32 - halfn).abs() + (i as f32 - halfn).abs()) / halfn,
            _ => 0.0,
        };
        let wave = ((d * 32.0 + phase) * 0.5).sin() * 0.5 + 0.5;
        let k = if g.flags & 0x4000 != 0 { wave } else { 1.0 };
        let lift = if g.flags & 0x2000 != 0 { 0.5 * wave } else { 0.0 };
        let alpha = (1.0 - d).max(0.0) * colour[3] * k * fade;
        ShellVertex {
            position: [wx, wy, ground(wx, wy).unwrap_or(at[2]) + g.lift + lift],
            uv: [(j as f32 + shift) / (n - 1) as f32 * su + ou, (i as f32 + shift) / (n - 1) as f32 * sv + ov],
            colour: [colour[0], colour[1], colour[2], alpha.clamp(0.0, 1.0)],
        }
    };
    let mut vertices = Vec::with_capacity(((n - 1) * (n - 1) * 6) as usize);
    for i in 0..n - 1 {
        let mut strip = Vec::with_capacity((2 * n) as usize);
        for j in 0..n {
            strip.push(point(i, j));
            strip.push(point(i + 1, j));
        }
        vertices.extend(strip_triangles(&strip));
    }
    vec![Shell { sprite: g.material.max(0) as u16, additive: g.flags & 0x200 != 0 && g.flags & 0x400 == 0, vertices }]
}

/// `GfxControlSpiral2_t`'s ribbons `t` seconds in about `at` (world, Z up), as FUN_10111fdb makes its `GfxVisualSpiral2`s,
/// FUN_10111c40 runs them and `build` (displaysystem `gfxspiral2.rs`) draws them: ribbon k from the angle `k 6.28 / ribbons`
/// past the first (999: a random one), `segments` steps along it at the fraction `s` of the way, each at the angle on by
/// `turn s` and the radius (the radius curve at the fraction of the duration) out, the band `±word 13` about the height
/// `rise s`; all turned about the up axis by the spin (its rate and acceleration run over the time); coloured by the colour
/// curve, its alpha times (flag 0x400) `(sin(pulse × fraction + 4 × angle) + 1) / 2` and faded in over `fade_in` of the
/// ribbon and out over its last `fade_out`; the texture `word 17 × s` along it; added with 0x200. The radius, the rise
/// (word 14) and the turn (word 16) times the body's torso scale `scale` ([`torso_scale`]: FUN_1011230d sets +0x80, which
/// FUN_10111fdb multiplies words 14 and 16 by and FUN_10111c40 the radius curve).
pub fn spiral2_shells(s: &mao_formats::gfx::Spiral2, at: [f32; 3], t: f32, scale: f32) -> Vec<Shell> {
    if t < 0.0 || (s.duration > 0.0 && t >= s.duration) {
        return Vec::new();
    }
    let f = if s.duration > 0.0 { t / s.duration } else { 0.0 };
    let colour = mao_formats::gfx::key_colour(&s.colours, f);
    let radius = mao_formats::gfx::key_curve(&s.radii, f) * scale;
    let (rise, turn) = (s.rise * scale, s.turn * scale);
    let spin = s.spin.0 * t + 0.5 * s.spin.1 * t * t;
    let first = if s.angle == 999.0 { hash(0x3033, 1) * 6.28 } else { s.angle };
    let base = shell_colour(colour);
    let n = s.segments.max(1);
    let mut out = Vec::new();
    for k in 0..s.ribbons.max(0) {
        let start = k as f32 * 6.28 / s.ribbons as f32 + first;
        let mut strip = Vec::new();
        for j in 0..n {
            let along = j as f32 / n as f32;
            let angle = start + turn / n as f32 * j as f32;
            let pulse = if s.flags & 0x400 != 0 { ((s.pulse * f + angle * 4.0).sin() + 1.0) * 0.5 } else { 1.0 };
            let mut fade = 1.0;
            if s.fade_in != 0.0 && s.fade_in > along {
                fade = along / s.fade_in;
            }
            if s.fade_out != 0.0 && 1.0 - s.fade_out < along {
                fade = 1.0 - (along - (1.0 - s.fade_out)) / s.fade_out;
            }
            let colour = [base[0], base[1], base[2], (base[3] * pulse * fade).clamp(0.0, 1.0)];
            // (the original's x sin, z cos about its y, turned by the spin; the client's y is its z)
            let a = angle + spin;
            let (x, y) = (a.sin() * radius, a.cos() * radius);
            let h = rise * along;
            strip.push(ShellVertex { position: [at[0] + x, at[1] + y, at[2] + h + s.band], uv: [s.texture * along, 0.0], colour });
            strip.push(ShellVertex { position: [at[0] + x, at[1] + y, at[2] + h - s.band], uv: [s.texture * along, 1.0], colour });
        }
        out.push(Shell { sprite: s.material.max(0) as u16, additive: s.flags & 0x200 != 0, vertices: strip_triangles(&strip) });
    }
    out
}

/// `_GfxControlSkyFlash_t`'s cones `t` seconds in about `at` (world, Z up), as FUN_100ef141 sets them each frame: within a
/// cycle (`fmod(t, rise + fall)`), the radii below and above grown by words 22–23 over it, cone k widened by k steps; while
/// rising (the fraction `u` of the rise) the colours from the start's to the middle's and, with flag 0x400, the bottom radius
/// from the top's to its own and the cone `u` of its height long; while falling from the middle's to the end's. The cones hang
/// from the height down to the point (flag 0x8000: they stand on it, on the ground with 0x4000), turned `k 6.28 / cones` with
/// flag 0x2000, added with 0x200. A negative word 18 is that many times the body's torso radius `torso` (FUN_100ef80f:
/// `GetTorsoSphereRadi`, 1 without a CAT mesh). Not: following the
/// point (the client always does), the cones' texture extents read as floats.
pub fn skyflash_shells(s: &mao_formats::gfx::SkyFlash, at: [f32; 3], t: f32, ground: &dyn Fn(f32, f32) -> Option<f32>, torso: f32) -> Vec<Shell> {
    let period = s.rise + s.fall;
    if t < 0.0 || period <= 0.0 || t >= s.length() {
        return Vec::new();
    }
    let c = t.rem_euclid(period);
    let mut below = s.growth.0 * (c / period) + if s.radii.0 < 0.0 { -s.radii.0 * torso } else { s.radii.0 };
    let above = s.growth.1 * (c / period) + s.radii.1;
    let (mut step_below, step_above) = s.steps;
    let mut height = s.height;
    let mix = |a: u32, b: u32, u: f32| mao_formats::gfx::key_colour(&[(0.0, a), (1.0, b)], u);
    let (cb, ca) = if c < s.rise {
        let u = c / s.rise.max(1e-6);
        if s.flags & 0x400 != 0 {
            below = above * (1.0 - u) + u * below;
            step_below = step_above * (1.0 - u) + u * step_below;
            height *= u;
        }
        (mix(s.colours[0].0, s.colours[1].0, u), mix(s.colours[0].1, s.colours[1].1, u))
    } else {
        let u = (c - s.rise) / s.fall.max(1e-6);
        (mix(s.colours[1].0, s.colours[2].0, u), mix(s.colours[1].1, s.colours[2].1, u))
    };
    let mut foot = at;
    if s.flags & 0x4000 != 0 {
        foot[2] = ground(at[0], at[1]).unwrap_or(at[2]);
    }
    if s.flags & 0x8000 == 0 {
        // (hung from the height: the top stays there as the cone lengthens)
        foot[2] += s.height - height;
    }
    let colours = (shell_colour(cb), shell_colour(ca));
    let mut out = Vec::new();
    for k in 0..s.cones {
        let turn = if s.flags & 0x2000 != 0 { k as f32 * 6.28 / s.cones as f32 } else { 0.0 };
        let vertices = cone_vertices(foot, s.segments, below + k as f32 * step_below, above + k as f32 * step_above, height, turn, colours, s.texture, s.flags & 0x100 != 0);
        out.push(Shell { sprite: s.material.max(0) as u16, additive: s.flags & 0x200 != 0, vertices });
    }
    out
}


/// What a [`CrazyCone`]'s tracks have made of its values `t` seconds in (FUN_100d6dcc's run, which moves each value by its
/// track's speed and the speed by its acceleration a frame at a time, taken here as `v t + a t² / 2` over the track):
/// the track it is in and the time into it, the texture extents, the top and base heights, the radii above and below, the
/// spin angle and the colours above and below; none once the tracks have run out.
struct ConeState {
    track: usize,
    into: f32,
    texture: (f32, f32),
    heights: (f32, f32),
    radii: (f32, f32),
    angle: f32,
    colours: (u32, u32),
}

fn crazycone_state(c: &mao_formats::gfx::CrazyCone, t: f32) -> Option<ConeState> {
    let mut texture = c.texture;
    let mut heights = c.heights;
    let mut radii = c.radii;
    let mut left = t;
    for (k, track) in c.tracks.iter().enumerate() {
        let d = track.duration.max(0.0);
        let into = if left >= d && k + 1 < c.tracks.len() { d } else { left.min(d) };
        let run = |speed: f32, accel: f32| speed * into + 0.5 * accel * into * into;
        texture.0 += run(track.texture_speed.0, 0.0);
        texture.1 += run(track.texture_speed.1, 0.0);
        heights.0 += run(track.height_speed.0, track.height_accel.0);
        heights.1 += run(track.height_speed.1, track.height_accel.1);
        radii.0 += run(track.radius_speed.0, track.radius_accel.0);
        radii.1 += run(track.radius_speed.1, track.radius_accel.1);
        if left >= d && k + 1 < c.tracks.len() {
            left -= d;
            continue;
        }
        if left >= d {
            return None;
        }
        let u = if d > 0.0 { into / d } else { 1.0 };
        let mix = |a: u32, b: u32, f: f32| mao_formats::gfx::key_colour(&[(0.0, a), (1.0, b)], f.clamp(0.0, 1.0));
        let mut above = mix(track.colours.0 .0, track.colours.1 .0, u);
        let mut below = mix(track.colours.0 .1, track.colours.1 .1, u);
        // (the pulses: each rises to the pulse colours, fades back and holds, the last one's fade drawn out)
        if track.pulses > 0 && into > track.pulse_start {
            let mut p = into - track.pulse_start;
            let mut index = 0;
            let mut fade = track.pulse_fade;
            while index < track.pulses && p > track.pulse_hold + fade {
                p -= track.pulse_hold + fade;
                index += 1;
                if index == track.pulses - 1 {
                    fade += track.pulse_extra;
                }
            }
            if index < track.pulses {
                if p < track.pulse_rise {
                    let f = p / track.pulse_rise.max(1e-6);
                    above = mix(above, track.pulse_colours.0, f);
                    below = mix(below, track.pulse_colours.1, f);
                } else if p < fade {
                    let f = (p - track.pulse_rise) / (fade - track.pulse_rise).max(1e-6);
                    above = mix(track.pulse_colours.0, above, f);
                    below = mix(track.pulse_colours.1, below, f);
                }
            }
        }
        let angle = into * (track.spin + track.spin_accel * into);
        return Some(ConeState { track: k, into, texture, heights, radii, angle, colours: (above, below) });
    }
    None
}

/// `_GfxControlCrazyCone_t`'s cones `t` seconds in about `at` (world, Z up; see [`mao_formats::gfx::CrazyCone`]): cone k is
/// k steps wider above and below, turned the spin angle plus k shares of a turn, standing on the base height over the point
/// (on the ground with flag 0x800) and as tall as the top height over the base; the texture's offsets are not drawn.
pub fn crazycone_shells(c: &mao_formats::gfx::CrazyCone, at: [f32; 3], t: f32, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Vec<Shell> {
    if t < 0.0 || c.cones == 0 {
        return Vec::new();
    }
    let Some(s) = crazycone_state(c, t) else { return Vec::new() };
    let _ = (s.track, s.into);
    let mut foot = at;
    if c.flags & 0x800 != 0 {
        foot[2] = ground(at[0], at[1]).unwrap_or(at[2]);
    }
    foot[2] += s.heights.1;
    let height = s.heights.0 - s.heights.1;
    let colours = (shell_colour(s.colours.1), shell_colour(s.colours.0));
    (0..c.cones)
        .map(|k| {
            let turn = s.angle + k as f32 * std::f32::consts::TAU / c.cones as f32;
            let vertices = cone_vertices(foot, c.segments, s.radii.1 + k as f32 * c.steps.1, s.radii.0 + k as f32 * c.steps.0, height, turn, colours, s.texture, c.flags & 0x100 != 0);
            // (the cone adds its colours with the visual's first flag unless its own byte says to blend: `GfxVisualCone`'s draw)
            Shell { sprite: c.material.max(0) as u16, additive: c.flags & 0x200 != 0 && c.flags & 0x1000 == 0, vertices }
        })
        .collect()
}

/// The vein's spline (displaysystem `gfxvein.rs`, FUN_10004145): the shape's numbers.
const VEIN_SHAPE: [f64; 12] = [1.0, 0.4, 0.3, 1.3, 0.3, 1.9, 1.7, 2.1, 1.3, 3.1, 2.7, 0.99999994];

/// FUN_100041ff: the Cox-de Boor basis `N(i, k)` at `t` over `knots`.
fn vein_basis(i: i32, k: i32, knots: &[i32], t: f64) -> f64 {
    let n = |j: i32| knots[j as usize];
    if k == 1 {
        return if (n(i) as f64) <= t && (n(i + 1) as f64) > t { 1.0 } else { 0.0 };
    }
    let (first, last) = (n(i + k - 1) == n(i), n(i + k) == n(i + 1));
    if first && last {
        return 0.0;
    }
    let right = || vein_basis(i + 1, k - 1, knots, t) * ((n(i + k) as f64 - t) / (n(i + k) - n(i + 1)) as f64);
    let left = || vein_basis(i, k - 1, knots, t) * ((t - n(i) as f64) / (n(i + k - 1) - n(i)) as f64);
    if first {
        right()
    } else if last {
        left()
    } else {
        left() + right()
    }
}

/// The vein's cross-section at the time `t` (FUN_10004484, then FUN_100043c3): nine control points circling at their own
/// rates (the last three the first three again), and `count` points along the clamped uniform B-spline of order 4 through
/// them, the last the last control point.
pub fn vein_spline(t: f32, count: usize) -> Vec<[f64; 2]> {
    let c = VEIN_SHAPE;
    let t = t as f64;
    let swell = |a: f64| (a.sin() * 0.5 + 0.5) * c[11] + c[2];
    let (half, q) = (0.5 * c[0], c[0] * 0.8660249710083008);
    let r1 = swell(c[8] * t);
    let r3 = swell(c[10] * t);
    let mut p = [
        [(c[5] * t).sin() * c[1] + c[0], (c[5] * t).cos() * c[1]],
        [r1 * 0.5, r1 * 0.8660249710083008],
        [(c[6] * t).sin() * c[1] - half, (c[6] * t).cos() * c[1] + q],
        [-swell(c[9] * t), 0.0],
        [(c[7] * t).sin() * c[1] - half, (c[7] * t).cos() * c[1] - q],
        [0.5 * r3, r3 * -0.8660249710083008],
        [0.0; 2],
        [0.0; 2],
        [0.0; 2],
    ];
    (p[6], p[7], p[8]) = (p[0], p[1], p[2]);
    let (last, order) = (8i32, 4i32);
    let knots: Vec<i32> = (0..=last + order).map(|j| if j < order { 0 } else if j <= last { j - order + 1 } else { last - order + 2 }).collect();
    if count < 2 {
        return vec![p[last as usize]; count];
    }
    let step = (last - order + 2) as f64 / (count - 1) as f64;
    let mut out = Vec::with_capacity(count);
    let mut u = 0.0f64;
    for _ in 0..count - 1 {
        let mut point = [0.0f64; 2];
        for i in 0..=last {
            let w = vein_basis(i, order, &knots, u);
            point[0] += p[i as usize][0] * w;
            point[1] += p[i as usize][1] * w;
        }
        out.push(point);
        u += step;
    }
    out.push(p[last as usize]);
    out
}

/// `GfxVisualVein::SetHeight(h)`: the strands' heights, the first at 0, the next at `h`, each step on 1.3 times the last.
pub fn vein_heights(h: f32, strands: usize) -> Vec<f32> {
    let mut heights = vec![0.0f32; strands + 1];
    let (mut v, mut step) = (h, h);
    for height in heights.iter_mut().skip(1) {
        *height = v;
        step *= 1.2999999523162842;
        v += step;
    }
    heights
}

/// The vein's gradients (FUN_1002db0e and FUN_1002dc61): for each of the `strands + 1` levels, from `bottom` at level 0
/// towards `top` (level k at k over strands + 1), the colour's channels (truncated) and its alpha (0 to 255, not truncated).
fn vein_gradient(bottom: u32, top: u32, strands: usize) -> Vec<([f32; 3], f32)> {
    let n = (strands + 1) as f32;
    let byte = |c: u32, shift: u32| ((c >> shift) & 0xff) as f32;
    (0..=strands)
        .map(|k| {
            let f = k as f32 / n;
            let g = 1.0 - f;
            let mix = |shift: u32| byte(bottom, shift) * g + byte(top, shift) * f;
            ([mix(16).trunc(), mix(8).trunc(), mix(0).trunc()], mix(24))
        })
        .collect()
}

/// `_GfxControlVein_t`'s strands (kind 3014) `t` seconds in at `at` (world, Z up), seen from `eye` looking along `look`, as
/// FUN_10102c87 runs its `GfxVisualVein` and that draws it (displaysystem `gfxvein.rs`: FUN_1002def9 the strands,
/// FUN_1002d79f the second pass, FUN_1002e6d1 the draw). Nothing once its time (words 11 and 12) is spent, or past its
/// duration. Each frame the run sets the heights (word 17, `SetHeight`), the widths at the bottom and the top (words 18 and
/// 19) and the texture's offsets (the age along, three times the age back across). The strands' cross-section is the spline
/// at the time for the first level and a fifth of a second earlier a level for the rest, scaled by the width at the level
/// and by `ln(d / 36.79)` past 100 units from the eye (the heights too), swayed (flag 0x10000) by `(sin a + 0.3 sin b, cos a
/// + 0.3 cos b)` times the bottom width, the sway (word 20) × 0.03, the height and `1 − level / strands`, with `a = 0.07 h +
/// 3.1 t` and `b = 0.13 h + 2.7 t`; each point's alpha is the square of how squarely its cross-section point lies along the
/// view across (the first level's none), times the first gradient's alpha (word 25's at the bottom towards word 24's), its
/// colour the first gradient's. Drawn twice: then turned about the up axis by the time and shrunk by 0.7 twice, coloured by
/// the second gradient (word 27's towards word 26's). Added (flag 0x200 without 0x8000) or blended by alpha. The locator's
/// following (0x1000) and the ground (0x4000) are not played: the client places the vein once.
///
/// Two things are not as the original's (2026-11-23, the Whom-Pah pillars' beam, template 96003, against the user's shot
/// `scrn0088`). The gradients' colours are colours as shown, and the original adds the strands, which lie over one
/// another, as those numbers; the renderer's shells add light, and the numbers are handed over as they are. Handed over
/// as light instead (sRGB's curve) the beam's hue came nearer the original's and the beam darker by a fifth, no nearer
/// overall, so that was not kept: the mending is the shells added as shown colours, in the renderer. And the original
/// leaves the device's fog on for the vein (its states are `gfxbparticle.rs`'s `states(this, false)`: the fog's state is
/// not named), so Direct3D mixes the fog's colour into what each strand adds, by its depth; here nothing is.
pub fn vein_shells(v: &mao_formats::gfx::Vein, at: [f32; 3], t: f32, eye: [f32; 3], look: [f32; 3]) -> Vec<Shell> {
    if t < 0.0 || t >= v.life || (v.duration > 0.0 && t > v.duration) || v.strands < 1 || v.segments < 1 {
        return Vec::new();
    }
    let (count, segments) = (v.strands as usize, v.segments as usize);
    // (the spline's points: 1.2 times the segments, from a tenth of them on)
    let points = (segments as f32 * 1.2000000476837158) as usize;
    let mut offset = (segments as f32 * 0.10000000149011612) as usize;
    if offset + segments > points {
        offset = points - segments;
    }
    let heights = vein_heights(v.height, count);
    let first = vein_gradient(v.colours[1], v.colours[0], count);
    let second = vein_gradient(v.colours[3], v.colours[2], count);
    let d = ((at[0] - eye[0]).powi(2) + (at[1] - eye[1]).powi(2) + (at[2] - eye[2]).powi(2)).sqrt();
    let fade = if d > 100.0 { (d / 36.787944117).ln() } else { 1.0 };
    // The view across (FUN_1002def9: the world's -z through the view without its translation, flattened, normalised, its x
    // turned round): in the game's axes (Y up) the view's third row is (right.z, up.z, look.z), right being up × look.
    let look = [look[0], look[2], look[1]];
    let length = (look[0] * look[0] + look[1] * look[1] + look[2] * look[2]).sqrt().max(1e-9);
    let look = look.map(|c| c / length);
    let level = look[0].hypot(look[2]);
    let right_z = if level > 0.0 { -look[0] / level } else { 0.0 };
    let mut r = [-right_z, -look[2]];
    if r[0] == 0.0 {
        r[0] = 1.0;
    } else {
        let n = r[0].hypot(r[1]);
        r = [r[0] / n, r[1] / n];
    }
    r[0] = -r[0];
    // (each level's sway; none unless the strands sway)
    let mut sway = vec![[0.0f32; 2]; count + 1];
    if v.flags & 0x10000 != 0 {
        for (k, s) in sway.iter_mut().enumerate() {
            let h = heights[k];
            let a = h * 0.07 + t * 3.1;
            let b = h * 0.13 + t * 2.7;
            let w = (1.0 - k as f32 / count as f32) * (v.sway * 0.03);
            let scale = v.widths.0 * w * h;
            *s = [(a.sin() + b.sin() * 0.3) * scale, (a.cos() + b.cos() * 0.3) * scale];
        }
    }
    // (each level's points, index 0 the last again; the first level's alphas all 0)
    let row = segments + 1;
    let mut px = vec![[0.0f32; 2]; (count + 1) * row];
    let mut pa = vec![0.0f32; (count + 1) * row];
    let mut kept = [0.0f32; 2];
    for s in 0..=count {
        let spline = vein_spline(t - s as f32 * 0.20000000298023224, points);
        let base = s * row;
        for j in 1..=segments {
            // (`GetPoint` leaves the last point where the index is past the end)
            if let Some(p) = spline.get(offset + j) {
                kept = [p[0] as f32, p[1] as f32];
            }
            px[base + j] = kept;
            if s > 0 {
                let d = (r[1] * kept[1] + kept[0] * r[0]).abs().min(1.0);
                pa[base + j] = d * d;
            }
        }
        px[base] = px[base + segments];
        pa[base] = pa[base + segments];
    }
    let (u0, v0) = (t, t * -3.0);
    let turned = v.flags & 0x100 != 0;
    let step = if turned { v.along } else { v.across } / segments as f32;
    // (the strands' vertices in the vein's own frame, Y up: each level's points to the next level's)
    let mut strips: Vec<Vec<([f32; 3], [f32; 2], usize, f32)>> = Vec::with_capacity(count);
    for s in 0..count {
        let (f0, f1) = (s as f32 / count as f32, (s + 1) as f32 / count as f32);
        let w0 = ((1.0 - f0) * v.widths.0 + f0 * v.widths.1) * fade;
        let w1 = ((1.0 - f1) * v.widths.0 + f1 * v.widths.1) * fade;
        let (base, next) = (s * row, (s + 1) * row);
        let mut strip = Vec::with_capacity(2 * row);
        for j in 0..=segments {
            let off = step * j as f32;
            let (uva, uvb) = if turned { ([u0, v0 + off], [u0 + v.across, v0 + off]) } else { ([u0 + off, s as f32 * v.along + v0], [u0 + off, v.along * (s + 1) as f32 + v0]) };
            let a = [px[base + j][0] * w0 + sway[s][0], heights[s] * fade, px[base + j][1] * w0 + sway[s][1]];
            let b = [px[next + j][0] * w1 + sway[s + 1][0], heights[s + 1] * fade, px[next + j][1] * w1 + sway[s + 1][1]];
            strip.push((a, uva, s, (first[s].1 * pa[base + j]).trunc()));
            strip.push((b, uvb, s + 1, (pa[next + j] * first[s + 1].1).trunc()));
        }
        strips.push(strip);
    }
    let (sin, cos) = t.sin_cos();
    let mut vertices = Vec::new();
    for pass in 0..2 {
        for strip in &strips {
            let shell: Vec<ShellVertex> = strip
                .iter()
                .map(|&(p, uv, level, alpha)| {
                    let (p, rgb) = if pass == 0 {
                        (p, first[level].0)
                    } else {
                        let (a, b) = (p[0] * 0.7, p[2] * 0.7);
                        ([(a * sin - b * cos) * 0.7, p[1], (a * cos + b * sin) * 0.7], second[level].0)
                    };
                    // (the game's Y up is the world's Z)
                    ShellVertex { position: [at[0] + p[0], at[1] + p[2], at[2] + p[1]], uv, colour: [rgb[0] / 255.0, rgb[1] / 255.0, rgb[2] / 255.0, alpha / 255.0] }
                })
                .collect();
            vertices.extend(strip_triangles(&shell));
        }
    }
    vec![Shell { sprite: v.material.max(0) as u16, additive: v.flags & 0x200 != 0 && v.flags & 0x8000 == 0, vertices }]
}

/// The shells of an effect made alone at a place `at` (world, Z up) `t` seconds in, seen from `eye` looking along `look`: a
/// vein's strands, or those of a bundle's parts.
pub fn placed_shells(v: &Visual, at: [f32; 3], t: f32, eye: [f32; 3], look: [f32; 3]) -> Vec<Shell> {
    match v {
        Visual::Vein(vein) => vein_shells(vein, at, t, eye, look),
        Visual::Meta(children) => children.iter().flat_map(|c| placed_shells(c, at, t, eye, look)).collect(),
        _ => Vec::new(),
    }
}

/// The trails a visual runs (kind 3019): itself, or a bundle's parts'.
pub fn visual_trail_parts(v: &Visual) -> Vec<&mao_formats::gfx::Trail> {
    match v {
        Visual::Trail(t) => vec![t],
        Visual::Meta(children) => children.iter().flat_map(visual_trail_parts).collect(),
        _ => Vec::new(),
    }
}

/// How many samples `GfxVisualTrail`'s rings hold (`RING`).
const TRAIL_RING: u32 = 1000;

/// The samples `GfxVisualTrail` keeps (displaysystem `gfxtrail.rs`: `Init` and FUN_1002b486's sampling): rings of 1000
/// places (world, Z up), orientations (the frame's x and z rows, world) and times, each sample's length from the one before,
/// how many were taken, the last one's time and the trail's whole length.
#[derive(Clone, Debug)]
pub struct TrailRing {
    points: Vec<[f32; 3]>,
    orientations: Vec<[[f32; 3]; 2]>,
    times: Vec<f32>,
    segments: Vec<f32>,
    taken: u32,
    last: f32,
    length: f32,
}

impl TrailRing {
    /// `Init(samples, ...)`: nothing taken; the first `samples` places (1, 1, 1), the orientations the identity's.
    pub fn new(samples: usize) -> TrailRing {
        let mut points = vec![[0.0f32; 3]; TRAIL_RING as usize];
        for p in points.iter_mut().take(samples) {
            *p = [1.0; 3];
        }
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        TrailRing { points, orientations: vec![identity; TRAIL_RING as usize], times: vec![0.0; TRAIL_RING as usize], segments: vec![0.0; TRAIL_RING as usize], taken: 0, last: 0.0, length: 0.0 }
    }

    fn point(&self, k: u32) -> [f32; 3] {
        self.points[(k % TRAIL_RING) as usize]
    }

    fn segment(&self, k: u32) -> f32 {
        self.segments[(k % TRAIL_RING) as usize]
    }

    /// The sampling: a twentieth of a second after the last sample, the place `at`, the orientation and the time `now` put
    /// in the rings, the length from the sample before added to the trail's.
    pub fn sample(&mut self, at: [f32; 3], orientation: [[f32; 3]; 2], now: f32) {
        if !(self.last + 0.05 < now) {
            return;
        }
        let n = self.taken;
        self.last = now;
        let k = (n % TRAIL_RING) as usize;
        self.points[k] = at;
        self.orientations[k] = orientation;
        self.times[k] = now;
        if n != 0 {
            let p = self.point(n.wrapping_sub(1));
            self.segments[k] = ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2) + (p[2] - at[2]).powi(2)).sqrt();
            self.length += self.segments[k];
        } else {
            self.segments[0] = 0.0;
        }
        self.taken = n.wrapping_add(1);
    }
}

/// The walk back along a trail's samples (FUN_1002b486): from sample `j`, the place one spacing on each step.
struct TrailWalk {
    j: u32,
    /// What is left of the current segment.
    left: f32,
    /// How far into the current segment.
    into: f32,
    /// The length walked since the last place.
    walked: f32,
}

impl TrailWalk {
    /// The next place: between samples `a` (later) and `a − 1` at the fractions `f` (of the earlier) and `g`, or the first
    /// sample (none).
    fn step(&mut self, ring: &TrailRing, spacing: f32) -> Option<(u32, f32, f32)> {
        let mut a = self.j;
        let mut sum = ring.segment(a) * self.left + self.walked;
        if !(spacing < sum) {
            self.left = 1.0;
            self.into = 0.0;
            loop {
                self.j = self.j.wrapping_sub(1);
                self.walked = sum;
                if self.j < 1 {
                    return None;
                }
                a = self.j;
                sum = ring.segment(a) + self.walked;
                if spacing < sum {
                    break;
                }
            }
        }
        let f = (spacing - self.walked) / ring.segment(a) + self.into;
        self.into = f;
        self.left = 1.0 - f;
        self.walked = 0.0;
        Some((a, f, self.left))
    }
}

/// `_GfxControlTrail_t`'s ribbons (kind 3019) for a point now at `at` (world, Z up) and `ring` its samples, `now` seconds
/// into its visual's life, seen along `look` (the view's forward, world), as FUN_1002b486 draws `GfxVisualTrail` (Init
/// with 50 samples, the template's colour, width, life and texture length; the spacing 2.5): each ribbon from the point
/// back along the samples, a pair of corners each spacing on (at most 50), their alpha the colour's times what is left of
/// their sample's life (the walk stops at the first spent one; the point's own pair has none), the texture's `u` from
/// `(|last sample| + the trail's length) / texture` down by `2.5 / texture` a step, `v` 0 and 1 across. Mode 0 one ribbon
/// half the width either side along the view's up, or, once more than ten samples are taken and the tenth back lies more
/// than 0.1 away, across that stretch and the view's forward; it narrows by 0.97 a step. Mode 1 four, from the samples'
/// orientations (mixed between samples): half the width along their z, along their x, and 0.35 of it along the two
/// diagonals. Added.
pub fn trail_shells(t: &mao_formats::gfx::Trail, ring: &TrailRing, at: [f32; 3], now: f32, look: [f32; 3]) -> Vec<Shell> {
    const SAMPLES: usize = 50;
    const SPACING: f32 = 2.5;
    let n = ring.taken;
    let last = if n != 0 { n - 1 } else { n };
    let du = -SPACING / t.texture;
    let length = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    let u0 = (length(ring.point(last)) + ring.length) / t.texture;
    let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
    let add = |a: [f32; 3], b: [f32; 3]| [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
    let scale = |a: [f32; 3], k: f32| a.map(|c| c * k);
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let lerp = |a: [f32; 3], b: [f32; 3], f: f32, g: f32| add(scale(a, g), scale(b, f));
    let rgb = t.colour & 0xff_ffff;
    let faded = |k: f32| (((t.colour & 0xff00_0000) as f64 * k as f64) as u64 as u32) & 0xff00_0000 | rgb;
    let vertex = |p: [f32; 3], c: u32, u: f32, v: f32| ShellVertex { position: p, uv: [u, v], colour: shell_colour(c) };
    let born = |a: u32, f: f32, g: f32| ring.times[((a - 1) % TRAIL_RING) as usize] * f + ring.times[(a % TRAIL_RING) as usize] * g;
    let half = t.width * 0.5;
    let ribbons: Vec<u32> = if t.mode == 0 { vec![4] } else if t.mode == 1 { vec![0, 1, 2, 3] } else { Vec::new() };
    let mut vertices = Vec::new();
    for q in ribbons {
        // (mode 1's ribbon `q` across a place: from the sample's x and z rows)
        let ribbon = |x: [f32; 3], z: [f32; 3], side: [f32; 3]| match q {
            0 => scale(z, half),
            1 => scale(x, half),
            2 | 3 => {
                let mut v = if q == 2 { add(x, z) } else { sub(x, z) };
                let l = length(v);
                if l != 0.0 {
                    v = scale(v, 1.0 / l);
                }
                scale(v, t.width * 0.3499999940395355)
            }
            _ => side,
        };
        let o = ring.orientations[(last % TRAIL_RING) as usize];
        let (mut x, mut z) = (o[0], o[1]);
        let mut side = if q == 4 {
            // (the view's up, world; across the stretch and the view's forward once there is one. The game's cross product
            // is the world's turned round, its axes being the world's mirrored)
            let f = scale(look, 1.0 / length(look).max(1e-9));
            let s = cross(f, [0.0, 0.0, 1.0]);
            let s = scale(s, 1.0 / length(s).max(1e-9));
            let mut side = scale(cross(s, f), half);
            if last > 10 {
                let d = sub(ring.point(last - 10), at);
                if length(d) > 0.1 {
                    let c = cross(f, d);
                    side = scale(c, t.width / length(c) * 0.5);
                }
            }
            side
        } else {
            ribbon(x, z, [0.0; 3])
        };
        let mut strip = vec![vertex(add(at, side), rgb, u0, 0.0), vertex(sub(at, side), rgb, u0, 1.0)];
        let mut walk = TrailWalk { j: last, left: 1.0, into: 0.0, walked: 0.0 };
        let (mut u, mut alive) = (u0, true);
        for _ in 0..SAMPLES {
            if !alive || walk.j < 2 {
                break;
            }
            let (p, when) = match walk.step(ring, SPACING) {
                Some((a, f, g)) => {
                    let (oa, ob) = (ring.orientations[(a % TRAIL_RING) as usize], ring.orientations[((a - 1) % TRAIL_RING) as usize]);
                    x = lerp(oa[0], ob[0], f, g);
                    z = lerp(oa[1], ob[1], f, g);
                    (lerp(ring.point(a), ring.point(a - 1), f, g), born(a, f, g))
                }
                None => (ring.point(0), ring.times[0]),
            };
            let mut k = 1.0 - (now - when) / t.life;
            if 0.0 > k {
                k = 0.0;
                alive = false;
            }
            u += du;
            if q != 4 {
                side = ribbon(x, z, side);
            }
            strip.push(vertex(add(p, side), faded(k), u, 0.0));
            strip.push(vertex(sub(p, side), faded(k), u, 1.0));
            side = scale(side, 0.97);
        }
        if strip.len() >= 4 {
            vertices.extend(strip_triangles(&strip));
        }
    }
    if vertices.is_empty() {
        return Vec::new();
    }
    vec![Shell { sprite: t.material.max(0) as u16, additive: true, vertices }]
}

/// A triangle strip's vertices as a list of triangles.
fn strip_triangles(strip: &[ShellVertex]) -> Vec<ShellVertex> {
    let mut out = Vec::with_capacity(strip.len().saturating_sub(2) * 3);
    for k in 2..strip.len() {
        out.extend([strip[k - 2], strip[k - 1], strip[k]]);
    }
    out
}

/// The shells a visual lays round a point `t` seconds in (world, Z up): a shock wave's rings and cones, or (a scatter) its
/// copies'. On no body: the torso scale 1 ([`visual_ground_shells_on`]).
pub fn visual_ground_shells(v: &Visual, feet: [f32; 3], t: f32, ground: &dyn Fn(f32, f32) -> Option<f32>) -> Vec<Shell> {
    visual_ground_shells_on(v, feet, t, ground, None)
}

/// The name of the torso sphere among a body's frames (`Characters::frames`, the caster's attractors): not a mesh
/// attractor but the CAT mesh's own frame with the sphere its packed word holds (`CatMesh::torso_sphere`): its first axis
/// of unit length (so, taken through the body's scale with the attractors, its length is the body's scale), its second
/// axis the radius long and its translation the centre.
pub const TORSO_SPHERE: &str = "(torso sphere)";

/// The frame [`TORSO_SPHERE`] names for a CAT mesh, in the mesh's own space (Y up).
pub fn torso_frame(mesh: &mao_formats::catmesh::CatMesh) -> (String, mao_formats::model::Matrix) {
    let (r, c) = mesh.torso_sphere();
    (TORSO_SPHERE.to_string(), [1.0, 0.0, 0.0, 0.0, 0.0, r, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, c[0], c[1], c[2], 1.0])
}

/// The body's scale and its torso radius times it, from the [`TORSO_SPHERE`] among its frames: the first axis's length,
/// and the second's (its sign that of the radius: against the third axis crossed with the first).
pub fn torso_lengths(frames: &[(String, mao_formats::model::Matrix)]) -> Option<(f32, f32)> {
    let (_, m) = frames.iter().find(|(name, _)| name == TORSO_SPHERE)?;
    let row = |i: usize| [m[4 * i], m[4 * i + 1], m[4 * i + 2]];
    let length = |r: [f32; 3]| (r[0] * r[0] + r[1] * r[1] + r[2] * r[2]).sqrt();
    let (a, b, c) = (row(0), row(1), row(2));
    let cross = [c[1] * a[2] - c[2] * a[1], c[2] * a[0] - c[0] * a[2], c[0] * a[1] - c[1] * a[0]];
    let sign = if b[0] * cross[0] + b[1] * cross[1] + b[2] * cross[2] < 0.0 { -1.0 } else { 1.0 };
    Some((length(a), sign * length(b)))
}

/// The scale of the frame a body's dynel stands in (the CAT mesh's frame scale, `n3VisualDynel_t::SetBodyScale`), from
/// its frames; 1 without a torso sphere.
pub fn body_scale(frames: &[(String, mao_formats::model::Matrix)]) -> f32 {
    torso_lengths(frames).map_or(1.0, |(k, _)| k)
}

/// The torso scale a Spiral2 takes on a body (FUN_1011230d): `GetTorsoSphereRadi` over 0.25075 (the radius of the usual
/// body's word, 0x05000500) times the CAT mesh's frame scale (the body's scale); 1 (FUN_101121e9's default) for a body
/// without one.
#[cfg(test)]
pub fn torso_scale(frames: &[(String, mao_formats::model::Matrix)]) -> f32 {
    torso_lengths(frames).map_or(1.0, |(_, r)| r / 0.25075000524520874)
}

/// [`visual_ground_shells`] on a body whose scale and torso radius times it are `body` ([`torso_lengths`]; none: a dynel
/// without a CAT mesh).
pub fn visual_ground_shells_on(v: &Visual, feet: [f32; 3], t: f32, ground: &dyn Fn(f32, f32) -> Option<f32>, body: Option<(f32, f32)>) -> Vec<Shell> {
    // (Spiral2's torso scale, FUN_1011230d: 1 without a mesh; SkyFlash's torso radius, FUN_100ef80f: without the body's scale,
    // 1 without a mesh)
    let torso = body.map_or(1.0, |(_, r)| r / 0.25075000524520874);
    let radius = body.map_or(1.0, |(k, r)| if k != 0.0 { r / k } else { 0.0 });
    match v {
        Visual::ShockWave(s) => shockwave_shells(s, feet, t, ground),
        Visual::TParticle2 { particles, length, head } => {
            let up = if particles.attach == 0 { 0.0 } else { anchor(particles.attach).0 };
            tparticle2_shells(particles, *length, head, [feet[0], feet[1], feet[2] + up], t)
        }
        Visual::Spiral2(s) => spiral2_shells(s, [feet[0], feet[1], feet[2] + if s.attach == 0 { 0.0 } else { anchor(s.attach).0 }], t, torso),
        Visual::GroundGrid(g) => groundgrid_shells(g, feet, t, ground),
        Visual::SkyFlash(s) => skyflash_shells(s, [feet[0], feet[1], feet[2] + if s.attach == 0 { 0.0 } else { anchor(s.attach).0 }], t, ground, radius),
        Visual::CrazyCone(c) => crazycone_shells(c, [feet[0], feet[1], feet[2] + if c.attach == 0 { 0.0 } else { anchor(c.attach).0 }], t, ground),
        Visual::TParticle(p) => tparticle_shells(p, [feet[0], feet[1], feet[2] + if p.attach == 0 { 0.0 } else { anchor(p.attach).0 }], t),
        Visual::Meta(children) => children.iter().filter(|c| t < pulse_timing(c).1).flat_map(|c| visual_ground_shells_on(c, feet, t, ground, body)).collect(),
        Visual::Delayed(child, start) => if t >= *start && t - start < pulse_timing(child).1 { visual_ground_shells_on(child, feet, t - start, ground, body) } else { Vec::new() },
        Visual::Scatter { child, children, looping } => {
            let life = pulse_timing(child).1.max(0.05);
            let round = children.iter().map(|c| c.0).fold(0.0, f32::max) + life;
            let t = if *looping { t.rem_euclid(round.max(0.05)) } else { t };
            children
                .iter()
                .filter(|(born, _)| t >= *born && t - born < life)
                .flat_map(|(born, at)| visual_ground_shells_on(child, [feet[0] + at[0], feet[1] + at[1], feet[2] + at[2]], t - born, ground, body))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The effect meshes a visual shows `t` seconds in for a dynel whose own frame is `at`: itself, or (a scatter) each copy alive
/// at its place, each with its locator: the dynel's frame for attach point 0, the frame `attractors` gives for the others
/// (`Locator::attractor` on the posed body; none, and the mesh is not shown, without one).
pub fn visual_meshes(v: &Visual, at: Locator, t: f32, attractors: &dyn Fn(i32) -> Option<Locator>) -> Vec<(EffectMesh, Locator, f32)> {
    match v {
        Visual::EffectMesh(m) if m.attach == 0 => vec![(m.clone(), at, t)],
        Visual::EffectMesh(m) => attractors(m.attach).map(|place| (m.clone(), place, t)).into_iter().collect(),
        Visual::Meta(children) => children.iter().filter(|c| t < pulse_timing(c).1).flat_map(|c| visual_meshes(c, at, t, attractors)).collect(),
        Visual::Delayed(child, start) => if t >= *start && t - start < pulse_timing(child).1 { visual_meshes(child, at, t - start, attractors) } else { Vec::new() },
        Visual::Scatter { child, children, looping } => {
            let life = pulse_timing(child).1.max(0.05);
            let round = children.iter().map(|c| c.0).fold(0.0, f32::max) + life;
            let t = if *looping { t.rem_euclid(round.max(0.05)) } else { t };
            children
                .iter()
                .filter(|(born, _)| t >= *born && t - born < life)
                .flat_map(|(born, by)| visual_meshes(child, at.shifted(*by), t - born, &|attach| attractors(attach).map(|l| l.shifted(*by))))
                .collect()
        }
        _ => Vec::new(),
    }
}

/// The locator's turn (FUN_10106be2 with `RotateAroundE0/1/2`, FUN_100d2b39 / FUN_100d2bfe / FUN_100d2cc1): from the identity,
/// each a pair of rows turned (`a' = c a + s b`, `b' = c b − s a`: E0 rows 1 and 2, E1 rows 2 and 0, E2 rows 0 and 1), E0 E1 E2
/// in order, or E2 E1 E0 with the locator's flag 4. Rows, for a row vector.
fn locator_turn(turn: [f32; 3], reversed: bool) -> [[f32; 3]; 3] {
    let mut m = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let mut rotate = |a: usize, b: usize, angle: f32| {
        let (s, c) = angle.sin_cos();
        let (ra, rb) = (m[a], m[b]);
        m[a] = [0, 1, 2].map(|k| c * ra[k] + s * rb[k]);
        m[b] = [0, 1, 2].map(|k| c * rb[k] - s * ra[k]);
    };
    let steps = [(1, 2, turn[0]), (2, 0, turn[1]), (0, 1, turn[2])];
    if reversed {
        steps.iter().rev().for_each(|&(a, b, x)| rotate(a, b, x));
    } else {
        steps.iter().for_each(|&(a, b, x)| rotate(a, b, x));
    }
    m
}

/// `GfxControlEffectMesh_t`'s mesh `t` seconds in (see `mao_formats::gfx::EffectMesh`), held by the locator `at` (the dynel's
/// feet and heading, or an attractor's frame on its body), seen from `camera`, as shells, as FUN_1010ce9c places its
/// `VisualMesh_t`: the position the locator's (its origin, plus its offset turned by its turn and the frame) plus the run's
/// offset in the world's axes (Y up: `FUN_10023b81` is a sum); the rotation the spin about the axis (up when it is zero,
/// FUN_1010d457) then the locator's turn and the frame, or with flag 0x400 the shortest arc taking up to the camera's direction
/// (FUN_100ad4f8: its half vector of up and the unnormalized direction); the scale the pose's, times the frame's (the body's)
/// with flag 0x200 (FUN_1010ce9c: `SetScale(body scale × scale)`, the frame's rotation taken without it); the opacity the
/// pose's, with flag 0x800 none within 5 of the camera and
/// `(d − 5) / 10` to 10. Each vertex of `model` (Y up, the mesh's own root transform kept) is put through that, white at the
/// opacity, its part's texture by `sheet` (its sheet number), added for the rendering effects 4–6 (`Transparent*DeltaState`:
/// source alpha onto the scene) and blended for the others (at the feet the locator carries the body's scale, so flag 0x200
/// grows the mesh there too: FUN_1010ce9c takes `GetBodyScale` whatever the locator). Not: the lighting of the plain effect
/// (0) and its depth writes, the vehicle flags (0x2000 / 0x4000: shown while the vehicle moves forward),
/// the mesh's own animation (0x1000) and its attractor effects (FUN_1010ca78).
pub fn effect_mesh_shells(m: &EffectMesh, model: &mao_formats::model::Model, sheet: &dyn Fn(u32, u32) -> u16, at: &Locator, camera: Option<[f32; 3]>, t: f32) -> Vec<Shell> {
    let Some(mut pose) = m.pose(t) else { return Vec::new() };
    if m.flags & 0x200 != 0 {
        pose.scale *= at.scale;
    }
    // (the server's frame, Y up)
    let to_server = |p: [f32; 3]| [p[0], p[2], p[1]];
    let turn = locator_turn(m.turn, m.flags & 4 != 0);
    let frame = at.axes;
    let by_heading = |q: [f32; 3]| [0, 1, 2].map(|j| q[0] * frame[0][j] + q[1] * frame[1][j] + q[2] * frame[2][j]);
    let by_turn = |q: [f32; 3]| [0, 1, 2].map(|j| q[0] * turn[0][j] + q[1] * turn[1][j] + q[2] * turn[2][j]);
    let base = to_server(at.origin);
    let located = by_heading(by_turn(m.place));
    let centre = [0, 1, 2].map(|k| base[k] + located[k] + pose.offset[k]);
    let mut opacity = pose.opacity;
    let toward = camera.map(|c| {
        let c = to_server(c);
        [0, 1, 2].map(|k| c[k] - centre[k])
    });
    if m.flags & 0x800 != 0 {
        match toward {
            Some(d) if d != [0.0; 3] => {
                let distance = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
                if distance < 5.0 {
                    opacity = 0.0;
                } else if distance < 10.0 {
                    opacity = (distance - 5.0) / 10.0;
                }
            }
            _ => opacity = 0.0,
        }
    }
    if opacity <= 0.0 {
        return Vec::new();
    }
    // (FUN_100ad4f8 with up: the half vector of up and the direction, or (up.z, 0, −up.x) when they cancel; the turn the
    // quaternion (up × h, up · h))
    let facing = match toward {
        Some(d) if m.flags & 0x400 != 0 && d != [0.0; 3] => {
            let mut h = [d[0], d[1] + 1.0, d[2]];
            if h[0] * h[0] + h[1] * h[1] + h[2] * h[2] < 1e-12 {
                h = [0.0, 0.0, 0.0];
            }
            let l = (h[0] * h[0] + h[1] * h[1] + h[2] * h[2]).sqrt().max(1e-12);
            let h = h.map(|c| c / l);
            // (up × h with up = (0, 1, 0), and up · h)
            Some([h[2], 0.0, -h[0], h[1]])
        }
        _ => None,
    };
    let axis = {
        let l = (m.axis[0] * m.axis[0] + m.axis[1] * m.axis[1] + m.axis[2] * m.axis[2]).sqrt();
        if l > 0.0 { m.axis.map(|c| c / l) } else { [0.0, 1.0, 0.0] }
    };
    let (sa, ca) = pose.angle.sin_cos();
    let rotate = |q: [f32; 3]| -> [f32; 3] {
        if let Some([x, y, z, w]) = facing {
            // (q' = r q r*, for a unit r)
            let u = [x, y, z];
            let uv = [u[1] * q[2] - u[2] * q[1], u[2] * q[0] - u[0] * q[2], u[0] * q[1] - u[1] * q[0]];
            let uuv = [u[1] * uv[2] - u[2] * uv[1], u[2] * uv[0] - u[0] * uv[2], u[0] * uv[1] - u[1] * uv[0]];
            return [0, 1, 2].map(|i| q[i] + 2.0 * (w * uv[i] + uuv[i]));
        }
        // (Rodrigues' turn about the axis, then the locator's turn and the heading)
        let k = axis;
        let dot = k[0] * q[0] + k[1] * q[1] + k[2] * q[2];
        let cross = [k[1] * q[2] - k[2] * q[1], k[2] * q[0] - k[0] * q[2], k[0] * q[1] - k[1] * q[0]];
        let q = [0, 1, 2].map(|i| q[i] * ca + cross[i] * sa + k[i] * dot * (1.0 - ca));
        by_heading(by_turn(q))
    };
    let place = |p: [f32; 3]| -> [f32; 3] {
        let q = rotate(p.map(|c| c * pose.scale));
        let s = [0, 1, 2].map(|k| q[k] + centre[k]);
        [s[0], s[2], s[1]]
    };
    let additive = matches!(m.effect, 4..=6);
    let parts: Vec<(usize, mao_formats::model::Matrix)> =
        if model.instances.is_empty() { (0..model.parts.len()).map(|i| (i, mao_formats::model::IDENTITY)).collect() } else { model.instances.clone() };
    let mut out = Vec::new();
    for (index, instance) in parts {
        let Some(part) = model.parts.get(index) else { continue };
        let w = mao_formats::model::multiply(&part.world, &instance);
        let at = |p: [f32; 3]| [0, 1, 2].map(|j| p[0] * w[j] + p[1] * w[4 + j] + p[2] * w[8 + j] + w[12 + j]);
        let sprite = part.material.textures.first().map_or(NO_SPRITE, |&(kind, instance)| sheet(kind, instance));
        let vertices = part
            .indices
            .iter()
            .filter_map(|&i| part.vertices.get(i as usize))
            .map(|v| ShellVertex { position: place(at(v.position)), uv: v.uv, colour: [1.0, 1.0, 1.0, opacity.min(1.0)] })
            .collect::<Vec<_>>();
        if !vertices.is_empty() {
            out.push(Shell { sprite, additive, vertices });
        }
    }
    out
}

/// The shells a visual draws over a character's posed mesh `t` seconds in: a shield's, a second shield's, or (a scatter) its
/// child's for each copy alive (on the body: their places unused). `origin` and `heading` are the character's feet and facing.
pub fn visual_shells(v: &Visual, body: &crate::blobshadow::Posed, origin: [f32; 3], heading: f32, t: f32) -> Vec<Shell> {
    match v {
        // (the CAT mesh alone: the original's shields are its renderer's callback, `blobshadow::Posed::skin_surface`)
        Visual::Shield(s) => shield_shell(s, body.skin_surface(), origin, heading, t).into_iter().collect(),
        Visual::Shield2(s) => shield2_shell(s, body.skin_surface(), body.scale(), origin, heading, t).into_iter().collect(),
        Visual::Scatter { child, children, looping } => {
            let life = pulse_timing(child).1.max(0.05);
            let round = children.iter().map(|c| c.0).fold(0.0, f32::max) + life;
            let t = if *looping { t.rem_euclid(round.max(0.05)) } else { t };
            children.iter().filter(|(born, _)| t >= *born && t - born < life).flat_map(|(born, _)| visual_shells(child, body, origin, heading, t - born)).collect()
        }
        Visual::Meta(children) => children.iter().filter(|c| t < pulse_timing(c).1).flat_map(|c| visual_shells(c, body, origin, heading, t)).collect(),
        Visual::Delayed(child, start) => if t >= *start && t - start < pulse_timing(child).1 { visual_shells(child, body, origin, heading, t - start) } else { Vec::new() },
        _ => Vec::new(),
    }
}

/// A character's posed surface: world points (Z up) and their unit normals, from its blob-shadow caster (every fourth vertex).
#[derive(Clone, Copy, Debug)]
pub struct Body<'a> {
    pub points: &'a [[f32; 3]],
    pub normals: &'a [[f32; 3]],
}

/// Stars mode 15 (`case 0xf`, the start registering FUN_100f740b as the target's `CATRender_t` vertex callback): the callback
/// keeps 30 of the skinned vertices and their normals (every `total / 31` from a random start); up to ten stars a frame are
/// born at the next of them in turn, with the normal times word 29 as velocity (turned by the body's rotation); every frame the
/// velocity is scaled by 0.96 and the star moves by a tenth of it; it lives word 30 ms, sized `(1.1 - age / life) * word 28`,
/// its colour random between the two. Here the 30 samples are drawn from the caster's points at that stride from a start that
/// changes with the star, and a star rides its sample's current place (the original froze it at birth).
fn stars_off_body(s: &Stars, body: &Body, time: f32) -> Vec<Particle> {
    const STARS: u32 = 128;
    let mut out = Vec::new();
    let n = body.points.len().min(body.normals.len());
    if n == 0 || time < 0.0 {
        return out;
    }
    let stride = (n / 31).max(1);
    let life = s.life.max(0.05);
    let period = life.max(STARS as f32 / (10.0f32 * 30.0)); // (each slot reborn every 128 / (rate × 30) s, or at its death)
    for k in 0..STARS {
        let stagger = k as f32 / STARS as f32 * period;
        if time < stagger {
            continue;
        }
        let generation = ((time - stagger) / period).floor();
        let age = time - stagger - generation * period;
        if age > life {
            continue;
        }
        let salt = k.wrapping_mul(7919).wrapping_add(generation as u32 * 104729);
        let start = (hash(salt, 30) * stride as f32) as usize;
        let at = (start + (k as usize % 30) * stride).min(n - 1);
        let (p, normal) = (body.points[at], body.normals[at]);
        // (frames at 30 a second: the velocity scaled by 0.96 before each step of a tenth of it)
        let frames = age * 30.0;
        let travelled = 0.1 * s.radius * 0.96 * (1.0 - 0.96f32.powf(frames)) / (1.0 - 0.96);
        let position = [0, 1, 2].map(|i| p[i] + normal[i] * travelled);
        let t = (age / life).clamp(0.0, 1.0);
        let colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
        out.push(sprite(s.material, 0.0, position, ((1.1 - t) * s.size).max(0.0), colour));
    }
    out
}

/// Stars mode 13 (`case 0xd`, its start helpers FUN_100f73cf and FUN_100f7ec9): a ray that curls as it grows. A unit direction
/// (up at first) is turned each step by word 29 radians about an axis (+z at first) that drifts by 0.15 of a random unit vector
/// and is made unit again; the last 128 directions are kept in a ring (the start fills it, each frame adds seven). Star `k`
/// stands on its ring slot's direction at `word 28 × age / 128` from the point, `age` how many steps ago the slot was written,
/// so the newest are at the point and the oldest at the tip; it shows while `age / 128 < 1 − (2 × frac − 1)²` (the ray grows
/// and shrinks back over the duration), at the size word 11. Every template carries a duration of −1, which would hide the
/// whole ray in the original's formula; the hit's window gives it (the client's landing time, `LANDING`).
fn stars_ray(s: &Stars, centre: [f32; 3], time: f32) -> Vec<Particle> {
    const RING: u32 = 128;
    let mut out = Vec::new();
    let duration = if s.duration > 0.0 { s.duration } else { LANDING };
    if time < 0.0 || time >= duration {
        return out;
    }
    let frac = time / duration;
    let envelope = 1.0 - (2.0 * frac - 1.0).powi(2);
    let norm = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l > 0.0 { v.map(|c| c / l) } else { v }
    };
    // (the original's Y-up frame: up is y)
    let (mut dir, mut axis) = ([0.0f32, 1.0, 0.0], [0.0f32, 0.0, 1.0]);
    let steps = RING + (time * 30.0).floor() as u32 * 7;
    let mut ring = vec![[0.0f32; 3]; RING as usize];
    for n in 0..steps.min(RING * 40) {
        let (a, b) = (hash(n, 0x130) * std::f32::consts::TAU, hash(n, 0x131) * 2.0 - 1.0);
        let flat = (1.0 - b * b).sqrt();
        let random = [flat * a.cos(), flat * a.sin(), b];
        axis = norm([0, 1, 2].map(|i| axis[i] + 0.15 * random[i]));
        // (Rodrigues: the direction turned by word 29 about the axis)
        let (sn, cs) = s.radius.sin_cos();
        let dot = axis[0] * dir[0] + axis[1] * dir[1] + axis[2] * dir[2];
        let cross = [axis[1] * dir[2] - axis[2] * dir[1], axis[2] * dir[0] - axis[0] * dir[2], axis[0] * dir[1] - axis[1] * dir[0]];
        dir = norm([0, 1, 2].map(|i| dir[i] * cs + cross[i] * sn + axis[i] * dot * (1.0 - cs)));
        ring[(n % RING) as usize] = dir;
    }
    let head = (steps.min(RING * 40) - 1) % RING;
    for k in 0..RING {
        let age = (head + RING - k) % RING;
        let fraction = age as f32 / RING as f32;
        if fraction >= envelope {
            continue;
        }
        let d = ring[k as usize];
        let reach = s.size * fraction;
        let salt = k.wrapping_mul(7919).wrapping_add(steps);
        let colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
        out.push(sprite(s.material, 0.0, [centre[0] + d[0] * reach, centre[1] + d[2] * reach, centre[2] + d[1] * reach], s.word11.max(0.0), colour));
    }
    out
}

/// The attach points the body's six edges run between in Stars mode 22 (the table at 0x102c5fe8, in pairs): the calves to the
/// thighs, the pelvis to the head, the forearms to the upper arms, and the upper arms to each other.
const EDGE_POINTS: [(i32, i32); 6] = [(1013, 1011), (1014, 1012), (1000, 1006), (1009, 1007), (1010, 1008), (1007, 1008)];

/// Stars mode 22 (FUN_100f8491's `case 0x16`): each frame the six edges are measured between their attach points, and up to
/// word 31 stars are born on a random edge, a random way along it, out from it by word 28 (the field at +0x16d4, the other
/// modes' size) on a random side, at rest. Every frame after, a star's velocity gains a tenth of the way from it to the nearest
/// point of its edge and it moves by a tenth of that velocity (an undamped spring, so it swings through the edge); it dies when
/// within 0.04 of the edge or when its life (word 30) is spent. Its size is `(age / life × 0.7 + 0.3) × word 29` (+0x16d8, the
/// other modes' radius), its colour random between the two. The character's feet are at `feet` (world, Z up); its heading is
/// not known here, so the edges run across x.
fn stars_on_edges(s: &Stars, feet: [f32; 3], time: f32, stopped: bool) -> Vec<Particle> {
    const STARS: u32 = 128;
    let mut out = Vec::new();
    let point = |id: i32| {
        let (height, right, _) = anchor(id);
        [feet[0] + right, feet[1], feet[2] + height]
    };
    let life = s.life.max(0.05);
    let period = life.max(STARS as f32 / (s.swirl.max(1.0) * 30.0)); // (each slot reborn every 128 / (rate × 30) s, or at its death)
    for k in 0..STARS {
        let stagger = k as f32 / STARS as f32 * period;
        if time < stagger {
            continue;
        }
        let generation = ((time - stagger) / period).floor();
        let age = time - stagger - generation * period;
        if age > life || (stopped && generation > 0.0) {
            continue;
        }
        let salt = k.wrapping_mul(7919).wrapping_add(generation as u32 * 104729);
        let (a, b) = EDGE_POINTS[(hash(salt, 20) * 6.0).min(5.999) as usize];
        let (a, b) = (point(a), point(b));
        let dir = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
        let len = (dir[0] * dir[0] + dir[1] * dir[1] + dir[2] * dir[2]).sqrt().max(1e-3);
        let unit = dir.map(|c| c / len);
        // (a perpendicular pair: the unit crossed with whichever axis it is least along)
        let axis = if unit[2].abs() < 0.9 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
        let u = [unit[1] * axis[2] - unit[2] * axis[1], unit[2] * axis[0] - unit[0] * axis[2], unit[0] * axis[1] - unit[1] * axis[0]];
        let ul = (u[0] * u[0] + u[1] * u[1] + u[2] * u[2]).sqrt().max(1e-3);
        let u = u.map(|c| c / ul);
        let w = [unit[1] * u[2] - unit[2] * u[1], unit[2] * u[0] - unit[0] * u[2], unit[0] * u[1] - unit[1] * u[0]];
        let along = hash(salt, 21);
        let angle = hash(salt, 22) * std::f32::consts::TAU;
        let side = [0, 1, 2].map(|i| (u[i] * angle.cos() + w[i] * angle.sin()) * s.size);
        // the spring: at frame n the star is `cos(0.1 n)` of its start out from the edge, and dies as it crosses it
        let frames = age * 30.0;
        let swing = (0.1 * frames).cos();
        if (swing * s.size).abs() < 0.04 && frames > 1.0 {
            continue;
        }
        let position = [0, 1, 2].map(|i| a[i] + dir[i] * along + side[i] * swing);
        let t = (age / life).clamp(0.0, 1.0);
        let size = (t * 0.7 + 0.3) * s.radius;
        let colour = [1, 2, 3, 0].map(|c| s.colour_a[c] + (s.colour_b[c] - s.colour_a[c]) * hash(salt, c as u32));
        out.push(sprite(s.material, hash(salt, 9), position, size.max(0.0), [colour[0], colour[1], colour[2], colour[3]]));
    }
    out
}

/// The slices of a `GfxControlVolGrid_t` effect (kind 3038) `time` seconds after it began, its locator's point at `feet` (world,
/// Z up; the point itself, so the caller drops it to the ground for flag 0x2000). As FUN_10116292 runs it: the phase is the time's
/// fraction of the duration, the box's height, width and depth and the two colours are the curves at the phase, the whole turned
/// about the up axis by the spin times the time (from a random turn with flag 0x1000; here by `salt`); as displaysystem's
/// `GfxVisualVolGrid` (FUN_1002f86d) builds it: `across` slices across x at `k / across` of the width from its left edge, each a
/// fan from a centre half the height up, its bottom corners half the WIDTH out (the original's own asymmetry) in the middle colour,
/// its top corners half the depth out in the top colour, the texture's row `k / across` stretched across it; `deep` the same across
/// z; `up` square slices half the width out at `k / up` of the height, in the colours blended by that fraction, the whole texture
/// over each. The client's quads carry one colour each, so a standing slice is two quads, the lower at a quarter of the blend and
/// the upper at three quarters, each the trapezoid's width at its own middle; flag 0x4000 fades them by their facing on the card.
pub fn volgrid_particles(g: &VolGrid, feet: [f32; 3], time: f32, salt: u32) -> Vec<Particle> {
    let mut out = Vec::new();
    if g.duration <= 0.0 || time < 0.0 || time >= g.duration {
        return out;
    }
    let phase = (time % g.duration) / g.duration;
    let (h, w, d) = (curve(&g.height, phase), curve(&g.width, phase), curve(&g.depth, phase));
    let (middle, top) = (unpack_argb(colour_curve(&g.middle, phase)), unpack_argb(colour_curve(&g.top, phase)));
    let blend = |u: f32| [0, 1, 2, 3].map(|i| middle[i] + (top[i] - middle[i]) * u);
    let yaw = g.spin * time + if g.flags & 0x1000 != 0 { hash(salt, 0x3038) * std::f32::consts::TAU } else { 0.0 };
    // (the original's x and z axes in the client's Z-up world, turned by the spin)
    let ax = [yaw.cos(), yaw.sin(), 0.0];
    let az = [-yaw.sin(), yaw.cos(), 0.0];
    let scale = |v: [f32; 3], s: f32| [v[0] * s, v[1] * s, v[2] * s];
    let at = |a: f32, z: f32, b: f32| [feet[0] + ax[0] * a + az[0] * b, feet[1] + ax[1] * a + az[1] * b, feet[2] + z];
    let facing = g.flags & 0x4000 != 0;
    let (sprite, whole) = match mao_formats::gfx::material(g.material) {
        Some(_) => (g.material as u16, true),
        None => (NO_SPRITE, false),
    };
    let rect = |left: f32, top: f32, width: f32, height: f32| if whole { [left, top, width, height] } else { [0.0; 4] };
    let (hx, hz) = (w * 0.5, d * 0.5);
    for (family, count) in [(0, g.across), (1, g.deep)] {
        for k in 0..count {
            let f = k as f32 / count as f32;
            let p = f * w - hx;
            for (half, u) in [(0.25f32, 0.25f32), (0.75, 0.75)] {
                let reach = hx + (hz - hx) * half;
                let (centre, right) = if family == 0 { (at(p, h * half, 0.0), scale(az, reach)) } else { (at(0.0, h * half, p), scale(ax, reach)) };
                out.push(Particle::quad(centre, right, [0.0, 0.0, h * 0.25], blend(u), sprite, rect(0.0, f, 1.0, 0.0), facing));
            }
        }
    }
    for k in 0..g.up {
        let f = k as f32 / g.up as f32;
        out.push(Particle::quad(at(0.0, h * f, 0.0), scale(ax, hx), scale(az, hx), blend(f), sprite, rect(0.0, 0.0, 1.0, 1.0), facing));
    }
    out
}

/// `_GfxControlSmoke_t`'s stream (kind 1009) `time` seconds after it began, its attach point at `feet` (world, Z up), as
/// FUN_100f04bd makes the sprites and `GfxVisualSprite2Type0::ProcessSprites` moves them (see `mao_formats::gfx::Smoke` for the
/// words): sprite `k` is born at `k / rate` while the run is still emitting, at a random point of the emitter's disc at a random
/// height, and drifts by `(0.3 × x, 0.3 × z, −1) × drift / life` in the emitter's frame, which the template's turn (word 4 about x,
/// then 5 about y, 6 about z) and offset place at the attach point; its sizes, colour and frame run from start to end over its
/// life. Push kind 5 rises 1.5 a second on top, kind 7 flies at a random direction at the kind's speed; the other kinds ride the
/// effect handler's force, which the client does not keep (so they only drift). The original's random numbers are stood in for by
/// a hash of the sprite's number, so each keeps its path from frame to frame. Each sprite is a quad its width across and its
/// height up, facing the camera.
///
/// The sprites are blended over the picture by their alpha, not added (`Particle::blended`), but for the one template
/// the original makes additive (`Smoke::additive`): black smoke added to the picture is not seen.
pub fn smoke_particles(s: &Smoke, feet: [f32; 3], time: f32) -> Vec<Particle> {
    smoke_particles_in(s, feet, None, time)
}

/// [`smoke_particles`] in a frame of its own: `axes` are the images in the world (Z up) of the emitter's three axes, the
/// rows of its locator's matrix. The original bears each sprite in the control's frame and takes its place and its
/// velocity to the world through the locator's matrix (FUN_100f04bd: FUN_101063d9, then FUN_100d76dc for the place and
/// FUN_100dcd23 for the velocity), which for an effect on a mesh's connector is the connector's own (the locator's kind
/// 3, FUN_10106a5e / FUN_10106591: the resource's world matrix). A chimney's connector points its −z up, so the stream,
/// which leaves along −z, rises; without the frame it left sideways. The template's offset is not in that matrix: the
/// locator adds it, along the matrix's rows, to its own place only (FUN_10106193, +0xc), which a stream whose flags
/// lack bit 2 does not use for its sprites (FUN_101063d9 hands the matrix; FUN_10106306 the place only with the bit
/// set), so in a frame the sprites are born round the connector itself: ICC's smoke leaves the middle of its stacks,
/// not a metre and a half times the statel's scale beside them. With no axes the frame is the body's upright one, the
/// original's Y up, and the offset is added as before (the body's locator was not read again for this).
pub fn smoke_particles_in(s: &Smoke, feet: [f32; 3], axes: Option<&[[f32; 3]; 3]>, time: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    if s.rate <= 0.0 || s.life <= 0.0 || time < 0.0 {
        return out;
    }
    let lerp = |(a, b): (f32, f32), r: f32| a + (b - a) * r;
    // (the emitter's frame: the turn about each axis in order, applied to a vector of the original's Y-up frame)
    let turn = |v: [f32; 3]| {
        let (sx, cx) = s.turn[0].sin_cos();
        let v = [v[0], v[1] * cx - v[2] * sx, v[1] * sx + v[2] * cx];
        let (sy, cy) = s.turn[1].sin_cos();
        let v = [v[0] * cy + v[2] * sy, v[1], -v[0] * sy + v[2] * cy];
        let (sz, cz) = s.turn[2].sin_cos();
        [v[0] * cz - v[1] * sz, v[0] * sz + v[1] * cz, v[2]]
    };
    // (the emitter's frame to the client's Z-up world: the locator's axes, or the original's Y-up frame)
    let framed = axes.is_some();
    let axes = axes.copied().unwrap_or([[1.0, 0.0, 0.0], [0.0, 0.0, 1.0], [0.0, 1.0, 0.0]]);
    let world = |v: [f32; 3]| [0, 1, 2].map(|i| v[0] * axes[0][i] + v[1] * axes[1][i] + v[2] * axes[2][i]);
    // (only the sprites that can still be alive: the ones born within the longest life)
    let made = (s.rate * time).floor() as u32;
    let first = (((time - s.life * 1.3).max(0.0) * s.rate).floor() as u32 + 1).max(made.saturating_sub(600));
    for k in first..=made {
        let born = k as f32 / s.rate;
        if s.duration >= 0.0 && born >= s.duration - s.life {
            break;
        }
        let age = time - born;
        let salt = k.wrapping_mul(1009);
        let life = s.life * (1.0 + 0.3 * hash(salt, 1));
        if age < 0.0 || age > life {
            continue;
        }
        let t = age / life;
        let (az, el) = (hash(salt, 2) * std::f32::consts::TAU, hash(salt, 3) * std::f32::consts::FRAC_PI_2);
        let r = lerp(s.radius, hash(salt, 4)) * el.cos();
        let scale = 1.0 + 0.3 * hash(salt, 5);
        let y = lerp(s.rise, hash(salt, 6));
        let p = [az.cos() * r, y, az.sin() * r];
        let mut v = [0.3 * p[0] * s.drift / life, 0.3 * p[2] * s.drift / life, -s.drift / life];
        match s.kind {
            5 => v[1] += 1.5,
            7 => {
                // (a random direction: `2r − 1`, `0.89r + 0.1`, `2r − 1`, at the kind's speed)
                let d = [2.0 * hash(salt, 7) - 1.0, 0.89 * hash(salt, 8) + 0.1, 2.0 * hash(salt, 9) - 1.0];
                let speed = s.heights.1 + y;
                v = [d[0] * speed, d[1] * speed, d[2] * speed];
            }
            _ => {}
        }
        let (p, v) = (turn(p), turn(v));
        // (in the world from here: the sprite's place from the attach point and its velocity; the offset only without
        // a frame, see above)
        let offset = if framed { [0.0; 3] } else { s.offset };
        let (p, v) = (world([0, 1, 2].map(|i| p[i] + offset[i])), world(v));
        let mut place = [0, 1, 2].map(|i| feet[i] + p[i] + v[i] * age);
        if (1..=6).contains(&s.kind) {
            // (the push of word 29's kinds by the smoothed wind: its curve of the sprite's height between words 27 and 28 above its
            // birth height, times word 30's strength (0.1 + 0.9 random), added every frame; summed over the age in steps. The
            // sprites are in the world when they are moved, `ProcessSprites`: the height is the world's, the wind as it blows)
            let strength = (0.1 + 0.9 * hash(salt, 10)) * s.strength;
            let (_, smooth) = wind();
            let steps = 12;
            let mut weight = 0.0;
            for i in 0..steps {
                let tau = (i as f32 + 0.5) / steps as f32 * age;
                let height = v[2] * tau;
                weight += push_curve(s.kind, push_fraction(height, s.heights)) * age / steps as f32;
            }
            for i in 0..3 {
                place[i] += smooth[i] * strength * weight;
            }
        }
        let colour = [1, 2, 3, 0].map(|c| lerp((s.colour_a[c], s.colour_b[c]), t));
        // (a quad its width across and its height up the camera's axes: DisplaySystem FUN_10025391. Until 2026-11-23 a
        // square of the larger of the two.)
        let (wide, tall) = ((lerp(s.width, t) * scale).max(0.0), (lerp(s.height, t) * scale).max(0.0));
        out.push(Particle { blended: !s.additive, tall, puff: Some(puff(&s.colour_a, t, hash(salt, 11))), ..sprite(s.material, t, place, wide, colour) });
    }
    out
}

/// The modern vapour's mark on a sprite of smoke or steam (`mao_render::Puff`): steam when the template's first colour
/// (`[alpha, red, green, blue]`) is light (the vents' white steam, the falls' mist), smoke when it is dark; `age` is the
/// sprite's share of its life and `seed` its own number. The renderer draws it the original's way when the modern look
/// is off.
pub fn puff(colour: &[f32; 4], age: f32, seed: f32) -> mao_render::Puff {
    let light = 0.3 * colour[1] + 0.59 * colour[2] + 0.11 * colour[3];
    mao_render::Puff { steam: light > 0.5, age, seed }
}

/// Where a statel's effect stands: its connector's place (world, Z up) and, when the effect is made in the connector's
/// frame, the images of the frame's three axes there (the rows of the connector's matrix through the statel's
/// placement, its scale with them).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub at: [f32; 3],
    pub axes: Option<[[f32; 3]; 3]>,
}

/// The white smoke of the statels' `eff_smoke1` connectors (template 0x8fd): ICC's steam vents. Kept as this client drew
/// it before 2026-11-23, added to the picture and without its connector's frame, at the user's word that day ("our steam
/// is better"): the original blends it by its alpha and sends it along its connector's −z as every other stream.
/// `MAO_STEAM_ORIGINAL` draws it the original's way.
pub const KEPT_STEAM: i32 = 0x8fd;

/// A statel's effect as it is drawn: the template with the colour and size its connector's name gives it
/// (`Visual::with_overrides`), and [`KEPT_STEAM`] kept added.
pub fn statel_visual(gfx: &mao_formats::gfx::Gfx, effect: &mao_formats::attractors::Effect) -> Option<Visual> {
    let mut visual = gfx.visual(effect.id)?.with_overrides(effect.colour, effect.radius);
    if effect.id == KEPT_STEAM && std::env::var_os("MAO_STEAM_ORIGINAL").is_none() {
        if let Visual::Smoke(s) = &mut visual {
            s.additive = true;
        }
    }
    Some(visual)
}

/// `_GfxControlGlobalSmoke_t`'s sprites (kind 3017) `time` seconds after it began at `at` (world, Z up), its frame turned by
/// `heading` (a character's facing; unused with the template's world axes), as FUN_100dfc38 makes and moves them (the words:
/// `mao_formats::gfx::GlobalSmoke`). The original's frame-by-frame births are modelled at sixty a second: the sixty-four slots are
/// first filled `count` a frame, and a slot is filled again as soon as its sprite's life is up (at that rate the frame's budget
/// always allows it); a finite run fills none in its last life. The random numbers are stood in for by a hash of the slot and its
/// filling, so a sprite keeps its path from frame to frame. `eye` (world, Z up) hides mode 3 past 80 units, as the original's
/// camera test does. Not drawn: the quads' spin, mode 5's blending under alpha (these sprites are added like the rest) and mode
/// 1's wandering emitter (taken as mode 0).
pub fn global_smoke_particles(s: &GlobalSmoke, at: [f32; 3], heading: f32, time: f32, eye: Option<[f32; 3]>) -> Vec<Particle> {
    let mut out = Vec::new();
    if s.life <= 0.0 || time < 0.0 || s.duration >= 0.0 && time >= s.duration {
        return out;
    }
    if s.mode == 3 {
        if let Some(e) = eye {
            let d = [e[0] - at[0], e[1] - at[1], e[2] - at[2]];
            if d[0] * d[0] + d[1] * d[1] + d[2] * d[2] > 6400.0 {
                return out;
            }
        }
    }
    const FRAME: f32 = 1.0 / 60.0;
    let per_frame = (s.count + s.mask / 2).max(1) as f32;
    let lerp = |(a, b): (f32, f32), r: f32| a + (b - a) * r;
    // (the frame's x and z axes in the world (Z up): the world's own with flag 2, else the facing's; the original's y is up)
    let (ax, az) = if s.world_axes() { ([1.0f32, 0.0, 0.0], [0.0f32, 1.0, 0.0]) } else { ([heading.cos(), -heading.sin(), 0.0], [heading.sin(), heading.cos(), 0.0]) };
    let frame = |v: [f32; 3]| [v[0] * ax[0] + v[2] * az[0], v[0] * ax[1] + v[2] * az[1], v[1]];
    for k in 0..64u32 {
        let first = (k as f32 / per_frame).floor() * FRAME;
        if time < first {
            continue;
        }
        let n = ((time - first) / s.life).floor();
        let born = first + n * s.life;
        if s.duration >= 0.0 && born > s.duration - s.life {
            continue;
        }
        let age = time - born;
        let t = age / s.life;
        // (each emitter draws its own `rand()`s: the place salts the slot's, or every fall-foot step a unit apart would repeat one cloud)
        let place = at.iter().fold(0u32, |h, c| h.wrapping_mul(16777619) ^ c.to_bits());
        let salt = k.wrapping_mul(64).wrapping_add(n as u32).wrapping_mul(3017).wrapping_add(place);
        let r = |i: u32| hash(salt, i);
        // (the start by the mode, in the original's frame: x, y up, z; `rand()` tops out at 32767, so its `/ 655350` reaches 0.05
        // and its `/ 21845` 1.5)
        let (p0, v0): ([f32; 3], [f32; 3]) = match s.mode {
            2 => ([0.0; 3], [(1.0 + r(1) * 0.05) * s.speed, -0.4 * s.speed, 0.0]),
            3 => ([r(2) * 1.5 - 1.5, 0.0, 0.0], [0.0, 0.0, -(1.0 + r(1) * 0.05) * s.speed]),
            4 | 5 => ([0.0; 3], [0.0, -s.speed, 0.0]),
            6 => ([0.0; 3], [0.0, 0.0, -(1.0 + r(1) * 0.05) * s.speed]),
            _ => {
                // (`GetRandomPointOnSphere`, its y turned up, at the speed; born up to half a unit lower)
                let (turn, el) = (r(3) * std::f32::consts::TAU, (r(4) * 2.0 - 1.0).asin());
                let d = [turn.cos() * el.cos(), el.sin().abs(), turn.sin() * el.cos()];
                ([0.0, -r(5) * 0.5, 0.0], [d[0] * s.speed, d[1] * s.speed, d[2] * s.speed])
            }
        };
        let gravity = if matches!(s.mode, 2 | 4) { s.rise } else { 0.0 };
        let local = [p0[0] + v0[0] * age, p0[1] + v0[1] * age + 0.5 * gravity * age * age, p0[2] + v0[2] * age];
        let w = frame(local);
        let position = [at[0] + w[0], at[1] + w[1], at[2] + w[2]];
        let colour = [1, 2, 3, 0].map(|c| lerp((s.colour_a[c], s.colour_b[c]), t));
        let size = lerp(s.width, t).max(lerp(s.height, t));
        out.push(Particle { puff: Some(puff(&s.colour_a, t, r(11))), ..sprite(s.material, t, position, size.max(0.0), colour) });
    }
    out
}

/// The sparks of a visual made alone at `at` (world, Z up), with no body, `time` seconds in; `eye` (world, Z up) is for the
/// visuals that hide far from the camera.
pub fn placed_particles(v: &Visual, at: [f32; 3], time: f32, eye: [f32; 3]) -> Vec<Particle> {
    placed_particles_in(v, at, None, time, eye)
}

/// [`placed_particles`] in a frame of its own (`axes`, see [`smoke_particles_in`]): a statel's effect on its connector.
/// Only the smoke's stream is made in it; the other kinds stand upright as before.
pub fn placed_particles_in(v: &Visual, at: [f32; 3], axes: Option<&[[f32; 3]; 3]>, time: f32, eye: [f32; 3]) -> Vec<Particle> {
    match v {
        Visual::GlobalSmoke(s) => global_smoke_particles(s, at, 0.0, time, Some(eye)),
        Visual::Smoke(s) if axes.is_some() => smoke_particles_in(s, at, axes, time),
        Visual::Meta(children) => children.iter().flat_map(|c| placed_particles_in(c, at, axes, time, eye)).collect(),
        other => visual_particles(other, at, time, Reach::Small),
    }
}

/// `_GfxControlSprite_t`'s quad (kind 1012) `time` seconds after it began, its attach point at `feet` (world, Z up), as
/// FUN_100f6d2b runs it (see `mao_formats::gfx::Sprite` for the flags): nothing once its cycles are spent; the width, height,
/// colour and frame at the cycle's fraction; a billboard for a `GfxVisualSprite2`, and for a `GfxVisualSprite3` a quad standing
/// up at the point, turned to face the camera about the up axis (the original does so for flag 0x2000; for the other standing
/// templates the quad is set in the locator's frame, which the client does not carry here, so they face the camera too). The
/// quad shows its frame of the sheet, the whole frame: the control makes its visual with the random spot off (FUN_100f64a7
/// hands `GfxVisual`'s third word, +0x198, a 0), so the sprites' draw (DisplaySystem FUN_10023ea4 / FUN_10028606) never
/// takes a random spot of the texture. Until 2026-11-21 the client read flag 0x4 clear as that random spot, and every halo
/// showed a random piece of its texture each frame, the glow cut by the quad's edges ("light boxes").
pub fn sprite_particles(s: &Sprite, feet: [f32; 3], time: f32) -> Vec<Particle> {
    if time < 0.0 || s.duration >= 0.0 && time >= s.duration {
        return Vec::new();
    }
    let cycles = (time / s.period).floor();
    if s.flags & 0x40 != 0 && s.cycles >= 0 && cycles as i32 > s.cycles {
        return Vec::new();
    }
    let t = time / s.period - cycles;
    let lerp = |(a, b): (f32, f32), r: f32| a + (b - a) * r;
    let (mut width, mut height) = if s.flags & 0x100 != 0 { (lerp(s.width, t), lerp(s.height, t)) } else { (s.width.0, s.height.0) };
    if s.flags & 0x100 != 0 && s.flags & 0x800 != 0 {
        let swell = (time * std::f32::consts::TAU * s.pulse_rate).sin() * s.pulse;
        width += swell;
        height += swell;
    }
    let colour = if s.flags & 0x80 != 0 { [1, 2, 3, 0].map(|c| lerp((s.colour_a[c], s.colour_b[c]), t)) } else { [s.colour_a[1], s.colour_a[2], s.colour_a[3], s.colour_a[0]] };
    let frame = if s.flags & 0x20 != 0 { t } else { 0.0 };
    // (the original's Y-up offset in the client's Z-up world)
    let at = [feet[0] + s.offset[0], feet[1] + s.offset[2], feet[2] + s.offset[1]];
    let mut p = sprite(s.material, frame, at, width.max(0.0), colour);
    if s.standing() {
        p = Particle { size: width.max(0.0) * 0.5, right: [0.0; 3], up: [0.0, 0.0, height.max(0.0) * 0.5], ..p };
    }
    vec![p]
}

/// `GfxControlBParticle2_t`'s particles (kind 3028) `time` seconds after the effect began, thrown from `origin` (world, Z up), as
/// FUN_1010bf63 bears them and FUN_1010b499 moves them (see `mao_formats::gfx::BParticles` for the words): every particle is born
/// at once within the scatter of the point with its own velocity, spin, life and size; each frame its velocity is pulled by the
/// gravity and damped, its position moved, its size grown, its frame advanced and its colour read from the curve at its life's
/// fraction. In mode 1 a dead particle is reborn (the client gives each slot a chain of lives, hashed by its generation) while
/// the effect still emits. The original's random numbers are stood in for by a hash of the slot and generation. Not done: the
/// spin (the client's billboards do not turn), the ground bounce and the fades by height and daylight, the locator's turn.
pub fn bparticles(b: &BParticles, origin: [f32; 3], time: f32) -> Vec<Particle> {
    bparticles_states(b, time)
        .into_iter()
        .map(|s| sprite(b.material, s.frame, [origin[0] + s.place[0], origin[1] + s.place[2], origin[2] + s.place[1]], s.size.max(s.size / b.aspect), unpack_argb(colour_curve(&b.colours, s.age))))
        .collect()
}

/// One `GfxControlBParticle2_t` particle at a moment (see [`bparticles_states`]): its place and velocity about the point in the
/// original's Y-up frame, its size, its life's fraction and its frame's fraction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BState {
    pub place: [f32; 3],
    pub velocity: [f32; 3],
    pub size: f32,
    pub age: f32,
    pub frame: f32,
}

/// The particles' states `time` seconds in that [`bparticles`] draws (and `GfxControlTParticle2_t`'s streaks).
pub fn bparticles_states(b: &BParticles, time: f32) -> Vec<BState> {
    let mut out = Vec::new();
    if time < 0.0 || b.count <= 0 {
        return out;
    }
    let lerp = |(a, c): (f32, f32), r: f32| a + (c - a) * r;
    let longest = b.life.1.max(b.life.0).max(0.05);
    let emits_until = if b.duration < 0.0 { f32::MAX } else { b.duration - longest };
    for k in 0..b.count.min(400) as u32 {
        // (the slot's chain of lives: the first from the start, the next at each death while the effect emits)
        let mut born = 0.0;
        let mut generation = 0u32;
        let (age, life, salt) = loop {
            let salt = k.wrapping_mul(3028).wrapping_add(generation.wrapping_mul(0x9e37));
            let life = lerp(b.life, hash(salt, 1)).max(0.05);
            if time < born + life {
                break (time - born, life, salt);
            }
            if b.mode != 1 || born + life >= emits_until || generation > 400 {
                break (-1.0, life, salt);
            }
            born += life + b.interval.max(0.0);
            generation += 1;
        };
        if age < 0.0 {
            continue;
        }
        let t = age / life;
        let mut p = [0, 1, 2].map(|i| (2.0 * hash(salt, 2 + i as u32) - 1.0) * b.scatter);
        let mut v = [0, 1, 2].map(|i| lerp(b.velocity[i], hash(salt, 5 + i as u32)));
        if b.flags & 0x100000 == 0 {
            // (the velocity pulled along y by the gravity and damped by `(word 14 − 1) × 100` a second: integrated in steps)
            let steps = (age * 60.0).ceil().clamp(1.0, 240.0);
            let dt = age / steps;
            let damp = (b.damping - 1.0) * 100.0;
            for _ in 0..steps as u32 {
                for i in 0..3 {
                    p[i] += v[i] * dt;
                }
                v[1] += b.gravity * dt;
                for c in v.iter_mut() {
                    *c += *c * damp * dt;
                }
            }
        } else {
            p = [0.0; 3];
        }
        let size = lerp(b.size, hash(salt, 8)) * (1.0 + (b.growth - 1.0) * 100.0 * age).max(0.0);
        // (the frame: from the first, or a random one with flag 0x20000, at the rate; wrapped, held or bounced by the mode)
        let frame = if b.frame_mode != 0 {
            let start = if b.flags & 0x20000 != 0 { hash(salt, 9) } else { 0.0 };
            let f = start + b.frame_rate * age;
            match b.frame_mode {
                1 => f.rem_euclid(1.0),
                3 => 1.0 - ((f.rem_euclid(2.0)) - 1.0).abs(),
                _ => f.min(1.0),
            }
        } else if b.flags & 0x20000 != 0 {
            hash(salt, 9)
        } else {
            0.0
        };
        out.push(BState { place: p, velocity: v, size, age: t, frame });
    }
    out
}

/// How far the camera is shaken `t` seconds into a visual at `at` (world, Z up) seen from `eye` (FUN_1010f12a): a ground shake's
/// curve at the fraction of its duration times `(reach − d) / reach`, `d` the eye's distance held to the reach; the strongest of
/// a bundle's.
pub fn shake(v: &Visual, at: [f32; 3], t: f32, eye: [f32; 3]) -> f32 {
    match v {
        Visual::GroundShake { duration, reach, curve } => {
            if t < 0.0 || *duration <= 0.0 || t > *duration || *reach <= 0.0 {
                return 0.0;
            }
            let d = ((eye[0] - at[0]).powi(2) + (eye[1] - at[1]).powi(2) + (eye[2] - at[2]).powi(2)).sqrt().min(*reach);
            mao_formats::gfx::key_curve(curve, t / duration) * (reach - d) / reach
        }
        Visual::Meta(children) => children.iter().map(|c| shake(c, at, t, eye)).fold(0.0, f32::max),
        Visual::Delayed(child, start) => shake(child, at, t - start, eye),
        _ => 0.0,
    }
}

/// `_GfxControlFire_t`'s flames `time` seconds in, for a dynel whose feet are at `feet` (world, Z up) facing `heading`, as
/// FUN_100dbed5 makes them and `GfxVisualSprite2Type0::ProcessSprites` moves them: one each time `rate × τ` passes a whole number
/// (none a life before the duration), at a random point `p` of the unit sphere: placed at `(p.x r, p.z r, 0)` in the dynel's frame
/// (a disc across its facing, `r` from words 11–12), set off by the locator's offset (words 1–3 along the frame's axes),
/// flying along the frame's z backwards (flag 0x100: up) at `|p.y| × word 13 / life`, its width, height and colour running
/// from start to end over its life, pushed by the wind with its push kind. The original's random numbers are hashes of the
/// flame's number. A frame's births are gated by `rand() & word 31` ([`gated_birth`]): with the mask set, the flames come in
/// clumps at the frames let through.
pub fn fire_particles(f: &mao_formats::gfx::Fire, feet: [f32; 3], heading: f32, time: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    if time < 0.0 || f.rate <= 0.0 {
        return out;
    }
    let life = f.life.max(0.01);
    let until = if f.duration >= 0.0 { f.duration - life } else { f32::INFINITY };
    let (sh, ch) = heading.sin_cos();
    // (the dynel's frame in the world: x across, z its facing, y up)
    let (right, forward) = ([ch, -sh, 0.0], [sh, ch, 0.0]);
    let world = |x: f32, y: f32, z: f32| [0, 1, 2].map(|i| right[i] * x + forward[i] * z + if i == 2 { y } else { 0.0 });
    let origin = {
        let o = world(f.place[0], f.place[1], f.place[2]);
        [feet[0] + o[0], feet[1] + o[1], feet[2] + o[2]]
    };
    // (a flame held back by the gate is born up to GATE_FRAMES frames after it was due)
    let lag = if f.mask & 0x7fff != 0 { GATE_FRAMES as f32 * GATE_FRAME } else { 0.0 };
    let first = ((time - life - lag).max(0.0) * f.rate).floor() as u32;
    let last = (time.min(until).max(0.0) * f.rate).floor() as u32;
    for k in first..=last.min(first + 600) {
        if k == 0 {
            continue;
        }
        let born = gated_birth(k as f32 / f.rate, f.mask, 1004);
        if born > time.min(until) {
            continue;
        }
        let age = time - born;
        if !(0.0..life).contains(&age) {
            continue;
        }
        let salt = k.wrapping_mul(1004).wrapping_add(31);
        let r = f.radius.0 + (f.radius.1 - f.radius.0) * hash(salt, 1);
        let (a, z) = (hash(salt, 2) * std::f32::consts::TAU, 2.0 * hash(salt, 3) - 1.0);
        let flat = (1.0 - z * z).max(0.0).sqrt();
        // (a point on the unit sphere: x, y up, z)
        let p = [flat * a.cos(), z, flat * a.sin()];
        let start = world(p[0] * r, p[2] * r, 0.0);
        let speed = p[1].abs() * f.speed / life;
        let v = if f.flags & 0x100 != 0 { [0.0, 0.0, speed] } else { forward.map(|c| -c * speed) };
        let mut position = [0, 1, 2].map(|i| origin[i] + start[i] + v[i] * age);
        if f.push != 0 {
            let strength = (0.1 + 0.9 * hash(salt, 12)) * f.push_strength;
            let (now, _) = wind();
            let steps = 12;
            let mut weight = 0.0;
            for i in 0..steps {
                let tau = (i as f32 + 0.5) / steps as f32 * age;
                weight += push_curve(f.push, push_fraction(v[2] * tau, f.push_heights)) * age / steps as f32;
            }
            for i in 0..3 {
                position[i] += now[i] * strength * weight;
            }
        }
        let t = age / life;
        let lerp = |(a, b): (f32, f32)| a + (b - a) * t;
        let colour = [1, 2, 3, 0].map(|c| f.start[c] + (f.end[c] - f.start[c]) * t);
        out.push(sprite(f.material, t, position, lerp(f.width).max(lerp(f.height)).max(0.0), colour));
    }
    out
}

/// `GfxControlTParticle2_t`'s streaks `time` seconds in about `origin` (world, Z up): each particle of [`bparticles_states`] a
/// `GfxVisualTParticle2` (displaysystem `gfxbparticle.rs` `tp2_draw`): two crossed strips (across the world's up and across
/// that) from its place to its place plus its velocity times `length`, `size` wide at the head and `size / aspect` at the tail,
/// coloured by the head curve and the particle curve at its age, its frame of the material's grid, added with flag 0x200.
pub fn tparticle2_shells(b: &BParticles, length: f32, head_curve: &[(f32, u32)], origin: [f32; 3], time: f32) -> Vec<Shell> {
    let world = |v: [f32; 3]| [v[0], v[2], v[1]];
    let cross = |a: [f32; 3], c: [f32; 3]| [a[1] * c[2] - a[2] * c[1], a[2] * c[0] - a[0] * c[2], a[0] * c[1] - a[1] * c[0]];
    let unit = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l > 1e-6 { Some(v.map(|c| c / l)) } else { None }
    };
    let grid = mao_formats::gfx::material(b.material);
    let mut vertices = Vec::new();
    for s in bparticles_states(b, time) {
        let p = world(s.place);
        let head = [origin[0] + p[0], origin[1] + p[1], origin[2] + p[2]];
        let v = world(s.velocity);
        let tail = [0, 1, 2].map(|i| head[i] + v[i] * length);
        let Some(dir) = unit(v) else { continue };
        let side = unit(cross(dir, [0.0, 0.0, 1.0])).unwrap_or([1.0, 0.0, 0.0]);
        let up = unit(cross(side, dir)).unwrap_or([0.0, 0.0, 1.0]);
        let (hc, tc) = (unpack_argb(colour_curve(head_curve, s.age)), unpack_argb(colour_curve(&b.colours, s.age)));
        let rect = match grid {
            Some((_, cols, rows, first, last)) => {
                let frames = last.saturating_sub(first) as f32 + 1.0;
                let k = first as u32 + (s.frame.clamp(0.0, 0.999) * frames) as u32;
                let (cols, rows) = (cols.max(1) as u32, rows.max(1) as u32);
                [(k % cols) as f32 / cols as f32, (k / cols) as f32 / rows as f32, 1.0 / cols as f32, 1.0 / rows as f32]
            }
            None => [0.0, 0.0, 1.0, 1.0],
        };
        let (wh, wt) = (s.size, s.size / b.aspect.max(1e-3));
        for across in [up, side] {
            let corner = |at: [f32; 3], w: f32, sign: f32, u: f32, v: f32, colour: [f32; 4]| ShellVertex {
                position: [0, 1, 2].map(|i| at[i] + across[i] * w * sign),
                uv: [rect[0] + u * rect[2], rect[1] + v * rect[3]],
                colour,
            };
            let quad = [corner(head, wh, -1.0, 0.0, 1.0, hc), corner(head, wh, 1.0, 1.0, 1.0, hc), corner(tail, wt, -1.0, 0.0, 0.0, tc), corner(tail, wt, 1.0, 1.0, 0.0, tc)];
            vertices.extend(strip_triangles(&quad));
        }
    }
    if vertices.is_empty() {
        return Vec::new();
    }
    vec![Shell { sprite: b.material.max(0) as u16, additive: b.flags & 0x200 != 0, vertices }]
}

/// `GfxVisualBParticle`'s particles `time` seconds in about `at` (world, Z up), for its kind 8 (every template a program names
/// but three, of kind 1), as the constructor (`bp_new`) makes them and `ProcessParticles` / the draw run them: particle k waits
/// `r × 0.2` (the first none) run down at the spin rate (word 16), then pops at a random place within ±the spread of the
/// point (each axis) with a phase of `0.5 + r × 0.5` that runs down at the phase rate (word 17); while it is above 0 its size
/// and alpha are scaled by `sin(phase × π / 2)`; then it is gone. The quad is the run's half sizes about it (drawn a billboard
/// of their mean), coloured by the run's colour, its frame of the material's grid run on at word 38 a second from 0 and back
/// to the first past the last (bounds 1), added with flag 0x200. Not: the quad's turn, the distance fade (words 28–30; zero in
/// the templates programs name), the point on the ground (flag 0x400), the other kinds.
fn bparticle_particles(b: &mao_formats::gfx::BParticle, at: [f32; 3], time: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    if b.kind != 8 || time < 0.0 {
        return out;
    }
    let Some((colour, (across, up))) = b.look(time) else { return out };
    let rgba = shell_colour(colour);
    let cell = |frame: f32| -> Option<[f32; 4]> {
        let (_, cols, rows, first, last) = mao_formats::gfx::material(b.material)?;
        let (first, last) = (first as f32, last as f32);
        let mut f = frame;
        if b.bounds == 1 && f > last && last > first {
            f = first + (f - last).rem_euclid(last - first);
        }
        let k = f.max(0.0) as u32;
        let (cols, rows) = (cols.max(1) as u32, rows.max(1) as u32);
        let (du, dv) = (1.0 / cols as f32, 1.0 / rows as f32);
        Some([(k % cols) as f32 * du, (k / cols) as f32 * dv, du, dv])
    };
    for k in 0..b.count.max(0) as u32 {
        let wait = if k == 0 { 0.0 } else { hash(k, 0x3024) * 0.2 / b.spin.max(0.01) };
        if time < wait {
            continue;
        }
        let phase = 0.5 + hash(k, 0x3025) * 0.5 - b.phase_rate * (time - wait);
        if phase <= 0.0 {
            continue;
        }
        let s = (phase * std::f32::consts::FRAC_PI_2).sin();
        // (the spread in the original's Y-up frame: its y the client's z)
        let off = [0x3026, 0x3027, 0x3028].map(|salt| (2.0 * hash(k, salt) - 1.0) * b.spread);
        let position = [at[0] + off[0], at[1] + off[2], at[2] + off[1]];
        let size = (across + up) * s;
        let colour = [rgba[0], rgba[1], rgba[2], rgba[3] * s];
        let mut p = Particle::dot(position, size.max(0.0), colour);
        if let Some(rect) = cell(b.frame_rate * time) {
            p.sprite = b.material as u16;
            p.rect = rect;
        }
        out.push(p);
    }
    out
}

/// A particle cut from a material's sprite sheet (`mao_formats::gfx::MATERIALS`), `t` (0 to 1) of the way through the sheet's frames; a
/// material that is not known gives a soft dot.
fn sprite(material: i32, t: f32, position: [f32; 3], size: f32, colour: [f32; 4]) -> Particle {
    match mao_formats::gfx::material(material) {
        Some((_, cols, rows, first, last)) => {
            let frames = (last.saturating_sub(first)) as f32 + 1.0;
            let frame = first as u32 + (t.clamp(0.0, 0.999) * frames).floor() as u32;
            let (col, row) = (frame % cols.max(1) as u32, frame / cols.max(1) as u32);
            let (du, dv) = (1.0 / cols.max(1) as f32, 1.0 / rows.max(1) as f32);
            Particle { position, size, colour, sprite: material as u16, rect: [col as f32 * du, row as f32 * dv, du, dv], right: [0.0; 3], up: [0.0; 3], spin: 0.0, blended: false, tall: 0.0, puff: None }
        }
        None => Particle::dot(position, size, colour),
    }
}

/// `Setupf/animcalibration.txt`: for a creature's mesh and one of its movement animations (both as the instance numbers of their
/// database objects) the factor the original plays the animation's speed with (the wolf walks at 0.7 and runs at 0.5, the sparrow's
/// flight is 1.2). Set once when the game is known.
static CALIBRATION: std::sync::OnceLock<std::collections::HashMap<(u32, u32), f32>> = std::sync::OnceLock::new();

/// Reads the lines `mesh animation factor` (tab separated; `#` starts a comment).
pub fn parse_calibration(text: &str) -> std::collections::HashMap<(u32, u32), f32> {
    text.lines()
        .filter(|l| !l.trim_start().starts_with('#'))
        .filter_map(|l| {
            let mut w = l.split_whitespace();
            Some(((w.next()?.parse().ok()?, w.next()?.parse().ok()?), w.next()?.parse().ok()?))
        })
        .collect()
}

/// Loads the calibration of the game in `game` (once).
pub fn load_calibration(game: &str) {
    let _ = CALIBRATION.set(mao_formats::files::read_to_string(std::path::Path::new(game).join("Setupf").join("animcalibration.txt")).map(|t| parse_calibration(&t)).unwrap_or_default());
}

/// The playback factor of a creature's animation (1 when the file does not list it).
pub fn calibration(mesh: u32, animation: u32) -> f32 {
    CALIBRATION.get().and_then(|t| t.get(&(mesh, animation))).copied().unwrap_or(1.0)
}

/// The step of a placeholder's angle (0x10168fc8): the cord gets a link and the flare runs once each time the point has turned
/// this far.
const RING_STEP: f32 = 0.45;
/// The frame the placeholder's children run their clocks by: they run once a step, by the frame's step, so their clocks follow
/// the frame rate; the effects were made at 30 a second.
const RING_FRAME: f32 = 1.0 / 30.0;
/// A cord link's drift a run: the frame's step held to 0.01..0.025 (0x10161994, 0x1016c558): 0.025 at 30 a second.
const RING_DRIFT: f32 = 0.025;
/// The links a cord draws (`GfxVisualCord4`'s list).
const RING_LINKS: u32 = 32;

/// One placeholder's ring `t` seconds into its pulse, about `centre` (world, Z up) at `radius`, as the original makes it:
/// `_GfxControlBuffPlaceHolder_t`'s run (FUN_100d52c3) turns its point at word 23 rad/s and, for each 0.45 rad of turn
/// (`(target - angle) / 0.45` whole steps a frame: none at all when the spin is negative, the reason the left limb's ring of
/// every pair never shows), moves the angle on a step and hands the new point to its children: the cord (FUN_100d69d8 lays a
/// link there with FUN_100d6323 while its clock is under its duration less its life) and the flare (whose rate is 0 in every
/// template, so nothing). The cord's run (FUN_100d5f5a) moves each link by its offset from the ring's centre times the clamped
/// step (so the ring widens as it fades) and sets its alpha to `life left / life`; `GfxVisualCord4` draws a ribbon twice the
/// link width through the newest 32 links. The placeholder ends with its duration (word 8) and takes its children with it.
fn ring(out: &mut Vec<Particle>, centre: [f32; 3], radius: f32, helix: &Helix, colour: [f32; 3], t: f32) {
    ring_in(out, centre, [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]], radius, helix, colour, t)
}

/// [`ring`] in the plane of `axes` about `centre` (world, Z up): the two directions its angle runs from and to, each as
/// long as a metre of the ring's frame is in the world (a standing body's level ring: east and north, a metre each).
fn ring_in(out: &mut Vec<Particle>, centre: [f32; 3], axes: [[f32; 3]; 2], radius: f32, helix: &Helix, colour: [f32; 3], t: f32) {
    ring_laid(out, centre, axes, radius, helix, colour, t, false)
}

/// [`ring_in`]; `round` for a ring round a whole creature's body ([`BodyFit`]), whose links lie far apart: the ribbon
/// follows the ring's curve between them, where a small ring's runs straight from link to link as the original's cord
/// does, and its sprites lie closer, so the long ribbon reads as one.
#[allow(clippy::too_many_arguments)]
fn ring_laid(out: &mut Vec<Particle>, centre: [f32; 3], axes: [[f32; 3]; 2], radius: f32, helix: &Helix, colour: [f32; 3], t: f32, round: bool) {
    if helix.spin <= 0.0 || t < 0.0 || t >= helix.life {
        return;
    }
    let now = (t * helix.spin / RING_STEP).floor() as u32;
    let (width, life) = (helix.ribbon_width.max(0.005), helix.ribbon_life.max(0.05));
    let place = |angle: f32, out_by: f32| {
        let (along, across) = (out_by * angle.cos(), out_by * angle.sin());
        [0, 1, 2].map(|k| centre[k] + axes[0][k] * along + axes[1][k] * across)
    };
    // (each link: where it is, how much of its life is left, and its angle and distance from the centre)
    let mut links: Vec<([f32; 3], f32, (f32, f32))> = Vec::new();
    for n in (1..=now).rev().take(RING_LINKS as usize) {
        // (the cord's clock when this link was laid, and the link's age, both in steps of a frame)
        let clock = n as f32 * RING_FRAME;
        if helix.ribbon_duration >= 0.0 && clock >= helix.ribbon_duration - life {
            continue;
        }
        let steps = now - n;
        let age = steps as f32 * RING_FRAME;
        if age >= life {
            break;
        }
        let angle = helix.phase + n as f32 * RING_STEP;
        let out_by = radius * (1.0 + RING_DRIFT * steps as f32);
        links.push((place(angle, out_by), (life - age) / life, (angle, out_by)));
    }
    // (the ribbon: sprites along each segment, as wide as the ribbon, close enough to join)
    for pair in links.windows(2) {
        let ((a, fa, (angle_a, out_a)), (b, fb, (angle_b, out_b))) = (pair[0], pair[1]);
        let length = ((b[0] - a[0]).powi(2) + (b[1] - a[1]).powi(2) + (b[2] - a[2]).powi(2)).sqrt();
        let pieces = if round { ((length / (width * 0.5)).ceil() as u32).clamp(1, 64) } else { ((length / width).ceil() as u32).clamp(1, 8) };
        for i in 0..pieces {
            let u = i as f32 / pieces as f32;
            let at = if round { place(angle_a + (angle_b - angle_a) * u, out_a + (out_b - out_a) * u) } else { [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * u) };
            let alpha = fa + (fb - fa) * u;
            out.push(sprite(helix.ribbon_material, 0.0, at, width * 2.0, [colour[0], colour[1], colour[2], alpha]));
        }
    }
    if let [(only, alpha, _)] = links.as_slice() {
        out.push(sprite(helix.ribbon_material, 0.0, *only, width * 2.0, [colour[0], colour[1], colour[2], *alpha]));
    }
}

/// Where a placeholder's ring lies on a posed body whose bone or attractor frame is `at` ([`Locator::attractor`]), as the
/// original's cord takes it (FUN_100d67a4 makes the cord's locator from the template's words, FUN_10106193 its frame each
/// frame): the frame is the template's turn times the bone's, its rows as long as the bone's (a grown body's ring grows with
/// it); the centre is the bone's origin and `offset` along the turned frame's third axis; the ring's angle runs from the
/// first axis to the second (FUN_100d52c3 hands the cord `(cos, sin, 0)` times the radius in that frame). Gives the centre
/// (world, Z up) and those two axes at the frame's scale, for [`ring_in`]. Not: the character's `Scale` stat over 100 the
/// original also grows the ring by (+0x94).
pub fn ring_frame(helix: &Helix, offset: f32, at: &Locator) -> ([f32; 3], [[f32; 3]; 2]) {
    let turn = locator_turn(helix.turn, helix.turn_reversed);
    // (a row of the turned frame in the world, Z up, at the frame's scale)
    let row = |i: usize| {
        let r = [0, 1, 2].map(|j| turn[i][0] * at.axes[0][j] + turn[i][1] * at.axes[1][j] + turn[i][2] * at.axes[2][j]);
        [r[0] * at.scale, r[2] * at.scale, r[1] * at.scale]
    };
    let third = row(2);
    ([0, 1, 2].map(|k| at.origin[k] + third[k] * offset), [row(0), row(1)])
}

/// A person's height, in metres: what the standing figures of [`anchor`] are measured against, for [`BodyFit`].
const PERSON_HEIGHT: f32 = 1.8;

/// A posed creature's body as the buff rings wrap it where it has no bone by the name a ring is made at. Our own, not
/// the original's: its locator (FUN_10105e6d) takes the head's attractor for every bone a body lacks, and a creature's
/// skeleton has none by a person's names (a leet's bones are `Bone01` to `Bone25`), so every ring of every running
/// program lay at the head, each turned its own way: a collar and a knot of ribbon over it (the user's test of
/// 2026-12-22, "polymorph aura isn't right"). Here each such ring lies level round the body's middle, an oval as wide and
/// as long as the body, as high up the body as its bone is up a standing person.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BodyFit {
    /// The middle of the body, on the ground it stands on (world, Z up).
    pub centre: [f32; 3],
    /// How high the body reaches above that.
    pub height: f32,
    /// The body's right and its forward (world, level, unit).
    pub axes: [[f32; 3]; 2],
    /// How far the body reaches from its middle along each.
    pub half: [f32; 2],
}

impl BodyFit {
    /// Of a posed body's points (world, Z up) standing at `feet` and facing `heading`; none without points. The middle
    /// is the points' mean and the reach twice their mean distance from it along each axis (a body filled evenly reaches
    /// that far), so a thin tail or a lifted wing does not move or widen the rings as the far ends of a box would.
    pub fn of(points: &[[f32; 3]], feet: [f32; 3], heading: f32) -> Option<BodyFit> {
        if points.is_empty() {
            return None;
        }
        let n = points.len() as f32;
        let (right, forward) = ([heading.cos(), -heading.sin(), 0.0], [heading.sin(), heading.cos(), 0.0]);
        let mean = [0, 1].map(|k| points.iter().map(|p| p[k]).sum::<f32>() / n);
        let reach = |axis: [f32; 3]| {
            let along = |p: &[f32; 3]| (p[0] - mean[0]) * axis[0] + (p[1] - mean[1]) * axis[1];
            (points.iter().map(|p| along(p).abs()).sum::<f32>() / n * 2.0).max(0.05)
        };
        let height = points.iter().map(|p| p[2] - feet[2]).fold(0.0, f32::max).max(0.1);
        Some(BodyFit { centre: [mean[0], mean[1], feet[2]], height, axes: [right, forward], half: [reach(right), reach(forward)] })
    }

    /// Where the ring of a placeholder made at `attach` lies round this body: its centre and its two axes for
    /// [`ring_in`] at radius 1, and how much thinner or wider than a person's its ribbon is. `offset` and `radius` are
    /// the template's for a person ([`Helix::fit`]): the height is the standing figure's of [`anchor`] with the offset
    /// along its bone, as a share of a person's height; a wider ring stands further off the body (from its reach to
    /// 1.2 times it; the ring widens by three eighths more as it fades, [`ring_in`]); the ribbon goes by the root of the
    /// body's height over a person's, so a small body's rings stay ribbons.
    fn ring(&self, attach: i32, offset: f32, radius: f32) -> ([f32; 3], [[f32; 3]; 2], f32) {
        let (height, _, dir) = anchor(attach);
        let up = ((height - dir * offset) / PERSON_HEIGHT).clamp(0.05, 1.0);
        let out = 1.0 + 0.2 * (radius / 0.5).clamp(0.0, 1.0);
        let axis = |k: usize| self.axes[k].map(|c| c * self.half[k] * out);
        ([self.centre[0], self.centre[1], self.centre[2] + up * self.height], [axis(0), axis(1)], (self.height / PERSON_HEIGHT).sqrt().clamp(0.5, 2.0))
    }
}

/// How a posed creature's body takes the buff rings: `bone` gives the frame of the bone or attractor a ring is made at
/// when the body has it ([`Locator::named`]; the ring lies in it, [`ring_frame`]), and `fit` is the body the others
/// wrap ([`BodyFit`]); with neither, no ring.
#[derive(Clone, Copy)]
pub struct CreatureRings<'a> {
    pub bone: &'a dyn Fn(i32) -> Option<Locator>,
    pub fit: Option<BodyFit>,
}

/// A posed creature body's own frames for the buff rings ([`CreatureRings`]); none for a body whose rings sit by the
/// standing figures of [`anchor`] (a player's own body).
pub type RingFrames<'a> = Option<CreatureRings<'a>>;

/// A spell's flight and landing: the tracer's spiral travels from the caster to the target, then the hit effect's spiral stands at the
/// target (the effects are spirals of their own, tinted: see `Gfx::aura`).
#[derive(Clone, Debug, PartialEq)]
pub struct Shot {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub tracer: Option<Visual>,
    pub hit: Option<Visual>,
}

/// What the toggles of an effect go by: whether the body's vehicle is moving forward now, and how long ago it last began to.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Motion {
    pub moving: bool,
    pub started: Option<f32>,
}

/// The toggle's playfield test (FUN_101125ed) for the current playfield, `playfield` its number and its record's first flag
/// word (`RDBPlayfield_t` +0x1c and +0x50, `playfield::flag_words`'s first): the flags must meet the toggle's mask (any
/// playfield when the mask is 0); then with flag 0x800 a playfield not in the list passes, without it only one in the list.
pub fn toggle_passes(flags: u32, mask: u32, places: &[i32], playfield: (u32, u32)) -> bool {
    if mask != 0 && playfield.1 & mask == 0 {
        return false;
    }
    let listed = places.iter().any(|&p| p as u32 == playfield.0);
    if flags & 0x800 != 0 { !listed } else { listed }
}

/// An effect `age` seconds in with its toggles (kind 3036, `GfxControlToggle_t`, FUN_10112952) resolved by `motion`: each
/// toggle whose playfield test passes ([`toggle_passes`] on `playfield`, the current playfield's number and first flag word)
/// becomes its child started at the toggle's start (0) or, with flag 0x2000, when the vehicle last began to move forward
/// (`motion.started`, in the effect's time; none before that, and with 0x8000 none while it is not moving); else it is
/// dropped. Without 0x2000 but with 0x400 the child is made again as soon as it ends (FUN_10112952 deletes the finished
/// child and, with 0x400, keeps running, so its next frame makes a new one): it restarts every life of the child's.
pub fn resolve_toggles(v: &Visual, age: f32, motion: &Motion, playfield: (u32, u32)) -> Visual {
    match v {
        Visual::Toggle { child, flags, mask, places } => {
            let passes = toggle_passes(*flags, *mask, places, playfield);
            let child = resolve_toggles(child, age, motion, playfield);
            if !passes {
                return Visual::Meta(Vec::new());
            }
            if flags & 0x2000 == 0 {
                let life = pulse_timing(&child).1;
                if flags & 0x400 != 0 && life > 0.0 && age >= life {
                    return Visual::Delayed(Box::new(child), (age / life).floor() * life);
                }
                return child;
            }
            match motion.started {
                // (a vehicle already moving when the effect began starts the child at once)
                Some(since) if motion.moving || flags & 0x8000 == 0 => Visual::Delayed(Box::new(child), since.max(0.0)),
                _ => Visual::Meta(Vec::new()),
            }
        }
        Visual::Meta(children) => Visual::Meta(children.iter().map(|c| resolve_toggles(c, age, motion, playfield)).collect()),
        other => other.clone(),
    }
}

/// The streaks a tracer visual runs (itself, or a bundle's children's).
pub fn visual_tracers(v: &Visual) -> Vec<&Tracer5> {
    match v {
        Visual::Tracer5(t) => vec![t],
        Visual::Meta(children) => children.iter().flat_map(visual_tracers).collect(),
        Visual::Delayed(child, _) => visual_tracers(child),
        _ => Vec::new(),
    }
}

/// The wrecks a visual leaves, each with the seconds into its run it is made at (itself, a bundle's children's, a
/// sequence's at their starts): `_GfxControlMesh_t`, kind 3010.
pub fn visual_wrecks(v: &Visual) -> Vec<(&Wreck, f32)> {
    match v {
        Visual::Wreck(w) => vec![(w, 0.0)],
        Visual::Meta(children) => children.iter().flat_map(visual_wrecks).collect(),
        Visual::Delayed(child, start) => visual_wrecks(child).into_iter().map(|(w, t)| (w, t + start)).collect(),
        _ => Vec::new(),
    }
}

/// The beams a tracer visual draws (itself, or a bundle's children's).
pub fn visual_beams(v: &Visual) -> Vec<&Tracer> {
    match v {
        Visual::Tracer(t) => vec![t],
        Visual::Meta(children) => children.iter().flat_map(visual_beams).collect(),
        Visual::Delayed(child, _) => visual_beams(child),
        _ => Vec::new(),
    }
}

/// The radius and the colour (red, green, blue) of one pass of `GfxVisualCylinderLaser`'s draw (FUN_10010472, displaysystem
/// `gfxbeams.rs`): passes 0 to 5 the radius by 8 to 3 eighths in the colour a quarter as bright, pass 6 a quarter of the
/// radius and pass 7 an eighth in the colour itself, any other the radius in the quarter colour.
pub fn laser_pass(radius: f32, colour: u32, pass: i32) -> (f32, [f32; 3]) {
    let channels = |c: u32| [(c >> 16) & 0xff, (c >> 8) & 0xff, c & 0xff].map(|x| x as f32 / 255.0);
    let quarter = channels((colour >> 2) & 0x3f3f3f);
    match pass {
        0..=5 => (radius * (8 - pass) as f32 * 0.125, quarter),
        6 => ((radius + radius) * 0.125, channels(colour)),
        7 => (radius * 0.125, channels(colour)),
        _ => (radius, quarter),
    }
}

/// `_GfxControlTracer_t`'s beam `age` seconds after it was made, from `from` to `to` (world, Z up), as FUN_100fddab places
/// its `GfxVisualCylinderLaser` and that draws itself (FUN_10010472): a cylinder of 16 sides about the line, from the
/// beam's near end to its far end (`Tracer::span`), once for each pass from the first down to the last ([`laser_pass`]: a
/// narrower pass is as much shorter at either end as its radius is smaller), with a fan closing each end (the near end's
/// edge black and its fan left out with the template's word 19). Untextured and added to the scene: the original draws
/// with the source whole and the destination by one less the source's alpha, the passes' alpha 0 (pass 7's is a half,
/// which dims what is behind it by as much: added here like the others; neither of the game's templates has that pass).
pub fn tracer_shells(t: &Tracer, from: [f32; 3], to: [f32; 3], age: f32) -> Vec<Shell> {
    const SIDES: usize = 16;
    let d = [0, 1, 2].map(|k| to[k] - from[k]);
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    let Some((near, far)) = t.span(length, age) else { return Vec::new() };
    let dir = d.map(|c| c / length);
    // (the frame across the line, any two directions square to it: `_GfxControl_t::FindPerpendicular`)
    let up = if dir[2].abs() < 0.99 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let unit = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        v.map(|c| c / l.max(1e-9))
    };
    let x = unit([dir[1] * up[2] - dir[2] * up[1], dir[2] * up[0] - dir[0] * up[2], dir[0] * up[1] - dir[1] * up[0]]);
    let z = [dir[1] * x[2] - dir[2] * x[1], dir[2] * x[0] - dir[0] * x[2], dir[0] * x[1] - dir[1] * x[0]];
    let ring: Vec<(f32, f32)> = (0..=SIDES).map(|k| (k as f32 / SIDES as f32 * std::f32::consts::TAU).sin_cos()).collect();
    let mut out = Vec::new();
    // (from the first pass down to the last; a template's own numbers, so no more than the eight passes the draw tells apart
    // and one of any other)
    for pass in (t.passes.1.max(-1)..=t.passes.0.min(8)).rev() {
        let (r, tone) = laser_pass(t.radius, t.colour, pass);
        let given = t.radius - r;
        let (lo, hi) = (near + given, far - given);
        let colour = [tone[0], tone[1], tone[2], 1.0];
        let edge = if t.black { [0.0, 0.0, 0.0, 1.0] } else { colour };
        let at = |k: usize, s: f32| {
            let (sin, cos) = ring[k];
            [0, 1, 2].map(|i| from[i] + dir[i] * s + (x[i] * cos + z[i] * sin) * r)
        };
        let on_line = |s: f32| [0, 1, 2].map(|i| from[i] + dir[i] * s);
        let vertex = |position: [f32; 3], colour: [f32; 4]| ShellVertex { position, uv: [0.0, 0.0], colour };
        let mut strip = Vec::with_capacity(SIDES * 2 + 2);
        for k in 0..=SIDES {
            strip.push(vertex(at(k, lo), edge));
            strip.push(vertex(at(k, hi), colour));
        }
        let mut vertices = strip_triangles(&strip);
        for s in [lo, hi].into_iter().skip(usize::from(t.black)) {
            for k in 0..SIDES {
                vertices.extend([vertex(on_line(s), colour), vertex(at(k, s), colour), vertex(at(k + 1, s), colour)]);
            }
        }
        out.push(Shell { sprite: NO_SPRITE, additive: true, vertices });
    }
    out
}

/// A tracer made between two bodies, each end at an attach point of its body (the hit location of
/// `_EffectHandler_t::NewHitLocation`, FUN_10105320: a locator on each dynel at its attach point, their places taken once
/// as it is made): `from` and `to` are where the two stand (world, Z up), `attach` their attach points, `visual` the
/// effect. The frame finds the points on the posed bodies and flies it as a [`Shot`].
#[derive(Clone, Debug, PartialEq)]
pub struct Bolt {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub attach: (i32, i32),
    pub visual: Visual,
}

/// The streak models a tracer visual flies (itself, or a bundle's children's).
pub fn visual_tracer1s(v: &Visual) -> Vec<&Tracer1> {
    match v {
        Visual::Tracer1(t) => vec![t],
        Visual::Meta(children) => children.iter().flat_map(visual_tracer1s).collect(),
        Visual::Delayed(child, _) => visual_tracer1s(child),
        _ => Vec::new(),
    }
}

/// `_GfxControlTracer1_t`'s model at `at` (world, Z up) flying along `dir` (a unit vector), seen from `eye`, as shells
/// (FUN_100fe545's streaks in `GfxVisualFlareType0`, displaysystem `gfxflare.rs`): the frame FUN_100fe9f9 builds (z along the
/// flight, y a perpendicular: here the one nearest up, x across them) turned by the locator's turn (words 4–6) and set off by
/// its offset (words 1–3) along the turned rows; each pair of points a streak, in each of the copies turned `k 2π / copies`
/// about the model's y axis; each streak a quad facing the camera from its head to its tail, `size` to either side and beyond
/// each end, its texture the material's first frame, its colour the template's, added.
pub fn tracer1_shells(t: &Tracer1, at: [f32; 3], dir: [f32; 3], eye: [f32; 3]) -> Vec<Shell> {
    let cross = |a: [f32; 3], b: [f32; 3]| [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
    let unit = |v: [f32; 3]| {
        let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        if l > 1e-6 { v.map(|c| c / l) } else { v }
    };
    // (the flight frame's rows: x, y, z, in the world)
    let z = unit(dir);
    let up = if z[2].abs() < 0.99 { [0.0, 0.0, 1.0] } else { [1.0, 0.0, 0.0] };
    let y = unit([0, 1, 2].map(|k| up[k] - z[k] * (up[0] * z[0] + up[1] * z[1] + up[2] * z[2])));
    let x = cross(y, z);
    let frame = [x, y, z];
    let turn = locator_turn(t.turn, t.flags & 4 != 0);
    let rows: [[f32; 3]; 3] = [0, 1, 2].map(|i| [0, 1, 2].map(|k| turn[i][0] * frame[0][k] + turn[i][1] * frame[1][k] + turn[i][2] * frame[2][k]));
    let origin = [0, 1, 2].map(|k| at[k] + rows[0][k] * t.place[0] + rows[1][k] * t.place[1] + rows[2][k] * t.place[2]);
    let world = |p: [f32; 3]| [0, 1, 2].map(|k| origin[k] + rows[0][k] * p[0] + rows[1][k] * p[1] + rows[2][k] * p[2]);
    let cell = match mao_formats::gfx::material(t.material) {
        Some((_, cols, rows, first, _)) => {
            let (cols, rows_n) = (cols.max(1) as u32, rows.max(1) as u32);
            let (du, dv) = (1.0 / cols as f32, 1.0 / rows_n as f32);
            [(first as u32 % cols) as f32 * du, (first as u32 / cols) as f32 * dv, du, dv]
        }
        None => [0.0, 0.0, 1.0, 1.0],
    };
    let colour = shell_colour(t.colour);
    let copies = t.copies.max(1);
    let mut vertices = Vec::new();
    for k in 0..copies {
        let (s, c) = (k as f32 / copies as f32 * std::f32::consts::TAU).sin_cos();
        let spin = |p: [f32; 3]| [p[0] * c - p[2] * s, p[1], p[0] * s + p[2] * c];
        for (head, tail) in &t.streaks {
            let (h, l) = (world(spin(*head)), world(spin(*tail)));
            let along = unit([0, 1, 2].map(|i| l[i] - h[i]));
            let mid = [0, 1, 2].map(|i| (h[i] + l[i]) / 2.0);
            let side = unit(cross(along, [0, 1, 2].map(|i| eye[i] - mid[i]))).map(|q| q * t.size);
            let a = [0, 1, 2].map(|i| h[i] - along[i] * t.size);
            let b = [0, 1, 2].map(|i| l[i] + along[i] * t.size);
            let corner = |p: [f32; 3], sign: f32, u: f32, v: f32| ShellVertex {
                position: [0, 1, 2].map(|i| p[i] + side[i] * sign),
                uv: [cell[0] + u * cell[2], cell[1] + v * cell[3]],
                colour,
            };
            let quad = [corner(a, -1.0, 0.0, 0.0), corner(a, 1.0, 1.0, 0.0), corner(b, -1.0, 0.0, 1.0), corner(b, 1.0, 1.0, 1.0)];
            vertices.extend(strip_triangles(&quad));
        }
    }
    if vertices.is_empty() {
        return Vec::new();
    }
    vec![Shell { sprite: t.material.max(0) as u16, additive: true, vertices }]
}

/// `_GfxControlTracer5_t`'s streak `age` seconds after the cast, from `from` to `to` (world, Z up), seen from `eye`, as
/// FUN_1010065a moves its three links and `GfxVisualCord4` draws them (displaysystem `gfxcord.rs`): the head `speed × age` along
/// the line (at most five lengths a second), the lead link `lead` beyond it, both kept to the target, the third at the caster;
/// none once the head is at the target. A ribbon through them, each link `width` to either side across the line as the camera
/// sees it, in the colour, its texture across it 0 to 1 and along it by the links' life left (`1 − 0.001` at the head and the
/// lead, 0 at the caster), added.
pub fn tracer5_shell(t: &Tracer5, from: [f32; 3], to: [f32; 3], age: f32, eye: [f32; 3]) -> Option<Shell> {
    let d = [0, 1, 2].map(|k| to[k] - from[k]);
    let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
    if length < 0.01 || age < 0.0 {
        return None;
    }
    let speed = t.speed.min(length * 5.0);
    let head = (speed * age).max(0.0);
    if head >= length {
        return None;
    }
    let lead = (head + t.lead).min(length);
    let dir = d.map(|c| c / length);
    let at = |s: f32| [0, 1, 2].map(|k| from[k] + dir[k] * s);
    let links = [(at(lead), 1.0 - 0.001), (at(head), 1.0 - 0.001), (from, 0.0)];
    let colour = shell_colour(t.colour);
    let across = |p: [f32; 3]| {
        let view = [0, 1, 2].map(|k| eye[k] - p[k]);
        let c = [dir[1] * view[2] - dir[2] * view[1], dir[2] * view[0] - dir[0] * view[2], dir[0] * view[1] - dir[1] * view[0]];
        let l = (c[0] * c[0] + c[1] * c[1] + c[2] * c[2]).sqrt();
        if l > 1e-6 { c.map(|x| x / l * t.width) } else { [t.width, 0.0, 0.0] }
    };
    let mut strip = Vec::new();
    for (p, v) in links {
        let s = across(p);
        strip.push(ShellVertex { position: [0, 1, 2].map(|k| p[k] - s[k]), uv: [0.0, v], colour });
        strip.push(ShellVertex { position: [0, 1, 2].map(|k| p[k] + s[k]), uv: [1.0, v], colour });
    }
    Some(Shell { sprite: t.material.max(0) as u16, additive: true, vertices: strip_triangles(&strip) })
}

/// How long the tracer flies and how long the hit effect stays (seconds).
pub const FLIGHT: f32 = 0.45;
const LANDING: f32 = 1.4;

impl Shot {
    /// The shot's streaks (`tracer5_shell`) `age` seconds after the cast, seen from `eye`.
    pub fn shells(&self, age: f32, eye: [f32; 3]) -> Vec<Shell> {
        let Some(tracer) = &self.tracer else { return Vec::new() };
        if self.from == self.to {
            return Vec::new();
        }
        let mut out: Vec<Shell> = visual_tracers(tracer).into_iter().filter_map(|t| tracer5_shell(t, self.from, self.to, age, eye)).collect();
        // (the round beams, which run their own time: see `lasts`)
        for t in visual_beams(tracer) {
            out.extend(tracer_shells(t, self.from, self.to, age));
        }
        // (the streak models flown along the line over the client's flight, gone on landing)
        if age < FLIGHT {
            let d = [0, 1, 2].map(|k| self.to[k] - self.from[k]);
            let at = [0, 1, 2].map(|k| self.from[k] + d[k] * age / FLIGHT);
            for t in visual_tracer1s(tracer) {
                out.extend(tracer1_shells(t, at, d, eye));
            }
        }
        out
    }

    pub fn lasts(&self) -> f32 {
        // (a hit that runs longer, such as a shock wave's rings, is let run, up to ten seconds)
        fn rings(v: &Visual) -> f32 {
            match v {
                Visual::ShockWave(s) => s.length(),
                Visual::VulcanRocks(_) => ROCKS_LAST,
                Visual::TParticle(p) => p.duration.max(0.0),
                Visual::SkyFlash(s) => s.length(),
                Visual::CrazyCone(c) => c.length(),
                Visual::GroundShake { duration, .. } => duration.max(0.0),
                Visual::GroundGrid(g) => g.duration.max(0.0),
                Visual::Spiral2(s) => s.duration.max(0.0),
                Visual::Meta(children) => children.iter().map(rings).fold(0.0, f32::max),
                _ => 0.0,
            }
        }
        // (a round beam runs its own time, kind 1013: the tower sites' lightning stands ten seconds)
        let d = [0, 1, 2].map(|k| self.to[k] - self.from[k]);
        let length = (d[0] * d[0] + d[1] * d[1] + d[2] * d[2]).sqrt();
        let beams = self.tracer.as_ref().map_or(0.0, |t| visual_beams(t).iter().map(|b| b.lasts(length)).fold(0.0, f32::max));
        (FLIGHT + LANDING.max(self.hit.as_ref().map_or(0.0, |h| rings(h).min(10.0)))).max(beams)
    }

    /// The sparks of the shot `age` seconds after it was cast; `body` is the target's posed surface when it is known (the hits
    /// thrown from it, Stars mode 15, use it).
    #[cfg(test)]
    pub fn particles(&self, age: f32, body: Option<Body>) -> Vec<Particle> {
        self.particles_on(age, body, &|_| None)
    }

    /// [`Shot::particles`] with the places of the target's attach points when its posed body is known (see [`body_place`]): the
    /// hit is made where its attach point is on the body, as the original's locator finds it (FUN_10106591).
    pub fn particles_on(&self, age: f32, body: Option<Body>, place: &dyn Fn(i32) -> Option<[f32; 3]>) -> Vec<Particle> {
        let mut out = Vec::new();
        let travelling = self.from != self.to;
        if let (Some(tracer), true) = (&self.tracer, travelling && age < FLIGHT) {
            match tracer {
                // (the cords span the whole line of flight for the tracer's duration)
                Visual::Cords(c) => out.extend(cords_particles(c, self.from, self.to, age)),
                // (a nano dragged along the line at its own speed, its sprites laid along the way)
                Visual::Tracer3(t) => out.extend(tracer3_particles(t, self.from, self.to, age)),
                _ => {
                    let t = age / FLIGHT;
                    let at = [0, 1, 2].map(|i| self.from[i] + (self.to[i] - self.from[i]) * t);
                    out.extend(visual_particles(tracer, [at[0], at[1], at[2] - 0.25], age, Reach::Small));
                }
            }
        }
        let landed = if travelling { age - FLIGHT } else { age };
        // (the hit's particles as its own controls fade them: no fade in or out of the client's own)
        if let (Some(hit), true) = (&self.hit, (0.0..LANDING).contains(&landed)) {
            let from_body = match (hit, &body) {
                (Visual::Stars(s), Some(b)) if s.mode == 15 => Some(stars_off_body(s, b, landed)),
                _ => None,
            };
            out.extend(from_body.unwrap_or_else(|| visual_particles_on(hit, [self.to[0], self.to[1], self.to[2] - 1.0], landed, Reach::Medium, place)));
        }
        out
    }
}

/// How big a visual is drawn: a whole body's buff, a spell landing on a target, or a tracer in flight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Reach {
    Body,
    Medium,
    Small,
}

/// The sparks of any visual at `time` seconds with its feet (or centre, for a ball and a flash) at `feet`.
pub fn visual_particles(v: &Visual, feet: [f32; 3], time: f32, reach: Reach) -> Vec<Particle> {
    visual_particles_on(v, feet, time, reach, &|_| None)
}

/// [`visual_particles`] on a body whose attach points' places are known (`place`, see [`body_place`]): a visual made at an attach
/// point is made where that point is on the posed body (the original's locator, FUN_10106591 / FUN_10105e6d, each frame), and at
/// the standing figures of [`anchor`] above `feet` only when the place is not known.
pub fn visual_particles_on(v: &Visual, feet: [f32; 3], time: f32, reach: Reach, place: &dyn Fn(i32) -> Option<[f32; 3]>) -> Vec<Particle> {
    // (the attach point's place: a tracer carries the point itself)
    let on = |attach: i32| match reach {
        Reach::Small => feet,
        _ => place(attach).unwrap_or([feet[0], feet[1], feet[2] + anchor(attach).0]),
    };
    match v {
        // (the attach point's height on a standing body; a tracer carries the point itself)
        Visual::Stars(s) => {
            // (mode 22 runs over the body's edges from the feet)
            let centre = if s.mode == 22 { feet } else { on(s.attach) };
            stars_particles(s, centre, time, false)
        }
        Visual::Sparks(s) => sparks_particles(s, on(s.attach), time),
        // (bends the target's mesh instead: see `deform_parts`)
        Visual::Deform(_) => Vec::new(),
        // (needs both ends of its line: `Shot::particles` draws it; alone, a short cord up from the point)
        Visual::Cords(c) => cords_particles(c, feet, [feet[0], feet[1], feet[2] + 1.0], time),
        // (the locator's point is the feet; the turn is drawn from the point so one effect keeps its turn)
        Visual::VolGrid(g) => volgrid_particles(g, feet, time, feet[0].to_bits() ^ feet[1].to_bits().rotate_left(13)),
        Visual::BParticles(b) => bparticles(b, on(b.attach), time),
        // (a streak along a shot's line: see `tracer5_shell`, `tracer1_shells`, `tracer3_particles`)
        Visual::Tracer5(_) | Visual::Tracer1(_) | Visual::Tracer3(_) | Visual::Tracer(_) => Vec::new(),
        // (a mesh the frame stands where the hit landed: see `visual_wrecks`)
        Visual::Wreck(_) => Vec::new(),
        // (crossed strips and cones: see `tparticle_shells`, `skyflash_shells`)
        Visual::TParticle(_) | Visual::SkyFlash(_) | Visual::CrazyCone(_) | Visual::Spiral2(_) | Visual::TParticle2 { .. } | Visual::GroundGrid(_) => Vec::new(),
        // (strips climbing from the point, ribbons back along where it has been: see `vein_shells`, `trail_shells`)
        Visual::Vein(_) | Visual::Trail(_) => Vec::new(),
        Visual::Fire(f) => fire_particles(f, feet, 0.0, time),
        // (it shakes the camera: see `shake`)
        Visual::GroundShake { .. } => Vec::new(),
        Visual::Nano(n) => {
            let at = on(n.attach);
            nano_particles(n, &|_| at, time, None, None)
        }
        Visual::BParticle(b) => bparticle_particles(b, on(b.attach), time),
        Visual::Sprite(s) => sprite_particles(s, on(s.attach), time),
        Visual::Smoke(s) => smoke_particles(s, on(s.attach), time),
        // (the placeholders' rings at their attach points; a tracer carries them at its point)
        Visual::Spiral(aura) => {
            let mut out = Vec::new();
            let pulse = time.rem_euclid(aura.period.max(0.5));
            for helix in &aura.helices {
                let centre = match reach {
                    Reach::Small => feet,
                    _ => attach_point(helix.attach, helix.offset, feet, 0.0),
                };
                ring(&mut out, centre, helix.radius.max(0.03), helix, aura.colour, pulse);
            }
            out
        }
        // (drawn as a shell over the character's mesh: see `shield_shell`, `shield2_shell`)
        Visual::Shield(_) | Visual::Shield2(_) => Vec::new(),
        // (tints the target's own mesh instead: see `visual_highlights`)
        // (the locator's frame is not carried here: the facing is taken as 0)
        Visual::GlobalSmoke(s) => global_smoke_particles(s, feet, 0.0, time, None),
        Visual::Highlight(_) => Vec::new(),
        // (drawn as shells of its mesh: see `effect_mesh_shells`; its rings and cones: `shockwave_shells`)
        Visual::EffectMesh(_) | Visual::ShockWave(_) => Vec::new(),
        // (a trail keeps its samples: see `TrailState`; rocks are meshes: `vulcan_rocks`)
        Visual::Trail2(_) | Visual::VulcanRocks(_) => Vec::new(),
        Visual::Suns(s) => suns_particles(s, on(s.attach), time),
        Visual::Electra { material, attach, colour_a, colour_b, duration, size, reach: out_to, life } => {
            electra_particles(*material, *colour_a, *colour_b, *duration, *size, *out_to, *life, on(*attach), time)
        }
        // (a bundle's children all run, each while its own life lasts)
        Visual::Meta(children) => children.iter().filter(|c| time < pulse_timing(c).1).flat_map(|c| visual_particles_on(c, feet, time, reach, place)).collect(),
        // (a resolved toggle's child, from its start)
        Visual::Delayed(child, start) => {
            if time >= *start && time - start < pulse_timing(child).1 { visual_particles_on(child, feet, time - start, reach, place) } else { Vec::new() }
        }
        Visual::Toggle { .. } => Vec::new(),
        // (each copy of the child at its place from its birth; a looping round starts again when every copy has ended)
        Visual::Scatter { child, children, looping } => {
            let life = pulse_timing(child).1.max(0.05);
            let round = children.iter().map(|c| c.0).fold(0.0, f32::max) + life;
            let t = if *looping { time.rem_euclid(round.max(0.05)) } else { time };
            let mut out = Vec::new();
            for (born, offset) in children {
                if t >= *born && t - born < life {
                    let shifted = |attach: i32| place(attach).map(|p| [p[0] + offset[0], p[1] + offset[1], p[2] + offset[2]]);
                    out.extend(visual_particles_on(child, [feet[0] + offset[0], feet[1] + offset[1], feet[2] + offset[2]], t - born, reach, &shifted));
                }
            }
            out
        }
        // (round the body from the feet; a tracer's at its point)
        Visual::Coil { colour, material, duration } => coil_particles(*colour, *material, *duration, feet, time),
        // (the point a tracer carries; see `plasma_particles`)
        Visual::Plasma { colour_a, colour_b, material, duration } => plasma_particles(*colour_a, *colour_b, *material, *duration, [feet[0], feet[1], feet[2] + 0.25], time),
    }
}

/// Where an attach point (`Helix::attach`) sits on a standing character: metres above the feet, metres to the character's right of
/// its middle, and the way its bone runs (+1 up toward the crown, -1 down toward the extremity, 0 none), along which the template's
/// offset is applied (a head ring with offset -0.18 climbs to the crown; a calf ring with -0.25 sits at mid-shin). Typical figures for
/// a standing body until the posed skeleton's bones are used.
fn anchor(attach: i32) -> (f32, f32, f32) {
    match attach {
        1000 => (0.98, 0.0, 0.0),
        1001 => (1.08, 0.0, 1.0),
        1002 => (1.18, 0.0, 1.0),
        1003 => (1.28, 0.0, 1.0),
        1004 => (1.40, 0.0, 1.0),
        1005 => (1.52, 0.0, 1.0),
        1006 | 2002 => (1.62, 0.0, 1.0),
        // The left limbs' bone frames are mirrored in the Biped rig, so the template's offset, which runs down the right limb, runs up
        // the left one. (The original shows these effects on the right limb only, seen on the thigh ring of a Martial Artist's buff;
        // the reason is the placeholder's run, not the frame: every left-limb placeholder spins backwards and so never steps, see
        // [`ring`].)
        1007 => (1.45, -0.2, 1.0),
        1008 => (1.45, 0.2, -1.0),
        1009 => (1.15, -0.22, 1.0),
        1010 => (1.15, 0.22, -1.0),
        1011 => (0.92, -0.1, 1.0),
        1012 => (0.92, 0.1, -1.0),
        1013 => (0.50, -0.1, 1.0),
        1014 => (0.50, 0.1, -1.0),
        1015 => (0.08, -0.1, 0.0),
        1016 => (0.08, 0.1, 0.0),
        1017 | 2001 => (0.90, -0.25, 0.0),
        1018 | 2000 => (0.90, 0.25, 0.0),
        2003 => (1.30, 0.0, 0.0),
        2004 => (1.50, -0.2, 0.0),
        2005 => (1.50, 0.2, 0.0),
        _ => (1.62, 0.0, 1.0),
    }
}

/// Where attach point `attach` is on a posed body whose attractors and bones are `attractors` (by name, their frames in the
/// server's frame) and whose own frame stands at `origin` (world, Z up), as the original's locator takes it each frame
/// (FUN_10106591): 0 the body's own frame (FUN_10105e6d leaves it as it is), 1000–1018 and 2000–2023 the bone or attractor
/// [`Locator::attractor`] finds (else the head's); none for the others (the weapon, 3000, is not given here).
pub fn body_place(attach: i32, attractors: &[(String, mao_formats::model::Matrix)], origin: [f32; 3]) -> Option<[f32; 3]> {
    if attach == 0 {
        return Some(origin);
    }
    Locator::attractor(attach, attractors).map(|l| l.origin)
}

/// The world point of an attach point with the template's `offset`, for a character whose feet are at `feet` facing `heading`.
pub fn attach_point(attach: i32, offset: f32, feet: [f32; 3], heading: f32) -> [f32; 3] {
    let (height, right, dir) = anchor(attach);
    // (the character's right, in the viewer's Z-up world: x east, y the server's z)
    let (rx, ry) = (heading.cos(), -heading.sin());
    [feet[0] + rx * right, feet[1] + ry * right, feet[2] + height - dir * offset]
}
/// The sparks of one running effect `age` seconds into its pulse (from `pulses::Pulses::tick`), round a character whose feet are at `feet`
/// (world, Z up) facing `heading`, and whose body is `(breed, sex, fatness)` when known. `Visual::Spiral` is the kind-1001 pair of placeholders; a
/// shield is drawn as a shell (`shield_shell`).
#[cfg(test)]
pub fn pulse_particles(v: &Visual, feet: [f32; 3], heading: f32, age: f32, body: Option<(i32, i32, i32)>) -> Vec<Particle> {
    pulse_particles_on(v, feet, heading, age, body, &|_| None, None)
}

/// [`pulse_particles`] on a body whose attach points' places are known (`place`, see [`body_place`]): the effects made at an
/// attach point are made where it is on the posed body, as the original's locator finds it each frame (FUN_10106591), rather
/// than at the standing figures of [`anchor`]. The buff rings of a player's own body still sit by their standing figures and
/// the template's table; those of a creature's body (`frames`: what a polymorph turns a character into, a pet, a creature)
/// lie in its own bones' or attractors' frames ([`ring_frame`]) where it has them and wrap the body where it has not
/// ([`BodyFit`]), where standing figures of a person's height put them in the air over a leet and inside a dragon (the
/// user's report of 2026-12-22).
pub fn pulse_particles_on(v: &Visual, feet: [f32; 3], heading: f32, age: f32, body: Option<(i32, i32, i32)>, place: &dyn Fn(i32) -> Option<[f32; 3]>, frames: RingFrames) -> Vec<Particle> {
    let mut out = Vec::new();
    match v {
        Visual::Spiral(aura) => {
            for helix in &aura.helices {
                if age >= helix.life {
                    continue;
                }
                let (offset, radius) = body.map_or((helix.offset, helix.radius), |(b, s, f)| helix.fit(b, s, f));
                match frames {
                    // (on a creature's body: at the bone or attractor of the ring's own name when the body has it, as
                    // the original's locator finds it, FUN_10105e6d; else round the body itself, and not shown without
                    // either)
                    Some(on) => {
                        if let Some(at) = (on.bone)(helix.attach) {
                            let (centre, axes) = ring_frame(helix, offset, &at);
                            ring_in(&mut out, centre, axes, radius.max(0.03), helix, aura.colour, age);
                        } else if let Some(fit) = on.fit {
                            let (centre, axes, ribbon) = fit.ring(helix.attach, offset, radius);
                            let helix = Helix { ribbon_width: helix.ribbon_width.max(0.005) * ribbon, ..helix.clone() };
                            ring_laid(&mut out, centre, axes, 1.0, &helix, aura.colour, age, true);
                        }
                    }
                    None => {
                        let at = attach_point(helix.attach, offset, feet, heading);
                        ring(&mut out, at, radius.max(0.03), helix, aura.colour, age);
                    }
                }
            }
        }
        Visual::Meta(children) => {
            for c in children.iter().filter(|c| age < pulse_timing(c).1) {
                out.extend(pulse_particles_on(c, feet, heading, age, body, place, frames));
            }
        }
        // (a fire's disc and flight are in the body's frame)
        Visual::Fire(f) => out.extend(fire_particles(f, feet, heading, age)),
        Visual::Delayed(child, start) => {
            if age >= *start && age - start < pulse_timing(child).1 {
                out.extend(pulse_particles_on(child, feet, heading, age - start, body, place, frames));
            }
        }
        other => return visual_particles_on(other, feet, age, Reach::Body, place),
    }
    out
}

/// The period and life a visual pulses with, for the scheduler: the aura's own, the shield stand-in's.
pub fn pulse_timing(v: &Visual) -> (f32, f32, i32) {
    match v {
        Visual::Spiral(aura) => (aura.period, aura.helices.iter().map(|h| h.life).fold(0.0, f32::max).max(0.5), aura.plays),
        // (mode 2 runs the fixed 1.5 s its start function sets as the duration)
        Visual::Stars(s) => (
            if s.duration > 0.0 { s.duration } else { 4.0 },
            match s.mode {
                2 => 1.5,
                1 => 1.2 * 2.0,
                13 => if s.duration > 0.0 { s.duration } else { LANDING },
                _ => s.life * 2.0,
            },
            -1,
        ),
        Visual::Sparks(s) => (4.0, s.life.1 + 0.2, -1),
        Visual::Deform(d) => (4.0, if d.duration > 0.0 { d.duration } else { 1.5 }, -1),
        Visual::Cords(c) => (4.0, if c.duration > 0.0 { c.duration } else { 1.0 }, -1),
        Visual::VolGrid(g) => (if g.duration > 0.0 { g.duration } else { 3.0 }, if g.duration > 0.0 { g.duration } else { 3.0 }, -1),
        // (a burst lives its longest life; a stream runs its duration and that life, or for ever)
        Visual::Tracer5(_) | Visual::Tracer1(_) | Visual::Tracer3(_) | Visual::Tracer(_) => (600.0, 1.0, 1),
        Visual::Wreck(w) => (600.0, w.duration.max(0.05), 1),
        Visual::TParticle(p) => if p.duration >= 0.0 { (600.0, p.duration.max(0.05), 1) } else { (600.0, 600.0, -1) },
        Visual::SkyFlash(s) => (600.0, s.length().max(0.05), 1),
        Visual::CrazyCone(c) => (600.0, c.length().max(0.05), 1),
        Visual::Fire(f) => if f.duration >= 0.0 { (600.0, f.duration.max(0.05), 1) } else { (600.0, 600.0, -1) },
        Visual::GroundShake { duration, .. } => (600.0, duration.max(0.05), 1),
        Visual::GroundGrid(g) => if g.duration > 0.0 { (600.0, g.duration, 1) } else { (600.0, 600.0, -1) },
        // (a vein runs its time, words 11 and 12, or its duration when that is shorter)
        Visual::Vein(v) => (600.0, if v.duration > 0.0 { v.duration.min(v.life) } else { v.life }.max(0.05), 1),
        // (a trail runs while its locator lives)
        Visual::Trail(_) => (600.0, 600.0, -1),
        Visual::Spiral2(s) => if s.duration > 0.0 { (600.0, s.duration, 1) } else { (600.0, 600.0, -1) },
        Visual::TParticle2 { particles, .. } => pulse_timing(&Visual::BParticles(particles.clone())),
        // (a nano makes sprites until a life before its duration, and its last ones live out their lives; for ever without one)
        Visual::Nano(n) => if n.duration >= 0.0 { (600.0, n.duration.max(0.05), 1) } else { (600.0, 600.0, -1) },
        // (kind 8's particles have each popped and gone within a second or so; with a duration, it)
        Visual::BParticle(b) => {
            let pops = 0.2 / b.spin.max(0.01) + 1.0 / b.phase_rate.max(0.01);
            let long = if b.duration >= 0.0 { b.duration } else { pops };
            (600.0, long.max(0.1), 1)
        }
        Visual::BParticles(b) => {
            let longest = b.life.1.max(b.life.0) + b.interval.max(0.0);
            let long = if b.mode != 1 { longest } else if b.duration >= 0.0 { b.duration + longest } else { 600.0 };
            (long.max(0.5), long.max(0.5), -1)
        }
        // (a quad runs its cycles, or its duration, or for ever: restarted every ten minutes)
        Visual::Sprite(s) => {
            let long = if s.flags & 0x40 != 0 && s.cycles >= 0 { s.period * (s.cycles + 1) as f32 } else if s.duration >= 0.0 { s.duration } else { 600.0 };
            (long, long, -1)
        }
        // (a stream runs for its duration and its last sprites' lives; an endless one is restarted every ten minutes)
        Visual::Smoke(s) => {
            let long = if s.duration >= 0.0 { s.duration + s.life * 1.3 } else { 600.0 };
            (long, long, -1)
        }
        // (the global smoke's last sprites are born a life before its end and live it out)
        Visual::GlobalSmoke(s) => {
            let long = if s.duration >= 0.0 { s.duration.max(0.05) } else { 600.0 };
            (long, long, -1)
        }
        Visual::Suns(s) => {
            let long = if s.duration > 0.0 { s.duration } else { 600.0 };
            (long, long, -1)
        }
        Visual::Coil { duration, .. } => (4.0, duration.max(0.1), -1),
        Visual::Scatter { child, children, looping } => {
            let round = children.iter().map(|c| c.0).fold(0.0, f32::max) + pulse_timing(child).1;
            if *looping { (600.0, 600.0, -1) } else { (round.max(0.5), round.max(0.5), -1) }
        }
        Visual::Electra { duration, .. } => {
            let long = if *duration > 0.0 { *duration } else { 600.0 };
            (long, long, -1)
        }
        // (a shield plays once for its duration; one without a duration runs while the effect does)
        Visual::Shield(s) => if s.duration > 0.0 { (600.0, s.duration, 1) } else { (600.0, 600.0, -1) },
        Visual::Shield2(s) => if s.duration > 0.0 { (600.0, s.duration, 1) } else { (600.0, 600.0, -1) },
        Visual::EffectMesh(m) => if m.duration > 0.0 { (600.0, m.duration, 1) } else { (600.0, 600.0, -1) },
        Visual::ShockWave(s) => (600.0, s.length().max(0.05), 1),
        Visual::Trail2(t) => if t.duration > 0.0 { (600.0, t.duration, 1) } else { (600.0, 600.0, -1) },
        // (the rocks run until they rest: `vulcan_rocks` gives none then)
        Visual::VulcanRocks(_) => (600.0, ROCKS_LAST, 1),
        // (a bundle's children started together: the pulse lasts the longest of them and repeats with the longest period; it plays
        // once only when every child does)
        // (a toggle runs while its effect does; a resolved one's life counts from its start)
        Visual::Toggle { .. } => (600.0, 600.0, -1),
        // (a sustained highlight runs with its program; the others play once over their duration)
        Visual::Highlight(h) => if h.sustained() { (600.0, 600.0, -1) } else { (600.0, h.duration.max(0.05), 1) },
        Visual::Delayed(child, start) => {
            let (period, life, plays) = pulse_timing(child);
            (period, life + start, plays)
        }
        Visual::Meta(children) => {
            let timings: Vec<(f32, f32, i32)> = children.iter().map(pulse_timing).collect();
            let period = timings.iter().map(|t| t.0).fold(0.0, f32::max);
            let life = timings.iter().map(|t| t.1).fold(0.0, f32::max);
            let plays = if timings.iter().all(|t| t.2 == 1) { 1 } else { -1 };
            (period.max(0.1), life.max(0.05), plays)
        }
        _ => (4.0, 1.5, -1),
    }
}


/// A frame of an effect's run, for the births a `rand()` gate holds back.
const GATE_FRAME: f32 = 1.0 / 30.0;
/// How many frames a held-back birth is looked for (a mask of 7 lets a frame through one time in eight).
const GATE_FRAMES: u32 = 64;

/// When a birth due at `due` seconds is made under a `rand()` gate of `mask` (the fire's word 31, FUN_100dbed5): a frame makes
/// the births due only when `rand() & mask` is zero, so they wait for the first frame (a thirtieth) at or after `due` the gate
/// lets through, all made together. The original's `rand()` (15 bits) is stood in for by a hash of the frame's number and
/// `seed`; a mask of 0 never closes the gate. Infinity when no frame within [`GATE_FRAMES`] lets it through.
fn gated_birth(due: f32, mask: u32, seed: u32) -> f32 {
    if mask & 0x7fff == 0 {
        return due;
    }
    let first = (due / GATE_FRAME).ceil().max(0.0) as u32;
    (first..first + GATE_FRAMES)
        .find(|&frame| ((hash(frame, seed) * 32767.0) as u32) & mask == 0)
        .map_or(f32::INFINITY, |frame| frame as f32 * GATE_FRAME)
}

/// A cheap deterministic number in 0..1 for particle `k` and a purpose `salt` (so particles need no stored state).
fn hash(k: u32, salt: u32) -> f32 {
    let mut x = k.wrapping_mul(0x9e37_79b1) ^ salt.wrapping_mul(0x85eb_ca6b);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^= x >> 15;
    (x & 0xffff) as f32 / 65535.0
}

/// The particles of one emitter `age` seconds after its effect began, at `origin` (world, Z up). The emitter runs for `active`
/// seconds, making `rate` particles a second; each lives `life` seconds, flies out in a direction drawn from its angles and fades from
/// its start colour to its end colour while growing from its start size to its end size.
pub fn emitter_particles(e: &Emitter, origin: [f32; 3], age: f32, active: f32) -> Vec<Particle> {
    let mut out = Vec::new();
    let life = e.life;
    let first = ((age - life).max(0.0) * e.rate).floor() as u32;
    let last = (age.min(active) * e.rate).floor() as u32;
    for k in first..=last {
        let born = k as f32 / e.rate.max(1.0);
        let a = age - born;
        if !(0.0..life).contains(&a) {
            continue;
        }
        let t = a / life;
        let azimuth = hash(k, 1) * e.azimuth.abs().max(0.001) * e.azimuth.signum();
        let (lo, hi) = (e.elevation.0.min(e.elevation.1), e.elevation.0.max(e.elevation.1));
        let elevation = lo + hash(k, 2) * (hi - lo);
        let speed = e.speed.0 + hash(k, 3) * (e.speed.1 - e.speed.0);
        let direction = [azimuth.cos() * elevation.cos(), azimuth.sin() * elevation.cos(), elevation.sin()];
        let mix = |a: f32, b: f32| a + (b - a) * t;
        // (the template's own colours, sizes and life: no dimming of dense clouds, no scatter and no limits of the client's own)
        let colour = [mix(e.start[1], e.end[1]), mix(e.start[2], e.end[2]), mix(e.start[3], e.end[3]), mix(e.start[0], e.end[0])];
        out.push(sprite(
            e.material,
            t,
            [origin[0] + direction[0] * speed * a, origin[1] + direction[1] * speed * a, origin[2] + direction[2] * speed * a + 0.5 * e.gravity * a * a],
            mix(e.size.0, e.size.1),
            colour,
        ));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_trail_lays_ribbons_back_along_its_samples() {
        let identity = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        // (a point running along x at 10 a second for two seconds, ten frames a second: a sample each but the first, more
        // than a twentieth of a second after the last)
        let mut ring = TrailRing::new(50);
        let mut at = [0.0f32; 3];
        for frame in 0..=20 {
            let now = frame as f32 / 10.0;
            at = [10.0 * now, 0.0, 0.0];
            ring.sample(at, identity, now);
        }
        assert_eq!(ring.taken, 20);
        let t = mao_formats::gfx::Trail { flags: 7, place: [0.0; 3], turn: [0.0; 3], attach: 2001, material: 54, width: 2.0, texture: 3.5, life: 3.0, colour: 0xffff_ffff, mode: 0 };
        let shells = trail_shells(&t, &ring, at, 2.0, [0.0, 1.0, 0.0]);
        assert_eq!(shells.len(), 1);
        let s = &shells[0];
        assert!(s.additive && s.sprite == 54);
        // (the point's own pair: across the stretch and the view (looking along y, so up and down z), half the width, no
        // alpha; the next pair one spacing (2.5) back along the samples, its alpha what is left of its sample's life (its
        // time 1.75 of 2, so 1 − 0.25 / 3), the texture 2.5 / 3.5 on; the one after 0.97 as wide)
        let (a, b, c) = (&s.vertices[0], &s.vertices[1], &s.vertices[2]);
        assert!((a.position[2] - 1.0).abs() < 1e-4 && (b.position[2] + 1.0).abs() < 1e-4 && (a.position[0] - 20.0).abs() < 1e-4);
        assert_eq!((a.colour[3], b.colour[3]), (0.0, 0.0));
        assert!((c.position[0] - 17.5).abs() < 1e-4 && (c.position[2] - 1.0).abs() < 1e-4, "{:?}", c.position);
        assert_eq!(c.colour[3], ((255.0 * (1.0 - 0.25 / 3.0)) as u32) as f32 / 255.0);
        assert!((a.uv[0] - c.uv[0] - 2.5 / 3.5).abs() < 1e-4);
        let e = &s.vertices[3 * 2 + 2];
        assert!((e.position[0] - 15.0).abs() < 1e-4 && (e.position[2] - 0.97).abs() < 1e-4, "{:?}", e.position);
        // (2.5 a step back from 20 down to 2.5, then the first sample, the walk having run past it: nine pairs)
        assert_eq!(s.vertices.len(), (2 * 9 - 2) * 3);
        assert!((s.vertices.last().unwrap().position[0] - 1.0).abs() < 1e-4);
        // (mode 1: four ribbons from the samples' orientations, the first half the width along their z)
        let four = trail_shells(&mao_formats::gfx::Trail { mode: 1, ..t.clone() }, &ring, at, 2.0, [0.0, 1.0, 0.0]);
        assert_eq!(four[0].vertices.len(), 4 * s.vertices.len());
        assert!((four[0].vertices[0].position[1] - 1.0).abs() < 1e-4);
        // (a sample whose life is spent ends the ribbon there)
        let short = trail_shells(&mao_formats::gfx::Trail { life: 0.3, ..t.clone() }, &ring, at, 2.0, [0.0, 1.0, 0.0]);
        assert!(short[0].vertices.len() < s.vertices.len());
    }

    #[test]
    fn a_vein_s_strands_climb_and_fade_as_its_visual_draws_them() {
        // (the heights: 0, then h, each step on 1.3 times the last)
        let h = vein_heights(4.0, 3);
        assert_eq!(h.len(), 4);
        for (a, b) in h.iter().zip([0.0, 4.0, 9.2, 15.96]) {
            assert!((a - b).abs() < 1e-4, "{h:?}");
        }
        // (the clamped spline starts at its first control point and ends at its last, the third again)
        let t = 0.7f32;
        let p = vein_spline(t, 36);
        assert_eq!(p.len(), 36);
        let t64 = t as f64;
        assert!((p[0][0] - ((1.9 * t64).sin() * 0.4 + 1.0)).abs() < 1e-9 && (p[0][1] - (1.9 * t64).cos() * 0.4).abs() < 1e-9);
        assert!((p[35][0] - ((1.7 * t64).sin() * 0.4 - 0.5)).abs() < 1e-9 && (p[35][1] - ((1.7 * t64).cos() * 0.4 + 0.8660249710083008)).abs() < 1e-9);
        let v = mao_formats::gfx::Vein { flags: 0x10203, duration: -1.0, material: 48, strands: 4, life: 100.0, segments: 10, across: 4.0, along: 0.2, height: 2.0, widths: (3.0, 0.5), sway: 0.2, colours: [0x0000_7ed6, 0xff00_00ff, 0x0000_7ed6, 0xff00_60ff], child: 0 };
        let shells = vein_shells(&v, [10.0, 20.0, 5.0], 1.5, [10.0, 0.0, 6.0], [0.0, 1.0, 0.0]);
        assert_eq!(shells.len(), 1);
        let s = &shells[0];
        // (two passes of four strips of 11 pairs, each strip 20 triangles; added, the template's material)
        assert_eq!(s.vertices.len(), 2 * 4 * 20 * 3);
        assert!(s.additive && s.sprite == 48);
        // (the bottom level stands at the place's height and has no alpha; the top is the fourth height up, the gradient's
        // alpha there 255 × 1/5 at most; the bottom colour is the second word's, blue)
        let top = vein_heights(2.0, 4)[4];
        for q in &s.vertices {
            let up = q.position[2] - 5.0;
            assert!(up >= -1e-4 && up <= top + 1e-3, "{:?}", q.position);
            if up.abs() < 1e-4 {
                assert_eq!(q.colour[3], 0.0);
            }
            if (up - top).abs() < 1e-3 {
                assert!(q.colour[3] <= 51.0 / 255.0 + 1e-6);
            }
        }
        assert!(s.vertices.iter().any(|q| q.colour[2] == 1.0 && q.colour[0] == 0.0));
        // (blended by alpha when opaque, flag 0x8000; nothing once its time is spent)
        assert!(!vein_shells(&mao_formats::gfx::Vein { flags: 0x8203, ..v.clone() }, [0.0; 3], 1.0, [0.0, -5.0, 0.0], [0.0, 1.0, 0.0])[0].additive);
        assert!(vein_shells(&v, [0.0; 3], 100.0, [0.0, -5.0, 0.0], [0.0, 1.0, 0.0]).is_empty());
        // (past 100 units from the eye the strands grow by ln(d / 36.79): at e³ × 36.79 three times as tall)
        let far = vein_shells(&v, [0.0, 0.0, 0.0], 1.5, [0.0, 36.787944117 * 20.085536923, 0.0], [0.0, -1.0, 0.0]);
        let highest = far[0].vertices.iter().map(|q| q.position[2]).fold(f32::MIN, f32::max);
        assert!((highest - 3.0 * top).abs() < 1e-2, "{highest} {top}");
    }

    #[test]
    fn the_fall_s_mist_spreads_along_x_and_drifts_along_minus_z() {
        let s = GlobalSmoke { flags: 7, duration: -1.0, material: 49, mode: 3, speed: 1.35, width: (0.7, 3.0), height: (0.7, 3.0), colour_a: [0.15, 0.7, 0.8, 0.9], colour_b: [0.05, 1.0, 1.0, 1.0], life: 1.4, rise: 1.0, count: 1, mask: 0 };
        // (after a few seconds every slot is filled: sixty-four sprites, each within 1.5 of the place along x (one-sided, as the
        // original's random spread is), run along the world's −y (the original's −z) by at most 1.05 × 1.35 a second over its
        // life, at the place's height; their sizes and alphas within the template's)
        let p = global_smoke_particles(&s, [10.0, 20.0, 5.0], 0.0, 5.0, None);
        assert_eq!(p.len(), 64);
        for q in &p {
            assert!(q.position[0] <= 10.0 + 1e-4 && q.position[0] >= 8.5 - 1e-4, "{:?}", q.position);
            assert!(q.position[1] <= 20.0 + 1e-4 && q.position[1] >= 20.0 - 1.42 * 1.4 - 1e-4, "{:?}", q.position);
            assert!((q.position[2] - 5.0).abs() < 1e-4);
            assert!(q.size >= 0.7 - 1e-4 && q.size <= 3.0 + 1e-4);
            assert!(q.colour[3] <= 0.15 + 1e-4 && q.colour[3] >= 0.05 - 1e-4);
        }
        // the first frame fills one slot
        assert_eq!(global_smoke_particles(&s, [0.0; 3], 0.0, 0.0, None).len(), 1);
        // mode 3 is hidden past 80 units from the eye
        assert!(global_smoke_particles(&s, [0.0; 3], 0.0, 5.0, Some([100.0, 0.0, 0.0])).is_empty());
        assert_eq!(global_smoke_particles(&s, [0.0; 3], 0.0, 5.0, Some([50.0, 0.0, 0.0])).len(), 64);
        // a finite puff (mode 0) fills no slot in its last life and is gone at its end
        let puff = GlobalSmoke { mode: 0, duration: 2.0, flags: 5, ..s.clone() };
        assert!(!global_smoke_particles(&puff, [0.0; 3], 0.0, 0.5, None).is_empty());
        assert!(global_smoke_particles(&puff, [0.0; 3], 0.0, 1.95, None).iter().all(|q| q.position[2] >= -0.5 - 1e-4));
        assert!(global_smoke_particles(&puff, [0.0; 3], 0.0, 2.0, None).is_empty());
    }

    #[test]
    fn a_sequencer_s_highlights_come_with_their_own_ages() {
        let h = |duration| mao_formats::gfx::Highlight { flags: 3, mode: 0, duration, start: [0.0; 4], end: [1.0, 0.0, 0.0, 0.0], hide: false };
        // (the scanner's sequence: 61110 for 3 s, then 61111 from 3 s on)
        let v = Visual::Meta(vec![Visual::Highlight(h(3.0)), Visual::Delayed(Box::new(Visual::Highlight(h(4.5))), 3.0)]);
        let early = visual_highlights(&v, 1.0);
        assert_eq!(early.len(), 1);
        assert_eq!((early[0].0.duration, early[0].1), (3.0, 1.0));
        let late = visual_highlights(&v, 4.5);
        assert_eq!(late.len(), 1);
        assert_eq!((late[0].0.duration, late[0].1), (4.5, 1.5));
        assert!(visual_highlights(&v, 8.0).is_empty());
        assert_eq!(pulse_timing(&v).1, 7.5);
        assert_eq!(pulse_timing(&Visual::Highlight(mao_formats::gfx::Highlight { mode: 2, ..h(2.0) })), (600.0, 600.0, -1));
    }

    #[test]
    fn stars_mode_17_is_a_turning_spoke_and_modes_16_and_18_stand_in_a_sphere() {
        // (templates 11100 and 11101: phases 0 and 2.0, 0.2 wide, 300 ms)
        let spoke = |phase: f32| Stars { mode: 17, colour_a: [1.0, 0.3, 1.0, 0.3], colour_b: [1.0, 0.3, 1.0, 0.3], size: 0.2, radius: phase, life: 0.3, swirl: 0.0, material: 33, attach: 1000, duration: -1.0, word11: 0.4, word30: 300 };
        let centre = [0.0, 0.0, 0.0];
        let at = stars_particles(&spoke(0.0), centre, 0.2, false);
        assert!(at.len() > 60, "{}", at.len());
        // within half a metre, in the plane across x, sized no more than word 28
        assert!(at.iter().all(|p| p.position[0].abs() < 0.002 && p.position[1].hypot(p.position[2]) <= 0.5 + 1e-4 && p.size <= 0.2 + 1e-4));
        // the stars born together lie on one line through the point: their directions agree (or are opposite)
        let dir = |p: &Particle| p.position[2].atan2(p.position[1]);
        let late: Vec<_> = at.iter().filter(|p| p.position[1].hypot(p.position[2]) > 0.2).collect();
        assert!(!late.is_empty());
        // another phase turns the spoke away
        let other = stars_particles(&spoke(2.0), centre, 0.2, false);
        let a: f32 = late.iter().map(|p| dir(p).sin()).sum::<f32>() / late.len() as f32;
        let b: Vec<_> = other.iter().filter(|p| p.position[1].hypot(p.position[2]) > 0.2).collect();
        let bb: f32 = b.iter().map(|p| dir(p).sin()).sum::<f32>() / b.len().max(1) as f32;
        assert!((a - bb).abs() > 0.1, "{a} {bb}");
        // modes 16 and 18: standing in a sphere of word 29
        for mode in [16, 18] {
            let s = Stars { mode, radius: 0.4, ..spoke(0.0) };
            let at = stars_particles(&s, centre, 0.2, false);
            assert!(!at.is_empty() && at.iter().all(|p| (p.position[0].powi(2) + p.position[1].powi(2) + p.position[2].powi(2)).sqrt() <= 0.4 + 1e-4));
        }
        assert!(stars_particles(&Stars { mode: 18, radius: 0.4, ..spoke(0.0) }, centre, 0.2, false).len() < stars_particles(&Stars { mode: 16, radius: 0.4, ..spoke(0.0) }, centre, 0.2, false).len());
    }

    #[test]
    fn the_wind_pushes_the_sparks_of_kind_4_by_their_height() {
        let s = Sparks { colour_a: [1.0; 4], colour_b: [1.0; 4], width: (0.1, 0.1), height: (0.1, 0.1), azimuth: (0.0, 6.28), elevation: (1.2, 1.4), speed: (4.0, 5.0), scale: 1.0, life: (1.0, 1.0), count: 8, gravity: -9.8, material: 16, attach: 1000, gate: 0, push: 4, push_heights: (0.0, 8.0), push_strength: 1.0 };
        set_wind([0.0; 3], [0.0; 3]);
        let still = sparks_particles(&s, [0.0; 3], 0.6);
        set_wind([20.0, 0.0, 0.0], [0.0; 3]);
        let blown = sparks_particles(&s, [0.0; 3], 0.6);
        set_wind([0.0; 3], [0.0; 3]);
        assert_eq!(still.len(), blown.len());
        // every spark carried downwind (+x), none across or up by it
        for (a, b) in still.iter().zip(&blown) {
            assert!(b.position[0] > a.position[0] && (b.position[1] - a.position[1]).abs() < 1e-4 && (b.position[2] - a.position[2]).abs() < 1e-4);
        }
        // the push grows with the curve of the height: a kind-0 template is never pushed
        let none = Sparks { push: 0, ..s.clone() };
        set_wind([20.0, 0.0, 0.0], [0.0; 3]);
        assert_eq!(sparks_particles(&none, [0.0; 3], 0.6), still);
        set_wind([0.0; 3], [0.0; 3]);
        assert_eq!(push_curve(4, 1.0), 1.0);
        assert_eq!(push_fraction(4.0, (0.0, 8.0)), 0.5);
        assert_eq!(push_fraction(4.0, (1.0, 1.0)), 0.0);
    }

    #[test]
    fn stars_mode_9_fall_from_two_metres_shrinking_as_they_drop() {
        // (template 13700: a 0.6 disc, falling 3 a second, 0.15 small, 5 per unit of height larger, living a second)
        let s = Stars { mode: 9, colour_a: [1.0, 0.4, 0.2, 0.7], colour_b: [1.0, 0.4, 0.1, 0.6], size: 3.0, radius: 0.6, life: 1.0, swirl: 500.0, material: 8, attach: 1000, duration: -1.0, word11: 0.15, word30: 1000 };
        let centre = [0.0, 0.0, 10.0];
        let at = stars_particles(&s, centre, 1.5, false);
        assert!(at.len() > 30 && at.len() <= 64, "{}", at.len());
        // within the disc; no higher than 2 m above the point, and down to a metre below it at the end of a life
        assert!(at.iter().all(|p| p.position[0].hypot(p.position[1]) <= 0.6 + 1e-4));
        assert!(at.iter().all(|p| p.position[2] <= 12.0 + 1e-4 && p.position[2] >= 10.0 - 1.0 - 1e-3));
        // the high ones are large, the fallen ones are the small size
        for p in &at {
            if p.position[2] > 11.6 {
                assert!(p.size > 0.15 + 0.5);
            }
            if p.position[2] < 11.5 {
                assert!((p.size - 0.15).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn stars_mode_1_collapse_from_a_metre_out_onto_the_point() {
        // (template 12000: at the hand, the size word 0, white-ish to orange)
        let s = Stars { mode: 1, colour_a: [1.0, 0.7, 0.3, 0.3], colour_b: [1.0, 1.0, 0.7, 0.7], size: 0.0, radius: 0.0, life: 0.1, swirl: 0.0, material: 33, attach: 2001, duration: -1.0, word11: 0.0, word30: 0 };
        let centre = [0.0, 0.0, 0.0];
        let reach = |p: &Particle| (p.position[0].powi(2) + p.position[1].powi(2) + p.position[2].powi(2)).sqrt();
        let at = stars_particles(&s, centre, 1.0, false);
        assert!(at.len() > 40, "{}", at.len());
        // all within the unit sphere; the newborn at its surface, the old ones pulled in close
        assert!(at.iter().all(|p| reach(p) <= 1.0 + 1e-4));
        assert!(at.iter().any(|p| reach(p) > 0.95) && at.iter().any(|p| reach(p) < 0.3));
        // sizes from the frame table: nothing at birth, never past 0.01 x 29
        assert!(at.iter().all(|p| p.size >= 0.0 && p.size <= 0.29 + 1e-4));
        assert!(at.iter().filter(|p| reach(p) > 0.99).all(|p| p.size < 0.02));
        assert_eq!(pulse_timing(&Visual::Stars(s.clone())).1, 2.4);
    }

    #[test]
    fn stars_mode_15_fly_off_the_body_s_surface_along_its_normals() {
        // (template 43047: thrown at 0.5 along the normal, 0.5 wide, 350 ms)
        let s = Stars { mode: 15, colour_a: [1.0, 0.2, 0.2, 1.0], colour_b: [1.0, 0.2, 1.0, 0.2], size: 0.5, radius: 0.5, life: 0.35, swirl: 5.0, material: 8, attach: 2000, duration: -1.0, word11: 0.4, word30: 350 };
        // a body of points on a vertical line at x = 1, all facing +x
        let points: Vec<[f32; 3]> = (0..124).map(|k| [1.0, 0.0, k as f32 * 0.015]).collect();
        let normals = vec![[1.0, 0.0, 0.0]; 124];
        let body = Body { points: &points, normals: &normals };
        let at = stars_off_body(&s, &body, 0.3);
        assert!(at.len() > 60, "{}", at.len());
        // every star off the line toward +x, within the decayed throw
        assert!(at.iter().all(|p| p.position[0] >= 1.0 && p.position[0] < 1.0 + 0.5 && p.position[1] == 0.0));
        assert!(at.iter().any(|p| p.position[0] > 1.1));
        assert!(at.iter().all(|p| p.size <= 0.55 + 1e-4 && p.size >= 0.1 * 0.5 - 1e-4));
        // a shot's hit uses the body when it is known, and a ring when not
        let shot = Shot { from: [0.0; 3], to: [1.0, 0.0, 1.2], tracer: None, hit: Some(Visual::Stars(s.clone())) };
        // (just landed, the hit's own stars as their template fades them: the client adds no fade of its own)
        let own = stars_off_body(&s, &body, (FLIGHT + 0.05) - FLIGHT);
        assert!(own.iter().any(|p| p.colour[3] > 0.0));
        assert_eq!(shot.particles(FLIGHT + 0.05, Some(body)), own);
        let with = shot.particles(FLIGHT + 0.3, Some(body));
        assert!(!with.is_empty() && with.iter().all(|p| p.position[1] == 0.0));
        assert!(!shot.particles(FLIGHT + 0.3, None).is_empty());
    }

    #[test]
    fn stars_mode_13_is_a_curling_ray_that_grows_and_shrinks() {
        // (template 14200: 0.7 long, turning 0.06 a step, stars 0.2 wide)
        let s = Stars { mode: 13, colour_a: [1.0, 0.5, 0.0, 0.0], colour_b: [0.6, 0.3, 0.7, 0.4], size: 0.7, radius: 0.06, life: 0.1, swirl: 0.0, material: 8, attach: 1005, duration: -1.0, word11: 0.2, word30: 0 };
        let centre = [0.0, 0.0, 0.0];
        let reach = |p: &Particle| (p.position[0].powi(2) + p.position[1].powi(2) + p.position[2].powi(2)).sqrt();
        // nothing at the very start, the most at the middle of the window, fewer again near its end
        assert!(stars_particles(&s, centre, 0.0, false).is_empty());
        let mid = stars_particles(&s, centre, LANDING * 0.5, false);
        let late = stars_particles(&s, centre, LANDING * 0.9, false);
        assert!(mid.len() > 100 && late.len() < mid.len(), "{} {}", mid.len(), late.len());
        // every star within the ray's length, all 0.2 wide; the stars at the tip sit apart, the ray is not a ball
        assert!(mid.iter().all(|p| reach(p) < 0.7 + 1e-4 && p.size == 0.2));
        let far: Vec<_> = mid.iter().filter(|p| reach(p) > 0.5).collect();
        assert!(!far.is_empty());
        let spread = far.iter().map(|p| p.position[2]).fold(f32::MIN, f32::max) - far.iter().map(|p| p.position[2]).fold(f32::MAX, f32::min);
        assert!(spread < 1.0);
        assert!(stars_particles(&s, centre, LANDING, false).is_empty());
    }

    #[test]
    fn stars_mode_3_circle_the_point_pulled_toward_it() {
        let s = Stars { mode: 3, colour_a: [1.0, 0.0, 0.0, 0.0], colour_b: [1.0, 1.0, 1.0, 1.0], size: 0.5, radius: 2.0, life: 3.0, swirl: 0.0, material: 33, attach: 1000, duration: -1.0, word11: 0.0, word30: 0 };
        let centre = [10.0, 20.0, 5.0];
        // (none drawn in the frame it is born)
        assert!(stars_particles(&s, centre, 0.01, false).is_empty());
        for time in [0.5f32, 1.0, 2.0, 2.9] {
            let at = stars_particles(&s, centre, time, false);
            assert!(!at.is_empty());
            // the level circle's reach is the radius (the pull and the speed balance), the height within the unit sphere's
            assert!(at.iter().all(|p| (p.position[0] - 10.0).hypot(p.position[1] - 20.0) <= 2.0 * 1.2 && (p.position[2] - 5.0).abs() <= 1.2), "{time}");
        }
        // the colours are drawn anew each frame
        let a = stars_particles(&s, centre, 1.0, false);
        let b = stars_particles(&s, centre, 1.0 + 1.0 / 30.0, false);
        assert_ne!(a[0].colour, b[0].colour);
    }

    #[test]
    fn stars_mode_2_is_a_sphere_of_all_the_stars_growing_and_shrinking_for_a_second_and_a_half() {
        // (template 13000: 2.1 wide, the colours and radius words unused)
        let s = Stars { mode: 2, colour_a: [1.0, 0.0, 1.0, 0.0], colour_b: [1.0, 0.7, 0.4, 0.4], size: 2.1, radius: 0.0, life: 0.1, swirl: 0.0, material: 33, attach: 1000, duration: -1.0, word11: 0.0, word30: 0 };
        let centre = [0.0, 0.0, 0.0];
        let reach = |p: &Particle| (p.position[0].powi(2) + p.position[1].powi(2) + p.position[2].powi(2)).sqrt();
        let early = stars_particles(&s, centre, 0.0, false);
        assert_eq!(early.len(), 128);
        // the sphere starts 0.6 wide and grows toward 1.3; the stars start at 2.1 × 20 / 29 and shrink to nothing
        assert!(early.iter().all(|p| reach(p) <= 0.6 + 1e-4) && early.iter().any(|p| reach(p) > 0.4));
        assert!(early.iter().all(|p| (p.size - 2.1 * 20.0 / 28.0).abs() < 1e-3 || (p.size - 2.1 * 20.0 / 29.0).abs() < 1e-3));
        let late = stars_particles(&s, centre, 1.4, false);
        assert!(late.iter().any(|p| reach(p) > 1.0) && late.iter().all(|p| p.size < 0.5));
        assert!(stars_particles(&s, centre, 1.5, false).is_empty());
        assert_eq!(pulse_timing(&Visual::Stars(s.clone())).1, 1.5);
        // eight colours a frame, star k the (k mod 8)th, drawn anew the next frame
        assert!((0..128).all(|k| early[k].colour == early[k & 7].colour));
        let next = stars_particles(&s, centre, 1.0 / 30.0, false);
        assert!((0..8).any(|k| next[k].colour != early[k].colour));
    }

    #[test]
    fn stars_mode_20_stand_in_a_sphere_at_the_point_at_one_size() {
        // (template 17910: 0.3 about the point, 0.6 wide, 250 ms, fifteen a frame)
        let s = Stars { mode: 20, colour_a: [1.0, 1.0, 1.0, 1.0], colour_b: [1.0, 0.0, 0.0, 0.0], size: 0.6, radius: 0.3, life: 0.25, swirl: 6.0, material: 9, attach: 1000, duration: -1.0, word11: 0.4, word30: 250 };
        let centre = [1.0, 2.0, 3.0];
        let at = stars_particles(&s, centre, 0.2, false);
        assert!(at.len() > 60, "{}", at.len());
        for p in &at {
            let d = ((p.position[0] - 1.0).powi(2) + (p.position[1] - 2.0).powi(2) + (p.position[2] - 3.0).powi(2)).sqrt();
            assert!(d <= 0.3 + 1e-4 && p.size == 0.6);
        }
        // the cloud stands: the same star does not move between frames
        let later = stars_particles(&s, centre, 0.21, false);
        assert!(later.iter().any(|q| at.iter().any(|p| p.position == q.position)));
    }

    #[test]
    fn stars_mode_5_breathe_out_and_back_below_the_point() {
        // (template 13300: 0.4 out, pulled back by 5 hundredths a frame, living 1.3 s, sized 3.5)
        let s = Stars { mode: 5, colour_a: [1.0, 0.4, 0.1, 0.7], colour_b: [1.0, 0.3, 0.4, 0.7], size: 3.5, radius: 0.4, life: 1.3, swirl: 5.0, material: 33, attach: 1000, duration: -1.0, word11: 0.0, word30: 1300 };
        let centre = [0.0, 0.0, 10.0];
        let early = stars_particles(&s, centre, 0.4, false);
        assert!(!early.is_empty());
        // all 1.2 below the point; a young star has flown out past the circle, an older one has been pulled back inside it
        assert!(early.iter().all(|p| (p.position[2] - 8.8).abs() < 1e-4));
        let reach = |p: &Particle| p.position[0].hypot(p.position[1]);
        assert!(early.iter().any(|p| reach(p) > 0.5));
        let later = stars_particles(&s, centre, 1.3, false);
        assert!(later.iter().any(|p| reach(p) < 0.4), "{:?}", later.iter().map(reach).fold(f32::MAX, f32::min));
        assert!(later.iter().all(|p| p.size <= 3.5 * 1.2 * 1.0 + 1e-3));
    }

    #[test]
    fn stars_mode_22_ride_the_body_s_edges_and_die_crossing_them() {
        // (template 15200: six a frame, 0.2 out, living 350 ms, sized 0.6)
        let s = Stars { mode: 22, colour_a: [1.0, 0.3, 0.4, 1.0], colour_b: [1.0, 0.3, 1.0, 0.4], size: 0.6, radius: 0.2, life: 0.35, swirl: 6.0, material: 33, attach: 1000, duration: -1.0, word11: 0.0, word30: 350 };
        let feet = [5.0, 6.0, 7.0];
        let at = stars_particles(&s, feet, 0.3, false);
        assert!(at.len() > 20, "{}", at.len());
        // every star is within word 28 (0.6) of a body edge: between the calves (0.5) and the head (1.62), near the body's x;
        // sized by word 29 (0.2) from 0.3 of it
        for p in &at {
            assert!(p.position[2] >= feet[2] + 0.5 - 0.61 && p.position[2] <= feet[2] + 1.62 + 0.61, "{:?}", p.position);
            assert!((p.position[0] - feet[0]).abs() <= 0.25 + 0.61 && (p.position[1] - feet[1]).abs() <= 0.61);
            assert!(p.size >= 0.3 * 0.2 - 1e-4 && p.size <= 0.2 + 1e-4);
        }
        // a star at the quarter swing (about half a second) has crossed its edge and is gone: nothing older than that is left
        assert!(stars_particles(&s, feet, 10.0, false).len() > 20);
        // the feet, not the attach point, are the origin through the visual arm
        let through = visual_particles(&Visual::Stars(s.clone()), feet, 0.3, Reach::Medium);
        assert_eq!(through.len(), at.len());
    }

    #[test]
    fn bparticles_burst_from_the_point_fall_and_fade_by_their_curve() {
        // (template 71112's shape with fewer particles: a burst of 20 thrown ±220 across and 5–100 up, pulled down by 20,
        // damped by 0.92, living 1–2 s at 15–22 across, white at a tenth of the life and gone at its end)
        let b = BParticles {
            flags: 0x203,
            attach: 0,
            duration: 2.0,
            mode: 0,
            material: 94,
            count: 20,
            interval: 0.01,
            scatter: 8.0,
            damping: 0.92,
            per_frame: 1,
            gravity: -20.0,
            velocity: [(-220.0, 220.0), (5.0, 100.0), (-220.0, 220.0)],
            spin: (0.0, 0.0),
            life: (1.0, 2.0),
            size: (15.0, 22.0),
            bounce: 0.2,
            growth: 1.01,
            frame_rate: 0.0,
            frame_mode: 0,
            aspect: 1.0,
            colours: vec![(0.0, 0x00ff_ffff), (0.1, 0xffff_ffff), (1.0, 0x0000_0000)],
        };
        let feet = [10.0, 20.0, 30.0];
        // all twenty at once, within the scatter of the point, transparent at birth
        let born = bparticles(&b, feet, 0.0);
        assert_eq!(born.len(), 20);
        assert!(born.iter().all(|p| (p.position[0] - feet[0]).abs() <= 8.0 && (p.position[2] - feet[2]).abs() <= 8.0 && p.colour[3] == 0.0));
        // a tenth of a second on they are bright and have flown out; the damping keeps the fastest well under 22 m
        let flown = bparticles(&b, feet, 0.1);
        assert!(flown.iter().all(|p| p.colour[3] > 0.5));
        let spread = flown.iter().map(|p| (p.position[0] - feet[0]).abs()).fold(0.0, f32::max);
        assert!(spread > 5.0 && spread < 22.0, "{spread}");
        // sizes grow by 1% × 100 a second, the burst thins as lives end and is gone after the longest
        assert!(flown.iter().all(|p| p.size >= 15.0 * 1.1 - 1e-3));
        let late = bparticles(&b, feet, 1.5).len();
        assert!(late > 0 && late < 20, "{late}");
        assert!(bparticles(&b, feet, 2.1).is_empty());
        // a stream (mode 1) reborns them while it emits, and stops a longest life before its duration
        let stream = BParticles { mode: 1, duration: 10.0, ..b.clone() };
        assert_eq!(bparticles(&stream, feet, 5.0).len(), 20);
        assert!(bparticles(&stream, feet, 9.5).len() < 20 && bparticles(&stream, feet, 10.5).is_empty());
    }

    #[test]
    fn a_sprite_quad_cycles_its_size_and_colour_and_stands_when_asked() {
        // (template 7000's shape: a billboard halo 1 m wide pulsing 0.025 at 1 Hz, white, for ever)
        let s = Sprite { attach: 0, offset: [0.0; 3], duration: -1.0, material: 8, flags: 0x950, width: (1.0, 1.0), height: (1.0, 1.0), colour_a: [0.5, 1.0, 1.0, 1.0], colour_b: [0.5, 1.0, 1.0, 1.0], period: 1.0, cycles: -1, pulse: 0.025, pulse_rate: 1.0 };
        let feet = [1.0, 2.0, 3.0];
        let at = sprite_particles(&s, feet, 0.25);
        assert_eq!(at.len(), 1);
        assert!((at[0].size - 1.025).abs() < 1e-4 && at[0].colour == [1.0, 1.0, 1.0, 0.5] && at[0].right == [0.0; 3] && at[0].up == [0.0; 3]);
        // the whole of the sheet's frame, the same every frame, whether flag 0x4 is set or not (it picks the blending, not a
        // random spot: the halos showed a random piece of their texture, cut by the quad's edges)
        assert_eq!(at[0].rect, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(sprite_particles(&s, feet, 0.75)[0].rect, at[0].rect);
        let bound = Sprite { flags: 0x954, ..s.clone() };
        assert_eq!(sprite_particles(&bound, feet, 0.25)[0].rect, at[0].rect);
        // (template 61085's shape: a standing beam 1.5 wide and 70 tall at 29.7 up, 10 s a cycle)
        let beam = Sprite { offset: [0.0, 29.7, 0.0], material: 44, flags: 0x2953, width: (1.5, 1.5), height: (70.0, 70.0), period: 10.0, pulse: 0.07, pulse_rate: 10.0, ..s.clone() };
        let b = &sprite_particles(&beam, feet, 1.0)[0];
        assert!(b.right == [0.0; 3] && (b.up[2] - 35.0).abs() < 0.1 && (b.size - 0.75).abs() < 0.1 && (b.position[2] - 32.7).abs() < 1e-4);
        // a counted one is gone after its cycles; its colour fades over a cycle when asked
        let counted = Sprite { flags: 0x9d0, cycles: 1, colour_b: [0.0, 1.0, 1.0, 1.0], ..s.clone() };
        assert!((sprite_particles(&counted, feet, 0.5)[0].colour[3] - 0.25).abs() < 1e-5);
        assert!(!sprite_particles(&counted, feet, 1.9).is_empty() && sprite_particles(&counted, feet, 2.1).is_empty());
    }

    /// A chimney's smoke (template 2300's shape on a connector whose −z points up, as the statels' `eff_smoke`
    /// connectors do): the stream rises along the connector's −z from the connector itself (the template's offset is
    /// the locator's own, not the sprites'), is blended and not added, and each sprite keeps its own width and height;
    /// without the frame the same stream leaves sideways from the offset point, as it did. Only template 0x13885 is added.
    #[test]
    fn a_chimneys_smoke_rises_along_its_connector_and_is_blended() {
        let s = Smoke {
            flags: 5,
            attach: 0,
            offset: [0.0, 1.5, 0.0],
            turn: [0.0; 3],
            duration: -1.0,
            material: 31,
            rate: 2.567,
            radius: (0.0, 0.1),
            drift: 8.0,
            width: (0.2, 5.0),
            height: (2.0, 5.0),
            colour_a: [1.0, 0.0, 0.0, 0.0],
            colour_b: [0.0; 4],
            life: 6.0,
            rise: (0.0, 0.0),
            // (kind 7's flight and the wind's push left out of it: only the drift)
            kind: 0,
            heights: (0.0, 8.0),
            strength: 0.25,
            additive: false,
        };
        let at = [3305.0, 811.0, 63.8];
        // (the connector's axes in the world, Z up: x east, y north, z down)
        let axes = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, -1.0]];
        let up = smoke_particles_in(&s, at, Some(&axes), 30.0);
        assert!(up.len() >= 12, "{}", up.len());
        assert!(up.iter().all(|p| p.blended && p.colour[..3] == [0.0; 3]));
        // (every sprite is above the connector, none more than the drift and its scatter up; the oldest are near the top)
        let heights: Vec<f32> = up.iter().map(|p| p.position[2] - at[2]).collect();
        assert!(heights.iter().all(|h| *h >= -0.11 && *h <= 8.0 + 0.11), "{heights:?}");
        assert!(heights.iter().cloned().fold(f32::MIN, f32::max) > 5.0, "{heights:?}");
        // (the stream stays over the connector but for its scatter: the offset moves no sprite)
        assert!(up.iter().all(|p| (p.position[0] - at[0]).abs() < 0.5 && (p.position[1] - at[1]).abs() < 0.5));
        // (a newborn is a streak, narrow and tall; an old one nearly square)
        let young = up.iter().min_by(|a, b| a.position[2].total_cmp(&b.position[2])).unwrap();
        assert!(young.size < 1.5 && young.tall > young.size, "{} {}", young.size, young.tall);
        // (without the frame: upright as on a body, the offset up and the drift sideways)
        let flat = smoke_particles(&s, at, 30.0);
        assert!(flat.iter().all(|p| (p.position[2] - at[2] - 1.5).abs() < 0.5));
        assert!(flat.iter().map(|p| (p.position[1] - at[1]).abs()).fold(0.0, f32::max) > 5.0);
        // (the one additive template's sprites are added)
        let added = Smoke { additive: true, ..s.clone() };
        assert!(smoke_particles(&added, at, 30.0).iter().all(|p| !p.blended));
    }

    /// The real templates (`MAO_GAME`): the statels' smoke, 2300 to 2302, is blended (FUN_100f0cd4 adds only 0x13885);
    /// a statel's `eff_smoke1`, the vents' steam, is kept added (`KEPT_STEAM`).
    #[test]
    fn the_smoke_templates_are_blended_but_one() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let data = std::fs::read(std::path::Path::new(&game).join("Setupf").join("gfxtweak.bin")).unwrap();
        let gfx = mao_formats::gfx::Gfx::parse(&data).unwrap();
        let additive = |id: i32| match gfx.visual(id) {
            Some(Visual::Smoke(s)) => s.additive,
            other => panic!("{id}: {other:?}"),
        };
        // (0x13885 itself has a word less than the reader takes, so no stream is made of it here)
        assert_eq!([2300, 2301, 2302].map(additive), [false, false, false]);
        assert!(gfx.visual(0x13885).is_none());
        let effect = |id: i32| mao_formats::attractors::Effect { id, colour: None, radius: None };
        let drawn = |id: i32| match statel_visual(&gfx, &effect(id)) {
            Some(Visual::Smoke(s)) => s.additive,
            other => panic!("{id}: {other:?}"),
        };
        if std::env::var_os("MAO_STEAM_ORIGINAL").is_none() {
            assert_eq!([2300, KEPT_STEAM, 2302].map(drawn), [false, true, false]);
        }
    }

    #[test]
    fn smoke_streams_from_its_emitter_and_drifts_the_way_its_turn_points() {
        // (template 45076's shape: ten a second for 25 s, born 1.2–1.9 out at 0.5–1 up, drifting 2 along −z over 2 s, which the
        // quarter turn about x points up; 1.5 m above the feet)
        let s = Smoke {
            flags: 5,
            attach: 0,
            offset: [0.0, 1.5, 0.0],
            turn: [std::f32::consts::FRAC_PI_2, 0.0, 0.0],
            duration: 25.0,
            material: 31,
            rate: 10.0,
            radius: (1.2, 1.9),
            drift: 2.0,
            width: (7.2, 8.0),
            height: (7.0, 8.0),
            colour_a: [0.6, 0.0, 0.5, 0.1],
            colour_b: [0.4, 0.0, 0.5, 0.1],
            life: 2.0,
            rise: (0.5, 1.0),
            kind: 4,
            heights: (1.0, 8.0),
            strength: 0.25,
            additive: false,
        };
        let feet = [100.0, 200.0, 10.0];
        // nothing yet, then one sprite a tenth of a second, up to the live ones over a life
        assert!(smoke_particles(&s, feet, 0.05).is_empty());
        assert_eq!(smoke_particles(&s, feet, 0.1).len(), 1);
        let live = smoke_particles(&s, feet, 5.0).len();
        assert!((20..=26).contains(&live), "{live}");
        // a newborn sits within the disc's reach of the offset point: the quarter turn about x sends the original's z (a disc
        // coordinate, up to 1.9 out) to −y, the height, and its y (the rise, 0.5 to 1) to z, the client's y
        for p in smoke_particles(&s, feet, 0.1) {
            let out = (p.position[0] - feet[0]).hypot(p.position[1] - feet[1]);
            assert!(out <= 1.9 + 1.0 + 1e-3, "{out}");
            assert!((p.position[2] - feet[2] - 1.5).abs() <= 1.9 + 1e-3);
            assert!(p.position[1] - feet[1] >= 0.5 - 1e-3 && p.position[1] - feet[1] <= 1.0 + 1e-3);
        }
        // the drift of −z becomes up: the oldest sprite at 5 s is higher than a newborn by about its age's share of the drift
        let at = smoke_particles(&s, feet, 5.0);
        let (lowest, highest) = at.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| (lo.min(p.position[2]), hi.max(p.position[2])));
        assert!(highest - lowest > 1.0, "{lowest} {highest}");
        // sizes are the template's 7-ish metres, colours fade from 0.6 alpha; emission stops a life before the end
        assert!(at.iter().all(|p| p.size > 7.0 && p.colour[3] <= 0.6 * 1.0001 && p.colour[3] >= 0.4 * 0.999));
        assert!(smoke_particles(&s, feet, 24.0).len() < live);
        assert!(smoke_particles(&s, feet, 27.0).is_empty());
        // an endless stream keeps going
        let endless = Smoke { duration: -1.0, ..s.clone() };
        assert!(!smoke_particles(&endless, feet, 100.0).is_empty());
    }

    #[test]
    fn a_volgrid_stacks_its_slices_in_the_box_the_curves_give() {
        // (template 72231's shape with a small grid: a column that shoots up to 80 at a tenth of the way, then sinks to 20)
        let g = VolGrid {
            flags: 0x4003,
            duration: 3.0,
            material: 100,
            across: 2,
            up: 1,
            deep: 2,
            spin: 0.0,
            height: vec![(0.0, 0.0), (0.1, 80.0), (1.0, 20.0)],
            width: vec![(0.0, 2.5), (0.1, 2.5), (1.0, 2.5)],
            depth: vec![(0.0, 0.0), (0.1, 2.5), (1.0, 2.5)],
            middle: vec![(0.0, 0x00ff_ffff), (0.1, 0xffff_ffff), (1.0, 0)],
            top: vec![(0.0, 0), (0.1, 0x0080_8080), (1.0, 0)],
        };
        let feet = [10.0, 20.0, 5.0];
        // two quads a standing slice, one an up slice
        let at = volgrid_particles(&g, feet, 0.3, 1);
        assert_eq!(at.len(), 2 * 2 * 2 + 1);
        // the box at a tenth of the way is 80 high: the standing slices' upper quads are centred at three quarters of it
        let height = 80.0 - 60.0 * (0.1 - 0.1) / 0.9;
        let tops: Vec<&Particle> = at.iter().filter(|p| (p.position[2] - feet[2] - height * 0.75).abs() < 1e-3).collect();
        assert_eq!(tops.len(), 4);
        // they are laid, not billboards, with their up half extent a quarter of the height, and fade by facing
        assert!(tops.iter().all(|p| p.up == [0.0, 0.0, height * 0.25] && p.size == 1.0 && p.right != [0.0; 3]));
        // the middle colour at the tenth is full white: the lower quads are brighter than the upper ones
        let lows: Vec<&Particle> = at.iter().filter(|p| (p.position[2] - feet[2] - height * 0.25).abs() < 1e-3).collect();
        assert!(lows[0].colour[3] > tops[0].colour[3]);
        // the up slice lies flat at the bottom, half the width out each way
        let flat = at.last().unwrap();
        assert!((flat.position[2] - feet[2]).abs() < 1e-6 && flat.up[2] == 0.0 && (flat.right[0].hypot(flat.right[1]) - 1.25).abs() < 1e-5);
        // gone when the duration is up; the random turn of flag 0x1000 changes with the salt only
        assert!(volgrid_particles(&g, feet, 3.0, 1).is_empty());
        let turned = VolGrid { flags: 0x5003, ..g.clone() };
        assert_eq!(volgrid_particles(&turned, feet, 0.3, 1), volgrid_particles(&turned, feet, 0.3, 1));
        assert_ne!(volgrid_particles(&turned, feet, 0.3, 1)[0].right, volgrid_particles(&turned, feet, 0.3, 2)[0].right);
    }

    #[test]
    fn a_pulse_rides_a_ring_at_the_body_s_place() {
        let helix = mao_formats::gfx::Helix { spin: 12.6, phase: 0.0, size: 0.13, count: 10, colour: [0.5, 0.4, 1.0], material: 15, attach: 1006, offset: -0.1, radius: 0.13, turn: [0.0, std::f32::consts::FRAC_PI_2, 0.0], turn_reversed: true, table: vec![(-0.5, 0.2); 24], life: 1.5, ribbon_width: 0.05, ribbon_life: 0.5, ribbon_duration: 1.5, ribbon_material: 8, sparkle_rate: 0.0 };
        let aura = Visual::Spiral(mao_formats::gfx::Aura { colour: [0.99, 0.99, 0.2], end: [0.99, 0.99, 0.2], helices: vec![helix], period: 4.0, plays: -1 });
        // without a body: the template's own place; with one: the table's
        // the head bone at 1.62 m: the offset climbs toward the crown
        let own = pulse_particles(&aura, [0.0, 0.0, 0.0], 0.0, 0.8, None);
        assert!(!own.is_empty() && own.iter().all(|p| (p.position[2] - 1.72).abs() < 0.06));
        let fitted = pulse_particles(&aura, [0.0, 0.0, 0.0], 0.0, 0.8, Some((1, 2, 1)));
        assert!(fitted.iter().all(|p| (p.position[2] - 2.12).abs() < 0.06));
        // the ribbon grows with the pulse, the cord stops laying links a life before its duration, nothing past the pulse
        assert!(pulse_particles(&aura, [0.0, 0.0, 0.0], 0.0, 0.1, None).len() < own.len());
        // (the last links, laid by 1.04 s, are still fading at 1.45 s: faint)
        assert!(pulse_particles(&aura, [0.0, 0.0, 0.0], 0.0, 1.45, None).iter().all(|p| p.colour[3] < 0.3));
        assert!(pulse_particles(&aura, [0.0, 0.0, 0.0], 0.0, 1.6, None).is_empty());
        // a calf ring sits at mid-shin, a right-hand ring to the character's right
        assert!((attach_point(1014, -0.25, [0.0; 3], 0.0)[2] - 0.25).abs() < 0.01);
        // the mirrored left calf: its ring goes up into the knee instead
        assert!((attach_point(1013, -0.25, [0.0; 3], 0.0)[2] - 0.75).abs() < 0.01);
        assert!(attach_point(2000, 0.0, [0.0; 3], 0.0)[0] > 0.2);
        assert_eq!(pulse_timing(&aura), (4.0, 1.5, -1));
    }
    use mao_formats::gfx::{Aura, Helix};

    fn aura() -> Aura {
        let helix = |spin: f32| Helix { spin, phase: 0.0, size: 0.15, count: 10, colour: [0.5, 0.4, 1.0], material: 15, attach: 1006, offset: -0.25, radius: 0.15, turn: [0.0, std::f32::consts::FRAC_PI_2, 0.0], turn_reversed: true, table: Vec::new(), life: 1.5, ribbon_width: 0.05, ribbon_life: 0.5, ribbon_duration: 1.5, ribbon_material: 8, sparkle_rate: 0.0 };
        Aura { colour: [0.2, 0.2, 0.99], end: [0.2, 0.2, 0.99], helices: vec![helix(-12.566), helix(12.566)], period: 4.0, plays: -1 }
    }

    #[test]
    fn a_scatter_plays_its_child_copies_at_their_times_and_places() {
        let child = Visual::Sprite(Sprite { attach: 0, offset: [0.0; 3], duration: 1.0, material: 8, flags: 0, width: (0.5, 0.5), height: (0.5, 0.5), colour_a: [1.0; 4], colour_b: [1.0; 4], period: 1.0, cycles: -1, pulse: 0.0, pulse_rate: 0.0 });
        let v = Visual::Scatter { child: Box::new(child), children: vec![(0.0, [1.0, 0.0, 0.0]), (0.5, [-1.0, 0.0, 0.0])], looping: false };
        // at 0.2 s only the first copy, at 0.7 both, at 1.2 the second alone, then none
        let at = |t: f32| visual_particles(&v, [0.0; 3], t, Reach::Small);
        assert_eq!(at(0.2).len(), 1);
        assert_eq!(at(0.7).len(), 2);
        assert!(at(1.2).len() == 1 && at(1.2)[0].position[0] == -1.0);
        assert!(at(1.6).is_empty());
        // a looping one starts again
        let Visual::Scatter { child, children, .. } = v.clone() else { unreachable!() };
        let l = Visual::Scatter { child, children, looping: true };
        // (a round of 1.5 s: the last birth at 0.5 and a life of 1)
        assert_eq!(visual_particles(&l, [0.0; 3], 2.2, Reach::Small).len(), 2);
    }

    #[test]
    fn electra_crackles_with_turned_quads_round_the_point_for_its_duration() {
        // (template 43457: Electricify, 0.7 quads, 0.7 out, half a second each, 6 s)
        let v = Visual::Electra { material: 2, attach: 1000, colour_a: [0.7, 0.7, 0.8, 0.6], colour_b: [0.3, 0.3, 1.0, 1.0], duration: 6.0, size: 0.7, reach: 0.7, life: 0.5 };
        let at = visual_particles(&v, [0.0; 3], 2.0, Reach::Small);
        // 28 alive (56 a second for half a second)
        assert!((20..=34).contains(&at.len()), "{}", at.len());
        for p in &at {
            let r = p.position[0].hypot(p.position[1]);
            assert!(r <= 0.7 + 1e-3 && p.position[2].abs() <= 1.05 + 1e-3);
            // laid quads of 0.7 half-axes, perpendicular
            let len = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
            assert!((len(p.right) - 0.7).abs() < 1e-3 && (len(p.up) - 0.7).abs() < 1e-3);
            assert!((p.right[0] * p.up[0] + p.right[1] * p.up[1] + p.right[2] * p.up[2]).abs() < 1e-3);
        }
        assert!(visual_particles(&v, [0.0; 3], 6.0, Reach::Small).is_empty());
    }

    #[test]
    fn the_coil_winds_up_the_body_grows_then_unwinds() {
        // (template 43010: thin smoke, white, 4 s)
        let coil = |t: f32| coil_particles([1.0; 4], 32, 4.0, [0.0; 3], t);
        // growing: a quarter of the way at 0.5 s, all of a turn at 2 s, eaten from the start after, gone at 4 s
        let early = coil(0.5);
        let full = coil(2.0);
        let late = coil(3.5);
        assert!(!early.is_empty() && early.len() < full.len() && late.len() < full.len());
        assert!(coil(4.0).is_empty());
        // 0.6 out, up to 1.88 high, 0.3 wide
        for p in &full {
            let r = p.position[0].hypot(p.position[1]);
            assert!((r - 0.6).abs() < 1e-4 && p.position[2] >= 0.0 && p.position[2] <= 1.89 && p.size == 0.3);
        }
        // late, only the top of the coil is left
        assert!(late.iter().all(|p| p.position[2] > 1.0));
    }

    #[test]
    fn tparticle2_streaks_are_the_bparticles_drawn_along_their_velocities() {
        let b = BParticles {
            flags: 0x203,
            attach: 0,
            duration: 5.0,
            mode: 1,
            material: 74,
            count: 80,
            interval: 0.001,
            scatter: 0.0,
            damping: 1.0,
            per_frame: 3,
            gravity: 0.0,
            velocity: [(-5.0, 5.0), (-5.0, 5.0), (-5.0, 5.0)],
            spin: (0.0, 0.0),
            life: (0.15, 0.4),
            size: (4.0, 8.0),
            bounce: 0.5,
            growth: 1.01,
            frame_rate: 18.0,
            frame_mode: 0,
            aspect: 0.5,
            colours: vec![(0.0, 0x00ff_ffff), (0.1, 0xffff_ffff), (1.0, 0x0030_3030)],
        };
        let s = tparticle2_shells(&b, 0.5, &[(0.0, 0xffff_ffff)], [0.0; 3], 0.1);
        assert_eq!(s.len(), 1);
        let n = bparticles_states(&b, 0.1).len();
        assert!(n > 0 && s[0].vertices.len() <= n * 12);
        // (the head is the brighter end: the head curve's white)
        assert!(s[0].vertices.iter().any(|v| v.colour == [1.0, 1.0, 1.0, 1.0]));
    }

    #[test]
    fn a_ground_grid_lies_on_the_ground_and_fades_from_its_centre() {
        // (template 71233: a 20 by 20 grid of 2, blue, fading in over 2 s and out over the last 2 of 10, round)
        let g = mao_formats::gfx::GroundGrid {
            flags: 0xe203,
            duration: 10.0,
            material: 58,
            points: 20,
            fade_mode: 2,
            scale: (3.0, 3.0),
            fade: (2.0, 2.0),
            colour: 0xff80_c0ff,
            spacing: 2.0,
            lift: 0.25,
            wave: 5.0,
            scale_rate: (0.1, 0.1),
            offset: (0.5, 0.5),
            offset_rate: (-0.02, 0.02),
        };
        let flat = |_: f32, _: f32| Some(1.0);
        let s = groundgrid_shells(&g, [0.0; 3], 5.0, &flat);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].vertices.len(), 19 * (40 - 2) * 3);
        assert!(s[0].vertices.iter().all(|v| v.position[0].abs() <= 19.0 + 1e-3 && v.position[2] >= 1.25 - 1e-4));
        // (the corners have faded out: round fade beyond the half side)
        let corner = s[0].vertices.iter().find(|v| (v.position[0] + 19.0).abs() < 1e-3 && (v.position[1] + 19.0).abs() < 1e-3).unwrap();
        assert_eq!(corner.colour[3], 0.0);
        // (half way into the fade in, half as strong)
        let early = groundgrid_shells(&g, [0.0; 3], 1.0, &flat);
        let a = s[0].vertices.iter().map(|v| v.colour[3]).fold(0.0, f32::max);
        let b = early[0].vertices.iter().map(|v| v.colour[3]).fold(0.0, f32::max);
        assert!(b <= a * 0.5 + 1e-3);
        assert!(groundgrid_shells(&g, [0.0; 3], 10.0, &flat).is_empty());
    }

    #[test]
    fn a_rand_gate_holds_births_to_the_frames_it_lets_through() {
        // (no mask: born when due)
        assert_eq!(gated_birth(0.37, 0, 1004), 0.37);
        // (a mask of 7: born at a frame at or after it was due, whose stand-in rand() has the three low bits clear)
        let mut frames = std::collections::BTreeSet::new();
        for k in 1..200 {
            let due = k as f32 / 16.0;
            let born = gated_birth(due, 7, 1004);
            assert!(born >= due - 1e-5 && born.is_finite());
            let frame = (born / GATE_FRAME).round() as u32;
            assert!((born - frame as f32 * GATE_FRAME).abs() < 1e-5);
            assert_eq!(((hash(frame, 1004) * 32767.0) as u32) & 7, 0);
            frames.insert(frame);
        }
        // (so flames come in clumps: fewer frames than flames)
        assert!(frames.len() < 199);
    }

    #[test]
    fn a_ground_shake_is_strongest_near_and_follows_its_curve() {
        // (template 72380: 2.3 s, felt to 30 away, up to 0.2)
        let v = Visual::GroundShake { duration: 2.3, reach: 30.0, curve: vec![(0.0, 0.0), (0.1, 0.2), (0.9, 0.2), (1.0, 0.0)] };
        assert!((shake(&v, [0.0; 3], 1.0, [0.0; 3]) - 0.2).abs() < 1e-5);
        assert!((shake(&v, [0.0; 3], 1.0, [15.0, 0.0, 0.0]) - 0.1).abs() < 1e-5);
        assert_eq!(shake(&v, [0.0; 3], 1.0, [40.0, 0.0, 0.0]), 0.0);
        assert_eq!(shake(&v, [0.0; 3], 2.4, [0.0; 3]), 0.0);
    }

    #[test]
    fn rage_flames_stream_back_off_a_disc_behind_the_body() {
        // (template 2200: sixteen flames a second off a disc 0.5 wide a quarter behind the feet, a second each, growing 3 to 1 wide)
        let f = mao_formats::gfx::Fire {
            flags: 5,
            place: [0.0, 0.0, -0.25],
            attach: 0,
            duration: -1.0,
            material: 9,
            rate: 16.0,
            radius: (0.0, 0.5),
            speed: 4.0,
            width: (3.0, 1.0),
            height: (3.0, 3.0),
            start: [1.0; 4],
            end: [1.0; 4],
            life: 1.0,
            push_heights: (0.0, 4.0),
            push: 0,
            push_strength: 0.25,
            mask: 0,
        };
        // facing +y (heading 0): the flames start within 0.5 of a point a quarter behind and run back along −y
        let at = fire_particles(&f, [0.0; 3], 0.0, 5.0);
        assert!((15..=17).contains(&at.len()), "{}", at.len());
        for p in &at {
            assert!(p.position[1] <= -0.25 + 0.5 + 1e-4 && p.position[0].abs() <= 0.5 + 1e-4 && p.position[2].abs() <= 0.5 + 1e-4);
            assert!(p.size >= 3.0 - 1e-4 && p.size <= 3.0 + 1e-4);
        }
        // (with flag 0x100 they rise instead)
        let rising = fire_particles(&mao_formats::gfx::Fire { flags: 0x105, ..f.clone() }, [0.0; 3], 0.0, 5.0);
        assert!(rising.iter().all(|p| p.position[1] >= -0.75 - 1e-4 && p.position[2] >= -0.5 - 1e-4));
    }

    #[test]
    fn spiral2_ribbons_climb_round_the_point_and_turn() {
        // (template 71108: five green ribbons of 25 steps, 3 high, a turn of 3.5 about a radius of 1, spinning at −5)
        let s = mao_formats::gfx::Spiral2 {
            flags: 0x201,
            attach: 0,
            duration: 10.0,
            material: 96,
            ribbons: 5,
            segments: 25,
            pulse: 4.0,
            band: 0.5,
            rise: 3.0,
            angle: 0.0,
            turn: 3.5,
            texture: 10.0,
            spin: (-5.0, 0.0),
            fade_out: 0.9,
            fade_in: 0.1,
            colours: vec![(0.0, 0x0040_7040), (0.5, 0xff40_7040), (0.9, 0xff40_7040), (1.0, 0)],
            radii: vec![(0.0, 1.0), (0.9, 1.0), (1.0, 1.0)],
        };
        let at = spiral2_shells(&s, [0.0; 3], 6.0, 1.0);
        assert_eq!(at.len(), 5);
        assert_eq!(at[0].vertices.len(), (50 - 2) * 3);
        for v in &at[0].vertices {
            assert!((v.position[0].hypot(v.position[1]) - 1.0).abs() < 1e-4);
            assert!(v.position[2] >= -0.5 - 1e-4 && v.position[2] <= 3.0 + 0.5);
        }
        assert!(spiral2_shells(&s, [0.0; 3], 10.0, 1.0).is_empty());
        // (the spin turns the ribbons)
        let later = spiral2_shells(&s, [0.0; 3], 6.1, 1.0);
        assert!((at[0].vertices[0].position[0] - later[0].vertices[0].position[0]).abs() > 1e-3);
        // (on a body of twice the torso: twice the radius and the rise, the band as it was)
        let big = spiral2_shells(&s, [0.0; 3], 6.0, 2.0);
        for v in &big[0].vertices {
            assert!((v.position[0].hypot(v.position[1]) - 2.0).abs() < 1e-4);
            assert!(v.position[2] >= -0.5 - 1e-4 && v.position[2] <= 6.0 + 0.5 + 1e-4);
        }
        assert!(big[0].vertices.iter().any(|v| v.position[2] > 3.0 + 0.5 + 0.1));
    }

    #[test]
    fn the_torso_scale_is_the_sphere_over_the_usual_bodys_times_the_body_scale() {
        // (the usual body's word 0x05000500: radius 0.25075, so scale 1; none: 1)
        let usual = mao_formats::catmesh::CatMesh { colour: 0x0500_0500, ..Default::default() };
        let frame = torso_frame(&usual);
        assert!((torso_scale(std::slice::from_ref(&frame)) - 1.0).abs() < 1e-6);
        assert_eq!(torso_scale(&[]), 1.0);
        // (a body at 150%: its frames taken through the scale)
        let k = 1.5;
        let scaled: mao_formats::model::Matrix = [k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, k, 0.0, 0.0, 0.0, 0.0, 1.0];
        let m = mao_formats::model::multiply(&frame.1, &scaled);
        assert!((torso_scale(&[(frame.0.clone(), m)]) - 1.5).abs() < 1e-5);
        assert!((body_scale(&[(frame.0.clone(), m)]) - 1.5).abs() < 1e-5);
        assert_eq!(body_scale(&[]), 1.0);
        // (turned a quarter about the up axis as well: the same)
        let turned: mao_formats::model::Matrix = [0.0, 0.0, -k, 0.0, 0.0, k, 0.0, 0.0, k, 0.0, 0.0, 0.0, 3.0, 4.0, 5.0, 1.0];
        let m = mao_formats::model::multiply(&frame.1, &turned);
        assert!((torso_scale(&[(frame.0.clone(), m)]) - 1.5).abs() < 1e-5 && (body_scale(&[(frame.0.clone(), m)]) - 1.5).abs() < 1e-5);
        // (a word whose top byte is over 127: a negative radius, kept)
        let odd = mao_formats::catmesh::CatMesh { colour: 0xff00_0000, ..Default::default() };
        assert!(torso_scale(&[torso_frame(&odd)]) < 0.0);
        // (a big creature's word 0x19001900: radius 1.34375)
        let big = mao_formats::catmesh::CatMesh { colour: 0x1900_1900, ..Default::default() };
        assert!((torso_scale(&[torso_frame(&big)]) - 1.34375 / 0.25075).abs() < 1e-4);
    }

    #[test]
    fn a_sky_flash_comes_down_from_the_height_and_fades() {
        // (template 43108: Gift of Life's six cones 60 high, 0.45 wide, coming down in 0.4 s and fading over 4.5)
        let s = mao_formats::gfx::SkyFlash {
            flags: 0x3a03,
            attach: 0,
            material: 13,
            cycles: 1,
            rise: 0.4,
            fall: 4.5,
            cones: 6,
            segments: 10,
            texture: (4.0, 60.0),
            height: 60.0,
            radii: (0.45, 0.45),
            steps: (0.003, 0.003),
            growth: (0.0, 0.0),
            colours: [(0x00ff_ffff, 0x00ff_ffff), (0xffff_ffff, 0xffff_ffff), (0x00ff_ffff, 0x00ff_ffff)],
        };
        let flat = |_: f32, _: f32| Some(0.0);
        let at = skyflash_shells(&s, [0.0; 3], 2.0, &flat, 1.0);
        assert_eq!(at.len(), 6);
        let top = at[0].vertices.iter().map(|v| v.position[2]).fold(f32::MIN, f32::max);
        let bottom = at[0].vertices.iter().map(|v| v.position[2]).fold(f32::MAX, f32::min);
        assert!((top - 60.0).abs() < 1e-3 && bottom.abs() < 1e-3);
        // (falling: the middle's colour to the end's)
        assert!(at[0].vertices[0].colour[3] < 1.0 && at[0].vertices[0].colour[3] > 0.4);
        assert!(skyflash_shells(&s, [0.0; 3], 4.9, &flat, 1.0).is_empty());
        // flag 0x400: half way through the rise the cone is half as long, hung from the top
        let grow = mao_formats::gfx::SkyFlash { flags: 0x3e03, ..s.clone() };
        let half = skyflash_shells(&grow, [0.0; 3], 0.2, &flat, 1.0);
        let low = half[0].vertices.iter().map(|v| v.position[2]).fold(f32::MAX, f32::min);
        assert!((low - 30.0).abs() < 1e-3);
        // (a negative radius below is that many torso radii: -0.9 on a torso of 0.5 is 0.45)
        let torso = mao_formats::gfx::SkyFlash { radii: (-0.9, s.radii.1), ..s.clone() };
        assert_eq!(skyflash_shells(&torso, [0.0; 3], 2.0, &flat, 0.5), at);
    }

    #[test]
    fn tparticle_streaks_fly_and_fade_in_and_out_over_the_duration() {
        // (template 71342: twenty white streaks thrown up and out, falling at 6.5, their heads bright at half the second)
        let p = mao_formats::gfx::TParticle {
            flags: 0x203,
            attach: 0,
            duration: 1.0,
            material: 55,
            kind: 0,
            count: 20,
            spread: 2.0,
            drag: 0.2,
            lift: -6.5,
            low: [-8.0, -2.0, -8.0],
            high: [8.0, 8.0, 8.0],
            colours: [(0x00ff_ffff, 0x00ff_ffff), (0x00ff_ffff, 0xffff_ffff), (0x00ff_ffff, 0x00ff_ffff)],
            widths: [(0.075, 0.075); 3],
            sharp: false,
        };
        assert_eq!(p.look(0.5).unwrap().0, (0x00ff_ffff, 0xffff_ffff));
        assert!(p.look(1.1).is_none());
        let s = tparticle_shells(&p, [0.0; 3], 0.5);
        assert_eq!(s.len(), 1);
        assert!(s[0].additive && s[0].vertices.len() == 20 * 2 * 6);
        // (each within the spread plus the box's reach by then)
        assert!(s[0].vertices.iter().all(|v| v.position.iter().all(|c| c.abs() < 10.0)));
        // kind 1: still streaks from the point to their tails
        let one = mao_formats::gfx::TParticle { kind: 1, spread: 10.0, ..p.clone() };
        let a = tparticle_shells(&one, [0.0; 3], 0.2);
        let b = tparticle_shells(&one, [0.0; 3], 0.7);
        assert_eq!(a[0].vertices.iter().map(|v| v.position).collect::<Vec<_>>(), b[0].vertices.iter().map(|v| v.position).collect::<Vec<_>>());
    }

    #[test]
    fn a_tracer3_drags_its_nano_and_lays_its_sprites_along_the_line() {
        // (templates 2660 and 2683: 50 a second, blue; the nano 300 sprites a second, half a unit, half a second, drifting half a
        // unit a second)
        let nano = Nano {
            flags: 1797,
            attach: 0,
            duration: -1.0,
            material: 10,
            rate: 300.0,
            width: (0.5, 0.5),
            height: (0.5, 0.5),
            start: [1.0; 4],
            end: [0.0, 1.0, 1.0, 1.0],
            mask: 0,
            heading: (0.0, std::f32::consts::TAU),
            rise: (-std::f32::consts::FRAC_PI_2, std::f32::consts::FRAC_PI_2),
            speed: (1.0, 1.0),
            burst: 1,
            scale: 0.5,
            life: (0.5, 0.5),
            push_heights: (0.5, 0.0),
            push: 0,
            push_strength: 0.0,
        };
        let t = Tracer3 { speed: 50.0, colour: [1.0, 0.1, 0.3, 1.0], child: nano.clone() };
        let (from, to) = ([0.0, 0.0, 1.0], [20.0, 0.0, 1.0]);
        let at = tracer3_particles(&t, from, to, 0.2);
        // (the point 10 along: sprites from the caster up to it, the youngest brightest)
        assert!(at.len() > 50, "{}", at.len());
        assert!(at.iter().all(|p| p.position[0] > -0.3 && p.position[0] < 10.3 && (p.position[2] - 1.0).abs() < 0.3));
        assert!(at.iter().all(|p| (p.colour[2] - 1.0).abs() < 1e-5 && p.colour[3] <= 1.0));
        // gone once the point is at the target (0.4 s)
        assert!(tracer3_particles(&t, from, to, 0.41).is_empty());
        // a still nano at a point keeps 150 alive at 300 a second for half a second
        let still = nano_particles(&nano, &|_| [0.0; 3], 2.0, None, None);
        assert!((140..=152).contains(&still.len()), "{}", still.len());
    }

    #[test]
    fn a_tracer1_model_flies_its_streaks_along_the_line() {
        // (template 45694: three streaks along the model's y, turned a quarter about x so y runs along the flight)
        let t = Tracer1 {
            flags: 2050,
            place: [0.0; 3],
            turn: [std::f32::consts::FRAC_PI_2, 0.0, 0.0],
            material: 16,
            colour: 0xff4c_99ff,
            size: 0.06,
            copies: 1,
            streaks: vec![([0.0, -1.25, 0.15], [0.0, 0.675, 0.0]), ([0.0, -0.25, 0.03], [0.0, 1.155, 0.06]), ([0.0, 0.225, 0.18], [0.0, 1.275, -0.3])],
        };
        let s = tracer1_shells(&t, [10.0, 0.0, 1.0], [1.0, 0.0, 0.0], [10.0, -10.0, 1.0]);
        assert_eq!(s.len(), 1);
        assert_eq!(s[0].vertices.len(), 3 * 6);
        // (the streaks lie along the flight, from about −1.3 to 1.3 of the point)
        let xs: Vec<f32> = s[0].vertices.iter().map(|v| v.position[0] - 10.0).collect();
        assert!(xs.iter().all(|&x| x > -1.4 && x < 1.4) && xs.iter().any(|&x| x < -1.2) && xs.iter().any(|&x| x > 1.2));
        assert!(s[0].vertices.iter().all(|v| v.position[1].abs() < 0.35));
        // two copies make twice the streaks
        assert_eq!(tracer1_shells(&Tracer1 { copies: 2, ..t.clone() }, [0.0; 3], [1.0, 0.0, 0.0], [0.0, -10.0, 0.0])[0].vertices.len(), 2 * 3 * 6);
    }

    #[test]
    fn a_toggle_starts_its_child_as_the_vehicle_moves_off() {
        let child = Visual::Sprite(Sprite { attach: 0, offset: [0.0; 3], duration: 1.0, material: 8, flags: 0, width: (0.5, 0.5), height: (0.5, 0.5), colour_a: [1.0; 4], colour_b: [1.0; 4], period: 1.0, cycles: -1, pulse: 0.0, pulse_rate: 0.0 });
        // (template 72412: the hoverbike's puff as it moves off, again at each start; 72416 its stream, stopped with the bike)
        let puff = Visual::Toggle { child: Box::new(child.clone()), flags: 0x2c03, mask: 0, places: Vec::new() };
        let stream = Visual::Toggle { child: Box::new(child), flags: 0xac03, mask: 0, places: Vec::new() };
        let pf = (655, 0);
        let still = Motion { moving: false, started: None };
        assert!(visual_particles(&resolve_toggles(&puff, 5.0, &still, pf), [0.0; 3], 5.0, Reach::Small).is_empty());
        let off = Motion { moving: true, started: Some(4.6) };
        let p = resolve_toggles(&puff, 5.0, &off, pf);
        assert!(matches!(&p, Visual::Delayed(_, start) if (start - 4.6).abs() < 1e-5));
        assert_eq!(visual_particles(&p, [0.0; 3], 5.0, Reach::Small).len(), 1);
        // (the puff plays out after a stop; the stream does not)
        let stopped = Motion { moving: false, started: Some(4.6) };
        assert_eq!(visual_particles(&resolve_toggles(&puff, 5.0, &stopped, pf), [0.0; 3], 5.0, Reach::Small).len(), 1);
        assert!(visual_particles(&resolve_toggles(&stream, 5.0, &stopped, pf), [0.0; 3], 5.0, Reach::Small).is_empty());
        // (a list of playfields without flag 0x800 passes only on them, FUN_101125ed)
        let only = Visual::Toggle { child: Box::new(Visual::Meta(vec![Visual::Meta(Vec::new())])), flags: 0, mask: 0, places: vec![4001] };
        assert_eq!(resolve_toggles(&only, 1.0, &off, pf), Visual::Meta(Vec::new()));
        assert_eq!(resolve_toggles(&only, 1.0, &off, (4001, 0)), Visual::Meta(vec![Visual::Meta(Vec::new())]));
        // (with 0x800 every playfield but the listed; a mask the playfield's first flag word must meet)
        assert!(toggle_passes(0x800, 0, &[4001], pf) && !toggle_passes(0x800, 0, &[4001], (4001, 0)));
        assert!(!toggle_passes(0x800, 2, &[], pf) && toggle_passes(0x800, 2, &[], (655, 6)));
        assert!(!toggle_passes(0, 0, &[], pf));
        // (with 0x400 and no 0x2000 the child is made again each time it ends: a one-second sprite restarted at 2 s)
        let one = Visual::Sprite(Sprite { attach: 0, offset: [0.0; 3], duration: 1.0, material: 8, flags: 0, width: (0.5, 0.5), height: (0.5, 0.5), colour_a: [1.0; 4], colour_b: [1.0; 4], period: 1.0, cycles: -1, pulse: 0.0, pulse_rate: 0.0 });
        let life = pulse_timing(&one).1;
        let again = Visual::Toggle { child: Box::new(one.clone()), flags: 0xc00, mask: 0, places: Vec::new() };
        assert!(matches!(resolve_toggles(&again, 2.5 * life, &still, pf), Visual::Delayed(_, start) if (start - 2.0 * life).abs() < 1e-4));
        // (without 0x400 the toggle ends with its child: the child as it is, played once)
        let once = Visual::Toggle { child: Box::new(one.clone()), flags: 0x800, mask: 0, places: Vec::new() };
        assert_eq!(resolve_toggles(&once, 2.5 * life, &still, pf), one);
    }

    /// A destroyed tower's wreck (kind 3010) as 61043 has it: in over 0.2 s, solid, out over the last second of 300; as an
    /// effect mesh it is its file, unturned, with that fading.
    #[test]
    fn a_wreck_fades_in_stands_and_fades_out() {
        let w = Wreck { flags: 771, attach: 2013, duration: 300.0, mesh: 2, rise: 0.2, fall: 1.0, height: 0.0, spin: 0.0 };
        assert_eq!(w.file(), Some("tower_destroyed_controller.abiff"));
        assert_eq!((w.opacity(0.0), w.opacity(0.2), w.opacity(150.0), w.opacity(299.0)), (0.0, 1.0, 1.0, 1.0));
        assert!((w.opacity(0.1) - 0.5).abs() < 1e-6 && (w.opacity(299.5) - 0.5).abs() < 1e-4);
        let m = w.as_mesh().unwrap();
        assert_eq!((m.mesh_file(false), m.mesh_file(true)), (Some("tower_destroyed_controller.abiff"), Some("tower_destroyed_controller.abiff")));
        for t in [0.0, 0.05, 0.1, 0.2, 10.0, 299.0, 299.25, 299.9] {
            let p = m.pose(t).unwrap();
            assert!((p.opacity - w.opacity(t)).abs() < 1e-3, "{t}: {} against {}", p.opacity, w.opacity(t));
            assert_eq!((p.offset, p.angle, p.scale), ([0.0; 3], 0.0, 1.0));
        }
        assert!(m.pose(300.0).is_none());
        // (another mesh number is no mesh; a sequence's wreck is made at its start)
        assert!(Wreck { mesh: 4, ..w.clone() }.as_mesh().is_none());
        let hit = Visual::Meta(vec![Visual::Delayed(Box::new(Visual::Wreck(w.clone())), 1.5), Visual::Wreck(w.clone())]);
        assert_eq!(visual_wrecks(&hit).iter().map(|(w, t)| (w.mesh, *t)).collect::<Vec<_>>(), [(2, 1.5), (2, 0.0)]);
    }

    /// The tower sites' lightning, as its two kind-1013 templates read (70004 the standing beam, 70003 the pulse along
    /// it): the beam is the whole line for ten seconds, the pulse half a metre running at ten metres a second.
    #[test]
    fn a_round_beam_runs_along_its_line() {
        let beam = Tracer { flags: 2, duration: 10.0, speed: 0.0, reach: 100.0, radius: 0.02, colour: 0x3333_7fff, passes: (0, 0), black: false };
        let pulse = Tracer { flags: 3, duration: -1.0, speed: 10.0, reach: 0.5, radius: 0.05, colour: 0x337f_7fff, passes: (0, 0), black: false };
        assert_eq!(beam.span(40.0, 3.0), Some((0.0, 40.0)));
        assert_eq!(beam.span(40.0, 10.5), None);
        assert_eq!((beam.lasts(40.0), pulse.lasts(40.0)), (10.0, 4.0));
        assert_eq!(pulse.span(40.0, 1.0), Some((10.0, 10.5)));
        assert_eq!(pulse.span(40.0, 3.98).map(|s| s.1), Some(40.0));
        assert_eq!(pulse.span(40.0, 4.0), None);
        // (at most five lengths of the line a second; nothing on a line under a centimetre)
        assert_eq!(pulse.span(1.0, 0.1), Some((0.5, 1.0)));
        assert_eq!(pulse.span(0.005, 0.0), None);
        // (pass 0: the whole radius, the colour a quarter as bright; the narrow passes the colour itself)
        assert_eq!(laser_pass(0.02, 0x3333_7fff, 0), (0.02, [12.0 / 255.0, 31.0 / 255.0, 63.0 / 255.0]));
        assert!((laser_pass(0.08, 0x3333_7fff, 3).0 - 0.05).abs() < 1e-6);
        assert_eq!(laser_pass(0.08, 0x3333_7fff, 6).1, [51.0 / 255.0, 127.0 / 255.0, 1.0]);
        assert!((laser_pass(0.08, 0x3333_7fff, 6).0 - 0.02).abs() < 1e-6);
        assert!((laser_pass(0.08, 0x3333_7fff, 7).0 - 0.01).abs() < 1e-6);
        // (16 sides and two fans, about the line from the near end to the far end)
        let shells = tracer_shells(&pulse, [0.0, 0.0, 5.0], [40.0, 0.0, 5.0], 1.0);
        assert_eq!(shells.len(), 1);
        assert!(shells[0].additive && shells[0].sprite == NO_SPRITE);
        assert_eq!(shells[0].vertices.len(), 16 * 2 * 3 + 2 * 16 * 3);
        for v in &shells[0].vertices {
            assert!((10.0 - 1e-4..=10.5 + 1e-4).contains(&v.position[0]), "{:?}", v.position);
            assert!((v.position[1].hypot(v.position[2] - 5.0)) <= 0.05 + 1e-4);
        }
        // (a black near edge has no near fan; two passes are two shells, the second narrower and shorter)
        let two = Tracer { passes: (1, 0), black: true, ..pulse.clone() };
        let shells = tracer_shells(&two, [0.0, 0.0, 5.0], [40.0, 0.0, 5.0], 1.0);
        assert_eq!(shells.iter().map(|s| s.vertices.len()).collect::<Vec<_>>(), [16 * 2 * 3 + 16 * 3; 2]);
        let least = |s: &Shell| s.vertices.iter().map(|v| v.position[0]).fold(f32::MAX, f32::min);
        assert!((least(&shells[0]) - (10.0 + 0.05 / 8.0)).abs() < 1e-4 && (least(&shells[1]) - 10.0).abs() < 1e-4);
        // (a shot of them lives as long as the longer one)
        let shot = Shot { from: [0.0, 0.0, 5.0], to: [40.0, 0.0, 5.0], tracer: Some(Visual::Meta(vec![Visual::Tracer(beam), Visual::Tracer(pulse)])), hit: None };
        assert_eq!(shot.lasts(), 10.0);
        assert_eq!((shot.shells(1.0, [0.0; 3]).len(), shot.shells(5.0, [0.0; 3]).len(), shot.shells(10.5, [0.0; 3]).len()), (2, 1, 0));
    }

    #[test]
    fn a_tracer5_streak_runs_from_the_caster_to_the_target() {
        // (template 45689: white, 50 a second, the lead half a unit ahead, 0.025 wide)
        let t = Tracer5 { flags: 2, material: 15, speed: 50.0, lead: 0.5, width: 0.025, colour: 0xffff_ffff };
        let (from, to, eye) = ([0.0, 0.0, 1.0], [20.0, 0.0, 1.0], [10.0, -10.0, 1.0]);
        assert!((t.flight(20.0) - 0.4).abs() < 1e-6);
        let s = tracer5_shell(&t, from, to, 0.2, eye).unwrap();
        // three links, two triangles between each pair
        assert_eq!(s.vertices.len(), 4 * 3);
        let xs: Vec<f32> = s.vertices.iter().map(|v| v.position[0]).collect();
        assert!(xs.iter().any(|&x| (x - 10.5).abs() < 1e-4) && xs.iter().any(|&x| (x - 10.0).abs() < 1e-4) && xs.iter().any(|&x| x.abs() < 1e-4));
        // (the ribbon across the line as the eye sees it: up, here)
        assert!(s.vertices.iter().all(|v| (v.position[2] - 1.0).abs() <= 0.025 + 1e-5 && v.position[1].abs() < 1e-5));
        assert!(tracer5_shell(&t, from, to, 0.4, eye).is_none());
        // (a short line: at most five lengths a second)
        assert!((t.flight(2.0) - 0.2).abs() < 1e-6);
    }

    #[test]
    fn a_kind_8_bparticle_pops_its_particles_after_a_wait_and_shrinks_them_away() {
        // (template 97121: Pulse of Frost's ten pale blue pops of 5 by 5 within ±1)
        let b = mao_formats::gfx::BParticle {
            flags: 0x203,
            attach: 2011,
            duration: -1.0,
            material: 100,
            kind: 8,
            count: 10,
            spread: 1.0,
            motion: 0,
            shape: 0,
            fading: 0,
            spin: 5.5,
            phase_rate: 2.0,
            colours: [0x00aa_80ff, 0xffaa_dbff, 0x00aa_80ff],
            fade: [0.0; 3],
            sizes: [(10.0, 10.0), (5.0, 5.0), (0.0, 0.0)],
            frame_rate: 1.0,
            bounds: 1,
            ramp: (-1.0, -1.0),
        };
        let at = bparticle_particles(&b, [0.0; 3], 0.05);
        assert!(!at.is_empty() && at.len() <= 10);
        for p in &at {
            assert!(p.position.iter().all(|c| c.abs() <= 1.0 + 1e-5));
            // (a full width of at most 10: the half sizes 5 and 5)
            assert!(p.size > 0.0 && p.size <= 10.0 + 1e-4);
        }
        // all have popped by a second
        assert!(bparticle_particles(&b, [0.0; 3], 0.6).is_empty());
        // with a duration the look runs from the start's to the middle's and on to the end's
        let timed = mao_formats::gfx::BParticle { duration: 2.0, ramp: (0.25, 0.75), ..b.clone() };
        assert_eq!(timed.look(0.25).unwrap().1, (7.5, 7.5));
        assert_eq!(timed.look(1.0).unwrap(), (0xffaa_dbff, (5.0, 5.0)));
        assert_eq!(timed.look(2.0).unwrap().1, (0.0, 0.0));
        assert!(timed.look(2.1).is_none());
    }

    #[test]
    fn vulcan_rocks_are_thrown_up_fall_bounce_and_rest() {
        // (template 45060: rocks at 18 a second, 72° to 90° up, 23 at most, 256 tries a second over seven kinds of which only
        // kind 4 has a mesh)
        let r = VulcanRocks { flags: 1, place: [0.0; 3], attach: 0, duration: -1.0, speed: 18.0, angles: (1.257, 1.571), most: 23.0, rate: 256.0, kinds: vec![4, 5, 6, 7, 8, 9, 10], endless: false };
        let flat = |_: f32, _: f32| Some(0.0);
        let early = vulcan_rocks(&r, [0.0; 3], 0.5, 7, &flat);
        assert!(!early.is_empty() && early.len() <= 23 && early.iter().all(|k| k.mesh == "rock01.abiff"));
        // (up to 18² / 19.6 ≈ 16.5 high, near the point)
        assert!(early.iter().all(|k| k.at[2] >= 0.0 && k.at[2] < 16.6 && k.at[0].hypot(k.at[1]) < 18.0 * 0.31 * 0.5 + 0.1));
        let mid = vulcan_rocks(&r, [0.0; 3], 2.0, 7, &flat);
        assert_eq!(mid.len(), 23);
        // every rock comes to rest on the ground, and then the effect has ended
        assert!(vulcan_rocks(&r, [0.0; 3], ROCKS_LAST - 0.1, 7, &flat).is_empty());
        // (a kind without a mesh throws nothing)
        assert!(vulcan_rocks(&VulcanRocks { kinds: vec![5], ..r.clone() }, [0.0; 3], 1.0, 7, &flat).is_empty());
    }

    #[test]
    fn a_trail_samples_its_frames_and_draws_four_crossed_ribbons() {
        // (template 72301: a hoverboard's blue exhaust, ten samples, 0.2 wide, blown back four to five units a second)
        let t = Trail2 {
            flags: 0x1c03,
            place: [0.0; 3],
            turn: [0.0; 3],
            attach: 2006,
            duration: -1.0,
            material: 45,
            samples: 10,
            period: 0.0,
            rate: 0.5,
            thrust: 4.0,
            fluctuate: 1.0,
            colours: vec![(0.0, 0xff70_8eff), (1.0, 0xff70_8eff)],
            widths: (vec![(0.0, 0.2)], vec![(0.0, 0.2)]),
        };
        let mut s = TrailState::default();
        // standing still facing +y, the frame's z (the server's z) pointing along the world's y
        let place = Locator::feet([0.0; 3], 0.0);
        for k in 0..30 {
            s.step(&t, &place, k as f32 / 30.0, k as f32 / 30.0, [0.0, 1.0, 0.0]);
        }
        assert_eq!(s.samples.len(), 10);
        // the oldest sample blown along z (the world's y) by 4–5 units a second over its age, the head at the frame
        let oldest = s.samples.front().unwrap().at;
        assert!(oldest[1] > 4.0 * 9.0 / 30.0 * 0.9 && oldest[1] < 5.0 * 10.0 / 30.0 * 1.1, "{oldest:?}");
        assert_eq!(s.head.unwrap().at, [0.0; 3]);
        // (the head is behind the oldest along forward: black with flag 0x800)
        assert_eq!(s.head.unwrap().colour, 0);
        let shells = s.shells(&t);
        assert_eq!(shells.len(), 4);
        // ten points: nine samples and the head, two vertices each, as triangles
        assert_eq!(shells[0].vertices.len(), (20 - 2) * 3);
        // moving forward faster than the blow, it is coloured
        let mut m = TrailState::default();
        for k in 0..30 {
            let place = Locator::feet([0.0, k as f32 * 0.5, 0.0], 0.0);
            m.step(&t, &place, k as f32 / 30.0, k as f32 / 30.0, [0.0, 1.0, 0.0]);
        }
        assert_eq!(m.head.unwrap().colour, 0xff70_8eff);
        // (the half-width along the frame's x)
        assert!((m.head.unwrap().x[0] - 0.2).abs() < 1e-6);
    }

    #[test]
    fn a_shock_wave_spreads_its_rings_one_after_another_with_cones_rising() {
        // (template 43104: nine rings a quarter second apart, each 1.5 s, from −2..0 to 14..15, red fading out; nine cones)
        let s = ShockWave {
            flags: 0x3801,
            life: 1.5,
            ring_material: 34,
            segments: 40,
            rings: 9,
            radii: [-2.0, 0.0, 14.0, 15.0],
            colours: [0xffff_5050, 0xffff_1515, 0x00ff_2020, 0x00ff_1515],
            texture: (10.0, -1.0),
            lift: 0.21,
            interval: 0.25,
            cones: 9,
            cone_material: 13,
            cone_segments: 10,
            cone_texture: (1.0, 1.0),
            height: 40.0,
            widths: [1.3, 1.3, -0.05, 0.75],
            cone_colours: [0x80ff_2020, 0x00ff_ffff],
        };
        assert!((s.length() - 3.5).abs() < 1e-5);
        let flat = |_: f32, _: f32| Some(0.0);
        // at 0.3 s: rings 0 and 1, and the nine cones
        let at = shockwave_shells(&s, [0.0; 3], 0.3, &flat);
        assert_eq!(at.len(), 2 + 9);
        // ring 0 at 0.2 of its life: inner radius 1.2, outer 3, laid 0.21 over the ground
        let ring = &at[0];
        assert_eq!(ring.vertices.len(), 80 * 3);
        let r = |v: &ShellVertex| v.position[0].hypot(v.position[1]);
        assert!((r(&ring.vertices[0]) - 1.2).abs() < 1e-4 && (r(&ring.vertices[1]) - 3.0).abs() < 1e-4);
        assert!((ring.vertices[0].position[2] - 0.21).abs() < 1e-6);
        // cone 0 1.3 wide below and above, 40 tall; cone 2 above 1.3 × 0.75² − 0.1
        let cone = &at[2 + 2];
        let top = cone.vertices.iter().map(|v| v.position[2]).fold(0.0, f32::max);
        assert!((top - 40.0).abs() < 1e-4);
        let top_r = cone.vertices.iter().filter(|v| v.position[2] > 39.0).map(r).fold(0.0, f32::max);
        assert!((top_r - (1.3 * 0.5625 - 0.1)).abs() < 1e-3);
        // (0.3 s is 0.2 into the second interval: the cones' below alpha 1 × 0x80, above 0)
        assert!((at[2].vertices[0].colour[3] - 128.0 / 255.0).abs() < 1e-3);
        // past the last birth the cones are gone; past the last ring's life, everything
        assert_eq!(shockwave_shells(&s, [0.0; 3], 2.4, &flat).len(), 5);
        assert!(shockwave_shells(&s, [0.0; 3], 3.6, &flat).is_empty());
    }

    #[test]
    fn an_effect_mesh_grows_spins_and_fades_by_its_run() {
        // (template 71224: the EMP blast at the target, growing 2 + 10 t + 10 t² over 2.5 s, its opacity in by 0.1 and out)
        let m = EffectMesh {
            flags: 1027,
            place: [0.0; 3],
            turn: [0.0; 3],
            attach: 0,
            duration: 2.5,
            motion: 0,
            mesh: 4,
            offset: [0.0; 3],
            velocity: [0.0; 3],
            acceleration: [0.0; 3],
            axis: [0.0, 1.0, 0.0],
            spin: [0.0, 0.0, 0.0],
            scale: [2.0, 10.0, 20.0],
            effect: 4,
            opacity: vec![(0.0, 0.0), (0.1, 1.0), (1.0, 0.0)],
            file: None,
        };
        assert_eq!(m.mesh_file(false), Some("EP03_EMP_blast.abiff"));
        let p = m.pose(0.5).unwrap();
        assert!((p.scale - (2.0 + 5.0 + 2.5)).abs() < 1e-5);
        // (0.5 / 2.5 = 0.2 of the way: from 1 at 0.1 to 0 at 1)
        assert!((p.opacity - (1.0 - 0.1 / 0.9)).abs() < 1e-5);
        assert!(m.pose(2.5).is_none());
        // one triangle a unit out along x: scaled, then set on the feet; the heading turns it about the up axis
        let tri = mao_formats::model::Part {
            name: String::new(),
            world: mao_formats::model::IDENTITY,
            vertices: vec![mao_formats::model::Vertex { position: [1.0, 0.0, 0.0], normal: [0.0; 3], uv: [0.0; 2], colour: mao_formats::model::Vertex::UNBAKED }; 3].into(),
            indices: vec![0, 1, 2].into(),
            material: Default::default(),
        };
        let model = mao_formats::model::Model { parts: vec![tri], ..Default::default() };
        let shells = effect_mesh_shells(&m, &model, &|_, _| 7, &Locator::feet([10.0, 20.0, 30.0], 0.0), None, 0.5);
        assert_eq!(shells.len(), 1);
        assert!(shells[0].additive && shells[0].sprite == NO_SPRITE);
        let v = shells[0].vertices[0].position;
        assert!((v[0] - (10.0 + 9.5)).abs() < 1e-4 && (v[1] - 20.0).abs() < 1e-4 && (v[2] - 30.0).abs() < 1e-4);
        // (a quarter turn of heading: the model's x to the world's −y, as `trs_matrix`'s turn about Y does)
        let turned = effect_mesh_shells(&m, &model, &|_, _| 7, &Locator::feet([0.0; 3], std::f32::consts::FRAC_PI_2), None, 0.5);
        let v = turned[0].vertices[0].position;
        assert!(v[0].abs() < 1e-4 && (v[1] + 9.5).abs() < 1e-4);
        // a spin about up by a quarter turn takes x to −z (the world's −y), a bob lifts the offset
        let spun = EffectMesh { spin: [std::f32::consts::FRAC_PI_2, 0.0, 0.0], scale: [1.0, 0.0, 0.0], opacity: Vec::new(), duration: -1.0, ..m.clone() };
        let v = effect_mesh_shells(&spun, &model, &|_, _| 7, &Locator::feet([0.0; 3], 0.0), None, 1.0)[0].vertices[0].position;
        assert!(v[0].abs() < 1e-4 && (v[1] + 1.0).abs() < 1e-4);
        let bob = EffectMesh { motion: 1, velocity: [0.0, 1.5, 0.0], duration: 8.0, ..spun.clone() };
        assert!((bob.pose(4.0).unwrap().offset[1] - 1.5 * 8.0 / std::f32::consts::TAU * 2.0).abs() < 1e-4);
        // (the run's offset is in the world's axes: the heading leaves it alone; flag 0x400 turns up toward the camera)
        let moved = EffectMesh { offset: [0.0, 0.0, 2.0], ..spun.clone() };
        let v = effect_mesh_shells(&moved, &model, &|_, _| 7, &Locator::feet([0.0; 3], 1.0), None, 1.0)[0].vertices[0].position;
        assert!((v[1] - (2.0 + (-(std::f32::consts::FRAC_PI_2 + 1.0).sin()))).abs() < 1e-4, "{v:?}");
        let up = mao_formats::model::Part { vertices: vec![mao_formats::model::Vertex { position: [0.0, 1.0, 0.0], normal: [0.0; 3], uv: [0.0; 2], colour: mao_formats::model::Vertex::UNBAKED }; 3].into(), ..model.parts[0].clone() };
        let upward = mao_formats::model::Model { parts: vec![up], ..Default::default() };
        let faced = EffectMesh { flags: 0x400, ..spun.clone() };
        let v = effect_mesh_shells(&faced, &upward, &|_, _| 7, &Locator::feet([0.0; 3], 0.0), Some([0.0, 0.0, 0.0]), 1.0);
        assert!(v.is_empty() || v[0].vertices[0].position[2] > 0.99);
        let v = effect_mesh_shells(&faced, &upward, &|_, _| 7, &Locator::feet([0.0; 3], 0.0), Some([1.0, 0.0, 0.0]), 1.0)[0].vertices[0].position;
        // (the half vector of up and (1, 0, 0) is 45° over: up turned twice that, onto x)
        assert!((v[0] - 1.0).abs() < 1e-4 && v[2].abs() < 1e-4, "{v:?}");
        // (flag 0x800: gone within 5 of the camera, half at 10)
        let near = EffectMesh { flags: 0x800, ..spun.clone() };
        assert!(effect_mesh_shells(&near, &model, &|_, _| 7, &Locator::feet([0.0; 3], 0.0), Some([3.0, 0.0, 0.0]), 1.0).is_empty());
        assert!((effect_mesh_shells(&near, &model, &|_, _| 7, &Locator::feet([0.0; 3], 0.0), Some([9.0, 0.0, 0.0]), 1.0)[0].vertices[0].colour[3] - 0.4).abs() < 1e-4);
        // (the locator's E2 turn by π takes x to −x)
        let t = locator_turn([0.0, 0.0, std::f32::consts::PI], false);
        assert!((t[0][0] + 1.0).abs() < 1e-5);
        // at the dynel itself the feet; at an attractor the body's frame for it, and none without a body
        let feet = Locator::feet([0.0; 3], 0.0);
        assert_eq!(visual_meshes(&Visual::EffectMesh(m.clone()), feet, 0.5, &|_| None).len(), 1);
        let fan = EffectMesh { attach: 2006, ..m.clone() };
        assert!(visual_meshes(&Visual::EffectMesh(fan.clone()), feet, 0.5, &|_| None).is_empty());
        // (a board's Attractor07_special half a metre ahead (server z) and turned a quarter about up, on a body scaled 1.2)
        let (s, c) = (1.2 * std::f32::consts::FRAC_PI_2.sin(), 1.2 * std::f32::consts::FRAC_PI_2.cos());
        let special = [c, 0.0, -s, 0.0, 0.0, 1.2, 0.0, 0.0, s, 0.0, c, 0.0, 3.0, 1.0, 0.5, 1.0];
        let head = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.8, 0.0, 1.0];
        let board = vec![("Attractor01_head".to_string(), head), ("Attractor07_special".to_string(), special)];
        let place = Locator::attractor(2006, &board).unwrap();
        assert_eq!(place.origin, [3.0, 0.5, 1.0]);
        assert!((place.scale - 1.2).abs() < 1e-5 && (place.axes[0][2] + 1.0).abs() < 1e-5);
        // (a missing attractor falls back to the head's, as does a missing bone; the weapon is not given)
        assert_eq!(Locator::attractor(2007, &board).unwrap().origin, [0.0, 0.0, 1.8]);
        assert_eq!(Locator::attractor(1013, &board).unwrap().origin, [0.0, 0.0, 1.8]);
        assert!(Locator::attractor(3000, &board).is_none() && Locator::attractor(999, &board).is_none() && Locator::attractor(1019, &board).is_none());
        assert!(Locator::attractor(1006, &[("Attractor07_special".to_string(), special)]).is_none());
        // (a bone by its whole name: 1014 the right calf)
        let calf = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.1, 0.4, -0.2, 1.0];
        let with_bones = vec![("Attractor01_head".to_string(), head), ("Bip01 L Calf_ac".to_string(), head), ("Bip01 R Calf_ac".to_string(), calf)];
        assert_eq!(Locator::attractor(1014, &with_bones).unwrap().origin, [0.1, -0.2, 0.4]);
        let found = visual_meshes(&Visual::EffectMesh(fan.clone()), feet, 0.5, &|a| Locator::attractor(a, &board));
        assert_eq!(found.len(), 1);
        // the triangle a unit along x: grown 9.5 (and 1.2 by the body with 0x200), turned by the frame onto the server's −z
        // (the world's −y), from the attractor's point
        let v = effect_mesh_shells(&fan, &model, &|_, _| 7, &place, None, 0.5)[0].vertices[0].position;
        assert!((v[0] - 3.0).abs() < 1e-3 && (v[1] - (0.5 - 9.5)).abs() < 1e-3 && (v[2] - 1.0).abs() < 1e-3, "{v:?}");
        let grown = EffectMesh { flags: m.flags | 0x200, ..fan };
        let v = effect_mesh_shells(&grown, &model, &|_, _| 7, &place, None, 0.5)[0].vertices[0].position;
        assert!((v[1] - (0.5 - 9.5 * 1.2)).abs() < 1e-3, "{v:?}");
    }

    /// The Coalescing Energy Cascade's shell (effect 96111, GfxControlShield2) as the original's `fill` makes it: in the
    /// CAT mesh's own measure and scaled by the scale the body is drawn at, and over the CAT mesh alone.
    #[test]
    fn a_shell_is_made_in_the_meshs_measure_and_over_the_skin_alone() {
        let s = Shield2 {
            flags: 0x61400,
            duration: 15.0,
            wobble: 0,
            mapping: 0,
            alpha: 2,
            material: 77,
            scale: (2.0, 2.0),
            speed: (15.0, 1.0),
            rate: 10.0,
            passes: 1,
            mesh: -1,
            colours: vec![(0.0, 0), (0.45, 0xffff_ffff), (1.0, 0)],
            pushes: vec![(0.0, 0.01), (1.0, 0.01)],
        };
        let points = [[0.1, 0.05, 0.3], [0.2, -0.1, 0.9], [-0.15, 0.1, 1.4]];
        let small = crate::blobshadow::Surface { positions: points.to_vec(), normals: vec![[1.0, 0.0, 0.0]; 3], uvs: vec![[0.25, 0.5]; 3], indices: vec![0, 1, 2] };
        let grown = crate::blobshadow::Surface { positions: points.iter().map(|p| p.map(|c| c * 3.0)).collect(), ..small.clone() };
        let one = shield2_shell(&s, &small, 1.0, [0.0; 3], 0.0, 6.0).unwrap();
        let three = shield2_shell(&s, &grown, 3.0, [0.0; 3], 0.0, 6.0).unwrap();
        for (a, b) in one.vertices.iter().zip(&three.vertices) {
            // (three times as far off the skin, lit where the same point of the mesh is lit at its own size)
            for k in 0..3 {
                assert!((b.position[k] - 3.0 * a.position[k]).abs() < 1e-5, "{:?} {:?}", a.position, b.position);
            }
            assert!((a.colour[3] - b.colour[3]).abs() < 1e-4, "{:?} {:?}", a.colour, b.colour);
        }
        assert!((three.vertices[0].position[0] - (0.3 + 0.03)).abs() < 1e-6);
        // (a body of 3 points that wears a helmet of 1200: the 1000 points past which flag 0x40000 draws no shell are the
        // CAT mesh's, and the helmet gets none)
        let vertex = |position: [f32; 3]| mao_formats::model::Vertex { position, normal: [1.0, 0.0, 0.0], ..Default::default() };
        let part = |n: usize| mao_formats::model::Part { name: "p".into(), world: mao_formats::model::IDENTITY, vertices: (0..n).map(|k| vertex([0.1, 0.5 + 0.001 * k as f32, 0.2])).collect::<Vec<_>>().into(), indices: vec![0, 1, 2].into(), material: Default::default() };
        let worn = crate::blobshadow::Caster::new(&[part(3), part(1200)], &mao_formats::model::IDENTITY, false, 1);
        let shells = visual_shells(&Visual::Shield2(s.clone()), &worn.surface, [0.0; 3], 0.0, 6.0);
        assert_eq!(shells.iter().map(|shell| shell.vertices.len()).collect::<Vec<_>>(), vec![3]);
        // (a CAT mesh past the 1000 itself still has none)
        let big = crate::blobshadow::Caster::new(&[part(1200)], &mao_formats::model::IDENTITY, false, 1);
        assert!(visual_shells(&Visual::Shield2(s), &big.surface, [0.0; 3], 0.0, 6.0).is_empty());
    }

    #[test]
    fn a_second_shield_follows_its_curves_over_the_duration() {
        // (template 72274: thin smoke added, red in from 0 to 0.4, out from 0.6, pushed 0.01, the alpha by sines and time)
        let s = Shield2 {
            flags: 0x61400,
            duration: 20.0,
            wobble: 0,
            mapping: 0,
            alpha: 2,
            material: 32,
            scale: (2.0, 2.0),
            speed: (3.0, 1.0),
            rate: 10.0,
            passes: 1,
            mesh: -1,
            colours: vec![(0.0, 0), (0.4, 0xffff_3030), (0.6, 0xffff_3030), (1.0, 0)],
            pushes: vec![(0.0, 0.01), (1.0, 0.01)],
        };
        assert_eq!(s.colour_at(0.0), 0);
        assert_eq!(s.colour_at(0.5), 0xffff_3030);
        // (half way in: each channel (0 × 128 + c × 128) >> 8)
        assert_eq!(s.colour_at(0.2), 0x7f7f_1818);
        assert_eq!(s.colour_at(1.5), 0);
        assert!((s.push_at(0.3) - 0.01).abs() < 1e-6);
        let surface = crate::blobshadow::Surface { positions: vec![[0.0, 0.0, 1.0], [0.5, 0.0, 1.0], [0.0, 0.5, 1.2]], normals: vec![[1.0, 0.0, 0.0]; 3], uvs: vec![[0.25, 0.5]; 3], indices: vec![0, 1, 2] };
        let shell = shield2_shell(&s, &surface, 1.0, [0.0; 3], 0.0, 10.0).unwrap();
        assert!(shell.additive && shell.vertices.len() == 3);
        let v = shell.vertices[0];
        assert!((v.position[0] - 0.01).abs() < 1e-6);
        // (the texture (uv + speed × time) × scale at half the duration; the colour doubled)
        assert!((v.uv[0] - (0.25 + 1.5) * 2.0).abs() < 1e-5 && (v.uv[1] - (0.5 + 0.5) * 2.0).abs() < 1e-5);
        assert!((v.colour[0] - 2.0).abs() < 1e-6 && v.colour[3] >= 0.0 && v.colour[3] <= 2.0);
        assert!(shield2_shell(&s, &surface, 1.0, [0.0; 3], 0.0, 20.0).is_none());
        // (a mech's mesh is not drawn; nor past 1000 vertices with flag 0x40000)
        assert!(shield2_shell(&Shield2 { mesh: 0, ..s.clone() }, &surface, 1.0, [0.0; 3], 0.0, 10.0).is_none());
        let big = crate::blobshadow::Surface { positions: vec![[0.0; 3]; 1001], normals: vec![[0.0; 3]; 1001], uvs: vec![[0.0; 2]; 1001], indices: vec![0, 1, 2] };
        assert!(shield2_shell(&s, &big, 1.0, [0.0; 3], 0.0, 10.0).is_none());
        assert!(shield2_shell(&Shield2 { flags: 0x1400, ..s.clone() }, &big, 1.0, [0.0; 3], 0.0, 10.0).is_some());
    }

    #[test]
    fn suns_stand_at_the_point_in_mode_4_and_stack_above_it_in_mode_0() {
        // (template 17000: Electricify, 0.4 wide, 300 ms, blue)
        let four = Suns { mode: 4, attach: 1000, material: 2, colour_a: [1.0, 0.3, 0.3, 1.0], colour_b: [1.0, 0.3, 0.3, 1.0], duration: 1.0, size: 0.4, step: 15.99, life: 0.3 };
        let at = suns_particles(&four, [1.0, 2.0, 3.0], 0.5);
        assert!(at.len() >= 20 && at.len() <= 32, "{}", at.len());
        assert!(at.iter().all(|p| p.position == [1.0, 2.0, 3.0] && p.size == 0.4 && p.colour == [0.3, 0.3, 1.0, 1.0]));
        assert!(suns_particles(&four, [1.0, 2.0, 3.0], 1.0).is_empty());
        // (template 43768: eight halos two above, 0.6 growing by 0.25 each, over 180 s, turning (k − 4) × time / 2)
        let zero = Suns { mode: 0, attach: 1000, material: 8, colour_a: [0.0; 4], colour_b: [0.0; 4], duration: 180.0, size: 0.6, step: 0.25, life: 0.0 };
        let mid = suns_particles(&zero, [0.0; 3], 90.0);
        assert_eq!(mid.len(), 8);
        assert!(mid.iter().all(|p| p.position == [0.0, 0.0, 2.0] && (p.colour[3] - 0xc0 as f32 / 255.0).abs() < 1e-5));
        assert!((mid[7].size - (0.6 + 7.0 * 0.25)).abs() < 1e-3);
        assert!((mid[0].spin - -180.0).abs() < 1e-3 && mid[4].spin == 0.0 && (mid[7].spin - 135.0).abs() < 1e-3);
        assert!(suns_particles(&zero, [0.0; 3], 0.0).iter().all(|p| p.size == 0.0));
    }

    #[test]
    fn a_shield_is_the_mesh_pushed_out_fading_in_and_gone_at_its_duration() {
        // (template 43608: cyan at 0x88, 0.255 out, thin smoke scrolling, in over a second, 3 s, added)
        let s = Shield { flags: 0x400, duration: 3.0, material: 32, colour: 0x8800_ffff, push: 0.255, point: [0.0; 3], axis: [0.0; 3], mapping: 0, scale: (2.0, 2.0), fade: 1.571, distance: 15.0, most: 1.571, speed: (0.05, 0.2), looping: 0, loop_range: (0.0, 0.0), ending: 1, end_time: 0.0, end_from: 0.0 };
        let surface = crate::blobshadow::Surface { positions: vec![[0.0, 0.0, 1.0], [1.0, 0.0, 1.0], [0.0, 1.0, 1.0]], normals: vec![[0.0, 0.0, 1.0]; 3], uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]], indices: vec![0, 1, 2] };
        let at = |t: f32| shield_shell(&s, &surface, [0.0; 3], 0.0, t);
        let half = at(0.5).unwrap();
        assert!(half.additive && half.sprite == 32 && half.vertices.len() == 3);
        // pushed out along the normal, cyan, the alpha sin² of the fade times 0x88 / 255
        let v = half.vertices[1];
        assert!((v.position[2] - 1.255).abs() < 1e-5 && v.colour[..3] == [0.0, 1.0, 1.0]);
        let q = (1.571f32 * 0.5).sin();
        assert!((v.colour[3] - 136.0 / 255.0 * q * q).abs() < 1e-4);
        // the texture scrolls: (uv + speed t) × scale
        assert!((v.uv[0] - (1.0 + 0.05 * 0.5) * 2.0).abs() < 1e-5 && (v.uv[1] - 0.2 * 0.5 * 2.0).abs() < 1e-5);
        // fully in after a second, ended at its duration (no fade-out time)
        assert!((at(1.5).unwrap().vertices[0].colour[3] - 136.0 / 255.0).abs() < 1e-3);
        assert!(at(3.01).is_none());
        // a fade-out of mode 1 over a second: half at its middle
        let fading = Shield { end_time: 1.0, ..s.clone() };
        assert!((fading.time(2.5).unwrap().1 - 0.5).abs() < 1e-5 && fading.time(3.1).is_none());
        assert_eq!(pulse_timing(&Visual::Shield(s.clone())), (600.0, 3.0, 1));
        // (the mapping is taken in the model frame, turned with the character: mapping 2 runs along the model's x, which
        // a quarter turn points down the world's y)
        let planar = Shield { mapping: 2, speed: (0.0, 0.0), scale: (1.0, 1.0), ..s };
        let u = |heading: f32| shield_shell(&planar, &surface, [0.0; 3], heading, 0.5).unwrap().vertices[1].uv[0];
        assert!((u(0.0) - 1.0).abs() < 1e-5);
        assert!(u(std::f32::consts::FRAC_PI_2).abs() < 1e-5);
    }

    #[test]
    fn the_plasma_tracer_is_a_band_along_x_wobbling_and_gone_after_its_duration() {
        // (template 17500: green, a second)
        let v = Visual::Plasma { colour_a: [1.0, 0.3, 1.0, 0.3], colour_b: [1.0, 0.3, 1.0, 0.3], material: 8, duration: 1.0 };
        let at = visual_particles(&v, [5.0, 6.0, 7.0], 0.3, Reach::Small);
        assert_eq!(at.len(), 8);
        // from the point 0.75 along x, 0.2 wide, within a tenth of the waves' 0.75 of it, green
        let xs: Vec<f32> = at.iter().map(|p| p.position[0]).collect();
        assert!((xs[0] - 5.0).abs() < 1e-4 && (xs[7] - 5.75).abs() < 1e-4);
        assert!(at.iter().all(|p| p.position[1] == 6.0 && (p.position[2] - 7.25).abs() <= 0.075 + 1e-4 && p.size == 0.2));
        assert!(at.iter().all(|p| p.colour == [0.3, 1.0, 0.3, 1.0]));
        // it moves with time and ends with its duration
        assert_ne!(visual_particles(&v, [5.0, 6.0, 7.0], 0.5, Reach::Small)[0].position, at[0].position);
        assert!(visual_particles(&v, [5.0, 6.0, 7.0], 1.0, Reach::Small).is_empty());
    }

    #[test]
    fn a_burst_flare_streaks_out_at_once() {
        // (template 2100, the sprung mine's blast: no rate, a burst of 64 streaks living 1 to 2 s, emitting while under 4 − 2 s)
        let f = Flare { duration: 4.0, material: 9, rate: 0.0, width: (1.0, 2.0), colour_a: [1.0; 4], colour_b: [0.0, 1.0, 1.0, 1.0], gate: 0, azimuth: (0.0, 6.283), elevation: (0.0, 1.571), speed: (1.0, 8.0), head: 0.0, tail: 1.0, life: (1.0, 2.0), attach: 0, burst: 64 };
        assert_eq!(flare_particles(&f, [0.0; 3], 0.5, f32::INFINITY, None).len(), 64 * 3);
        let late = flare_particles(&f, [0.0; 3], 1.5, f32::INFINITY, None).len();
        assert!(late > 0 && late < 64 * 3);
        assert!(flare_particles(&f, [0.0; 3], 2.5, f32::INFINITY, None).is_empty());
    }

    #[test]
    fn a_cast_sparkles_at_both_hands_until_the_cast_ends() {
        let flare = |attach: i32| Flare { duration: -1.0, material: 15, rate: 16.0, width: (0.05, 0.1), colour_a: [1.0, 0.5, 0.4, 1.0], colour_b: [0.0, 0.5, 0.4, 1.0], gate: 0, azimuth: (0.0, 6.283), elevation: (-1.571, 1.571), speed: (0.35, 0.85), head: -0.3, tail: 1.0, life: (0.5, 1.0), attach, burst: 0 };
        // (template 46133: blue, phase 1 at 0–6 s, the beam at 4–5 s)
        let cast = Cast { material: 8, colour_a: [1.0, 0.2, 0.2, 1.0], colour_b: [0.0, 0.2, 0.2, 1.0], times: [0.0, 6.0, 8.0, 4.0, 5.0, 64.35, 70.0, 70.0, 80.0], flares: [Some(flare(2001)), Some(flare(2000))], released: false };
        let show = CastShow { feet: [10.0, 20.0, 0.0], heading: 0.0, cast, length: 1.2 };
        // nothing before the first particle, then streaks round each hand in the cast's colour, fading as they go
        assert!(cast_particles(&show, 0.01).is_empty());
        let at = cast_particles(&show, 0.8);
        assert!(at.len() >= 2 * 3 * 8, "{}", at.len());
        let hands = [attach_point(2001, 0.0, show.feet, 0.0), attach_point(2000, 0.0, show.feet, 0.0)];
        for p in &at {
            let near = hands.iter().map(|h| ((p.position[0] - h[0]).powi(2) + (p.position[1] - h[1]).powi(2) + (p.position[2] - h[2]).powi(2)).sqrt()).fold(f32::MAX, f32::min);
            assert!(near <= 0.85 + 1e-3, "{near}");
            assert!((p.colour[0] - 0.2).abs() < 1e-4 && (p.colour[2] - 1.0).abs() < 1e-4 && p.colour[3] <= 1.0);
        }
        // both hands: streaks to either side of the body
        assert!(at.iter().any(|p| p.position[0] < 10.0) && at.iter().any(|p| p.position[0] > 10.0));
        // gone with the cast; and a long cast shows the beam between the hands from 4 s
        assert!(cast_particles(&show, 1.3).is_empty());
        let long = CastShow { length: 10.0, ..show.clone() };
        let beam = cast_particles(&long, 4.2);
        assert!(beam.iter().any(|p| p.sprite == 8 && (p.size - 0.25).abs() < 0.6));
    }

    #[test]
    fn a_cast_runs_at_the_posed_hands_and_a_hit_at_its_posed_attach_point() {
        // (a body's frames in the server's frame, Y up: the left hand at x 3, height 1.4, z 5; the right at x 4; the head at 1.8)
        let at = |x: f32, y: f32, z: f32| {
            let mut m = [0.0f32; 16];
            (m[0], m[5], m[10], m[15]) = (1.0, 1.0, 1.0, 1.0);
            (m[12], m[13], m[14]) = (x, y, z);
            m
        };
        let attractors = vec![("Attractor03_lefthand".to_string(), at(3.0, 1.4, 5.0)), ("Attractor02_righthand".to_string(), at(4.0, 1.4, 5.0)), ("Attractor01_head".to_string(), at(3.5, 1.8, 5.0))];
        let origin = [3.5, 5.0, 0.0];
        // the body's own frame for 0, the attractors by name (Z up in the world), the head for a bone the body lacks, none else
        assert_eq!(body_place(0, &attractors, origin), Some(origin));
        assert_eq!(body_place(2001, &attractors, origin), Some([3.0, 5.0, 1.4]));
        assert_eq!(body_place(2000, &attractors, origin), Some([4.0, 5.0, 1.4]));
        assert_eq!(body_place(1013, &attractors, origin), Some([3.5, 5.0, 1.8]));
        assert_eq!(body_place(3000, &attractors, origin), None);
        let place = |attach: i32| body_place(attach, &attractors, origin);
        // the hand flares stream from those places, not from the standing figures round the feet
        let flare = |attach: i32| Flare { duration: -1.0, material: 15, rate: 16.0, width: (0.05, 0.1), colour_a: [1.0; 4], colour_b: [0.0, 1.0, 1.0, 1.0], gate: 0, azimuth: (0.0, 6.283), elevation: (-1.571, 1.571), speed: (0.35, 0.85), head: -0.3, tail: 1.0, life: (0.5, 1.0), attach, burst: 0 };
        let cast = Cast { material: 8, colour_a: [1.0; 4], colour_b: [0.0, 1.0, 1.0, 1.0], times: [0.0, 6.0, 8.0, 4.0, 5.0, 64.35, 70.0, 70.0, 80.0], flares: [Some(flare(2001)), Some(flare(2000))], released: false };
        let show = CastShow { feet: [100.0, 100.0, 0.0], heading: 0.0, cast, length: 10.0 };
        let sparks = cast_particles_on(&show, 0.8, &place);
        assert!(!sparks.is_empty());
        let hands = [[3.0, 5.0, 1.4], [4.0, 5.0, 1.4]];
        let near = |p: &Particle| hands.iter().map(|h| ((p.position[0] - h[0]).powi(2) + (p.position[1] - h[1]).powi(2) + (p.position[2] - h[2]).powi(2)).sqrt()).fold(f32::MAX, f32::min);
        assert!(sparks.iter().all(|p| near(p) <= 0.85 + 1e-3));
        assert!(sparks.iter().any(|p| p.position[0] < 3.5) && sparks.iter().any(|p| p.position[0] > 3.5));
        // the beam between them
        let beam: Vec<_> = cast_particles_on(&show, 4.2, &place).into_iter().filter(|p| p.sprite == 8).collect();
        assert!(!beam.is_empty() && beam.iter().all(|p| (p.position[1] - 5.0).abs() < 1e-3 && (p.position[2] - 1.4).abs() < 1e-3 && p.position[0] > 2.9 && p.position[0] < 4.1));
        // with no body known, the standing figures
        assert_eq!(cast_particles_on(&show, 0.8, &|_| None), cast_particles(&show, 0.8));
        // a hit's stars stand round the posed head (attach 1006 finds the head here), a running one's too, and not when the point
        // is a tracer's
        let s = Stars { mode: 19, colour_a: [1.0; 4], colour_b: [1.0; 4], size: 0.1, radius: 0.2, life: 1.0, swirl: 0.0, material: 15, attach: 1006, duration: -1.0, word11: 0.0, word30: 1000 };
        let shot = Shot { from: origin, to: [origin[0], origin[1], origin[2] + 1.2], tracer: None, hit: Some(Visual::Stars(s.clone())) };
        let hit = shot.particles_on(FLIGHT + 0.3, None, &place);
        assert!(!hit.is_empty() && hit.iter().all(|p| ((p.position[0] - 3.5).powi(2) + (p.position[1] - 5.0).powi(2) + (p.position[2] - 1.8).powi(2)).sqrt() <= 0.2 + 1e-3));
        let running = pulse_particles_on(&Visual::Stars(s.clone()), origin, 0.0, 0.3, None, &place, None);
        assert_eq!(running, visual_particles_on(&Visual::Stars(s.clone()), origin, 0.3, Reach::Body, &place));
        assert!(!running.is_empty() && running.iter().all(|p| (p.position[2] - 1.8).abs() <= 0.2 + 1e-3));
        assert_eq!(visual_particles_on(&Visual::Stars(s.clone()), origin, 0.3, Reach::Small, &place), visual_particles(&Visual::Stars(s), origin, 0.3, Reach::Small));
    }

    #[test]
    fn the_ring_is_the_cord_s_ribbon_laid_a_link_each_step_and_widening_as_it_fades() {
        let a = aura();
        let mut out = Vec::new();
        ring(&mut out, [10.0, 20.0, 5.0], 0.15, &a.helices[1], a.colour, 0.7);
        assert!(!out.is_empty());
        // on the ring's height, out from the centre by the radius to the drift of a whole life (15 steps of 0.025)
        for p in &out {
            let r = (p.position[0] - 10.0).hypot(p.position[1] - 20.0);
            assert!(p.position[2] == 5.0 && (0.15 * 0.99 - 1e-3..=0.15 * (1.0 + 0.025 * 15.0) + 1e-3).contains(&r), "{r}");
            assert!(p.colour[3] > 0.0 && p.colour[3] <= 1.0 && p.size == 0.1);
        }
        // no more than the 32 newest links, and a life of 0.5 s at 30 a second is 15 of them
        let steps = (0.7f32 * 12.566 / 0.45).floor() as usize;
        assert!(steps > 15);
    }

    /// A creature's rings on the bones it has (a pet or a polymorph with a person's skeleton; the user's report of
    /// 2026-12-22: on a leet they hung in the air at a person's height): each ring lies in its bone's frame turned by
    /// the template, at the body's scale. The bone must be the body's own: the head attractor the original's locator
    /// falls back to does not stand in for it (`a_creature_s_rings_wrap_a_body_without_their_bones`).
    #[test]
    fn a_creature_s_rings_lie_in_its_own_frames() {
        let a = aura();
        let helix = &a.helices[1];
        // (the head's bone at (3, 1.4, 5) in the server's frame, the body twice its size)
        let head = ("Bip01 Head_ac".to_string(), [2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 3.0, 1.4, 5.0, 1.0]);
        let frames = [head];
        let at = Locator::named(helix.attach, &frames).unwrap();
        assert_eq!((at.origin, at.scale), ([3.0, 5.0, 1.4], 2.0));
        // the turn of a quarter about the second axis: the ring stands across the frame's first axis, the offset along it
        let (centre, axes) = ring_frame(helix, -0.25, &at);
        let near = |a: [f32; 3], b: [f32; 3]| (0..3).all(|k| (a[k] - b[k]).abs() < 1e-5);
        assert!(near(centre, [2.5, 5.0, 1.4]) && near(axes[0], [0.0, -2.0, 0.0]) && near(axes[1], [0.0, 0.0, 2.0]), "{centre:?} {axes:?}");
        let v = Visual::Spiral(a.clone());
        let find = |attach: i32| Locator::named(attach, &frames);
        let on = pulse_particles_on(&v, [3.0, 5.0, 0.0], 0.0, 0.7, None, &|_| None, Some(CreatureRings { bone: &find, fit: None }));
        assert!(!on.is_empty());
        // (the sprites lie along the chords between the links, a step of 0.45 apart: a little inside the ring)
        for p in &on {
            let r = (p.position[1] - 5.0).hypot(p.position[2] - 1.4);
            assert!((p.position[0] - 2.5).abs() < 1e-5 && (0.3 * 0.97..=0.3 * (1.0 + 0.025 * 15.0) + 1e-3).contains(&r), "{:?} {r}", p.position);
        }
        // the same pulse on a player's body: level, at the standing figure's height
        let standing = pulse_particles_on(&v, [3.0, 5.0, 0.0], 0.0, 0.7, None, &|_| None, None);
        // (fewer sprites: the ring on the body of twice the size is twice as long)
        assert!(!standing.is_empty() && standing.len() < on.len() && standing.iter().all(|p| (p.position[2] - 1.87).abs() < 1e-4));
        // a body with neither the bone nor points to wrap shows no ring, and the head's attractor is no head bone
        let none = |attach: i32| Locator::named(attach, &[]);
        assert!(pulse_particles_on(&v, [3.0, 5.0, 0.0], 0.0, 0.7, None, &|_| None, Some(CreatureRings { bone: &none, fit: None })).is_empty());
        let attractor = [("Attractor01_head".to_string(), frames[0].1)];
        assert!(Locator::named(1006, &attractor).is_none() && Locator::named(2002, &attractor).is_some() && Locator::attractor(1006, &attractor).is_some());
    }

    /// A polymorphed character's rings (the user's test of 2026-12-22: on a leet every ring of every buff lay at the
    /// head's attractor, a collar and a knot over the head): a creature's skeleton has no bone by a person's names, so
    /// the rings wrap the body it has. Each lies level round the body's middle, as wide and as long as the body is there
    /// and a little more, as high up the body as its bone is up a person, its ribbon thinner on a smaller body.
    #[test]
    fn a_creature_s_rings_wrap_a_body_without_their_bones() {
        // (a body 0.8 m wide, 3 m long and 1.2 m high standing at (3, 5, 0), facing `heading`)
        let body = |heading: f32| {
            let (right, forward) = ([heading.cos(), -heading.sin()], [heading.sin(), heading.cos()]);
            let mut points = Vec::new();
            for i in 0..=8 {
                for j in 0..=30 {
                    for k in 0..=6 {
                        let (x, y) = (-0.4 + 0.1 * i as f32, -1.5 + 0.1 * j as f32);
                        points.push([3.0 + right[0] * x + forward[0] * y, 5.0 + right[1] * x + forward[1] * y, 0.2 * k as f32]);
                    }
                }
            }
            points
        };
        let fit = BodyFit::of(&body(0.0), [3.0, 5.0, 0.0], 0.0).unwrap();
        let near = |a: f32, b: f32| (a - b).abs() < 0.15 * b.abs().max(0.1);
        assert!(near(fit.centre[0], 3.0) && near(fit.centre[1], 5.0) && fit.centre[2] == 0.0 && near(fit.height, 1.2), "{fit:?}");
        assert!(near(fit.half[0], 0.4) && near(fit.half[1], 1.5) && near(fit.axes[0][0], 1.0) && near(fit.axes[1][1], 1.0), "{fit:?}");
        assert!(BodyFit::of(&[], [3.0, 5.0, 0.0], 0.0).is_none());
        let a = aura();
        let none = |_: i32| None;
        let rings = |a: &Aura, fit: BodyFit| pulse_particles_on(&Visual::Spiral(a.clone()), [3.0, 5.0, 0.0], 0.0, 0.7, None, &|_| None, Some(CreatureRings { bone: &none, fit: Some(fit) }));
        // the head's ring: level, near the top of the body, round it outside its sides and ends
        let head = rings(&a, fit);
        assert!(!head.is_empty());
        let z = head[0].position[2];
        assert!(z > 0.85 * 1.2 && z <= 1.1 * 1.2, "{z}");
        for p in &head {
            let (x, y) = ((p.position[0] - 3.0) / 0.4, (p.position[1] - 5.0) / 1.5);
            let out = x.hypot(y);
            assert!(p.position[2] == z && (1.0..1.9).contains(&out), "{:?} {out}", p.position);
            // (the ribbon of a body two thirds of a person's height: the root of two thirds as wide)
            assert!((p.size - 0.1 * (1.2f32 / 1.8).sqrt()).abs() < 0.005, "{}", p.size);
        }
        // (round the whole body: sprites before it, behind it and at both sides)
        assert!(head.iter().any(|p| p.position[1] > 6.4) && head.iter().any(|p| p.position[1] < 3.6));
        assert!(head.iter().any(|p| p.position[0] > 3.35) && head.iter().any(|p| p.position[0] < 2.65));
        // a calf's ring lies low on it, a spine's between
        let on = |attach: i32| {
            let mut b = a.clone();
            b.helices.iter_mut().for_each(|h| h.attach = attach);
            rings(&b, fit)[0].position[2]
        };
        assert!(on(1014) < 0.4 * 1.2 && on(1014) > 0.0 && on(1002) > on(1014) && on(1002) < z, "{} {} {z}", on(1014), on(1002));
        // the body turned a quarter: the ring's long way turns with it
        let turned = rings(&a, BodyFit::of(&body(std::f32::consts::FRAC_PI_2), [3.0, 5.0, 0.0], std::f32::consts::FRAC_PI_2).unwrap());
        assert!(turned.iter().any(|p| p.position[0] > 4.4) && turned.iter().all(|p| (p.position[1] - 5.0).abs() < 0.9));
    }

    #[test]
    fn a_placeholder_that_spins_backwards_never_steps_so_draws_nothing() {
        let a = aura();
        let mut back = Vec::new();
        ring(&mut back, [0.0; 3], 0.15, &a.helices[0], a.colour, 0.7);
        assert!(a.helices[0].spin < 0.0 && back.is_empty());
        // the whole aura: only the forward ring shows
        let all = visual_particles(&Visual::Spiral(a.clone()), [0.0; 3], 0.7, Reach::Body);
        let mut forward = Vec::new();
        ring(&mut forward, attach_point(1006, -0.25, [0.0; 3], 0.0), 0.15, &a.helices[1], a.colour, 0.7);
        assert_eq!(all, forward);
    }

    #[test]
    fn the_calibration_file_is_read_by_mesh_and_animation() {
        let table = parse_calibration("# mesh anim calibration
29902	29914	0.70
29902	30227	0.50

broken line
");
        assert_eq!(table.get(&(29902, 29914)), Some(&0.7));
        assert_eq!(table.get(&(29902, 30227)), Some(&0.5));
        assert_eq!(table.len(), 2);
    }

    #[test]
    fn stars_stand_in_their_sphere_with_colours_between_the_two() {
        let s = Stars { mode: 19, colour_a: [1.0, 1.0, 0.0, 0.0], colour_b: [1.0, 0.0, 0.0, 1.0], size: 0.5, radius: 0.7, life: 1.0, swirl: 30.0, material: 8, attach: 1000, duration: -1.0, word11: 0.0, word30: 1 };
        let stars = stars_particles(&s, [10.0, 20.0, 5.0], 0.6, false);
        assert!(!stars.is_empty());
        for p in &stars {
            let d = ((p.position[0] - 10.0).powi(2) + (p.position[1] - 20.0).powi(2) + (p.position[2] - 5.0).powi(2)).sqrt();
            assert!(d <= 0.7 + 1e-4, "{d}");
            assert!(p.colour[0] >= 0.0 && p.colour[0] <= 1.0 && p.colour[2] >= 0.0 && p.colour[2] <= 1.0 && p.colour[1] == 0.0);
            assert!(p.size >= 0.0 && p.size <= 0.5 + 1e-5);
        }
        // mode 6 rises: later stars sit higher than their birth height
        let s6 = Stars { mode: 6, ..s };
        let high = stars_particles(&s6, [0.0; 3], 0.9, false).iter().map(|p| p.position[2]).fold(f32::MIN, f32::max);
        assert!(high > 0.2, "{high}");
        // nothing before the first star is born
        assert!(stars_particles(&s6, [0.0; 3], 0.0, false).len() <= 1);
        // a ring: all 128 on one circle that swells with time
        let ring = Stars { mode: 7, duration: 4.0, swirl: 1.0, word30: 1, ..s.clone() };
        let at = |time: f32| stars_particles(&ring, [0.0; 3], time, false);
        assert_eq!(at(1.0).len(), 128);
        let reach = |p: &Particle| (p.position[0].powi(2) + p.position[1].powi(2)).sqrt();
        assert!(reach(&at(2.0)[0]) > reach(&at(1.0)[0]));
        // thrown stars fall
        let thrown = Stars { mode: 4, ..s.clone() };
        let low = stars_particles(&thrown, [0.0; 3], 0.9, false).iter().map(|p| p.position[2]).fold(f32::MAX, f32::min);
        assert!(low < -0.1, "{low}");
    }

    #[test]
    fn the_cords_wind_round_the_line_of_flight() {
        let c = Cords { width: 0.1, radius: 0.25, colour: [1.0, 0.5, 0.5, 1.0], material: 15, duration: 1.0 };
        let links = cords_particles(&c, [0.0, 0.0, 1.0], [10.0, 0.0, 1.0], 0.2);
        assert_eq!(links.len(), 60);
        // every link within the winding's reach of the line, spread along it
        for p in &links {
            let off = (p.position[1].powi(2) + (p.position[2] - 1.0).powi(2)).sqrt();
            assert!(off <= 0.25 * 1.2 * 1.5 + 1e-4, "{off}");
            assert!(p.position[0] >= -0.2 && p.position[0] <= 11.0, "{:?}", p.position);
        }
        let xs: Vec<f32> = links.iter().map(|p| p.position[0]).collect();
        assert!(xs.iter().cloned().fold(f32::MIN, f32::max) > 9.0);
        // the winding turns with time
        let later = cords_particles(&c, [0.0, 0.0, 1.0], [10.0, 0.0, 1.0], 0.25);
        assert!(later[5].position != links[5].position);
    }

    #[test]
    fn a_deform_ramps_in_ripples_and_ramps_out() {
        let d = Deform { mode: 1, duration: 1.1, strength: 1.0, ramp_in: 0.1, ramp_out: 1.0, frequency: 0.1, amplitude: 0.05 };
        assert!((d.strength_at(0.05) - 0.5).abs() < 1e-5);
        assert!((d.strength_at(0.1) - 1.0).abs() < 1e-5);
        assert!(d.strength_at(0.6) < 1.0 && d.strength_at(0.6) > 0.0);
        assert_eq!(d.strength_at(1.2), 0.0);
        let mut parts = vec![mao_formats::model::Part { name: String::new(), world: mao_formats::model::IDENTITY, vertices: vec![mao_formats::model::Vertex { position: [0.0, 1.0, 0.0], normal: [1.0, 0.0, 0.0], uv: [0.0; 2], colour: mao_formats::model::Vertex::UNBAKED }].into(), indices: vec![].into(), material: Default::default() }];
        deform_parts(&mut parts, &d, 0.3);
        let x = parts[0].vertices[0].position[0];
        assert!((0.0..=0.05 + 1e-6).contains(&x), "{x}");
        assert_eq!(parts[0].vertices[0].position[1], 1.0);
        // (FUN_100d776f's phase: t = 0.03, ((0 + 13t) × 13 + (1 − 11t) × 17 + 0) × 11 + t = 181.09; 0.05 × sin² of it × the
        // strength, 0.8 here, ramping out)
        assert!((x - 0.032482).abs() < 1e-4, "{x}");
        // mode 3 swells every vertex alike by sin(age) × 0.05 × strength
        let swell = Deform { mode: 3, ..d };
        parts[0].vertices[0].position = [0.0, 1.0, 0.0];
        deform_parts(&mut parts, &swell, 0.3);
        assert!((parts[0].vertices[0].position[0] - 0.011821).abs() < 1e-5, "{:?}", parts[0].vertices[0].position);
    }

    #[test]
    fn sparks_fly_out_fade_and_fall() {
        let s = Sparks { colour_a: [1.0, 1.0, 1.0, 0.0], colour_b: [0.0, 1.0, 0.0, 0.0], width: (0.1, 0.3), height: (0.1, 0.3), azimuth: (0.0, 6.28), elevation: (0.3, 1.2), speed: (2.0, 3.0), scale: 1.0, life: (0.8, 1.0), count: 8, gravity: -9.8, material: 16, attach: 1000, gate: 0, push: 0, push_heights: (0.0, 8.0), push_strength: 1.0 };
        let early = sparks_particles(&s, [0.0; 3], 0.1);
        assert!(early.len() >= 8 && early.len() <= 23, "{}", early.len());
        // they rise at first, then gravity brings them below the start
        assert!(early.iter().all(|p| p.position[2] > 0.0));
        let late = sparks_particles(&s, [0.0; 3], 0.79);
        assert!(late.iter().any(|p| p.position[2] < 0.0));
        // the alpha fades toward the end colour's
        assert!(late.iter().all(|p| p.colour[3] < early[0].colour[3]));
        // all gone past the longest life
        assert!(sparks_particles(&s, [0.0; 3], 1.3).is_empty());
    }

    fn emitter() -> Emitter {
        Emitter { id: 1, kind: 1005, start: [1.0, 0.5, 0.4, 1.0], end: [0.0, 0.5, 0.4, 1.0], size: (0.1, 0.2), life: 1.0, rate: 10.0, azimuth: 6.28, elevation: (-1.57, 1.57), speed: (0.5, 1.0), gravity: 0.0, material: 15 }
    }

    #[test]
    fn an_emitter_makes_its_rate_of_particles_that_fade_and_grow() {
        let e = emitter();
        // after 0.55 s, 6 particles have been born (at 0.0, 0.1 ... 0.5), all still alive
        let now = emitter_particles(&e, [0.0; 3], 0.55, 2.0);
        assert_eq!(now.len(), 6);
        // the oldest is the faintest and the largest
        let (oldest, youngest) = (&now[0], &now[5]);
        assert!(oldest.colour[3] < youngest.colour[3]);
        assert!(oldest.size > youngest.size);
        // once the emitter stopped (at 0.3 s) and everything has lived out, nothing is left
        assert!(emitter_particles(&e, [0.0; 3], 3.0, 0.3).is_empty());
        // the same time gives the same particles
        assert_eq!(emitter_particles(&e, [1.0, 2.0, 3.0], 0.4, 1.0), emitter_particles(&e, [1.0, 2.0, 3.0], 0.4, 1.0));
        // a dense cloud of big sprites keeps the template's own alpha, and a particle just born sits on the origin
        let dense = Emitter { rate: 200.0, size: (2.0, 2.0), ..emitter() };
        let born = emitter_particles(&dense, [1.0, 2.0, 3.0], 0.0, 1.0);
        assert_eq!(born.len(), 1);
        assert_eq!(born[0].colour[3], 1.0);
        assert_eq!(born[0].position, [1.0, 2.0, 3.0]);
    }

    /// The fly-mode flash's kind (1006, `_GfxControlFlare1_t`): a burst of thirteen streaks (FUN_100de65e), four rounds of
    /// three a quarter turn apart and one twice as long straight up; flag 0x800 jitters the twelve by up to 0.2 each way; the
    /// burst comes after the delay and lives one life, its streaks' ends a quarter out at birth, in the colour SetColor gave
    /// (FUN_100dde25) fading to none.
    #[test]
    fn a_flare1_bursts_thirteen_streaks() {
        let mut f = Flare1 { flags: 0x101, duration: 5.0, material: 15, width: (0.1, 0.1), colour_a: [1.0, 1.0, 0.6, 0.3], colour_b: [0.0, 1.0, 0.6, 0.3], head: -0.1, tail: 0.6, life: 0.08, length: 0.75, delay: 0.02, bursts: 1 };
        let still = flare1_streaks(&f, &mut || 0.5);
        assert_eq!(still.len(), 13);
        assert_eq!(&still[..3], &[(0.375, 0.0, 0.628_318_55), (0.5625, 0.0, 0.942_477_9), (0.75, 0.0, 1.256_637_1)]);
        assert_eq!(still[3].1, std::f32::consts::FRAC_PI_2);
        assert_eq!(still[12], (1.5, 2.0 * std::f32::consts::PI, std::f32::consts::FRAC_PI_2));
        let other = flare1_streaks(&Flare1 { flags: 0x1000, ..f.clone() }, &mut || 0.5);
        assert_eq!((other[0], other[2]), ((0.5625, 0.0, 0.0), (0.75, 0.0, 1.335_177)));
        assert!((other[1].0 - 0.525).abs() < 1e-6 && other[1].2 == 0.314_159_27);
        // (jittered: the elevation drawn first, then the azimuth; the last streak is not)
        let mut draws = [0.0f32, 1.0].into_iter().cycle();
        let jittered = flare1_streaks(&Flare1 { flags: 0x900, ..f.clone() }, &mut || draws.next().unwrap());
        assert!((jittered[0].2 - (0.628_318_55 - 0.2)).abs() < 1e-6 && (jittered[0].1 - 0.2).abs() < 1e-6);
        assert_eq!(jittered[12], still[12]);
        // the burst: none before the delay, thirteen streaks of three sprites in its life, none after; the effect then ends
        assert!(flare1_particles(&f, [0.0; 3], 0.01, 1).is_empty());
        assert!((flare1_end(&f) - 0.1).abs() < 1e-6);
        assert!(flare1_particles(&f, [0.0; 3], 0.11, 1).is_empty());
        f.set_colour(0xfff0e0ff);
        assert_eq!(f.colour_a, [1.0, 240.0 / 255.0, 224.0 / 255.0, 1.0]);
        assert_eq!(f.colour_b, [0.0, 240.0 / 255.0, 224.0 / 255.0, 1.0]);
        let born = flare1_particles(&f, [0.0; 3], 0.02, 1);
        assert_eq!(born.len(), 39);
        assert_eq!(born[0].colour, [240.0 / 255.0, 224.0 / 255.0, 1.0, 1.0]);
        assert!((born[0].size - 0.075).abs() < 1e-6);
        // (the straight-up streak, flag 0x100: the first end 0.6 of 1.5 up, the second −0.1 of it, a quarter of each at birth)
        let up = &born[36..];
        assert!((up[0].position[2] - 1.5 * 0.6 * 0.25).abs() < 1e-5 && (up[2].position[2] + 1.5 * 0.1 * 0.25).abs() < 1e-5);
        // `MAO_GAME`: template 2000 is this kind, one burst of 0.08 s streaks 0.75 long after 0.02 s, jittered and swapped
        if let Some(game) = std::env::var_os("MAO_GAME") {
            let data = std::fs::read(std::path::Path::new(&game).join("Setupf").join("gfxtweak.bin")).unwrap();
            let gfx = mao_formats::gfx::Gfx::parse(&data).unwrap();
            let flash = gfx.get(2000).and_then(Flare1::read).expect("2000 is a kind-1006 flare");
            assert_eq!((flash.flags & 0x1900, flash.bursts, flash.life, flash.length, flash.delay, flash.material), (0x900, 1, 0.08, 0.75, 0.02, 15));
        }
        let late = flare1_particles(&f, [0.0; 3], 0.06, 1);
        assert!((late[0].colour[3] - 0.5).abs() < 1e-4 && (late[36].position[2] - 1.5 * 0.6 * (0.25 + 0.75 * 0.5)).abs() < 1e-4);
    }
}
