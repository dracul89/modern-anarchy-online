//! Item templates: the objects of type 0xf4254, one per item id (the low or
//! high id of an inventory entry). Little-endian words: the type, the
//! instance, 1000000, the identity type (0xc74e), then (stat, value) pairs,
//! then a word holding the name's length (low half) and the description's
//! (high half), then the two strings. Among the stats: 79 is the icon (a
//! 48x48 texture of type 0xf6958, by instance) and 12 the item's mesh (type
//! 0xf6952).

/// The object type of an item template.
pub const TEMPLATE: u32 = 0xf4254;
/// The database type of nano programs: the same record shape as an item's.
pub const NANO_TEMPLATE: u32 = 0xfde85;
/// The texture type of an item's icon.
pub const ICON_TYPE: u32 = 0xf6958;

/// The stat keys this client reads.
pub mod stat {
    pub const MESH: u32 = 12;
    pub const ICON: u32 = 79;
    /// The picture a running nano shows as an effect (`EffectIcon`): the NCU lists' icon, not [`ICON`].
    pub const EFFECT_ICON: u32 = 183;
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Item {
    pub id: u32,
    pub name: String,
    pub description: String,
    /// (stat, value) pairs as stored.
    pub stats: Vec<(u32, u32)>,
}

/// The "modify a stat" effects in an item template's trailing tables: `(stat, amount)`. In the tables each such
/// spell (type 0xcf35) is ten little-endian words, `0xcf35, 0, 4, 0, 1, 0, 2, 9, stat, amount`, found in the
/// events that apply when the item is worn. Read from the items' templates and checked against the original's
/// `N3Msg_GetSkill` (see `docs/STAT_ENGINE.md`): the sleeves "Strong Armor Sleeves" give 230 melee AC, 250
/// projectile AC and so on. Effects of other spell types (and their requirements) are not read.
pub fn modifiers(template: &[u8]) -> Vec<(u32, i32)> {
    // The tables follow the text, so they are not aligned to the record's words: look at every byte offset.
    const HEAD: [u32; 8] = [0xcf35, 0, 4, 0, 1, 0, 2, 9];
    let mut head = Vec::with_capacity(32);
    for w in HEAD {
        head.extend_from_slice(&w.to_le_bytes());
    }
    let mut out = Vec::new();
    let mut at = 0;
    while at + 40 <= template.len() {
        if template[at..at + 32] == head[..] {
            let word = |o: usize| u32::from_le_bytes(template[at + o..at + o + 4].try_into().unwrap());
            out.push((word(32), word(36) as i32));
            at += 40;
        } else {
            at += 1;
        }
    }
    out
}

/// Like [`modifiers`], but also the records with requirements, `0xcf35, 0, 4, N, (stat, value, operator) x N, 1, 0, 2, 9, stat,
/// amount`, kept when every requirement holds for `level` (the only requirement stat seen is the level, stat 0x36; operator 1 is
/// "below" and 2 is "above" (strictly: the operators are the original's `LessThan` and `GreaterThan`), from the two records of
/// item template 281199: +200 below level 201, +500 above 200).
/// Requirements on other stats, or with other operators, are not known to hold, so those records are left out.
pub fn modifiers_at(template: &[u8], level: i64) -> Vec<(u32, i32)> {
    modifiers_with(template, level, &[2, 3])
}

/// The same for a nano program: its buffs carry the third word of the record's tail (`1, 0, x, 9`) as 1, 2 or 3 (checked
/// against the live client: 2 and 3 for 51 effects of 8 buffs, 1 for Mongo's Kraken's +20000 health).
pub fn nano_modifiers_at(template: &[u8], level: i64) -> Vec<(u32, i32)> {
    modifiers_with(template, level, &[1, 2, 3])
}

fn modifiers_with(template: &[u8], level: i64, tails: &[u32]) -> Vec<(u32, i32)> {
    const FLAT: u32 = 0xcf35;
    /// Spell type 0xcf14 (53012): a second flat modify-stat form, seen in the weapon-enhancement nanos (stats 278-282, 311, 317 +5), whose
    /// effects appear in the character's modifier map like 0xcf35's.
    const FLAT_B: u32 = 0xcf14;
    /// Spell type 0xcfb7: the amount is the level times the spell's value over 200, cut toward zero (`FUN_100a8d0b`; the
    /// original's own spell records show it: 16 at level 220 gives 17, 36 gives 39, -6 gives -6).
    const SCALED: u32 = 0xcfb7;
    let word = |at: usize| u32::from_le_bytes(template[at..at + 4].try_into().unwrap());
    let mut out = Vec::new();
    let mut at = 0;
    while at + 40 <= template.len() {
        if (word(at) == FLAT || word(at) == FLAT_B || word(at) == SCALED) && word(at + 4) == 0 && word(at + 8) == 4 && word(at + 12) < 8 {
            let n = word(at + 12) as usize;
            let tail = at + 16 + 12 * n;
            if tail + 24 <= template.len() && [word(tail), word(tail + 4), word(tail + 12)] == [1, 0, 9] && tails.contains(&word(tail + 8)) {
                let holds = (0..n).all(|i| {
                    let (stat, value, op) = (word(at + 16 + 12 * i), word(at + 20 + 12 * i) as i64, word(at + 24 + 12 * i));
                    stat == 0x36 && match op {
                        1 => level < value,
                        2 => level > value,
                        _ => false,
                    }
                });
                if holds {
                    let value = word(tail + 20) as i32;
                    let amount = if word(at) == SCALED { (level as f64 * value as f64 / 200.0).trunc() as i32 } else { value };
                    out.push((word(tail + 16), amount));
                }
                at = tail + 24;
                continue;
            }
        }
        at += 1;
    }
    out
}

/// The nano line (stat `NanoStrain`) of the polymorph programs.
pub const POLYMORPH_STRAIN: u32 = 223;

/// The creature a polymorph program turns its target into: the argument of its `ChangeMesh` spell (type `0xcf44`), an NPC template
/// (type `0xfde97`). Spell records read `type, 0, 4, n, n criteria of three words, 1, 0, x, 9`, then the arguments.
pub fn polymorph_template(template: &[u8]) -> Option<u32> {
    let word = |at: usize| u32::from_le_bytes(template[at..at + 4].try_into().unwrap());
    (0..template.len().saturating_sub(40)).find_map(|at| {
        if word(at) != 0xcf44 || word(at + 4) != 0 || word(at + 8) != 4 || word(at + 12) >= 4 {
            return None;
        }
        let tail = at + 16 + 12 * word(at + 12) as usize;
        (tail + 20 <= template.len() && word(tail) == 1 && word(tail + 12) == 9).then(|| word(tail + 16))
    })
}

/// The body a vehicle program's spells are tested against: the stats its `ChangeMesh` criteria read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Body {
    /// Stat 4 `Breed`, stat 59 `Sex` and stat 12 `Mesh` (the body's CAT mesh instance).
    pub breed: u32,
    pub sex: u32,
    pub mesh: u32,
}

