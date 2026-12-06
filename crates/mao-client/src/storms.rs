//! The client's own storms (the "Modern" storms setting, `Settings::modern_storms`): the weather's rain, snow, sand
//! storm, dust storm and fallouts made to look like real ones. Under the "Original" setting `precipitation.rs` draws
//! the original's lines and tints, and nothing here runs.
//!
//! The weather table is read as the original reads it (`precipitation.rs`, `environment.rs`): entry 0 the rain or snow
//! (by entry 8, the cold), entries 3 to 6 the four storms (the sand storm, the dark dust storm, the red and the green
//! fallout), entry 7 the wind. What is drawn for them is this client's own:
//!
//! - **Rain**: thousands of streaks in three layers round the eye (near, middle, far), each as long as a drop falls in a
//!   thirtieth of a second, slanted by the wind and its gusts, lit by the sky; tall curtains of rain drifting through
//!   the middle distance. On the world (`mao_render::Scene::storm`, `globals.wgsl`): the ground and what faces up wet,
//!   darker and glossy, puddles in the low places with rings spreading where the drops land and splashes near the eye;
//!   a grey haze in drifting curtains taking the distance; the sun's light mostly gone.
//! - **Blown dust** (the four storms): a haze in the dust's colour, thickest at the ground, billowing with the wind and
//!   swallowing the distance; sand streaming over the ground in snakes; the sun dimmed to a pale disc and its light
//!   tinted; near the eye grit racing along the wind and great soft billows of dust driven past; in the dust storm and
//!   the fallouts flakes of ash drifting down.
//! - **Snow**: flakes falling slowly and blown about, a white haze.
//! - **The sky** (the storm skies): a deck of cloud over the sky as the weather's clouds (entry 2) gather, and always
//!   under rain or snow: broken cloud at first, then a dark overcast, drifting with the wind aloft and changing shape as
//!   it goes; its undersides dark where it is thick, its thin edges lit by the sun, a lightning strike lighting it from
//!   inside, scud racing low under it in the rain; its shadows crossing the ground and the sun's light it takes
//!   (`globals.wgsl`'s storm skies). The original's own clouds (`fxs/clouds.rs`) are drawn as before, under it.
//!
//! Positions are the renderer's (world, Z up).

use mao_render::glam::Vec3;
use mao_render::{Shell, ShellVertex, Storm};

/// The sprite sheets this module makes (`streak_texture` and the others), loaded once by the caller.
pub const STREAK_SHEET: u16 = 0xb110;
pub const DUST_SHEET: u16 = 0xb111;
pub const FLAKE_SHEET: u16 = 0xb112;
pub const CURTAIN_SHEET: u16 = 0xb113;

/// The dust's colours by day, as shown, for the weather's entries 3 to 6: the original's storm colours
/// (`precipitation::STORMS`: orange, a dark brown-grey, a dark red, a green) as such dust looks when lit.
const DUST: [[f32; 3]; 4] = [[0.80, 0.60, 0.38], [0.47, 0.43, 0.39], [0.64, 0.38, 0.27], [0.52, 0.58, 0.34]];
/// The rain's haze and the snow's, by day, as shown.
const RAIN_HAZE: [f32; 3] = [0.60, 0.64, 0.70];
const SNOW_HAZE: [f32; 3] = [0.86, 0.88, 0.92];

/// The most drops of rain, by layer: the half sides of its box round the eye (across, across, up) and its drops.
const DROP_LAYERS: [([f32; 3], usize); 3] = [([6.0, 6.0, 5.0], 1400), ([16.0, 16.0, 10.0], 4200), ([36.0, 36.0, 18.0], 4400)];
/// The grit of a sand storm: its box (round the eye, low over the ground) and its most grains.
const GRIT_BOX: [f32; 3] = [14.0, 14.0, 3.0];
const GRIT: usize = 3200;
/// The flakes of snow or ash, by layer.
const FLAKE_LAYERS: [([f32; 3], usize); 2] = [([7.0, 7.0, 6.0], 1600), ([20.0, 20.0, 12.0], 2000)];
/// The billows of dust (or the rain's curtains) driven past: their box round the eye and how many.
const PUFF_BOX: [f32; 3] = [75.0, 75.0, 0.0];
const PUFFS: usize = 70;
/// How long a streak is: the way a drop or a grain goes in this much of a second (a camera's exposure).
const EXPOSURE: f32 = 1.0 / 30.0;
/// The cloud deck's base over the ground (metres): high in fair weather, low in a downpour, where the modern lightning's
/// bolts (`lightning::BOLT_RISE`, 260 over the ground) come out of it; and how many seconds it takes to follow the
/// ground's height round the eye (so it does not jump as the character climbs a slope).
const CLOUD_BASE: (f32, f32) = (900.0, 280.0);
const CLOUD_BASE_FOLLOW: f32 = 20.0;

/// The sRGB curve: a colour as shown to light.
pub(crate) fn light_of(c: [f32; 3]) -> [f32; 3] {
    c.map(|x| if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) })
}

