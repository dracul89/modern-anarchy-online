//! "Find" in the inventory's and the bank's window: this client's own (the user, 2026-11-28: "a find option that
//! searches under those to any item, recurse into the bags and highlight bags containing items and or bring them
//! to the top"). The original has nothing like it.
//!
//! The entry "Find" of the window's menu (the frame's button at the title's left) puts a line over the items. What
//! is typed there is looked for in the names of the window's items and, for each bag among them, in what the bag
//! held when it was last looked into (the item finder's files, `itemindex.rs`: a bag of the inventory by its place
//! and kind, a bag of the bank the same). While something is typed:
//!
//! * an item whose name has every word typed is framed bright and comes first;
//! * a bag that holds such items is framed in gold with how many, and comes next;
//! * a bag never looked into is framed faint with a question mark, after those: it may hold some;
//! * everything else is drawn faint;
//! * the line under the field says how many were found and names what the bags hold.
//!
//! The items stand in that order only while something is looked for: their own cells are kept and they are back in
//! them when the field is emptied or the line is put away (Escape, its button, or the menu's entry again). Meanwhile
//! an item let go on the window is not given a cell by it, as in a window that is ordered.

use crate::gui::multilist::FindMarks;
use crate::itemindex::{Character, Item};
use crate::theme::Palette;

/// The words typed, in lower case.
pub fn words(text: &str) -> Vec<String> {
    text.split_whitespace().map(str::to_lowercase).collect()
}

/// Whether a name has every word.
pub fn matches(name: &str, words: &[String]) -> bool {
    let name = name.to_lowercase();
    !words.is_empty() && words.iter().all(|w| name.contains(w.as_str()))
}

/// What is known of what an item of the window holds.
pub enum Inside<'a> {
    /// No bag.
    Nothing,
    /// A bag never looked into.
    Unknown,
    /// A bag and what it held when last seen.
    Known(&'a [Item]),
}

/// What a find found: the marks for the window's list, how many of the window's own items, what the bags hold (the
/// bag's name, the item's, how many of it), and how many bags were never looked into.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Found {
    pub marks: FindMarks,
    pub here: usize,
    pub in_bags: Vec<(String, String, u32)>,
    pub blind: usize,
}

/// Looks for `text` among a window's items, each its place, its name and whether it is a bag, and in the bags by
/// `inside`. None when nothing is typed.
pub fn find<'a>(items: &[(u32, &str, bool)], inside: &dyn Fn(u32) -> Inside<'a>, text: &str) -> Option<Found> {
    let words = words(text);
    if words.is_empty() {
        return None;
    }
    let mut found = Found::default();
    for &(place, name, bag) in items {
        if matches(name, &words) {
            found.marks.found.push(place as i64);
            found.here += 1;
        }
        if !bag {
            continue;
        }
        match inside(place) {
            Inside::Nothing => {}
            Inside::Unknown => {
                found.marks.blind.push(place as i64);
                found.blind += 1;
            }
            Inside::Known(held) => {
                let mut count = 0;
                for item in held.iter().filter(|i| matches(&i.name, &words)) {
                    count += 1;
                    match found.in_bags.iter_mut().find(|b| b.0 == name && b.1 == item.name) {
                        Some(same) => same.2 += item.count.max(1),
                        None => found.in_bags.push((name.to_string(), item.name.clone(), item.count.max(1))),
                    }
                }
                if count > 0 {
                    found.marks.holding.push((place as i64, count));
                }
            }
        }
    }
    Some(found)
}

/// What a bag of a character held, by the section's key in the finder's files (`bag:<place>:<kind>` for one of the
/// inventory, `bankbag:<place>:<kind>` for one of the bank).
pub fn inside<'a>(character: Option<&'a Character>, key: &str) -> Inside<'a> {
    match character.and_then(|c| c.sections.iter().find(|s| s.key == key)) {
        Some(section) if section.looked => Inside::Known(&section.items),
        _ => Inside::Unknown,
    }
}