/// The `ChangeMesh` spells (type `0xcf44`) of a program, as (criteria, NPC template): spell records read `type, 0, 4, n, n
/// criteria (stat, value, operator), 1, 0, x, 9`, then the arguments, the template first.
fn change_mesh_spells(template: &[u8]) -> Vec<(Vec<(u32, u32, u32)>, u32)> {
    let word = |at: usize| u32::from_le_bytes(template[at..at + 4].try_into().unwrap());
    (0..template.len().saturating_sub(40))
        .filter_map(|at| {
            if word(at) != 0xcf44 || word(at + 4) != 0 || word(at + 8) != 4 || word(at + 12) >= 16 {
                return None;
            }
            let n = word(at + 12) as usize;
            let tail = at + 16 + 12 * n;
            if tail + 20 > template.len() || word(tail) != 1 || word(tail + 12) != 9 {
                return None;
            }
            Some(((0..n).map(|i| (word(at + 16 + 12 * i), word(at + 20 + 12 * i), word(at + 24 + 12 * i))).collect(), word(tail + 16)))
        })
        .collect()
}

/// Whether a body meets a spell's criteria, read in reverse Polish order as the item actions' are (see [`Action`]): a comparison
/// (operator 0, equal) pushes its result, operator 3 ORs and 4 ANDs the two before it. Stats other than the body's are not known
/// and compare false (stat 359 `MonsterData` among them: the body is not on the vehicle yet).
fn body_meets(criteria: &[(u32, u32, u32)], body: &Body) -> bool {
    let mut stack: Vec<bool> = Vec::new();
    for &(stat, value, operator) in criteria {
        match operator {
            3 | 4 if stat == 0 => {
                let (Some(b), Some(a)) = (stack.pop(), stack.pop()) else { return false };
                stack.push(if operator == 3 { a || b } else { a && b });
            }
            0 => stack.push(match stat {
                4 => body.breed == value,
                59 => body.sex == value,
                12 => body.mesh == value,
                _ => false,
            }),
            _ => return false,
        }
    }
    stack.len() == 1 && stack[0]
}

/// The vehicle a program puts a body on: the NPC template (type `0xfde97`) of its `ChangeMesh` spell whose criteria the body
/// meets. The Phasefront programs carry one such spell per body. The hoverboards (270431, 270327, 284003) key them on stat 12
/// `Mesh`: the thin, the plain or the fat mesh of a breed and sex (robed or not), ORed, or stat 359 `MonsterData` already the
/// template; the hoverbikes (270836) on stat 4 `Breed` AND stat 59 `Sex`. The template's mesh is the rider and vehicle as one
/// CAT body (`Hoverboard_b_male.cir`, `Hoverbike_a_atrox_t9.cir`). The server applies the spell by setting `MonsterData`, and the
/// client then takes the template's mesh and animations (FUN_1005a3b1's case 0x167 → FUN_10052686 → FUN_10052271).
pub fn vehicle_template(template: &[u8], body: &Body) -> Option<u32> {
    change_mesh_spells(template).into_iter().find(|(criteria, _)| body_meets(criteria, body)).map(|(_, t)| t)
}

/// Whether a program changes its target's mesh by its body (see [`vehicle_template`]): one of its `ChangeMesh` spells has
/// criteria on the body (`Mesh`, `Breed` or `Sex`). A polymorph's has none.
pub fn is_vehicle_program(template: &[u8]) -> bool {
    change_mesh_spells(template).iter().any(|(criteria, _)| criteria.iter().any(|c| matches!(c.0, 4 | 12 | 59) && c.2 == 0))
}

/// Whether a program or a worn item lets its target fly: one of its spells is 0xcf92 (Gamecode's FUN_100a8107, which hands
/// the character's movement the action 0x1d, `SwitchToFlyModeTransitionAction_t`, when it is applied and 0x27,
/// `LeaveFlyModeTransitionAction_t`, when its list ends). The original flies in its fly mode (7, FUN_1006e4f8: falling off,
/// `Vehicle_t`'s orientation mode 4) meanwhile. The hoverbikes' programs have it (Phasefront Spectre 270836), a Ganimedes
/// jetpack (290215) and the Yalmahas (96088) in their wear event; the hoverboards' programs (Phantom 270431, Ghost 270327,
/// Chimera 284003) do not: a board rides over the ground. (Not the 0xcf4c with flag 2 all of these carry: FUN_100a7c79
/// only takes a state flag of stat 224 away, FUN_10044c71, and never touches the movement mode.)
pub fn grants_flight(template: &[u8]) -> bool {
    crate::spell::lists(template).iter().any(|(_, spells)| spells.iter().any(|s| s.kind == FLY_SPELL))
}

/// The spell that switches a character to fly mode and back (FUN_100a8107).
pub const FLY_SPELL: u32 = 0xcf92;

/// The event of an item's spells that run while it is worn (`Wear`).
pub const WEAR_EVENT: u32 = 14;

/// [`grants_flight`] for something worn: the spell is in its wear event, the list that runs while the item is on.
pub fn worn_grants_flight(template: &[u8]) -> bool {
    crate::spell::lists(template).iter().any(|(event, spells)| *event == WEAR_EVENT && spells.iter().any(|s| s.kind == FLY_SPELL))
}

