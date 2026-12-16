//! NPC templates (animation sets): the objects of type 0xfde97 a character's `MonsterData` (stat 359) names, which its
//! entity message points at (by instance). Gamecode reads one with FUN_1004e174 → FUN_1004de5d: little-endian words, the
//! type and the instance, two words, then sections each led by two words (a key and a size) whose lists are counted the
//! game's way, as 1009 × (count + 1):
//! - key 23: the stats (FUN_1002e7d9), (stat, value) pairs; 12 is the CAT mesh (type 0xf6952), 64 a head mesh;
//! - key 14: the animations (FUN_1007db83), per action its key, a count and that many animations (type 0xf6953): the
//!   action's variants, one picked at random each time it is asked for (FUN_10045976);
//! - key 20: the sounds (FUN_1007dc1e), then the name.

use crate::appearance::Action;

/// The object type of an NPC template.
pub const TEMPLATE: u32 = 0xfde97;

/// A list's count, counted as 1009 × (count + 1).
fn count(word: u32) -> Option<usize> {
    (word >= 1009 && word.is_multiple_of(1009)).then(|| (word / 1009 - 1) as usize)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Template {
    /// The CAT mesh's instance.
    pub mesh: Option<u32>,
    pub head: Option<u32>,
    /// (action key, animation instance): 100 walk, 101 run, 120 idle. An action with variants is listed once per variant, in
    /// the record's order.
    pub animations: Vec<(u32, u32)>,
    /// (event key, sound ID): the sounds section (FUN_1007dc1e into the set's sound map, FUN_1004e647), an event with
    /// variants listed once per variant; Gamecode plays them by the animation notes' events (FUN_100452d3: 0x26 a step, 0x85 a
    /// landing, 0xf an idle, 0x77.. an attack's start) and the attacks' (0xb, 0x1f an impact).
    pub sounds: Vec<(u32, u32)>,
    /// The stats section's (stat, value) pairs (FUN_1002e7d9; FUN_1002e740 looks one up, 0 by default): 12 the mesh, 64 the
    /// head, 0x29 the sound material its impacts play on (FUN_1009b9f3).
    pub stats: Vec<(u32, u32)>,
}

impl Template {
    /// The record read in FUN_1004de5d's order; None when it does not read so (no record of the game's does: every one of
    /// the 0xfde97 records reads by its sections, `every_template_reads_by_its_sections`).
    pub fn parse(data: &[u8]) -> Option<Template> {
        let words: Vec<u32> = data.chunks_exact(4).map(|c| u32::from_le_bytes(c.try_into().unwrap())).collect();
        if words.len() < 6 || words[0] != TEMPLATE {
            return None;
        }
        Self::parse_sections(&words)
    }

    /// The record read as FUN_1004de5d reads it (None when its layout is not that).
    fn parse_sections(words: &[u32]) -> Option<Template> {
        let mut template = Template::default();
        // (the stats: after the type, the instance and two words, a key and the count)
        let mut at = 4;
        let n = count(*words.get(at + 1)?)?;
        for pair in words.get(at + 2..at + 2 + 2 * n)?.chunks_exact(2) {
            template.stats.push((pair[0], pair[1]));
            match pair[0] {
                12 => template.mesh = Some(pair[1]),
                64 => template.head = Some(pair[1]),
                _ => {}
            }
        }
        at += 2 + 2 * n;
        // (the animations: two words, then the count of actions and each action's key, count and animations)
        let n = count(*words.get(at + 2)?)?;
        at += 3;
        for _ in 0..n {
            let key = *words.get(at)?;
            let k = count(*words.get(at + 1)?)?;
            for &anim in words.get(at + 2..at + 2 + k)? {
                template.animations.push((key, anim));
            }
            at += 2 + k;
        }
        // (the sounds: two words (20 and a size), then the count of events and each event's key, count and sounds; a count
        // that isn't one stops the reading, as FUN_1007dc1e's `clear(4)` does)
        if words.get(at) == Some(&20) {
            if let Some(n) = words.get(at + 2).and_then(|&w| count(w)) {
                at += 3;
                for _ in 0..n {
                    let (Some(&key), Some(k)) = (words.get(at), words.get(at + 1).and_then(|&w| count(w)).filter(|&k| k <= 30000)) else { break };
                    let Some(ids) = words.get(at + 2..at + 2 + k) else { break };
                    template.sounds.extend(ids.iter().map(|&id| (key, id)));
                    at += 2 + k;
                }
            }
        }
        Some(template)
    }

    /// A stat of the set (FUN_1002e740 with its default 0).
    pub fn stat(&self, stat: u32) -> u32 {
        self.stats.iter().find(|s| s.0 == stat).map_or(0, |s| s.1)
    }

    /// The sound of an event `seed` picks among its variants (FUN_10045976 picks with `rand()`), if the set has one.
    pub fn sound(&self, key: u32, seed: u32) -> Option<u32> {
        let all: Vec<u32> = self.sounds.iter().filter(|s| s.0 == key).map(|s| s.1).collect();
        (!all.is_empty()).then(|| all[seed as usize % all.len()])
    }

    /// The variant of an action's animation `seed` picks (FUN_10045976 picks with `rand()`), if the record has the action.
    pub fn variant(&self, key: u32, seed: u32) -> Option<u32> {
        let all: Vec<u32> = self.animations.iter().filter(|a| a.0 == key).map(|a| a.1).collect();
        (!all.is_empty()).then(|| all[seed as usize % all.len()])
    }

    /// The animation for an action (the walk stands in for a missing run).
    pub fn animation(&self, action: Action) -> Option<u32> {
        let find = |key: u32| self.animations.iter().find(|a| a.0 == key).map(|a| a.1);
        match action {
            Action::Walk => find(100),
            Action::Run => find(101).or_else(|| find(100)),
            Action::StrafeLeft => find(134).or_else(|| find(100)),
            Action::StrafeRight => find(135).or_else(|| find(100)),
            Action::WalkBack => find(136).or_else(|| find(100)),
            Action::RunBack => find(222).or_else(|| find(101)).or_else(|| find(100)),
            // (sneaking is 0x66 `sneakcool`, falling to the walk, FUN_10010b3c)
            Action::Sneak => find(102).or_else(|| find(100)),
            Action::SneakStand => find(102).or_else(|| find(120)).or_else(|| find(127)),
            // (flying is 0xb3 `hover-norm`, falling to the walk, FUN_10010b3c)
            Action::Hover => find(179).or_else(|| find(100)),
            // (the standing animation is 120; a creature without it, such as a bird in flight, has 127, else the walk's first frame stands)
            _ => find(120).or_else(|| find(127)).or_else(|| find(100)),
        }
    }

    /// The animations to try for an action, best first, as (key, instance), as the original asks the creature's own set
    /// (FUN_1003cac9 → FUN_1003ca14: FUN_10045976 for the action, then along FUN_10010b3c's fallbacks): the walk 100, the
    /// run 101, the sidesteps 134 and 135, the backward moves 136 and 222 and the standing 120 have no fallback; sneaking
    /// (0x66, standing or moving) and flying (0xb3) fall to the walk. None found: FUN_1006c370 starts nothing, and what
    /// plays goes on (the caller keeps it). A record can name one the database does not hold (a flier's standing
    /// animation was seen pointing nowhere), so the caller takes the first that loads. Of an action with variants, the
    /// one `seed` picks.
    pub fn animation_candidates(&self, action: Action, seed: u32) -> Vec<(u32, u32)> {
        let first = match action {
            Action::Walk => 100,
            Action::Run => 101,
            Action::StrafeLeft => 134,
            Action::StrafeRight => 135,
            Action::WalkBack => 136,
            Action::RunBack => 222,
            Action::Sneak | Action::SneakStand => 0x66,
            Action::Hover => 0xb3,
            // (swimming plays 0x85 `swim` moving and 0xc3 `idle-swim` standing, whatever the body, FUN_1006c370; neither has
            // a fallback, so a body without it goes on with what it played as it came into the water)
            Action::Swim => 0x85,
            Action::IdleSwim => 0xc3,
            _ => 120,
        };
        let mut found = Vec::new();
        let mut key = first;
        for _ in 0..8 {
            if let Some(anim) = self.variant(key, seed) {
                found.push((key, anim));
            }
            let next = crate::appearance::action_fallback(key);
            if next == 0 || next == key || next == first {
                break;
            }
            key = next;
        }
        found
    }

    /// The animations a creature that has played nothing yet starts in when its set has none for the action (the
    /// client's own: the original's first animation of such a creature was not read), best first: the run and walk stand
    /// in for each other, a missing standing falls to 127 and then the walk (held at its first frame by the caller).
    pub fn start_candidates(&self, action: Action, seed: u32) -> Vec<(u32, u32)> {
        let find = |key: u32| self.variant(key, seed).map(|a| (key, a));
        let order: &[u32] = match action {
            Action::Walk => &[100, 101, 120, 127],
            Action::Run => &[101, 100, 120, 127],
            Action::StrafeLeft => &[134, 100, 101, 120],
            Action::StrafeRight => &[135, 100, 101, 120],
            Action::WalkBack => &[136, 100, 101, 120],
            Action::RunBack => &[222, 101, 100, 120],
            Action::Sneak => &[102, 100, 101, 120],
            Action::SneakStand => &[102, 120, 127, 100],
            Action::Hover => &[179, 100, 101, 120],
            Action::Swim => &[0x85, 100, 101, 120],
            Action::IdleSwim => &[0xc3, 120, 127, 100],
            _ => &[120, 127, 100, 101],
        };
        order.iter().filter_map(|&k| find(k)).collect()
    }

    /// Whether the animation for a standing creature is really a movement cycle, to be held at its first frame.
    pub fn stands_on_walk(&self) -> bool {
        let has = |key: u32| self.animations.iter().any(|a| a.0 == key);
        !has(120) && !has(127) && has(100)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(w: &[u32]) -> Vec<u8> {
        w.iter().flat_map(|x| x.to_le_bytes()).collect()
    }

    /// The Waste Collector's template, abridged from the game data (two of its actions, counted as two).
    #[test]
    fn waste_collector() {
        let data = words(&[TEMPLATE, 0x4532, 1_000_000, 15, 23, 8072, 12, 0x43a4, 421, 3, 2, 100_000, 0, 0, 224, 32775, 197, 0, 41, 0, 14, 19, 1009 * 3, 100, 2018, 17327, 120, 2018, 17321]);
        let t = Template::parse(&data).unwrap();
        assert_eq!(t.mesh, Some(0x43a4));
        assert_eq!(t.animation(Action::Walk), Some(17327));
        assert_eq!(t.animation(Action::Idle), Some(17321));
        assert!(!t.stands_on_walk());
        // a creature with no standing animation (a flier): the second standing one, else the walk held still
        let flier = Template { animations: vec![(100, 1), (101, 2), (127, 3)], ..Default::default() };
        assert_eq!(flier.animation(Action::Idle), Some(3));
        let walker = Template { animations: vec![(100, 1)], ..Default::default() };
        assert_eq!(walker.animation(Action::Idle), Some(1));
        assert!(walker.stands_on_walk());
        assert_eq!(t.animation(Action::Run), Some(17327));
    }

    /// An abridged "solitus male" (26092): an action with three variants, and the sounds after the animations.
    #[test]
    fn sections_and_variants() {
        let data = words(&[TEMPLATE, 0x65ec, 1_000_000, 15, 23, 1009 * 3, 12, 0x1713, 64, 0x9ef6, 14, 19, 1009 * 3, 100, 2018, 0x27cf, 0xb7, 1009 * 4, 0x186dd, 0x186de, 0x186df, 20, 5, 1009 * 2, 0x1e, 2018, 0x8ee1_3fa5]);
        let t = Template::parse(&data).unwrap();
        assert_eq!((t.mesh, t.head), (Some(0x1713), Some(0x9ef6)));
        assert_eq!(t.animations, vec![(100, 0x27cf), (0xb7, 0x186dd), (0xb7, 0x186de), (0xb7, 0x186df)]);
        assert_eq!(t.variant(0xb7, 4), Some(0x186de));
        assert_eq!(t.variant(0x1e, 0), None);
        assert_eq!(t.animation_candidates(Action::Walk, 9), vec![(100, 0x27cf)]);
        // (NPC-007: FUN_10010b3c's fallbacks only: no run, no standing falls to the walk; sneaking and flying do)
        assert_eq!(t.animation_candidates(Action::Run, 9), vec![]);
        assert_eq!(t.animation_candidates(Action::Idle, 9), vec![]);
        assert_eq!(t.animation_candidates(Action::Sneak, 9), vec![(100, 0x27cf)]);
        assert_eq!(t.animation_candidates(Action::Hover, 9), vec![(100, 0x27cf)]);
        assert_eq!(t.start_candidates(Action::Run, 9), vec![(100, 0x27cf)]);
        // (swimming, 0x85 and 0xc3, has no fallback: without them the body goes on with what it plays)
        assert_eq!(t.animation_candidates(Action::Swim, 9), vec![]);
        assert_eq!(t.animation_candidates(Action::IdleSwim, 9), vec![]);
        assert_eq!(t.start_candidates(Action::Swim, 9), vec![(100, 0x27cf)]);
        let mut swimmer = t.clone();
        swimmer.animations.extend([(0x85, 7), (0xc3, 8)]);
        assert_eq!(swimmer.animation_candidates(Action::Swim, 9), vec![(0x85, 7)]);
        assert_eq!(swimmer.animation_candidates(Action::IdleSwim, 9), vec![(0xc3, 8)]);
        assert_eq!(t.sounds, vec![(0x1e, 0x8ee1_3fa5)]);
        assert_eq!(t.sound(0x1e, 3), Some(0x8ee1_3fa5));
    }

    /// NPC-024: every template of the game's database reads in FUN_1004de5d's order (MAO_GAME; skipped without).
    #[test]
    fn every_template_reads_by_its_sections() {
        let Ok(game) = std::env::var("MAO_GAME") else { return };
        let db = crate::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap();
        let mut all = 0;
        for id in db.ids().unwrap().flatten().filter(|i| i.kind == TEMPLATE) {
            all += 1;
            assert!(Template::parse(&db.get(id).unwrap().unwrap()).is_some(), "template {} does not read", id.instance);
        }
        assert!(all > 1000);
    }
}