pub(crate) fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// What the weather table makes of the storm: how hard it rains, how thick the dust is (snow counted as a white dust:
/// it hazes and blows as dust does), the haze's colour by day (as shown) and how much snow and ash fall.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weather {
    pub rain: f32,
    pub snow: f32,
    pub dust: f32,
    /// The ash of the dust storm and the fallouts (entries 4 to 6), 0 to 1.
    pub ash: f32,
    /// How much of the dust is sand (entry 3), 0 to 1: the grit near the eye.
    pub sand: f32,
    pub haze: [f32; 3],
    /// How much of the sky the cloud deck covers, 0 to 1: from the weather's clouds (entry 2), and never less than
    /// nearly all of it under rain or snow.
    pub clouds: f32,
}

impl Weather {
    /// The weather's entries read for the storm (`v` the table).
    pub fn of(v: &[f32; 14]) -> Weather {
        // (the share of the rain that is rain, not snow: as `precipitation::rain_look` blends them by entry 8)
        let share = if v[8] > 4.0 {
            1.0
        } else if v[8] <= -0.5 {
            0.0
        } else {
            (v[8] + 0.5) / 4.5
        };
        let fall = v[0].clamp(0.0, 1.0);
        let (rain, snow) = (fall * share, fall * (1.0 - share));
        let mut dust = 0.0f32;
        let mut colour = [0.0f32; 3];
        let mut weight = 0.0;
        for (k, c) in DUST.iter().enumerate() {
            let x = v[3 + k].clamp(0.0, 1.0);
            dust = dust.max(x);
            weight += x;
            for i in 0..3 {
                colour[i] += c[i] * x;
            }
        }
        let ash = v[4..7].iter().fold(0.0f32, |m, x| m.max(x.clamp(0.0, 1.0)));
        let sand = v[3].clamp(0.0, 1.0);
        // (the haze's colour: the dust's, the rain's and the snow's by their strengths)
        let mut haze = [0.0f32; 3];
        let total = weight + rain + snow;
        if total > 0.0 {
            for i in 0..3 {
                haze[i] = (colour[i] + RAIN_HAZE[i] * rain + SNOW_HAZE[i] * snow) / total;
            }
        }
        let clouds = smoothstep(0.2, 0.9, v[2]).max(smoothstep(0.0, 0.3, rain) * 0.95).max(smoothstep(0.0, 0.3, snow) * 0.85);
        Weather { rain, snow, dust: dust.max(snow * 0.55), ash, sand, haze, clouds }
    }

    pub fn clear(&self) -> bool {
        self.rain <= 0.001 && self.dust <= 0.001 && self.clouds <= 0.001
    }

    /// Whether nothing falls or blows round the eye (no rain, snow or dust: at most a cloud deck overhead).
    pub fn calm(&self) -> bool {
        self.rain <= 0.001 && self.dust <= 0.001
    }

    /// The wind aloft that carries the cloud deck (world x and y, metres a second): the storm's way, faster.
    pub fn wind_aloft(&self, wind: [f32; 2]) -> [f32; 2] {
        let w = self.wind(wind);
        let speed = (w[0] * w[0] + w[1] * w[1]).sqrt();
        let way = if speed > 0.01 { [w[0] / speed, w[1] / speed] } else { [0.94, 0.34] };
        let aloft = (speed * 1.5).max(6.0 + 10.0 * self.clouds);
        [way[0] * aloft, way[1] * aloft]
    }

    /// The haze's colour as light in the day's `light` (0 at night to 1 by day; a night keeps a little).
    pub fn haze_light(&self, light: f32) -> [f32; 3] {
        let lit = 0.1 + 0.9 * light.clamp(0.0, 1.0);
        light_of(self.haze).map(|c| c * lit)
    }

    /// The wind the storm is drawn with (world x and y, metres a second): the weather's own, but a storm is never
    /// still — a sand storm blows at 12 m/s at the least, rain at 2.
    pub fn wind(&self, wind: [f32; 2]) -> [f32; 2] {
        let speed = (wind[0] * wind[0] + wind[1] * wind[1]).sqrt();
        let least = 2.0 * self.rain + 12.0 * self.dust;
        let way = if speed > 0.01 { [wind[0] / speed, wind[1] / speed] } else { [0.94, 0.34] };
        let drawn = (speed * 2.0).max(least);
        [way[0] * drawn, way[1] * drawn]
    }

    /// The renderer's storm (`mao_render::Scene::storm`) for the day's `light`, the weather's wind and the ground's
    /// height round the eye; none in clear weather.
    pub fn storm(&self, light: f32, wind: [f32; 2], ground: f32) -> Option<Storm> {
        (!self.clear()).then(|| Storm { rain: self.rain, dust: self.dust, haze: self.haze_light(light), wind: self.wind(wind), ground, clouds: self.clouds, cloud_base: ground + self.cloud_base(), cloud_drift: [0.0; 2] })
    }

