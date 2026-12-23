//! Gun fire: the flash at the muzzle, the tracer to the target, the impact and the spent casing of every round a gun
//! fires. This client's own (the user, 2026-12-22: the original's gun fire "often shot backwards", so it was not to be
//! ported; and no code that flashes a held gun was found in the original, `docs/CLIENT_UI.md`). A round always runs from
//! the gun to the target.
//!
//! * The network thread makes a [`Fired`] at the attack's animation note, where the fire sound is played
//!   (`net/play/sounds.rs`), when the weapon of the swing's place is a gun: its template's ammunition kind (stat 420,
//!   [`Ammo::of`]) is set. A creature's own weapon has none (the natural weapon its attack names by its code, CMB-016):
//!   its round is its damage type's (stat 436, [`Ammo::of_damage`]), and only across a gap ([`MELEE_GAP`]). The type
//!   alone does not say that anything flies: 4,020 of the 6,674 templates of the natural weapons' kind (stat 23 =
//!   17153, `guns` with `MAO_GUNS_CAPTURES`) have a type other than melee, fists and bites among them (an engineer's
//!   automaton's left fist does energy damage at a range of 2, a "stomp" at 49). A blow that lands from beyond a
//!   body's reach is a shot whatever its template is called.
//! * The viewer finds the two ends on the posed bodies as the round arrives ([`resolve`]): the gun's own fire point
//!   ([`FIRE_POINTS`], the held mesh's `Attractor01_weaponfire` on the hand), else a point the body has for its
//!   attacks (a turret's `Attractor12_attack1`), else the hand, else the head; the target's chest.
//! * Each frame a [`GunShot`] is drawn from its age alone ([`GunShot::particles`]).
//!
//! The original's own switches hide the parts: `MuzzleFlashFX` the flash and the casing, `TracersFX` the tracer and the
//! impact ([`Parts`]).

use crate::specials::Special;
use mao_render::Particle;

/// The frames a body with a gun in the right or the left hand has among its frames: the gun's fire point.
pub const FIRE_POINTS: [&str; 2] = ["(weapon fire, right)", "(weapon fire, left)"];
/// The hands' attractors, where a gun without a fire point fires from.
pub(crate) const HANDS: [&str; 2] = ["Attractor02_righthand", "Attractor03_lefthand"];

/// How long the flash shows, the impact's sparks fly and a casing lasts, in seconds.
pub const FLASH: f32 = 0.07;
pub const IMPACT: f32 = 0.25;
pub const CASING_LIFE: f32 = 1.5;
/// A grenade's or a rocket's burst where it lands.
const BURST: f32 = 0.4;
/// The most rounds whose casings are kept at once ([`keep`]).
pub const MOST_CASINGS: usize = 64;

/// What a gun fires: its template's ammunition kind (stat 420, the names of GUI.dll's FUN_1003732c).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ammo {
    Bullet,
    Shell,
    Energy,
    Flame,
    Arrow,
    Grenade,
    Rocket,
    Blood,
    /// A creature's spit or spray: no gun's ammunition, a damage type's look ([`Ammo::of_damage`]).
    Spit,
    /// A nano deck's cast, in its damage type's colour ([`nano_deck`]): no gun's round at all. It gathers at the hand,
    /// flies as a bolt of light with motes circling behind it and bursts outward where it hits; no flash, no casing.
    Nano([u8; 3]),
}

impl Ammo {
    /// 1 energy, 2 bullets, 3 flamethrower, 4 shotgun shells, 5 arrows, 6 grenades, 7 blood, 8 bazooka, 10 self supplied
    /// (drawn as energy); anything else is not a gun.
    pub fn of(stat_420: i64) -> Option<Ammo> {
        Some(match stat_420 {
            1 | 10 => Ammo::Energy,
            2 => Ammo::Bullet,
            3 => Ammo::Flame,
            4 => Ammo::Shell,
            5 => Ammo::Arrow,
            6 => Ammo::Grenade,
            7 => Ammo::Blood,
            8 => Ammo::Rocket,
            _ => return None,
        })
    }

    /// The look of a weapon without an ammunition kind (a creature's own weapon, a thrown thing) by its damage type
    /// (stat 436): 90 projectile a bullet's, 92 energy and 95 cold a bolt's, 97 fire a flame's, 93 chemical, 94 radiation
    /// and 96 poison a spit's; 91 melee and anything else none.
    pub fn of_damage(stat_436: i64) -> Option<Ammo> {
        Some(match stat_436 {
            90 => Ammo::Bullet,
            92 | 95 => Ammo::Energy,
            97 => Ammo::Flame,
            93 | 94 | 96 => Ammo::Spit,
            _ => return None,
        })
    }

    /// Whether a round leaves a spent casing.
    pub fn casing(self) -> bool {
        matches!(self, Ammo::Bullet | Ammo::Shell)
    }

    /// How fast the round flies, in metres a second.
    fn speed(self) -> f32 {
        match self {
            Ammo::Arrow => 60.0,
            Ammo::Spit => 40.0,
            Ammo::Grenade => 30.0,
            Ammo::Rocket => 45.0,
            Ammo::Flame => 18.0,
            Ammo::Nano(_) => 28.0,
            _ => 150.0,
        }
    }

    /// How far a flame reaches.
    const FLAME_REACH: f32 = 9.0;
}

/// How a round ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Outcome {
    Miss,
    Hit,
    Critical,
}

impl Outcome {
    /// From the server's `AttackInfo`: the hit type (2 glancing, 3 normal, 4 critical; a miss less) and the damage.
    pub fn of(hit_type: i32, amount: i64) -> Outcome {
        match hit_type {
            4 => Outcome::Critical,
            t if t >= 2 || amount > 0 => Outcome::Hit,
            _ => Outcome::Miss,
        }
    }
}

/// A round fired, as the network thread tells it: who at whom (and where the target stands: world, Z up; none when it
/// is not known), from which hand, what and how it ended.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Fired {
    pub attacker: u32,
    pub target: u32,
    pub at: Option<[f32; 3]>,
    pub left: bool,
    pub ammo: Ammo,
    /// The weapon has no ammunition kind (a creature's own weapon, a thrown thing): its look is its damage type's, it
    /// leaves no casing, and it is a round only across a gap ([`resolve`]).
    pub natural: bool,
    pub hit: Outcome,
    pub seed: u32,
    /// The special attack whose swing the round is of (`specials`), and which round of that swing it is, from 0.
    pub special: Option<Special>,
    pub round: u8,
}

impl Fired {
    /// The round as one of a special's swing, the `round`th.
    pub fn of_special(self, special: Option<Special>, round: u8) -> Fired {
        Fired { special, round, ..self }
    }
}

/// How long an Aimed Shot's glint shows at the muzzle, how long its line stays in the air after the round, and how
/// long a Fling Shot's flick shows, in seconds.
pub const GLINT: f32 = 0.14;
pub const LINGER: f32 = 0.35;
pub const FLICK: f32 = 0.09;

/// The round of an attack note, when the weapon of the swing's place (`slot`; 8 is the left hand's) is a gun:
/// `stat_420` is its template's ammunition kind. A weapon without one fires a round of its damage type's look
/// (`stat_436`, which the caller gives for a creature's weapon only), when that is not a melee weapon's.
pub fn fired(attacker: u32, target: (u32, Option<[f32; 3]>), slot: u32, (stat_420, stat_436): (Option<i64>, Option<i64>), hit_type: i32, amount: i64, seed: u32) -> Option<Fired> {
    let (ammo, natural) = match stat_420.and_then(Ammo::of) {
        Some(ammo) => (ammo, false),
        None => (Ammo::of_damage(stat_436?)?, true),
    };
    Some(Fired { attacker, target: target.0, at: target.1, left: slot == 8, ammo, natural, hit: Outcome::of(hit_type, amount), seed, special: None, round: 0 })
}

/// How long a nano deck's cast gathers at the hand, in seconds.
pub const GATHER: f32 = 0.16;

/// Whether the skills a weapon attacks with (its template's skill list 12, each with its share in percent) are the
/// nano skills by more than half: Matter Metamorphosis 127, Biological Metamorphosis 128, Psychological Modification
/// 129, Matter Creation 130, Time and Space 131, Sensory Improvement 132.
pub fn nano_skills(attack: &[(u32, i32)]) -> bool {
    attack.iter().filter(|(skill, _)| (127..=132).contains(skill)).map(|&(_, share)| share).sum::<i32>() >= 51
}

