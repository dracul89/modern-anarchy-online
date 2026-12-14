//! Everything carried, in one view: **this client's own addition** (the user's "modern client" list of 2026-11-28,
//! "inventory comfort": one view over all bags and a filter; 2026-12-14). The original shows each backpack in a window
//! of its own and has no view over them together.
//!
//! The view is built from what the item finder writes down for the character played (`itemindex.rs`): the inventory
//! as it is now, and each bag of the inventory as it was when last looked into. That record outlives a zoning, which
//! the bags' own lists do not (the server no longer counts a bag as open after one), and it knows the bags that were
//! opened by the finder's "Look into my bags" without a window. A bag never looked into is listed as such, with the
//! button that looks into them all. While the window is up the record is brought up to the character's things
//! twice a second (`itemindex::watch`), not every three seconds.
//!
//! * A group for the inventory and one for each bag, in the order of the bags' places, each with how many of its
//!   places are taken (30 in the inventory, 21 in a backpack) and, for a bag, when it was seen; a click on the
//!   heading shows the inventory's window or the bag's (a bag whose list the client has not is used, as a right
//!   click on it uses it).
//! * In a group the items are ordered by kind, then name, then quality (`tidy::kind_key`).
//! * A line to type in: every word of it must be in an item's name. Buttons for the kinds (`tidy::kind`): one
//!   pressed shows that kind alone. A group with nothing to show is left out, and a group says "3 of 12".
//! * An item's tip is the item windows' tip; a click on it opens its page in the info view.
//!
//! The view only shows: nothing is moved, taken out or put in from it.

use crate::itemindex::{Character, Item};
use crate::theme::Palette;
use std::collections::HashMap;
use std::time::{Duration, Instant};

/// An item as the view shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shown {
    pub low: u32,
    pub high: u32,
    pub quality: u32,
    pub count: u32,
    pub name: String,
    /// `tidy::kind`.
    pub kind: u8,
    /// The icon's number in the resource database.
    pub icon: Option<u32>,
}

/// A place and what is in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub title: String,
    /// A bag's place in the inventory; none for the inventory itself.
    pub place: Option<u32>,
    /// False for a bag never looked into.
    pub looked: bool,
    /// When it was seen (seconds of the system's clock).
    pub seen: u64,
    /// How many of its places are taken, and how many it has.
    pub used: usize,
    pub room: usize,
    pub items: Vec<Shown>,
}

/// A bag section's place and template (`bag:<place>:<template>`).
fn bag_key(key: &str) -> Option<(u32, u32)> {
    let (place, template) = key.strip_prefix("bag:")?.split_once(':')?;
    Some((place.parse().ok()?, template.parse().ok()?))
}

/// The groups of a character's record: the inventory (without the bags themselves, which are the groups after it),
/// then its bags by their places. `detail` gives an item's kind and icon.
pub fn groups(character: &Character, detail: &mut dyn FnMut(&Item) -> (u8, Option<u32>)) -> Vec<Group> {
    let mut shown = |items: &[Item]| -> Vec<Shown> {
        let mut list: Vec<Shown> = items
            .iter()
            .map(|i| {
                let (kind, icon) = detail(i);
                Shown { low: i.low, high: i.high, quality: i.quality, count: i.count, name: i.name.clone(), kind, icon }
            })
            .collect();
        list.sort_by_cached_key(|s| crate::tidy::kind_key(s.kind, &s.name, s.quality));
        list
    };
    let mut bags: Vec<(u32, u32, &crate::itemindex::Section)> = character.sections.iter().filter_map(|s| bag_key(&s.key).map(|(place, template)| (place, template, s))).collect();
    bags.sort_by_key(|b| b.0);
    let mut out = Vec::new();
    if let Some(inventory) = character.sections.iter().find(|s| s.key == "inventory") {
        // (a bag is among the inventory's items once for each bag of its template)
        let mut templates: HashMap<u32, usize> = HashMap::new();
        for b in &bags {
            *templates.entry(b.1).or_default() += 1;
        }
        let loose: Vec<Item> = inventory
            .items
            .iter()
            .filter(|i| match templates.get_mut(&i.low) {
                Some(n) if *n > 0 => {
                    *n -= 1;
                    false
                }
                _ => true,
            })
            .cloned()
            .collect();
        out.push(Group { title: inventory.title.clone(), place: None, looked: true, seen: inventory.seen, used: inventory.items.len(), room: crate::gear::PACK_SLOTS as usize, items: shown(&loose) });
    }
    for (place, _, s) in bags {
        out.push(Group { title: s.title.clone(), place: Some(place), looked: s.looked, seen: s.seen, used: s.items.len(), room: crate::loot::BAG_PLACES, items: shown(&s.items) });
    }
    out
}