    /// The cloud deck's base over the ground (metres): lower the harder it rains or snows.
    pub fn cloud_base(&self) -> f32 {
        let low = smoothstep(0.0, 0.5, self.rain.max(self.snow));
        CLOUD_BASE.0 + (CLOUD_BASE.1 - CLOUD_BASE.0) * low
    }
}

/// A box of motes that hangs round the eye: each mote moved by its own velocity and put back in the box on the other
/// side when it leaves it, so the box seems endless.
#[derive(Clone, Debug, Default)]
pub(crate) struct Layer {
    pub(crate) half: Vec3,
    pub(crate) motes: Vec<Vec3>,
    pub(crate) seeds: Vec<f32>,
}

impl Layer {
    pub(crate) fn new(half: [f32; 3], count: usize, rand: &mut Rand) -> Layer {
        let half = Vec3::from(half);
        let motes = (0..count).map(|_| Vec3::new(rand.signed() * half.x, rand.signed() * half.y, rand.signed() * half.z)).collect();
        let seeds = (0..count).map(|_| rand.unit()).collect();
        Layer { half, motes, seeds }
    }

    /// The motes (offsets from the box's middle) moved by `velocity(seed)` for `dt` and kept in the box; the box's
    /// middle moved from `was` to `centre` (what the eye's own move carried out of it comes back in on the far side).
    pub(crate) fn step(&mut self, was: Vec3, centre: Vec3, dt: f32, velocity: impl Fn(f32, usize) -> Vec3) {
        let shift = centre - was;
        for (k, m) in self.motes.iter_mut().enumerate() {
            let mut p = *m + velocity(self.seeds[k], k) * dt - shift;
            for a in 0..3 {
                let h = self.half[a];
                if h > 0.0 {
                    p[a] = (p[a] + h).rem_euclid(2.0 * h) - h;
                }
            }
            *m = p;
        }
    }
}

/// A small generator of its own (xorshift), so the storms do not take numbers from the original's sequences.
#[derive(Clone, Debug)]
pub(crate) struct Rand(pub(crate) u32);

impl Rand {
    fn next(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    pub(crate) fn unit(&mut self) -> f32 {
        (self.next() >> 8) as f32 / 16_777_216.0
    }

    pub(crate) fn signed(&mut self) -> f32 {
        self.unit() * 2.0 - 1.0
    }
}

/// The storms round the eye: the rain's drops, the grit, the flakes and the billows, and where their boxes were.
pub struct Storms {
    drops: Vec<Layer>,
    grit: Layer,
    flakes: Vec<Layer>,
    puffs: Layer,
    /// Each box's middle the last frame (none before the first).
    centres: Option<[Vec3; 4]>,
    time: f32,
    last: Option<std::time::Instant>,
    /// How far the wind aloft has carried the cloud deck (world x and y, metres), and its base (world Z) following the
    /// ground slowly.
    cloud_drift: [f32; 2],
    cloud_base: Option<f32>,
}

impl Default for Storms {
    fn default() -> Storms {
        let mut rand = Rand(0x5f37_59df);
        let drops = DROP_LAYERS.iter().map(|&(half, n)| Layer::new(half, n, &mut rand)).collect();
        let grit = Layer::new(GRIT_BOX, GRIT, &mut rand);
        let flakes = FLAKE_LAYERS.iter().map(|&(half, n)| Layer::new(half, n, &mut rand)).collect();
        let puffs = Layer::new(PUFF_BOX, PUFFS, &mut rand);
        Storms { drops, grit, flakes, puffs, centres: None, time: 0.0, last: None, cloud_drift: [0.0; 2], cloud_base: None }
    }
}

/// One frame of the storms: the renderer's storm (none in clear weather) and the shells to draw round the eye.
pub struct Frame {
    pub storm: Option<Storm>,
    pub shells: Vec<Shell>,
}

/// The eye and its view, for the drawing.
pub(crate) struct View {
    pub(crate) eye: Vec3,
    pub(crate) forward: Vec3,
    pub(crate) right: Vec3,
    pub(crate) up: Vec3,
}

impl View {
    pub(crate) fn new(eye: Vec3, forward: Vec3) -> View {
        let forward = forward.normalize_or(Vec3::X);
        let right = forward.cross(Vec3::Z).normalize_or(Vec3::X);
        View { eye, forward, right, up: right.cross(forward) }
    }

    /// Whether a point is worth drawing: in front of the eye.
    pub(crate) fn ahead(&self, p: Vec3) -> bool {
        (p - self.eye).dot(self.forward) > 0.25
    }

