//! Blades of light: what a melee energy weapon shows. This client's own drawing (the user, 2026-12-22: "Build out the
//! melee energy"), in three parts:
//!
//! * **The blade in the hand** ([`Blade::glow`]). Some held meshes ask for the original's light sabre: a connector
//!   named `eff_lightsabre` with up to five hex bytes after it (DisplaySystem FUN_1006d49a's table,
//!   `mao_formats::attractors`: effect 90000, a colour, and a length that is the last byte over 255 times 4), or
//!   `eff_universal90000`. The swords of Dawn and Dusk, the Kyr'Ozch rapier, light sabre and energy knives are hilts
//!   alone: their blade is that effect (`guns` with `MAO_GUNS_BLADES` lists the meshes). The blade runs from the
//!   connector along its −z, as a chimney's smoke leaves its connector: the alien crossbow's two connectors point at
//!   each other across the bow, its string. How the original draws effect 90000 (kind 5000, a template of four words)
//!   was not read: the look is this client's ([`sabres`]). Every other melee energy weapon (skill 104 at 51 percent or
//!   more of its attack, as Gamecode FUN_1009cb07 counts a weapon's kind: [`tint`]) glows over its mesh in its damage
//!   type's colour ([`held`]).
//! * **The swing's arc** ([`Trail`]): while its body swings an attack ([`SWING`]), a blade that moves fast leaves a
//!   ribbon of its colour behind it for a sixth of a second. It goes by the blade's speed in the body's own frame, so
//!   neither a step nor a turn makes one. (A run's arm moves the tip of a long blade at 5 to 8 m/s, a swing's at 7
//!   to 17: the speed alone does not tell them apart, so the arc is the swing's alone.)
//! * **The hit's spark** ([`Struck`], [`Spark`]): at the attack's note, where the hit is heard, a melee energy weapon's
//!   hit flashes on the target's side toward the blade, with a cut across it and sparks thrown back.
//!
//! The network thread puts each held blade among the posed body's frames ([`frame`]), where the viewer reads it back
//! each frame ([`blades`]). The original's switches hide the parts: the environment's effects the glow (the meshes'
//! connector effects are its), the tracers the arc and the spark.

use crate::gunfire::{add, chance, cross, facing, length, sub, times, End, Outcome};
use mao_formats::model::Matrix;
use mao_render::{Particle, Shell, ShellVertex};

/// The original's light sabre effect, which a mesh's `eff_lightsabre...` connector names.
pub const SABRE: i32 = 90000;
/// A light sabre whose connector names no length or no colour (`eff_universal90000`, a plain `eff_lightsabre`): this
/// client's length for a held one, and the red the template's own words give (1, 0, 0).
const SABRE_LENGTH: f32 = 0.9;
const SABRE_COLOUR: [u8; 3] = [255, 0, 0];
/// The half width of a light sabre's bright core, in metres.
const SABRE_WIDE: f32 = 0.03;
/// A blade shorter than this is a point of light (the alien hammers' three centimetres).
const POINT: f32 = 0.06;
/// A held mesh that stands this far out of the hand is a blade; a smaller one (a crystal, a tazer) glows all round.
const LEAST_BLADE: f32 = 0.3;

/// How a blade is drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Look {
    pub colour: [u8; 3],
    /// A blade of light alone, the mesh's own light sabre: a bright core in a halo. Else a glow laid over the mesh.
    pub light: bool,
    /// How strong a light sabre's halo is: its name's fourth byte.
    pub halo: u8,
}

/// A blade as a held mesh has it, in the mesh's own frame (the hand's): where it starts, how far it runs, and how wide
/// it is (a blade's half width; with no reach, the radius of a round glow).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Shape {
    pub base: [f32; 3],
    pub reach: [f32; 3],
    pub wide: f32,
    pub look: Look,
}

/// The light sabres a mesh asks for: one for each connector that names effect 90000 (`mao_formats::attractors`), from
/// the connector along its −z, as long and of the colour its name says.
pub fn sabres(connectors: &[(String, Matrix)]) -> Vec<Shape> {
    connectors
        .iter()
        .filter_map(|(name, m)| {
            let effect = mao_formats::attractors::effect_of(name.trim())?;
            let z = [m[8], m[9], m[10]];
            if effect.id != SABRE || !m.iter().all(|x| x.is_finite()) || length(z) < 1e-6 {
                return None;
            }
            let long = effect.radius.filter(|r| r.is_finite() && *r > 0.0).unwrap_or(SABRE_LENGTH);
            let byte = |x: f32| (x.clamp(0.0, 1.0) * 255.0).round() as u8;
            let (colour, halo) = effect.colour.map_or((SABRE_COLOUR, 0x88), |c| ([byte(c[0]), byte(c[1]), byte(c[2])], byte(c[3])));
            Some(Shape { base: [m[12], m[13], m[14]], reach: times(z, -long), wide: SABRE_WIDE, look: Look { colour, light: true, halo } })
        })
        .collect()
}