/// The spells an item runs as it is worn, in their order: every list of the wear event (`e_SpellList_Equip`; chunks of one
/// event add up, Gamecode FUN_1000210d). Only these count while it is worn: an item's lists of being used, of its
/// vicinity or of personal buffs are other events.
pub fn wear_spells(template: &[u8]) -> Vec<crate::spell::Spell> {
    crate::spell::lists(template).into_iter().filter(|(event, _)| *event == WEAR_EVENT).flat_map(|(_, spells)| spells).collect()
}

/// What a spell of the wear list adds to a stat of its wearer, `(stat, amount)`: the executor FUN_100a5f4b's modifiers,
/// 0xcf35 and 0xcf14 the spell's value (FUN_100a517a) and 0xcfb7 the value at the wearer's level over 200, cut toward zero
/// (FUN_100a8d0b). A spell reaches the wearer with the target 2 ("On User") or 3 ("On Target": FUN_100026d0 gives it the
/// wearer); any other runs on the item. (The game's wear lists have no others that add to what a stat shows: none has
/// the percent types 0xcff5 and 0xcfc0, and the sets of stored stats, 0xcf22, 0xcf76 and 0xcf93, are the server's to tell.)
pub fn wear_modifier(spell: &crate::spell::Spell, level: i64) -> Option<(u32, i64)> {
    if !matches!(spell.stat(0x20), 2 | 3) {
        return None;
    }
    let value = spell.stat(39) as i64;
    let amount = match spell.kind {
        0xcf35 | 0xcf14 => value,
        0xcfb7 => (level as f64 * value as f64 / 200.0).trunc() as i64,
        _ => return None,
    };
    Some((spell.stat(0) as u32, amount))
}

/// The stats an item sets for as long as it is worn: its wear list's temporary sets (0xcf76: stat 0 to stat 39) that
/// have no criteria. The Yalmahas' set `Scale` (360) to 20. (One with criteria is left out: none was looked at.)
pub fn worn_sets(template: &[u8]) -> Vec<(u32, i32)> {
    let lists = crate::spell::lists(template);
    lists.iter().filter(|(e, _)| *e == WEAR_EVENT).flat_map(|(_, spells)| spells.iter()).filter(|s| s.kind == 0xcf76 && s.criteria.is_empty() && s.stat(0) > 0).map(|s| (s.stat(0) as u32, s.stat(39))).collect()
}

/// The craft a worn item or a program turns its wearer into, as (NPC template, body scale in percent): a spell list (`event`:
/// [`WEAR_EVENT`] of an item, 0 of a program) with a `ChangeMesh` (0xcf44) that has no criteria and a temporary set (0xcf76)
/// of stat 360 `Scale`. The Yalmahas: "Yalmaha XL" 96088 has template 99470 (`sleek_vehicle_cat.cir`, the whole craft with
/// no rider to be seen) at 20. The original's FUN_100a7aa2 sets stat 359 `MonsterData` to the template on a player whose
/// stat is still 0, and the stat's handler takes the template's mesh and animations (FUN_1005a3b1 case 0x167 → FUN_10052686);
/// FUN_100a95c7 sets the scale stat, which its handler holds to 20 at least (case 0x168), and the body is drawn at a
/// hundredth of it (`SetBodyScale`). (A polymorph program's `ChangeMesh` has no criteria either, but no scale with it:
/// [`polymorph_template`]. A hoverboard's or hoverbike's has criteria on the body: [`vehicle_template`].)
pub fn craft(template: &[u8], event: u32) -> Option<(u32, u32)> {
    let lists = crate::spell::lists(template);
    let spells = || lists.iter().filter(|(e, _)| *e == event).flat_map(|(_, spells)| spells.iter());
    let body = spells().find(|s| s.kind == 0xcf44 && s.criteria.is_empty()).map(|s| s.stat(39)).filter(|&t| t > 0)?;
    let scale = spells().find(|s| s.kind == 0xcf76 && s.stat(0) == 360).map(|s| s.stat(39))?;
    Some((body as u32, scale.max(20) as u32))
}

/// What an item's action needs: the item's trailing tables hold, after each event's spells, the actions' chunk: `22, 36`, the
/// number of actions as `(count + 1) * 0x3f1`, then each action: its kind (3 = use, 6 = wear, 8 = wield) and a criteria list,
/// `(n + 1) * 0x3f1`, then `n` criteria `(stat, value, operator)` in reverse Polish order (a comparison pushes its result,
/// operator 4 is AND and 3 is OR of the two before it). Operators: 0 equal, 1 less than, 2 greater than (strict: a requirement
/// of level 215 is stored as "level > 214"), 24 unequal, 22 bit-and; 93 is "has the perk".
///
/// Until 2026-11-15 only a chunk of one action was read (the third word taken for a marker, 2018): an item with two or more
/// had none, and nothing said what it asked (the Ganimedes Personal Jetpack's wield asks Vehicle Navigation, Airborne over
/// 80, and its use something else).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Action {
    pub kind: u32,
    pub criteria: Vec<(u32, i32, u32)>,
}

/// A class-to-values set of an item template (Gamecode FUN_1002b458 reads the chunks: `key, sub`, then for keys 0x0e and 0x12
/// the animation set into the item's +0x78 map, FUN_1007dae8, and for key 0x14 the sound set into +0x88, FUN_1007dc1e; both
/// `(n + 1) × 1009`, then n sets of `class, (k + 1) × 1009` and k words). The first chunk with `key`: `(class, words)`.
pub fn class_sets(template: &[u8], key: u32) -> Vec<(u32, Vec<u32>)> {
    let word = |at: usize| template.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let mut at = 0;
    while at + 12 <= template.len() {
        if word(at) == Some(key) && word(at + 4).is_some_and(|s| s <= 0x36) && word(at + 8).is_some_and(|c| c % 1009 == 0 && (2..=41).contains(&(c / 1009))) {
            let n = (word(at + 8).unwrap() / 1009 - 1) as usize;
            let mut sets = Vec::new();
            let mut p = at + 12;
            for _ in 0..n {
                let (Some(class), Some(count)) = (word(p), word(p + 4)) else { return sets };
                if count % 1009 != 0 || !(1..=41).contains(&(count / 1009)) {
                    return sets;
                }
                let k = (count / 1009 - 1) as usize;
                let values: Option<Vec<u32>> = (0..k).map(|j| word(p + 8 + 4 * j)).collect();
                let Some(values) = values else { return sets };
                sets.push((class, values));
                p += 8 + 4 * k;
            }
            return sets;
        }
        at += 1;
    }
    Vec::new()
}