    /// A streak from `tail` to `head`, `width` across, turned to the eye; the texture's u across it, v along it.
    fn streak(&self, head: Vec3, tail: Vec3, width: f32, colour: [f32; 4], out: &mut Vec<ShellVertex>) {
        let to = head - self.eye;
        let side = (head - tail).cross(to).normalize_or_zero();
        if side == Vec3::ZERO {
            return;
        }
        let s = side * (width * 0.5);
        let v = |p: Vec3, u: f32, w: f32| ShellVertex { position: p.to_array(), uv: [u, w], colour };
        let (t0, t1, h0, h1) = (v(tail - s, 0.0, 0.0), v(tail + s, 1.0, 0.0), v(head - s, 0.0, 1.0), v(head + s, 1.0, 1.0));
        out.extend([t0, t1, h1, t0, h1, h0]);
    }

    /// A square of `size` facing the eye, turned by `spin` in its plane, `tall` times as high as wide.
    pub(crate) fn billboard(&self, at: Vec3, size: f32, tall: f32, spin: f32, colour: [f32; 4], out: &mut Vec<ShellVertex>) {
        let (s, c) = spin.sin_cos();
        let r = (self.right * c + self.up * s) * (size * 0.5);
        let u = (self.up * c - self.right * s) * (size * 0.5 * tall);
        let v = |p: Vec3, a: f32, b: f32| ShellVertex { position: p.to_array(), uv: [a, b], colour };
        let (a, b, cc, d) = (v(at - r - u, 0.0, 1.0), v(at + r - u, 1.0, 1.0), v(at + r + u, 1.0, 0.0), v(at - r + u, 0.0, 0.0));
        out.extend([a, b, cc, a, cc, d]);
    }

    /// How wide to draw something `width` wide at `p` so it is never thinner than about a picture element, and how much
    /// fainter it is then (the same light spread wider).
    pub(crate) fn widened(&self, p: Vec3, width: f32) -> (f32, f32) {
        let pixel = p.distance(self.eye) * 0.0011;
        if pixel > width { (pixel, (width / pixel).sqrt()) } else { (width, 1.0) }
    }
}

impl Storms {
    /// One frame of the weather `v` seen from `eye` along `forward`, blown by `wind` (world x and y, metres a second)
    /// in the day's `light`, the ground round the eye at `ground` (world Z). `particles`: the original's
    /// `UseStormParticles` preference, which its storms' lines follow; here the grit, the ash and the billows follow it
    /// (the rain, the snow and the hazes do not, as the original's rain and tints do not).
    #[allow(clippy::too_many_arguments)]
    pub fn frame(&mut self, v: &[f32; 14], eye: Vec3, forward: Vec3, wind: [f32; 2], light: f32, ground: f32, particles: bool) -> Frame {
        let now = std::time::Instant::now();
        let dt = self.last.replace(now).map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32());
        self.advance(v, eye, forward, wind, light, ground, particles, dt)
    }