/// The glow of a melee energy weapon whose mesh asks for no light sabre, from the mesh's vertices in the hand's frame:
/// the game's thirty such meshes all stand along +y out of the hand. One that stands [`LEAST_BLADE`] out is a blade,
/// glowing from a fifth of the way up (past the grip) to its end, along the line through the middle of its vertices
/// there and at its end (an E-Blade leans seven degrees in its hand); a smaller thing (a crystal, a tazer, a shield)
/// glows all round.
pub fn held(points: &[[f32; 3]], colour: [u8; 3]) -> Option<Shape> {
    let points: Vec<[f32; 3]> = points.iter().copied().filter(|p| p.iter().all(|x| x.is_finite())).collect();
    let first = *points.first()?;
    let (lo, hi) = points.iter().fold((first, first), |(lo, hi), p| ([0, 1, 2].map(|k| lo[k].min(p[k])), [0, 1, 2].map(|k| hi[k].max(p[k]))));
    let look = Look { colour, light: false, halo: 0 };
    let centre = [0, 1, 2].map(|k| (lo[k] + hi[k]) * 0.5);
    if hi[1] < LEAST_BLADE {
        return Some(Shape { base: centre, reach: [0.0; 3], wide: (length(sub(hi, lo)) * 0.5).clamp(0.06, 0.4), look });
    }
    // (the middle of the vertices between two heights, at the height `y`)
    let middle = |from: f32, to: f32, y: f32| {
        let inside: Vec<&[f32; 3]> = points.iter().filter(|p| p[1] >= from && p[1] <= to).collect();
        let n = inside.len().max(1) as f32;
        if inside.is_empty() { [centre[0], y, centre[2]] } else { [inside.iter().map(|p| p[0]).sum::<f32>() / n, y, inside.iter().map(|p| p[2]).sum::<f32>() / n] }
    };
    let base = middle(hi[1] * 0.1, hi[1] * 0.3, hi[1] * 0.2);
    let reach = sub(middle(hi[1] * 0.9, hi[1], hi[1]), base);
    // (as wide as its vertices stand off that line, half as much again)
    let along = times(reach, 1.0 / length(reach));
    let off: Vec<f32> = points.iter().filter(|p| p[1] >= base[1]).map(|p| sub(*p, base)).map(|r| length(sub(r, times(along, r[0] * along[0] + r[1] * along[1] + r[2] * along[2])))).collect();
    let wide = (off.iter().sum::<f32>() / off.len().max(1) as f32 * 1.5).clamp(0.04, 0.12);
    Some(Shape { base, reach, wide, look })
}

/// A melee energy weapon's colour, by its damage type (stat 436): 92 energy blue, 95 cold a paler blue, 94 radiation
/// yellow-green, 93 chemical green, 96 poison violet, 97 fire orange, 90 projectile a warm white, 91 melee and anything
/// else a cool white.
pub fn colour_of(stat_436: i64) -> [u8; 3] {
    match stat_436 {
        92 => [110, 180, 255],
        95 => [170, 225, 255],
        94 => [190, 255, 80],
        93 => [90, 230, 70],
        96 => [165, 90, 240],
        97 => [255, 140, 50],
        90 => [255, 225, 160],
        _ => [215, 215, 235],
    }
}

/// The colour of a weapon's blade when its template is a melee energy weapon's: Melee Energy (skill 104) at 51 percent
/// or more among the skills it attacks with (list 12), the share at which Gamecode FUN_1009cb07 gives a weapon the
/// kind's bits (`mao_formats::item::weapon_flags`, 0x4002). The game has 244.
pub fn tint(template: &[u8]) -> Option<[u8; 3]> {
    let energy = mao_formats::item::skill_lists(template).iter().any(|(list, skills)| *list == 12 && skills.iter().any(|&(skill, share)| skill == 0x68 && share >= 0x33));
    energy.then(|| colour_of(mao_formats::item::Item::parse(template).and_then(|i| i.stat(436)).map_or(0, |d| d as i32 as i64)))
}

/// How long after an attack's swing began its body counts as swinging, in seconds: the swings' animations run a
/// second or so.
pub const SWING: f32 = 1.5;

/// A shape as a frame among a posed body's (the hand's frame times the body's follows, as for its attractors): the
/// name says which hand, which blade of the mesh, its look and whether the body is `swinging` an attack; the matrix
/// has the blade's start as its place, its reach as its z row and its width as the length of its x row, so that the
/// body's scale and turn carry them.
pub fn frame(shape: &Shape, left: bool, index: usize, swinging: bool) -> (String, Matrix) {
    let c = shape.look.colour;
    let name = format!("(blade {}{index} {:02x}{:02x}{:02x} {:02x} {} {})", if left { 'l' } else { 'r' }, c[0], c[1], c[2], shape.look.halo, if shape.look.light { 'L' } else { 'G' }, if swinging { 'S' } else { '-' });
    let mut m = [0.0; 16];
    (m[0], m[5], m[15]) = (shape.wide, 1.0, 1.0);
    (m[8], m[9], m[10]) = (shape.reach[0], shape.reach[1], shape.reach[2]);
    (m[12], m[13], m[14]) = (shape.base[0], shape.base[1], shape.base[2]);
    (name, m)
}

/// A blade where it is now (world, Z up).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Blade {
    pub left: bool,
    pub index: u8,
    pub base: [f32; 3],
    pub tip: [f32; 3],
    pub wide: f32,
    pub look: Look,
    /// Whether its body is swinging an attack.
    pub swinging: bool,
}

/// A body's frame read back as a blade ([`frame`]; the frames are the server's, Y up); none for any other frame.
pub fn read(name: &str, m: &Matrix) -> Option<Blade> {
    let mut words = name.strip_prefix("(blade ")?.strip_suffix(')')?.split(' ');
    let place = words.next()?;
    let left = match place.as_bytes().first()? {
        b'l' => true,
        b'r' => false,
        _ => return None,
    };
    let index = place.get(1..)?.parse().ok()?;
    let colour = u32::from_str_radix(words.next()?, 16).ok()?;
    let halo = u8::from_str_radix(words.next()?, 16).ok()?;
    let light = match words.next()? {
        "L" => true,
        "G" => false,
        _ => return None,
    };
    let swinging = match words.next()? {
        "S" => true,
        "-" => false,
        _ => return None,
    };
    if words.next().is_some() || !m.iter().all(|x| x.is_finite()) {
        return None;
    }
    let world = |v: [f32; 3]| [v[0], v[2], v[1]];
    let base = world([m[12], m[13], m[14]]);
    let look = Look { colour: [(colour >> 16) as u8, (colour >> 8) as u8, colour as u8], light, halo };
    Some(Blade { left, index, base, tip: add(base, world([m[8], m[9], m[10]])), wide: length([m[0], m[1], m[2]]), look, swinging })
}

