//! Special attacks: what each one shows. In three parts:
//!
//! * **The name over the attacker** (a port): as a special's swing starts the original names it over the one who
//!   makes it (Gamecode FUN_1003c7a6: FUN_10011171 with the colour 0xd of the table at 0x10157b08, the green 0x00f000;
//!   the same floating text as the fight's amounts, effect 0x2f5a). The bow's special attack has none. [`Special::name`].
//! * **Its own animation**: Brawl and Dimach swing their own item's, not the weapon's (FUN_1003c7a6: FUN_10068c19
//!   gives the special's item; its class 0x23 or 0x24 is in no template, so its class 0xb is played): Brawl's item
//!   plays `unarmed-twopunch`, Dimach's `unarmed-palmpunch-double`. [`Special::own_item`].
//! * **Its own look** (this client's own, as the gun fire and the blades of light are; the user, 2026-12-22: "I know
//!   there's no effects/animations for specials I'd love to add those"). A gun's special marks its rounds
//!   (`gunfire::Fired::special`): Aimed Shot, Fling Shot, Burst, Full Auto and the bow's are drawn there. A melee
//!   special's hit is a [`Strike`] on the target, and Dimach gathers a light on the hands first ([`charge`]).
//!
//! The original's switches hide the looks as they hide the gun fire: the muzzle flashes the gathering light, the
//! tracers the strikes.

use crate::gunfire::{add, chance, cross, facing, length, sub, times, End};
use mao_formats::model::Matrix;
use mao_render::Particle;

/// A special attack, by its skill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Special {
    Burst,
    FullAuto,
    AimedShot,
    FlingShot,
    FastAttack,
    SneakAttack,
    Backstab,
    Brawl,
    Dimach,
    Bow,
}

/// The colour of a special's name over its attacker: the original's index 0xd, with the alpha full.
pub const NAME_COLOUR: u32 = 0xff00_f000;

impl Special {
    /// By the skill's stat, as the server names a special (`SpecialAttackInfo`, `CharSecSpecAttack`).
    pub fn of_stat(stat: u32) -> Option<Special> {
        Some(match stat {
            148 => Special::Burst,
            167 => Special::FullAuto,
            151 => Special::AimedShot,
            150 => Special::FlingShot,
            147 => Special::FastAttack,
            146 => Special::SneakAttack,
            489 => Special::Backstab,
            142 => Special::Brawl,
            144 => Special::Dimach,
            121 => Special::Bow,
            _ => return None,
        })
    }

    /// By the class its swing is made with (FUN_1003c7a6, `mao_formats::item::special_class`).
    pub fn of_class(class: u32) -> Option<Special> {
        Some(match class {
            0x16 => Special::Burst,
            0x17 => Special::FullAuto,
            0x15 => Special::AimedShot,
            0x1c => Special::FlingShot,
            0x19 => Special::FastAttack,
            0x1d => Special::SneakAttack,
            0x89 => Special::Backstab,
            0x23 => Special::Brawl,
            0x24 => Special::Dimach,
            0x87 => Special::Bow,
            _ => return None,
        })
    }

    /// What floats over the attacker; none for the bow's special, as in the original.
    pub fn name(self) -> Option<&'static str> {
        Some(match self {
            Special::Burst => "Burst!",
            Special::FullAuto => "Full Auto!",
            Special::AimedShot => "Aimed Shot!",
            Special::FlingShot => "Fling Shot!",
            Special::FastAttack => "Fast Attack!",
            Special::SneakAttack => "Sneak Attack!",
            Special::Backstab => "Backstab!",
            Special::Brawl => "Brawl!",
            Special::Dimach => "Dimach!",
            Special::Bow => return None,
        })
    }

    /// Whether its hit is a blow on the target ([`Strike`]), not a gun's round.
    pub fn melee(self) -> bool {
        matches!(self, Special::FastAttack | Special::SneakAttack | Special::Backstab | Special::Brawl | Special::Dimach)
    }

    /// The special's own item, which it swings in place of the weapon: its skill's stat, by which the server lists
    /// the item for one's own character, and the item every character has for it (templates 0x11294 and 0xa431, as
    /// the server's lists name them), taken where no list tells.
    pub fn own_item(self) -> Option<(u32, u32)> {
        match self {
            Special::Brawl => Some((142, 0x11294)),
            Special::Dimach => Some((144, 0xa431)),
            _ => None,
        }
    }

    /// How many blows of its animation show a strike: Brawl's two punches, one of every other.
    pub fn strikes(self) -> u8 {
        if self == Special::Brawl { 2 } else { 1 }
    }
}