    /// [`Storms::frame`] for a frame that took `dt` seconds.
    #[allow(clippy::too_many_arguments)]
    pub fn advance(&mut self, v: &[f32; 14], eye: Vec3, forward: Vec3, wind: [f32; 2], light: f32, ground: f32, particles: bool, dt: f32) -> Frame {
        let dt = dt.clamp(0.0, 0.2);
        self.time += dt;
        let weather = Weather::of(v);
        let mut storm = weather.storm(light, wind, ground);
        // (the cloud deck: carried by the wind aloft, its base following the ground's height slowly)
        if let Some(s) = storm.as_mut() {
            let aloft = weather.wind_aloft(wind);
            self.cloud_drift = [self.cloud_drift[0] + aloft[0] * dt, self.cloud_drift[1] + aloft[1] * dt];
            let target = ground + weather.cloud_base();
            let base = self.cloud_base.map_or(target, |b| b + (target - b) * (dt / CLOUD_BASE_FOLLOW).min(1.0));
            self.cloud_base = Some(base);
            s.cloud_base = base;
            s.cloud_drift = self.cloud_drift;
        } else {
            self.cloud_base = None;
        }
        let Some(s) = storm.filter(|_| !weather.calm()) else {
            self.centres = None;
            return Frame { storm, shells: Vec::new() };
        };
        let view = View::new(eye, forward);
        let wind = Vec3::new(s.wind[0], s.wind[1], 0.0);
        let speed = wind.length();
        let along = if speed > 0.01 { wind / speed } else { Vec3::X };
        let haze = Vec3::from(s.haze);
        let t = self.time;
        // (the boxes' middles: the rain's and the flakes' on the eye, the grit's low over the ground, the billows' on
        // the ground)
        let low = (ground + 1.5).min(eye.z);
        let centres = [eye, Vec3::new(eye.x, eye.y, low + GRIT_BOX[2] - 1.5), eye, Vec3::new(eye.x, eye.y, ground)];
        let was = self.centres.unwrap_or(centres);
        self.centres = Some(centres);
        let mut shells = Vec::new();

        // the rain: streaks falling and slanting with the wind, lit by the sky; a drop's own speed 10 to 14 m/s
        if weather.rain > 0.001 {
            let mut out = Vec::new();
            let fall = |seed: f32| Vec3::new(0.0, 0.0, -(10.0 + 4.0 * seed));
            let blown = |seed: f32| wind * (0.55 + 0.25 * seed);
            let colour = (haze * 2.2 + Vec3::splat(0.04)).min(Vec3::ONE);
            for (n, layer) in self.drops.iter_mut().enumerate() {
                layer.step(was[0], centres[0], dt, |seed, _| fall(seed) + blown(seed));
                let shown = ((layer.motes.len() as f32) * weather.rain.powf(0.8)) as usize;
                for k in 0..shown {
                    let seed = layer.seeds[k];
                    let head = eye + layer.motes[k];
                    if !view.ahead(head) {
                        continue;
                    }
                    let velocity = fall(seed) + blown(seed);
                    let tail = head - velocity * EXPOSURE * (0.8 + 0.4 * seed);
                    let d = head.distance(eye);
                    // (faint where the box ends, so its edge does not show; the near drops brightest)
                    let edge = 1.0 - smoothstep(0.75, 1.0, (layer.motes[k] / layer.half).abs().max_element());
                    let (width, kept) = view.widened(head, 0.010 + 0.006 * seed);
                    // (a drop right at the eye is out of focus: faint)
                    let alpha = (0.42 - 0.08 * n as f32) * kept * edge * (1.0 - smoothstep(4.0, 40.0, d) * 0.5) * smoothstep(0.8, 3.5, d);
                    if alpha > 0.004 {
                        view.streak(head, tail, width, [colour.x, colour.y, colour.z, alpha.min(1.0)], &mut out);
                    }
                }
            }
            shells.push(Shell { sprite: STREAK_SHEET, additive: false, vertices: out });
        }

        // the sand storm's grit: grains racing along the wind low over the ground, tossed up and down
        if weather.sand > 0.001 && particles {
            let mut out = Vec::new();
            let velocity = |seed: f32, k: usize| along * speed * (0.8 + 0.6 * seed) + Vec3::new(0.0, 0.0, (t * (2.0 + 3.0 * seed) + k as f32).sin() * 0.8);
            self.grit.step(was[1], centres[1], dt, velocity);
            let colour = (haze * 1.5).min(Vec3::ONE);
            let shown = (GRIT as f32 * weather.sand) as usize;
            for k in 0..shown {
                let seed = self.grit.seeds[k];
                let head = centres[1] + self.grit.motes[k];
                if !view.ahead(head) || head.z < ground - 0.3 {
                    continue;
                }
                let tail = head - velocity(seed, k) * EXPOSURE * 0.45;
                let edge = 1.0 - smoothstep(0.7, 1.0, (self.grit.motes[k] / self.grit.half).abs().max_element());
                let (width, kept) = view.widened(head, 0.008 + 0.008 * seed);
                // (thickest at the ground, thinning upward; faint right at the eye)
                let low = 1.0 - smoothstep(0.0, 2.0 * GRIT_BOX[2], head.z - ground);
                let alpha = 0.4 * kept * edge * low * smoothstep(0.6, 2.5, head.distance(eye));
                if alpha > 0.004 {
                    view.streak(head, tail, width, [colour.x, colour.y, colour.z, alpha], &mut out);
                }
            }
            shells.push(Shell { sprite: STREAK_SHEET, additive: false, vertices: out });
        }

        // flakes: snow, and the ash of the dust storm and the fallouts, drifting down and blown about
        let flaking = weather.snow.max(if particles { weather.ash } else { 0.0 });
        if flaking > 0.001 {
            let mut out = Vec::new();
            let snowy = weather.snow / flaking.max(0.001);
            let fall = 0.7 + 0.6 * snowy;
            let velocity = |seed: f32, k: usize| wind * (0.6 + 0.4 * seed) + Vec3::new((t * 1.3 + k as f32).sin() * 0.5, (t * 1.1 + k as f32 * 0.7).cos() * 0.5, -(fall + 0.8 * seed));
            let snow_colour = Vec3::from(light_of([0.92, 0.93, 0.96])) * (0.15 + 0.85 * light);
            let ash_colour = haze * 0.75;
            let colour = ash_colour.lerp(snow_colour, snowy);
            for layer in self.flakes.iter_mut() {
                layer.step(was[2], centres[2], dt, velocity);
                let shown = (layer.motes.len() as f32 * flaking) as usize;
                for k in 0..shown {
                    let seed = layer.seeds[k];
                    let at = eye + layer.motes[k];
                    if !view.ahead(at) {
                        continue;
                    }
                    let edge = 1.0 - smoothstep(0.75, 1.0, (layer.motes[k] / layer.half).abs().max_element());
                    let (size, kept) = view.widened(at, 0.03 + 0.04 * seed + 0.03 * snowy);
                    let alpha = 0.85 * kept * edge;
                    if alpha > 0.004 {
                        view.billboard(at, size, 1.0, seed * 6.0, [colour.x, colour.y, colour.z, alpha], &mut out);
                    }
                }
            }
            shells.push(Shell { sprite: FLAKE_SHEET, additive: false, vertices: out });
        }

        // the billows of dust driven past (in rain, tall curtains of it drifting through the middle distance), the
        // farthest first; each one turning slowly and fading in and out as it goes
        let billows = if particles { weather.dust } else { 0.0 }.max(weather.rain * 0.8);
        if billows > 0.001 {
            let rainy = weather.rain / (weather.rain + weather.dust).max(0.001);
            self.puffs.step(was[3], centres[3], dt, |seed, _| wind * (0.55 + 0.45 * seed));
            let mut order: Vec<(f32, usize)> = (0..self.puffs.motes.len()).map(|k| (-(centres[3] + self.puffs.motes[k]).distance_squared(eye), k)).collect();
            order.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut dusty, mut curtains) = (Vec::new(), Vec::new());
            for (_, k) in order {
                let seed = self.puffs.seeds[k];
                let rain_one = seed < rainy;
                let size = if rain_one { 14.0 + 16.0 * seed } else { 9.0 + 20.0 * seed };
                let tall = if rain_one { 2.2 } else { 0.7 };
                let mut at = centres[3] + self.puffs.motes[k];
                at.z = ground + size * tall * 0.5 * if rain_one { 0.9 } else { 0.55 };
                let d = at.distance(eye);
                if !view.ahead(at + view.forward * size * 0.5) || d < 4.0 {
                    continue;
                }
                let breathe = 0.5 + 0.5 * (t * (0.15 + 0.2 * seed) + seed * 40.0).sin();
                let near = smoothstep(4.0, 14.0, d) * (1.0 - smoothstep(55.0, 75.0, d));
                let alpha = billows * near * (0.35 + 0.65 * breathe) * if rain_one { 0.16 } else { 0.45 };
                // (a billow lit on one side, shadowed on another: some lighter than the haze, some darker)
                let colour = if rain_one { haze * 1.1 } else { haze * (0.72 + 0.6 * ((seed * 7.3).fract())) };
                let spin = seed * 30.0 + t * (seed - 0.5) * 0.08;
                if rain_one {
                    view.billboard(at, size, tall, 0.0, [colour.x, colour.y, colour.z, alpha], &mut curtains);
                } else {
                    view.billboard(at, size, tall, spin, [colour.x, colour.y, colour.z, alpha], &mut dusty);
                }
            }
            shells.push(Shell { sprite: DUST_SHEET, additive: false, vertices: dusty });
            shells.push(Shell { sprite: CURTAIN_SHEET, additive: false, vertices: curtains });
        }
        shells.retain(|s| !s.vertices.is_empty());
        Frame { storm, shells }
    }
}