/// The colour of a nano deck's cast, when the weapon template is a nano deck's: one attacked with by the nano skills
/// ([`nano_skills`]: the game's Cyberdecks, all by Matter Creation at 100 percent; their ammunition kind is 10, self
/// supplied, as a solar-powered pistol's is, which attacks by a gun's skill and stays a gun). The colour is its damage
/// type's (stat 436), a melee energy weapon's table (`blade::colour_of`). The user, 2026-12-22: "Nano deck should look
/// like a nano cast not a bullet".
pub fn nano_deck(template: &[u8]) -> Option<[u8; 3]> {
    let nano = mao_formats::item::skill_lists(template).iter().any(|(list, skills)| *list == 12 && nano_skills(skills));
    nano.then(|| crate::blade::colour_of(mao_formats::item::Item::parse(template).and_then(|i| i.stat(436)).map_or(0, |d| d as i32 as i64)))
}

/// The cast of a nano deck's attack note ([`nano_deck`] gives the colour), told as a gun's round is ([`fired`]).
pub fn cast(attacker: u32, target: (u32, Option<[f32; 3]>), slot: u32, colour: [u8; 3], hit_type: i32, amount: i64, seed: u32) -> Fired {
    Fired { attacker, target: target.0, at: target.1, left: slot == 8, ammo: Ammo::Nano(colour), natural: false, hit: Outcome::of(hit_type, amount), seed, special: None, round: 0 }
}

/// A round with its ends found (world, Z up): from the gun's fire point to where it ends (a miss: past the target);
/// `side` is the level direction to the gun's right, where a casing is thrown, and `ground` the height it falls to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GunShot {
    pub from: [f32; 3],
    pub to: [f32; 3],
    pub side: [f32; 3],
    pub ground: f32,
    pub ammo: Ammo,
    /// Whether it leaves a casing: a gun's bullet or shell, not a creature's own.
    pub casing: bool,
    pub hit: Outcome,
    pub seed: u32,
    /// The special attack it is a round of, and which round of its swing ([`Fired::special`]). Each has its look:
    ///
    /// * Aimed Shot: a four-pointed glint at the muzzle for [`GLINT`], a tracer longer and wider than a round's, a thin
    ///   line left in the air from the gun to where it ended for [`LINGER`], and a hit with twice the sparks and a
    ///   ring of motes.
    /// * Fling Shot: half as fast again, its tracer short and bright, and a flick of light across the muzzle for [`FLICK`].
    /// * Burst: the flash a little larger; its rounds land within 12 cm of the target's chest ([`resolve`]).
    /// * Full Auto: the flash another size each round; its rounds land within 40 cm.
    /// * The bow's special: a heavier arrow with a pale trail and a glow at its head, and a ring where it hits.
    pub special: Option<Special>,
    pub round: u8,
}

/// Which parts are shown: the flash with the casing (`MuzzleFlashFX`), the tracer with the impact (`TracersFX`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Parts {
    pub flash: bool,
    pub tracer: bool,
}

pub(crate) fn add(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}

pub(crate) fn sub(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

pub(crate) fn times(a: [f32; 3], k: f32) -> [f32; 3] {
    [a[0] * k, a[1] * k, a[2] * k]
}

pub(crate) fn length(a: [f32; 3]) -> f32 {
    (a[0] * a[0] + a[1] * a[1] + a[2] * a[2]).sqrt()
}

pub(crate) fn cross(a: [f32; 3], b: [f32; 3]) -> [f32; 3] {
    [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]]
}

/// A number from 0 to 1 of a round's own, the `k`th.
pub(crate) fn chance(seed: u32, k: u32) -> f32 {
    let mut x = seed ^ k.wrapping_mul(0x9e37_79b9);
    x ^= x >> 16;
    x = x.wrapping_mul(0x7feb_352d);
    x ^= x >> 15;
    x = x.wrapping_mul(0x846c_a68b);
    x ^= x >> 16;
    (x >> 8) as f32 / (1u32 << 24) as f32
}

/// A material's number by its sheet's file name (`mao_formats::gfx::MATERIALS`), which is a particle's sprite.
fn material(name: &str) -> u16 {
    mao_formats::gfx::MATERIALS.iter().position(|m| m.0 == name).map_or(mao_render::NO_SPRITE, |i| i as u16)
}

/// A sprite standing on `along` (its half length) at `centre`, turned about it to face the eye, `width` wide.
pub(crate) fn streak(sheet: &str, centre: [f32; 3], along: [f32; 3], width: f32, colour: [f32; 4]) -> Particle {
    Particle { sprite: material(sheet), rect: [0.0, 0.0, 1.0, 1.0], up: along, ..Particle::dot(centre, width * 0.5, colour) }
}

/// A sprite facing the eye, the whole of its sheet (or the frame `t` of the way through one of several frames).
pub(crate) fn facing(sheet: &str, t: f32, centre: [f32; 3], size: f32, colour: [f32; 4]) -> Particle {
    let id = material(sheet);
    let (cols, rows, first, last) = mao_formats::gfx::material(id as i32).map_or((1, 1, 0, 0), |m| (m.1.max(1) as u32, m.2.max(1) as u32, m.3 as u32, m.4 as u32));
    let frame = first + (t.clamp(0.0, 0.999) * (last.saturating_sub(first) + 1) as f32) as u32;
    let (du, dv) = (1.0 / cols as f32, 1.0 / rows as f32);
    Particle { sprite: id, rect: [(frame % cols) as f32 * du, (frame / cols) as f32 * dv, du, dv], ..Particle::dot(centre, size, colour) }
}

impl GunShot {
    /// The line's length and its direction; none for a round that goes nowhere (or whose ends are not numbers).
    fn line(&self) -> Option<(f32, [f32; 3])> {
        let d = sub(self.to, self.from);
        let l = length(d);
        (l.is_finite() && l > 1e-3).then(|| (l, times(d, 1.0 / l)))
    }

    /// How long the round flies: at least a twentieth of a second, however near the target.
    pub fn flight(&self) -> f32 {
        let l = self.line().map_or(0.0, |(l, _)| l);
        let l = if self.ammo == Ammo::Flame { l.min(Ammo::FLAME_REACH) } else { l };
        let quick = if self.special == Some(Special::FlingShot) { 1.5 } else { 1.0 };
        (l / (self.ammo.speed() * quick)).max(0.05)
    }

    /// How long anything of the round is shown.
    pub fn lasts(&self) -> f32 {
        let landing = match self.ammo {
            Ammo::Grenade | Ammo::Rocket => BURST,
            Ammo::Flame => 0.8,
            _ => IMPACT,
        };
        let landing = if self.special == Some(Special::AimedShot) { landing.max(LINGER) } else { landing };
        (self.flight() + landing + self.waits()).max(if self.casing { CASING_LIFE } else { FLASH })
    }

    /// How long the round waits before it leaves: a nano deck's cast gathers first ([`GATHER`]); a gun's none.
    fn waits(&self) -> f32 {
        if matches!(self.ammo, Ammo::Nano(_)) { GATHER } else { 0.0 }
    }

    /// What the round shows `age` seconds after it was fired.
    pub fn particles(&self, age: f32, parts: Parts) -> Vec<Particle> {
        let mut out = Vec::new();
        if !age.is_finite() || age < 0.0 || !self.from.iter().chain(&self.to).all(|x| x.is_finite()) {
            return out;
        }
        if parts.flash {
            out.extend(self.casing(age));
        }
        let Some((l, dir)) = self.line() else { return out };
        if parts.flash && age < FLASH {
            self.flash(age, dir, &mut out);
        }
        if let (true, Ammo::Nano(colour)) = (parts.flash && age < GATHER, self.ammo) {
            self.gather(age, dir, colour, &mut out);
        }
        if parts.flash {
            self.mark(age, dir, &mut out);
        }
        let age = age - self.waits();
        if parts.tracer && age >= 0.0 {
            let flight = self.flight();
            if age < flight || self.ammo == Ammo::Flame {
                self.tracer(age, flight, l, dir, &mut out);
            }
            if age >= flight {
                self.landing(age - flight, dir, &mut out);
            }
            // (an aimed shot's line stays in the air behind it, and fades once the round is there)
            if self.special == Some(Special::AimedShot) && age < flight + LINGER {
                let head = l * (age / flight).min(1.0);
                let fade = 1.0 - ((age - flight) / LINGER).max(0.0);
                if head > 1e-3 {
                    out.push(streak("beam.png", add(self.from, times(dir, head * 0.5)), times(dir, head * 0.5), 0.025, [1.0, 0.95, 0.85, 0.35 * fade]));
                }
            }
        }
        out
    }