/// The blades among a posed body's frames.
pub fn blades(frames: &[(String, Matrix)]) -> Vec<Blade> {
    frames.iter().filter_map(|(name, m)| read(name, m)).collect()
}

fn rgb(colour: [u8; 3]) -> [f32; 3] {
    colour.map(|c| c as f32 / 255.0)
}

/// A bar of light from `from` to `to`, `wide` to each side: soft dots drawn out along it, each reaching half over the
/// next two, so that it is even along its length (within a twentieth) and soft at its sides and its ends. (The sprite
/// sheets' beams are bright at one end and thin at the other: a blade of them is a spike.)
fn bar(from: [f32; 3], to: [f32; 3], wide: f32, colour: [f32; 4]) -> impl Iterator<Item = Particle> {
    let d = sub(to, from);
    let n = ((length(d) / 0.12).ceil() as usize).clamp(3, 12);
    let step = times(d, 1.0 / (n + 1) as f32);
    // (three dots lie over each place: 1.37 of one at its middle)
    let colour = [colour[0], colour[1], colour[2], colour[3] / 1.37];
    (1..=n).map(move |k| Particle { up: times(step, 1.5), ..Particle::dot(add(from, times(step, k as f32)), wide, colour) })
}

impl Blade {
    pub fn long(&self) -> f32 {
        length(sub(self.tip, self.base))
    }

    /// The blade's light at `time` seconds of the effects' clock. A light sabre: a halo of its colour and a core nearly
    /// white, each a [`bar`]; one too short to be a blade a point of light. A glow over a mesh: one soft bar,
    /// breathing a twelfth; a small thing's a soft ball.
    pub fn glow(&self, time: f32) -> Vec<Particle> {
        let c = rgb(self.look.colour);
        let d = sub(self.tip, self.base);
        let l = length(d);
        if !l.is_finite() || !self.wide.is_finite() || !self.base.iter().all(|x| x.is_finite()) {
            return Vec::new();
        }
        let breath = 0.92 + 0.08 * (time * 7.0 + self.index as f32 * 1.7 + if self.left { 0.9 } else { 0.0 }).sin();
        let halo = self.look.halo as f32 / 255.0;
        if l < POINT {
            return vec![if self.look.light {
                facing("flare.png", 0.0, self.base, 0.1 + 0.3 * halo, [c[0], c[1], c[2], 0.9 * breath])
            } else {
                Particle::dot(self.base, self.wide * 1.3, [c[0], c[1], c[2], 0.3 * breath])
            }];
        }
        if self.look.light {
            // (the halo in the colour at its full strength: the Sword of Dusk's is a dark red, which added to the
            // picture would hardly show)
            let most = c[0].max(c[1]).max(c[2]).max(1e-3);
            let h = c.map(|x| x / most);
            let core = h.map(|x| x + (1.0 - x) * 0.8);
            bar(self.base, self.tip, self.wide * (4.0 + 3.0 * halo), [h[0], h[1], h[2], (0.5 + 0.25 * halo) * breath]).chain(bar(self.base, self.tip, self.wide * 1.5, [core[0], core[1], core[2], 1.0])).collect()
        } else {
            bar(self.base, self.tip, self.wide * 1.6, [c[0], c[1], c[2], 0.45 * breath]).collect()
        }
    }
}

/// How long a blade's arc stays behind it, in seconds.
pub const TRAIL_LIFE: f32 = 0.16;
/// The speeds of a blade's tip against its body, in metres a second, between which its arc comes up: a swing's is ten
/// or so, an arm's in a run under two.
const SWIFT: (f32, f32) = (3.0, 7.0);
/// A step faster than this is no movement but a pose that changed at once (a weapon drawn, a body coming into view).
const POP: f32 = 45.0;
/// The shortest blade that leaves an arc.
pub const LEAST_ARC: f32 = 0.25;
/// How many pieces the arc is cut in between two places of the blade, along a curve through them.
const PIECES: usize = 4;

/// The places a blade was at lately, in its body's own frame (so that neither a step nor a turn leaves an arc): when,
/// its start and its tip.
#[derive(Clone, Debug, Default)]
pub struct Trail {
    samples: std::collections::VecDeque<(f32, [f32; 3], [f32; 3])>,
}