/// An item template's skill lists (chunk 4: `4, 4, (lists + 1) * 1009`, each list `id, (pairs + 1) * 1009, (stat, value)...`;
/// the table Gamecode's FUN_10081625 looks a list up in): `(list, [(stat, value)])`. List 12 is the skills it attacks with
/// and 13 those it is defended against, each with its share in percent (`N3Msg_GetSkillToAttackString`,
/// `GetSkillToDefendString`); list 3 the skills it is used with (`GetSkillToUseString`).
pub fn skill_lists(template: &[u8]) -> Vec<(u32, Vec<(u32, i32)>)> {
    let word = |at: usize| template.get(at..at + 4).map(|b| u32::from_le_bytes(b.try_into().unwrap()));
    let valid = |c: Option<u32>, most: u32| c.is_some_and(|c| c % 1009 == 0 && (1..=most).contains(&(c / 1009)));
    let mut at = 0;
    while at + 12 <= template.len() {
        if word(at) == Some(4) && word(at + 4) == Some(4) && valid(word(at + 8), 21) && word(at + 8) != Some(1009) {
            let mut lists = Vec::new();
            let mut p = at + 12;
            for _ in 0..word(at + 8).unwrap() / 1009 - 1 {
                let (Some(list), count) = (word(p), word(p + 4)) else { return lists };
                if !valid(count, 41) {
                    return lists;
                }
                let n = (count.unwrap() / 1009 - 1) as usize;
                let pairs: Option<Vec<(u32, i32)>> = (0..n).map(|j| Some((word(p + 8 + 8 * j)?, word(p + 12 + 8 * j)? as i32))).collect();
                let Some(pairs) = pairs else { return lists };
                lists.push((list, pairs));
                p += 8 + 8 * n;
            }
            return lists;
        }
        at += 1;
    }
    Vec::new()
}

/// The kinds of weapon an item is, as bits (Gamecode FUN_1009cb07, which a wielded `WeaponItem_t` runs as it is set up,
/// FUN_1009cca2, into its word at +0x1f0; the character's EquippedWeapons, stat 274, is those of the two hands,
/// FUN_1006a61a): 2 when the item's AmmoType (420) is below 1 (a stat the template lacks reads 1234567890, so not),
/// then by the skills it attacks with (list 12, [`skill_lists`]) at a share of at least 50 (the ranged ones) or 51 (the
/// melee ones) percent: Bow 0xc, SMG 0x14, Grenade 0x4004, Heavy Weapons 4, Pistol 0x404, Assault Rifle 0x804, Rifle
/// 0x1004, Shotgun 0x2004, Ranged Energy 0x10004, Multi Ranged 0x8004; 1h Blunt 0x42, 1h Edged 0x22, 2h Blunt 0x102, 2h
/// Edged 0x82, Piercing 0x202, Melee Energy 0x4002; a skill at a smaller share adds nothing.
pub fn weapon_flags(template: &[u8]) -> u32 {
    let mut flags = 0u32;
    if Item::parse(template).and_then(|i| i.stat(420)).map_or(1234567890, |v| v as i32) < 1 {
        flags |= 2;
    }
    let lists = skill_lists(template);
    let Some((_, attack)) = lists.iter().find(|(list, _)| *list == 12) else { return flags };
    for &(skill, share) in attack {
        if skill == 0x6f {
            if share > 0x31 {
                flags |= 0xc;
            }
            continue;
        }
        let (bits, least) = match skill {
            0x72 => (0x14, 0x32),
            0x85 => (0x4004, 0x32),
            0x86 => (4, 0x32),
            0x6e => (0x10004, 0x32),
            0x6d => (0x8004, 0x32),
            0x67 => (0x22, 0x33),
            0x66 => (0x42, 0x33),
            0x69 => (0x82, 0x33),
            0x6b => (0x102, 0x33),
            0x68 => (0x4002, 0x33),
            0x6a => (0x202, 0x33),
            0x70 => (0x404, 0x33),
            0x74 => (0x804, 0x33),
            0x71 => (0x1004, 0x33),
            0x73 => (0x2004, 0x33),
            _ => continue,
        };
        if share >= least {
            flags |= bits;
        }
    }
    flags
}

#[cfg(test)]
#[test]
fn weapon_flags_read_the_attack_skills() {
    // (an SMG at 100 percent; the template has no stats, so no AmmoType, not a melee weapon)
    let smg: Vec<u8> = [4u32, 4, 2 * 1009, 12, 2 * 1009, 0x72, 100].iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(weapon_flags(&smg), 0x14);
    // (a pistol at 50 percent is short of its 51 and adds nothing; the SMG after it does)
    let short: Vec<u8> = [4u32, 4, 2 * 1009, 12, 3 * 1009, 0x70, 50, 0x72, 100].iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(weapon_flags(&short), 0x14);
    // (a bow at 40 percent adds nothing either)
    let bow: Vec<u8> = [4u32, 4, 2 * 1009, 12, 3 * 1009, 0x6f, 40, 0x70, 60].iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(weapon_flags(&bow), 0x404);
}

#[cfg(test)]
#[test]
fn reads_the_skill_lists() {
    // Greater Enforced Sloth's: defended against with Nano Resist and stat 54 at 90%, attacking with stats 131 and 122
    let words = [4u32, 4, 3 * 1009, 13, 3 * 1009, 0xa8, 0x5a, 0x36, 0x5a, 12, 3 * 1009, 0x83, 0x2f, 0x7a, 0x35, 6, 0x1b];
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(skill_lists(&bytes), vec![(13, vec![(0xa8, 90), (0x36, 90)]), (12, vec![(0x83, 47), (0x7a, 53)])]);
}

/// An item template's animation set (chunk 0x0e or 0x12): `(class, actions)`; class 0xb is the attack's.
pub fn anim_sets(template: &[u8]) -> Vec<(u32, Vec<u32>)> {
    let sets = class_sets(template, 0x12);
    if sets.is_empty() { class_sets(template, 0x0e) } else { sets }
}

