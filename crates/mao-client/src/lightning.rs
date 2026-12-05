//! The lightning's light: what a strike of the rain's lightning (`ambience::Lightning`) shows, as DisplaySystem's environment
//! effects draw it (ported in `AnarchyReimagined`'s `dropin/displaysystem`: `fxcloud.rs`, `fxlightning.rs`, `envfx.rs`).
//!
//! Gamecode's FUN_100afc4c starts the strike's effect 8, `VisualCloudlight_t`, at it (the place 0.2 lower, kept above the
//! ground; its ground place 70 below, put on the ground), seeded with the strike's word. The cloud light lays ten square flashes
//! across the sky there ([`Cloud`]: the first 55 either way, the others scattered by its R250 generator) and starts effect 9,
//! `VisualLightning_t`, a bolt ([`Bolt`]) from its place to the ground, and another at each scattered flash four times in
//! ten. FUN_100afc4c runs the started effects in turn, each put on the ground again. Both are drawn added to the scene
//! (blended, `D3DBLEND_ONE`, no z writes), the cloud light with `dustcloud.png` (the environment's texture 7) and the bolt with
//! `newsun_frame01.png` (texture 0).
//!
//! Each frame a bolt lives it starts effects 0x2d and 0x2c at its tip (force 100), which the environment's frame runs straight
//! after (FUN_100b05b4: `ReadyNextFX` → FUN_100afc4c). 0x2d, out of the water and over force 80, throws a rock ([`Rock`]):
//! effect 0xb to 0x11 at random (`rand() % 7`, `rock01` to `rock07.abiff`, `VisualTinyRock_t`) at force 5, flown by Gamecode's
//! `EnvFXGravityObject_t` (FUN_100b103b made, FUN_100b0d0f each frame). 0x2c is gfx effect 0x859b, a `_GfxControlSplash_t`,
//! which only makes its cones over a liquid (FUN_100f5a77: `GetLiquidSurfaceHeight`).
//!
//! Over a liquid (`liquid.rs`) the ground places are its surface (FUN_100ad8f8 keeps the higher), a tip under it throws no rock
//! (FUN_100ad98f's depth), and 0x2c makes its splash ([`Splash`]): a ring of cones (`GfxVisualCone`) on the surface rising and
//! fading (FUN_100f5a77 makes them, FUN_100f5783 runs them). A rock that falls into a liquid (not of type 2) splashes twice
//! (gfx 0x859b at it, and 0x2c), and in it the frame's velocity and spin are halved.
//!
//! The environment's effects come from pools made once per kind (DisplaySystem `VisualEnvFX_t::ActivateFX`, its counts set by
//! FUN_1006228f): two cloud lights (kind 8), ten bolts (kind 9) and twenty rocks of each of the seven kinds (0xb to 0x11). An
//! effect is taken from its pool as it starts and given back when it is done (`FrameProcess`); with its pool empty
//! `ActivateFX` refuses it ([`CLOUD_POOL`], [`BOLT_POOL`], [`ROCK_POOL`]). A refused cloud light starts no bolts; a refused
//! rock's `EnvFXGravityObject_t` is still made (FUN_100afc4c hands FUN_100b103b the null effect) and flies, drawing its
//! random numbers and splashing, unseen.
//!
//! Not here: FUN_100b8b35's note of the bolt's ground place (radius 50) and the splash's sound (FUN_100f5573 asks
//! `GetSoundID` for no name).
//!
//! The client's own, not the original's: each strike lit also lights the world round it for a moment ([`Sky::flash`],
//! drawn by `mao_render::Scene::flash`): a few quick strokes and a short afterglow ([`flash_level`]), or one soft rise and
//! fall with soft flashes on; and the flashes' strength can be turned down ([`Sky::dim`], the cloud lights' too).
//!
//! With [`Sky::modern`], also the client's own, the bolts are drawn as real lightning looks ([`Channel`]): one channel from
//! the cloud base ([`BOLT_RISE`] over the ground, the cloud light up there with it) to the ground, crooked at every scale,
//! with branches that fork off it and fade before they reach the ground; a white core in a blue glow, a few pixels wide
//! however far it is, flickering with the strike's strokes ([`flash_level`]), its branches lit by the first. One past the
//! view distance is drawn in toward the eye to within it, the same on the screen. The original's bolts are still made, from
//! the same random numbers, and still throw their rocks, but are not drawn: the original's, a metre wide and 70 long from
//! 30 over the eye, are lost a few hundred metres off and cut away past the back plane, where most strikes fall.

use crate::ambience::R250;
use crate::audio::Rand;
use mao_render::{Shell, ShellVertex};

/// A cloud light (`VisualCloudlight_t`): its place (Y up), ten flashes of five vertices (four corners round a centre, local),
/// the centres' colours, its age (from 1, lit while above 0.01).
#[derive(Clone, Debug)]
pub struct Cloud {
    at: [f32; 3],
    flashes: [[[f32; 3]; 5]; 10],
    colours: [[u8; 3]; 10],
    age: f32,
    lit: bool,
}

/// A bolt (`VisualLightning_t`): its place (Y up), its segments' crosses (four vertices each, local), its age (`rand() % 500
/// / 1000`) and whether it has been lit.
#[derive(Clone, Debug)]
pub struct Bolt {
    at: [f32; 3],
    crosses: Vec<[[f32; 3]; 4]>,
    age: f32,
    lit: bool,
}

/// A thrown rock (`EnvFXGravityObject_t`, 0x50 bytes, over a `VisualTinyRock_t`): its mesh, place and velocity (Y up), the
/// axis it turns about, its spin and angle, the bounces left (7) and whether it is done.
#[derive(Clone, Debug)]
pub struct Rock {
    mesh: &'static str,
    at: [f32; 3],
    velocity: [f32; 3],
    axis: [f32; 3],
    spin: f32,
    angle: f32,
    bounces: i32,
    done: bool,
    /// In a liquid (+0x40).
    wet: bool,
    /// Whether its pool gave it a visual (`ActivateFX`); one without flies unseen.
    shown: bool,
}

/// The pools' sizes (`VisualEnvFX_t`'s per-kind counts, FUN_1006228f: +0x3a0, +0x3a4 and +0x3ac to +0x3c4).
pub const CLOUD_POOL: usize = 2;
pub const BOLT_POOL: usize = 10;
pub const ROCK_POOL: usize = 20;

/// `EnvFXGravityObject_t`'s constants: the throw's force (+0x1a0 set to 5, DAT_101584fc), the bounce's divisor and the drag
/// in water (+0x44 and +0x4c, 4), the fall (+0x48, 9.8 a second a second).
const ROCK_FORCE: f32 = 5.0;
const ROCK_BOUNCE: f32 = 4.0;
const ROCK_FALL: f32 = 9.8;