/// The words typed, without their case.
pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// Whether an item is shown: of the kind chosen, if one is, and with every word in its name.
pub fn matches(item: &Shown, words: &[String], kind: Option<u8>) -> bool {
    if kind.is_some_and(|k| item.kind != k) {
        return false;
    }
    let name = item.name.to_lowercase();
    words.iter().all(|w| name.contains(w.as_str()))
}

/// A group's heading: its name, how many of its places are taken, how many of its items are shown when not all are,
/// and when a bag was seen.
pub fn heading(group: &Group, shown: usize, now: u64) -> String {
    if !group.looked {
        return format!("{}: not looked into", group.title);
    }
    let part = if shown < group.items.len() { format!(", {shown} of {} shown", group.items.len()) } else { String::new() };
    let seen = if group.place.is_some() { format!(", seen {}", crate::itemindex::ago(group.seen, now)) } else { String::new() };
    format!("{}: {} of {} places{part}{seen}", group.title, group.used, group.room)
}

/// The kind buttons: the label and the kind it shows alone (bags are the groups, not items of them).
pub const KINDS: [(&str, Option<u8>); 7] = [
    ("All", None),
    ("Weapons", Some(crate::tidy::WEAPON)),
    ("Armour", Some(crate::tidy::ARMOUR)),
    ("Implants", Some(crate::tidy::IMPLANT)),
    ("Utilities", Some(crate::tidy::UTILITY)),
    ("Crystals", Some(crate::tidy::CRYSTAL)),
    ("Other", Some(crate::tidy::OTHER)),
];

/// What the window asks for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// An item's page in the info view (an `itemref://` address).
    Info(String),
    /// The bag at this place of the inventory is to be shown.
    Open(u32),
    /// The inventory's window is to be shown.
    Inventory,
}

/// An item's cell, and the room between two.
const CELL: f32 = 40.0;
const GAP: f32 = 4.0;

#[derive(Default)]
pub struct AllBagsWindow {
    pub open: bool,
    /// What is typed to narrow the view, and the kind shown alone.
    pub text: String,
    pub kind: Option<u8>,
    /// The line takes the keys when the window opens.
    focus: bool,
    was_open: bool,
    /// The groups as last read from the record, and when.
    known: Option<(Instant, Vec<Group>)>,
    /// Kinds and icons by template and quality.
    details: HashMap<(u32, u32, u32), (u8, Option<u32>)>,
    /// A character for a picture (instead of the record).
    pub preview: Option<Character>,
    /// What was asked of the interface and waits for it (a place's window to show).
    pub asked: Vec<Deed>,
}

/// The inventory window's menu asked for the view.
static OPEN: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// Asks for the window (the inventory's menu, "All bags").
pub fn ask_open() {
    OPEN.store(true, std::sync::atomic::Ordering::Relaxed);
}

/// Whether the window was asked for (asked once).
pub fn take_open() -> bool {
    OPEN.swap(false, std::sync::atomic::Ordering::Relaxed)
}