/// A point of the world in the frame of a body placed by `place` (a row-vector matrix: `blobshadow::Body::place`);
/// none for a placement that flattens the body.
pub fn into_body(place: &Matrix, p: [f32; 3]) -> Option<[f32; 3]> {
    let (a, b, c) = ([place[0], place[1], place[2]], [place[4], place[5], place[6]], [place[8], place[9], place[10]]);
    let det = a[0] * (b[1] * c[2] - b[2] * c[1]) - a[1] * (b[0] * c[2] - b[2] * c[0]) + a[2] * (b[0] * c[1] - b[1] * c[0]);
    if !det.is_finite() || det.abs() < 1e-9 {
        return None;
    }
    // (the rows of the inverse's transpose are the crosses of the rows, over the determinant)
    let d = sub(p, [place[12], place[13], place[14]]);
    let dot = |u: [f32; 3], v: [f32; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    Some([dot(d, cross(b, c)) / det, dot(d, cross(c, a)) / det, dot(d, cross(a, b)) / det])
}

/// A point of a body's own frame in the world.
pub fn out_of_body(place: &Matrix, p: [f32; 3]) -> [f32; 3] {
    [0, 1, 2].map(|k| p[0] * place[k] + p[1] * place[4 + k] + p[2] * place[8 + k] + place[12 + k])
}

/// A point `t` of the way from `b` to `c` on the curve through four points (Catmull-Rom).
fn curve(a: [f32; 3], b: [f32; 3], c: [f32; 3], d: [f32; 3], t: f32) -> [f32; 3] {
    [0, 1, 2].map(|k| 0.5 * (2.0 * b[k] + (c[k] - a[k]) * t + (2.0 * a[k] - 5.0 * b[k] + 4.0 * c[k] - d[k]) * t * t + (3.0 * b[k] - a[k] - 3.0 * c[k] + d[k]) * t * t * t))
}

impl Trail {
    /// The blade's place at `now` (seconds), in its body's frame ([`into_body`]). A place it was already at is not taken
    /// again (the pose is not new); places older than [`TRAIL_LIFE`] go; a jump starts the trail over.
    pub fn step(&mut self, now: f32, base: [f32; 3], tip: [f32; 3]) {
        if !now.is_finite() || !base.iter().chain(&tip).all(|x| x.is_finite()) {
            self.samples.clear();
            return;
        }
        while self.samples.front().is_some_and(|s| now - s.0 > TRAIL_LIFE || now < s.0) {
            self.samples.pop_front();
        }
        if let Some(&(then, _, last)) = self.samples.back() {
            let (moved, dt) = (length(sub(tip, last)), now - then);
            if moved < 1e-4 || dt <= 0.0 {
                return;
            }
            if moved / dt > POP {
                self.samples.clear();
            }
        }
        self.samples.push_back((now, base, tip));
    }

    /// The fastest of the blade's steps, in metres a second of the body's frame.
    pub fn peak(&self) -> f32 {
        self.samples.iter().zip(self.samples.iter().skip(1)).map(|(a, b)| length(sub(b.2, a.2)) / (b.0 - a.0).max(1e-3)).fold(0.0, f32::max)
    }

    /// The arc at `now` on a body placed by `place` (into the world, Z up): a ribbon through the blade's places, as
    /// strong at each as the blade was fast there and the place is new, strongest along the tip. None while nothing of
    /// it shows.
    pub fn shell(&self, now: f32, place: &Matrix, colour: [u8; 3]) -> Option<Shell> {
        let s: Vec<(f32, [f32; 3], [f32; 3])> = self.samples.iter().copied().collect();
        if s.len() < 2 || !place.iter().all(|x| x.is_finite()) {
            return None;
        }
        // (the speed of the step that came to each place; the first's is the step that left it)
        let speed = |i: usize| {
            let (a, b) = if i == 0 { (0, 1) } else { (i - 1, i) };
            length(sub(s[b].2, s[a].2)) / (s[b].0 - s[a].0).max(1e-3)
        };
        let swift = |v: f32| {
            let t = ((v - SWIFT.0) / (SWIFT.1 - SWIFT.0)).clamp(0.0, 1.0);
            t * t * (3.0 - 2.0 * t)
        };
        let strength: Vec<f32> = (0..s.len()).map(|i| swift(speed(i)) * (1.0 - (now - s[i].0) / TRAIL_LIFE).clamp(0.0, 1.0)).collect();
        if strength.iter().all(|&a| a < 0.01) {
            return None;
        }
        let c = rgb(colour);
        let at = |i: isize| s[i.clamp(0, s.len() as isize - 1) as usize];
        let mut strip = Vec::new();
        for i in 0..s.len() - 1 {
            let last = i + 2 == s.len();
            for piece in 0..PIECES + usize::from(last) {
                let t = piece as f32 / PIECES as f32;
                let k = i as isize;
                let base = curve(at(k - 1).1, at(k).1, at(k + 1).1, at(k + 2).1, t);
                let tip = curve(at(k - 1).2, at(k).2, at(k + 1).2, at(k + 2).2, t);
                let a = strength[i] + (strength[i + 1] - strength[i]) * t;
                let u = (i as f32 + t) / (s.len() - 1) as f32;
                strip.push(ShellVertex { position: out_of_body(place, base), uv: [u, 0.0], colour: [c[0], c[1], c[2], a * 0.12] });
                strip.push(ShellVertex { position: out_of_body(place, tip), uv: [u, 1.0], colour: [c[0], c[1], c[2], a * 0.6] });
            }
        }
        let mut vertices = Vec::with_capacity(strip.len().saturating_sub(2) * 3);
        for k in 2..strip.len() {
            vertices.extend([strip[k - 2], strip[k - 1], strip[k]]);
        }
        Some(Shell { sprite: mao_render::NO_SPRITE, additive: true, vertices })
    }
}

/// A melee energy weapon's hit, as the network thread tells it at the attack's note: who hit whom (and where the
/// target stands: world, Z up; none when it is not known), with which hand's weapon, its colour, and whether critically.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    pub attacker: u32,
    pub target: u32,
    pub at: Option<[f32; 3]>,
    pub left: bool,
    pub colour: [u8; 3],
    pub critical: bool,
    pub seed: u32,
}

/// The hit of an attack note, when the weapon of the swing's place (`slot`; 8 is the left hand's) is a melee energy
/// weapon (`colour`: its [`tint`]) and the attack hit (the server's hit type and damage, as `gunfire::Outcome` reads them).
pub fn struck(attacker: u32, target: (u32, Option<[f32; 3]>), slot: u32, colour: Option<[u8; 3]>, hit_type: i32, amount: i64, seed: u32) -> Option<Struck> {
    let critical = match Outcome::of(hit_type, amount) {
        Outcome::Miss => return None,
        Outcome::Hit => false,
        Outcome::Critical => true,
    };
    Some(Struck { attacker, target: target.0, at: target.1, left: slot == 8, colour: colour?, critical, seed })
}

/// How long a hit's spark shows, in seconds.
pub const SPARK: f32 = 0.3;

/// A hit with its place found (world, Z up): where, and the level direction back toward the one who struck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spark {
    pub at: [f32; 3],
    pub back: [f32; 3],
    pub colour: [u8; 3],
    pub critical: bool,
    pub seed: u32,
}

