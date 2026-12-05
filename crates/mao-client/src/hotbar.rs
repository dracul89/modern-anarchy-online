//! Smart hotbars: 6 bars of 10 slots, each slot a priority list of actions.
//!
//! Pressing a slot fires the first action in its list that is ready and puts
//! it on cooldown, so while it recovers the slot offers the next one (an
//! opener, a filler, a finisher ...). When nothing in the slot is ready the
//! press is remembered (queued): the slot fires the moment something frees up,
//! and the player is told it was not ready. Time is passed in (seconds), so the
//! rules are testable without a clock.

use std::collections::VecDeque;

pub const BARS: usize = 6;
pub const SLOTS: usize = 10;

/// What an entry does.
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    /// Use an item from the inventory (by its template id; found in the backpack when fired).
    Item { id: u32, name: String, icon: Option<u32> },
    /// Attack the current target.
    Attack,
    /// A special action of the Action window (a weapon attack, a basic action, a perk), by its id; `icon` is the
    /// instance of its icon.
    Special { id: u32, name: String, icon: Option<u32> },
    /// A social action or dance (by its `AbstractAnimID`).
    Social { id: u32, name: String },
    /// Cast a nano program (by its id) at the target.
    Nano { id: u32, name: String, icon: Option<u32> },
    /// A text macro (`macros.rs`), by its number: a press runs its chat line.
    Macro { id: i32, name: String },
}

/// A shortcut's tip on the original's bars (GUI.dll FUN_10042193 over the bar's list, whose +0x368 the shipped
/// `ShortcutShortTooltips` clears, FUN_100d8129): the title alone, the name in its rarity's colour; a macro's (item
/// kind 7) is its name with its command line as the text, and "Broken macro" when the macro is gone. `title_of` gives
/// the coloured title of an item or a nano program from the game's records.
pub fn tip(action: &Action, a_macro: impl Fn(i32) -> Option<(String, String)>, title_of: impl Fn(&Action) -> Option<String>) -> (String, String) {
    match action {
        Action::Macro { id, .. } => a_macro(*id).unwrap_or_else(|| ("Broken macro".to_string(), String::new())),
        // (an action carries no rarity: `N3Msg_GetRarityColor` gives `CCItemUnknown`)
        Action::Special { name, .. } => (format!("<font color=CCItemUnknown>{name}</font>"), String::new()),
        Action::Item { name, .. } | Action::Nano { name, .. } => (title_of(action).unwrap_or_else(|| name.clone()), String::new()),
        other => (other.name().to_string(), String::new()),
    }
}

impl Action {
    pub fn name(&self) -> &str {
        match self {
            Action::Item { name, .. } => name,
            Action::Attack => "Attack",
            Action::Special { name, .. } | Action::Social { name, .. } | Action::Nano { name, .. } | Action::Macro { name, .. } => name,
        }
    }
}