    /// What a special's round shows at the muzzle beside its flash: an Aimed Shot's glint, two thin lines of light
    /// crossing there (a metre and seven tenths of one long) for [`GLINT`]; a Fling Shot's flick, five motes swept across the muzzle over [`FLICK`].
    fn mark(&self, age: f32, dir: [f32; 3], out: &mut Vec<Particle>) {
        let across = self.across(dir);
        let lift = cross(across, dir);
        match self.special {
            Some(Special::AimedShot) if age < GLINT => {
                let fade = 1.0 - age / GLINT;
                let at = add(self.from, times(dir, 0.05));
                for (arm, long) in [(across, 0.5), (lift, 0.36)] {
                    out.push(streak("beam.png", at, times(arm, long * (0.5 + 0.5 * fade)), 0.045, [1.0, 1.0, 1.0, fade]));
                    out.push(streak("beam.png", at, times(arm, -long * (0.5 + 0.5 * fade)), 0.045, [1.0, 1.0, 1.0, fade]));
                }
                out.push(facing("flare.png", 0.0, at, 0.22, [1.0, 1.0, 1.0, fade]));
            }
            Some(Special::FlingShot) if age < FLICK => {
                let t = age / FLICK;
                for k in 0..5u32 {
                    // (each mote a little behind the one before, along a quarter turn from the gun's left to its right)
                    let a = (t - k as f32 * 0.12).clamp(0.0, 1.0) * std::f32::consts::FRAC_PI_2 - std::f32::consts::FRAC_PI_4;
                    let at = add(self.from, add(times(across, a.sin() * 0.3), times(dir, a.cos() * 0.3 - 0.2)));
                    out.push(Particle::dot(at, 0.06 - 0.008 * k as f32, [1.0, 0.95, 0.75, (1.0 - t) * (1.0 - k as f32 / 6.0)]));
                }
            }
            _ => {}
        }
    }

    /// The flash at the muzzle: one sprite along the line and one facing the eye, fading over [`FLASH`].
    fn flash(&self, age: f32, dir: [f32; 3], out: &mut Vec<Particle>) {
        let fade = 1.0 - age / FLASH;
        // (the sheets, the side sprite's length and width, the facing sprite's size, the colour)
        let (side, front, long, wide, round, colour) = match self.ammo {
            Ammo::Bullet => ("muzzleflash_1_side.png", "muzzleflash_1_front.png", 0.45, 0.22, 0.22, [1.0, 0.86, 0.55]),
            Ammo::Shell => ("muzzleflash_3_side.png", "muzzle_flash_blast.png", 0.6, 0.34, 0.2, [1.0, 0.8, 0.5]),
            Ammo::Energy => ("blue_flash_side.png", "blue_flash_front.png", 0.4, 0.22, 0.26, [0.75, 0.85, 1.0]),
            Ammo::Grenade | Ammo::Rocket => ("muzzleflash_2_side.png", "muzzle_flash_blast.png", 0.35, 0.3, 0.24, [0.9, 0.75, 0.55]),
            Ammo::Flame | Ammo::Arrow | Ammo::Blood | Ammo::Spit | Ammo::Nano(_) => return,
        };
        let alpha = fade * if matches!(self.ammo, Ammo::Grenade | Ammo::Rocket) { 0.6 } else { 1.0 };
        let c = [colour[0], colour[1], colour[2], alpha];
        // (a special's flash: a burst's a little larger, a full auto's another size each round, an aimed shot's larger)
        let grown = match self.special {
            Some(Special::Burst) => 1.15,
            Some(Special::FullAuto) => [0.8, 1.45, 1.0, 1.3][self.round as usize % 4],
            Some(Special::AimedShot) => 1.2,
            _ => 1.0,
        };
        let (long, wide, round) = (long * grown, wide * grown, round * grown);
        out.push(streak(side, add(self.from, times(dir, long * 0.5)), times(dir, long * 0.5), wide, c));
        out.push(facing(front, 0.0, add(self.from, times(dir, 0.04)), round, c));
    }

    /// A nano deck's cast gathering at the hand over [`GATHER`]: a glow that swells and goes, four motes drawn in to it.
    fn gather(&self, age: f32, dir: [f32; 3], colour: [u8; 3], out: &mut Vec<Particle>) {
        let t = (age / GATHER).clamp(0.0, 1.0);
        let c = colour.map(|x| x as f32 / 255.0);
        let glow = 1.0 - (2.0 * t - 1.0) * (2.0 * t - 1.0);
        out.push(facing("flare.png", 0.0, self.from, 0.2 + 0.4 * t, [c[0], c[1], c[2], glow]));
        out.push(facing("flare.png", 0.0, self.from, 0.08 + 0.12 * t, [1.0, 1.0, 1.0, 0.8 * glow]));
        let across = self.across(dir);
        let lift = cross(across, dir);
        for k in 0..4u32 {
            let a = k as f32 * std::f32::consts::FRAC_PI_2 + chance(self.seed, 200 + k) * 1.2 + t * 3.0;
            let off = add(times(across, a.cos() * 0.24 * (1.0 - t)), times(lift, a.sin() * 0.24 * (1.0 - t)));
            out.push(Particle::dot(add(self.from, off), 0.05, [c[0], c[1], c[2], 0.4 + 0.6 * t]));
        }
    }

    /// The round in flight, its head `age / flight` of the way down the line.
    fn tracer(&self, age: f32, flight: f32, l: f32, dir: [f32; 3], out: &mut Vec<Particle>) {
        let head = l * (age / flight).min(1.0);
        // (a streak whose head is `at` down the line and whose tail never reaches back behind the gun)
        // (an aimed shot's tracer is longer and wider, a fling shot's short and bright)
        let (longer, wider) = match self.special {
            Some(Special::AimedShot) => (1.75, 1.7),
            Some(Special::FlingShot) => (0.55, 1.3),
            _ => (1.0, 1.0),
        };
        let line = |sheet: &str, dir: [f32; 3], at: f32, long: f32, wide: f32, colour: [f32; 4]| {
            let (long, wide) = (long * longer, wide * wider);
            let tail = (at - long).max(0.0);
            (at - tail > 1e-3).then(|| streak(sheet, add(self.from, times(dir, (at + tail) * 0.5)), times(dir, (at - tail) * 0.5), wide, colour))
        };
        match self.ammo {
            Ammo::Bullet => out.extend(line("beam.png", dir, head, 4.0, 0.07, [1.0, 0.9, 0.6, 1.0])),
            Ammo::Blood => out.extend(line("beam.png", dir, head, 2.5, 0.07, [0.95, 0.08, 0.08, 0.9])),
            Ammo::Spit => {
                out.extend(line("beam.png", dir, head, 1.5, 0.12, [0.45, 0.9, 0.2, 0.9]));
                out.push(facing("flare.png", 0.0, add(self.from, times(dir, head)), 0.22, [0.5, 1.0, 0.25, 0.7]));
            }
            Ammo::Nano(colour) => {
                // (a bolt of light with a white heart, and six motes winding round the line behind it, each smaller
                // and fainter than the one before)
                let c = colour.map(|x| x as f32 / 255.0);
                let at = add(self.from, times(dir, head));
                out.push(facing("flare.png", 0.0, at, 0.5, [c[0], c[1], c[2], 1.0]));
                out.push(facing("flare.png", 0.0, at, 0.18, [1.0, 1.0, 1.0, 0.9]));
                let across = self.across(dir);
                let lift = cross(across, dir);
                for k in 0..6u32 {
                    let back = head - 0.22 * (k + 1) as f32;
                    if back <= 0.0 {
                        break;
                    }
                    let (a, r) = (age * 14.0 + k as f32 * 1.1 + chance(self.seed, 210) * 6.0, 0.05 + 0.03 * k as f32);
                    let off = add(times(across, a.cos() * r), times(lift, a.sin() * r));
                    out.push(Particle::dot(add(add(self.from, times(dir, back)), off), 0.075 - 0.007 * k as f32, [c[0], c[1], c[2], 1.0 - k as f32 / 7.0]));
                }
            }
            Ammo::Energy => {
                out.extend(line("beam.png", dir, head, 3.0, 0.14, [0.45, 0.7, 1.0, 1.0]));
                out.push(facing("flare.png", 0.0, add(self.from, times(dir, head)), 0.3, [0.6, 0.8, 1.0, 0.8]));
            }
            Ammo::Shell => {
                // (five pellets in a cone of two and a half degrees)
                let across = self.across(dir);
                let lift = cross(across, dir);
                for k in 0..5u32 {
                    let (a, b) = ((chance(self.seed, k * 2) - 0.5) * 0.09, (chance(self.seed, k * 2 + 1) - 0.5) * 0.09);
                    let d = add(dir, add(times(across, a), times(lift, b)));
                    let d = times(d, 1.0 / length(d));
                    out.extend(line("beam.png", d, head, 1.6, 0.035, [1.0, 0.9, 0.65, 0.8]));
                }
            }
            Ammo::Arrow => {
                let heavy = self.special == Some(Special::Bow);
                let at = add(self.from, times(dir, (head - 0.4).max(0.0)));
                out.push(Particle { blended: true, ..streak("beam.png", at, times(dir, 0.4), if heavy { 0.05 } else { 0.03 }, [0.25, 0.18, 0.1, 1.0]) });
                if heavy {
                    // (the sheet's beam is bright at its start: laid from the arrow back, the trail fades behind it)
                    let tail = (head - 4.0).max(0.0);
                    if head - tail > 1e-3 {
                        out.push(streak("beam.png", add(self.from, times(dir, (head + tail) * 0.5)), times(dir, -(head - tail) * 0.5), 0.1, [0.75, 0.85, 1.0, 0.9]));
                    }
                    out.push(facing("flare.png", 0.0, add(self.from, times(dir, head)), 0.32, [0.8, 0.9, 1.0, 0.9]));
                } else {
                    out.extend(line("beam.png", dir, head, 1.8, 0.03, [0.9, 0.9, 0.8, 0.25]));
                }
            }
            Ammo::Grenade | Ammo::Rocket => {
                // (a grenade is lobbed: it rises a twelfth of its way, no more than a metre and a half)
                let t = (age / flight).min(1.0);
                let lob = if self.ammo == Ammo::Grenade { (l / 12.0).min(1.5) * 4.0 * t * (1.0 - t) } else { 0.0 };
                let at = add(add(self.from, times(dir, head)), [0.0, 0.0, lob]);
                // (a rocket trails its fire; a grenade a short glow)
                let (long, wide) = if self.ammo == Ammo::Rocket { (1.5, 0.2) } else { (0.5, 0.1) };
                let tail = (head - long).max(0.0);
                if head - tail > 1e-3 {
                    out.push(streak("beam.png", add(add(self.from, times(dir, (head + tail) * 0.5)), [0.0, 0.0, lob]), times(dir, (head - tail) * 0.5), wide, [1.0, 0.55, 0.2, 0.9]));
                }
                out.push(facing("flare.png", 0.0, at, if self.ammo == Ammo::Rocket { 0.4 } else { 0.3 }, [1.0, 0.75, 0.4, 1.0]));
            }
            Ammo::Flame => {
                // (puffs of the game's blast sprite leave the muzzle one after another for four tenths of a second, each
                // flying for as long, growing and fading: `s_flame.png`'s own flames are a tenth of their cells)
                let reach = l.min(Ammo::FLAME_REACH);
                for k in 0..32u32 {
                    let t = (age - k as f32 * 0.0125) / 0.4;
                    if !(0.0..1.0).contains(&t) {
                        continue;
                    }
                    let wobble = add(times(self.across(dir), (chance(self.seed, k) - 0.5) * 0.3 * t), [0.0, 0.0, (chance(self.seed, k + 40) - 0.3) * 0.4 * t]);
                    let at = add(add(self.from, times(dir, reach * t)), wobble);
                    out.push(facing("muzzle_flash_blast.png", 0.0, at, 0.3 + 0.9 * t, [1.0, 0.55 - 0.25 * t, 0.15 - 0.1 * t, (1.0 - t) * 0.6]));
                }
            }
        }
    }

