//! The client's own breath in the cold (the "Modern" breath setting, `Settings::modern_breath`): where it is cold, the
//! characters' breath shows as small puffs of vapour leaving their mouths every few seconds, quicker when they run, drifting
//! off on the wind and fading. The original shows no breath.
//!
//! The cold is not in the game's data as such: the weather's entry 8, which picks rain or snow, is no temperature (Penumbra
//! Forest's runs from 249 to 490, most playfields' is 0). It is read from the scenery instead: the statels whose mesh's
//! name has a word of snow or ice in it (`shadow_mountain_penumbra_brinknew_gap_icebaby`, `adonis_remapped_iceberg_cake04`,
//! `penumbra_snow-skavvel2tall`), of which Penumbra's playfields have hundreds and the rest a few or none
//! ([`cold_spots`]), counted round the eye; and from the snow falling (`storms::Weather::snow`).
//!
//! The puffs are sprites of steam (`mao_render::Puff`), drawn by the modern smoke and steam (`vapour.wgsl`) as soft lit
//! puffs, or as plain soft dots when that is set to the original's look. Positions are the renderer's (world, Z up).

use mao_render::glam::Vec3;
use mao_render::Particle;

/// How far round the eye the snowy statels are counted (metres, across the ground), and how many make it cold: none
/// below the first, the full cold from the second.
const COLD_REACH: f32 = 160.0;
const COLD_COUNT: (f32, f32) = (3.0, 14.0);
/// How many seconds the cold takes to come and go (so a step past the edge of a snow field does not switch it).
const COLD_EASE: f32 = 3.0;
/// The characters that breathe: within this far of the eye, at most this many, the nearest.
const BREATHERS_REACH: f32 = 30.0;
const BREATHERS: usize = 16;
/// A breath: the seconds between two at rest and at a run, how long the breathing out lasts, and the puffs a second.
const AT_REST: (f32, f32) = (3.4, 4.6);
const RUNNING: (f32, f32) = (1.5, 2.1);
const RUN_SPEED: f32 = 3.0;
const BREATH_OUT: f32 = 0.75;
const PUFFS_A_SECOND: f32 = 34.0;
/// A puff's life in seconds (least and most), its size at the mouth and at the end of its life (metres across).
const LIFE: (f32, f32) = (1.1, 1.9);
const SIZE: (f32, f32) = (0.05, 0.42);
/// How far in front of the head's attractor the mouth is, and how far under it (metres).
const MOUTH: (f32, f32) = (0.13, 0.06);
/// The most puffs at once (a crowd in the snow).
const MOST_PUFFS: usize = 1200;

/// A small hash of a number and a channel to 0..1.
fn hash(n: u32, k: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b1) ^ k.wrapping_mul(0x85eb_ca77);
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    x = x.wrapping_mul(0x297a_2d39);
    x ^= x >> 15;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Whether a mesh's file name speaks of snow or ice: a word of it (split at anything but a letter) is one of the cold
/// words. `gib_skull_ice` (an ice spell's remains) and `xmas_ice_lights` count too, but they stand alone, below the count
/// that makes a place cold.
pub fn is_cold_name(name: &str) -> bool {
    const WORDS: [&str; 12] = ["snow", "snowy", "snowwy", "ice", "iceberg", "icebaby", "icepillar", "icicle", "glacier", "frozen", "frost", "winter"];
    let lower = name.to_ascii_lowercase();
    lower.split(|c: char| !c.is_ascii_alphabetic()).any(|w| WORDS.contains(&w))
}

/// The playfields' snowy statels (world x and y), by playfield, and the last one read.
static SPOTS: std::sync::Mutex<Option<(u32, std::sync::Arc<Vec<[f32; 2]>>)>> = std::sync::Mutex::new(None);

/// Reads a playfield's snowy statels (where each stands, world x and y) and keeps them as the playfield's for
/// [`cold_spots`]; called where its area is loaded.
pub fn note_playfield(game: &str, db: &mao_formats::resource::ResourceDatabase, playfield: u32) {
    let spots = read_spots(game, db, playfield);
    if !spots.is_empty() {
        eprintln!("playfield {playfield}: {} statels of snow or ice", spots.len());
    }
    *SPOTS.lock().unwrap_or_else(|e| e.into_inner()) = Some((playfield, std::sync::Arc::new(spots)));
}

fn read_spots(game: &str, db: &mao_formats::resource::ResourceDatabase, playfield: u32) -> Vec<[f32; 2]> {
    let Some(statels) = crate::placed_statels(game, db, playfield) else { return Vec::new() };
    let cold: std::collections::HashSet<u32> = db
        .get(mao_formats::resource::Id { kind: 0xf424a, instance: 1 })
        .ok()
        .flatten()
        .and_then(|o| mao_formats::instances::Instances::parse(&o).ok())
        .map(|index| index.iter().filter(|&(kind, name, _)| kind == 0xf6951 && is_cold_name(name)).map(|(_, _, instance)| instance).collect())
        .unwrap_or_default();
    // (the statels' places are the server's, Y up)
    statels.iter().filter(|s| cold.contains(&s.mesh)).map(|s| [s.position[0], s.position[2]]).collect()
}