/// For a picture: a character whose first bag among `items` (each its place, its kind, its name and whether it is a
/// bag) holds two of every other thing there, and whose other bags were never looked into. The sections' keys begin
/// with `prefix` (`bag:` for the inventory, `bankbag:` for the bank).
pub fn preview_character(prefix: &str, items: &[(u32, u32, &str, bool)]) -> Character {
    let held: Vec<Item> = items.iter().filter(|i| !i.3).map(|i| Item { low: i.1, high: i.1, quality: 1, count: 2, name: i.2.to_string() }).collect();
    let sections = items
        .iter()
        .filter(|i| i.3)
        .enumerate()
        .map(|(n, i)| crate::itemindex::Section { key: format!("{prefix}{}:{}", i.0, i.1), title: i.2.to_string(), seen: 0, looked: n == 0, items: if n == 0 { held.clone() } else { Vec::new() } })
        .collect();
    Character { name: "Preview".to_string(), dimension: String::new(), sections }
}

/// The line's summary: how many here, what the bags hold (no more than `most` named), how many bags not looked into.
pub fn summary(found: &Found, most: usize) -> String {
    let mut parts = Vec::new();
    if found.here > 0 || found.in_bags.is_empty() {
        parts.push(format!("{} here", found.here));
    }
    if !found.in_bags.is_empty() {
        let named: Vec<String> = found.in_bags.iter().take(most).map(|(bag, item, count)| if *count > 1 { format!("{item} x{count} in {bag}") } else { format!("{item} in {bag}") }).collect();
        let more = found.in_bags.len().saturating_sub(most);
        parts.push(format!("{}{}", named.join(", "), if more > 0 { format!(" and {more} more") } else { String::new() }));
    }
    if found.blind > 0 {
        parts.push(format!("{} bag{} not looked into", found.blind, if found.blind == 1 { "" } else { "s" }));
    }
    parts.join("; ")
}

/// A window's find: the line, when it is up, and what is typed in it.
#[derive(Default)]
pub struct Find {
    pub open: bool,
    pub text: String,
    /// The field takes the keys when the line comes up.
    focus: bool,
    /// The played character's things as the finder's files have them, read anew every two seconds while the line is up.
    known: Option<(std::time::Instant, Option<Character>)>,
    /// For a picture: a character in place of the files'.
    pub preview: Option<Character>,
}

impl Find {
    /// The menu's entry: the line up or away.
    pub fn toggle(&mut self) {
        self.open = !self.open;
        self.focus = self.open;
        if !self.open {
            self.text.clear();
            self.known = None;
        }
    }

    /// For a picture: the line up with a text.
    pub fn look_for(&mut self, text: &str, character: Character) {
        self.open = true;
        self.text = text.to_string();
        self.preview = Some(character);
    }

    /// The character's things, for the bags' contents.
    pub fn character(&mut self) -> Option<&Character> {
        if self.preview.is_some() {
            return self.preview.as_ref();
        }
        if self.known.as_ref().is_none_or(|(at, _)| at.elapsed() > std::time::Duration::from_secs(2)) {
            self.known = Some((std::time::Instant::now(), crate::itemindex::played()));
        }
        self.known.as_ref().and_then(|(_, c)| c.as_ref())
    }

