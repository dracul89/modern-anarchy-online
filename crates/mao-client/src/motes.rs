//! The client's own ambient particles (the "Modern" ambient particles setting, `Settings::modern_ambient`): small life
//! in the air where the scene calls for it. The original has none of it; under the "Original" setting nothing is drawn.
//!
//! - **Fireflies**: at dusk and by night, outdoors among the plants (the scene's foliage, [`mao_render::Scene::plants`]),
//!   in calm, dry weather: points of yellow-green light drifting low round the bushes and trees, each blinking on and
//!   off in its own time.
//! - **Pollen and seeds**: by day among the plants in calm weather: pale fluff drifting slowly on the wind, rising and
//!   sinking, catching the sun.
//! - **Leaves**: from the trees near the eye, now and then a leaf comes loose from the crown and tumbles down, carried
//!   by the wind, and lies a few seconds on the ground before it fades.
//! - **Dust**: indoors, fine dust hanging in the air round the eye, drifting slowly.
//!
//! Each fades in and out over a few seconds as the day, the weather and the place change. Positions are the renderer's
//! (world, Z up).

use std::time::Instant;

use mao_render::glam::{Quat, Vec3};
use mao_render::{Shell, ShellVertex};

use crate::storms::{Layer, Rand, View, Weather, light_of, smoothstep};

/// The sprite sheets this module makes, loaded once by the caller ([`sheets`]).
pub const GLOW_SHEET: u16 = 0xb116;
pub const FLUFF_SHEET: u16 = 0xb117;
pub const LEAF_SHEET: u16 = 0xb118;

/// How far round the eye the plants count (metres, across the ground), and how many of the nearest are used.
const PLANT_REACH: f32 = 40.0;
const NEAR_PLANTS: usize = 90;
/// How many plants round the eye make a green place (none of it with fewer than the first, all of it from the second).
const GREEN: (f32, f32) = (3.0, 18.0);
/// The pollen's box (round the eye, low over the ground) and its most motes.
const POLLEN_BOX: [f32; 3] = [14.0, 14.0, 2.5];
const POLLEN: usize = 420;
/// The dust's box indoors and its most motes.
const DUST_BOX: [f32; 3] = [5.0, 5.0, 2.5];
const DUST: usize = 320;
/// A tree: a plant at least this high (metres). Each lets a leaf go this often (a second), and at most this many fall at
/// once round the eye; a leaf lies this long on the ground.
const TREE: f32 = 4.0;
const LEAF_RATE: f32 = 0.12;
const LEAVES: usize = 140;
const LEAF_REST: f32 = 4.0;
/// Seconds a kind takes to come in or go.
const EASE: f32 = 3.0;

/// The leaves' colours (as shown): greens going yellow and brown.
const LEAF: [[f32; 3]; 6] = [[0.36, 0.50, 0.18], [0.48, 0.56, 0.20], [0.66, 0.60, 0.22], [0.74, 0.50, 0.18], [0.56, 0.36, 0.16], [0.42, 0.46, 0.16]];
/// The fireflies' light, and the pollen's and the dust's colours (as shown).
const FIREFLY: [f32; 3] = [0.72, 1.0, 0.30];
const POLLEN_COLOUR: [f32; 3] = [0.98, 0.93, 0.74];
const DUST_COLOUR: [f32; 3] = [0.97, 0.94, 0.86];

/// A number 0..1 from a seed: the n-th.
fn part(seed: f32, n: u32) -> f32 {
    (seed * [97.13, 413.71, 1731.29, 7919.37, 31.77][n as usize % 5]).fract()
}

/// A number 0..1 of a place (the same every time for it).
fn hash(p: [f32; 2], n: u32) -> f32 {
    let x = (p[0] * 12.9898 + p[1] * 78.233 + n as f32 * 37.719).sin() * 43758.547;
    x.fract().abs()
}

/// What a frame is drawn for.
pub struct Input {
    /// Outdoors (the playfield has ground), and the eye out of the water.
    pub outdoors: bool,
    pub eye: Vec3,
    pub forward: Vec3,
    /// The ground under the character (world Z).
    pub ground: f32,
    /// The wind (world x and y, metres a second), the sun's way and the day's light (0 night to 1 noon).
    pub wind: [f32; 2],
    pub sun: Vec3,
    pub light: f32,
    /// The weather's table (`Environment_t`'s, as the storms read it).
    pub weather: [f32; 14],
}