/// The snowy statels of the playfield last loaded (none before one is).
pub fn cold_spots() -> std::sync::Arc<Vec<[f32; 2]>> {
    SPOTS.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map_or_else(Default::default, |(_, s)| s.clone())
}

/// How cold it is round `at` (0 to 1) by the snowy statels within [`COLD_REACH`] across the ground, and the snow falling
/// (`snow`, the storm's 0 to 1).
pub fn coldness(spots: &[[f32; 2]], at: Vec3, snow: f32) -> f32 {
    let reach = COLD_REACH * COLD_REACH;
    let near = spots.iter().filter(|s| (s[0] - at.x).powi(2) + (s[1] - at.y).powi(2) < reach).count() as f32;
    smoothstep(COLD_COUNT.0, COLD_COUNT.1, near).max(smoothstep(0.05, 0.35, snow))
}

/// A character that may breathe this frame: who (to keep its rhythm), its mouth (world, Z up), the way it faces (across
/// the ground) and how fast it goes (metres a second).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Head {
    pub who: u32,
    pub mouth: Vec3,
    pub facing: Vec3,
    pub speed: f32,
}

impl Head {
    /// A head from the body's head attractor (its place, world Z up) and the body's placement (row-vector, the server's
    /// frame, Y up: the body faces along its third row, as the entities' markers' noses do).
    pub fn of(who: u32, head: Vec3, place: &[f32; 16], speed: f32) -> Head {
        let facing = Vec3::new(place[8], place[10], 0.0).normalize_or(Vec3::X);
        Head { who, mouth: head + facing * MOUTH.0 - Vec3::Z * MOUTH.1, facing, speed }
    }
}

struct Lungs {
    /// Seconds to the next breath out, and how long into the one under way (negative: none under way).
    next: f32,
    out: f32,
    breaths: u32,
    /// The puffs owed this breath (a fraction carried from frame to frame).
    owed: f32,
    seen: bool,
    /// Where the mouth was last frame, and how fast it has gone (eased): a character's speed when its [`Head`] gives none.
    last: Vec3,
    speed: f32,
}

struct Wisp {
    at: Vec3,
    velocity: Vec3,
    age: f32,
    life: f32,
    seed: u32,
    /// How thick it left the mouth (the cold then, and a breath's own strength).
    strength: f32,
}

/// The breath's state: each breathing character's rhythm, the puffs in the air, and how cold it is now.
#[derive(Default)]
pub struct Breath {
    lungs: std::collections::HashMap<u32, Lungs>,
    wisps: Vec<Wisp>,
    cold: f32,
    puffs: u32,
}

/// What a frame of the breath needs.
pub struct Input<'a> {
    /// Whether it shows at all: the setting, outdoors, the eye out of the water.
    pub on: bool,
    pub eye: Vec3,
    pub heads: &'a [Head],
    /// How cold it is where the eye is ([`coldness`]).
    pub cold: f32,
    /// The wind across the ground (metres a second, world x and y).
    pub wind: [f32; 2],
    /// The day's light, 0 to 1.
    pub light: f32,
}

impl Breath {
    /// Whether there is anything to draw or to keep (puffs in the air, or the cold not yet gone).
    pub fn active(&self) -> bool {
        !self.wisps.is_empty() || self.cold > 0.001
    }

