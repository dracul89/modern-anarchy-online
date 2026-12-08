//! Bank rules: this client's own tool that puts chosen inventory items into the bank while the bank is open.
//!
//! The original client has nothing of the kind, as it has no bag rules (`bagrules.rs`): an item goes into the bank only
//! when the player lets it go over the bank's window (GUI.dll's `InventoryView_c` for the container `0xdead`, its drop
//! FUN_100cc855), which calls Gamecode's `N3Msg_ContainerAddItem(bank, item)` (0x10028433) and that sends
//! `ClientContainerAddItem` (`1f4d5f7e`, FUN_100151e7 builds it) with the bank named `(0xdead, own instance)` and the item
//! by its inventory place `(0x68, place)`. That is the only message sent here (`n3::container_add_item`, as the bank
//! window's own drop in `net.rs` sends it).
//!
//! The original's checks before it sends, followed here:
//! - the bank's list must be held (`N3Msg_GetContainerInventoryList` not null): the bank is open. Rules act only then.
//! - the item-move check (FUN_1004bd28, its `0xdead` branch) refuses a move into a bank with no free place
//!   (FUN_1002a31a over the bank's places, `Feedback_BankIsFull`): the bank holds 102 (`loot::max_items(BANK)`). Here
//!   a full bank is said in the chat once and the item stays.
//! - the same branch refuses some items with `Feedback_TemporaryItemsCantBeMovedIntoBank`; which items it means is not
//!   read out yet, so the server's answer is left to say it (a move with no answer in five seconds is given up, the
//!   item stays where it is, as for bag rules).
//!
//! Rules are made in the same window as the bag rules (its "Bank" page) and match the same way (`bagrules::Match`: a
//! part of the name, a list of names, a kind); a bank rule's target is the bank, `BANK_TARGET`. They are the
//! character's: `bankrules.ini` in the character's folder. While the bank is open a new item (loot, a purchase, a
//! reward: what bag rules call new) that a bank rule matches goes into the bank, before any bag rule is asked;
//! "Deposit now" puts every inventory item that a bank rule matches into it. Items the player takes out of the bank
//! are not new, so they are not sent straight back. Bags are not deposited (as bag rules do not move them).

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::bagrules::{Facts, Rules};

/// The character's file of bank rules.
pub const FILE: &str = "bankrules.ini";

/// What a bank rule's target is in the rules' list and the file (`rule dead 0 ...`): the bank's container type.
pub const BANK_TARGET: (u32, u32) = (crate::loot::BANK, 0);

/// The places of the bank (Gamecode's `BankEntry_t`, 0x66 in GUI.dll's view: `loot::max_items`).
pub fn bank_places() -> usize {
    crate::loot::max_items(crate::loot::BANK, false).max(0) as usize
}

/// Whether a bank rule takes the item: the rules are on and one matches.
pub fn wanted(rules: &Rules, facts: &Facts) -> bool {
    rules.on && rules.bag_for(facts).is_some()
}

/// What to do with an item a bank rule may take.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// No bank rule takes it, or the bank is shut: the bag rules may.
    Pass,
    /// Send `ContainerAddItem` of the item at `place` into the bank.
    Deposit { place: u32 },
    /// The bank has no free place (counting what is on its way there).
    Full,
}

/// What to do with the item at `place`: `held` is how many items the open bank holds (`None`: the bank is shut),
/// `on_the_way` how many were sent there and not yet answered.
pub fn step(rules: &Rules, facts: &Facts, place: u32, held: Option<usize>, on_the_way: usize) -> Step {
    let Some(held) = held else { return Step::Pass };
    if !wanted(rules, facts) {
        return Step::Pass;
    }
    if held + on_the_way >= bank_places() { Step::Full } else { Step::Deposit { place } }
}

static RULES: crate::bagrules::Kept = Mutex::new(None);

/// The character's bank rules, read from its file the first time they are asked for that character.
pub fn current() -> Rules {
    crate::bagrules::kept_rules(&RULES, FILE)
}

/// The bank rules changed in the window: kept, and written to the character's file.
pub fn set(rules: Rules) {
    crate::bagrules::keep_rules(&RULES, FILE, rules);
}

static DEPOSIT: AtomicBool = AtomicBool::new(false);
static OPEN: AtomicBool = AtomicBool::new(false);
/// The open bank's count of items (`None`: shut), for the window.
static BANK: Mutex<Option<usize>> = Mutex::new(None);