/// A character for a picture, from lines of text: `bag <place> <template> [unseen]` for a backpack in the inventory,
/// and `<where> <low> <high> <quality> [count]` for an item, `<where>` being `inv` or a bag's place. `name` gives a
/// template's name.
pub fn preview_from(text: &str, name: &dyn Fn(u32) -> String) -> Character {
    let mut inventory = Vec::new();
    let mut bags: Vec<crate::itemindex::Bag> = Vec::new();
    for line in text.lines() {
        let w: Vec<&str> = line.split_whitespace().collect();
        let n = |k: usize| w.get(k).and_then(|v| v.parse::<u32>().ok());
        match w.first().copied() {
            Some("bag") => {
                if let (Some(place), Some(template)) = (n(1), n(2)) {
                    inventory.push(Item { low: template, high: template, quality: 1, count: 1, name: name(template) });
                    bags.push(crate::itemindex::Bag { place, template, name: name(template), contents: (w.get(3) != Some(&"unseen")).then(Vec::new) });
                }
            }
            Some(place) => {
                if let (Some(low), Some(high), Some(quality)) = (n(1), n(2), n(3)) {
                    let item = Item { low, high, quality, count: n(4).unwrap_or(1), name: name(low) };
                    match place.parse::<u32>().ok().and_then(|p| bags.iter_mut().find(|b| b.place == p)) {
                        Some(bag) => bag.contents.get_or_insert_with(Vec::new).push(item),
                        None => inventory.push(item),
                    }
                }
            }
            None => {}
        }
    }
    let mut c = Character { name: "Preview".into(), dimension: String::new(), sections: Vec::new() };
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    c.update(now.saturating_sub(1500), Vec::new(), inventory, bags, None);
    c
}

/// An item's kind and icon from the game's database.
fn detail(db: &mao_formats::resource::ResourceDatabase, item: &Item) -> (u8, Option<u32>) {
    let icon = db.get(mao_formats::resource::Id { kind: mao_formats::item::TEMPLATE, instance: item.low }).ok().flatten().and_then(|d| mao_formats::item::Item::parse(&d)).and_then(|t| t.icon());
    (crate::tidy::kind_of(db, item.low, item.high, item.quality, false), icon)
}