/// A melee special's hit, as the network thread tells it where the blow is heard: who hit whom (and where the target
/// stands: world, Z up; none when it is not known), with which hand's weapon, and the colour of a blade of light in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Struck {
    pub attacker: u32,
    pub target: u32,
    pub at: Option<[f32; 3]>,
    pub left: bool,
    pub special: Special,
    pub colour: Option<[u8; 3]>,
    pub seed: u32,
}

/// The hit of a melee special that did damage; none for one that did none, or for a gun's special.
pub fn struck(attacker: u32, target: (u32, Option<[f32; 3]>), slot: u32, special: Special, amount: i64, colour: Option<[u8; 3]>, seed: u32) -> Option<Struck> {
    (special.melee() && amount != 0).then_some(Struck { attacker, target: target.0, at: target.1, left: slot == 8, special, colour, seed })
}

/// A hit with its place found (world, Z up): where, and the level direction back toward the one who struck.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Strike {
    pub at: [f32; 3],
    pub back: [f32; 3],
    pub special: Special,
    pub colour: Option<[u8; 3]>,
    pub seed: u32,
}

/// Where a melee special lands: where a blade's hit does (`blade::resolve`: on the target's side toward the weapon).
pub fn resolve(s: &Struck, attacker: Option<End>, target: Option<End>) -> Option<Strike> {
    let like = crate::blade::Struck { attacker: s.attacker, target: s.target, at: s.at, left: s.left, colour: [0; 3], critical: false, seed: s.seed };
    crate::blade::resolve(&like, attacker, target).map(|spark| Strike { at: spark.at, back: spark.back, special: s.special, colour: s.colour, seed: s.seed })
}

/// A cut of light from `from` to `to`: soft dots drawn out along it, as a blade of light's bar.
fn cut(from: [f32; 3], to: [f32; 3], wide: f32, colour: [f32; 4], blended: bool, out: &mut Vec<Particle>) {
    let d = sub(to, from);
    let n = ((length(d) / 0.1).ceil() as usize).clamp(3, 12);
    let step = times(d, 1.0 / (n + 1) as f32);
    let colour = [colour[0], colour[1], colour[2], colour[3] / 1.37];
    out.extend((1..=n).map(|k| Particle { up: times(step, 1.5), blended, ..Particle::dot(add(from, times(step, k as f32)), wide, colour) }));
}

impl Strike {
    /// How long the strike shows, in seconds.
    pub fn lasts(&self) -> f32 {
        match self.special {
            Special::FastAttack => 0.3,
            Special::SneakAttack | Special::Backstab => 0.55,
            Special::Brawl => 0.45,
            Special::Dimach => 0.6,
            _ => 0.0,
        }
    }

