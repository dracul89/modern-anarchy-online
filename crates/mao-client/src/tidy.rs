//! Tidying a container: **this client's own additions** to the item windows (the user's "modern client" list of
//! 2026-11-28, "inventory comfort"; "Sort and tidy" chosen 2026-12-14).
//!
//! What the original has, and the client with it: an item window's menu orders its cells by name, count or quality
//! (`AutoArrange`, GUI.dll FUN_10041637; `loot::arrange_menu`), and that order is the client's own matter, nothing
//! being sent (the places are kept in the container's file, `places.rs`). Two stacks of a kind become one only by
//! hand, one let go on the other (`N3Msg_JoinItems`, Gamecode 0x1001bb2a, `CharacterAction` 0x35).
//!
//! Added here:
//!
//! * **an order "By Kind"** in that sub-menu ([`KIND_COLUMN`], [`kind`]): weapons, armour, implants, what else goes
//!   on the weapons' page (belts, NCU memory, utilities, HUDs), nano crystals, bags, and the rest, each by name and
//!   then quality. Like the other orders it sends nothing.
//! * **"Join stacks"** in the menu of the inventory and of one's own backpacks ([`Joiner`]): every two stacks that the
//!   game would join by hand (`places::joins`: stackable, the same templates and quality, no more than a stack holds
//!   together) are joined, one pair at a time, each asked of the server as a hand's drop asks it and the next only
//!   once the server's answer has made the two one. A pair the server does not answer for ends it.

use crate::places::Stack;
use std::time::{Duration, Instant};

/// The sort key the rows carry for the order by kind: no column of the list, only a key (`multilist::set_sort` takes
/// a key from [`crate::gui::multilist::KEY_ONLY`] on without a column).
pub const KIND_COLUMN: i32 = 100;

/// The kinds, in their order.
pub const WEAPON: u8 = 0;
pub const ARMOUR: u8 = 1;
pub const IMPLANT: u8 = 2;
pub const UTILITY: u8 = 3;
pub const CRYSTAL: u8 = 4;
pub const BAG: u8 = 5;
pub const OTHER: u8 = 6;

/// An item's kind: by its class (stat 76: 1 the weapons' page, 2 armour, 3 implants, 5 spirits) and, on the weapons'
/// page, by where it goes (stat 298: the hands are places 6 and 8); a bag and a nano crystal (an item whose use
/// uploads a program) before the rest.
pub fn kind(class: i32, places: u32, bag: bool, crystal: bool) -> u8 {
    match class {
        _ if bag => BAG,
        1 if places & 0x140 != 0 => WEAPON,
        1 if places != 0 => UTILITY,
        2 => ARMOUR,
        3 | 5 => IMPLANT,
        _ if crystal => CRYSTAL,
        _ => OTHER,
    }
}

/// An item's kind from the game's database, for an item known by its templates alone (`allbags.rs`): as
/// `gear::from_entries` works it out for an item in hand.
pub fn kind_of(db: &mao_formats::resource::ResourceDatabase, low: u32, high: u32, quality: u32, bag: bool) -> u8 {
    let template = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: low }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d));
    let crystal = !bag && crate::derived::lists_at(db, low, high, quality).iter().filter(|(l, _)| *l == 0).flat_map(|(_, spells)| spells).any(|s| s.kind == 0xcf1b);
    kind(template.as_ref().and_then(|t| t.stat(76)).unwrap_or(0) as i32, template.as_ref().and_then(|t| t.stat(298)).unwrap_or(0), bag, crystal)
}

/// The key a row is ordered by under "By Kind": the kind, then the name without its case, then the quality.
pub fn kind_key(kind: u8, name: &str, quality: u32) -> String {
    format!("{kind:02}{}\u{1}{quality:010}", name.to_lowercase())
}

/// The next two stacks to make one: the first, by place, that another joins, and that other (`(the one that stays,
/// the one that goes into it)`).
pub fn next_join(stacks: &[Stack]) -> Option<(u32, u32)> {
    let mut by_place: Vec<&Stack> = stacks.iter().collect();
    by_place.sort_by_key(|s| s.place);
    by_place.iter().enumerate().find_map(|(k, a)| by_place[k + 1..].iter().find(|b| crate::places::joins(a, b)).map(|b| (a.place, b.place)))
}

/// How long the server's answer to a join is waited for.
pub const ANSWER: Duration = Duration::from_secs(3);

