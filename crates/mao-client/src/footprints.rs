//! The client's own footprints and splashes (the "Modern" footprints setting, `Settings::modern_footprints`; the original
//! leaves no mark where anyone walks, and water shows nothing of who wades through it):
//!
//! - **Footprints**: a character (or a creature) walking on the open ground (the heightmap, not on a building, a road
//!   mesh or a bridge, and not indoors) leaves a print every stride, left and right of its way in turn, laid over the
//!   ground's own heights; a darker sole shape, deeper in the rain and the snow, fading over its last 15 s of 40. In a
//!   snowy place (Penumbra's, whose snow is meshes over the heightmap: three statels of snow or ice within 60 m) the
//!   prints are left on whatever the feet stand on, laid flat, a blue-grey shade in the snow. The strides, prints and
//!   soles grow with the body (a leet's small, a dinosaur's large).
//! - **Splashes**: wading (the feet under a water's surface, not deeper than about the waist) each stride throws up a
//!   spray of drops and leaves a ring on the surface spreading out and fading; standing in the water, a slow ring now and
//!   then.
//! - **Swimming** (deeper than wading, the body still up at the surface): each stroke leaves a wider ring on the surface,
//!   so a swimmer draws a wake of rings behind; a fast swimmer throws up a little spray too; treading water, a slow ring
//!   now and then. Under the surface (deeper still), nothing.
//!
//! The renderer's shells draw them (`mao_render::Shell`): the prints blended dark, the rings and drops lit by the day.
//! Positions are the renderer's (world, Z up).

use std::collections::HashMap;

use mao_render::glam::{Vec2, Vec3};
use mao_render::{Shell, ShellVertex};

use crate::storms::{light_of, smoothstep};

/// The sprite sheets this module makes (`sheets`), loaded once by the caller.
pub const PRINT_SHEET: u16 = 0xb119;
pub const RING_SHEET: u16 = 0xb11a;
pub const DROP_SHEET: u16 = 0xb11b;

/// A stride of a body 1.8 m high (metres from one foot's print to the other's), and how far the prints lie either side
/// of the way; the sole's length and width.
const STRIDE: f32 = 0.75;
const SIDE: f32 = 0.11;
const SOLE: [f32; 2] = [0.32, 0.14];
/// The body height the sizes above are for, and the least and most a body scales them.
const BODY: f32 = 1.8;
const SCALE: (f32, f32) = (0.5, 3.0);
/// How long a print lies (seconds), of which the last part it fades; the most kept.
const PRINT_LIFE: f32 = 40.0;
const PRINT_FADE: f32 = 15.0;
const MOST_PRINTS: usize = 700;
/// The walkers counted round the eye, and how far the prints and splashes are drawn (metres).
const REACH: f32 = 45.0;
const SHOWN: f32 = 40.0;
/// On the ground: the feet within this of the heightmap. Wading: the feet under the surface, no deeper than this (for a
/// body 1.8 m high; deeper is swimming).
const ON_GROUND: f32 = 0.25;
const WADING: f32 = 1.1;
/// Swimming: the feet deeper than wading, but no deeper than this under the surface (for a body 1.8 m high: its head is at
/// the surface); deeper is under the water. A stroke's ring spreads this much wider than a wading stride's.
const SWIMMING: f32 = 2.6;
const STROKE_SPREAD: f32 = 1.5;
/// A swimmer as the game holds one: Vehicle.dll's `Vehicle_t::EnsureSurfaceAlignment` (net.rs, `SWIM_DEPTH`) keeps a
/// swimmer's place at the surface less 0.01 wherever the water is deeper than 1.19 to the ground, so the place is not the
/// feet under the water but the surface. A body within this of a surface over water that deep swims. (Until 2026-12-08 only
/// the feet under the water counted, which never happens: a swimmer at the surface was taken for one ankle-deep, too
/// shallow to splash, and left no wake.)
const AT_SURFACE: f32 = 0.2;
const SWIM_DEPTH: f32 = 1.19;
/// A jump in a frame longer than this is a teleport, not a walk (metres).
const JUMP: f32 = 4.0;
/// A ring's life (seconds) and how far it spreads (metres, for a body 1.8 m high); standing in the water, one this often.
const RING_LIFE: f32 = 1.4;
const RING_SPREAD: f32 = 0.9;
const IDLE_RING: f32 = 2.6;
/// The most drops and rings at once.
const MOST_DROPS: usize = 900;
const MOST_RINGS: usize = 160;
/// How dark a print is (its alpha), on dry ground and on wet ground or snow.
const PRINT_DARK: f32 = 0.30;
const PRINT_WET: f32 = 0.45;
/// The water's spray as shown.
const SPRAY: [f32; 3] = [0.86, 0.92, 0.96];
/// A print in the snow: its shade and how dark.
const SNOW_SHADE: [f32; 3] = [0.24, 0.31, 0.46];
const SNOW_DARK: f32 = 0.42;
/// A snowy place: at least this many statels of snow or ice within this far across the ground (metres).
const SNOWY_COUNT: usize = 3;
const SNOWY_REACH: f32 = 60.0;