    /// Draws the line at the top of the window: the field, a button that puts it away, and under them what was
    /// found. `scan`: the bags not looked into can be (the inventory's: "Look into them" uses each quietly).
    pub fn bar(&mut self, ui: &mut egui::Ui, palette: &Palette, found: Option<&Found>, scan: bool) {
        let text = crate::chrome::rgb(palette.text);
        let mut close = false;
        ui.horizontal(|ui| {
            ui.label(egui::RichText::new("Find").color(text));
            let field = ui.add(egui::TextEdit::singleline(&mut self.text).desired_width((ui.available_width() - 34.0).max(60.0)).hint_text("part of a name"));
            if std::mem::take(&mut self.focus) {
                field.request_focus();
            }
            // (Escape in the field puts the line away)
            if (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
                close = true;
            }
            if crate::chrome::button(ui, palette, "x", true).on_hover_text("Put the find away: the items are back in their places.").clicked() {
                close = true;
            }
        });
        if let Some(found) = found {
            ui.label(egui::RichText::new(summary(found, 3)).small().color(text));
            if found.blind > 0 && scan && self.preview.is_none() && crate::chrome::button(ui, palette, "Look into them", true).on_hover_text("Uses each bag that was not looked into yet, one after the other; their windows stay shut.").clicked() {
                crate::itemindex::ask_scan();
                self.known = None;
            }
        }
        if close {
            self.toggle();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(name: &str, count: u32) -> Item {
        Item { low: 1, high: 1, quality: 1, count, name: name.to_string() }
    }

    #[test]
    fn every_word_typed_has_to_be_in_the_name() {
        let w = words("  Solar  PISTOL ");
        assert_eq!(w, ["solar", "pistol"]);
        assert!(matches("Solar-Powered Pistol", &w) && !matches("Solar Panel", &w) && !matches("Pistol", &w));
        assert!(!matches("Anything", &[]));
    }

    #[test]
    fn items_and_the_bags_that_hold_them() {
        let pack = [item("Solar-Powered Pistol", 1), item("Treatment Kit", 3), item("Treatment Kit", 2)];
        let other = [item("Mission Key", 1)];
        let items = [(64, "Treatment Kit", false), (65, "Backpack", true), (66, "Backpack", true), (67, "Backpack", true), (68, "Plain Sleeves", false), (69, "Kit Bag", true)];
        let inside = |place: u32| match place {
            65 => Inside::Known(&pack),
            66 => Inside::Known(&other),
            67 => Inside::Unknown,
            69 => Inside::Known(&[]),
            _ => Inside::Nothing,
        };
        // (nothing typed: no find)
        assert_eq!(find(&items, &inside, "  "), None);
        let found = find(&items, &inside, "kit").unwrap();
        // (the kit itself, and the bag called so; the backpack that holds two stacks of it, five in all; the one not
        // looked into; the others are neither)
        assert_eq!(found.marks, FindMarks { found: vec![64, 69], holding: vec![(65, 2)], blind: vec![67] });
        assert_eq!((found.here, found.blind), (2, 1));
        assert_eq!(found.in_bags, [("Backpack".to_string(), "Treatment Kit".to_string(), 5)]);
        assert_eq!(summary(&found, 3), "2 here; Treatment Kit x5 in Backpack; 1 bag not looked into");
        // (the order: found, holding, not looked into, the rest)
        assert_eq!([64, 69, 65, 67, 66, 68].map(|id| found.marks.rank(id)), [0, 0, 1, 2, 3, 3]);
        // (found only in a bag; nothing found at all)
        let found = find(&items, &inside, "mission").unwrap();
        assert_eq!((found.marks.found.clone(), found.marks.holding.clone(), summary(&found, 3)), (vec![], vec![(66, 1)], "Mission Key in Backpack; 1 bag not looked into".to_string()));
        let none = find(&[(64, "Treatment Kit", false)], &inside, "zzz").unwrap();
        assert_eq!((none.marks.clone(), summary(&none, 3)), (FindMarks::default(), "0 here".to_string()));
        // (many kinds in the bags: the first named, the rest counted)
        let many = [item("Kit A", 1), item("Kit B", 1), item("Kit C", 1)];
        let found = find(&[(65, "Backpack", true)], &|_| Inside::Known(&many), "kit").unwrap();
        assert_eq!(summary(&found, 2), "Kit A in Backpack, Kit B in Backpack and 1 more");
    }

    #[test]
    fn a_bag_s_contents_from_the_finder_s_files() {
        let characters = crate::itemindex::sample();
        let own = &characters[0];
        // (the sample's first backpack, at place 70 of kind 99, was looked into; the second was not)
        assert!(matches!(inside(Some(own), "bag:70:99"), Inside::Known(held) if held.iter().any(|i| i.name == "Solar-Powered Pistol")));
        assert!(matches!(inside(Some(own), "bag:71:99"), Inside::Unknown));
        assert!(matches!(inside(Some(own), "bag:99:1"), Inside::Unknown));
        assert!(matches!(inside(None, "bag:70:99"), Inside::Unknown));
        let mut find = Find::default();
        assert!(!find.open);
        find.toggle();
        assert!(find.open && find.focus);
        find.text = "kit".into();
        find.toggle();
        assert!(!find.open && find.text.is_empty());
        find.look_for("pistol", own.clone());
        assert!(find.open && find.character().is_some_and(|c| c.name == own.name));
    }
}