/// What a weapon in place `slot` swings (class 0xb of the item's animation map, which `FUN_10045976` picks from at random): when
/// it is wielded `WeaponItem_t` (FUN_1009e84b) fills the map by its AnimSet stat (353) as FUN_1009d964 does: 0 small arms
/// (`smallarms-shot`, `-shotl` in the left hand, place 8), 1 a one-handed blade (slash, stab, slash; the left hand's), 2 a
/// two-handed blade (chop, downcut, slash, stab), 3 a rifle, 6 a bow, 7 `spell-sys`, 8 a bazooka; other sets keep what the
/// template's own animation set gives (the martial arts items' and the monsters' innate weapons' swings), as does an item
/// without the stat: the item's stat read (vtable +0x3c, FUN_10003d90) goes to its `StatHolder_t` at +0x34, whose getter
/// (FUN_1002e62b) gives 1234567890 for a stat it lacks, as its table is filled with (FUN_10009d97), and FUN_1009d964 leaves
/// the map alone for that. A crawling holder's variants: [`weapon_actions_as`].
pub fn attack_actions(template: &[u8], slot: u32) -> Vec<u32> {
    weapon_actions(template, slot, 0xb)
}

/// The actions of one class of a wielded weapon's animation map (see [`attack_actions`]): the classes FUN_1009d964 erases for the
/// weapon's AnimSet (FUN_10065b56) and fills (the draw 0x1a, the idle 0x10 and the holster 0x1b; the attack 0xb and the
/// specials' classes, 0x15 aimed shot, 0x16 burst, 0x17 full auto, 0x1c fling shot, 0x19 fast attack, 0x1d sneak attack; and
/// for the two-handed sets 0x27 to 0x2b, the start, stop, idle, walk and run with it), else the template's own (its animation
/// set, chunk 0x12 or 0x0e). A class erased and not filled has none. The holder standing: see [`weapon_actions_as`].
pub fn weapon_actions(template: &[u8], slot: u32, class: u32) -> Vec<u32> {
    weapon_actions_as(template, slot, class, false)
}

/// [`weapon_actions`] with the holder crawling or not: FUN_1009d964 takes the crawling variants when the holder's `WaitState`
/// (stat 430) is 14 as it fills the map (when the weapon is wielded, FUN_1009e84b, and again for places 6 and 8 as the movement
/// state changes, FUN_10068a17): sets 0, 1, 2 and 6 draw, idle and holster with 0xe7, 0xe9 and 0xe8; set 0 also attacks with
/// 0xeb (0xea in the left hand) for the attack, burst, aimed shot, full auto and fling shot; set 3 draws, idles and holsters
/// with 0xcd, 0xce and 0xcf and attacks with 0xd1 for all five. Sets 7 and 8 have none.
pub fn weapon_actions_as(template: &[u8], slot: u32, class: u32, crawling: bool) -> Vec<u32> {
    let left = slot == 8;
    let set = Item::parse(template).and_then(|i| i.stat(353));
    // (class, actions) as FUN_1009d964 inserts them, and the classes it erased first
    let (erased, filled): (&[u32], Vec<(u32, u32)>) = match set {
        Some(0) => {
            let (shot, burst, auto) = if left { (0x3f8, 0x3f9, 0x3fa) } else { (0x3f5, 0x3f6, 0x3f7) };
            (&[0x1a, 0x10, 0x1b, 0xb, 0x16, 0x15, 0x17, 0x1c], vec![(0x1a, 0x3f2), (0x10, 0x3f3), (0x1b, 0x3f4), (0xb, shot), (0x16, burst), (0x15, shot), (0x17, auto), (0x1c, shot)])
        }
        Some(1) => {
            let (slash, stab) = if left { (0x3ee, 0x3ef) } else { (0x3eb, 0x3ec) };
            (&[0x1a, 0x10, 0x1b, 0xb, 0x19, 0x1d], vec![(0x1a, 0x3e8), (0x10, 0x3e9), (0x1b, 0x3ea), (0xb, slash), (0xb, stab), (0xb, slash), (0x19, slash), (0x1d, stab)])
        }
        Some(2) => (&[0x1a, 0x10, 0x1b, 0xb, 0x1d, 0x19], vec![(0x1a, 0x3e8), (0x10, 0x3e9), (0x1b, 0x3ea), (0xb, 0x41a), (0xb, 0x41b), (0xb, 0x41c), (0xb, 0x41d), (0x1d, 0x41b), (0x19, 0x41d)]),
        Some(3) => (
            &[0x1a, 0x10, 0x1b, 0xb, 0x16, 0x17, 0x1c, 0x15, 0x27, 0x29, 0x28, 0x2a, 0x2b],
            vec![(0x1a, 0x3fc), (0x10, 0x3fd), (0x1b, 0x3fe), (0xb, 0x3ff), (0x16, 0x400), (0x17, 0x401), (0x1c, 0x3ff), (0x15, 0x3ff), (0x27, 0x41f), (0x29, 0x41e), (0x28, 0x420), (0x2a, 0x421), (0x2b, 0x422)],
        ),
        Some(6) => (&[0x1a, 0x10, 0x1b, 0xb, 0x27, 0x29, 0x28], vec![(0x1a, 0xb5), (0x10, 0xb6), (0x1b, 0xb8), (0x27, 0xb5), (0x29, 0xb6), (0x28, 0xb8), (0xb, 0xb7)]),
        Some(7) => (&[0x1a, 0x10, 0x1b, 0xb, 0x27, 0x29, 0x28], vec![(0x10, 0xcb), (0xb, 0xcb)]),
        Some(8) => (&[0x1a, 0x10, 0x1b, 0xb, 0x27, 0x29, 0x28, 0x2a, 0x2b], vec![(0x10, 0x424), (0xb, 0x426), (0x29, 0x424), (0x2a, 0x421), (0x2b, 0x422)]),
        _ => (&[], vec![]),
    };
    let filled = if crawling { crawling_variants(set, left, filled) } else { filled };
    if erased.contains(&class) {
        return filled.into_iter().filter(|(c, _)| *c == class).map(|(_, a)| a).collect();
    }
    anim_sets(template).into_iter().filter(|(c, _)| *c == class).flat_map(|(_, actions)| actions).collect()
}