    /// What the strike shows `age` seconds after it landed.
    ///
    /// * Fast Attack: two cuts crossing on the target, the second a twentieth of a second after the first, each
    ///   fading over fifteen hundredths; eight sparks thrown back. In the blade's colour when it is one of light.
    /// * Sneak Attack, Backstab: a dark cut across the target (Backstab's steeper and longer) that stays a third of a
    ///   second, a thin red line in it for the first tenth, and dark drops falling from it (eight; Backstab twelve).
    /// * Brawl: a blunt flash, four short rays, and a ring of twelve motes of dust opening level round the blow.
    /// * Dimach: a flash, a level ring of twenty-four motes opening to a metre and a half, and eight motes rising.
    pub fn particles(&self, age: f32) -> Vec<Particle> {
        let mut out = Vec::new();
        if !(0.0..self.lasts()).contains(&age) || !self.at.iter().chain(&self.back).all(|x| x.is_finite()) {
            return out;
        }
        let side = cross(self.back, [0.0, 0.0, 1.0]);
        let side = if length(side) > 1e-3 { times(side, 1.0 / length(side)) } else { [1.0, 0.0, 0.0] };
        let face = add(self.at, times(self.back, 0.04));
        // (a direction across the target, tilted by `tilt` radians from the level)
        let across = |tilt: f32| add(times(side, tilt.cos()), [0.0, 0.0, tilt.sin()]);
        match self.special {
            Special::FastAttack => {
                let c = self.colour.map_or([1.0, 1.0, 1.0], |c| c.map(|x| 0.5 + x as f32 / 510.0));
                let lean = 0.6 + chance(self.seed, 500) * 0.4;
                for (k, tilt) in [lean, -lean].into_iter().enumerate() {
                    let since = age - k as f32 * 0.05;
                    if (0.0..0.15).contains(&since) {
                        let half = times(across(tilt), 0.32);
                        cut(sub(face, half), add(face, half), 0.04, [c[0], c[1], c[2], 1.0 - since / 0.15], false, &mut out);
                    }
                }
                let fade = 1.0 - age / self.lasts();
                for k in 0..8u32 {
                    let (a, b, f) = (chance(self.seed, 510 + k * 3) - 0.5, chance(self.seed, 511 + k * 3) - 0.5, chance(self.seed, 512 + k * 3));
                    let v = add(times(self.back, 1.0 + 2.0 * f), add(times(side, a * 5.0), [0.0, 0.0, b * 4.0 + 1.0]));
                    out.push(Particle::dot(add(add(self.at, times(v, age)), [0.0, 0.0, -4.9 * age * age]), 0.055, [c[0], c[1], c[2], fade]));
                }
            }
            Special::SneakAttack | Special::Backstab => {
                let deep = self.special == Special::Backstab;
                let tilt = if deep { 1.1 } else { 0.35 } * if chance(self.seed, 520) < 0.5 { -1.0 } else { 1.0 };
                let half = times(across(tilt), if deep { 0.42 } else { 0.34 });
                // (the cut opens along its length in four hundredths of a second, then stays and fades)
                let open = (age / 0.04).min(1.0);
                let to = add(sub(face, half), times(half, 2.0 * open));
                let stay = (1.0 - ((age - 0.33) / (self.lasts() - 0.33)).max(0.0)).clamp(0.0, 1.0);
                cut(sub(face, half), to, 0.05, [0.03, 0.0, 0.01, 0.85 * stay], true, &mut out);
                if age < 0.1 {
                    cut(sub(face, half), to, 0.018, [0.9, 0.08, 0.1, 1.0 - age / 0.1], false, &mut out);
                }
                for k in 0..if deep { 12u32 } else { 8 } {
                    let (a, f, late) = (chance(self.seed, 530 + k * 3) * 2.0 - 1.0, chance(self.seed, 531 + k * 3), chance(self.seed, 532 + k * 3) * 0.12);
                    let since = age - late;
                    if since < 0.0 {
                        continue;
                    }
                    let from = add(face, times(half, a));
                    let v = add(times(self.back, 0.3 + 0.5 * f), times(side, (f - 0.5) * 0.6));
                    let at = add(add(from, times(v, since)), [0.0, 0.0, -4.9 * since * since]);
                    out.push(Particle { blended: true, ..Particle::dot(at, 0.035, [0.35, 0.0, 0.02, 0.9 * stay]) });
                }
            }
            Special::Brawl => {
                if age < 0.08 {
                    let fade = 1.0 - age / 0.08;
                    out.push(facing("flare.png", 0.0, face, 0.55, [1.0, 0.95, 0.8, 0.9 * fade]));
                    for k in 0..4u32 {
                        let tilt = k as f32 * std::f32::consts::FRAC_PI_2 + 0.5 + chance(self.seed, 540) * 1.5;
                        let ray = across(tilt);
                        cut(add(face, times(ray, 0.1)), add(face, times(ray, 0.1 + 0.3 * (0.4 + 0.6 * (age / 0.08)))), 0.03, [1.0, 0.95, 0.8, fade], false, &mut out);
                    }
                }
                let t = age / self.lasts();
                let (ease, fade) = (1.0 - (1.0 - t) * (1.0 - t), 1.0 - t);
                for k in 0..12u32 {
                    let a = (k as f32 + chance(self.seed, 550 + k)) * std::f32::consts::TAU / 12.0;
                    let v = add(times(side, a.cos()), times(self.back, a.sin()));
                    let at = add(add(self.at, times(v, 0.1 + 0.55 * ease)), [0.0, 0.0, 0.12 * ease]);
                    out.push(Particle { blended: true, ..Particle::dot(at, 0.09 + 0.1 * ease, [0.55, 0.5, 0.42, 0.45 * fade]) });
                }
            }
            Special::Dimach => {
                let t = age / self.lasts();
                let (ease, fade) = (1.0 - (1.0 - t) * (1.0 - t), 1.0 - t);
                const LIGHT: [f32; 3] = [1.0, 0.9, 0.6];
                if age < 0.1 {
                    let f = 1.0 - age / 0.1;
                    out.push(facing("flare.png", 0.0, face, 0.9, [LIGHT[0], LIGHT[1], LIGHT[2], f]));
                    out.push(facing("flare.png", 0.0, face, 0.35, [1.0, 1.0, 1.0, f]));
                }
                for k in 0..24u32 {
                    let a = k as f32 * std::f32::consts::TAU / 24.0 + chance(self.seed, 560) * 0.26;
                    let v = add(times(side, a.cos()), times(self.back, a.sin()));
                    out.push(Particle::dot(add(self.at, times(v, 0.15 + 1.35 * ease)), 0.09, [LIGHT[0], LIGHT[1], LIGHT[2], fade]));
                }
                for k in 0..8u32 {
                    let (a, f) = (chance(self.seed, 570 + k * 2) * std::f32::consts::TAU, chance(self.seed, 571 + k * 2));
                    let v = add(times(side, a.cos() * 0.4), times(self.back, a.sin() * 0.4));
                    out.push(Particle::dot(add(add(self.at, times(v, ease)), [0.0, 0.0, (0.6 + f) * age]), 0.05, [1.0, 1.0, 0.9, fade]));
                }
            }
            _ => {}
        }
        out
    }
}