/// A splash under way (`_GfxControlSplash_t`): where (Y up, on the liquid), how long it has run, its cones' ends.
#[derive(Clone, Debug)]
pub struct Splash {
    at: [f32; 3],
    t: f32,
    gone: Vec<bool>,
}

/// The splash's template (gfx 0x859b), set once by the game connection.
static SPLASH: std::sync::OnceLock<Option<mao_formats::gfx::Splash>> = std::sync::OnceLock::new();

pub fn set_splash(t: Option<mao_formats::gfx::Splash>) {
    let _ = SPLASH.set(t);
}

/// The strikes' effects under way, and the CRT's `rand` they draw from.
#[derive(Default)]
pub struct Sky {
    rand: Rand,
    clouds: Vec<Cloud>,
    bolts: Vec<Bolt>,
    rocks: Vec<Rock>,
    splashes: Vec<Splash>,
    /// The strikes' light on the world, the client's own: where each struck (Y up), its seed and how long ago (seconds).
    flashes: Vec<([f32; 3], u32, f32)>,
    /// How much the flashes are turned down (0: as they are, 1: none), the world's light and the cloud lights' alike.
    pub dim: f32,
    /// The flashes rise and fall once, softly ([`flash_level`]), and the cloud lights do not flicker.
    pub steady: bool,
    /// The client's own bolts ([`Channel`]) in place of the original's.
    pub modern: bool,
    channels: Vec<Channel>,
}

/// The client's own bolt ([`Sky::modern`]): its segments (Y up), each with its width and brightness (shares of the main
/// channel's) and whether it is of a branch; its seed (the strike's, so its strokes are the world flash's) and its age.
#[derive(Clone, Debug)]
pub struct Channel {
    segments: Vec<([f32; 3], [f32; 3], f32, f32, bool)>,
    seed: u32,
    age: f32,
}

/// How far over the ground the client's own bolts start (metres): the cloud base.
pub const BOLT_RISE: f32 = 260.0;
/// The client's own bolts' sheet: a soft line, bright down its middle ([`line_texture`]).
pub const LINE_SHEET: u16 = 0xb103;
/// The core's width for its distance from the eye (a share of it: five pixels or so across a 1080-line view) and at least.
const CORE_SPREAD: f32 = 0.005;
const CORE_LEAST: f32 = 0.6;
/// The layers drawn, widest first: width (times the core's), colour, strength, and whether the branches have it too (the
/// glare round the channel is the main channel's only).
const LAYERS: [(f32, [f32; 3], f32, bool); 4] = [
    (26.0, [0.42, 0.48, 1.0], 0.06, false),
    (8.0, [0.55, 0.62, 1.0], 0.2, true),
    (2.6, [0.82, 0.86, 1.0], 0.55, true),
    (1.0, [1.0, 1.0, 1.0], 1.0, true),
];
/// The leader: how long it takes to come down from the cloud to the ground (seconds), how bright it is meanwhile; then the
/// strokes, each this long to fade (seconds), and the channel's glow between and after them.
pub const LEADER: f32 = 0.11;
const LEADER_LIGHT: f32 = 0.3;
const STROKE_FADE: f32 = 0.08;
const AFTERGLOW: (f32, f32) = (0.3, 0.45);
/// The cloud lights' flashes drawn this much wider, the cloud base lit round the strike.
const CLOUD_SPREAD: f32 = 4.0;

/// The soft line the client's own bolts are drawn with, 64 across and 4 along: white, its alpha a sharp middle in a soft
/// fall-off.
pub fn line_texture() -> mao_formats::texture::Texture {
    const W: u32 = 64;
    const H: u32 = 4;
    let mut rgba = Vec::with_capacity((W * H * 4) as usize);
    for _ in 0..H {
        for x in 0..W {
            let u = (x as f32 + 0.5) / W as f32 * 2.0 - 1.0;
            let a = 0.55 * (-(u * 3.0).powi(2)).exp() + 0.45 * (-(u * 9.0).powi(2)).exp();
            rgba.extend_from_slice(&[255, 255, 255, (a.clamp(0.0, 1.0) * 255.0).round() as u8]);
        }
    }
    mao_formats::texture::Texture { width: W, height: H, format: mao_formats::texture::Format::Png, rgba, mips: 1, packed: None }
}

/// A bolt's own numbers (its seed hashed with a count; no random number of the original's drawn).
struct Draw {
    seed: u32,
    n: u32,
}

impl Draw {
    fn next(&mut self) -> f32 {
        self.n += 1;
        unit(self.seed, self.n)
    }

    fn signed(&mut self) -> f32 {
        self.next() * 2.0 - 1.0
    }
}

/// A crooked line from `a` to `b`: halved `levels` times, each middle pushed aside by up to `rough` of its piece's length
/// (less up and down), so it is as crooked close up as from afar.
fn zigzag(a: [f32; 3], b: [f32; 3], levels: u32, rough: f32, d: &mut Draw) -> Vec<[f32; 3]> {
    let mut points = vec![a, b];
    for _ in 0..levels {
        let mut next = Vec::with_capacity(points.len() * 2);
        for w in points.windows(2) {
            let (p, q) = (w[0], w[1]);
            let length = ((q[0] - p[0]).powi(2) + (q[1] - p[1]).powi(2) + (q[2] - p[2]).powi(2)).sqrt();
            next.push(p);
            let push = [d.signed(), d.signed() * 0.35, d.signed()].map(|c| c * length * rough);
            next.push([0, 1, 2].map(|i| (p[i] + q[i]) * 0.5 + push[i]));
        }
        next.push(*points.last().unwrap());
        points = next;
    }
    points
}