/// Where a hit lands: on the target's side toward the blade (the longest blade of that hand among the attacker's
/// frames, else the attacker's chest), six tenths of the target's reach out from its middle and no farther than half
/// the way to the blade, as high as the blade's tip but between three and nine tenths of the target's height (one not
/// drawn is taken as 1.7 m tall and without reach). None when the attacker's body is not posed or there is no target.
pub fn resolve(s: &Struck, attacker: Option<End>, target: Option<End>) -> Option<Spark> {
    let (attacker, target) = (attacker?, target?);
    if attacker.frames.is_empty() {
        return None;
    }
    let chest = |e: &End| [e.at[0], e.at[1], e.at[2] + if e.top > 0.0 { e.top * 0.7 } else { 1.2 }];
    let blade = blades(attacker.frames).into_iter().filter(|b| b.left == s.left).max_by(|a, b| a.long().total_cmp(&b.long()));
    let from = blade.map_or(chest(&attacker), |b| b.tip);
    let middle = chest(&target);
    let level = [from[0] - middle[0], from[1] - middle[1], 0.0];
    let far = length(level);
    if !far.is_finite() || !middle.iter().chain(&from).all(|x| x.is_finite()) {
        return None;
    }
    let back = if far > 1e-3 { times(level, 1.0 / far) } else { [0.0, -1.0, 0.0] };
    let out = (target.reach.max(0.0) * 0.6).min(far * 0.5);
    let top = if target.top > 0.0 { target.top } else { 1.7 };
    let height = from[2].clamp(target.at[2] + top * 0.3, target.at[2] + top * 0.9);
    Some(Spark { at: [middle[0] + back[0] * out, middle[1] + back[1] * out, height], back, colour: s.colour, critical: s.critical, seed: s.seed })
}

impl Spark {
    /// What the hit shows `age` seconds after it: a flash (two soft dots) for seven hundredths of a second, a cut across
    /// the body for twelve, tilted by the hit's own chance, and eight sparks thrown back and aside, falling (sixteen,
    /// and all of it larger, on a critical hit).
    pub fn particles(&self, age: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        if !(0.0..SPARK).contains(&age) || !self.at.iter().chain(&self.back).all(|x| x.is_finite()) {
            return out;
        }
        let c = rgb(self.colour);
        let side = cross(self.back, [0.0, 0.0, 1.0]);
        let side = if length(side) > 1e-3 { times(side, 1.0 / length(side)) } else { [1.0, 0.0, 0.0] };
        if age < 0.07 {
            let (place, size, fade) = (add(self.at, times(self.back, 0.04)), if self.critical { 0.6 } else { 0.4 }, 1.0 - age / 0.07);
            out.push(Particle::dot(place, size, [c[0], c[1], c[2], 0.9 * fade]));
            out.push(Particle::dot(place, size * 0.4, [1.0, 1.0, 1.0, fade]));
        }
        if age < 0.12 {
            let tilt = (chance(self.seed, 400) - 0.5) * 2.2;
            let along = add(times(side, tilt.cos()), [0.0, 0.0, tilt.sin()]);
            let core = c.map(|x| x + (1.0 - x) * 0.6);
            let (middle, half) = (add(self.at, times(self.back, 0.03)), times(along, if self.critical { 0.42 } else { 0.28 }));
            out.extend(bar(sub(middle, half), add(middle, half), 0.045, [core[0], core[1], core[2], 1.0 - age / 0.12]));
        }
        let fade = 1.0 - age / SPARK;
        for k in 0..if self.critical { 16 } else { 8 } {
            let (a, b, f) = (chance(self.seed, 410 + k * 3) - 0.5, chance(self.seed, 411 + k * 3) - 0.5, chance(self.seed, 412 + k * 3));
            let v = add(times(self.back, 1.0 + 2.5 * f), add(times(side, a * 5.0), [0.0, 0.0, b * 5.0 + 1.0]));
            out.push(Particle::dot(add(add(self.at, times(v, age)), [0.0, 0.0, -4.9 * age * age]), 0.07, [c[0] * 0.5 + 0.5, c[1] * 0.5 + 0.5, c[2] * 0.5 + 0.5, fade]));
        }
        out
    }
}

/// Drops the sparks that have ended.
pub fn keep(sparks: &mut Vec<(std::time::Instant, Spark)>) {
    sparks.retain(|(began, _)| began.elapsed().as_secs_f32() < SPARK);
}