/// One body this frame: whose, where its feet are (world, Z up) and how high it is (metres; 0 when not known).
#[derive(Clone, Copy, Debug)]
pub struct Foot {
    pub who: u32,
    pub at: [f32; 3],
    pub height: f32,
}

/// The frame's world round the walkers.
pub struct Input<'a> {
    /// Whether anything is drawn (the setting, and not under water or indoors); off, what is left fades away.
    pub on: bool,
    pub eye: Vec3,
    pub forward: Vec3,
    /// The day's light (0 night .. 1).
    pub light: f32,
    /// How wet or snowy the ground is (0..1: the rain's or the snow's strength): the prints deeper.
    pub wet: f32,
    /// The heightmap's height at a point (world Z), where there is one.
    pub ground: &'a dyn Fn(f32, f32) -> Option<f32>,
    /// The surface of a water over a point (world Z), where there is one.
    pub water: &'a dyn Fn([f32; 3]) -> Option<f32>,
    /// The playfield's statels of snow or ice (world x and y, [`snow_spots`]).
    pub snow: &'a [[f32; 2]],
}

/// The playfield's heightmap for offline pictures (`mao-client map`; the live client has its own, `App::ground`).
static PREVIEW_GROUND: std::sync::Mutex<Option<std::sync::Arc<mao_formats::terrain::Terrain>>> = std::sync::Mutex::new(None);

/// Keeps the playfield's heightmap for offline pictures.
pub fn note_preview(db: &mao_formats::resource::ResourceDatabase, playfield: u32) {
    *PREVIEW_GROUND.lock().unwrap_or_else(|e| e.into_inner()) = crate::load_terrain_data(db, playfield).ok().map(std::sync::Arc::new);
}

/// The heightmap kept for offline pictures.
pub fn preview_ground() -> Option<std::sync::Arc<mao_formats::terrain::Terrain>> {
    PREVIEW_GROUND.lock().unwrap_or_else(|e| e.into_inner()).clone()
}

/// Whether a mesh's name speaks of snow or ice.
pub fn is_snow_name(name: &str) -> bool {
    const WORDS: [&str; 10] = ["snow", "snowy", "snowwy", "ice", "iceberg", "icebaby", "glacier", "frozen", "frost", "winter"];
    let lower = name.to_ascii_lowercase();
    lower.split(|c: char| !c.is_ascii_alphabetic()).any(|w| WORDS.contains(&w))
}

/// The playfield's statels of snow or ice (world x and y), kept when its area is loaded.
static SNOW_SPOTS: std::sync::Mutex<Option<std::sync::Arc<Vec<[f32; 2]>>>> = std::sync::Mutex::new(None);