impl Channel {
    /// A bolt from `top` to `ground` (Y up) by `seed`: the main channel, four to nine branches from its upper three
    /// quarters, down and out a fifth to a half of the way left, narrowing and fading to their tips, and a fork or two off
    /// some of them.
    pub fn new(top: [f32; 3], ground: [f32; 3], seed: u32) -> Channel {
        let mut d = Draw { seed, n: 0 };
        let main = zigzag(top, ground, 7, 0.2, &mut d);
        let mut segments: Vec<([f32; 3], [f32; 3], f32, f32, bool)> = main.windows(2).map(|w| (w[0], w[1], 1.0, 1.0, false)).collect();
        let branch = |segments: &mut Vec<_>, d: &mut Draw, start: [f32; 3], length: f32, turn: f32, width: f32, light: f32, levels: u32| -> Vec<[f32; 3]> {
            let out = 0.35 + 0.5 * d.next();
            let end = [start[0] + turn.cos() * length * out, start[1] - length, start[2] + turn.sin() * length * out];
            let points = zigzag(start, end, levels, 0.22, d);
            let n = (points.len() - 1) as f32;
            for (k, w) in points.windows(2).enumerate() {
                let f = k as f32 / n;
                segments.push((w[0], w[1], width * (1.0 - 0.75 * f), light * (1.0 - 0.9 * f), true));
            }
            points
        };
        let count = 4 + (d.next() * 6.0) as usize;
        for _ in 0..count {
            let i = 2 + (d.next() * (main.len() as f32 * 0.75)) as usize;
            let start = main[i.min(main.len() - 2)];
            let left = (start[1] - ground[1]).max(1.0);
            let length = left * (0.2 + 0.3 * d.next());
            let turn = d.next() * std::f32::consts::TAU;
            let points = branch(&mut segments, &mut d, start, length, turn, 0.55, 0.75, 5);
            for _ in 0..(d.next() * 2.5) as usize {
                let j = (d.next() * (points.len() as f32 * 0.7)) as usize;
                let sub = length * (0.25 + 0.3 * d.next());
                let turn = turn + d.signed() * 1.2;
                branch(&mut segments, &mut d, points[j], sub, turn, 0.3, 0.45, 4);
            }
        }
        Channel { segments, seed, age: 0.0 }
    }

    /// How bright it is now, and how far down it has come (1: to the ground): first the leader, dim, forking down from the
    /// cloud over [`LEADER`]; then the strikes' strokes down the channel (when the world flashes, [`flash_level`]), each
    /// fading over [`STROKE_FADE`], with its glow between and after them; its branches lit by the leader and the first
    /// stroke only. `soft`: one smooth rise and fall, no flicker.
    fn levels(&self, soft: bool) -> (f32, f32, f32) {
        if self.age < LEADER {
            let light = LEADER_LIGHT * (self.age / 0.02).min(1.0);
            return (light, light, self.age / LEADER);
        }
        let t = self.age - LEADER;
        let main = if soft {
            flash_level(t, self.seed, true) / 0.6
        } else {
            let strokes: f32 = strokes(self.seed).iter().filter(|s| t >= s.0).map(|&(at, peak)| peak * (-(t - at) / STROKE_FADE).exp()).sum();
            strokes + AFTERGLOW.0 * (-t / AFTERGLOW.1).exp()
        };
        let main = main.min(1.0);
        (main, main * (-t / if soft { 0.4 } else { 0.18 }).exp(), 1.0)
    }
}

/// How long a strike's light on the world lasts at most (seconds).
const FLASH_LIFE: f32 = 1.8;

