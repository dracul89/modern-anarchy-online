//! Characters coming into sight: none is drawn before its textures are decoded, and the decoding happens beside the game.
//!
//! The textures of a newcomer used to be decoded before the update that first showed it went to the window. Everyone, one's
//! own character too, stood still for as long: 5 to 20 ms with the game's own textures, 70 with a replaced head's large
//! picture. Now the update goes out without the newcomer, whose textures are decoded on other threads
//! ([`crate::Textures::decode_behind`]), and one of the next updates shows it, whole. Of several that are ready at once only
//! so many go out with one update as the window can hand to the graphics card within a frame.
//!
//! One that has been drawn is not taken away again: when it puts on something with a new texture, that texture is decoded
//! at once, as before.

use crate::Stage;
use mao_formats::model::Model;
use std::collections::HashSet;

/// A texture's key: its type and instance.
type Key = (u32, u32);

/// How many texels of new textures one update brings the window: some thirty of the game's own, three or
/// four milliseconds to hand over. An update always brings one newcomer at least, however large its textures.
const TEXELS: u64 = 1 << 21;

/// Who has been drawn since it came.
#[derive(Default)]
pub(super) struct Newcomers {
    drawn: HashSet<u32>,
}

/// What is to be decoded: for this update, and beside it for a later one.
#[derive(Default, Debug, PartialEq)]
pub(super) struct Wanted {
    pub now: Vec<Key>,
    pub behind: Vec<Key>,
}

impl Newcomers {
    /// Takes the newcomers whose textures are not decoded yet out of what the update draws (their parts stay, so that the
    /// parts' numbers do: only the instances go). `ranges` are the characters' parts; a part of nobody's, a machine's or
    /// a tower's, waits for its own texture.
    pub(super) fn hold_back(&mut self, model: &mut Model, ranges: &[(u32, std::ops::Range<usize>)], stage: impl Fn(Key) -> Stage) -> Wanted {
        let mut wanted = Wanted::default();
        let mut held: HashSet<usize> = HashSet::new();
        let mut texels = 0;
        let key = |part: usize| model.parts[part].material.textures.first().copied();
        for (id, range) in ranges {
            let mut keys: Vec<Key> = range.clone().filter_map(key).collect();
            keys.sort_unstable();
            keys.dedup();
            let missing = keys.iter().copied().filter(|&k| stage(k) == Stage::Missing);
            if self.drawn.contains(id) {
                wanted.now.extend(missing);
                continue;
            }
            let before = wanted.behind.len();
            wanted.behind.extend(missing);
            let new: u64 = keys.iter().map(|&k| if let Stage::Ready(n) = stage(k) { n } else { 0 }).sum();
            if wanted.behind.len() > before || (new > 0 && texels > 0 && texels + new > TEXELS) {
                held.extend(range.clone());
                continue;
            }
            texels += new;
            self.drawn.insert(*id);
        }
        let characters: HashSet<usize> = ranges.iter().flat_map(|(_, r)| r.clone()).collect();
        for part in (0..model.parts.len()).filter(|p| !characters.contains(p)) {
            if let Some(k) = key(part).filter(|&k| stage(k) == Stage::Missing) {
                wanted.behind.push(k);
                held.insert(part);
            }
        }
        if !held.is_empty() {
            model.instances.retain(|(part, _)| !held.contains(part));
            // (a model without any instance is drawn part by part, each where it stands: with everyone held back there
            // is to be nothing to draw)
            if model.instances.is_empty() {
                model.parts.clear();
            }
        }
        for list in [&mut wanted.now, &mut wanted.behind] {
            list.sort_unstable();
            list.dedup();
        }
        wanted
    }

    /// [`Newcomers::hold_back`] with the game's textures: asks for what is missing, and decodes at once what one already drawn
    /// put on. Returns how many it decoded.
    pub(super) fn settle(&mut self, model: &mut Model, ranges: &[(u32, std::ops::Range<usize>)], textures: &crate::Textures) -> usize {
        let wanted = self.hold_back(model, ranges, |key| textures.stage(key));
        textures.decode_behind(&wanted.behind);
        textures.decode_ahead(&wanted.now);
        wanted.now.len()
    }

    /// Counts everyone in the update as drawn (one that comes with a new playfield, behind the loading picture, waits for
    /// all its textures).
    pub(super) fn all_drawn(&mut self, ranges: &[(u32, std::ops::Range<usize>)]) {
        self.drawn.extend(ranges.iter().map(|r| r.0));
    }