/// Tileable smooth noise 0..1 on a square of `period` cells, for the textures.
fn noise(x: f32, y: f32, period: u32, seed: u32) -> f32 {
    let hash = |i: i32, j: i32| {
        let (i, j) = (i.rem_euclid(period as i32) as u32, j.rem_euclid(period as i32) as u32);
        let mut h = i.wrapping_mul(0x8da6_b343) ^ j.wrapping_mul(0xd816_3841) ^ seed.wrapping_mul(0xcb1a_b31f);
        h ^= h >> 13;
        h = h.wrapping_mul(0x5bd1_e995);
        h ^= h >> 15;
        (h >> 8) as f32 / 16_777_216.0
    };
    let (i, j) = (x.floor() as i32, y.floor() as i32);
    let (fx, fy) = (x - x.floor(), y - y.floor());
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let a = hash(i, j) + (hash(i + 1, j) - hash(i, j)) * ux;
    let b = hash(i, j + 1) + (hash(i + 1, j + 1) - hash(i, j + 1)) * ux;
    a + (b - a) * uy
}

pub(crate) fn texture(width: u32, height: u32, alpha: impl Fn(f32, f32) -> f32) -> mao_formats::texture::Texture {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let u = (x as f32 + 0.5) / width as f32;
            let v = (y as f32 + 0.5) / height as f32;
            let a = alpha(u, v).clamp(0.0, 1.0);
            rgba.extend_from_slice(&[255, 255, 255, (a * 255.0).round() as u8]);
        }
    }
    mao_formats::texture::Texture { width, height, format: mao_formats::texture::Format::Png, rgba, mips: 1, packed: None }
}

/// A streak: soft across (u), fading in from its tail and out at its head (v).
pub fn streak_texture() -> mao_formats::texture::Texture {
    texture(16, 64, |u, v| {
        let across = (-((u - 0.5) / 0.22).powi(2)).exp();
        let along = smoothstep(0.0, 0.45, v) * (1.0 - smoothstep(0.85, 1.0, v));
        across * along
    })
}