    /// A frame of `dt` seconds: the cold eases towards the place's, the characters breathe, the puffs drift and fade.
    pub fn step(&mut self, dt: f32, input: &Input) {
        let dt = dt.clamp(0.0, 0.25);
        let wanted = if input.on { input.cold.clamp(0.0, 1.0) } else { 0.0 };
        let ease = (dt / COLD_EASE).min(1.0);
        self.cold += (wanted - self.cold) * ease;
        if !input.on {
            self.cold = 0.0;
        }
        // (the puffs: slowed from the breath's push, rising a little as warm air does, carried by the wind)
        let wind = Vec3::new(input.wind[0], input.wind[1], 0.0) * 0.35;
        for w in &mut self.wisps {
            w.age += dt;
            let drag = (-1.5 * dt).exp();
            w.velocity = w.velocity * drag + (wind + Vec3::Z * 0.10) * (1.0 - drag);
            w.at += w.velocity * dt;
        }
        self.wisps.retain(|w| w.age < w.life);
        // (the breathers: the nearest to the eye)
        let mut heads: Vec<&Head> = input.heads.iter().filter(|h| (h.mouth - input.eye).length() < BREATHERS_REACH).collect();
        heads.sort_by(|a, b| (a.mouth - input.eye).length_squared().total_cmp(&(b.mouth - input.eye).length_squared()));
        heads.truncate(BREATHERS);
        for l in self.lungs.values_mut() {
            l.seen = false;
        }
        let cold = self.cold;
        for h in heads {
            let lungs = self.lungs.entry(h.who).or_insert_with(|| Lungs { next: hash(h.who, 7) * AT_REST.1, out: -1.0, breaths: 0, owed: 0.0, seen: true, last: h.mouth, speed: 0.0 });
            lungs.seen = true;
            if dt > 0.0 {
                // (a jump of more than a few metres is a teleport or a new place, not a run)
                let moved = ((h.mouth - lungs.last) * Vec3::new(1.0, 1.0, 0.0)).length();
                let now = if moved < 3.0 { moved / dt } else { 0.0 };
                lungs.speed += (now - lungs.speed) * (dt / 0.4).min(1.0);
            }
            lungs.last = h.mouth;
            let speed = h.speed.max(lungs.speed);
            let running = smoothstep(RUN_SPEED * 0.5, RUN_SPEED, speed);
            lungs.next -= dt;
            if lungs.next <= 0.0 {
                lungs.breaths = lungs.breaths.wrapping_add(1);
                let seed = h.who.wrapping_mul(977).wrapping_add(lungs.breaths);
                let rest = AT_REST.0 + (AT_REST.1 - AT_REST.0) * hash(seed, 1);
                let run = RUNNING.0 + (RUNNING.1 - RUNNING.0) * hash(seed, 1);
                lungs.next += rest + (run - rest) * running;
                lungs.out = 0.0;
                lungs.owed = 0.0;
            }
            if lungs.out < 0.0 || cold <= 0.01 {
                continue;
            }
            let last = lungs.out;
            lungs.out += dt;
            let length = BREATH_OUT * (1.0 - 0.35 * running);
            if lungs.out >= length {
                lungs.out = -1.0;
            }
            // (thickest in the middle of the breath)
            let middle = ((last + dt * 0.5) / length).clamp(0.0, 1.0);
            let swell = (middle * std::f32::consts::PI).sin();
            lungs.owed += PUFFS_A_SECOND * dt;
            while lungs.owed >= 1.0 && self.wisps.len() < MOST_PUFFS {
                lungs.owed -= 1.0;
                self.puffs = self.puffs.wrapping_add(1);
                let seed = self.puffs;
                let spread = Vec3::new(hash(seed, 2) - 0.5, hash(seed, 3) - 0.5, hash(seed, 4) - 0.5) * 0.45;
                // (out of the mouth forward and a little down, harder at a run; the runner's own way added)
                let push = 1.0 + 0.6 * running + 0.6 * hash(seed, 5);
                let velocity = (h.facing + Vec3::new(0.0, 0.0, -0.25) + spread).normalize_or(h.facing) * push + h.facing * speed.min(8.0) * 0.6;
                let life = LIFE.0 + (LIFE.1 - LIFE.0) * hash(seed, 6);
                let strength = cold * (0.55 + 0.45 * swell) * (0.8 + 0.4 * hash(seed, 8));
                self.wisps.push(Wisp { at: h.mouth, velocity, age: 0.0, life: life * (1.0 - 0.3 * running), seed, strength });
            }
        }
        self.lungs.retain(|_, l| l.seen);
        if self.wisps.is_empty() && !input.on {
            self.lungs.clear();
        }

    }

    /// The puffs as sprites of vapour: growing as they spread, thinning as they go. Their colour is taken as already lit
    /// (the modern vapour only shades across a puff, `vapour.wgsl`), so it is dimmed by the day's light `light` (0 to 1):
    /// by night a breath is a faint grey, not a glowing white.
    pub fn particles(&self, light: f32, out: &mut Vec<Particle>) {
        let lit = 0.16 + 0.84 * light.clamp(0.0, 1.0);
        for w in &self.wisps {
            let t = (w.age / w.life).clamp(0.0, 1.0);
            let size = SIZE.0 + (SIZE.1 - SIZE.0) * (1.0 - (1.0 - t).powi(2));
            let fade = smoothstep(0.0, 0.08, t) * (1.0 - smoothstep(0.3, 1.0, t));
            let alpha = 0.15 * w.strength * fade;
            if alpha <= 0.002 {
                continue;
            }
            let colour = [0.93 * lit, 0.95 * lit, 0.98 * lit, alpha];
            out.push(Particle { blended: true, puff: Some(mao_render::Puff { steam: false, age: t, seed: hash(w.seed, 9) }), ..Particle::dot(w.at.to_array(), size, colour) });
        }
    }