    /// Forgets the ones that are gone.
    pub(super) fn keep(&mut self, here: impl Fn(u32) -> bool) {
        self.drawn.retain(|&id| here(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A model of `count` parts, each drawn once, part n with the texture (1, n).
    fn model(count: usize) -> Model {
        let part = |n: usize| {
            let mut part = super::super::marker([0.0; 3]);
            part.material.textures = vec![(1, n as u32)];
            part
        };
        Model { parts: (0..count).map(part).collect(), instances: (0..count).map(|n| (n, [0.0; 16])).collect(), ..Default::default() }
    }

    fn shown(m: &Model) -> Vec<usize> {
        m.instances.iter().map(|i| i.0).collect()
    }

    #[test]
    fn a_newcomer_waits_for_all_its_textures() {
        let mut newcomers = Newcomers::default();
        let ranges = [(7, 0..2), (8, 2..4)];
        let mut m = model(4);
        let wanted = newcomers.hold_back(&mut m, &ranges, |k| if k.1 == 1 { Stage::Missing } else { Stage::Ready(16) });
        assert_eq!(wanted, Wanted { now: vec![], behind: vec![(1, 1)] });
        assert_eq!((shown(&m), m.parts.len()), (vec![2, 3], 4), "the other is drawn, and the parts keep their numbers");
        let mut m = model(4);
        assert_eq!(newcomers.hold_back(&mut m, &ranges, |_| Stage::Ready(16)), Wanted::default());
        assert_eq!(shown(&m), [0, 1, 2, 3]);
    }

    #[test]
    fn one_already_drawn_is_not_taken_away() {
        let mut newcomers = Newcomers::default();
        let ranges = [(7, 0..2)];
        newcomers.hold_back(&mut model(2), &ranges, |_| Stage::There);
        let mut m = model(2);
        assert_eq!(newcomers.hold_back(&mut m, &ranges, |_| Stage::Missing), Wanted { now: vec![(1, 0), (1, 1)], behind: vec![] });
        assert_eq!(shown(&m), [0, 1]);
        // (gone and back, it is a newcomer again)
        newcomers.keep(|_| false);
        newcomers.hold_back(&mut m, &ranges, |_| Stage::Missing);
        assert!(m.instances.is_empty() && m.parts.is_empty(), "nothing is drawn: a model without instances would be, part by part");
    }

    #[test]
    fn a_crowd_comes_a_few_at_a_time_and_every_one_comes() {
        let mut newcomers = Newcomers::default();
        let ranges: Vec<_> = (0..4).map(|n| (n as u32 + 10, n..n + 1)).collect();
        let mut on_the_card = HashSet::new();
        let mut counts = Vec::new();
        for _ in 0..4 {
            let mut m = model(4);
            // (each with more than an update's share)
            newcomers.hold_back(&mut m, &ranges, |k| if on_the_card.contains(&k.1) { Stage::There } else { Stage::Ready(TEXELS * 2) });
            on_the_card.extend(shown(&m).iter().map(|&p| p as u32));
            counts.push(shown(&m).len());
        }
        assert_eq!(counts, [1, 2, 3, 4]);
    }

    /// A corpse, say, in the clothes it wore alive: it must not be missing for an update behind someone with a large texture.
    #[test]
    fn one_with_nothing_new_never_waits() {
        let mut m = model(2);
        Newcomers::default().hold_back(&mut m, &[(7, 0..1), (8, 1..2)], |k| if k.1 == 0 { Stage::Ready(TEXELS * 2) } else { Stage::There });
        assert_eq!(shown(&m), [0, 1]);
    }

    #[test]
    fn a_part_of_nobodys_waits_for_its_own_texture() {
        let mut m = model(3);
        let wanted = Newcomers::default().hold_back(&mut m, &[(7, 0..1)], |k| if k.1 == 2 { Stage::Missing } else { Stage::There });
        assert_eq!((wanted.behind, shown(&m)), (vec![(1, 2)], vec![0, 1]));
    }

    /// `MAO_GAME`: textures decoded beside the game arrive as the ones decoded at once do, blocks and all, and one the game
    /// does not have arrives as missing, so that nobody waits for it.
    #[test]
    fn textures_decoded_beside_the_game_arrive() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let mut keys: Vec<Key> = db.ids().unwrap().filter_map(|id| id.ok()).filter(|id| id.kind == 0xf6954).map(|id| (id.kind, id.instance)).take(40).collect();
        assert_eq!(keys.len(), 40);
        keys.push((0xf6954, u32::MAX));
        let (beside, at_once) = (crate::Textures::new(db.clone()), crate::Textures::new(db));
        beside.decode_behind(&keys);
        beside.decode_behind(&keys);
        at_once.decode_ahead(&keys);
        let began = std::time::Instant::now();
        while keys.iter().any(|&k| beside.stage(k) == Stage::Missing) {
            assert!(began.elapsed().as_secs() < 60, "still waiting");
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        for &(kind, instance) in &keys {
            let (a, b) = (beside.get_for_upload(kind, instance), at_once.get_for_upload(kind, instance));
            assert_eq!(a.is_some(), instance != u32::MAX);
            assert_eq!(a.as_ref().map(|t| (&t.rgba, t.packed.as_ref().map(|p| (&p.data, p.see_through)))), b.as_ref().map(|t| (&t.rgba, t.packed.as_ref().map(|p| (&p.data, p.see_through)))));
            assert_eq!(beside.stage((kind, instance)), Stage::There, "handed over");
        }
    }
}