/// A billow of dust: lumpy noise, thinning to nothing at its edge.
pub fn dust_texture() -> mao_formats::texture::Texture {
    texture(128, 128, |u, v| {
        let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let r = (x * x + y * y).sqrt();
        let n = noise(u * 4.0, v * 4.0, 4, 1) * 0.5 + noise(u * 8.0, v * 8.0, 8, 2) * 0.3 + noise(u * 16.0, v * 16.0, 16, 3) * 0.2;
        let body = 1.0 - smoothstep(0.25, 1.0, r + (n - 0.5) * 0.5);
        body * smoothstep(0.25, 0.75, n + body * 0.35)
    })
}

/// A curtain of rain: fine streaks down it, thinning at its edges.
pub fn curtain_texture() -> mao_formats::texture::Texture {
    texture(64, 128, |u, v| {
        let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let edge = (1.0 - smoothstep(0.3, 1.0, x.abs())) * (1.0 - smoothstep(0.4, 1.0, y.abs()));
        let streaks = noise(u * 24.0, v * 2.0, 24, 4) * 0.6 + noise(u * 48.0, v * 3.0, 48, 5) * 0.4;
        edge * (0.35 + 0.65 * smoothstep(0.3, 0.8, streaks)) * (0.6 + 0.4 * noise(u * 3.0, v * 3.0, 3, 6))
    })
}

/// A flake: a soft, round dot.
pub fn flake_texture() -> mao_formats::texture::Texture {
    texture(32, 32, |u, v| {
        let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        1.0 - smoothstep(0.2, 1.0, (x * x + y * y).sqrt())
    })
}