    /// How many puffs are in the air.
    pub fn puff_count(&self) -> usize {
        self.wisps.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cold_words_are_whole_words() {
        for cold in ["shadow_mountain_penumbra_brinknew_gap_icebaby.abiff", "adonis_remapped_iceberg_cake04.abiff", "penumbra_snow-skavvel2tall.abiff", "acg_4m_shape_top_snowwy.abiff", "shadow_ice_pillar2.abiff"] {
            assert!(is_cold_name(cold), "{cold}");
        }
        // (the words inside other words do not count: "police", "office", "service", "slice")
        for warm in ["police_car.abiff", "office_desk.abiff", "service_terminal.abiff", "bread_slice.abiff", "snowboard_poster.abiff"] {
            assert!(!is_cold_name(warm), "{warm}");
        }
    }

    #[test]
    fn coldness_needs_many_snowy_statels_or_snow() {
        let at = Vec3::new(100.0, 100.0, 0.0);
        let few: Vec<[f32; 2]> = vec![[100.0, 100.0]; 2];
        let many: Vec<[f32; 2]> = (0..30).map(|i| [100.0 + i as f32, 90.0]).collect();
        let far: Vec<[f32; 2]> = vec![[900.0, 900.0]; 50];
        assert_eq!(coldness(&few, at, 0.0), 0.0);
        assert_eq!(coldness(&far, at, 0.0), 0.0);
        assert!(coldness(&many, at, 0.0) > 0.99);
        assert!(coldness(&[], at, 1.0) > 0.99);
    }

    #[test]
    fn a_head_faces_along_its_body_and_breathes_out_in_front() {
        // (a body turned to face world +y: its third row along the server's z, which is the world's y)
        let place = [0.0, 0.0, -1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 0.0, 5.0, 1.0];
        let head = Head::of(1, Vec3::new(5.0, 5.0, 1.7), &place, 0.0);
        assert!((head.facing - Vec3::Y).length() < 1e-5, "{:?}", head.facing);
        assert!(head.mouth.y > 5.0 && head.mouth.z < 1.7);
        let mut breath = Breath::default();
        let heads = [head];
        let input = Input { on: true, eye: Vec3::new(5.0, 1.0, 2.5), heads: &heads, cold: 1.0, wind: [0.0, 0.0], light: 1.0 };
        // (until a breath is well out: one comes within the slowest rest between two)
        for _ in 0..(6 * 60) {
            breath.step(1.0 / 60.0, &input);
            if breath.puff_count() > 15 {
                break;
            }
        }
        assert!(breath.puff_count() > 15, "no breath in six seconds");
        // (the puffs went out in front of the face)
        let mean = breath.wisps.iter().fold(Vec3::ZERO, |m, w| m + w.at) / breath.wisps.len() as f32;
        assert!(mean.y > head.mouth.y, "{mean:?}");
        let mut sprites = Vec::new();
        breath.particles(1.0, &mut sprites);
        assert!(sprites.iter().all(|p| p.blended && p.puff.is_some()));
    }

    #[test]
    fn no_breath_where_it_is_warm_and_it_stops_when_turned_off() {
        let head = Head { who: 3, mouth: Vec3::new(0.0, 0.0, 1.6), facing: Vec3::X, speed: 0.0 };
        let heads = [head];
        let mut breath = Breath::default();
        let warm = Input { on: true, eye: Vec3::new(-3.0, 0.0, 2.0), heads: &heads, cold: 0.0, wind: [0.0, 0.0], light: 1.0 };
        for _ in 0..600 {
            breath.step(1.0 / 60.0, &warm);
        }
        assert_eq!(breath.puff_count(), 0);
        let off = Input { on: false, cold: 1.0, ..warm };
        for _ in 0..600 {
            breath.step(1.0 / 60.0, &off);
        }
        assert_eq!(breath.puff_count(), 0);
        assert!(!breath.active());
    }

    #[test]
    fn running_breathes_quicker() {
        let count = |speed: f32| {
            let heads = [Head { who: 9, mouth: Vec3::new(0.0, 0.0, 1.6), facing: Vec3::X, speed }];
            let input = Input { on: true, eye: Vec3::new(-3.0, 0.0, 2.0), heads: &heads, cold: 1.0, wind: [0.0, 0.0], light: 1.0 };
            let mut breath = Breath::default();
            for _ in 0..(3 * 60) {
                breath.step(1.0 / 60.0, &input);
            }
            let start = breath.lungs[&9].breaths;
            for _ in 0..(20 * 60) {
                breath.step(1.0 / 60.0, &input);
            }
            breath.lungs[&9].breaths - start
        };
        let (rest, run) = (count(0.0), count(6.0));
        assert!(run > rest + 3, "at rest {rest}, running {run}");
    }
}