struct Leaf {
    at: Vec3,
    /// The ground it lands on (its tree's foot).
    floor: f32,
    seed: f32,
    /// Seconds it has lain on the ground (none while it falls).
    resting: Option<f32>,
}

/// The ambient particles round the eye.
pub struct Motes {
    /// The scene's plants, and the scene they are of.
    plants: Vec<[f32; 4]>,
    plants_of: Option<(u32, usize)>,
    /// The nearest plants (refreshed twice a second) and when.
    near: Vec<[f32; 4]>,
    near_at: f32,
    pollen: Layer,
    dust: Layer,
    leaves: Vec<Leaf>,
    /// The leaves owed (they come loose at their rate, a whole leaf at a time).
    leaf_debt: f32,
    /// How much of each there is now, 0 to 1: fireflies, pollen, leaves, dust.
    levels: [f32; 4],
    /// The pollen's and the dust's boxes' middles the last frame.
    centres: Option<[Vec3; 2]>,
    rand: Rand,
    time: f32,
    last: Option<Instant>,
}

impl Default for Motes {
    fn default() -> Motes {
        let mut rand = Rand(0x1b87_3593);
        let pollen = Layer::new(POLLEN_BOX, POLLEN, &mut rand);
        let dust = Layer::new(DUST_BOX, DUST, &mut rand);
        Motes { plants: Vec::new(), plants_of: None, near: Vec::new(), near_at: f32::MIN, pollen, dust, leaves: Vec::new(), leaf_debt: 0.0, levels: [0.0; 4], centres: None, rand, time: 0.0, last: None }
    }
}

impl Motes {
    /// Whether the plants of the scene `key` (the playfield and its part count) are wanted ([`Motes::set_plants`]).
    pub fn wants_plants(&self, key: (u32, usize)) -> bool {
        self.plants_of != Some(key)
    }

    /// The scene's plants ([`mao_render::Scene::plants`]) for the scene `key`.
    pub fn set_plants(&mut self, key: (u32, usize), plants: Vec<[f32; 4]>) {
        self.plants = plants;
        self.plants_of = Some(key);
        self.near.clear();
        self.near_at = f32::MIN;
        self.leaves.clear();
    }

    /// Whether anything is drawn (or fading).
    pub fn active(&self) -> bool {
        self.levels.iter().any(|&l| l > 0.0) || !self.leaves.is_empty()
    }

    /// One frame, `on` (the setting), as `input` sees it.
    pub fn frame(&mut self, on: bool, input: &Input) -> Vec<Shell> {
        let now = Instant::now();
        let dt = self.last.replace(now).map_or(1.0 / 60.0, |t| now.duration_since(t).as_secs_f32());
        self.advance(on, input, dt)
    }