/// The info page a click with Shift on a shortcut or an action's tile asks for, in place of using it: the
/// original's lists raise their qualifier signal then, and the shortcut bar's and the Actions window's handlers
/// (GUI.dll FUN_100d7fd3, FUN_100dc3ae) show `itemid://<type>/<instance>` of the tile's identity; not for a text
/// macro (the bar's item type 7), which has no page. Here an item's page is by its template and quality (`worn`
/// gives the high template and quality of the item carried, when one is), an action's by its template, a nano
/// program's by its number.
pub fn info_url(action: &Action, worn: impl Fn(u32) -> Option<(u32, u32)>) -> Option<String> {
    match action {
        Action::Item { id, .. } => {
            let (high, quality) = worn(*id).unwrap_or((*id, 1));
            Some(format!("itemref://{id}/{high}/{quality}"))
        }
        Action::Special { id, .. } => Some(format!("itemref://{id}/{id}/1")),
        Action::Nano { id, .. } => Some(format!("itemid://{}/{id}", crate::gui::iteminfo::NANO_IDENTITY)),
        Action::Attack | Action::Social { .. } | Action::Macro { .. } => None,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Entry {
    pub action: Action,
    /// How long the action stays unavailable after firing, in seconds.
    pub cooldown: f32,
    /// When it is ready again (seconds on the caller's clock).
    pub ready_at: f64,
}

impl Entry {
    pub fn new(action: Action, cooldown: f32) -> Entry {
        Entry { action, cooldown, ready_at: 0.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Slot {
    pub entries: Vec<Entry>,
}

/// What a slot shows: the entry that would fire, and how long until it can.
pub struct Display<'a> {
    pub entry: &'a Entry,
    /// 0 when ready.
    pub remaining: f32,
}

impl Slot {
    /// The first entry that is ready at `now`.
    pub fn ready(&self, now: f64) -> Option<usize> {
        self.entries.iter().position(|e| e.ready_at <= now)
    }

    /// The entry to show: the first ready one, else the one ready soonest.
    pub fn display(&self, now: f64) -> Option<Display<'_>> {
        if let Some(i) = self.ready(now) {
            return Some(Display { entry: &self.entries[i], remaining: 0.0 });
        }
        self.entries.iter().min_by(|a, b| a.ready_at.total_cmp(&b.ready_at)).map(|entry| Display { entry, remaining: (entry.ready_at - now).max(0.0) as f32 })
    }

    /// Fires the first ready entry: puts it on cooldown and returns its action.
    fn fire(&mut self, now: f64) -> Option<Action> {
        let i = self.ready(now)?;
        let entry = &mut self.entries[i];
        entry.ready_at = now + entry.cooldown as f64;
        Some(entry.action.clone())
    }
}

/// The result of pressing a slot.
#[derive(Debug, PartialEq)]
pub enum Press {
    /// Do this now.
    Fire(Action),
    /// Nothing was ready: the press is queued; the message says what to wait for.
    NotReady(String),
    /// The slot is empty.
    Empty,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Hotbars {
    pub slots: Vec<Slot>,
    /// The bar shown.
    pub current: usize,
    /// Where the bar sits (the middle of its bottom edge, in points; `None` = bottom centre) and whether it is
    /// laid out vertically.
    pub pos: Option<crate::layout::Spot>,
    pub vertical: bool,
    /// Presses waiting for something to become ready: (bar, slot).
    queued: VecDeque<(usize, usize)>,
}

impl Default for Hotbars {
    fn default() -> Hotbars {
        Hotbars { slots: vec![Slot::default(); BARS * SLOTS], current: 0, pos: None, vertical: false, queued: VecDeque::new() }
    }
}

/// The skill stat the server names a special attack by (its `SpecialUsed` and `SpecialAvailable` messages): the
/// action's own number, which for the special attacks is the skill's stat (`actions::TEMPLATES`: 121 the bow's, 142
/// Brawl, 144 Dimach, 146 Sneak Attack, 147 Fast Attack, 148 Burst, 150 Fling Shot, 151 Aimed Shot, 167 Full Auto,
/// 489 Backstab). By the action's id, not its name: until 2026-11-15 Aimed Shot, Sneak Attack, the bow's special
/// attack and Backstab were not among the names, and their slots never showed a recharge.
pub fn special_stat(id: u32) -> Option<u32> {
    crate::actions::number_of(id).filter(|n| crate::actions::ATTACKS.contains(n))
}

impl Hotbars {
    /// The server says a special was used (it recharges for `seconds`) or is ready again (`seconds` 0): every slot entry for it
    /// follows.
    pub fn set_special_cooldown(&mut self, stat: u32, seconds: f64, now: f64) {
        for slot in &mut self.slots {
            for entry in &mut slot.entries {
                if matches!(&entry.action, Action::Special { id, .. } if special_stat(*id) == Some(stat)) {
                    entry.ready_at = now + seconds;
                }
            }
        }
    }

    pub fn slot(&self, bar: usize, slot: usize) -> &Slot {
        &self.slots[bar * SLOTS + slot]
    }

    pub fn slot_mut(&mut self, bar: usize, slot: usize) -> &mut Slot {
        &mut self.slots[bar * SLOTS + slot]
    }

    pub fn is_queued(&self, bar: usize, slot: usize) -> bool {
        self.queued.contains(&(bar, slot))
    }

    /// A press of slot `slot` (0..10) on the shown bar.
    pub fn press(&mut self, slot: usize, now: f64) -> Press {
        let bar = self.current;
        let s = self.slot_mut(bar, slot);
        if s.entries.is_empty() {
            return Press::Empty;
        }
        if let Some(action) = s.fire(now) {
            return Press::Fire(action);
        }
        let (name, remaining) = s.display(now).map(|d| (d.entry.action.name().to_string(), d.remaining)).unwrap_or_default();
        if !self.is_queued(bar, slot) {
            self.queued.push_back((bar, slot));
        }
        Press::NotReady(format!("{name} is not ready ({remaining:.1}s): queued"))
    }

    /// Fires the queued presses whose slots have an action ready (oldest first).
    pub fn tick(&mut self, now: f64) -> Vec<Action> {
        let mut fired = Vec::new();
        let mut waiting = VecDeque::new();
        while let Some((bar, slot)) = self.queued.pop_front() {
            match self.slot_mut(bar, slot).fire(now) {
                Some(action) => fired.push(action),
                None => waiting.push_back((bar, slot)),
            }
        }
        self.queued = waiting;
        fired
    }

    /// Forgets queued presses of a slot that was emptied.
    pub fn cleared(&mut self, bar: usize, slot: usize) {
        self.queued.retain(|q| *q != (bar, slot));
    }

    /// Adds an action to the end of a slot's list.
    pub fn add(&mut self, bar: usize, slot: usize, action: Action, cooldown: f32) {
        self.slot_mut(bar, slot).entries.push(Entry::new(action, cooldown));
    }
}

// --- Saving: `hotbar.ini` ---

/// One line per slot: `bar.slot = item 123 6.0 icon 456 Health Stim | attack 2.0`.
pub fn to_text(bars: &Hotbars) -> String {
    let mut out = String::from("; Hotbars: bar.slot = action | action ...   (an action: `item <id> <cooldown> <icon or -> <name>` or `attack <cooldown>`)\n");
    if let Some(spot) = bars.pos {
        out += &format!("layout = {} {}
", spot.text(), if bars.vertical { "vertical" } else { "horizontal" });
    } else if bars.vertical {
        out += "layout = - - vertical
";
    }
    for bar in 0..BARS {
        for slot in 0..SLOTS {
            let entries = &bars.slot(bar, slot).entries;
            if entries.is_empty() {
                continue;
            }
            let parts: Vec<String> = entries
                .iter()
                .map(|e| match &e.action {
                    Action::Item { id, name, icon } => format!("item {id} {} {} {name}", e.cooldown, icon.map_or("-".to_string(), |i| i.to_string())),
                    Action::Attack => format!("attack {}", e.cooldown),
                    Action::Special { id, name, icon } => format!("special {id} {} {} {name}", e.cooldown, icon.map_or("-".to_string(), |i| i.to_string())),
                    Action::Social { id, name } => format!("social {id} {} {name}", e.cooldown),
                    Action::Nano { id, name, icon } => format!("nano {id} {} {} {name}", e.cooldown, icon.map_or("-".to_string(), |i| i.to_string())),
                    // (a `|` parts a slot's actions: none in a name here)
                    Action::Macro { id, name } => format!("macro {id} {} {}", e.cooldown, name.replace('|', "/")),
                })
                .collect();
            out += &format!("{}.{} = {}\n", bar + 1, slot + 1, parts.join(" | "));
        }
    }
    out
}

pub fn from_text(text: &str) -> Hotbars {
    let mut bars = Hotbars::default();
    for line in text.lines() {
        let line = line.trim();
        let Some((place, list)) = line.split_once('=') else { continue };
        if place.trim() == "layout" {
            // (`x y [edges] how`: the middle of the bar's foot, kept by the screen's edges, `layout::Spot`)
            let mut words: Vec<&str> = list.split_whitespace().collect();
            if let Some(how) = words.pop() {
                bars.pos = crate::layout::Spot::take(&mut words);
                bars.vertical = how == "vertical";
            }
            continue;
        }
        let Some((bar, slot)) = place.trim().split_once('.') else { continue };
        let (Ok(bar), Ok(slot)) = (bar.trim().parse::<usize>(), slot.trim().parse::<usize>()) else { continue };
        if !(1..=BARS).contains(&bar) || !(1..=SLOTS).contains(&slot) {
            continue;
        }
        for part in list.split('|') {
            let words: Vec<&str> = part.split_whitespace().collect();
            let entry = match words.as_slice() {
                ["attack", cooldown] => cooldown.parse().ok().map(|c| Entry::new(Action::Attack, c)),
                ["special", id, cooldown, icon, name @ ..] => (|| Some(Entry::new(Action::Special { id: id.parse().ok()?, name: name.join(" "), icon: icon.parse().ok() }, cooldown.parse().ok()?)))(),
                ["nano", id, cooldown, icon, name @ ..] => (|| Some(Entry::new(Action::Nano { id: id.parse().ok()?, name: name.join(" "), icon: icon.parse().ok() }, cooldown.parse().ok()?)))(),
                ["macro", id, cooldown, name @ ..] => (|| Some(Entry::new(Action::Macro { id: id.parse().ok()?, name: name.join(" ") }, cooldown.parse().ok()?)))(),
                ["social", id, cooldown, name @ ..] => (|| Some(Entry::new(Action::Social { id: id.parse().ok()?, name: name.join(" ") }, cooldown.parse().ok()?)))(),
                ["item", id, cooldown, icon, name @ ..] => (|| Some(Entry::new(Action::Item { id: id.parse().ok()?, name: name.join(" "), icon: icon.parse().ok() }, cooldown.parse().ok()?)))(),
                _ => None,
            };
            if let Some(entry) = entry {
                bars.slot_mut(bar - 1, slot - 1).entries.push(entry);
            }
        }
    }
    bars
}

pub fn path() -> std::path::PathBuf {
    crate::charprefs::file("hotbar.ini")
}

pub fn load() -> Hotbars {
    std::fs::read_to_string(path()).map(|t| from_text(&t)).unwrap_or_default()
}

pub fn save(bars: &Hotbars) {
    let path = path();
    if let Some(dir) = path.parent() {
        let _ = std::fs::create_dir_all(dir);
    }
    if let Err(e) = crate::layout::write_whole(&path, to_text(bars)) {
        eprintln!("can't save {}: {e}", path.display());
    }
}

#[cfg(test)]
mod tests {
    /// FUN_100d7fd3 / FUN_100dc3ae: Shift + click shows the page of what the tile stands for; a macro has none.
    #[test]
    fn a_shortcuts_info_page() {
        let none = |_: u32| None;
        assert_eq!(super::info_url(&super::Action::Nano { id: 95000, name: String::new(), icon: None }, none).as_deref(), Some("itemid://53019/95000"));
        assert_eq!(super::info_url(&super::Action::Special { id: 82210, name: String::new(), icon: None }, none).as_deref(), Some("itemref://82210/82210/1"));
        assert_eq!(super::info_url(&super::Action::Item { id: 100, name: String::new(), icon: None }, |_| Some((101, 57))).as_deref(), Some("itemref://100/101/57"));
        assert_eq!(super::info_url(&super::Action::Item { id: 100, name: String::new(), icon: None }, none).as_deref(), Some("itemref://100/100/1"));
        assert_eq!(super::info_url(&super::Action::Macro { id: 1, name: String::new() }, none), None);
    }

    use super::*;

    /// FUN_10042193 over a shortcut bar's list with `ShortcutShortTooltips` on.
    #[test]
    fn a_shortcuts_tip_is_its_name_and_a_macros_its_command() {
        let none = |_: i32| None;
        let title = |a: &Action| matches!(a, Action::Item { id: 7, .. }).then(|| "<font color=CCItemNormal>Kit</font>".to_string());
        assert_eq!(tip(&Action::Item { id: 7, name: "Kit".into(), icon: None }, none, title), ("<font color=CCItemNormal>Kit</font>".to_string(), String::new()));
        // (no record at hand: the plain name)
        assert_eq!(tip(&Action::Nano { id: 9, name: "Heal".into(), icon: None }, none, title), ("Heal".to_string(), String::new()));
        assert_eq!(tip(&Action::Special { id: 3, name: "Brawl".into(), icon: None }, none, title).0, "<font color=CCItemUnknown>Brawl</font>");
        let macros = |id: i32| (id == 4).then(|| ("Hi".to_string(), "/say hello".to_string()));
        assert_eq!(tip(&Action::Macro { id: 4, name: "Hi".into() }, macros, title), ("Hi".to_string(), "/say hello".to_string()));
        assert_eq!(tip(&Action::Macro { id: 5, name: "Gone".into() }, macros, title), ("Broken macro".to_string(), String::new()));
    }

    fn item(name: &str) -> Action {
        Action::Item { id: 1, name: name.into(), icon: None }
    }

    fn bars() -> Hotbars {
        let mut b = Hotbars::default();
        b.add(0, 0, item("Opener"), 10.0);
        b.add(0, 0, item("Filler"), 3.0);
        b.add(0, 0, Action::Attack, 1.0);
        b
    }

    #[test]
    fn a_press_fires_the_first_ready_action_and_the_slot_moves_on() {
        let mut b = bars();
        assert_eq!(b.press(0, 0.0), Press::Fire(item("Opener")));
        // The opener recovers for 10 s: meanwhile the slot offers the next ones in order.
        assert_eq!(b.slot(0, 0).display(0.5).unwrap().entry.action, item("Filler"));
        assert_eq!(b.press(0, 0.5), Press::Fire(item("Filler")));
        assert_eq!(b.press(0, 0.6), Press::Fire(Action::Attack));
        // Everything is cooling down: not ready.
        assert!(matches!(b.press(0, 0.7), Press::NotReady(_)));
        // The attack is back after 1 s; the opener only after 10 s (priority: opener first once ready).
        assert_eq!(b.press(0, 1.7), Press::Fire(Action::Attack));
        assert_eq!(b.press(0, 10.1), Press::Fire(item("Opener")));
    }

    #[test]
    fn a_press_with_nothing_ready_is_queued_and_fires_when_something_frees_up() {
        let mut b = bars();
        for _ in 0..3 {
            b.press(0, 0.0);
        }
        let Press::NotReady(message) = b.press(0, 0.2) else { panic!("should not be ready") };
        assert!(message.contains("not ready") && message.contains("queued"), "{message}");
        assert!(b.is_queued(0, 0));
        // Pressing again doesn't queue twice.
        b.press(0, 0.3);
        assert!(b.tick(0.5).is_empty());
        // The attack recovers at 1 s: the queued press fires it.
        assert_eq!(b.tick(1.05), vec![Action::Attack]);
        assert!(!b.is_queued(0, 0));
        assert!(b.tick(1.1).is_empty());
    }

    #[test]
    fn the_display_shows_the_soonest_ready_action_when_all_are_cooling_down() {
        let mut b = bars();
        for _ in 0..3 {
            b.press(0, 0.0);
        }
        let d = b.slot(0, 0).display(0.4).unwrap();
        assert_eq!(d.entry.action, Action::Attack);
        assert!((d.remaining - 0.6).abs() < 1e-4);
    }

    #[test]
    fn the_server_sets_a_specials_cooldown() {
        let mut b = Hotbars::default();
        b.add(0, 0, Action::Special { id: 82210, name: "Brawl".into(), icon: None }, 1.0);
        b.add(0, 1, Action::Attack, 1.0);
        b.set_special_cooldown(142, 15.0, 100.0);
        assert_eq!(b.slot(0, 0).entries[0].ready_at, 115.0);
        assert_eq!(b.slot(0, 1).entries[0].ready_at, 0.0);
        b.set_special_cooldown(142, 0.0, 104.0);
        assert_eq!(b.slot(0, 0).entries[0].ready_at, 104.0);
        // another special is left alone
        b.set_special_cooldown(150, 8.0, 104.0);
        assert_eq!(b.slot(0, 0).entries[0].ready_at, 104.0);
    }

    #[test]
    fn empty_slots_do_nothing() {
        assert_eq!(Hotbars::default().press(5, 0.0), Press::Empty);
    }

    #[test]
    fn hotbars_round_trip_through_text() {
        let mut b = bars();
        b.add(2, 9, Action::Item { id: 77, name: "Health and Nano Stim".into(), icon: Some(1234) }, 6.5);
        let again = from_text(&to_text(&b));
        assert_eq!(again.slots, b.slots);
    }

    #[test]
    fn the_layout_is_kept() {
        let mut b = Hotbars::default();
        b.pos = Some(crate::layout::Spot { at: [-20.0, -62.0], edges: Some([crate::layout::Edge::Middle, crate::layout::Edge::End]) });
        b.vertical = true;
        let back = from_text(&to_text(&b));
        assert_eq!((back.pos, back.vertical), (b.pos, true));
        assert_eq!(from_text(&to_text(&Hotbars::default())).pos, None);
        // (a file from before: the screen's points as they were)
        let old = from_text("layout = 400 300 horizontal\n");
        assert_eq!((old.pos, old.vertical), (Some(crate::layout::Spot::absolute([400.0, 300.0])), false));
    }
}