/// FUN_1009d964's crawling branch over a set's standing actions (see [`weapon_actions_as`]).
fn crawling_variants(set: Option<u32>, left: bool, filled: Vec<(u32, u32)>) -> Vec<(u32, u32)> {
    let (draw, idle, holster, attack) = match set {
        Some(0) => (0xe7, 0xe9, 0xe8, Some(if left { 0xea } else { 0xeb })),
        Some(1 | 2 | 6) => (0xe7, 0xe9, 0xe8, None),
        Some(3) => (0xcd, 0xce, 0xcf, Some(0xd1)),
        _ => return filled,
    };
    filled
        .into_iter()
        .map(|(class, action)| match class {
            0x1a => (class, draw),
            0x10 => (class, idle),
            0x1b => (class, holster),
            0xb | 0x16 | 0x15 | 0x17 | 0x1c => (class, attack.unwrap_or(action)),
            _ => (class, action),
        })
        .collect()
}

/// The walk and run a wielded weapon sets on its holder (Gamecode FUN_1009cda2: `walk` and `run`, but a rifle, AnimSet 3,
/// `walk-2h` 0x421 and `run-2h` 0x422); `None` for the plain ones.
pub fn wielded_movement(template: &[u8]) -> Option<(u32, u32)> {
    (Item::parse(template).and_then(|i| i.stat(353)) == Some(3)).then_some((0x421, 0x422))
}

/// The animation class a special attack swings with (Gamecode FUN_1003c7a6, by the special's skill stat): 148 Burst 0x16, 167
/// Full Auto 0x17, 151 Aimed Shot 0x15, 150 Fling Shot 0x1c, 147 Fast Attack 0x19, 146 Sneak Attack 0x1d, 489 Backstab 0x89;
/// and Brawl (142, 0x23), Dimach (144, 0x24) and 121 (0x87), which take the special's own item rather than the weapon (`true`).
pub fn special_class(stat: u32) -> Option<(u32, bool)> {
    Some(match stat {
        148 => (0x16, false),
        167 => (0x17, false),
        151 => (0x15, false),
        150 => (0x1c, false),
        147 => (0x19, false),
        146 => (0x1d, false),
        489 => (0x89, false),
        142 => (0x23, true),
        144 => (0x24, true),
        121 => (0x87, true),
        _ => return None,
    })
}

pub fn actions(template: &[u8]) -> Vec<Action> {
    let word = |at: usize| u32::from_le_bytes(template[at..at + 4].try_into().unwrap());
    let mut out = Vec::new();
    let mut at = 0;
    while at + 20 <= template.len() {
        let actions = word(at + 8);
        if [word(at), word(at + 4)] == [22, 36] && actions % 0x3f1 == 0 && (2..=9).contains(&(actions / 0x3f1)) {
            // (every action of the chunk has to be whole, else these words are something else)
            let mut found = Vec::new();
            let mut p = at + 12;
            for _ in 0..actions / 0x3f1 - 1 {
                if p + 8 > template.len() {
                    break;
                }
                let (kind, count) = (word(p), word(p + 4));
                if count % 0x3f1 != 0 || !(2..=41).contains(&(count / 0x3f1)) || kind > 0xffff {
                    break;
                }
                let n = (count / 0x3f1 - 1) as usize;
                if p + 8 + 12 * n > template.len() {
                    break;
                }
                let criteria = (0..n).map(|k| (word(p + 8 + 12 * k), word(p + 12 + 12 * k) as i32, word(p + 16 + 12 * k))).collect();
                found.push(Action { kind, criteria });
                p += 8 + 12 * n;
            }
            if found.len() as u32 == actions / 0x3f1 - 1 {
                out.extend(found);
                at = p;
                continue;
            }
        }
        at += 1;
    }
    out
}

impl Item {
    pub fn parse(data: &[u8]) -> Option<Item> {
        let words: Vec<u32> = data.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        if words.len() < 6 || (words[0] != TEMPLATE && words[0] != NANO_TEMPLATE) {
            return None;
        }
        let printable = |bytes: &[u8]| bytes.iter().all(|&b| b >= 0x20 && b != 0x7f || matches!(b, 9 | 10 | 13));
        // The length word is the first one, after the stats, whose two halves
        // measure printable text that fills the rest of the record (the
        // description and the name; then the trailing tables).
        // The stats are pairs from word 4, so the length word sits at an even index.
        // The third pair is the stats' own head, 0x17 and their number plus one times 1009: the length word is looked
        // for past them. (Looked for from word 6 on, a stat's own words were taken for it: the launcher ammunition
        // box 302020 has stat 2 at 12500, read as a name two bytes long, 0xd4 and '0', which cut its stats short of
        // its icon. The user's box without a picture, 2026-11-24.)
        let first = match (words.get(6), words.get(7)) {
            (Some(0x17), Some(&n)) if n >= 1009 && n % 1009 == 0 && 8 + 2 * (n as usize / 1009 - 1) < words.len() => 8 + 2 * (n as usize / 1009 - 1),
            _ => 6,
        };
        for at in (first..words.len()).step_by(2) {
            let (name_len, description_len) = ((words[at] & 0xffff) as usize, (words[at] >> 16) as usize);
            let start = (at + 1) * 4;
            if name_len < 2 || name_len > 80 || description_len > 4000 || start + name_len + description_len > data.len() {
                continue;
            }
            let name = &data[start..start + name_len];
            let description = &data[start + name_len..start + name_len + description_len];
            if printable(name) && printable(description) && name.iter().any(|b| b.is_ascii_alphanumeric()) {
                let stats = words[4..at].chunks_exact(2).map(|p| (p[0], p[1])).collect();
                return Some(Item { id: words[1], name: String::from_utf8_lossy(name).into_owned(), description: String::from_utf8_lossy(description).into_owned(), stats });
            }
        }
        None
    }

    /// The icon texture's instance.
    pub fn icon(&self) -> Option<u32> {
        self.stat(stat::ICON)
    }