/// Drops the strikes that have ended.
pub fn keep(strikes: &mut Vec<(std::time::Instant, Strike)>) {
    strikes.retain(|(began, s)| began.elapsed().as_secs_f32() < s.lasts());
}

/// How long after it was told a melee special's blow is shown at the latest, when its swing brought no attack note
/// (the two-handed weapons' Sneak Attack has none), in seconds; and Dimach's, whose blow lands a second and a half
/// into its swing.
pub const LATEST: f32 = 0.7;
pub const LATEST_DIMACH: f32 = 1.8;

/// How long Dimach's light gathers on the hands, in seconds: its blow lands a second and a half into its swing.
pub const CHARGE: f32 = 1.7;

/// Dimach's light on the hands of the one who swings it, `age` seconds after the swing began: on each hand among the
/// body's frames (the server's frame, Y up) a glow that grows for the first eight tenths of a second (its swing is
/// played at up to twice its speed, and its blow then lands there) and is gone by the end, with three motes drawn in
/// to it.
pub fn charge(frames: &[(String, Matrix)], age: f32, seed: u32) -> Vec<Particle> {
    let mut out = Vec::new();
    if !(0.0..CHARGE).contains(&age) {
        return out;
    }
    let grown = (age / 0.8).min(1.0);
    let fade = ((CHARGE - age) / 0.2).clamp(0.0, 1.0);
    for (hand, name) in crate::gunfire::HANDS.iter().enumerate() {
        let Some((_, m)) = frames.iter().find(|(n, _)| n == name) else { continue };
        let at = [m[12], m[14], m[13]];
        if !at.iter().all(|x| x.is_finite()) {
            continue;
        }
        out.push(facing("flare.png", 0.0, at, 0.12 + 0.3 * grown, [1.0, 0.9, 0.6, 0.75 * grown * fade]));
        out.push(facing("flare.png", 0.0, at, 0.05 + 0.1 * grown, [1.0, 1.0, 1.0, 0.8 * grown * fade]));
        for k in 0..3u32 {
            // (each mote falls in to the hand over four tenths of a second, again and again)
            let phase = (age / 0.4 + chance(seed, 580 + k + 3 * hand as u32)).fract();
            let a = chance(seed, 590 + k + 3 * hand as u32) * std::f32::consts::TAU + age * 5.0;
            let r = 0.3 * (1.0 - phase);
            out.push(Particle::dot(add(at, [a.cos() * r, a.sin() * r, (phase - 0.5) * 0.2]), 0.04, [1.0, 0.9, 0.6, phase * fade]));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The specials by their stats and by their swings' classes, as `mao_formats::item::special_class` pairs them.
    #[test]
    fn kinds_follow_the_stat_and_the_class() {
        for stat in [148u32, 167, 151, 150, 147, 146, 489, 142, 144, 121] {
            let special = Special::of_stat(stat).unwrap();
            let (class, own) = mao_formats::item::special_class(stat).unwrap();
            assert_eq!(Special::of_class(class), Some(special), "{stat}");
            // (the ones that take their own item: Brawl and Dimach have one here; the bow's is not known)
            assert_eq!(special.own_item().is_some(), own && special != Special::Bow, "{stat}");
        }
        assert_eq!(Special::of_stat(100), None);
        assert_eq!(Special::of_class(0xb), None);
        assert_eq!(Special::Brawl.own_item(), Some((142, 0x11294)));
        assert_eq!(Special::Dimach.own_item(), Some((144, 0xa431)));
    }

    /// FUN_1003c7a6's names: one for each special but the bow's.
    #[test]
    fn every_special_but_the_bows_has_a_name() {
        assert_eq!(Special::Burst.name(), Some("Burst!"));
        assert_eq!(Special::Dimach.name(), Some("Dimach!"));
        assert_eq!(Special::Bow.name(), None);
        assert_eq!(NAME_COLOUR, 0xff00f000);
    }

    fn strike(special: Special) -> Strike {
        Strike { at: [5.0, 6.0, 1.2], back: [0.0, -1.0, 0.0], special, colour: None, seed: 11 }
    }

    /// Only a melee special that did damage strikes.
    #[test]
    fn only_a_melee_special_that_hit_strikes() {
        let at = (2, Some([1.0, 2.0, 3.0]));
        assert_eq!(struck(1, at, 6, Special::Burst, 50, None, 1), None);
        assert_eq!(struck(1, at, 6, Special::Brawl, 0, None, 1), None);
        let s = struck(1, at, 8, Special::Brawl, 50, None, 1).unwrap();
        assert!(s.left && s.special == Special::Brawl && s.target == 2);
        assert_eq!(Special::Brawl.strikes(), 2);
        assert_eq!(Special::Dimach.strikes(), 1);
    }

    /// Each melee special shows something while it lasts, near where it landed, and nothing after; a gun's nothing.
    #[test]
    fn a_strike_shows_near_its_place_while_it_lasts() {
        for special in [Special::FastAttack, Special::SneakAttack, Special::Backstab, Special::Brawl, Special::Dimach] {
            let s = strike(special);
            assert!(s.lasts() > 0.0);
            for age in [0.0, 0.03, s.lasts() * 0.5, s.lasts() * 0.95] {
                let p = s.particles(age);
                assert!(!p.is_empty(), "{special:?} at {age}");
                for q in &p {
                    assert!(q.position.iter().all(|x| x.is_finite()) && q.colour.iter().all(|x| x.is_finite() && *x >= 0.0), "{special:?}");
                    assert!(length(sub(q.position, s.at)) < 2.5, "{special:?} at {age}: {:?}", q.position);
                }
            }
            assert!(s.particles(s.lasts()).is_empty() && s.particles(-0.1).is_empty());
            assert!(Strike { at: [f32::NAN, 0.0, 0.0], ..s }.particles(0.05).is_empty());
        }
        assert!(strike(Special::Burst).particles(0.0).is_empty());
    }

    /// Fast Attack's second cut comes a twentieth of a second after the first; the sneak's cut is dark (blended, not
    /// added to the picture) and Backstab's has more drops.
    #[test]
    fn the_cuts_are_their_specials() {
        let bars = |s: &Strike, age: f32| s.particles(age).iter().filter(|p| p.up != [0.0; 3]).count();
        let fast = strike(Special::FastAttack);
        assert!(bars(&fast, 0.07) > bars(&fast, 0.02), "the second cut joins the first");
        let sneak = strike(Special::SneakAttack);
        assert!(sneak.particles(0.2).iter().filter(|p| p.up != [0.0; 3]).all(|p| p.blended && p.colour[0] < 0.1));
        let drops = |s: &Strike| s.particles(0.2).iter().filter(|p| p.up == [0.0; 3]).count();
        assert_eq!((drops(&sneak), drops(&strike(Special::Backstab))), (8, 12));
        // (a blade of light gives the fast attack's cuts its colour)
        let blue = Strike { colour: Some([0, 0, 255]), ..fast };
        assert!(blue.particles(0.02).iter().all(|p| p.colour[2] > p.colour[0]));
    }

    /// Dimach's ring opens level round the blow, to a metre and a half.
    #[test]
    fn dimachs_ring_opens_level() {
        let s = strike(Special::Dimach);
        let ring = |age: f32| -> Vec<f32> { s.particles(age).iter().filter(|p| p.size == 0.09).map(|p| { assert!((p.position[2] - s.at[2]).abs() < 1e-4); length(sub(p.position, s.at)) }).collect() };
        assert_eq!(ring(0.3).len(), 24);
        assert!(ring(0.05)[0] < ring(0.3)[0] && ring(0.59)[0] > 1.4 && ring(0.59)[0] <= 1.5);
    }

    /// `MAO_GAME`: Brawl's and Dimach's own items have no animation for their specials' classes and one for the plain
    /// attack, which FUN_1003c7a6 then plays: `unarmed-twopunch` (0x40c) and `unarmed-palmpunch-double` (0xa3).
    #[test]
    fn the_fists_items_have_their_own_swings() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        for (special, class, action, file) in [(Special::Brawl, 0x23, 0x40c, "unarmed-twopunch"), (Special::Dimach, 0x24, 0xa3, "unarmed-palmpunch-double")] {
            let (_, item) = special.own_item().unwrap();
            let data = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: item }).unwrap().unwrap();
            assert!(mao_formats::item::weapon_actions_as(&data, 6, class, false).is_empty());
            assert_eq!(mao_formats::item::weapon_actions_as(&data, 6, 0xb, false), vec![action]);
            assert_eq!(mao_formats::appearance::action_name(action).map(|a| a.0), Some(file));
        }
    }

    /// The gathering light is on both hands, grows, and is gone when its time is over; a body without hands has none.
    #[test]
    fn dimach_gathers_on_both_hands() {
        let at = |x: f32, y: f32, z: f32| [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0];
        let frames = vec![(crate::gunfire::HANDS[0].to_string(), at(0.3, 1.2, 0.1)), (crate::gunfire::HANDS[1].to_string(), at(-0.3, 1.2, 0.1))];
        let early = charge(&frames, 0.2, 5);
        let late = charge(&frames, 0.8, 5);
        assert_eq!(early.len(), 10);
        // (the frames' y is up: the hands are 1.2 over the ground, 0.3 to each side)
        assert!(early.iter().any(|p| (p.position[0] - 0.3).abs() < 0.01 && (p.position[2] - 1.2).abs() < 0.01));
        assert!(early.iter().any(|p| (p.position[0] + 0.3).abs() < 0.01));
        assert!(late[0].size > early[0].size && late[0].colour[3] > early[0].colour[3]);
        assert!(charge(&frames, CHARGE, 5).is_empty() && charge(&[], 0.5, 5).is_empty());
    }
}