    /// [`Motes::frame`] for a frame that took `dt` seconds.
    pub fn advance(&mut self, on: bool, input: &Input, dt: f32) -> Vec<Shell> {
        let dt = dt.clamp(0.0, 0.2);
        self.time += dt;
        let t = self.time;
        let eye = input.eye;
        // (the plants round the character, nearest first)
        if t - self.near_at > 0.5 {
            self.near_at = t;
            let at = [eye.x, eye.y];
            let mut near: Vec<(f32, [f32; 4])> = self
                .plants
                .iter()
                .filter_map(|p| {
                    let d = ((p[0] - at[0]).powi(2) + (p[1] - at[1]).powi(2)).sqrt();
                    (d < PLANT_REACH && (p[2] - input.ground).abs() < 30.0).then_some((d, *p))
                })
                .collect();
            near.sort_by(|a, b| a.0.total_cmp(&b.0));
            self.near = near.into_iter().take(NEAR_PLANTS).map(|(_, p)| p).collect();
        }
        let weather = Weather::of(&input.weather);
        let calm = weather.rain < 0.08 && weather.snow < 0.03 && weather.dust < 0.15;
        let green = smoothstep(GREEN.0, GREEN.1, self.near.len() as f32);
        let night = 1.0 - smoothstep(0.12, 0.35, input.light);
        let day = smoothstep(0.25, 0.55, input.light);
        let outdoors = on && input.outdoors;
        let wanted = [
            if outdoors && calm { green * night } else { 0.0 },
            if outdoors && calm { green * day } else { 0.0 },
            if outdoors && weather.snow < 0.03 { 1.0 } else { 0.0 },
            if on && !input.outdoors { 1.0 } else { 0.0 },
        ];
        for (level, want) in self.levels.iter_mut().zip(wanted) {
            *level = if *level < want { (*level + dt / EASE).min(want) } else { (*level - dt / EASE).max(want) };
        }
        let view = View::new(eye, input.forward);
        let wind = Vec3::new(input.wind[0], input.wind[1], 0.0);
        let sun = input.sun.normalize_or(Vec3::Z);
        let lightness = 0.14 + 0.86 * input.light;
        let (mut glows, mut fluff, mut leaves) = (Vec::new(), Vec::new(), Vec::new());

        // the fireflies: round the plants that have them, low over the ground, each blinking in its own time
        if self.levels[0] > 0.0 {
            for p in &self.near {
                let foot = Vec3::new(p[0], p[1], p[2]);
                let key = [p[0], p[1]];
                if hash(key, 0) > 0.8 * self.levels[0] {
                    continue;
                }
                let flies = 1 + (hash(key, 1) < 0.5) as usize + (hash(key, 5) < 0.25) as usize;
                let reach = (p[3] * 0.3).clamp(0.8, 3.0);
                for f in 0..flies {
                    let seed = hash(key, 2 + f as u32);
                    let a = seed * 6.2832 + t * (0.08 + 0.1 * part(seed, 1));
                    let r = reach * (0.5 + 0.5 * part(seed, 2));
                    let wander = Vec3::new((t * 0.31 + seed * 7.0).sin() * 0.8, (t * 0.27 + seed * 5.0).cos() * 0.8, (t * 0.43 + seed * 3.0).sin() * 0.3);
                    let at = foot + Vec3::new(a.cos() * r, a.sin() * r, 0.4 + 2.0 * part(seed, 3)) + wander;
                    if !view.ahead(at) || at.distance(eye) > PLANT_REACH + 5.0 {
                        continue;
                    }
                    // (on for one or two seconds in every three to six, softly)
                    let period = 3.0 + 3.0 * part(seed, 4);
                    let phase = (t / period + seed * 13.0).fract();
                    let blink = if phase < 0.4 { (phase / 0.4 * std::f32::consts::PI).sin().powi(2) } else { 0.0 };
                    let glow = blink * self.levels[0];
                    if glow < 0.02 {
                        continue;
                    }
                    let (width, kept) = view.widened(at, 0.05);
                    let c = Vec3::from(light_of(FIREFLY)) * glow * kept;
                    view.billboard(at, (width * 12.0).max(0.7), 1.0, 0.0, [c.x, c.y, c.z, 1.0], &mut glows);
                    view.billboard(at, width * 2.0, 1.0, 0.0, [glow.min(1.0), glow.min(1.0), (glow * 0.8).min(1.0), 1.0], &mut glows);
                }
            }
        }

        // the pollen and seeds: fluff drifting in a box low over the ground round the eye
        let ground_box = Vec3::new(eye.x, eye.y, input.ground + POLLEN_BOX[2]);
        let indoor_box = eye;
        let [was_pollen, was_dust] = self.centres.unwrap_or([ground_box, indoor_box]);
        self.centres = Some([ground_box, indoor_box]);
        if self.levels[1] > 0.0 {
            let drift = |seed: f32, k: usize| Vec3::new((t * 0.4 + k as f32).sin() * 0.15, (t * 0.33 + k as f32 * 0.7).cos() * 0.15, (t * 0.5 + seed * 20.0).sin() * 0.12 - 0.02);
            self.pollen.step(was_pollen, ground_box, dt, |seed, k| wind * (0.6 + 0.4 * seed) + drift(seed, k));
            let shown = (POLLEN as f32 * self.levels[1]) as usize;
            for k in 0..shown {
                let at = ground_box + self.pollen.motes[k];
                if !view.ahead(at) {
                    continue;
                }
                let seed = self.pollen.seeds[k];
                let edge = 1.0 - smoothstep(0.7, 1.0, (self.pollen.motes[k] / self.pollen.half).abs().max_element());
                let (width, kept) = view.widened(at, 0.010 + 0.010 * part(seed, 0));
                // (brighter against the sun: the light through the fluff)
                let toward = (at - eye).normalize_or(Vec3::X).dot(sun).max(0.0);
                let c = Vec3::from(light_of(POLLEN_COLOUR)) * lightness * (0.75 + 0.5 * toward);
                let d = at.distance(eye);
                let alpha = (kept * edge * smoothstep(0.4, 1.5, d) * (1.0 - smoothstep(6.0, 14.0, d)) * 0.6).min(1.0);
                if alpha > 0.01 {
                    view.billboard(at, width * 2.0, 1.0, seed * 6.0, [c.x.min(1.0), c.y.min(1.0), c.z.min(1.0), alpha], &mut fluff);
                }
            }
        }

        // the dust indoors: hanging in the air round the eye, drifting slowly
        if self.levels[3] > 0.0 {
            self.dust.step(was_dust, indoor_box, dt, |seed, k| Vec3::new((t * 0.2 + k as f32).sin() * 0.05, (t * 0.17 + k as f32 * 0.9).cos() * 0.05, (t * 0.23 + seed * 30.0).sin() * 0.03));
            let shown = (DUST as f32 * self.levels[3]) as usize;
            for k in 0..shown {
                let at = indoor_box + self.dust.motes[k];
                if !view.ahead(at) {
                    continue;
                }
                let seed = self.dust.seeds[k];
                let edge = 1.0 - smoothstep(0.6, 1.0, (self.dust.motes[k] / self.dust.half).abs().max_element());
                let (width, kept) = view.widened(at, 0.010 + 0.010 * part(seed, 1));
                let c = Vec3::from(light_of(DUST_COLOUR)) * 0.9;
                let alpha = (kept * edge * smoothstep(0.3, 1.0, at.distance(eye)) * 0.6).min(1.0);
                if alpha > 0.01 {
                    view.billboard(at, width * 2.0, 1.0, 0.0, [c.x, c.y, c.z, alpha], &mut fluff);
                }
            }
        }

        // the leaves: coming loose from the trees' crowns now and then, tumbling down on the wind, lying a while
        let trees: Vec<[f32; 4]> = self.near.iter().filter(|p| p[3] >= TREE).copied().collect();
        if self.levels[2] > 0.0 && !trees.is_empty() {
            self.leaf_debt += trees.len() as f32 * LEAF_RATE * self.levels[2] * dt;
            while self.leaf_debt >= 1.0 {
                self.leaf_debt -= 1.0;
                if self.leaves.len() >= LEAVES {
                    continue;
                }
                let tree = trees[((self.rand.unit() * trees.len() as f32) as usize).min(trees.len() - 1)];
                let a = self.rand.unit() * 6.2832;
                let r = tree[3] * 0.25 * self.rand.unit().sqrt();
                let at = Vec3::new(tree[0] + a.cos() * r, tree[1] + a.sin() * r, tree[2] + tree[3] * (0.55 + 0.35 * self.rand.unit()));
                self.leaves.push(Leaf { at, floor: tree[2], seed: self.rand.unit(), resting: None });
            }
        } else {
            self.leaf_debt = 0.0;
        }
        for leaf in self.leaves.iter_mut() {
            match &mut leaf.resting {
                Some(rest) => *rest += dt,
                None => {
                    let s = leaf.seed;
                    let f = 1.2 + 1.6 * s;
                    let flutter = Vec3::new((t * f + s * 20.0).sin() * 0.6, (t * f * 0.8 + s * 11.0).cos() * 0.6, (t * f * 2.0 + s * 7.0).sin() * 0.3);
                    leaf.at += (wind * (0.5 + 0.4 * s) + flutter + Vec3::new(0.0, 0.0, -(0.55 + 0.4 * s))) * dt;
                    if leaf.at.z <= leaf.floor + 0.03 {
                        leaf.at.z = leaf.floor + 0.03;
                        leaf.resting = Some(0.0);
                    }
                }
            }
        }
        self.leaves.retain(|l| l.resting.is_none_or(|r| r < LEAF_REST) && l.at.distance(eye) < PLANT_REACH * 1.6);
        for leaf in &self.leaves {
            if !view.ahead(leaf.at) {
                continue;
            }
            let s = leaf.seed;
            let (turn, fade) = match leaf.resting {
                // (lying flat, turned as it landed)
                Some(rest) => (Quat::from_rotation_z(s * 40.0), 1.0 - smoothstep(LEAF_REST * 0.5, LEAF_REST, rest)),
                None => {
                    let axis = Vec3::new(part(s, 0) * 2.0 - 1.0, part(s, 1) * 2.0 - 1.0, part(s, 2) * 2.0 - 1.0).normalize_or(Vec3::X);
                    (Quat::from_axis_angle(axis, t * (3.0 + 4.0 * part(s, 3)) + s * 30.0), 1.0)
                }
            };
            let size = 0.09 + 0.05 * part(s, 4);
            let (width, kept) = view.widened(leaf.at, size);
            let scale = width / size;
            let across = turn * Vec3::X * (size * scale * 0.35);
            let up = turn * Vec3::Y * (size * scale * 0.5);
            let normal = turn * Vec3::Z;
            let colour = LEAF[(part(s, 1) * LEAF.len() as f32) as usize % LEAF.len()];
            let c = Vec3::from(light_of(colour)) * lightness * (0.55 + 0.45 * normal.dot(sun).abs());
            let alpha = (kept * fade).min(1.0);
            if alpha > 0.01 {
                quad(leaf.at, across, up, [c.x, c.y, c.z, alpha], &mut leaves);
            }
        }

        let mut shells = vec![
            Shell { sprite: GLOW_SHEET, additive: true, vertices: glows },
            Shell { sprite: FLUFF_SHEET, additive: false, vertices: fluff },
            Shell { sprite: LEAF_SHEET, additive: false, vertices: leaves },
        ];
        shells.retain(|s| !s.vertices.is_empty());
        shells
    }
}