    pub fn stat(&self, key: u32) -> Option<u32> {
        self.stats.iter().find(|s| s.0 == key).map(|s| s.1)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `MAO_GAME`: the launcher ammunition box 302020, whose stat 2 at 12500 was taken for the lengths of a name two
    /// bytes long: it has its name, its fourteen stats and its icon. And over every item template, the stats' head
    /// says how many there are: none is cut short of them or runs past them by more than the pair that follows.
    #[test]
    fn a_stat_is_not_taken_for_the_names_length() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = crate::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let get = |n: u32| Item::parse(&db.get(crate::resource::Id { kind: TEMPLATE, instance: n }).unwrap().unwrap()).unwrap();
        let (flame, launcher) = (get(302019), get(302020));
        assert_eq!(flame.name, "Ammo: Box of Flamethrower Ammunition");
        assert!(launcher.name.starts_with("Ammo: Box of Launche"), "{}", launcher.name);
        assert!(launcher.stats.contains(&(2, 12500)) && launcher.icon() == Some(26692), "{:?}", launcher.stats);
        assert_eq!(launcher.stats.len(), flame.stats.len());
        let (mut seen, mut odd) = (0usize, Vec::new());
        for id in db.ids().unwrap().into_iter().flatten().filter(|i| i.kind == TEMPLATE) {
            let Some(item) = db.get(id).ok().flatten().as_deref().and_then(Item::parse) else { continue };
            seen += 1;
            if let Some(&(0x17, n)) = item.stats.get(1) {
                let told = (n / 1009) as usize;
                if n % 1009 == 0 && told >= 1 && !(told + 1..=told + 2).contains(&item.stats.len()) {
                    odd.push((id.instance, told, item.stats.len()));
                }
            }
        }
        assert!(seen > 100_000, "{seen}");
        assert!(odd.is_empty(), "{} templates with stats beside their head: {:?}", odd.len(), &odd[..odd.len().min(8)]);
    }

    /// Only the wear list counts, and only what reaches the wearer.
    #[test]
    fn what_is_worn_is_the_wear_list() {
        let spell = |kind: u32, target: u32, stat: u32, value: i32| [kind, 0, 4, 0, 1, 0, target, 9, stat, value as u32];
        let mut words = vec![2, WEAR_EVENT, 4 * 1009];
        words.extend(spell(0xcf35, 2, 16, 7));
        words.extend(spell(0xcf14, 3, 17, -3));
        // (this type has a third value of its own, spell stat 24)
        words.push(0);
        words.extend(spell(0xcf35, 1, 18, 9));
        // (a list of being used: not while worn)
        words.extend([2, 0, 2 * 1009]);
        words.extend(spell(0xcf35, 2, 19, 50));
        // (a second chunk of the wear event adds to the first)
        words.extend([2, WEAR_EVENT, 2 * 1009]);
        words.extend(spell(0xcfb7, 2, 20, 36));
        let template: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let spells = wear_spells(&template);
        assert_eq!(spells.len(), 4);
        let got: Vec<(u32, i64)> = spells.iter().filter_map(|s| wear_modifier(s, 220)).collect();
        assert_eq!(got, [(16, 7), (17, -3), (20, 39)]);
    }