    /// What the round does where it ends, `landed` seconds after getting there: the sparks of a hit thrown back
    /// toward the gun (twice as many on a critical); a grenade's or a rocket's burst, hit or not.
    fn landing(&self, landed: f32, dir: [f32; 3], out: &mut Vec<Particle>) {
        if matches!(self.ammo, Ammo::Grenade | Ammo::Rocket) {
            if landed < BURST {
                let size = if self.ammo == Ammo::Rocket { 1.6 } else { 1.1 };
                out.push(facing("explo05_01_v01.png", landed / BURST, self.to, size, [1.0, 1.0, 1.0, 1.0]));
            }
            return;
        }
        if self.hit == Outcome::Miss || self.ammo == Ammo::Flame || landed >= IMPACT {
            return;
        }
        if let Ammo::Nano(colour) = self.ammo {
            // (a cast's hit opens outward: a ring of motes across the line and a glow that swells and fades; a
            // critical's is wider, with more motes)
            let c = colour.map(|x| x as f32 / 255.0);
            let t = landed / IMPACT;
            let (ease, fade) = (1.0 - (1.0 - t) * (1.0 - t), 1.0 - t);
            let (motes, wide) = if self.hit == Outcome::Critical { (16u32, 0.85) } else { (10, 0.55) };
            let across = self.across(dir);
            let lift = cross(across, dir);
            for k in 0..motes {
                let a = (k as f32 + chance(self.seed, 220 + k)) * std::f32::consts::TAU / motes as f32;
                let v = add(times(across, a.cos()), times(lift, a.sin()));
                out.push(Particle::dot(add(self.to, times(v, 0.12 + wide * ease)), 0.07, [c[0], c[1], c[2], fade]));
            }
            out.push(facing("flare.png", 0.0, sub(self.to, times(dir, 0.05)), 0.3 + wide * ease, [c[0], c[1], c[2], 0.8 * fade]));
            return;
        }
        let colour = match self.ammo {
            Ammo::Energy => [0.5, 0.75, 1.0],
            Ammo::Blood => [0.9, 0.1, 0.1],
            Ammo::Spit => [0.45, 0.9, 0.2],
            _ => [1.0, 0.85, 0.55],
        };
        let across = self.across(dir);
        let lift = cross(across, dir);
        let fade = 1.0 - landed / IMPACT;
        // (an aimed shot's hit and the bow's special's: twice the sparks, and a ring of motes opening across the line)
        let heavy = matches!(self.special, Some(Special::AimedShot | Special::Bow));
        if heavy {
            let ease = 1.0 - fade * fade;
            for k in 0..10u32 {
                let a = (k as f32 + chance(self.seed, 230 + k)) * std::f32::consts::TAU / 10.0;
                let v = add(times(across, a.cos()), times(lift, a.sin()));
                out.push(Particle::dot(add(self.to, times(v, 0.1 + 0.5 * ease)), 0.06, [colour[0], colour[1], colour[2], fade]));
            }
        }
        let sparks = if self.hit == Outcome::Critical { 12 } else { 6 } * if heavy { 2 } else { 1 };
        for k in 0..sparks {
            let (a, b, c) = (chance(self.seed, 100 + k * 3) - 0.5, chance(self.seed, 101 + k * 3) - 0.5, chance(self.seed, 102 + k * 3));
            // (back toward the gun and out to the sides, falling a little)
            let v = add(times(dir, -(1.0 + 2.0 * c)), add(times(across, a * 4.0), times(lift, b * 4.0)));
            let at = add(add(self.to, times(v, landed)), [0.0, 0.0, -2.0 * landed * landed]);
            out.push(Particle::dot(at, 0.045, [colour[0], colour[1], colour[2], fade]));
        }
        // (and the flash of the strike itself)
        if landed < 0.06 {
            out.push(facing("flare.png", 0.0, sub(self.to, times(dir, 0.05)), if self.hit == Outcome::Critical || heavy { 0.6 } else { 0.38 }, [colour[0], colour[1], colour[2], 0.8]));
        }
    }

    /// A level direction across the line (the gun's right when `side` is not given).
    fn across(&self, dir: [f32; 3]) -> [f32; 3] {
        let s = if length(self.side) > 1e-3 { self.side } else { cross(dir, [0.0, 0.0, 1.0]) };
        let s = sub(s, times(dir, s[0] * dir[0] + s[1] * dir[1] + s[2] * dir[2]));
        let l = length(s);
        if l > 1e-3 { times(s, 1.0 / l) } else { [1.0, 0.0, 0.0] }
    }

    /// The spent casing `age` seconds after the round: thrown to the gun's right and up from a little behind the
    /// muzzle, falling, bouncing once off the ground and lying there, gone after [`CASING_LIFE`]. None for a round that
    /// leaves none.
    pub fn casing(&self, age: f32) -> Option<Particle> {
        if !self.casing || !(0.0..CASING_LIFE).contains(&age) || !self.ground.is_finite() {
            return None;
        }
        const G: f32 = 9.8;
        let dir = self.line().map_or([0.0; 3], |(_, d)| d);
        let side = self.across(if length(dir) > 0.0 { dir } else { [0.0, 1.0, 0.0] });
        let start = sub(self.from, times(dir, 0.2));
        let out_by = 1.6 * (0.8 + 0.4 * chance(self.seed, 200));
        let up_by = 1.8 * (0.8 + 0.4 * chance(self.seed, 201));
        let flat = add(times(side, out_by), times(dir, -0.4 * chance(self.seed, 202)));
        // (the fall to the ground: when it gets there)
        let drop = (start[2] - self.ground).max(0.0);
        let first = (up_by + (up_by * up_by + 2.0 * G * drop).sqrt()) / G;
        let (at, height) = if age < first {
            (age, start[2] + up_by * age - 0.5 * G * age * age)
        } else {
            // (one bounce keeping a third of its speed, going half as fast along the ground, then lying where it lands)
            let back = (G * first - up_by) * 0.35;
            let t = (age - first).min(2.0 * back / G);
            (first + t * 0.5, self.ground + back * t - 0.5 * G * t * t)
        };
        let position = [start[0] + flat[0] * at, start[1] + flat[1] * at, height.max(self.ground) + 0.01];
        let fade = ((CASING_LIFE - age) / 0.3).min(1.0);
        let colour = if self.ammo == Ammo::Shell { [0.7, 0.12, 0.1, fade] } else { [0.8, 0.62, 0.25, fade] };
        // (larger than life, to be seen: four centimetres by nine, tumbling)
        Some(Particle { blended: true, tall: 0.09, spin: age * 25.0 + chance(self.seed, 203) * 6.0, ..Particle::dot(position, 0.04, colour) })
    }
}