/// A flat piece at `at` with its two half sides.
fn quad(at: Vec3, across: Vec3, up: Vec3, colour: [f32; 4], out: &mut Vec<ShellVertex>) {
    let v = |p: Vec3, u: f32, w: f32| ShellVertex { position: p.to_array(), uv: [u, w], colour };
    let (a, b, c, d) = (v(at - across - up, 0.0, 1.0), v(at + across - up, 1.0, 1.0), v(at + across + up, 1.0, 0.0), v(at - across + up, 0.0, 0.0));
    out.extend([a, b, c, a, c, d]);
}

/// A glow: a bright core fading softly far out.
pub fn glow_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(32, 32, |u, v| {
        let r2 = (u * 2.0 - 1.0).powi(2) + (v * 2.0 - 1.0).powi(2);
        ((-r2 * 9.0).exp() + (-r2 * 60.0).exp()).min(1.0) * (1.0 - smoothstep(0.8, 1.0, r2.sqrt()))
    })
}

/// Fluff: a soft dot with a denser middle.
pub fn fluff_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(16, 16, |u, v| {
        let r = ((u * 2.0 - 1.0).powi(2) + (v * 2.0 - 1.0).powi(2)).sqrt();
        (1.0 - smoothstep(0.1, 1.0, r)).powf(1.5)
    })
}