/// Reads a playfield's statels of snow or ice and keeps them for [`snow_spots`]; called where its area is loaded.
pub fn note_playfield(game: &str, db: &mao_formats::resource::ResourceDatabase, playfield: u32) {
    let spots = crate::placed_statels(game, db, playfield).map_or_else(Vec::new, |statels| {
        let snow: std::collections::HashSet<u32> = db
            .get(mao_formats::resource::Id { kind: 0xf424a, instance: 1 })
            .ok()
            .flatten()
            .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
            .map(|index| index.iter().filter(|&(kind, name, _)| kind == 0xf6951 && is_snow_name(name)).map(|(_, _, instance)| instance).collect())
            .unwrap_or_default();
        // (the statels' places are the server's, Y up)
        statels.iter().filter(|s| snow.contains(&s.mesh)).map(|s| [s.position[0], s.position[2]]).collect()
    });
    *SNOW_SPOTS.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::sync::Arc::new(spots));
}

/// The statels of snow or ice of the playfield last loaded.
pub fn snow_spots() -> std::sync::Arc<Vec<[f32; 2]>> {
    SNOW_SPOTS.lock().unwrap_or_else(|e| e.into_inner()).clone().unwrap_or_default()
}

/// The surface of a water (not lava, or the liquids that are no water to wade in) over a point, world Z.
pub fn water_at(p: [f32; 3]) -> Option<f32> {
    let s = crate::liquid::current()?.at([p[0], p[2], p[1]])?;
    (crate::viewer::under_water_fog(s.kind).is_some() && !matches!(s.kind, 2 | 3)).then_some(s.height)
}

#[derive(Default)]
struct Walker {
    last: [f32; 3],
    travelled: f32,
    left: bool,
    idle: f32,
    seen: bool,
}

struct Print {
    corners: [Vec3; 4],
    age: f32,
    dark: f32,
    snow: bool,
}

struct Ring {
    at: Vec3,
    age: f32,
    spread: f32,
    strength: f32,
}

struct Drop {
    at: Vec3,
    velocity: Vec3,
    floor: f32,
    size: f32,
}

/// The footprints and splashes: what is lying and flying, and the walkers' strides.
#[derive(Default)]
pub struct Footprints {
    walkers: HashMap<u32, Walker>,
    prints: Vec<Print>,
    rings: Vec<Ring>,
    drops: Vec<Drop>,
    seed: u32,
}

impl Footprints {
    /// Anything left to draw or to fade.
    pub fn active(&self) -> bool {
        !self.prints.is_empty() || !self.rings.is_empty() || !self.drops.is_empty()
    }

    /// How many prints lie, rings spread and drops fly.
    pub fn counts(&self) -> (usize, usize, usize) {
        (self.prints.len(), self.rings.len(), self.drops.len())
    }