/// The sheets this module draws with, for the caller to load: (sprite number, texture).
pub fn sheets() -> [(u16, mao_formats::texture::Texture); 4] {
    [(STREAK_SHEET, streak_texture()), (DUST_SHEET, dust_texture()), (FLAKE_SHEET, flake_texture()), (CURTAIN_SHEET, curtain_texture())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn table(entries: &[(usize, f32)]) -> [f32; 14] {
        let mut v = [0.0; 14];
        for &(k, x) in entries {
            v[k] = x;
        }
        v
    }

    /// The storm skies: the weather's clouds gather a deck over the sky with nothing falling; rain or snow always brings
    /// one, low; clear weather none. The deck drifts with the wind aloft, and its base follows the ground slowly.
    #[test]
    fn clouds_gather_a_deck_that_drifts() {
        let clear = Weather::of(&table(&[(2, 0.1)]));
        assert!(clear.clouds == 0.0 && clear.clear());
        let grey = Weather::of(&table(&[(2, 0.95)]));
        assert!(grey.clouds > 0.95 && !grey.clear() && grey.calm(), "{grey:?}");
        let broken = Weather::of(&table(&[(2, 0.55)]));
        assert!(broken.clouds > 0.3 && broken.clouds < 0.7, "{}", broken.clouds);
        let rain = Weather::of(&table(&[(0, 0.6), (8, 6.0)]));
        assert!(rain.clouds >= 0.9 && !rain.calm());
        assert!(rain.cloud_base() < grey.cloud_base() && (rain.cloud_base() - CLOUD_BASE.1).abs() < 1.0);
        let aloft = grey.wind_aloft([0.0, 3.0]);
        assert!(aloft[0].abs() < 1e-4 && aloft[1] > 10.0, "{aloft:?}");

        // (a deck alone: the renderer's storm with no rain or dust and no shells round the eye)
        let mut storms = Storms::default();
        let v = table(&[(2, 0.95)]);
        let first = storms.advance(&v, Vec3::new(0.0, 0.0, 10.0), Vec3::X, [0.0, 3.0], 1.0, 0.0, true, 0.1);
        let s = first.storm.expect("a deck");
        assert!(first.shells.is_empty() && s.rain == 0.0 && s.dust == 0.0 && s.clouds > 0.95);
        assert!((s.cloud_base - CLOUD_BASE.0).abs() < 1e-3, "{}", s.cloud_base);
        let later = storms.advance(&v, Vec3::new(0.0, 0.0, 110.0), Vec3::X, [0.0, 3.0], 1.0, 100.0, true, 0.2).storm.unwrap();
        assert!(later.cloud_drift[1] > s.cloud_drift[1] + 2.0, "{:?} {:?}", s.cloud_drift, later.cloud_drift);
        // (the ground rose by 100: the base follows it, a little a frame)
        assert!(later.cloud_base > s.cloud_base && later.cloud_base < s.cloud_base + 5.0, "{}", later.cloud_base);
        assert!(storms.advance(&[0.0; 14], Vec3::ZERO, Vec3::X, [0.0; 2], 1.0, 0.0, true, 0.1).storm.is_none());
    }

    /// The weather read as the original reads it: entry 0 rain above 4 on entry 8, snow at −0.5 and below; entries 3
    /// to 6 dust, the sand storm with its grit, the others with ash; clear weather is no storm.
    #[test]
    fn the_weather_is_read_as_the_original_reads_it() {
        assert!(Weather::of(&[0.0; 14]).clear());
        assert_eq!(Weather::of(&[0.0; 14]).storm(1.0, [0.0; 2], 0.0), None);
        let rain = Weather::of(&table(&[(0, 0.8), (8, 6.0)]));
        assert_eq!((rain.rain, rain.snow, rain.dust), (0.8, 0.0, 0.0));
        assert!(rain.haze.iter().zip(RAIN_HAZE).all(|(a, b)| (a - b).abs() < 1e-5), "{:?}", rain.haze);
        let snow = Weather::of(&table(&[(0, 1.0), (8, -2.0)]));
        assert_eq!((snow.rain, snow.snow), (0.0, 1.0));
        assert!(snow.dust > 0.5 && !snow.clear());
        let sand = Weather::of(&table(&[(3, 1.0)]));
        assert_eq!((sand.dust, sand.sand, sand.ash, sand.haze), (1.0, 1.0, 0.0, DUST[0]));
        let fallout = Weather::of(&table(&[(6, 0.5)]));
        assert_eq!((fallout.dust, fallout.sand, fallout.ash, fallout.haze), (0.5, 0.0, 0.5, DUST[3]));
        // (a storm is never still: a sand storm blows at 12 m/s at the least, the weather's own way)
        let w = sand.wind([0.0, 1.0]);
        assert!(w[0].abs() < 1e-6 && (w[1] - 12.0).abs() < 1e-4, "{w:?}");
        // (the haze dims at night, keeping a tenth)
        let day = sand.haze_light(1.0);
        let night = sand.haze_light(0.0);
        assert!((night[0] - day[0] * 0.1).abs() < 1e-5);
    }

    /// Rain draws its streaks, a sand storm its grit and billows, fallout its ash; all in front of the eye, and clear
    /// weather draws nothing.
    #[test]
    fn each_storm_draws_its_own() {
        let (eye, forward) = (Vec3::new(100.0, 200.0, 20.0), Vec3::Y);
        let mut s = Storms::default();
        let none = s.advance(&[0.0; 14], eye, forward, [1.0, 0.0], 1.0, 18.0, true, 0.016);
        assert!(none.storm.is_none() && none.shells.is_empty());
        let mut frame = None;
        for _ in 0..30 {
            frame = Some(s.advance(&table(&[(0, 1.0), (8, 6.0)]), eye, forward, [1.0, 0.0], 1.0, 18.0, true, 0.016));
        }
        let rain = frame.unwrap();
        // (the rain does not follow the storm particles' preference)
        assert!(s.advance(&table(&[(0, 1.0), (8, 6.0)]), eye, forward, [1.0, 0.0], 1.0, 18.0, false, 0.016).shells.iter().any(|s| s.sprite == STREAK_SHEET));
        let storm = rain.storm.unwrap();
        assert_eq!((storm.rain, storm.dust, storm.ground), (1.0, 0.0, 18.0));
        let streaks = rain.shells.iter().find(|s| s.sprite == STREAK_SHEET).unwrap();
        assert!(streaks.vertices.len() > 6 * 1000 && streaks.vertices.len() % 6 == 0, "{}", streaks.vertices.len());
        assert!(streaks.vertices.iter().all(|v| (Vec3::from(v.position) - eye).dot(forward) > 0.0));
        let sand = s.advance(&table(&[(3, 1.0)]), eye, forward, [1.0, 0.0], 1.0, 18.0, true, 0.016);
        assert_eq!(sand.storm.unwrap().dust, 1.0);
        assert!(sand.shells.iter().any(|s| s.sprite == STREAK_SHEET) && sand.shells.iter().any(|s| s.sprite == DUST_SHEET));
        assert!(!sand.shells.iter().any(|s| s.sprite == FLAKE_SHEET));
        let ash = s.advance(&table(&[(5, 1.0)]), eye, forward, [1.0, 0.0], 1.0, 18.0, true, 0.016);
        assert!(ash.shells.iter().any(|s| s.sprite == FLAKE_SHEET) && !ash.shells.iter().any(|s| s.sprite == STREAK_SHEET));
        // (without the storm particles: the haze alone)
        let bare = s.advance(&table(&[(3, 1.0), (5, 1.0)]), eye, forward, [1.0, 0.0], 1.0, 18.0, false, 0.016);
        assert!(bare.storm.is_some() && bare.shells.is_empty());
    }

    /// The motes stay in their box round the eye however far they or the eye move.
    #[test]
    fn the_motes_stay_round_the_eye() {
        let mut rand = Rand(7);
        let mut layer = Layer::new([5.0, 5.0, 3.0], 200, &mut rand);
        let mut centre = Vec3::ZERO;
        for k in 0..500 {
            let next = Vec3::new(k as f32 * 0.7, 0.0, 0.0);
            layer.step(centre, next, 0.05, |seed, _| Vec3::new(3.0, -1.0, -12.0 * seed));
            centre = next;
        }
        assert!(layer.motes.iter().all(|m| m.x.abs() <= 5.0 && m.y.abs() <= 5.0 && m.z.abs() <= 3.0));
    }
}