/// A leaf: pointed at both ends, a little wider below the middle, with its stalk.
pub fn leaf_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(32, 32, |u, v| {
        let (x, y) = (u * 2.0 - 1.0, v * 2.0 - 1.0);
        let half = (1.0 - (y + 0.15).abs().min(1.0).powf(1.6)).max(0.0).sqrt() * 0.85;
        let blade = 1.0 - smoothstep(half - 0.1, half, x.abs());
        let stalk = if y > 0.75 { 1.0 - smoothstep(0.03, 0.08, x.abs()) } else { 0.0 };
        blade.max(stalk)
    })
}

/// The sheets this module draws with, for the caller to load: (sprite number, texture).
pub fn sheets() -> [(u16, mao_formats::texture::Texture); 3] {
    [(GLOW_SHEET, glow_texture()), (FLUFF_SHEET, fluff_texture()), (LEAF_SHEET, leaf_texture())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input(light: f32, outdoors: bool) -> Input {
        Input { outdoors, eye: Vec3::new(100.0, 100.0, 12.0), forward: Vec3::X, ground: 10.0, wind: [1.0, 0.0], sun: Vec3::new(0.3, 0.2, 0.9), light, weather: [0.0; 14] }
    }

    /// A grove ahead of the eye: bushes and a few trees.
    fn grove() -> Vec<[f32; 4]> {
        (0..30).map(|k| [105.0 + (k % 6) as f32 * 3.0, 92.0 + (k / 6) as f32 * 4.0, 10.0, if k % 5 == 0 { 9.0 } else { 1.5 }]).collect()
    }

    fn corners(shells: &[Shell], sheet: u16) -> usize {
        shells.iter().filter(|s| s.sprite == sheet).map(|s| s.vertices.len()).sum()
    }

    /// By night among the plants the fireflies come out (and no pollen); by day the pollen (and no fireflies); the
    /// trees let leaves go by day and night; none of it with no plants about.
    #[test]
    fn fireflies_by_night_and_pollen_by_day_among_the_plants() {
        let mut m = Motes::default();
        m.set_plants((1, 1), grove());
        let mut shells = Vec::new();
        for _ in 0..200 {
            shells = m.advance(true, &input(0.02, true), 0.1);
        }
        assert!(corners(&shells, GLOW_SHEET) > 0, "fireflies");
        assert_eq!(corners(&shells, FLUFF_SHEET), 0);
        assert!(corners(&shells, LEAF_SHEET) > 0, "leaves");
        for _ in 0..80 {
            shells = m.advance(true, &input(1.0, true), 0.1);
        }
        assert_eq!(corners(&shells, GLOW_SHEET), 0);
        assert!(corners(&shells, FLUFF_SHEET) > 6 * 30, "pollen");
        let mut bare = Motes::default();
        bare.set_plants((2, 1), Vec::new());
        for _ in 0..80 {
            shells = bare.advance(true, &input(0.02, true), 0.1);
        }
        assert!(shells.is_empty());
    }

    /// Rain keeps the fireflies and the pollen away; the "Original" setting draws nothing and lets what there was go.
    #[test]
    fn rain_and_the_original_setting_keep_them_away() {
        let mut m = Motes::default();
        m.set_plants((1, 1), grove());
        let mut wet = input(0.02, true);
        wet.weather[0] = 0.8;
        wet.weather[8] = 5.0;
        let mut shells = Vec::new();
        for _ in 0..80 {
            shells = m.advance(true, &wet, 0.1);
        }
        assert_eq!(corners(&shells, GLOW_SHEET), 0);
        for _ in 0..200 {
            shells = m.advance(false, &input(0.02, true), 0.1);
        }
        assert!(shells.is_empty() && !m.active());
    }

    /// Indoors only the dust hangs in the air, drawn round the eye.
    #[test]
    fn dust_indoors() {
        let mut m = Motes::default();
        m.set_plants((1, 1), grove());
        let mut shells = Vec::new();
        for _ in 0..60 {
            shells = m.advance(true, &input(1.0, false), 0.1);
        }
        assert!(corners(&shells, FLUFF_SHEET) > 0);
        assert_eq!(corners(&shells, GLOW_SHEET) + corners(&shells, LEAF_SHEET), 0);
        let eye = input(1.0, false).eye;
        for v in shells.iter().flat_map(|s| &s.vertices) {
            assert!((Vec3::from(v.position) - eye).abs().max_element() < 6.0);
        }
    }

    /// Leaves fall from the crowns to the ground and lie there a while before they go.
    #[test]
    fn leaves_fall_and_lie_a_while() {
        let mut m = Motes::default();
        m.set_plants((1, 1), grove());
        for _ in 0..400 {
            m.advance(true, &input(1.0, true), 0.05);
        }
        assert!(!m.leaves.is_empty());
        assert!(m.leaves.iter().any(|l| l.resting.is_some()), "some have landed");
        assert!(m.leaves.iter().all(|l| l.at.z >= l.floor + 0.02));
    }
}
