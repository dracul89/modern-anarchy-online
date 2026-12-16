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

    /// Draws the line in the room the window has and gives back what is left of that room for the items, so that the
    /// window is no wider or taller for it: the line takes the top [`HEIGHT`] of the room and nothing is laid out by
    /// asking for more. (Until 2026-11-28, the day it was made, the line was a row of a label, a field as wide as
    /// the room less a guess at its button, and the button: a few points wider than the room, by which the window
    /// grew every frame until it was as wide as the screen. The user's inventory, 5120 across.) None where the room
    /// is not the window's to give, a rollup page that is as tall as what is in it, or too low for both: there the
    /// line is a strip of the same height laid like anything else, and the items follow it.
    /// `scan`: the bags not looked into can be (the inventory's: "Look into them" uses each quietly).
    pub fn strip(&mut self, ui: &mut egui::Ui, palette: &Palette, found: Option<&Found>, scan: bool) -> Option<egui::Rect> {
        let room = ui.available_rect_before_wrap();
        let (top, rest) = split_room(room);
        match rest {
            Some(rest) => {
                // (the whole room is the window's content: the line and the items are drawn into it)
                ui.allocate_rect(room, egui::Sense::hover());
                self.draw(ui, top, palette, found, scan);
                Some(rest)
            }
            None => {
                let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), HEIGHT), egui::Sense::hover());
                self.draw(ui, rect, palette, found, scan);
                None
            }
        }
    }

    /// The line in `rect`: "Find", the field, a button that puts the line away; under them what was found and, for
    /// bags not looked into, "Look into them". Every part is put at its own place within `rect`.
    fn draw(&mut self, ui: &mut egui::Ui, rect: egui::Rect, palette: &Palette, found: Option<&Found>, scan: bool) {
        let (text, accent, hover) = (crate::chrome::rgb(palette.text), crate::chrome::rgb(palette.accent), crate::chrome::rgb(palette.hover));
        let painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
        let parts = bar_parts(rect);
        painter.text(parts.label, egui::Align2::LEFT_CENTER, "Find", egui::FontId::proportional(13.0), text);
        let field = ui.put(parts.field, egui::TextEdit::singleline(&mut self.text).desired_width(f32::INFINITY).hint_text("part of a name"));
        if std::mem::take(&mut self.focus) {
            field.request_focus();
        }
        // (Escape in the field puts the line away)
        let mut close = (field.has_focus() || field.lost_focus()) && ui.input(|i| i.key_pressed(egui::Key::Escape));
        let button = ui.interact(parts.close, ui.scope_id().with("find-close"), egui::Sense::click()).on_hover_text("Put the find away: the items are back in their places.");
        painter.text(parts.close.center(), egui::Align2::CENTER_CENTER, "x", egui::FontId::proportional(13.0), if button.hovered() { hover } else { accent });
        close |= button.clicked();
        if let Some(found) = found {
            let mut right = parts.line.right();
            if found.blind > 0 && scan && self.preview.is_none() {
                let words = "Look into them";
                let width = painter.layout_no_wrap(words.to_string(), egui::FontId::proportional(11.0), accent).size().x;
                let at = egui::Rect::from_min_max(egui::pos2((right - width - 4.0).max(parts.line.left()), parts.line.top()), parts.line.max);
                let look = ui.interact(at, ui.scope_id().with("find-look"), egui::Sense::click()).on_hover_text("Uses each bag that was not looked into yet, one after the other; their windows stay shut.");
                painter.text(at.right_center(), egui::Align2::RIGHT_CENTER, words, egui::FontId::proportional(11.0), if look.hovered() { hover } else { accent });
                if look.clicked() {
                    crate::itemindex::ask_scan();
                    self.known = None;
                }
                right = at.left() - 6.0;
            }
            // (what was found, cut where its room ends)
            let line = egui::Rect::from_min_max(parts.line.min, egui::pos2(right.max(parts.line.left()), parts.line.bottom()));
            painter.with_clip_rect(line.intersect(painter.clip_rect())).text(line.left_center(), egui::Align2::LEFT_CENTER, summary(found, 3), egui::FontId::proportional(11.0), text);
        }
        if close {
            self.toggle();
        }
    }
}

/// How tall the find's line is: the field's row and the row of what was found.
pub const HEIGHT: f32 = 38.0;

/// The least room left under the line for the items to be drawn in it.
const LEAST_BELOW: f32 = 24.0;

/// A window's room split for the line: its top [`HEIGHT`], and what is left for the items. Nothing is left where
/// the room has no size of its own (a rollup page gives none: it is as tall as what is in it) or is too low.
pub fn split_room(room: egui::Rect) -> (egui::Rect, Option<egui::Rect>) {
    let top = egui::Rect::from_min_size(room.min, egui::vec2(room.width(), HEIGHT));
    if !room.is_finite() || room.height() < HEIGHT + LEAST_BELOW {
        return (top, None);
    }
    (top, Some(egui::Rect::from_min_max(egui::pos2(room.left(), room.top() + HEIGHT), room.max)))
}

/// Where the parts of the line stand in its strip.
pub struct BarParts {
    /// The word "Find": its left middle.
    pub label: egui::Pos2,
    pub field: egui::Rect,
    pub close: egui::Rect,
    /// The row of what was found.
    pub line: egui::Rect,
}