/// "Deposit now": the game loop puts what the rules name into the open bank.
pub fn ask_deposit() {
    DEPOSIT.store(true, Ordering::Relaxed);
}

/// Whether "Deposit now" was asked for since the last time (the game loop's side).
pub fn take_deposit() -> bool {
    DEPOSIT.swap(false, Ordering::Relaxed)
}

/// Opens the rules window at its bank page (`/bankrules`, the bank window's menu).
pub fn ask_open() {
    OPEN.store(true, Ordering::Relaxed);
}

/// Whether the bank page was asked for (the window's side).
pub fn take_open() -> bool {
    OPEN.swap(false, Ordering::Relaxed)
}

/// The bank as the game loop sees it: how many items it holds while it is open.
pub fn set_bank(held: Option<usize>) {
    *BANK.lock().unwrap_or_else(|e| e.into_inner()) = held;
}

pub fn bank() -> Option<usize> {
    *BANK.lock().unwrap_or_else(|e| e.into_inner())
}

/// Rules and the bank for a picture (`MAO_UI_PREVIEW=bankrules`): two rules, the bank open with 37 items.
pub fn sample() -> (Rules, Option<usize>) {
    let mut rules = Rules::default();
    rules.rules = vec![
        crate::bagrules::Rule { bag: BANK_TARGET, what: crate::bagrules::Match::Kind(crate::bagrules::Kind::Tradeskill) },
        crate::bagrules::Rule { bag: BANK_TARGET, what: crate::bagrules::Match::Name("Social".into()) },
    ];
    (rules, Some(37))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::bagrules::{Kind, Match, Rule};

    fn facts(name: &str, class: u32, tradeskill: bool) -> Facts {
        Facts { name: name.to_string(), class, nano_crystal: false, tradeskill }
    }

    fn rules(what: Vec<Match>) -> Rules {
        Rules { rules: what.into_iter().map(|what| Rule { bag: BANK_TARGET, what }).collect(), ..Rules::default() }
    }

    /// Bank rules match as bag rules do (a part of the name, a list of names, a kind), and only while they are on.
    #[test]
    fn bank_rules_match_as_bag_rules_do() {
        let mut rules = rules(vec![Match::Kind(Kind::Tradeskill), Match::Names(vec!["Social Armor".into()])]);
        assert!(wanted(&rules, &facts("Bio-Material", 0, true)));
        assert!(wanted(&rules, &facts("social armor", 2, false)));
        assert!(!wanted(&rules, &facts("Social Armor Pants", 2, false)));
        assert!(!wanted(&rules, &facts("Stim", 0, false)));
        rules.on = false;
        assert!(!wanted(&rules, &facts("Bio-Material", 0, true)));
    }

    /// An item a rule takes goes in while the bank is open and has room (counting what is on its way); a full bank keeps
    /// it; a shut bank, or no rule, leaves it to the bag rules.
    #[test]
    fn the_bank_planner_deposits_or_says_full() {
        let rules = rules(vec![Match::Name("notum".into())]);
        let notum = facts("Scrap of Notum", 0, false);
        let places = bank_places();
        assert_eq!(places, 102);
        assert_eq!(step(&rules, &notum, 0x50, Some(10), 0), Step::Deposit { place: 0x50 });
        assert_eq!(step(&rules, &notum, 0x50, None, 0), Step::Pass);
        assert_eq!(step(&rules, &facts("Stim", 0, false), 0x50, Some(0), 0), Step::Pass);
        assert_eq!(step(&rules, &notum, 0x50, Some(places), 0), Step::Full);
        assert_eq!(step(&rules, &notum, 0x50, Some(places - 2), 2), Step::Full);
        assert_eq!(step(&rules, &notum, 0x50, Some(places - 3), 2), Step::Deposit { place: 0x50 });
    }

    /// The bank's rules are kept in the bag rules' file format, the bank named as `dead 0`.
    #[test]
    fn the_bank_file_round_trips() {
        let mut kept = rules(vec![Match::Kind(Kind::NanoCrystal), Match::Name("Notum".into())]);
        kept.on = false;
        let text = kept.to_text();
        assert!(text.contains("rule dead 0 kind nano\n") && text.contains("rule dead 0 name Notum\n"), "{text}");
        let back = Rules::from_text(&text);
        assert_eq!(back.rules, kept.rules);
        assert!(!back.on);
    }
}