/// A body's part in a round: its frames (the server's frame, Y up: `blobshadow::Caster::attractors`), where it stands
/// (world, Z up) and how far it reaches above its feet (`blobshadow::Size::top`; 0 when it is not drawn).
#[derive(Clone, Copy)]
pub struct End<'a> {
    pub frames: &'a [(String, mao_formats::model::Matrix)],
    pub at: [f32; 3],
    pub top: f32,
    /// How far it reaches out from the upright through its feet (`blobshadow::Size::reach`; 0 when it is not drawn).
    pub reach: f32,
}

/// The gap between two bodies, their reaches taken off, beyond which a weapon without an ammunition kind fires a round:
/// nearer, a creature's energy stomp or burning bite is the blow its animation shows.
pub const MELEE_GAP: f32 = 3.0;

/// The round with its ends found, as it is fired. From: the fire point of the gun in its hand; else a point the body
/// has for its attacks (`Attractor12_attack1`, `Attractor13_attack2` for the left hand's place, `..._weaponfire`,
/// `..._shoot-beam`: 24 of the game's 861 bodies, its turrets and towers); else that hand; else the head (814 bodies
/// have `Attractor01_head`: a spit, a breath, a stare); else seven tenths up the body, half its reach toward the target. To: the target's chest (seven
/// tenths of the way up the body as it stands, a leet's as a giant's; 1.2 m over the feet of one that is not drawn:
/// the torso sphere among the frames is no chest, a human's centre is 0.25 up). A miss is turned four degrees aside
/// and runs three metres on. None when the shooter's body is not posed (out of view), there is no target, or for a
/// weapon without an ammunition kind ([`Fired::natural`]) when the two are within [`MELEE_GAP`] of each other. Such a
/// weapon's fire beyond a flame's reach flies as a ball of it (a rocket's look).
pub fn resolve(f: &Fired, shooter: Option<End>, target: Option<End>, ground: f32) -> Option<GunShot> {
    let (shooter, target) = (shooter?, target?);
    let named = |frames: &[(String, mao_formats::model::Matrix)], name: &str| frames.iter().find(|(n, _)| n == name).map(|(_, m)| *m);
    let holding = |frames: &[(String, mao_formats::model::Matrix)], words: &[&str]| {
        words.iter().find_map(|w| frames.iter().find(|(n, _)| n.to_ascii_lowercase().contains(w)).map(|(_, m)| *m))
    };
    // (a frame's translation in the world: the server's y is up)
    let place = |m: &mao_formats::model::Matrix| [m[12], m[14], m[13]];
    let hand = f.left as usize;
    let attack: &[&str] = if f.left { &["_attack2", "_attack1", "weaponfire", "shoot-beam"] } else { &["_attack1", "weaponfire", "shoot-beam"] };
    let from = named(shooter.frames, FIRE_POINTS[hand])
        .or_else(|| holding(shooter.frames, attack))
        .or_else(|| named(shooter.frames, HANDS[hand]))
        .or_else(|| holding(shooter.frames, &["attractor01_head"]))
        .map(|m| place(&m));
    let chest = [target.at[0], target.at[1], target.at[2] + if target.top > 0.0 { target.top * 0.7 } else { 1.2 }];
    // (a body with none of those points: seven tenths up it and half its reach toward the target, a hound's muzzle
    // more or less, not the middle of its back)
    let bare = || {
        let level = [target.at[0] - shooter.at[0], target.at[1] - shooter.at[1], 0.0];
        let out = if length(level) > 1e-3 { times(level, shooter.reach.max(0.0) * 0.5 / length(level)) } else { [0.0; 3] };
        (shooter.top > 0.0 && !shooter.frames.is_empty()).then(|| add([shooter.at[0], shooter.at[1], shooter.at[2] + shooter.top * 0.7], out))
    };
    let from = from.or_else(bare)?;
    if f.natural && length(sub(target.at, shooter.at)) - shooter.reach.max(0.0) - target.reach.max(0.0) <= MELEE_GAP {
        return None;
    }
    let d = sub(chest, from);
    let l = length(d);
    if !l.is_finite() {
        return None;
    }
    let dir = if l > 1e-3 { times(d, 1.0 / l) } else { [0.0, 1.0, 0.0] };
    // (the gun's right: level, across the line)
    let side = cross(dir, [0.0, 0.0, 1.0]);
    let side = if length(side) > 1e-3 { times(side, 1.0 / length(side)) } else { [1.0, 0.0, 0.0] };
    let to = if f.hit == Outcome::Miss {
        // (aside by the round's own chance, to the left or the right, and a little up or down)
        let turn = 0.07 * if chance(f.seed, 300) < 0.5 { -1.0 } else { 1.0 };
        let aside = add(dir, add(times(side, turn), [0.0, 0.0, (chance(f.seed, 301) - 0.4) * 0.05]));
        add(from, times(aside, (l + 3.0) / length(aside)))
    } else {
        // (the rounds of a burst land close together, a full auto's all over the chest: each its own place)
        let spread = match f.special {
            Some(Special::Burst) => 0.12,
            Some(Special::FullAuto) => 0.4,
            _ => 0.0,
        };
        let (a, r) = (chance(f.seed, 310) * std::f32::consts::TAU, spread * chance(f.seed, 311).sqrt());
        add(chest, add(times(side, a.cos() * r), [0.0, 0.0, a.sin() * r]))
    };
    let ammo = if f.natural && f.ammo == Ammo::Flame && l > Ammo::FLAME_REACH { Ammo::Rocket } else { f.ammo };
    Some(GunShot { from, to, side, ground, ammo, casing: ammo.casing() && !f.natural, hit: f.hit, seed: f.seed, special: f.special, round: f.round })
}