/// What a frame of the joining comes to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing is being joined.
    Idle,
    /// The server's answer is awaited, or the hand is busy.
    Wait,
    /// These two are to be asked of the server now: `(the one that stays, the one that goes into it)`.
    Send(u32, u32),
    /// No two stacks join any more: so many were joined.
    Done(u32),
    /// The server gave no answer for a pair: so many were joined before.
    Stuck(u32),
}

/// The joining of a container's stacks, a pair at a time.
#[derive(Default)]
pub struct Joiner {
    active: bool,
    /// The pair asked of the server and when.
    sent: Option<(u32, u32, Instant)>,
    joined: u32,
}

impl Joiner {
    pub fn start(&mut self) {
        *self = Joiner { active: true, sent: None, joined: 0 };
    }

    pub fn active(&self) -> bool {
        self.active
    }

    /// A frame: `stacks` are the container's items as they stand (without what is locked or in hand), `busy` that
    /// nothing can be asked this frame (an item is in hand, or the window already asks something).
    pub fn step(&mut self, stacks: &[Stack], busy: bool, now: Instant) -> Step {
        if !self.active {
            return Step::Idle;
        }
        if let Some((onto, held, at)) = self.sent {
            // (the answer takes the one that went away: until then both are there)
            if stacks.iter().any(|s| s.place == held) && stacks.iter().any(|s| s.place == onto) {
                if now.saturating_duration_since(at) < ANSWER {
                    return Step::Wait;
                }
                self.active = false;
                return Step::Stuck(self.joined);
            }
            self.sent = None;
            self.joined += 1;
        }
        if busy {
            return Step::Wait;
        }
        match next_join(stacks) {
            Some((onto, held)) => {
                self.sent = Some((onto, held, now));
                Step::Send(onto, held)
            }
            None => {
                self.active = false;
                Step::Done(self.joined)
            }
        }
    }
}