impl AllBagsWindow {
    /// Draws the window; gives back what it asks for.
    pub fn show(&mut self, ctx: &egui::Context, palette: &Palette) -> Vec<Deed> {
        let mut deeds = Vec::new();
        if !self.open {
            self.was_open = false;
            return deeds;
        }
        if !std::mem::replace(&mut self.was_open, true) {
            self.focus = true;
            self.known = None;
        }
        // (the record is read anew twice a second, and the network thread, told that it is watched, brings it up to
        // what the character carries as often)
        crate::itemindex::watch();
        if self.known.as_ref().is_none_or(|(at, _)| at.elapsed() > Duration::from_millis(500)) {
            let character = self.preview.clone().or_else(crate::itemindex::played);
            let db = crate::net::item_db();
            let details = &mut self.details;
            let list = character.map_or_else(Vec::new, |c| {
                groups(&c, &mut |i| match (details.get(&(i.low, i.high, i.quality)), &db) {
                    (Some(known), _) => *known,
                    (None, Some(db)) => *details.entry((i.low, i.high, i.quality)).or_insert(detail(db, i)),
                    (None, None) => (crate::tidy::OTHER, None),
                })
            });
            self.known = Some((Instant::now(), list));
        }
        let (read, list) = self.known.take().unwrap_or_else(|| (Instant::now(), Vec::new()));
        let accent = crate::chrome::rgb(palette.accent);
        let text = crate::chrome::rgb(palette.text);
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let typed = words(&self.text);
        let source = egui::Id::unique("all-bags-tip");
        let mut tipped: Option<(egui::Id, (String, String))> = None;
        let mut is_open = self.open;
        crate::chrome::window(ctx, palette, "All bags", "All bags", &mut is_open, |w| w.resizable(true).default_size(egui::vec2(460.0, 440.0)).min_size(egui::vec2(260.0, 200.0)).default_pos(crate::layout::pos("All bags", egui::pos2(140.0, 120.0))), |ui| {
            ui.horizontal(|ui| {
                ui.label(egui::RichText::new("Find").color(text));
                let line = crate::chrome::text_edit(ui, palette, egui::TextEdit::singleline(&mut self.text).desired_width(ui.available_width() - 8.0).hint_text("part of an item's name"));
                if std::mem::take(&mut self.focus) {
                    line.request_focus();
                }
            });
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing.x = 2.0;
                for (label, kind) in KINDS {
                    ui.selectable_value(&mut self.kind, kind, label);
                }
            });
            let unseen = list.iter().filter(|g| !g.looked).count();
            let total: usize = list.iter().map(|g| g.items.len()).sum();
            let showing: usize = list.iter().map(|g| g.items.iter().filter(|i| matches(i, &typed, self.kind)).count()).sum();
            let narrowed = !typed.is_empty() || self.kind.is_some();
            let summary = if list.is_empty() {
                "Nothing is known yet: the character's things are written down once it is in the game.".to_string()
            } else if narrowed {
                format!("{showing} of {total} items shown")
            } else {
                format!("{total} items in {} place{}", list.len(), if list.len() == 1 { "" } else { "s" })
            };
            ui.label(egui::RichText::new(summary).small().color(text));
            ui.separator();
            let room = (ui.available_height() - if unseen > 0 { 30.0 } else { 4.0 }).max(60.0);
            crate::chrome::scroll(ui, palette, egui::ScrollArea::vertical().id_salt("all-bags").max_height(room).auto_shrink([false, false]), |ui| {
                for (n, group) in list.iter().enumerate() {
                    let items: Vec<&Shown> = group.items.iter().filter(|i| matches(i, &typed, self.kind)).collect();
                    // (a group with nothing to show is left out while the view is narrowed; a bag not looked into says so)
                    if items.is_empty() && narrowed {
                        continue;
                    }
                    // (the heading is the way to the place's own window)
                    let head = ui.add(egui::Label::new(egui::RichText::new(heading(group, items.len(), now)).color(accent)).sense(egui::Sense::click()));
                    if head.hovered() {
                        ui.painter().hline(head.rect.x_range(), head.rect.bottom(), egui::Stroke::new(1.0, accent));
                    }
                    if head.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text(if group.place.is_some() { "Click to show this bag's window." } else { "Click to show the inventory's window." }).clicked() {
                        deeds.push(group.place.map_or(Deed::Inventory, Deed::Open));
                    }
                    if !items.is_empty() {
                        let width = ui.available_width();
                        let columns = (((width + GAP) / (CELL + GAP)).floor() as usize).max(1);
                        let rows = items.len().div_ceil(columns);
                        let (area, _) = ui.allocate_exact_size(egui::vec2(width, rows as f32 * (CELL + GAP) - GAP), egui::Sense::hover());
                        for (k, item) in items.iter().enumerate() {
                            let at = area.min + egui::vec2((k % columns) as f32 * (CELL + GAP), (k / columns) as f32 * (CELL + GAP));
                            let rect = egui::Rect::from_min_size(at, egui::vec2(CELL, CELL));
                            if !ui.is_rect_visible(rect) {
                                continue;
                            }
                            let id = source.with((n, k));
                            let response = ui.interact(rect, id, egui::Sense::click());
                            let painter = ui.painter();
                            painter.rect_filled(rect, 3.0, egui::Color32::from_black_alpha(if response.hovered() { 40 } else { 90 }));
                            match item.icon.and_then(|icon| crate::gui::pictures::picture(ui.ctx(), &format!("rdb://{icon}"))) {
                                Some((texture, _)) => {
                                    painter.image(texture, rect.shrink(1.0), egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)), egui::Color32::WHITE);
                                }
                                // (no picture: the name's first letters)
                                None => {
                                    painter.text(rect.center(), egui::Align2::CENTER_CENTER, item.name.chars().take(3).collect::<String>(), egui::FontId::proportional(11.0), text);
                                }
                            }
                            if item.count > 1 {
                                let at = rect.right_bottom() - egui::vec2(2.0, 1.0);
                                painter.text(at + egui::vec2(1.0, 1.0), egui::Align2::RIGHT_BOTTOM, item.count.to_string(), egui::FontId::proportional(10.5), egui::Color32::BLACK);
                                painter.text(at, egui::Align2::RIGHT_BOTTOM, item.count.to_string(), egui::FontId::proportional(10.5), egui::Color32::WHITE);
                            }
                            if response.hovered() {
                                painter.rect_stroke(rect, 3.0, egui::Stroke::new(1.0, accent), egui::StrokeKind::Inside);
                                let tip = crate::net::item_db().and_then(|db| crate::gear::with_reader(|stats| crate::gui::iteminfo::item_tip(&db, item.low, item.high, item.quality, stats)));
                                tipped = Some((id, tip.unwrap_or_else(|| (item.name.clone(), format!("QL {}", item.quality)))));
                            }
                            if response.clicked() {
                                deeds.push(Deed::Info(format!("itemref://{}/{}/{}", item.low, item.high, item.quality)));
                            }
                        }
                    }
                    ui.add_space(6.0);
                }
            });
            if unseen > 0 && self.preview.is_none() && crate::chrome::button(ui, palette, &format!("Look into my bags ({unseen})"), true).on_hover_text("Uses each bag that was not looked into yet, one after the other; their windows stay shut.").clicked() {
                crate::itemindex::ask_scan();
            }
        });
        let (title, body) = tipped.as_ref().map_or(("", ""), |(_, (title, body))| (title.as_str(), body.as_str()));
        crate::gui::tooltip::show(ctx, palette, source, tipped.as_ref().map(|(id, _)| *id), title, body);
        self.known = Some((read, list));
        self.open = is_open;
        deeds
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::itemindex::Bag;

    fn thing(low: u32, name: &str, quality: u32, count: u32) -> Item {
        Item { low, high: low, quality, count, name: name.to_string() }
    }

    /// A character with two backpacks of one template, one looked into, and a few things loose.
    fn carried() -> Character {
        let mut c = Character { name: "Arctangent".into(), dimension: "d".into(), sections: Vec::new() };
        let pack = || thing(99, "Backpack", 1, 1);
        c.update(
            1000,
            vec![thing(5, "Worn Helmet", 10, 1)],
            vec![thing(20, "Zip Gun", 30, 1), pack(), thing(21, "Apple", 1, 12), pack(), thing(22, "Combat Boots", 40, 1)],
            vec![
                Bag { place: 70, template: 99, name: "Backpack".into(), contents: None },
                Bag { place: 66, template: 99, name: "Backpack".into(), contents: Some(vec![thing(30, "Nano Crystal (Heal)", 15, 1), thing(31, "Steel Boots", 50, 1), thing(21, "Apple", 1, 3)]) },
            ],
            Some(vec![thing(40, "Banked Thing", 1, 1)]),
        );
        c
    }

    /// Kinds by the made-up templates: 20 a weapon, 22 and 31 armour, 30 a crystal.
    fn kinds(i: &Item) -> (u8, Option<u32>) {
        let kind = match i.low {
            20 => crate::tidy::WEAPON,
            22 | 31 => crate::tidy::ARMOUR,
            30 => crate::tidy::CRYSTAL,
            _ => crate::tidy::OTHER,
        };
        (kind, Some(i.low + 1000))
    }

    #[test]
    fn the_inventory_then_the_bags_by_their_places() {
        let list = groups(&carried(), &mut kinds);
        // (neither what is worn nor the bank; the bags by place, the inventory first)
        assert_eq!(list.iter().map(|g| (g.title.as_str(), g.place, g.looked)).collect::<Vec<_>>(), [("Inventory", None, true), ("Backpack", Some(66), true), ("Backpack", Some(70), false)]);
        // (the inventory without its two backpacks, by kind and then name; its places count them)
        assert_eq!(list[0].items.iter().map(|i| i.name.as_str()).collect::<Vec<_>>(), ["Zip Gun", "Combat Boots", "Apple"]);
        assert_eq!((list[0].used, list[0].room, list[0].items[0].icon), (5, 30, Some(1020)));
        assert_eq!(list[1].items.iter().map(|i| (i.name.as_str(), i.count)).collect::<Vec<_>>(), [("Steel Boots", 1), ("Nano Crystal (Heal)", 1), ("Apple", 3)]);
        assert_eq!((list[1].used, list[1].room, list[2].items.len()), (3, 21, 0));
    }

    #[test]
    fn every_word_and_the_kind_narrow_the_view() {
        let list = groups(&carried(), &mut kinds);
        let all: Vec<&Shown> = list.iter().flat_map(|g| g.items.iter()).collect();
        let names = |text: &str, kind: Option<u8>| all.iter().filter(|i| matches(i, &words(text), kind)).map(|i| i.name.as_str()).collect::<Vec<_>>();
        assert_eq!(names("", None).len(), 6);
        assert_eq!(names("BOOTS", None), ["Combat Boots", "Steel Boots"]);
        assert_eq!(names("boots steel", None), ["Steel Boots"]);
        assert_eq!(names("", Some(crate::tidy::ARMOUR)), ["Combat Boots", "Steel Boots"]);
        assert_eq!(names("app", Some(crate::tidy::OTHER)), ["Apple", "Apple"]);
        assert!(names("app", Some(crate::tidy::WEAPON)).is_empty());
        // (the kind buttons: all, then each kind but the bags, which are the groups)
        assert_eq!(KINDS[0], ("All", None));
        assert!(KINDS.iter().all(|k| k.1 != Some(crate::tidy::BAG)));
    }

    #[test]
    fn a_pictures_character_is_read_from_lines() {
        let c = preview_from("inv 20 20 30\nbag 70 99\nbag 71 99 unseen\n70 21 21 1 12\n70 31 32 50\n", &|id| format!("Thing {id}"));
        let list = groups(&c, &mut kinds);
        assert_eq!(list.iter().map(|g| (g.place, g.looked, g.items.len(), g.used)).collect::<Vec<_>>(), [(None, true, 1, 3), (Some(70), true, 2, 2), (Some(71), false, 0, 0)]);
        assert_eq!((list[1].items[0].name.as_str(), list[1].items[1].count), ("Thing 31", 12));
    }

    #[test]
    fn a_heading_says_what_the_place_holds() {
        let list = groups(&carried(), &mut kinds);
        assert_eq!(heading(&list[0], 3, 1000), "Inventory: 5 of 30 places");
        assert_eq!(heading(&list[0], 1, 1000), "Inventory: 5 of 30 places, 1 of 3 shown");
        assert_eq!(heading(&list[1], 3, 1000 + 7200), "Backpack: 3 of 21 places, seen 2 hours ago");
        assert_eq!(heading(&list[2], 0, 1000), "Backpack: not looked into");
    }

    /// The window drawn over the record, and shut again.
    #[test]
    fn the_window_draws_and_asks() {
        let ctx = egui::Context::default();
        let palette = Palette::built_in();
        let mut w = AllBagsWindow { open: true, preview: Some(carried()), ..Default::default() };
        let mut deeds = Vec::new();
        for _ in 0..3 {
            let _ = ctx.run_ui(egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(900.0, 700.0))), ..Default::default() }, |ui| deeds.extend(w.show(ui.ctx(), &palette)));
        }
        assert!(w.open && deeds.is_empty());
        assert_eq!(w.known.as_ref().map(|k| k.1.len()), Some(3));
        // (shut, it forgets what it read: the next opening reads anew)
        w.open = false;
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| deeds.extend(w.show(ui.ctx(), &palette)));
        assert!(!w.was_open);
    }
}