    #[test]
    fn a_change_mesh_spell_names_the_creature() {
        // "Calia's Form: Wolf": cf44, 0, 4, 0 criteria, 1, 0, 2, 9, 0x768c
        let words = [0xcf35u32, 0, 4, 0, 1, 0, 2, 9, 5, 5, 0xcf44, 0, 4, 0, 1, 0, 2, 9, 0x768c, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(polymorph_template(&bytes), Some(0x768c));
        assert_eq!(polymorph_template(&bytes[..40]), None);
    }

    #[test]
    fn a_vehicle_spell_is_keyed_on_the_body() {
        // Phasefront Phantom - Beige (270431), its first two body spells: Mesh 17534 or 5907 or 17532 (or MonsterData already the
        // board) gives template 270044; the robed meshes 272944.
        let spell = |meshes: [u32; 3], board: u32| {
            let mut w = vec![0xcf44u32, 0, 4, 7, 12, meshes[0], 0, 12, meshes[1], 0, 0, 0, 3, 12, meshes[2], 0, 0, 0, 3, 359, board, 0, 0, 0, 3];
            w.extend([1, 0, 1, 9, board, 0]);
            w
        };
        let mut words = vec![0xcf35u32, 0, 4, 0, 1, 0, 1, 9, 156, 150];
        words.extend(spell([17534, 5907, 17532], 270044));
        words.extend(spell([17872, 17870, 17867], 272944));
        words.extend([0; 10]);
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        let body = |mesh: u32| Body { breed: 1, sex: 2, mesh };
        assert_eq!(vehicle_template(&bytes, &body(5907)), Some(270044));
        assert_eq!(vehicle_template(&bytes, &body(17867)), Some(272944));
        assert_eq!(vehicle_template(&bytes, &body(5927)), None);
        assert!(is_vehicle_program(&bytes));
        // Phasefront Spectre (270836), a hoverbike: Breed and Sex ANDed
        let bike = |breed: u32, sex: u32, t: u32| vec![0xcf44u32, 0, 4, 3, 4, breed, 0, 59, sex, 0, 0, 0, 4, 1, 0, 2, 9, t, 0];
        let mut words = bike(1, 2, 270812);
        words.extend(bike(4, 1, 270823));
        words.extend([0; 10]);
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(vehicle_template(&bytes, &Body { breed: 4, sex: 1, mesh: 5900 }), Some(270823));
        assert_eq!(vehicle_template(&bytes, &Body { breed: 1, sex: 3, mesh: 5927 }), None);
        // (a polymorph keys nothing on the body)
        let calia: Vec<u8> = [0xcf44u32, 0, 4, 0, 1, 0, 2, 9, 0x768c, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10].iter().flat_map(|w| w.to_le_bytes()).collect();
        assert!(!is_vehicle_program(&calia));
    }

    /// Item 0x4321c, "Dream Mesh Circuit", as the game's database holds it.
    /// (the stats' head, 0x17, tells the three stats that follow as their number plus one times 1009)
    fn circuit() -> Vec<u8> {
        let mut words: Vec<u32> = vec![TEMPLATE, 0x4321c, 1_000_000, 0xc74e, 4, 0xf, 0x17, 4 * 1009, 0x4a, 1, 0x4f, 0x249b2, 0xd3, 0x1b58, 0x15, 0x21];
        let (name, description) = ("Dream Mesh Circuit", "This circuit board is woven with the pulsing ether.");
        words.push(name.len() as u32 | (description.len() as u32) << 16);
        let mut bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(description.as_bytes());
        bytes.extend_from_slice(&[0, 0, 0, 0]);
        bytes
    }

    #[test]
    fn name_description_and_icon() {
        let item = Item::parse(&circuit()).unwrap();
        assert_eq!(item.id, 0x4321c);
        assert_eq!(item.name, "Dream Mesh Circuit");
        assert!(item.description.starts_with("This circuit board"));
        assert_eq!(item.icon(), Some(0x249b2));
    }

    #[test]
    fn other_objects_are_refused() {
        assert_eq!(Item::parse(&[0; 64]), None);
    }

    #[test]
    fn the_wear_effects_are_found() {
        // Two of the sleeves' effects: +230 melee AC (stat 0x5b) and +250 projectile AC (0x5a).
        let words: Vec<u32> = vec![2, 0xe, 0x8211, 0xcf35, 0, 4, 0, 1, 0, 2, 9, 0x5b, 0xe6, 0xcf35, 0, 4, 0, 1, 0, 2, 9, 0x5a, 0xfa, 0xcf2f];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(modifiers(&bytes), vec![(0x5b, 230), (0x5a, 250)]);
    }

    #[test]
    fn effects_with_a_level_requirement() {
        // Item 281199: +500 nano resist (stat 168) from level 200 (operator 2), +200 below level 201 (operator 1).
        let words: Vec<u32> = vec![7, 0xcf35, 0, 4, 1, 0x36, 200, 2, 1, 0, 2, 9, 168, 500, 0xcf35, 0, 4, 1, 0x36, 201, 1, 1, 0, 2, 9, 168, 200, 0xcf35, 0, 4, 0, 1, 0, 2, 9, 0x5b, 7];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(modifiers_at(&bytes, 220), vec![(168, 500), (0x5b, 7)]);
        assert_eq!(modifiers_at(&bytes, 150), vec![(168, 200), (0x5b, 7)]);
        // the comparisons are strict: "above 200" is level 201 and up, "below 201" is level 200 and down
        assert_eq!(modifiers_at(&bytes, 200), vec![(168, 200), (0x5b, 7)]);
        assert_eq!(modifiers_at(&bytes, 201), vec![(168, 500), (0x5b, 7)]);
    }

    /// The actions' chunk names how many actions it has: an item with two has both read (it had none), one whose second
    /// action is cut short has none, and a chunk of one is read as before.
    #[test]
    fn a_chunk_of_several_actions_is_read() {
        let bytes = |words: &[u32]| words.iter().flat_map(|w| w.to_le_bytes()).collect::<Vec<u8>>();
        let two = [7, 22, 36, 3 * 0x3f1, 8, 4 * 0x3f1, 139, 80, 2, 16, 10, 2, 0, 0, 4, 136, 2 * 0x3f1, 531, 0, 0, 99];
        assert_eq!(actions(&bytes(&two)), vec![Action { kind: 8, criteria: vec![(139, 80, 2), (16, 10, 2), (0, 0, 4)] }, Action { kind: 136, criteria: vec![(531, 0, 0)] }]);
        assert_eq!(actions(&bytes(&two[..two.len() - 3])), vec![]);
        let one = [22, 36, 2 * 0x3f1, 6, 2 * 0x3f1, 54, 14, 2];
        assert_eq!(actions(&bytes(&one)), vec![Action { kind: 6, criteria: vec![(54, 14, 2)] }]);
    }

    #[test]
    fn level_scaled_effects() {
        // "Coalescing Energy Cascade": 0xcfb7 +1000 percent-ish on max health: 1100 at level 220, plus a flat +10 strength.
        let words: Vec<u32> = vec![0xcfb7, 0, 4, 0, 1, 0, 2, 9, 1, 1000, 0xcf35, 0, 4, 0, 1, 0, 2, 9, 16, 10];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(modifiers_at(&bytes, 220), vec![(1, 1100), (16, 10)]);
        assert_eq!(modifiers_at(&bytes, 25), vec![(1, 125), (16, 10)]);
        // cut toward zero, as the original's records show: values 16, 36, 54, -6 at level 220 give 17, 39, 59, -6
        let words: Vec<u32> = vec![0xcfb7, 0, 4, 0, 1, 0, 2, 9, 123, 16, 0xcfb7, 0, 4, 0, 1, 0, 2, 9, 122, 36, 0xcfb7, 0, 4, 0, 1, 0, 2, 9, 139, 54, 0xcfb7, 0, 4, 0, 1, 0, 2, 9, 318, (-6i32) as u32];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(modifiers_at(&bytes, 220), vec![(123, 17), (122, 39), (139, 59), (318, -6)]);
    }

    #[test]
    fn the_second_flat_form_counts() {
        // "Weapon Enhancement": 0xcf14 records (stat 278, +5) with the tail's third word 3
        let words: Vec<u32> = vec![0xcf14, 0, 4, 0, 1, 0, 3, 9, 278, 5, 0, 0xcf14, 0, 4, 0, 1, 0, 3, 9, 279, 5, 0];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(nano_modifiers_at(&bytes, 220), vec![(278, 5), (279, 5)]);
    }

    #[test]
    fn the_wear_requirements_are_read() {
        // Carbonum Breastplate at its lowest quality: wear needs stamina above 10 and agility above 7 (AND).
        let words: Vec<u32> = vec![53045, 0, 4, 0, 1, 0, 2, 9, 97, 8, 22, 36, 2018, 6, 4 * 0x3f1, 18, 10, 2, 17, 7, 2, 0, 0, 4];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(actions(&bytes), vec![Action { kind: 6, criteria: vec![(18, 10, 2), (17, 7, 2), (0, 0, 4)] }]);
    }

    #[test]
    fn nano_buffs_use_either_tail() {
        // "Composite Attribute Boost": +12 strength (stat 16) with the tail's third word 3; an item's wear effect uses 2.
        let words: Vec<u32> = vec![0xcf35, 0, 4, 0, 1, 0, 3, 9, 16, 12, 0xcf35, 0, 4, 0, 1, 0, 2, 9, 18, 5];
        let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
        assert_eq!(nano_modifiers_at(&bytes, 25), vec![(16, 12), (18, 5)]);
        assert_eq!(modifiers_at(&bytes, 25), vec![(16, 12), (18, 5)]);
    }
}