    fn random(&mut self) -> f32 {
        self.seed = self.seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// The frame: the walkers' strides (each body's feet, `feet`), marks left where they fall, and what lies and flies
    /// aged by `dt` seconds.
    pub fn step(&mut self, feet: &[Foot], input: &Input, dt: f32) {
        let dt = dt.clamp(0.0, 0.25);
        for w in self.walkers.values_mut() {
            w.seen = false;
        }
        if input.on {
            for foot in feet {
                let at = Vec3::from(foot.at);
                if at.distance(input.eye) > REACH {
                    continue;
                }
                let scale = if foot.height > 0.0 { (foot.height / BODY).clamp(SCALE.0, SCALE.1) } else { 1.0 };
                let walker = self.walkers.entry(foot.who).or_insert_with(|| Walker { last: foot.at, ..Default::default() });
                walker.seen = true;
                let moved = Vec2::new(foot.at[0] - walker.last[0], foot.at[1] - walker.last[1]);
                let (last, length) = (walker.last, moved.length());
                walker.last = foot.at;
                if length > JUMP {
                    walker.travelled = 0.0;
                    continue;
                }
                walker.travelled += length;
                walker.idle += dt;
                let stride = STRIDE * scale;
                let mut marks = Vec::new();
                if length > 1.0e-4 {
                    walker.idle = 0.0;
                    while walker.travelled >= stride {
                        walker.travelled -= stride;
                        walker.left = !walker.left;
                        // (where along the frame's way the stride ended)
                        let back = (walker.travelled / length).min(1.0);
                        let p = at - Vec3::new(moved.x, moved.y, foot.at[2] - last[2]) * back;
                        marks.push((p, moved / length, walker.left, false));
                    }
                } else if walker.idle >= IDLE_RING {
                    walker.idle = 0.0;
                    marks.push((at, Vec2::X, false, true));
                }
                let speed = length / dt.max(1.0e-3);
                for (p, along, left, idle) in marks {
                    self.mark(p, along, left, idle, scale, speed, input);
                }
            }
        }
        self.walkers.retain(|_, w| w.seen);
        for p in &mut self.prints {
            p.age += dt;
        }
        self.prints.retain(|p| p.age < PRINT_LIFE);
        if self.prints.len() > MOST_PRINTS {
            let extra = self.prints.len() - MOST_PRINTS;
            self.prints.drain(..extra);
        }
        for r in &mut self.rings {
            r.age += dt;
        }
        self.rings.retain(|r| r.age < RING_LIFE);
        if self.rings.len() > MOST_RINGS {
            let extra = self.rings.len() - MOST_RINGS;
            self.rings.drain(..extra);
        }
        for d in &mut self.drops {
            d.velocity.z -= 9.8 * dt;
            d.velocity *= 1.0 - 0.6 * dt;
            d.at += d.velocity * dt;
        }
        self.drops.retain(|d| d.at.z > d.floor || d.velocity.z > 0.0);
        if self.drops.len() > MOST_DROPS {
            let extra = self.drops.len() - MOST_DROPS;
            self.drops.drain(..extra);
        }
    }

    /// A foot coming down at `p` going along `along`: a splash in the water, a print on the open ground, else nothing.
    #[allow(clippy::too_many_arguments)]
    fn mark(&mut self, p: Vec3, along: Vec2, left: bool, idle: bool, scale: f32, speed: f32, input: &Input) {
        // (swimming: at the surface over deep water, or the feet below wading depth with the head still up)
        let at_surface = (input.water)([p.x, p.y, p.z - AT_SURFACE]).filter(|s| (*s - p.z).abs() <= AT_SURFACE && (input.ground)(p.x, p.y).is_none_or(|g| *s - g > SWIM_DEPTH));
        let deep = || (input.water)(p.to_array()).filter(|s| *s - p.z >= WADING * scale && *s - p.z < SWIMMING * scale);
        if let Some(surface) = at_surface.or_else(deep) {
            let at = Vec3::new(p.x, p.y, surface + 0.02);
            if idle {
                self.rings.push(Ring { at, age: 0.0, spread: RING_SPREAD * scale, strength: 0.45 });
                return;
            }
            let run = smoothstep(1.5, 5.0, speed);
            self.rings.push(Ring { at, age: 0.0, spread: STROKE_SPREAD * scale * (1.0 + 0.3 * run), strength: 0.8 });
            // (a fast swimmer's arms throw up a little spray, low and forward)
            let count = (8.0 * run) as usize;
            for _ in 0..count {
                let angle = self.random() * std::f32::consts::TAU;
                let out = (0.3 + 0.8 * self.random()) * scale.sqrt();
                let up = (0.8 + 1.0 * self.random()) * scale.sqrt();
                let ahead = along * (0.6 + 0.8 * self.random());
                let velocity = Vec3::new(angle.cos() * out + ahead.x, angle.sin() * out + ahead.y, up);
                let size = (0.02 + 0.03 * self.random()) * scale.sqrt();
                self.drops.push(Drop { at: at + Vec3::new(angle.cos(), angle.sin(), 0.0) * 0.25 * scale, velocity, floor: surface, size });
            }
            return;
        }
        if let Some(surface) = (input.water)(p.to_array()).filter(|s| *s > p.z + 0.02 && *s - p.z < WADING * scale) {
            let at = Vec3::new(p.x, p.y, surface + 0.02);
            if idle {
                self.rings.push(Ring { at, age: 0.0, spread: RING_SPREAD * scale * 0.7, strength: 0.5 });
                return;
            }
            let run = smoothstep(1.5, 5.0, speed);
            self.rings.push(Ring { at, age: 0.0, spread: RING_SPREAD * scale * (1.0 + 0.5 * run), strength: 1.0 });
            let count = (10.0 + 14.0 * run) as usize;
            for _ in 0..count {
                let angle = self.random() * std::f32::consts::TAU;
                let out = (0.4 + 1.2 * self.random()) * scale.sqrt();
                let up = (1.4 + 1.8 * self.random() + 1.2 * run) * scale.sqrt();
                // (thrown out round the foot, more forward the faster it goes)
                let ahead = along * (0.4 + 1.2 * run) * self.random();
                let velocity = Vec3::new(angle.cos() * out + ahead.x, angle.sin() * out + ahead.y, up);
                let size = (0.025 + 0.035 * self.random()) * scale.sqrt();
                self.drops.push(Drop { at: at + Vec3::new(angle.cos(), angle.sin(), 0.0) * 0.08 * scale, velocity, floor: surface, size });
            }
            return;
        }
        if idle {
            return;
        }
        let reach = SNOWY_REACH * SNOWY_REACH;
        let snowy = input.snow.iter().filter(|s| (s[0] - p.x).powi(2) + (s[1] - p.y).powi(2) < reach).take(SNOWY_COUNT).count() >= SNOWY_COUNT;
        // (on the heightmap the print follows its heights; in the snow off it, flat at the feet)
        let on_map = (input.ground)(p.x, p.y).filter(|h| (p.z - h).abs() <= ON_GROUND);
        if on_map.is_none() && !snowy {
            return;
        }
        let side = Vec2::new(-along.y, along.x) * (SIDE * scale * if left { 1.0 } else { -1.0 });
        let centre = Vec2::new(p.x, p.y) + side;
        let (half_long, half_wide) = (along * (SOLE[0] * scale * 0.5), Vec2::new(-along.y, along.x) * (SOLE[1] * scale * 0.5));
        // (heel left, heel right, toe right, toe left: laid on the ground's heights a little above it)
        let corner = |c: Vec2| Vec3::new(c.x, c.y, if on_map.is_some() { (input.ground)(c.x, c.y).unwrap_or(p.z) + 0.05 } else { p.z + 0.04 });
        let corners = [corner(centre - half_long + half_wide), corner(centre - half_long - half_wide), corner(centre + half_long - half_wide), corner(centre + half_long + half_wide)];
        let dark = if snowy { SNOW_DARK } else { PRINT_DARK + (PRINT_WET - PRINT_DARK) * input.wet.clamp(0.0, 1.0) };
        self.prints.push(Print { corners, age: 0.0, dark, snow: snowy });
    }

    /// The shells to draw this frame: the prints, the rings and the drops near the eye.
    pub fn shells(&self, input: &Input) -> Vec<Shell> {
        let eye = input.eye;
        let fade_far = |at: Vec3| 1.0 - smoothstep(SHOWN * 0.7, SHOWN, at.distance(eye));
        let lit = 0.18 + 0.82 * input.light.clamp(0.0, 1.0);
        let snow_shade = Vec3::from(light_of(SNOW_SHADE)) * lit;
        let mut prints = Vec::new();
        for p in &self.prints {
            let middle = (p.corners[0] + p.corners[2]) * 0.5;
            let alpha = p.dark * (1.0 - smoothstep(PRINT_LIFE - PRINT_FADE, PRINT_LIFE, p.age)) * fade_far(middle);
            if alpha > 0.005 {
                let c = if p.snow { [snow_shade.x, snow_shade.y, snow_shade.z, alpha] } else { [0.04, 0.035, 0.03, alpha] };
                quad(p.corners, c, &mut prints);
            }
        }
        let spray = Vec3::from(light_of(SPRAY)) * lit;
        let mut rings = Vec::new();
        for r in &self.rings {
            let t = r.age / RING_LIFE;
            let radius = r.spread * (0.15 + 0.85 * (1.0 - (1.0 - t).powi(2)));
            let alpha = 0.38 * r.strength * (1.0 - t).powf(1.5) * fade_far(r.at);
            if alpha > 0.005 {
                let (x, y) = (Vec3::X * radius, Vec3::Y * radius);
                quad([r.at - x - y, r.at + x - y, r.at + x + y, r.at - x + y], [spray.x, spray.y, spray.z, alpha], &mut rings);
            }
        }
        let right = input.forward.cross(Vec3::Z).normalize_or(Vec3::X);
        let up = right.cross(input.forward).normalize_or(Vec3::Z);
        let mut drops = Vec::new();
        for d in &self.drops {
            let alpha = 0.75 * fade_far(d.at);
            if alpha > 0.005 {
                let (x, y) = (right * d.size, up * d.size * 1.4);
                quad([d.at - x - y, d.at + x - y, d.at + x + y, d.at - x + y], [spray.x, spray.y, spray.z, alpha], &mut drops);
            }
        }
        let mut shells = vec![
            Shell { sprite: PRINT_SHEET, additive: false, vertices: prints },
            Shell { sprite: RING_SHEET, additive: false, vertices: rings },
            Shell { sprite: DROP_SHEET, additive: false, vertices: drops },
        ];
        shells.retain(|s| !s.vertices.is_empty());
        shells
    }
}

/// Two triangles over four corners (in turn round the quad; the texture's v runs from the first two to the last two).
fn quad(c: [Vec3; 4], colour: [f32; 4], out: &mut Vec<ShellVertex>) {
    let uv = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
    for k in [0, 1, 2, 0, 2, 3] {
        out.push(ShellVertex { position: c[k].to_array(), uv: uv[k], colour });
    }
}

/// A sole: the heel and the ball of a boot (v from the heel to the toe), soft at its edges, a little deeper inside.
pub fn print_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(32, 64, |u, v| {
        let x = u * 2.0 - 1.0;
        let heel = ((x / 0.62).powi(2) + ((v - 0.2) / 0.17).powi(2)).sqrt();
        let ball = ((x / 0.86).powi(2) + ((v - 0.64) / 0.3).powi(2)).sqrt();
        let waist = ((x / 0.5).powi(2) + ((v - 0.4) / 0.2).powi(2)).sqrt();
        let d = heel.min(ball).min(waist * 1.15);
        (1.0 - smoothstep(0.75, 1.0, d)) * (0.75 + 0.25 * (1.0 - smoothstep(0.0, 0.8, d)))
    })
}