/// A small hash of a number and a channel to 0..1, for a flash's strokes.
pub(crate) fn unit(n: u32, k: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b1) ^ k.wrapping_mul(0x85eb_ca77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// How bright a strike's light on the world is `t` seconds after it struck, about 1 at its brightest (the client's
/// own). A strike is two to four strokes down the same channel, each a flash that fades within a tenth of a second, the
/// first the brightest, with a dim afterglow under them; `soft`: one smooth rise and fall instead, no flicker.
pub fn flash_level(t: f32, seed: u32, soft: bool) -> f32 {
    if !(0.0..FLASH_LIFE).contains(&t) {
        return 0.0;
    }
    if soft {
        let x = (t / 0.15).min(1.0);
        return 0.6 * x * x * (3.0 - 2.0 * x) * (-(t - 0.15).max(0.0) / 0.4).exp();
    }
    let mut level = 0.12 * (t / 0.03).min(1.0) * (-t / 0.4).exp();
    for (at, peak) in strokes(seed) {
        let since = t - at;
        if since >= 0.0 {
            level += peak * (since / 0.012).min(1.0) * (-since / 0.045).exp();
        }
    }
    level
}

/// A strike's strokes down its channel: when each comes (seconds after the first) and how bright, the first the brightest.
fn strokes(seed: u32) -> Vec<(f32, f32)> {
    let count = 2 + (unit(seed, 0) * 3.0) as u32;
    let mut at = 0.0;
    (0..count)
        .map(|k| {
            let stroke = (at, if k == 0 { 1.0 } else { 0.4 + 0.5 * unit(seed, 2 * k + 1) });
            at += 0.06 + 0.12 * unit(seed, 2 * k + 2);
            stroke
        })
        .collect()
}

fn normalized(v: [f32; 3]) -> [f32; 3] {
    let l = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if l > 0.0 { v.map(|c| c / l) } else { v }
}

/// The ground's normal under (x, z) (Y up), from its heights either side: what the ground probe (FUN_100ada15) gives back.
fn ground_normal(ground: &dyn Fn(f32, f32) -> Option<f32>, x: f32, z: f32) -> [f32; 3] {
    let e = 0.5;
    match (ground(x - e, z), ground(x + e, z), ground(x, z - e), ground(x, z + e)) {
        (Some(a), Some(b), Some(c), Some(d)) => normalized([a - b, 2.0 * e, c - d]),
        _ => [0.0, 1.0, 0.0],
    }
}

/// A flash's corners round (`x`, `z`), half-side `s`, and its centre.
fn flash(x: i32, z: i32, s: i32) -> [[f32; 3]; 5] {
    let f = |a: i32| a as f32;
    [[f(x - s), 0.0, f(z - s)], [f(x + s), 0.0, f(z - s)], [f(x - s), 0.0, f(z + s)], [f(x + s), 0.0, f(z + s)], [f(x), 0.0, f(z)]]
}

impl Sky {
    /// A strike lit at `at` (Y up) with the strike's `seed`; `ground` the ground's height under a point (x, z), if any.
    pub fn strike(&mut self, at: [f32; 3], seed: u32, ground: &dyn Fn(f32, f32) -> Option<f32>) {
        let liquid = crate::liquid::current();
        // (FUN_100afc4c for each effect: the place 0.2 lower and kept above the ground, FUN_100ad98f; the ground place on the
        // ground, or the liquid over it, FUN_100ad8f8)
        let settle = |mut at: [f32; 3], mut low: [f32; 3]| {
            at[1] -= 0.2;
            if let Some(h) = ground(at[0], at[2]) {
                at[1] = at[1].max(h);
            }
            if let Some(h) = ground(low[0], low[2]) {
                low[1] = h;
            }
            if let Some(s) = liquid.as_ref().and_then(|l| l.at(low)) {
                low[1] = low[1].max(s.height);
            }
            (at, low)
        };
        let (place, low) = settle(at, [at[0], at[1] - 70.0, at[2]]);
        // (the client's own: the cloud light and its light on the world up at the cloud base)
        let place = if self.modern { [place[0], place[1].max(low[1] + BOLT_RISE), place[2]] } else { place };
        // (both cloud lights still lit: `ActivateFX` refuses the strike, and nothing of it is made)
        if self.clouds.len() >= CLOUD_POOL {
            return;
        }
        let cloud = self.cloud(place);
        let mut bolts = vec![(place, low)];
        // (FUN_100508bd's activation: the scattered flashes, each four times in ten a bolt of its own)
        let mut r = R250::new(seed);
        let mut draw = || r.next() as i32;
        let mut flashes = cloud.flashes;
        for f in flashes.iter_mut().skip(1) {
            let x = draw() % 0x46 - 0x23;
            let z = draw() % 0x46 - 0x23;
            let s = draw() % 0x14 + 0x19;
            *f = flash(x, z, s);
            if draw() % 100 < 0x28 {
                let off = [x as f32, 0.0, z as f32];
                bolts.push(([place[0] + off[0], place[1], place[2] + off[2]], [low[0] + off[0], low[1], low[2] + off[2]]));
            }
        }
        self.clouds.push(Cloud { flashes, ..cloud });
        self.flashes.push((place, seed, if self.modern { -LEADER } else { 0.0 }));
        if self.modern {
            self.channels.push(Channel::new(place, low, seed));
        }
        for (from, to) in bolts {
            // (the bolts' pool empty: this one is refused)
            if self.bolts.len() >= BOLT_POOL {
                continue;
            }
            let (from, to) = settle(from, to);
            let bolt = self.bolt(from, to);
            self.bolts.push(bolt);
        }
    }

    /// FUN_100516ce (setup) and the activation's first flash: the shapes from `rand` (all but the first replaced on
    /// activation), the centres' colours, `(B, G, R)` = `(0, 255 − r, 255)` a third of the time, else `(255, 255 − r, 200 −
    /// r)`, `r` a `rand() & 0x7f`.
    fn cloud(&mut self, at: [f32; 3]) -> Cloud {
        let mut flashes = [[[0.0; 3]; 5]; 10];
        flashes[0] = flash(0, 0, 55);
        for f in flashes.iter_mut().skip(1) {
            let x = self.rand.next() % 0x46 - 0x23;
            let z = self.rand.next() % 0x46 - 0x23;
            let s = self.rand.next() % 0x14 + 0x19;
            *f = flash(x, z, s);
        }
        let mut colours = [[0u8; 3]; 10];
        for c in colours.iter_mut() {
            *c = if self.rand.next() % 3 == 0 {
                [0, 0xff - (self.rand.next() as u8 & 0x7f), 0xff]
            } else {
                let g = 0xff - (self.rand.next() as u8 & 0x7f);
                [0xff, g, 0xc8u8.wrapping_sub(self.rand.next() as u8 & 0x7f)]
            };
        }
        Cloud { at, flashes, colours, age: 1.0, lit: false }
    }

    /// FUN_10052182 (setup: `rand() % 10 + 5` segments) and FUN_10051bca (activation): the life, then each segment's cross
    /// along the way, jittered by `rand` times its share of the way and its width (2, narrowing by `2 / n`).
    fn bolt(&mut self, at: [f32; 3], ground: [f32; 3]) -> Bolt {
        let n = self.rand.next() % 10 + 5;
        let age = ((self.rand.next() % 500) as f64 / 1000.0) as f32;
        let way = [ground[0] - at[0], ground[1] - at[1], ground[2] - at[2]];
        let d = way.map(|c| c / (n - 1) as f32);
        let inc = 2.0 / n as f32;
        let (mut p, mut t, mut width) = ([0.0f32; 3], 0.0f32, 2.0f32);
        let mut crosses = Vec::with_capacity(n as usize);
        for _ in 0..n {
            let o = self.offset(4000, 2.0);
            let q = o.map(|c| c * t * width);
            crosses.push([[-0.5, 0.0, 0.0], [0.5, 0.0, 0.0], [0.0, 0.0, -0.5], [0.0, 0.0, 0.5]].map(|c: [f32; 3]| [p[0] + q[0] + c[0], p[1] + q[1] + c[1], p[2] + q[2] + c[2]]));
            for c in 0..3 {
                p[c] += d[c];
            }
            t += inc;
            width -= inc;
        }
        Bolt { at, crosses, age, lit: false }
    }

    /// A random offset across the ground: `rand() % range / 1000 − half` across, then along.
    fn offset(&mut self, range: i32, half: f64) -> [f32; 3] {
        let mut f = || ((self.rand.next() % range) as f64 / 1000.0 - half) as f32;
        let x = f();
        let z = f();
        [x, 0.0, z]
    }

    /// FUN_100b103b: a rock thrown from `at` at the force's speed (`rand() % 1000 / 1000 × 3 − 1.5 + 5`, at least 0.3) in a
    /// random direction (`rand() % 10000 − 5000`, `rand() % 10000`, `rand() % 10000 − 5000`, made a unit), turning about the
    /// up direction crossed with its way at `rand() % 4000 / 1000 + 2` radians a second; 7 bounces.
    fn throw(&mut self, mesh: &'static str, at: [f32; 3]) {
        let speed = ((self.rand.next() % 1000) as f32 / 1000.0 * 3.0 - 1.5 + ROCK_FORCE).max(0.3);
        let dx = (self.rand.next() % 10000 - 5000) as f32 / 1000.0;
        let dy = (self.rand.next() % 10000) as f32 / 1000.0;
        let dz = (self.rand.next() % 10000 - 5000) as f32 / 1000.0;
        let mut velocity = normalized([dx, dy, dz]).map(|c| c * speed);
        if velocity[0] == 0.0 && velocity[2] == 0.0 {
            velocity[0] = 0.1;
        }
        let axis = normalized([velocity[2], 0.0, -velocity[0]]);
        let spin = (self.rand.next() % 4000) as f32 / 1000.0 + 2.0;
        let shown = self.rocks.iter().filter(|r| r.shown && r.mesh == mesh).count() < ROCK_POOL;
        self.rocks.push(Rock { mesh, at, velocity, axis, spin, angle: 0.0, bounces: 7, done: false, wet: false, shown });
    }

    /// A landing's effect (FUN_100452d3: `SetFXPos` the vehicle's place, `SetFXForce`, then FUN_100afc4c's 0x2c): its splash at
    /// the place 0.2 lower and kept above the ground, which shows only where that is in a liquid (the landing itself is
    /// silent and makes none under the surface).
    pub fn landing(&mut self, at: [f32; 3], ground: &dyn Fn(f32, f32) -> Option<f32>) {
        let mut p = at;
        p[1] -= 0.2;
        if let Some(h) = ground(p[0], p[2]) {
            p[1] = p[1].max(h);
        }
        self.splash(p, &crate::liquid::current());
    }

    /// FUN_100f5c5c: a splash made at `at` (Y up) moved by its offset, kept when a liquid (not of type 2) is there at or above
    /// it, and then put on its surface (FUN_100f5a77).
    fn splash(&mut self, at: [f32; 3], liquid: &Option<std::sync::Arc<crate::liquid::Liquid>>) {
        let Some(Some(t)) = SPLASH.get() else { return };
        let mut at = [0, 1, 2].map(|i| at[i] + t.offset[i]);
        let Some(s) = liquid.as_ref().and_then(|l| l.at(at)) else { return };
        if s.kind == 2 || !(at[1] <= s.height) || t.count == 0 {
            return;
        }
        at[1] = s.height;
        self.splashes.push(Splash { at, t: 0.0, gone: vec![false; t.count as usize] });
    }

    /// The splashes' cones (Z up): FUN_100f5783 for each cone `i` started (`(t − delay × i) / life` from 0 to its end `e`):
    /// its colours from the start's to the end's by `u = local / e`, its radii `below.0 + i × below.1` and `(above.0 + i ×
    /// above.1) × local`, its rise `i × rise` plus the swell's lift, its height the swell (`(1 − f²) × r`, `f = 2 × local −
    /// 1 + i × wave.0`, `r` from the first cone's swell to the last's) less the lift (the same of `f − wave.1`, none below
    /// −1), turned `i × turn` about the up axis; a `GfxVisualCone` strip of its segments (FUN_1000bd0a).
    pub fn splash_shells(&self) -> Vec<Shell> {
        let Some(Some(t)) = SPLASH.get() else { return Vec::new() };
        let lerp = |a: u32, b: u32, u: f32| {
            let c = |x: u32, s: u32| ((x >> s) & 0xff) as f32 / 255.0;
            let mix = |s: u32| c(a, s) * (1.0 - u) + c(b, s) * u;
            [mix(16), mix(8), mix(0), mix(24)]
        };
        let n = t.count as f32;
        let mut out = Vec::new();
        for s in &self.splashes {
            for i in 0..t.count as usize {
                let fi = i as f32;
                let local = (s.t - t.delay * fi) / t.life;
                if !(0.0 <= local) || local >= t.end || s.gone[i] {
                    continue;
                }
                let u = local / t.end;
                let (below_c, above_c) = (lerp(t.colour_start.0, t.colour_end.0, u), lerp(t.colour_start.1, t.colour_end.1, u));
                let below = t.below.0 + fi * t.below.1;
                let above = (fi * t.above.1 + t.above.0) * local;
                let share = fi / (n - 1.0);
                let r = t.swell.1 * share + t.swell.0 * (1.0 - share);
                let f = (local + local - 1.0) + fi * t.wave.0;
                let g = f - t.wave.1;
                let lift = if g < -1.0 { 0.0 } else { (1.0 - g * g) * r };
                let height = (1.0 - f * f) * r - lift;
                let y = fi * t.rise + lift + s.at[1];
                let (st, ct) = (fi * t.turn).sin_cos();
                let segments = t.segments.max(1);
                let step = t.extent.0 / segments as f32;
                let mut strip = Vec::new();
                for k in 0..=segments {
                    let a = k as f32 * std::f32::consts::TAU / segments as f32;
                    let (sa, ca) = a.sin_cos();
                    let place = |radius: f32, h: f32| {
                        let (x, z) = (ca * radius, sa * radius);
                        let (x, z) = (x * ct + z * st, -x * st + z * ct);
                        [s.at[0] + x, s.at[2] + z, y + h]
                    };
                    let tu = k as f32 * step;
                    strip.push(ShellVertex { position: place(below, 0.0), uv: [tu, 0.0], colour: below_c });
                    strip.push(ShellVertex { position: place(above, height), uv: [tu, t.extent.1], colour: above_c });
                }
                let mut vertices = Vec::new();
                for k in 2..strip.len() {
                    vertices.extend([strip[k - 2], strip[k - 1], strip[k]]);
                }
                out.push(Shell { sprite: t.material.max(0) as u16, additive: true, vertices });
            }
        }
        out
    }

    /// The rocks thrown and still flying, for the viewer to draw (Z up).
    pub fn rocks(&self) -> Vec<crate::effects::Rock> {
        let z_up = |v: [f32; 3]| [v[0], v[2], v[1]];
        self.rocks.iter().filter(|r| r.shown).map(|r| crate::effects::Rock { mesh: r.mesh, at: z_up(r.at), axis: z_up(r.axis), angle: r.angle.rem_euclid(std::f32::consts::TAU) }).collect()
    }

    /// A frame of `dt` seconds (`ground` the ground's height under a point, Y up): the rocks fly (FUN_100b0d0f: their turn on
    /// by the spin, done past 2000; on by their velocity; set on the ground when below it, which bounces them: a bounce
    /// spent, the velocity divided by `4 × normal.y + 4` and given `|vy| / 4` along the normal, moved on once more, the spin
    /// divided by 1.5; then they fall), the cloud lights age (FUN_10050bc3: lit while above 0.01), the bolts age and jitter
    /// more (FUN_10051e5a: each segment by `offset(16) × share × width × dt`; gone at 0) and each throws a rock from its tip
    /// (effect 0x2d's run, then the rock's: each put 0.2 lower and kept above the ground).
    pub fn step(&mut self, dt: f32, ground: &dyn Fn(f32, f32) -> Option<f32>) {
        let liquid = crate::liquid::current();
        let mut splashes = Vec::new();
        for r in &mut self.rocks {
            r.angle += dt * r.spin;
            if 2000.0 < r.angle {
                r.done = true;
            }
            let mut at = [0, 1, 2].map(|c| r.at[c] + r.velocity[c] * dt);
            let before = at[1];
            let mut normal = [0.0, 1.0, 0.0];
            if let Some(h) = ground(at[0], at[2]) {
                if at[1] < h {
                    at[1] = h;
                    normal = ground_normal(ground, at[0], at[2]);
                }
            }
            // (the liquid there: falling in splashes, coming out takes the drag off; FUN_100ada15's liquid test)
            let surface = liquid.as_ref().and_then(|l| l.at(at));
            let mut drag = 1.0;
            match surface {
                Some(s) if at[1] < s.height && !r.wet && s.kind != 2 => {
                    r.wet = true;
                    splashes.push(at);
                    splashes.push(at);
                }
                None if r.wet => {
                    r.wet = false;
                    drag = 2.0;
                }
                _ => {}
            }
            if before < at[1] {
                r.bounces -= 1;
                if r.bounces == 0 {
                    r.done = true;
                } else {
                    let up = r.velocity[1].abs() / ROCK_BOUNCE;
                    let k = normal[1] * ROCK_BOUNCE + ROCK_BOUNCE;
                    for c in 0..3 {
                        r.velocity[c] = r.velocity[c] / k + normal[c] * up;
                        at[c] += r.velocity[c] * dt;
                    }
                    r.spin /= 1.5;
                }
            }
            r.at = at;
            r.velocity[1] -= ROCK_FALL * dt;
            if surface.is_some_and(|s| at[1] < s.height) {
                drag = 2.0;
            }
            for v in &mut r.velocity {
                *v /= drag;
            }
            r.spin /= drag;
        }
        self.rocks.retain(|r| !r.done);
        for at in splashes {
            self.splash(at, &liquid);
        }
        // (the splashes run: FUN_100f5783, each cone over its life; done when they all are)
        for s in &mut self.splashes {
            s.t += dt;
        }
        if let Some(Some(t)) = SPLASH.get() {
            self.splashes.retain(|s| (0..s.gone.len()).any(|i| !s.gone[i] && (s.t - t.delay * i as f32) / t.life < t.end));
        }
        for f in &mut self.flashes {
            f.2 += dt;
        }
        self.flashes.retain(|f| f.2 < FLASH_LIFE);
        for c in &mut self.channels {
            c.age += dt;
        }
        self.channels.retain(|c| c.age < FLASH_LIFE + LEADER);
        for c in &mut self.clouds {
            c.age -= dt;
            c.lit = 0.01 < c.age;
        }
        self.clouds.retain(|c| c.lit);
        let mut bolts = std::mem::take(&mut self.bolts);
        bolts.retain_mut(|b| {
            b.age -= dt;
            if !(0.0 < b.age) {
                return false;
            }
            let n = b.crosses.len();
            let inc = 2.0 / n as f32;
            let (mut t, mut width) = (0.0f32, 2.0f32);
            for k in 0..n {
                let o = self.offset(16000, 8.0);
                let q = o.map(|c| c * t * width * dt);
                for v in &mut b.crosses[k] {
                    for c in 0..3 {
                        v[c] += q[c];
                    }
                }
                t += inc;
                width -= inc;
            }
            b.lit = true;
            true
        });
        // (each live bolt's tip, its last segment's fourth vertex, starts 0x2d: a rock, thrown from it twice settled)
        let tips: Vec<[f32; 3]> = bolts.iter().filter_map(|b| b.crosses.last().map(|c| [b.at[0] + c[3][0], b.at[1] + c[3][1], b.at[2] + c[3][2]])).collect();
        self.bolts = bolts;
        let settle = |mut p: [f32; 3]| {
            p[1] -= 0.2;
            if let Some(h) = ground(p[0], p[2]) {
                p[1] = p[1].max(h);
            }
            p
        };
        for tip in tips {
            // (0x2d: under a liquid, FUN_100ad98f's depth above 0, no rock)
            let first = settle(tip);
            let dry = liquid.as_ref().and_then(|l| l.at(first)).is_none_or(|s| s.height - first[1] <= 0.0);
            let rock = dry.then(|| 0xb + self.rand.next() % 7);
            // (0x2c: the splash, at its own settled place)
            self.splash(settle(tip), &liquid);
            if let Some(mesh) = rock.and_then(mao_formats::gfx::rock_mesh) {
                self.throw(mesh, settle(first));
            }
        }
    }

    /// The shells to draw (Z up): each lit cloud light's flashes (`bolt_sheet`, `cloud_sheet` the textures' sheets), their
    /// centres' alpha `(255 − (rand() & 0x40)) × (1 − (1 − age)³)`, the corners clear; each lit bolt's crosses joined segment
    /// to segment, its colour (B, G, R) (255, 255, 200), clear at its first and last segments.
    ///
    /// With [`Sky::modern`] the client's own bolts ([`Channel`]) instead of the original's, seen from `eye` (Z up), each
    /// layer facing it, and drawn in toward it to within `far` (the view's back plane).
    pub fn shells(&mut self, bolt_sheet: u16, cloud_sheet: u16, eye: [f32; 3], far: f32) -> Vec<Shell> {
        let world = |at: [f32; 3], v: [f32; 3]| [at[0] + v[0], at[2] + v[2], at[1] + v[1]];
        let mut out = Vec::new();
        for c in &self.clouds {
            if !c.lit {
                continue;
            }
            let t = 1.0 - c.age;
            let level = 1.0 - t * t * t;
            let mut vertices = Vec::new();
            for (f, bgr) in c.flashes.iter().zip(c.colours) {
                // (steady: the flicker's middle, the random number still drawn; dimmed: the client's own setting)
                let flicker = self.rand.next() & 0x40;
                let flicker = if self.steady { 0x20 } else { flicker };
                let a = ((0xff - flicker) as f32 * level) as i32 as f32 / 255.0 * (1.0 - self.dim).clamp(0.0, 1.0);
                // (the client's own: the cloud base lit wide round the strike)
                let wide = if self.modern { CLOUD_SPREAD } else { 1.0 };
                let spread = |v: [f32; 3]| v.map(|c| c * wide);
                let centre = ShellVertex { position: world(c.at, spread(f[4])), uv: [0.5, 0.5], colour: [bgr[2] as f32 / 255.0, bgr[1] as f32 / 255.0, bgr[0] as f32 / 255.0, a] };
                let corner = |k: usize, uv: [f32; 2]| ShellVertex { position: world(c.at, spread(f[k])), uv, colour: [0.0; 4] };
                let corners = [corner(0, [1.0, 1.0]), corner(1, [0.0, 1.0]), corner(2, [1.0, 0.0]), corner(3, [0.0, 0.0])];
                for (a, b) in [(0, 1), (1, 3), (3, 2), (2, 0)] {
                    vertices.extend([corners[a], corners[b], centre]);
                }
            }
            out.push(Shell { sprite: cloud_sheet, additive: true, vertices });
        }
        if self.modern {
            out.extend(self.channel_shells(eye, far));
        }
        for b in &self.bolts {
            if self.modern || !b.lit {
                continue;
            }
            let n = b.crosses.len();
            let vertex = |k: usize, c: usize| {
                let alpha = if k == 0 || k + 1 == n { 0.0 } else { 1.0 };
                ShellVertex { position: world(b.at, b.crosses[k][c]), uv: [(c % 2) as f32, 0.65], colour: [200.0 / 255.0, 1.0, 1.0, alpha] }
            };
            let mut vertices = Vec::new();
            for k in 0..n.saturating_sub(1) {
                for (s, c) in [(0, 0), (0, 1), (1, 0), (0, 1), (1, 1), (1, 0), (0, 2), (0, 3), (1, 2), (0, 3), (1, 3), (1, 2)] {
                    vertices.push(vertex(k + s, c));
                }
            }
            out.push(Shell { sprite: bolt_sheet, additive: true, vertices });
        }
        out
    }

    pub fn is_empty(&self) -> bool {
        self.clouds.is_empty() && self.bolts.is_empty() && self.rocks.is_empty() && self.splashes.is_empty() && self.flashes.is_empty() && self.channels.is_empty()
    }

    /// The client's own bolts as shells ([`LINE_SHEET`]): each segment a strip facing the eye, in three layers (glow, inner
    /// glow, core), its width for its distance, past `far` drawn in toward the eye.
    fn channel_shells(&self, eye: [f32; 3], far: f32) -> Vec<Shell> {
        let reach = far * 0.9;
        let sub = |a: [f32; 3], b: [f32; 3]| [a[0] - b[0], a[1] - b[1], a[2] - b[2]];
        let length = |v: [f32; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let world = |v: [f32; 3]| [v[0], v[2], v[1]];
        let pulled = |p: [f32; 3]| {
            let d = length(sub(p, eye));
            if d > reach { [0, 1, 2].map(|i| eye[i] + (p[i] - eye[i]) * (reach / d)) } else { p }
        };
        let mut out = Vec::new();
        for c in &self.channels {
            let (main, branches, down) = c.levels(self.steady);
            if main < 0.004 {
                continue;
            }
            // (the leader's front: the segments above it drawn)
            let top = c.segments[0].0[1];
            let front = top - (top - c.segments[127].1[1]) * down;
            for (wide, colour, strength, on_branches) in LAYERS {
                let mut vertices = Vec::new();
                for &(a, b, width, light, branch) in &c.segments {
                    if a[1] < front - 0.01 || (branch && !on_branches) {
                        continue;
                    }
                    let alpha = light * strength * if branch { branches } else { main };
                    if alpha < 0.003 {
                        continue;
                    }
                    let (a, b) = (world(a), world(b));
                    let along = sub(b, a);
                    let mid = [0, 1, 2].map(|i| (a[i] + b[i]) * 0.5);
                    let view = sub(mid, eye);
                    let side = [along[1] * view[2] - along[2] * view[1], along[2] * view[0] - along[0] * view[2], along[0] * view[1] - along[1] * view[0]];
                    let n = length(side);
                    if n < 1e-6 {
                        continue;
                    }
                    let half = (length(view) * CORE_SPREAD).max(CORE_LEAST) * width * wide * 0.5 / n;
                    let side = side.map(|s| s * half);
                    let corner = |p: [f32; 3], s: f32, u: f32| ShellVertex { position: pulled([p[0] + side[0] * s, p[1] + side[1] * s, p[2] + side[2] * s]), uv: [u, 0.5], colour: [colour[0], colour[1], colour[2], alpha] };
                    let (a0, a1, b0, b1) = (corner(a, -1.0, 0.0), corner(a, 1.0, 1.0), corner(b, -1.0, 0.0), corner(b, 1.0, 1.0));
                    vertices.extend([a0, a1, b0, a1, b1, b0]);
                }
                if !vertices.is_empty() {
                    out.push(Shell { sprite: LINE_SHEET, additive: true, vertices });
                }
            }
        }
        out
    }

    /// The strikes' light on the world now (the client's own): the brightest one's place (Y up) and their light added
    /// up, turned down by [`Sky::dim`]; none while nothing shines.
    pub fn flash(&self) -> Option<([f32; 3], f32)> {
        let keep = (1.0 - self.dim).clamp(0.0, 1.0);
        let mut best: Option<([f32; 3], f32)> = None;
        let mut sum = 0.0;
        for &(at, seed, t) in &self.flashes {
            let level = flash_level(t, seed, self.steady);
            sum += level;
            if best.is_none_or(|b| level > b.1) {
                best = Some((at, level));
            }
        }
        best.map(|(at, _)| (at, sum * keep)).filter(|f| f.1 > 0.002)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_strike_lights_the_sky_and_bolts_to_the_ground() {
        let mut sky = Sky::default();
        sky.strike([100.0, 50.0, 200.0], 0x1234, &|_, _| Some(10.0));
        // (the first bolt from the strike, 0.2 lower twice (the cloud light's place, then the bolt's own run), to the ground at
        // 10, its last segment there)
        let first = &sky.bolts[0];
        assert_eq!(first.at, [100.0, 49.6, 200.0]);
        let end = first.crosses.last().unwrap()[0];
        assert!((end[1] - (10.0 - 49.6)).abs() < 1e-3);
        assert!(first.crosses.len() >= 5 && first.crosses.len() < 15);
        // (nothing drawn before the first frame; then the flashes and the bolts that still live)
        assert!(sky.shells(1, 2, [0.0; 3], f32::INFINITY).is_empty());
        let ground = |_: f32, _: f32| Some(10.0);
        sky.step(0.016, &ground);
        // (each live bolt threw a rock from its tip, above the ground)
        assert_eq!(sky.rocks.len(), sky.bolts.len());
        assert!(sky.rocks.iter().all(|r| r.at[1] >= 10.0 && r.mesh.starts_with("rock0")));
        let shells = sky.shells(1, 2, [0.0; 3], f32::INFINITY);
        assert!(shells.iter().any(|s| s.sprite == 2 && s.vertices.len() == 10 * 12));
        // (the cloud light fades within its second; the bolts within half a second)
        for _ in 0..32 {
            sky.step(0.016, &ground);
        }
        assert!(sky.bolts.is_empty() && !sky.clouds.is_empty());
        for _ in 0..40 {
            sky.step(0.016, &ground);
        }
        assert!(sky.clouds.is_empty() && sky.bolts.is_empty());
        // (the rocks bounce on the ground, never through it, and come to an end)
        for _ in 0..2000 {
            sky.step(0.016, &ground);
            assert!(sky.rocks.iter().all(|r| r.at[1] >= 10.0 - 1e-3));
        }
        assert!(sky.is_empty());
    }

    #[test]
    fn a_modern_bolt_is_one_branching_channel_from_the_clouds_to_the_ground() {
        let ground = |_: f32, _: f32| Some(10.0);
        let mut sky = Sky { modern: true, ..Sky::default() };
        sky.strike([100.0, 50.0, 200.0], 0x1234, &ground);
        // (the cloud light up at the cloud base; the original's bolts still made, under it)
        assert_eq!(sky.clouds[0].at[1], 10.0 + BOLT_RISE);
        assert!(!sky.bolts.is_empty());
        let c = &sky.channels[0];
        let main: Vec<_> = c.segments.iter().filter(|s| !s.4).collect();
        assert_eq!(main.len(), 128);
        assert_eq!(main[0].0, [100.0, 10.0 + BOLT_RISE, 200.0]);
        assert_eq!(main.last().unwrap().1, [100.0, 10.0, 200.0]);
        // (it wanders, but not far from its line: well within a third of its height)
        assert!(main.iter().all(|s| (s.1[0] - 100.0).abs() < BOLT_RISE / 3.0 && (s.1[2] - 200.0).abs() < BOLT_RISE / 3.0));
        // (its branches go down from it and end above the ground)
        let branches = c.segments.iter().filter(|s| s.4).count();
        assert!(branches >= 4 * 32, "{branches}");
        assert!(c.segments.iter().filter(|s| s.4).all(|s| s.1[1] < s.0[1] + 30.0 && s.1[1] > 10.0 - 1e-3));
        sky.step(0.01, &ground);
        // (seen from 2 km behind a back plane at 500: only the client's own sheet among the bolts, three layers, all
        // drawn within the plane)
        let eye = [2100.0, 200.0, 60.0];
        let shells = sky.shells(1, 2, eye, 500.0);
        assert!(shells.iter().all(|s| s.sprite != 1));
        let lines: Vec<_> = shells.iter().filter(|s| s.sprite == LINE_SHEET).collect();
        assert_eq!(lines.len(), LAYERS.len());
        // (still the leader: only the upper part drawn, dim)
        assert!(lines.iter().all(|s| s.vertices.iter().all(|v| v.colour[3] <= LEADER_LIGHT + 1e-3)));
        let drawn: usize = sky.shells(1, 2, eye, f32::INFINITY).iter().filter(|s| s.sprite == LINE_SHEET).map(|s| s.vertices.len()).sum();
        assert!(drawn < sky.channels[0].segments.len() * 6);
        // (then the first stroke down the whole channel, bright, and the world flashes with it)
        assert!(sky.flash().is_none());
        for _ in 0..12 {
            sky.step(0.01, &ground);
        }
        let lit: Vec<_> = sky.shells(1, 2, [2100.0, 200.0, 60.0], f32::INFINITY).into_iter().filter(|s| s.sprite == LINE_SHEET).collect();
        assert!(lit.last().unwrap().vertices.iter().any(|v| v.colour[3] > 0.6 && v.position[2] < 20.0));
        assert!(sky.flash().is_some());
        for s in &lines {
            for v in &s.vertices {
                let d = ((v.position[0] - eye[0]).powi(2) + (v.position[1] - eye[1]).powi(2) + (v.position[2] - eye[2]).powi(2)).sqrt();
                assert!(d <= 450.0 + 0.1, "{d}");
            }
        }
        // (gone once its strokes are over)
        for _ in 0..200 {
            sky.step(0.01, &ground);
        }
        assert!(sky.channels.is_empty());
    }

    #[test]
    fn a_flash_flickers_then_fades_and_soft_ones_do_not_flicker() {
        for seed in [1u32, 7, 0x1234, 0xdead_beef] {
            let levels: Vec<f32> = (0..180).map(|i| flash_level(i as f32 / 100.0, seed, false)).collect();
            let peak = levels.iter().cloned().fold(0.0, f32::max);
            assert!(peak > 0.6 && peak < 2.0, "{peak}");
            // (it flickers: it falls and rises again at least once in its first half second)
            let rises = levels[..50].windows(2).filter(|w| w[1] > w[0] + 0.05).count();
            assert!(rises >= 2, "seed {seed}: {rises}");
            assert!(levels[150] < 0.02 && flash_level(1.8, seed, false) == 0.0);
            // (soft: one rise and one fall, no higher than 0.6)
            let soft: Vec<f32> = (0..180).map(|i| flash_level(i as f32 / 100.0, seed, true)).collect();
            let top = soft.iter().cloned().fold(0.0, f32::max);
            assert!(top <= 0.6 + 1e-4);
            let turns = soft.windows(3).filter(|w| (w[1] - w[0]) * (w[2] - w[1]) < 0.0).count();
            assert!(turns <= 1, "{turns}");
        }
    }

    #[test]
    fn a_strike_lights_the_world_and_dimming_turns_it_down() {
        let ground = |_: f32, _: f32| Some(10.0);
        let mut sky = Sky::default();
        assert!(sky.flash().is_none());
        sky.strike([100.0, 50.0, 200.0], 0x1234, &ground);
        sky.step(0.01, &ground);
        let (at, level) = sky.flash().unwrap();
        assert_eq!(at, [100.0, 49.8, 200.0]);
        assert!(level > 0.4);
        sky.dim = 0.75;
        assert!((sky.flash().unwrap().1 - level * 0.25).abs() < 1e-4);
        sky.dim = 1.0;
        assert!(sky.flash().is_none());
        // (the cloud lights' alpha turned down to nothing too)
        assert!(sky.shells(1, 2, [0.0; 3], f32::INFINITY).iter().filter(|s| s.sprite == 2).all(|s| s.vertices.iter().all(|v| v.colour[3] == 0.0)));
        sky.dim = 0.0;
        for _ in 0..200 {
            sky.step(0.01, &ground);
        }
        assert!(sky.flash().is_none());
    }

    /// The pools (`ActivateFX`): a third strike while two cloud lights are lit is refused whole; at most ten bolts at once;
    /// at most twenty rocks of a kind shown, the rest flying unseen.
    #[test]
    fn the_pools_refuse_effects_when_empty() {
        let mut sky = Sky::default();
        let ground = |_: f32, _: f32| Some(10.0);
        for k in 0..6 {
            sky.strike([100.0 + k as f32, 50.0, 200.0], 0x1234 + k, &ground);
            assert!(sky.clouds.len() <= CLOUD_POOL && sky.bolts.len() <= BOLT_POOL);
        }
        assert_eq!(sky.clouds.len(), CLOUD_POOL);
        let bolts = sky.bolts.len();
        sky.strike([0.0, 50.0, 0.0], 9, &ground);
        assert_eq!((sky.clouds.len(), sky.bolts.len()), (CLOUD_POOL, bolts));
        for _ in 0..30 {
            sky.step(0.016, &ground);
            for mesh in sky.rocks.iter().map(|r| r.mesh) {
                assert!(sky.rocks.iter().filter(|r| r.shown && r.mesh == mesh).count() <= ROCK_POOL);
            }
        }
        assert!(sky.rocks.iter().any(|r| !r.shown));
        assert_eq!(sky.rocks().len(), sky.rocks.iter().filter(|r| r.shown).count());
    }
}