/// For the offline pictures: the frames of a body over the swing that was posed for one (`net::gunshot_preview`), each
/// with its time in seconds, which the viewer runs a [`Trail`] through.
pub static PREVIEW_SWING: std::sync::Mutex<Vec<(f32, Vec<(String, Matrix)>)>> = std::sync::Mutex::new(Vec::new());

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: f32, y: f32, z: f32) -> Matrix {
        [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
    }

    fn near(a: [f32; 3], b: [f32; 3]) -> bool {
        length(sub(a, b)) < 1e-3
    }

    #[test]
    fn a_sabre_connector_is_a_blade_along_its_minus_z() {
        // (the Sword of Dusk's hilt: a connector at its top whose z points down the grip)
        let mut hilt = at(0.0, 0.17, 0.0);
        (hilt[8], hilt[9], hilt[10]) = (0.0, -1.0, 0.0);
        let connectors = vec![
            ("eff_lightsabre9400000055".to_string(), hilt),
            ("Attractor01_weaponfire".to_string(), at(0.0, 0.5, 0.0)),
            ("eff_halo_00D2FF8889".to_string(), hilt),
            ("eff_universal90000 ".to_string(), at(0.1, 0.0, 0.0)),
            ("eff_lightsabreFFFFFF2502".to_string(), at(0.0, 0.5, 0.24)),
        ];
        let found = sabres(&connectors);
        assert_eq!(found.len(), 3);
        // (0x55 of 255, times 4: a metre and a third up from the hilt, dark red, no halo of its own)
        assert!(near(found[0].base, [0.0, 0.17, 0.0]) && near(found[0].reach, [0.0, 4.0 * 85.0 / 255.0, 0.0]));
        assert_eq!(found[0].look, Look { colour: [0x94, 0, 0], light: true, halo: 0 });
        // (a name without a colour or a length: this client's)
        assert!(near(found[1].reach, [0.0, 0.0, -SABRE_LENGTH]) && found[1].look.colour == SABRE_COLOUR);
        // (the alien hammer's: three centimetres, a point of light)
        assert!(length(found[2].reach) < POINT && found[2].look == Look { colour: [255, 255, 255], light: true, halo: 0x25 });
        assert!(sabres(&[("eff_fire1".to_string(), hilt)]).is_empty());
    }

    #[test]
    fn a_melee_energy_weapon_s_mesh_gives_its_glow() {
        // (an E-Blade's mesh: it stands 0.96 out of the hand, leaning 8 cm aside by its end)
        let mesh = [[0.0, -0.13, 0.0], [-0.02, 0.2, 0.0], [0.02, 0.2, 0.0], [-0.02, 0.5, 0.032], [0.02, 0.5, 0.032], [0.0, 0.96, 0.08]];
        let blade = held(&mesh, [1, 2, 3]).unwrap();
        assert!(near(blade.base, [0.0, 0.192, 0.0]) && near(add(blade.base, blade.reach), [0.0, 0.96, 0.08]), "{blade:?}");
        assert!((blade.wide - 0.04).abs() < 1e-4 && blade.look == Look { colour: [1, 2, 3], light: false, halo: 0 });
        // (a hammer: as wide as its head stands off its shaft, but no wider than 12 cm)
        let hammer = held(&[[0.0, 0.0, 0.0], [0.0, 0.12, 0.0], [0.0, 0.6, 0.25], [0.0, 0.6, -0.25], [0.0, 0.55, 0.25], [0.0, 0.55, -0.25]], [1, 2, 3]).unwrap();
        assert!(near(add(hammer.base, hammer.reach), [0.0, 0.6, 0.0]) && (hammer.wide - 0.12).abs() < 1e-4);
        // (a notum crystal: a round glow about it)
        let crystal = held(&[[-0.03, -0.07, -0.02], [0.03, 0.07, 0.04]], [1, 2, 3]).unwrap();
        assert!(near(crystal.base, [0.0, 0.0, 0.01]) && crystal.reach == [0.0; 3] && crystal.wide > 0.05 && crystal.wide < 0.15);
        // (no vertices, no glow; one that is no number is left out)
        assert!(held(&[], [1, 2, 3]).is_none() && held(&[[0.0, f32::NAN, 0.0]], [1, 2, 3]).is_none());
        assert_eq!(held(&[[0.0, f32::NAN, 0.0], [-0.03, -0.07, -0.02], [0.03, 0.07, 0.04]], [1, 2, 3]), Some(crystal));
    }

    #[test]
    fn a_weapon_is_a_melee_energy_one_by_its_attack_skills() {
        let template = |words: &[u32]| words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        // (Melee Energy at 100 percent; the template has no stats, so no damage type: the cool white)
        assert_eq!(tint(&template(&[4, 4, 2 * 1009, 12, 2 * 1009, 0x68, 100])), Some(colour_of(0)));
        // (at 50 percent it is short of its 51; a one-handed edged blade is none)
        assert_eq!(tint(&template(&[4, 4, 2 * 1009, 12, 3 * 1009, 0x68, 50, 0x67, 50])), None);
        assert_eq!(tint(&template(&[4, 4, 2 * 1009, 12, 2 * 1009, 0x67, 100])), None);
        assert_eq!(tint(&[]), None);
        // (each damage type its own colour)
        let colours: std::collections::BTreeSet<[u8; 3]> = [90, 91, 92, 93, 94, 95, 96, 97].into_iter().map(colour_of).collect();
        assert_eq!(colours.len(), 8);
        assert_eq!(colour_of(91), colour_of(12345));
    }

    #[test]
    fn a_blade_s_frame_reads_back_where_the_body_carries_it() {
        let shape = Shape { base: [0.0, 0.2, 0.0], reach: [0.0, 0.8, 0.0], wide: 0.05, look: Look { colour: [0x00, 0xd2, 0xff], light: true, halo: 0x88 } };
        let (name, m) = frame(&shape, true, 2, true);
        assert_eq!(name, "(blade l2 00d2ff 88 L S)");
        // (as it is: the server's y is the world's z)
        let plain = read(&name, &m).unwrap();
        assert!(near(plain.base, [0.0, 0.0, 0.2]) && near(plain.tip, [0.0, 0.0, 1.0]) && (plain.wide - 0.05).abs() < 1e-5);
        assert_eq!((plain.left, plain.index, plain.look, plain.swinging), (true, 2, shape.look, true));
        // (on a hand: a body twice the size, turned a quarter about the upright (x to z), standing at 10, 5, 20)
        let hand = [0.0, 0.0, 2.0, 0.0, 0.0, 2.0, 0.0, 0.0, -2.0, 0.0, 0.0, 0.0, 10.0, 5.0, 20.0, 1.0];
        let carried = read(&name, &mao_formats::model::multiply(&m, &hand)).unwrap();
        assert!(near(carried.base, [10.0, 20.0, 5.4]) && near(carried.tip, [10.0, 20.0, 7.0]) && (carried.wide - 0.1).abs() < 1e-5, "{carried:?}");
        assert!((carried.long() - 1.6).abs() < 1e-4);
        // (a glow's name; names that are no blade's)
        let glow = frame(&Shape { look: Look { colour: [1, 2, 3], light: false, halo: 0 }, ..shape }, false, 0, false);
        assert_eq!(glow.0, "(blade r0 010203 00 G -)");
        assert!(read(&glow.0, &glow.1).is_some_and(|b| !b.swinging && !b.left && !b.look.light));
        for other in ["(weapon fire, right)", "Attractor02_righthand", "(blade x0 00d2ff 88 L S)", "(blade r 00d2ff 88 L S)", "(blade r0 00d2ff 88 X S)", "(blade r0 00d2ff 88 L)", "(blade r0 00d2ff 88 L ?)", "(blade r0 00d2ff 88 L S more)", "(blade r0 zz 88 L S)"] {
            assert_eq!(read(other, &m), None, "{other}");
        }
        assert_eq!(blades(&[("Attractor01_head".to_string(), m), (name, m)]).len(), 1);
    }

    fn blade(light: bool, tip: [f32; 3]) -> Blade {
        Blade { left: false, index: 0, base: [1.0, 2.0, 1.0], tip, wide: 0.03, look: Look { colour: [0, 210, 255], light, halo: 0x88 }, swinging: false }
    }

    #[test]
    fn a_blade_glows_along_itself() {
        // (a light sabre of a metre: its halo and its core, each nine soft dots drawn out along the blade and inside it)
        let sabre = blade(true, [1.0, 2.0, 2.0]);
        let light = sabre.glow(0.0);
        assert_eq!(light.len(), 18);
        assert!(light.iter().all(|p| p.position[0] == 1.0 && p.position[1] == 2.0 && p.position[2] > 1.05 && p.position[2] < 1.95 && (p.up[2] - 0.15).abs() < 1e-5 && p.up[0] == 0.0));
        assert!((light[8].position[2] - light[7].position[2] - 0.1).abs() < 1e-5);
        // (the halo is the colour at its full strength; the core is narrower and whiter, and does not breathe)
        assert!((light[0].colour[2] - 1.0).abs() < 1e-5 && light[0].colour[0] == 0.0);
        assert!(light[9].size < light[0].size * 0.5 && light[9].colour[0] > 0.7 && (light[9].colour[3] - 1.0 / 1.37).abs() < 1e-5 && light[0].colour[3] < light[9].colour[3]);
        // (a glow over a mesh: one bar, never as strong)
        let over = blade(false, [1.0, 2.0, 2.0]).glow(0.3);
        assert!(over.len() == 9 && over.iter().all(|p| p.colour[3] < 0.35 && p.colour[3] > 0.25 && p.colour[2] == 1.0));
        // (a point of light, and a small thing's round glow where it is)
        for light in [true, false] {
            let point = blade(light, [1.0, 2.0, 1.0]).glow(1.0);
            assert!(point.len() == 1 && near(point[0].position, [1.0, 2.0, 1.0]) && point[0].up == [0.0; 3]);
        }
        assert!(blade(true, [f32::NAN, 0.0, 0.0]).glow(0.0).is_empty());
    }

    /// A body standing at 100, 200, 5, unturned.
    const STANDS: Matrix = [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 100.0, 200.0, 5.0, 1.0];

    #[test]
    fn a_point_goes_into_a_body_s_frame_and_back() {
        // (a body twice the size, turned a quarter about the upright, standing at 10, 20, 5)
        let place = [0.0, 2.0, 0.0, 0.0, -2.0, 0.0, 0.0, 0.0, 0.0, 0.0, 2.0, 0.0, 10.0, 20.0, 5.0, 1.0];
        let world = out_of_body(&place, [1.0, 0.5, 0.25]);
        assert!(near(world, [9.0, 22.0, 5.5]));
        assert!(near(into_body(&place, world).unwrap(), [1.0, 0.5, 0.25]));
        assert!(near(into_body(&STANDS, [101.0, 202.0, 8.0]).unwrap(), [1.0, 2.0, 3.0]));
        // (a body flattened to nothing has no frame)
        assert_eq!(into_body(&[0.0; 16], [1.0, 2.0, 3.0]), None);
    }

    /// A blade of a metre swung about the upright through the body at `turns` radians a second, sampled thirty times
    /// a second for `steps` steps: the trail after it and the time it ended.
    fn swung(rate: f32, steps: usize) -> (Trail, f32) {
        let mut trail = Trail::default();
        let mut now = 0.0;
        for k in 0..steps {
            now = k as f32 / 30.0;
            let a = rate * now;
            trail.step(now, [0.3 * a.cos(), 0.3 * a.sin(), 1.2], [1.3 * a.cos(), 1.3 * a.sin(), 1.2]);
        }
        (trail, now)
    }

    #[test]
    fn a_swift_blade_leaves_an_arc_behind_it() {
        // (eight radians a second at 1.3 m: over ten metres a second)
        let (trail, now) = swung(8.0, 12);
        let arc = trail.shell(now, &STANDS, [0, 210, 255]).unwrap();
        assert!((trail.peak() - 10.37).abs() < 0.1);
        assert!(arc.additive && arc.vertices.len() >= 3 * 2 * PIECES);
        assert!(arc.vertices.iter().all(|v| v.position.iter().chain(&v.colour).all(|x| x.is_finite())));
        // (about the body, between the blade's start and its tip, at the blade's height)
        for v in &arc.vertices {
            let r = length([v.position[0] - 100.0, v.position[1] - 200.0, 0.0]);
            assert!((0.25..1.35).contains(&r) && (v.position[2] - 6.2).abs() < 1e-3, "{:?}", v.position);
        }
        // (strongest where the blade is now, along its tip, and fading back)
        let newest = arc.vertices.iter().max_by(|a, b| a.colour[3].total_cmp(&b.colour[3])).unwrap();
        let a = 8.0 * now;
        assert!(near(newest.position, [100.0 + 1.3 * a.cos(), 200.0 + 1.3 * a.sin(), 6.2]) && newest.colour[3] > 0.5, "{newest:?}");
        // (only the places of the last sixth of a second are kept)
        assert!(trail.samples.len() <= (TRAIL_LIFE * 30.0) as usize + 2);
        // (the body turned a quarter and moved since: the arc is on it as it stands now)
        let turned = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 7.0, 8.0, 9.0, 1.0];
        let carried = trail.shell(now, &turned, [0, 210, 255]).unwrap();
        let newest = carried.vertices.iter().max_by(|a, b| a.colour[3].total_cmp(&b.colour[3])).unwrap();
        assert!(near(newest.position, [7.0 - 1.3 * a.sin(), 8.0 + 1.3 * a.cos(), 10.2]), "{newest:?}");
        // (once the blade is still, the arc dies out)
        assert!(trail.shell(now + TRAIL_LIFE + 0.01, &STANDS, [0, 210, 255]).is_none());
    }

    #[test]
    fn a_slow_blade_and_a_jump_leave_none() {
        // (an arm's swing in a run: a radian a second)
        let (slow, now) = swung(1.0, 12);
        assert!(slow.shell(now, &STANDS, [255, 0, 0]).is_none());
        // (a pose that is not new is not taken again)
        let mut still = Trail::default();
        for k in 0..5 {
            still.step(k as f32 * 0.01, [0.0, 0.0, 1.0], [0.0, 1.0, 1.0]);
        }
        assert_eq!(still.samples.len(), 1);
        // (a body that comes into view elsewhere: the trail starts over, with no ribbon across the jump)
        let (mut jumped, now) = swung(8.0, 12);
        jumped.step(now + 1.0 / 30.0, [50.0, 0.0, 1.2], [51.0, 0.0, 1.2]);
        assert!(jumped.samples.len() == 1 && jumped.shell(now + 1.0 / 30.0, &STANDS, [255, 0, 0]).is_none());
        let mut wild = swung(8.0, 12).0;
        wild.step(1.0, [f32::NAN; 3], [0.0; 3]);
        assert!(wild.samples.is_empty());
    }

    fn hit(critical: bool) -> Struck {
        Struck { attacker: 1, target: 2, at: None, left: false, colour: [110, 180, 255], critical, seed: 11 }
    }

    #[test]
    fn only_a_melee_energy_weapon_s_hit_is_told() {
        let target = (2, Some([1.0, 2.0, 3.0]));
        assert_eq!(struck(1, target, 6, Some([110, 180, 255]), 3, 40, 11), Some(Struck { at: Some([1.0, 2.0, 3.0]), ..hit(false) }));
        assert!(struck(1, target, 8, Some([1, 2, 3]), 4, 40, 11).is_some_and(|s| s.left && s.critical));
        // (a miss; a weapon that is none)
        assert_eq!(struck(1, target, 6, Some([1, 2, 3]), 0, 0, 11), None);
        assert_eq!(struck(1, target, 6, None, 3, 40, 11), None);
    }

    #[test]
    fn a_hit_sparks_on_the_target_s_side_toward_the_blade() {
        // (the attacker at the origin, its blade's tip 1.5 m ahead and 1.9 m up; the target 2 m ahead, 1.8 m tall)
        let (name, m) = frame(&Shape { base: [0.2, 1.2, 0.5], reach: [0.0, 0.7, 1.0], wide: 0.03, look: Look { colour: [0, 0, 0], light: true, halo: 0 } }, false, 0, true);
        let body = vec![("Attractor02_righthand".to_string(), at(0.2, 1.2, 0.4)), (name, m)];
        let attacker = Some(End { frames: &body, at: [0.0; 3], top: 1.8, reach: 0.4 });
        let target = Some(End { frames: &[], at: [0.0, 2.0, 0.0], top: 1.8, reach: 0.5 });
        let spark = resolve(&hit(false), attacker, target).unwrap();
        // (out of the target's middle toward the tip, half the way to it, at the tip's height kept under nine tenths of
        // the target's)
        assert!(spark.at[1] < 2.0 && spark.at[1] > 1.6 && (spark.at[2] - 1.62).abs() < 1e-3, "{:?}", spark.at);
        assert!(spark.back[1] < -0.9 && spark.back[2] == 0.0 && (length(spark.back) - 1.0).abs() < 1e-4);
        // (the other hand has no blade: from the attacker's chest, so at the height of the target's lower bound or above)
        let other = resolve(&Struck { left: true, ..hit(false) }, attacker, target).unwrap();
        assert!((other.at[2] - 1.26).abs() < 1e-3 && (other.at[0]).abs() < 1e-3);
        // (a target that is not drawn: at its middle, 1.2 m over where the server has it; no attacker in view, no spark)
        let far = resolve(&hit(false), attacker, Some(End { frames: &[], at: [0.0, 2.0, 0.0], top: 0.0, reach: 0.0 })).unwrap();
        assert!(near([far.at[0], far.at[1], 0.0], [0.0, 2.0, 0.0]));
        assert!(resolve(&hit(false), None, target).is_none() && resolve(&hit(false), attacker, None).is_none());
        assert!(resolve(&hit(false), Some(End { frames: &[], at: [0.0; 3], top: 1.8, reach: 0.4 }), target).is_none());
    }

    #[test]
    fn a_spark_is_a_flash_a_cut_and_sparks_thrown_back() {
        let spark = Spark { at: [0.0, 2.0, 1.4], back: [0.0, -1.0, 0.0], colour: [110, 180, 255], critical: false, seed: 11 };
        // (at once: the flash's two dots, the cut (a bar of five dots; a critical hit's is longer, of seven) and eight
        // sparks; a critical hit's sixteen)
        assert_eq!(spark.particles(0.01).len(), 2 + 5 + 8);
        assert_eq!(Spark { critical: true, ..spark }.particles(0.01).len(), 2 + 7 + 16);
        // (later the sparks alone, on the attacker's side of where it landed, fading)
        let later = spark.particles(0.2);
        assert_eq!(later.len(), 8);
        assert!(later.iter().all(|p| p.position[1] < 2.0 && p.colour[3] < 0.4 && p.position.iter().all(|x| x.is_finite())));
        assert!(spark.particles(SPARK).is_empty() && spark.particles(-0.1).is_empty());
        assert!(Spark { at: [f32::NAN, 0.0, 0.0], ..spark }.particles(0.01).is_empty());
        let mut kept = vec![(std::time::Instant::now(), spark), (std::time::Instant::now() - std::time::Duration::from_secs(1), spark)];
        keep(&mut kept);
        assert_eq!(kept.len(), 1);
    }
}