/// A ring on the water: a soft band near the edge and a faint wake inside it.
pub fn ring_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(64, 64, |u, v| {
        let r = ((u * 2.0 - 1.0).powi(2) + (v * 2.0 - 1.0).powi(2)).sqrt();
        let band = (-((r - 0.86) / 0.08).powi(2)).exp();
        let inner = (-((r - 0.62) / 0.08).powi(2)).exp() * 0.25;
        (band + inner) * (1.0 - smoothstep(0.95, 1.0, r))
    })
}

/// A drop: a small bright dot.
pub fn drop_texture() -> mao_formats::texture::Texture {
    crate::storms::texture(16, 16, |u, v| {
        let r = ((u * 2.0 - 1.0).powi(2) + (v * 2.0 - 1.0).powi(2)).sqrt();
        (1.0 - smoothstep(0.3, 1.0, r)).powf(1.3)
    })
}

/// The sheets, by id.
pub fn sheets() -> [(u16, mao_formats::texture::Texture); 3] {
    [(PRINT_SHEET, print_texture()), (RING_SHEET, ring_texture()), (DROP_SHEET, drop_texture())]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn flat(_: f32, _: f32) -> Option<f32> {
        Some(10.0)
    }

    fn dry(_: [f32; 3]) -> Option<f32> {
        None
    }

    fn pond(p: [f32; 3]) -> Option<f32> {
        (p[0] > 100.0).then_some(10.4)
    }

    fn input<'a>(ground: &'a dyn Fn(f32, f32) -> Option<f32>, water: &'a dyn Fn([f32; 3]) -> Option<f32>) -> Input<'a> {
        Input { on: true, eye: Vec3::new(50.0, 40.0, 12.0), forward: Vec3::Y, light: 1.0, wet: 0.0, ground, water, snow: &[] }
    }

    /// Walks `who` from x 50 to `to` along y 50 at 1.5 m/s, at height `z`.
    fn walk(f: &mut Footprints, input: &Input, to: f32, z: f32) {
        let mut x = 50.0;
        while x < to {
            x += 1.5 / 60.0;
            f.step(&[Foot { who: 7, at: [x, 50.0, z], height: 1.8 }], input, 1.0 / 60.0);
        }
    }

    /// On the open ground a walker leaves a print every stride, left and right of its way in turn, lying on the ground;
    /// they fade and are gone after their life.
    #[test]
    fn a_walk_leaves_prints_every_stride_that_fade() {
        let mut f = Footprints::default();
        let i = input(&flat, &dry);
        walk(&mut f, &i, 60.0, 10.0);
        let (prints, rings, drops) = f.counts();
        assert!((12..=14).contains(&prints), "{prints}");
        assert_eq!((rings, drops), (0, 0));
        let sides: Vec<f32> = f.prints.iter().map(|p| (p.corners[0].y + p.corners[2].y) * 0.5 - 50.0).collect();
        assert!(sides.windows(2).all(|w| w[0] * w[1] < 0.0), "{sides:?}");
        assert!(f.prints.iter().all(|p| p.corners.iter().all(|c| (c.z - 10.05).abs() < 1.0e-4)));
        assert!(!f.shells(&i).is_empty());
        // (a frame counts for a quarter of a second at most)
        for _ in 0..(PRINT_LIFE as usize * 4 + 4) {
            f.step(&[], &i, 0.25);
        }
        assert!(!f.active());
    }

    /// Standing on something over the ground (a bridge, a roof), or with the setting off, nothing is left.
    #[test]
    fn no_prints_off_the_ground_or_when_off() {
        let mut f = Footprints::default();
        let i = input(&flat, &dry);
        walk(&mut f, &i, 60.0, 12.0);
        assert_eq!(f.counts().0, 0);
        let mut off = input(&flat, &dry);
        off.on = false;
        walk(&mut f, &off, 60.0, 10.0);
        assert!(!f.active());
    }

    /// Wading, each stride splashes: a ring on the surface and drops that fall back into it; no prints under the water.
    /// Swimming (deeper than wading), a wake of rings without spray at a slow pace; under the surface, nothing.
    #[test]
    fn wading_splashes_and_swimming_leaves_a_wake() {
        let mut f = Footprints::default();
        let mut i = input(&flat, &pond);
        i.eye = Vec3::new(103.0, 40.0, 12.0);
        let mut x = 101.0;
        let mut most = 0;
        while x < 106.0 {
            x += 1.5 / 60.0;
            f.step(&[Foot { who: 7, at: [x, 50.0, 10.0], height: 1.8 }], &i, 1.0 / 60.0);
            most = most.max(f.counts().2);
        }
        let (prints, rings, _) = f.counts();
        assert_eq!(prints, 0);
        assert!(rings >= 1 && most >= 10, "{rings} {most}");
        assert!(f.drops.iter().all(|d| d.at.z > d.floor || d.velocity.z > 0.0));
        let mut swim = Footprints::default();
        let mut x = 101.0;
        while x < 106.0 {
            x += 1.5 / 60.0;
            swim.step(&[Foot { who: 7, at: [x, 50.0, 8.0], height: 1.8 }], &i, 1.0 / 60.0);
        }
        let (prints, rings, drops) = swim.counts();
        assert_eq!((prints, drops), (0, 0));
        assert!(rings >= 1, "{rings}");
        assert!(swim.rings.iter().all(|r| (r.at.z - 10.42).abs() < 1.0e-4 && r.spread > RING_SPREAD));
        let mut under = Footprints::default();
        let mut x = 101.0;
        while x < 106.0 {
            x += 1.5 / 60.0;
            under.step(&[Foot { who: 7, at: [x, 50.0, 6.0], height: 1.8 }], &i, 1.0 / 60.0);
        }
        assert!(!under.active());
    }

    /// A fast swimmer throws up a little spray with each stroke.
    #[test]
    fn a_fast_swimmer_splashes() {
        let mut f = Footprints::default();
        let mut i = input(&flat, &pond);
        i.eye = Vec3::new(103.0, 40.0, 12.0);
        let mut x = 101.0;
        let mut most = 0;
        while x < 106.0 {
            x += 5.0 / 60.0;
            f.step(&[Foot { who: 7, at: [x, 50.0, 8.0], height: 1.8 }], &i, 1.0 / 60.0);
            most = most.max(f.counts().2);
        }
        assert!(most >= 4, "{most}");
    }

    /// A swimmer as the game holds one, its place at the surface less 0.01 over deep water (the bed 3.4 m down), leaves a
    /// wake of stroke rings; a wader standing on a shallow bed with the water at its ankles splashes as a wader.
    #[test]
    fn a_swimmer_at_the_surface_leaves_a_wake() {
        fn deep_bed(_: f32, _: f32) -> Option<f32> {
            Some(7.0)
        }
        let mut f = Footprints::default();
        let mut i = input(&deep_bed, &pond);
        i.eye = Vec3::new(103.0, 40.0, 12.0);
        let mut x = 101.0;
        while x < 106.0 {
            x += 1.5 / 60.0;
            f.step(&[Foot { who: 7, at: [x, 50.0, 10.39], height: 1.8 }], &i, 1.0 / 60.0);
        }
        let (prints, rings, _) = f.counts();
        assert_eq!(prints, 0);
        assert!(rings >= 3, "{rings}");
        assert!(f.rings.iter().all(|r| (r.at.z - 10.42).abs() < 1.0e-4 && r.spread > RING_SPREAD));
        fn shallow_bed(_: f32, _: f32) -> Option<f32> {
            Some(10.3)
        }
        let mut wade = Footprints::default();
        let mut i = input(&shallow_bed, &pond);
        i.eye = Vec3::new(103.0, 40.0, 12.0);
        let mut x = 101.0;
        while x < 106.0 {
            x += 1.5 / 60.0;
            wade.step(&[Foot { who: 7, at: [x, 50.0, 10.3], height: 1.8 }], &i, 1.0 / 60.0);
        }
        assert!(wade.counts().1 >= 1);
        assert!(wade.rings.iter().all(|r| (r.spread - RING_SPREAD).abs() < 1.0e-4), "a wader's rings are a wader's");
    }

    /// In a snowy place prints are left on what the feet stand on (the snow's meshes over the heightmap), flat at the
    /// feet, in the snow's shade.
    #[test]
    fn in_the_snow_prints_lie_on_the_meshes() {
        let mut f = Footprints::default();
        let spots = [[52.0, 52.0], [60.0, 45.0], [40.0, 60.0]];
        let mut i = input(&flat, &dry);
        i.snow = &spots;
        walk(&mut f, &i, 60.0, 14.0);
        assert!(f.counts().0 >= 12, "{:?}", f.counts());
        assert!(f.prints.iter().all(|p| p.snow && p.corners.iter().all(|c| (c.z - 14.04).abs() < 1.0e-4)));
    }

    /// A teleport (a long jump in one frame) leaves no trail of prints along the way.
    #[test]
    fn a_teleport_leaves_no_trail() {
        let mut f = Footprints::default();
        let i = input(&flat, &dry);
        f.step(&[Foot { who: 1, at: [50.0, 50.0, 10.0], height: 1.8 }], &i, 1.0 / 60.0);
        f.step(&[Foot { who: 1, at: [70.0, 50.0, 10.0], height: 1.8 }], &i, 1.0 / 60.0);
        assert_eq!(f.counts().0, 0);
    }
}