/// What is said in the chat when a joining ends.
pub fn said(step: Step) -> Option<String> {
    match step {
        Step::Done(0) => Some("No stacks to join.".to_string()),
        Step::Done(1) => Some("Joined two stacks into one.".to_string()),
        Step::Done(n) => Some(format!("Joined stacks {n} times.")),
        Step::Stuck(n) => Some(format!("Joining stopped: the game did not answer for two stacks ({n} joined before).")),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::places::CAN_STACK;

    fn stack(place: u32, low: u32, quality: u32, count: u32) -> Stack {
        Stack { place, low, high: low, quality, can: CAN_STACK, count }
    }

    #[test]
    fn kinds_come_in_their_order() {
        // (a sword in the hands, a belt, a helmet, an implant, a crystal, a bag, a rock)
        let kinds = [kind(1, 0x140, false, false), kind(2, 4, false, false), kind(3, 2, false, false), kind(1, 0x80, false, false), kind(0, 0, false, true), kind(0, 0, true, false), kind(0, 0, false, false)];
        assert_eq!(kinds, [WEAPON, ARMOUR, IMPLANT, UTILITY, CRYSTAL, BAG, OTHER]);
        // (by kind first, then the name whatever its case, then the quality)
        let mut keys = vec![kind_key(OTHER, "Apple", 1), kind_key(WEAPON, "zip gun", 20), kind_key(WEAPON, "Zip Gun", 3), kind_key(WEAPON, "Zip", 50), kind_key(ARMOUR, "Boots", 9)];
        keys.sort();
        assert_eq!(keys, vec![kind_key(WEAPON, "Zip", 50), kind_key(WEAPON, "Zip Gun", 3), kind_key(WEAPON, "zip gun", 20), kind_key(ARMOUR, "Boots", 9), kind_key(OTHER, "Apple", 1)]);
    }

    /// `MAO_GAME`: real items fall into their kinds (`gear::from_entries`): a blade for the hands, a shoulder pad, an
    /// implant, a belt and a HUD item of the weapons' page, a nano crystal by its use, a backpack by its being a
    /// container (its template is armour for the back), and a key.
    #[test]
    fn real_items_have_their_kinds() {
        let Some(game) = std::env::var_os("MAO_GAME") else { return };
        let db = std::sync::Arc::new(mao_formats::resource::ResourceDatabase::open_game(std::path::Path::new(&game)).unwrap());
        let textures = crate::Textures::new(db.clone());
        // (152025 Nervejolter, 248359 Joint Clans Shoulderpad, 103933 an eye implant, 36777 a belt, 290215 the Ganimedes
        // jetpack, 85145 Nano Crystal (Playful Cub), 157692 Large Backpack - Medical, 207023 a temple key)
        let ids = [(152025, 50), (248359, 1), (103933, 75), (36777, 70), (290215, 1), (85145, 47), (157692, 1), (207023, 1)];
        let entries: Vec<mao_net::inventory::Entry> = ids
            .iter()
            .enumerate()
            .map(|(k, &(id, quality))| mao_net::inventory::Entry { slot: 64 + k as u32, flags: 0, count: 1, container: if id == 157692 { (mao_net::inventory::BAG, 5) } else { (0, 0) }, low_id: id, high_id: id, quality, extra: 0 })
            .collect();
        let items = crate::gear::from_entries(&db, &textures, &entries, 60);
        for i in &items {
            println!("{} {} kind {}", i.item_id, i.name, i.kind);
        }
        assert_eq!(items.iter().map(|i| i.kind).collect::<Vec<_>>(), [WEAPON, ARMOUR, IMPLANT, UTILITY, UTILITY, CRYSTAL, BAG, OTHER]);
        // (and the same by the templates alone, as the view over all bags asks)
        assert_eq!(ids.iter().map(|&(id, quality)| kind_of(&db, id, id, quality, id == 157692)).collect::<Vec<_>>(), [WEAPON, ARMOUR, IMPLANT, UTILITY, UTILITY, CRYSTAL, BAG, OTHER]);
    }

    #[test]
    fn the_next_pair_is_the_first_that_joins() {
        // (two of 7 at one quality, one at another, a pair of 9 too many together, and a lone 5)
        let stacks = [stack(70, 9, 1, 30000), stack(66, 7, 10, 3), stack(64, 5, 1, 1), stack(68, 7, 10, 4), stack(65, 7, 11, 2), stack(71, 9, 1, 30000)];
        assert_eq!(next_join(&stacks), Some((66, 68)));
        assert_eq!(next_join(&stacks[..3]), None);
        // (an item that does not stack never joins)
        let plain = Stack { can: 0, ..stack(64, 3, 1, 1) };
        assert_eq!(next_join(&[plain, Stack { place: 65, ..plain }]), None);
    }

    #[test]
    fn stacks_are_joined_a_pair_at_a_time_as_the_server_answers() {
        let t0 = Instant::now();
        let mut stacks = vec![stack(64, 7, 1, 3), stack(65, 7, 1, 4), stack(66, 7, 1, 5), stack(67, 8, 1, 1)];
        let mut j = Joiner::default();
        assert_eq!(j.step(&stacks, false, t0), Step::Idle);
        j.start();
        // (a busy hand waits)
        assert_eq!(j.step(&stacks, true, t0), Step::Wait);
        assert_eq!(j.step(&stacks, false, t0), Step::Send(64, 65));
        // (no answer yet: nothing more is asked)
        assert_eq!(j.step(&stacks, false, t0 + Duration::from_millis(500)), Step::Wait);
        // (the answer: 65 went into 64)
        stacks.remove(1);
        stacks[0].count = 7;
        assert_eq!(j.step(&stacks, false, t0 + Duration::from_millis(600)), Step::Send(64, 66));
        stacks.remove(1);
        stacks[0].count = 12;
        assert_eq!(j.step(&stacks, false, t0 + Duration::from_millis(900)), Step::Done(2));
        assert!(!j.active());
        assert_eq!(j.step(&stacks, false, t0 + Duration::from_secs(1)), Step::Idle);
        assert_eq!(said(Step::Done(2)).as_deref(), Some("Joined stacks 2 times."));
    }

    #[test]
    fn a_pair_the_server_does_not_answer_for_ends_it() {
        let t0 = Instant::now();
        let stacks = [stack(64, 7, 1, 3), stack(65, 7, 1, 4)];
        let mut j = Joiner::default();
        j.start();
        assert_eq!(j.step(&stacks, false, t0), Step::Send(64, 65));
        assert_eq!(j.step(&stacks, false, t0 + ANSWER - Duration::from_millis(1)), Step::Wait);
        assert_eq!(j.step(&stacks, false, t0 + ANSWER), Step::Stuck(0));
        assert!(!j.active() && said(Step::Stuck(0)).is_some());
        // (nothing to join says so)
        j.start();
        assert_eq!(j.step(&stacks[..1], false, t0), Step::Done(0));
    }
}