/// The parts of the line, all within `rect`: the word at the left, the button at the right, the field between
/// them (as wide as is left, down to nothing in a strip too narrow), and the row under them.
pub fn bar_parts(rect: egui::Rect) -> BarParts {
    let row = egui::Rect::from_min_size(rect.min, egui::vec2(rect.width(), 22.0));
    let close = egui::Rect::from_min_max(egui::pos2((row.right() - 18.0).max(row.left()), row.top() + 2.0), egui::pos2(row.right(), row.bottom() - 2.0));
    let left = (row.left() + 34.0).min(close.left());
    let field = egui::Rect::from_min_max(egui::pos2(left, row.top() + 1.0), egui::pos2((close.left() - 4.0).max(left), row.bottom() - 1.0));
    let line = egui::Rect::from_min_max(egui::pos2(rect.left() + 2.0, row.bottom() + 1.0), rect.max);
    BarParts { label: egui::pos2(row.left() + 2.0, row.center().y), field, close, line }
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

    /// The line takes its room out of the window's and asks for none: its parts are all inside its strip at any
    /// width, and the strip and what is left for the items are the room, no more.
    #[test]
    fn the_line_is_inside_the_room_the_window_has() {
        let within = |outer: egui::Rect, inner: egui::Rect| outer.expand(0.01).contains_rect(inner);
        for width in [40.0, 90.0, 174.0, 300.0, 1280.0, 5120.0] {
            let room = egui::Rect::from_min_size(egui::pos2(13.0, 57.0), egui::vec2(width, 220.0));
            let (top, rest) = split_room(room);
            let rest = rest.expect("a room of 220 has room for both");
            assert_eq!((top.min, top.width(), top.height()), (room.min, width, HEIGHT));
            assert_eq!((rest.left(), rest.top(), rest.max), (room.left(), room.top() + HEIGHT, room.max));
            let parts = bar_parts(top);
            for (what, part) in [("field", parts.field), ("close", parts.close), ("line", parts.line)] {
                assert!(within(top, part) && part.width() >= 0.0 && part.height() >= 0.0, "{what} at {width}: {part:?} in {top:?}");
            }
            assert!(top.contains(parts.label));
            // (the field does not reach under the button)
            assert!(parts.field.right() <= parts.close.left() + 0.01, "{width}");
        }
        // (a room too low for the line and a row of items, or with no size of its own: the line is laid like anything
        // else, and nothing of the room is given out)
        assert!(split_room(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, HEIGHT + 10.0))).1.is_none());
        assert!(split_room(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, 0.0))).1.is_none());
        assert!(split_room(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(300.0, f32::INFINITY))).1.is_none());
    }

    /// The line drawn frame after frame in a window that can be sized: the window is as wide and as tall with it as
    /// it was without it, whatever was found. (It grew to the screen's width by the first version of the line.)
    #[test]
    fn a_window_keeps_its_size_with_the_line_up() {
        let ctx = egui::Context::default();
        let palette = Palette::built_in();
        let mut find = Find::default();
        let found = Found { here: 3, blind: 2, in_bags: vec![("A Backpack with a Long Name".into(), "Something with a Very Long Name Indeed".into(), 4)], ..Default::default() };
        let mut sizes = Vec::new();
        for frame in 0..40 {
            // (the line comes up at the tenth frame)
            if frame == 10 {
                find.toggle();
                find.text = "name".into();
            }
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(5120.0, 1440.0))), ..Default::default() };
            let mut size = egui::Vec2::ZERO;
            let _ = ctx.run_ui(raw, |ui| {
                let shown = egui::Window::new("find-test").title_bar(false).resizable(true).default_size(egui::vec2(260.0, 180.0)).show(ui.ctx(), |ui| {
                    let rest = if find.open { find.strip(ui, &palette, Some(&found), true) } else { None };
                    let mut below = rest.map(|rest| ui.new_child(egui::UiBuilder::new().max_rect(rest)));
                    let ui = below.as_mut().unwrap_or(ui);
                    // (the items: as the windows' lists, all the room there is)
                    let room = ui.available_size();
                    ui.allocate_exact_size(room, egui::Sense::hover());
                });
                size = shown.map_or(egui::Vec2::ZERO, |s| s.response.rect.size());
            });
            sizes.push(size);
        }
        let (before, after) = (sizes[9], sizes[39]);
        assert!(before.x > 100.0 && before.y > 100.0, "{before:?}");
        assert!((after - before).abs().max_elem() < 0.5, "from {before:?} to {after:?}: {sizes:?}");
        // (and from the first frame of the line on)
        assert!(sizes[10..].iter().all(|s| (*s - before).abs().max_elem() < 0.5), "{sizes:?}");
        // (the first version's row, for the test's own sake: a field as wide as the room less a guess, then a button.
        // That window does grow, frame after frame: this is what the test is there to catch.)
        let ctx = egui::Context::default();
        let (mut typed, mut widths) = (String::new(), Vec::new());
        for _ in 0..40 {
            let raw = egui::RawInput { screen_rect: Some(egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(5120.0, 1440.0))), ..Default::default() };
            let _ = ctx.run_ui(raw, |ui| {
                let shown = egui::Window::new("find-test-old").title_bar(false).resizable(true).default_size(egui::vec2(260.0, 180.0)).show(ui.ctx(), |ui| {
                    ui.horizontal(|ui| {
                        ui.label("Find");
                        ui.add(egui::TextEdit::singleline(&mut typed).desired_width((ui.available_width() - 34.0).max(60.0)));
                        // (the skin's button is wider than the guess: here one of 60)
                        let _ = ui.add_sized([60.0, 20.0], egui::Button::new("x"));
                    });
                    let room = ui.available_size();
                    ui.allocate_exact_size(room, egui::Sense::hover());
                });
                widths.push(shown.map_or(0.0, |s| s.response.rect.width()));
            });
        }
        assert!(widths[39] > widths[5] + 20.0, "{widths:?}");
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