/// Drops the rounds that have ended, and of those with casings the oldest past `most`.
pub fn keep(shots: &mut Vec<(std::time::Instant, GunShot)>, most: usize) {
    shots.retain(|(began, s)| began.elapsed().as_secs_f32() < s.lasts());
    let casings = shots.iter().filter(|(_, s)| s.casing).count();
    let mut over = casings.saturating_sub(most);
    shots.retain(|(_, s)| {
        if over > 0 && s.casing {
            over -= 1;
            false
        } else {
            true
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: Parts = Parts { flash: true, tracer: true };

    fn shot(ammo: Ammo, hit: Outcome) -> GunShot {
        GunShot { from: [10.0, 20.0, 1.4], to: [10.0, 50.0, 1.2], side: [1.0, 0.0, 0.0], ground: 0.0, ammo, casing: ammo.casing(), hit, seed: 7, special: None, round: 0 }
    }

    /// How far along the round's line a point is, and how far off it.
    fn on_line(s: &GunShot, p: [f32; 3]) -> (f32, f32) {
        let (_, dir) = s.line().unwrap();
        let d = sub(p, s.from);
        let along = d[0] * dir[0] + d[1] * dir[1] + d[2] * dir[2];
        (along, length(sub(d, times(dir, along))))
    }

    #[test]
    fn kinds_follow_stat_420() {
        let kinds = [(1, Ammo::Energy), (2, Ammo::Bullet), (3, Ammo::Flame), (4, Ammo::Shell), (5, Ammo::Arrow), (6, Ammo::Grenade), (7, Ammo::Blood), (8, Ammo::Rocket), (10, Ammo::Energy)];
        for (stat, ammo) in kinds {
            assert_eq!(Ammo::of(stat), Some(ammo));
        }
        for stat in [0, -1, 9, 11, 255] {
            assert_eq!(Ammo::of(stat), None, "{stat}");
        }
        assert!(Ammo::Bullet.casing() && Ammo::Shell.casing() && !Ammo::Energy.casing() && !Ammo::Arrow.casing());
    }

    #[test]
    fn a_melee_weapon_fires_nothing() {
        let at = (2, Some([1.0, 2.0, 3.0]));
        assert_eq!(fired(1, at, 6, (None, None), 3, 40, 9), None);
        assert_eq!(fired(1, at, 6, (Some(0), None), 3, 40, 9), None);
        let f = fired(1, at, 8, (Some(2), Some(90)), 4, 40, 9).unwrap();
        assert_eq!(f, Fired { attacker: 1, target: 2, at: Some([1.0, 2.0, 3.0]), left: true, ammo: Ammo::Bullet, natural: false, hit: Outcome::Critical, seed: 9, special: None, round: 0 });
        assert!(!fired(1, at, 6, (Some(2), None), 3, 40, 9).unwrap().left);
        // (a miss has neither a hit type nor damage)
        assert_eq!(fired(1, at, 6, (Some(2), None), 0, 0, 9).unwrap().hit, Outcome::Miss);
        assert_eq!(Outcome::of(2, 0), Outcome::Hit);
    }

    #[test]
    fn the_tracer_runs_from_the_gun_to_the_target() {
        for ammo in [Ammo::Bullet, Ammo::Shell, Ammo::Energy, Ammo::Arrow, Ammo::Grenade, Ammo::Rocket, Ammo::Blood, Ammo::Spit, Ammo::Flame] {
            let s = shot(ammo, Outcome::Hit);
            let only = Parts { flash: false, tracer: true };
            let mut last = -1.0f32;
            for step in 1..10 {
                let age = s.flight() * step as f32 / 10.0;
                let sprites = s.particles(age, only);
                assert!(!sprites.is_empty(), "{ammo:?} at {age}");
                // (the head of what is drawn: the far end of the farthest sprite)
                let head = sprites.iter().map(|p| on_line(&s, add(p.position, p.up)).0).fold(f32::MIN, f32::max);
                for p in &sprites {
                    // (nothing behind the gun, nothing past the target, each sprite pointing down the line)
                    let (tail, _) = on_line(&s, sub(p.position, p.up));
                    let (tip, _) = on_line(&s, add(p.position, p.up));
                    assert!(tail > -0.01 && tip < 30.0 + 0.5 && tip >= tail, "{ammo:?}: {tail} to {tip}");
                }
                // (a flame is puffs one after another, each flying forward and dying out: its front falls back to the next)
                assert!(ammo == Ammo::Flame || head >= last - 1e-3, "{ammo:?} went back: {last} then {head}");
                last = last.max(head);
            }
            assert!(last > 5.0, "{ammo:?} got {last} of the way");
        }
    }

    #[test]
    fn an_impact_only_on_a_hit() {
        let only = Parts { flash: false, tracer: true };
        let hit = shot(Ammo::Bullet, Outcome::Hit);
        let landed = hit.flight() + 0.1;
        let sparks = hit.particles(landed, only);
        assert_eq!(sparks.len(), 6);
        // (at the target, thrown back toward the gun)
        assert!(sparks.iter().all(|p| on_line(&hit, p.position).0 < 30.0 && length(sub(p.position, hit.to)) < 1.0));
        assert_eq!(shot(Ammo::Bullet, Outcome::Critical).particles(landed, only).len(), 12);
        assert!(shot(Ammo::Bullet, Outcome::Miss).particles(landed, only).is_empty());
        assert!(hit.particles(hit.flight() + IMPACT + 0.01, only).is_empty());
        // (a rocket bursts where it lands, hit or not)
        let rocket = shot(Ammo::Rocket, Outcome::Miss);
        assert_eq!(rocket.particles(rocket.flight() + 0.1, only).len(), 1);
    }

    #[test]
    fn the_flash_is_brief() {
        let only = Parts { flash: true, tracer: false };
        let s = shot(Ammo::Energy, Outcome::Hit);
        let flash = s.particles(0.02, only);
        assert_eq!(flash.len(), 2);
        // (at the muzzle, the long one pointing at the target)
        assert!(flash.iter().all(|p| length(sub(p.position, s.from)) < 0.5));
        assert!(flash[0].up[1] > 0.1 && flash[0].up[0].abs() < 1e-4);
        assert!(s.particles(FLASH + 0.001, only).is_empty());
        assert!(shot(Ammo::Arrow, Outcome::Hit).particles(0.02, only).is_empty());
    }

    #[test]
    fn a_casing_flies_falls_and_bounces() {
        let s = shot(Ammo::Bullet, Outcome::Hit);
        let at = |age: f32| s.casing(age).unwrap().position;
        // (it leaves the gun, a little behind the muzzle, to the gun's right and up)
        assert!(length(sub(at(0.0), s.from)) < 0.3);
        assert!(at(0.1)[0] > at(0.0)[0] + 0.1 && at(0.1)[2] > at(0.0)[2]);
        // (never under the ground, on it in the end, and it came up again after reaching it)
        let heights: Vec<f32> = (0..150).map(|i| at(i as f32 * 0.01)[2]).collect();
        assert!(heights.iter().all(|&h| h >= s.ground));
        let landed = heights.iter().position(|&h| h < 0.02).unwrap();
        assert!(heights[landed..].iter().any(|&h| h > 0.05), "no bounce");
        assert!(heights[149] < 0.02);
        assert!(s.casing(CASING_LIFE).is_none() && s.casing(-0.1).is_none());
        assert!(shot(Ammo::Energy, Outcome::Hit).casing(0.1).is_none());
        // (it is shown with the flash's switch)
        assert_eq!(s.particles(1.0, Parts { flash: true, tracer: false }).len(), 1);
    }

    /// The game's own (`MAO_GAME`): a Basic Cyberdeck (template 0x38f27) is a nano deck, and a Solar-Powered Pistol
    /// (0x1dadf), whose ammunition kind is the same 10, is a gun.
    #[test]
    fn a_cyberdeck_is_a_nano_deck_and_a_solar_pistol_a_gun() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let template = |instance: u32| db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance }).unwrap().unwrap();
        let (deck, pistol) = (template(0x38f27), template(0x1dadf));
        let kind = |t: &[u8]| mao_formats::item::Item::parse(t).and_then(|i| i.stat(420));
        assert_eq!((kind(&deck), kind(&pistol)), (Some(10), Some(10)));
        assert!(nano_deck(&deck).is_some() && nano_deck(&pistol).is_none());
    }

    /// A nano deck's attack is a cast: the user, 2026-12-22, "Nano deck should look like a nano cast not a bullet".
    #[test]
    fn a_nano_deck_casts() {
        // (the decks attack with a nano skill: Matter Creation, 130, at 100 percent; a gun with a gun's skill is none,
        // nor one that is a nano skill's by half)
        assert!(nano_skills(&[(130, 100)]) && nano_skills(&[(112, 40), (127, 30), (131, 30)]));
        assert!(!nano_skills(&[(112, 100)]) && !nano_skills(&[(130, 50), (112, 50)]) && !nano_skills(&[]));
        let f = cast(1, (2, Some([1.0, 2.0, 3.0])), 8, [255, 140, 50], 3, 40, 9);
        assert_eq!(f, Fired { attacker: 1, target: 2, at: Some([1.0, 2.0, 3.0]), left: true, ammo: Ammo::Nano([255, 140, 50]), natural: false, hit: Outcome::Hit, seed: 9, special: None, round: 0 });
        let s = shot(Ammo::Nano([255, 140, 50]), Outcome::Hit);
        // (no casing, no flash of a muzzle, no streak of a bullet: nothing of the gun's sheets, nothing long)
        assert!(!s.casing && s.casing(0.1).is_none());
        let gun: Vec<u16> = ["muzzleflash_1_side.png", "muzzleflash_1_front.png", "blue_flash_side.png", "blue_flash_front.png", "muzzle_flash_blast.png"].map(material).to_vec();
        for age in [0.0, 0.02, 0.05, 0.1, 0.3, 0.8, GATHER + s.flight() + 0.05] {
            let sprites = s.particles(age, ALL);
            assert!(sprites.iter().all(|p| !gun.contains(&p.sprite)), "a gun's flash at {age}");
            assert!(sprites.iter().all(|p| length(p.up) < 0.5), "a tracer at {age}");
            assert!(sprites.iter().all(|p| p.position.iter().all(|x| x.is_finite())));
        }
        // (it gathers at the hand first, in the flash's part)
        let gathering = s.particles(0.05, Parts { flash: true, tracer: false });
        assert!(!gathering.is_empty() && gathering.iter().all(|p| length(sub(p.position, s.from)) < 0.3));
        assert!(s.particles(GATHER + 0.01, Parts { flash: true, tracer: false }).is_empty());
        // (the bolt leaves when it has gathered)
        assert!(s.particles(GATHER - 0.01, Parts { flash: false, tracer: true }).is_empty());
        // (it flies slower than a bullet, on the line, in its damage type's colour, motes circling behind it)
        assert!(s.flight() > shot(Ammo::Bullet, Outcome::Hit).flight() * 3.0);
        let half = s.particles(GATHER + s.flight() * 0.5, Parts { flash: false, tracer: true });
        assert!(half.len() >= 4);
        let head = half.iter().map(|p| on_line(&s, p.position)).fold((0.0f32, 0.0f32), |a, b| if b.0 > a.0 { b } else { a });
        assert!((head.0 - 15.0).abs() < 0.6 && head.1 < 0.01, "{head:?}");
        assert!(half.iter().all(|p| { let (along, off) = on_line(&s, p.position); along > 10.0 && along < 15.7 && off < 0.3 }));
        assert!(half.iter().any(|p| p.colour[0] > p.colour[2] * 2.0), "not the fire's orange");
        // (a hit bursts outward where it lands; a miss fades out with nothing)
        let burst = s.particles(GATHER + s.flight() + 0.1, Parts { flash: false, tracer: true });
        assert!(burst.len() >= 8 && burst.iter().all(|p| length(sub(p.position, s.to)) < 1.2));
        assert!(shot(Ammo::Nano([255, 140, 50]), Outcome::Miss).particles(GATHER + s.flight() + 0.1, ALL).is_empty());
        assert!(s.particles(s.lasts() + 0.01, ALL).is_empty());
    }

    #[test]
    fn a_shot_of_no_length_draws_nothing_wild() {
        for ammo in [Ammo::Bullet, Ammo::Shell, Ammo::Flame, Ammo::Grenade] {
            let s = GunShot { to: [10.0, 20.0, 1.4], ..shot(ammo, Outcome::Hit) };
            for age in [0.0, 0.01, 0.06, 0.3, 1.0] {
                let sprites = s.particles(age, ALL);
                assert!(sprites.iter().all(|p| p.position.iter().chain(&p.up).all(|x| x.is_finite())));
                // (no more than its casing)
                assert!(sprites.len() <= 1, "{ammo:?} at {age}: {}", sprites.len());
            }
            assert!(s.flight().is_finite() && s.lasts().is_finite());
        }
        let wild = GunShot { to: [f32::NAN, 0.0, 0.0], ..shot(Ammo::Bullet, Outcome::Hit) };
        assert!(wild.particles(0.01, ALL).is_empty());
    }

    #[test]
    fn parts_switch_off_their_sprites() {
        let s = shot(Ammo::Bullet, Outcome::Hit);
        assert!(s.particles(0.02, Parts { flash: false, tracer: false }).is_empty());
        // (the flash's two sprites and the casing; the tracer's one)
        assert_eq!(s.particles(0.02, Parts { flash: true, tracer: false }).len(), 3);
        assert_eq!(s.particles(0.02, Parts { flash: false, tracer: true }).len(), 1);
        assert_eq!(s.particles(0.02, ALL).len(), 4);
    }

    fn at(x: f32, y: f32, z: f32) -> mao_formats::model::Matrix {
        [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0]
    }

    /// A special's round has its look: a Fling Shot's is half as fast again; an Aimed Shot's glints at the muzzle after
    /// the flash is gone, leaves its line in the air after it got there, and hits with twice the sparks and a ring of
    /// ten; a Full Auto's flash is another size each round; the bow's special's arrow has a glow at its head.
    #[test]
    fn a_specials_round_has_its_look() {
        const TRACER: Parts = Parts { flash: false, tracer: true };
        const FLASHES: Parts = Parts { flash: true, tracer: false };
        let plain = shot(Ammo::Bullet, Outcome::Hit);
        let of = |special: Special| GunShot { special: Some(special), ..plain };
        assert!((of(Special::FlingShot).flight() - plain.flight() / 1.5).abs() < 1e-5);
        let aimed = of(Special::AimedShot);
        assert!(aimed.particles(0.1, FLASHES).len() > plain.particles(0.1, FLASHES).len(), "the glint outlasts the flash");
        assert_eq!(aimed.particles(GLINT, FLASHES).len(), plain.particles(GLINT, FLASHES).len());
        let after = aimed.flight() + 0.3;
        assert!(aimed.lasts() >= aimed.flight() + LINGER);
        assert!(aimed.particles(after, TRACER).iter().any(|p| p.up != [0.0; 3]), "its line is still in the air");
        assert!(plain.particles(after, TRACER).is_empty());
        assert!(aimed.particles(aimed.flight() + LINGER, TRACER).is_empty());
        let sparks = |s: &GunShot| s.particles(s.flight() + 0.1, TRACER).iter().filter(|p| p.up == [0.0; 3] && p.sprite == mao_render::NO_SPRITE).count();
        assert_eq!((sparks(&plain), sparks(&aimed), sparks(&of(Special::Burst))), (6, 22, 6));
        // (the flash's sprite facing the eye is the last of the flash's parts)
        let front = |special: Special, round: u8| GunShot { round, ..of(special) }.particles(0.01, FLASHES).last().unwrap().size;
        let usual = plain.particles(0.01, FLASHES).last().unwrap().size;
        assert!(front(Special::FullAuto, 0) < usual && front(Special::FullAuto, 1) > usual * 1.4 && front(Special::FullAuto, 4) == front(Special::FullAuto, 0));
        assert!(front(Special::Burst, 0) > usual && front(Special::Burst, 3) == front(Special::Burst, 0));
        // (a fling shot's flick is five motes at the muzzle, gone after its time)
        let fling = of(Special::FlingShot);
        assert_eq!(fling.particles(0.08, FLASHES).len(), plain.particles(0.08, FLASHES).len() + 5);
        assert_eq!(fling.particles(FLICK, FLASHES).len(), plain.particles(FLICK, FLASHES).len());
        let arrow = shot(Ammo::Arrow, Outcome::Hit);
        let heavy = GunShot { special: Some(Special::Bow), ..arrow };
        assert_eq!(heavy.particles(heavy.flight() * 0.5, TRACER).len(), arrow.particles(arrow.flight() * 0.5, TRACER).len() + 1);
        assert_eq!(sparks(&heavy), sparks(&arrow) + 16);
    }

    /// The rounds of a burst land within 12 cm of the chest and a full auto's within 40, each in its own place; any
    /// other round lands on the chest itself. A miss goes wide as it always did.
    #[test]
    fn a_bursts_rounds_land_together_and_a_full_autos_apart() {
        let at = |x: f32, y: f32, z: f32| [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0];
        let shooter = vec![(FIRE_POINTS[0].to_string(), at(0.2, 1.3, 0.6))];
        let chest = [0.0, 30.0, 1.2];
        let lands = |special: Option<Special>, hit: Outcome, seed: u32| {
            let f = Fired { seed, ..round(false, hit) }.of_special(special, (seed % 5) as u8);
            let s = resolve(&f, Some(End { frames: &shooter, at: [0.0; 3], top: 1.8, reach: 0.3 }), Some(End { frames: &[], at: [0.0, 30.0, 0.0], top: 0.0, reach: 0.0 }), 0.0).unwrap();
            assert_eq!((s.special, s.round), (special, (seed % 5) as u8));
            length(sub(s.to, chest))
        };
        let off = |special: Special| (0..40).map(|seed| lands(Some(special), Outcome::Hit, seed)).collect::<Vec<f32>>();
        let (burst, auto) = (off(Special::Burst), off(Special::FullAuto));
        assert!(burst.iter().all(|d| *d <= 0.1201) && burst.iter().any(|d| *d > 0.03));
        assert!(auto.iter().all(|d| *d <= 0.4001) && auto.iter().any(|d| *d > 0.2));
        assert!((0..10).all(|seed| lands(None, Outcome::Hit, seed) < 1e-5 && lands(Some(Special::AimedShot), Outcome::Hit, seed) < 1e-5));
        assert!(lands(Some(Special::Burst), Outcome::Miss, 3) > 2.0);
    }

    fn round(left: bool, hit: Outcome) -> Fired {
        Fired { attacker: 1, target: 2, at: None, left, ammo: Ammo::Bullet, natural: false, hit, seed: 3, special: None, round: 0 }
    }

    #[test]
    fn the_shot_leaves_the_gun_s_fire_point() {
        // (frames in the server's frame, y up: a fire point 1.3 up and 0.6 ahead, a hand, the target's chest)
        let shooter = vec![(FIRE_POINTS[0].to_string(), at(0.2, 1.3, 0.6)), (HANDS[0].to_string(), at(0.2, 1.2, 0.2)), (HANDS[1].to_string(), at(-0.2, 1.2, 0.2))];
        let s = resolve(&round(false, Outcome::Hit), Some(End { frames: &shooter, at: [0.0; 3], top: 1.8, reach: 0.4 }), Some(End { frames: &[], at: [0.0, 20.0, 0.0], top: 2.0, reach: 0.4 }), 0.0).unwrap();
        assert_eq!((s.from, s.to), ([0.2, 0.6, 1.3], [0.0, 20.0, 1.4]));
        // (the gun's right: level, across the line, to the right of one looking down it)
        assert!(s.side[2].abs() < 1e-5 && s.side[0] > 0.99);
        // a miss ends past the target and aside of it
        let miss = resolve(&round(false, Outcome::Miss), Some(End { frames: &shooter, at: [0.0; 3], top: 1.8, reach: 0.4 }), Some(End { frames: &[], at: [0.0, 20.0, 0.0], top: 2.0, reach: 0.4 }), 0.0).unwrap();
        let (along, off) = on_line(&s, miss.to);
        assert!(along > length(sub(s.to, s.from)) + 2.0 && off > 0.2 && off < 3.0, "{along} {off}");
        // a target that is not drawn: over its feet
        let far = resolve(&round(false, Outcome::Hit), Some(End { frames: &shooter, at: [0.0; 3], top: 1.8, reach: 0.4 }), Some(End { frames: &[], at: [5.0, 20.0, 3.0], top: 0.0, reach: 0.4 }), 0.0).unwrap();
        assert_eq!(far.to, [5.0, 20.0, 4.2]);
    }

    #[test]
    fn a_gun_without_one_fires_from_the_hand() {
        let shooter = vec![(FIRE_POINTS[0].to_string(), at(0.2, 1.3, 0.6)), (HANDS[0].to_string(), at(0.2, 1.2, 0.2)), (HANDS[1].to_string(), at(-0.2, 1.2, 0.2))];
        let end = Some(End { frames: &[], at: [0.0, 20.0, 0.0], top: 0.0, reach: 0.4 });
        let s = resolve(&round(true, Outcome::Hit), Some(End { frames: &shooter, at: [0.0; 3], top: 1.8, reach: 0.4 }), end, 0.0).unwrap();
        assert_eq!(s.from, [-0.2, 0.2, 1.2]);
    }

    #[test]
    fn a_body_out_of_view_fires_nothing() {
        let end = Some(End { frames: &[], at: [0.0, 20.0, 0.0], top: 0.0, reach: 0.4 });
        assert!(resolve(&round(false, Outcome::Hit), Some(End { frames: &[], at: [0.0; 3], top: 1.8, reach: 0.4 }), end, 0.0).is_none());
        assert!(resolve(&round(false, Outcome::Hit), None, end, 0.0).is_none());
    }

    #[test]
    fn no_target_no_shot() {
        let shooter = vec![(HANDS[0].to_string(), at(0.2, 1.2, 0.2))];
        assert!(resolve(&round(false, Outcome::Hit), Some(End { frames: &shooter, at: [0.0; 3], top: 1.8, reach: 0.4 }), None, 0.0).is_none());
        // (one's own shot at oneself: a round of no length, drawn as no more than its casing)
        let own = resolve(&round(false, Outcome::Hit), Some(End { frames: &shooter, at: [0.0; 3], top: 1.8, reach: 0.4 }), Some(End { frames: &[], at: [0.2, 0.2, 0.0], top: 1.2 / 0.7, reach: 0.4 }), 0.0).unwrap();
        assert!(own.particles(0.01, ALL).len() <= 1);
    }

    /// A creature's own weapon: no ammunition kind, a damage type.
    fn natural(stat_436: i64) -> Option<Fired> {
        fired(1, (2, None), 6, (None, Some(stat_436)), 3, 40, 5)
    }

    #[test]
    fn a_creature_s_attack_is_a_round_by_its_damage_type() {
        for (damage, ammo) in [(90, Ammo::Bullet), (92, Ammo::Energy), (95, Ammo::Energy), (97, Ammo::Flame), (93, Ammo::Spit), (94, Ammo::Spit), (96, Ammo::Spit)] {
            let f = natural(damage).unwrap();
            assert!(f.natural && f.ammo == ammo, "{damage}");
        }
        // (a bite, a claw, a fist: melee; and a type the table lacks)
        assert!(natural(91).is_none() && natural(0).is_none() && natural(98).is_none());
        // (a staff with an ammunition kind of 0 goes by its damage type; a gun by its ammunition whatever its damage)
        assert!(fired(1, (2, None), 6, (Some(0), Some(96)), 3, 40, 5).unwrap().natural);
        assert!(!fired(1, (2, None), 6, (Some(1), Some(91)), 3, 40, 5).unwrap().natural);
    }

    #[test]
    fn a_creature_s_round_needs_a_gap() {
        let body = vec![("Attractor01_head".to_string(), at(0.0, 1.5, 0.4)), ("Attractor07_special".to_string(), at(0.0, 0.5, 0.0))];
        let shooter = |reach: f32| Some(End { frames: &body, at: [0.0; 3], top: 1.6, reach });
        let target = |y: f32| Some(End { frames: &[], at: [0.0, y, 0.0], top: 2.0, reach: 0.5 });
        let f = natural(90).unwrap();
        // (two metres apart: the blow its animation shows; twelve: a round from the head, with no casing)
        assert!(resolve(&f, shooter(0.5), target(2.0), 0.0).is_none());
        let s = resolve(&f, shooter(0.5), target(12.0), 0.0).unwrap();
        assert_eq!((s.from, s.to, s.casing), ([0.0, 0.4, 1.5], [0.0, 12.0, 1.4], false));
        assert!(s.casing(0.2).is_none() && s.particles(0.2, ALL).iter().all(|p| !p.blended));
        // (a giant whose reach covers the distance is at its target)
        assert!(resolve(&f, shooter(9.0), target(12.0), 0.0).is_none());
        // (a gun fires however near)
        assert!(resolve(&round(false, Outcome::Hit), Some(End { frames: &[(HANDS[0].to_string(), at(0.2, 1.2, 0.2))], at: [0.0; 3], top: 1.8, reach: 0.5 }), target(1.0), 0.0).is_some());
    }

    #[test]
    fn a_body_s_own_attack_point_comes_before_its_head() {
        let turret = vec![("Attractor01_head".to_string(), at(0.0, 2.0, 0.0)), ("Attractor12_attack1".to_string(), at(0.5, 1.0, 1.0)), ("Attractor13_attack2".to_string(), at(-0.5, 1.0, 1.0))];
        let target = Some(End { frames: &[], at: [0.0, 30.0, 0.0], top: 2.0, reach: 0.5 });
        let from = |f: &Fired, frames: &[(String, mao_formats::model::Matrix)]| resolve(f, Some(End { frames, at: [0.0; 3], top: 2.0, reach: 1.0 }), target, 0.0).unwrap().from;
        let f = natural(92).unwrap();
        assert_eq!(from(&f, &turret), [0.5, 1.0, 1.0]);
        assert_eq!(from(&Fired { left: true, ..f }, &turret), [-0.5, 1.0, 1.0]);
        // (a body with neither hands nor a head: seven tenths up it, half its reach of 1 m toward the target)
        assert_eq!(from(&f, &[("Attractor07_special".to_string(), at(0.0, 0.5, 0.0))]), [0.0, 0.5, 1.4]);
        // (a held gun's fire point before all)
        let armed = [turret.clone(), vec![(FIRE_POINTS[0].to_string(), at(0.1, 1.2, 0.8))]].concat();
        assert_eq!(from(&f, &armed), [0.1, 0.8, 1.2]);
    }

    #[test]
    fn fire_beyond_a_flame_s_reach_flies_as_a_ball_of_it() {
        let body = vec![("Attractor01_head".to_string(), at(0.0, 1.5, 0.0))];
        let ammo = |y: f32| resolve(&natural(97).unwrap(), Some(End { frames: &body, at: [0.0; 3], top: 1.6, reach: 0.5 }), Some(End { frames: &[], at: [0.0, y, 0.0], top: 2.0, reach: 0.5 }), 0.0).unwrap().ammo;
        assert_eq!((ammo(7.0), ammo(30.0)), (Ammo::Flame, Ammo::Rocket));
        // (a flamethrower's flame stays a flame, falling short)
        let gun = Fired { natural: false, ammo: Ammo::Flame, ..natural(97).unwrap() };
        assert_eq!(resolve(&gun, Some(End { frames: &body, at: [0.0; 3], top: 1.6, reach: 0.5 }), Some(End { frames: &[], at: [0.0, 30.0, 0.0], top: 2.0, reach: 0.5 }), 0.0).unwrap().ammo, Ammo::Flame);
    }

    #[test]
    fn the_casings_are_capped() {
        let now = std::time::Instant::now();
        let mut shots: Vec<(std::time::Instant, GunShot)> = (0..80).map(|i| (now, GunShot { seed: i, ..shot(Ammo::Bullet, Outcome::Hit) })).collect();
        shots.push((now, shot(Ammo::Energy, Outcome::Hit)));
        keep(&mut shots, MOST_CASINGS);
        // (the sixteen oldest casings go, the round without one stays)
        assert_eq!(shots.len(), MOST_CASINGS + 1);
        assert_eq!(shots[0].1.seed, 16);
        assert_eq!(shots.last().unwrap().1.ammo, Ammo::Energy);
        // an ended round goes
        let mut old = vec![(now - std::time::Duration::from_secs(5), shot(Ammo::Bullet, Outcome::Hit))];
        keep(&mut old, MOST_CASINGS);
        assert!(old.is_empty());
    }
}
